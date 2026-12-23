//! Block entities as worldgen creates and loads them.

use chunker_data::blocks::BlockState;
use chunker_nbt::Compound;

use crate::feature::FeatureEnv;
use crate::structure::geom::BlockPos;

/// `EntityBlock.newBlockEntity(pos, state)` as saved by `saveWithFullMetadata` (vanilla defaults per
/// block from `block_entities.nbt`).
pub fn new_block_entity(env: &FeatureEnv, state: BlockState, p: BlockPos) -> Option<Compound> {
    let mut tag = env
        .blocks
        .default_block_entity(env.blocks.block_of(state))?
        .clone();
    tag.insert("x", p.x);
    tag.insert("y", p.y);
    tag.insert("z", p.z);
    Some(tag)
}

/// `BeehiveBlockEntity.Occupant.create(ticksInHive)` as saved in the `bees` list.
pub fn beehive_occupant(ticks_in_hive: i32) -> Compound {
    let mut entity = Compound::new();
    entity.insert("id", "minecraft:bee");
    let mut tag = Compound::new();
    tag.insert("entity_data", entity);
    tag.insert("ticks_in_hive", ticks_in_hive);
    tag.insert("min_ticks_in_hive", 600i32);
    tag
}

/// `BlockEntity.loadWithComponents(nbt)` on a fresh block entity followed by its save: template
/// fields replace the defaults (id and position stay), and containers with a loot table drop their
/// items and keep the seed (`RandomizableContainer.trySaveLootTable`).
pub fn load_block_entity(env: &FeatureEnv, state: BlockState, tag: &mut Compound, nbt: &Compound) {
    // Start from the block entity as loaded from empty NBT (load defaults differ from a fresh one).
    if let Some(base) = env.blocks.loaded_block_entity(env.blocks.block_of(state)) {
        let (x, y, z) = (tag.get_i32("x"), tag.get_i32("y"), tag.get_i32("z"));
        *tag = base.clone();
        for (k, v) in [("x", x), ("y", y), ("z", z)] {
            if let Some(v) = v {
                tag.insert(k, v);
            }
        }
    }
    for (k, v) in nbt.iter() {
        if matches!(k, "x" | "y" | "z" | "id") {
            continue;
        }
        // Fields are read with the block entity's own types (`getIntOr` reads a short as an int).
        let v = match (tag.get(k), v) {
            (Some(default), value) => coerce_number(default, value).unwrap_or_else(|| value.clone()),
            (None, value) => value.clone(),
        };
        tag.insert(k, v);
    }
    // `ComponentSerialization`: plain text components are saved as strings.
    for side in ["front_text", "back_text"] {
        if let Some(chunker_nbt::Tag::Compound(text)) = tag.get_mut(side) {
            for list in ["messages", "filtered_messages"] {
                if let Some(chunker_nbt::Tag::List(l)) = text.get(list) {
                    let mut out = chunker_nbt::List::new();
                    for m in l.iter() {
                        match m {
                            chunker_nbt::Tag::Compound(c) if c.len() == 1 && c.get_str("text").is_some() => {
                                out.push(c.get_str("text").unwrap());
                            }
                            other => out.push(other.clone()),
                        }
                    }
                    text.insert(list, out);
                }
            }
            // `SignText.filteredMessagesForSerialization`: only saved when they differ.
            if text.get("filtered_messages").is_some()
                && text.get("filtered_messages") == text.get("messages")
            {
                text.remove("filtered_messages");
            }
        }
    }
    // `BannerBlockEntity.saveAdditional` leaves out an empty pattern list.
    if matches!(tag.get("patterns"), Some(chunker_nbt::Tag::List(l)) if l.iter().next().is_none()) {
        tag.remove("patterns");
    }
    // `VaultConfig.CODEC` leaves out fields equal to `VaultConfig.DEFAULT`.
    if tag.get_str("id") == Some("minecraft:vault")
        && let Some(chunker_nbt::Tag::Compound(config)) = tag.get_mut("config")
    {
        if config.get_str("loot_table") == Some("minecraft:chests/trial_chambers/reward") {
            config.remove("loot_table");
        }
        if config.get_f64("activation_range") == Some(4.0) {
            config.remove("activation_range");
        }
        if config.get_f64("deactivation_range") == Some(4.5) {
            config.remove("deactivation_range");
        }
    }
    if is_randomizable_container(tag) || matches!(tag.get_str("id"), Some("minecraft:brushable_block")) {
        if tag.contains_key("LootTable") {
            if is_randomizable_container(tag) {
                tag.remove("Items");
            }
            if tag.get_i64("LootTableSeed") == Some(0) {
                tag.remove("LootTableSeed");
            }
        } else {
            tag.remove("LootTableSeed");
        }
    }
}

/// `value` converted to the numeric NBT type of `default` (`None` if either is not a number).
fn coerce_number(default: &chunker_nbt::Tag, value: &chunker_nbt::Tag) -> Option<chunker_nbt::Tag> {
    use chunker_nbt::Tag;
    let v: f64 = match value {
        Tag::Byte(x) => *x as f64,
        Tag::Short(x) => *x as f64,
        Tag::Int(x) => *x as f64,
        Tag::Long(x) => *x as f64,
        Tag::Float(x) => *x as f64,
        Tag::Double(x) => *x,
        _ => return None,
    };
    Some(match default {
        Tag::Byte(_) => Tag::Byte(v as i8),
        Tag::Short(_) => Tag::Short(v as i16),
        Tag::Int(_) => Tag::Int(v as i32),
        Tag::Long(_) => match value {
            Tag::Long(x) => Tag::Long(*x),
            _ => Tag::Long(v as i64),
        },
        Tag::Float(_) => Tag::Float(v as f32),
        Tag::Double(_) => Tag::Double(v),
        _ => return None,
    })
}

/// Block entities implementing `RandomizableContainer`.
pub fn is_randomizable_container(be: &Compound) -> bool {
    matches!(be.get("id"), Some(chunker_nbt::Tag::String(s)) if matches!(s.as_str(),
        "minecraft:chest" | "minecraft:trapped_chest" | "minecraft:barrel" | "minecraft:dispenser" | "minecraft:dropper"
        | "minecraft:hopper" | "minecraft:shulker_box" | "minecraft:decorated_pot" | "minecraft:crafter"))
}

/// `SpawnerBlockEntity.setEntityId` on a fresh spawner (empty spawn potentials).
pub fn set_spawner_entity(be: &mut Compound, entity: &str) {
    let mut e = Compound::new();
    e.insert("id", entity);
    let mut data = Compound::new();
    data.insert("entity", e);
    be.insert("SpawnData", data);
}
