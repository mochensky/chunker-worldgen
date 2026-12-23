//! `BlockState.updateShape`: how a block reacts to a neighbour.

use chunker_data::McVersion;
use chunker_data::blocks::{BlockId, BlockRegistry, BlockState, Fluid};

use super::carpet::{mossy_can_survive, mossy_has_faces, mossy_updated_state};
use super::survival::{
    GrowingPlant, bell_support, is_speleothem, tip_direction, vine_has_faces, vine_updated_state,
};
use super::{
    Hold, Kind, WaterTick, can_attach_to, can_survive, class_bits, connections, default_of, facing,
    has_class, int_prop, is_face_sturdy, is_true, leaf_distance, prop, redstone, set_bool, set_prop,
    waterlogged_tick,
};
use crate::feature::provider::copy_properties;
use crate::feature::{FeatureEnv, Region};
use crate::random::RandomSource;
use crate::structure::geom::{Axis, BlockPos, Direction};

const AIR: BlockState = BlockState::AIR;

/// `BlockState.updateShape(level, ticks, pos, direction, neighbourPos, neighbourState, random)`.
pub fn update_shape(
    region: &mut Region,
    state: BlockState,
    pos: BlockPos,
    direction: Direction,
    neighbour: BlockState,
) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let block = blocks.block_of(state);
    let kind = env.behaviours.kind(block);
    let neighbour_is = |b: BlockId| blocks.block_of(neighbour) == b;
    let vertical = direction.axis() == Axis::Y;
    match kind {
        Kind::Default | Kind::Standing(_) => {
            waterlogged_tick(region, state, pos);
            state
        }
        Kind::Attached(a) => {
            if a.water == WaterTick::Always {
                waterlogged_tick(region, state, pos);
            }
            if direction == a.direction(blocks, state) && !can_survive(region, state, pos) {
                return AIR;
            }
            if a.coral && !is_true(blocks, state, "waterlogged") {
                schedule_coral_death(region, pos, block);
            }
            if a.water == WaterTick::IfKept {
                waterlogged_tick(region, state, pos);
            }
            state
        }
        Kind::Vegetation
        | Kind::Crop
        | Kind::Mushroom
        | Kind::SnowLayer
        | Kind::LeafLitter
        | Kind::Carpet
        | Kind::Frogspawn => keep_if(can_survive(region, state, pos), state),
        Kind::AttachedStem => {
            let fruit = if block == env.b.attached_pumpkin_stem {
                env.b.pumpkin
            } else {
                env.b.melon
            };
            if direction == facing(blocks, state) && !neighbour_is(fruit) {
                let stem = if fruit == env.b.pumpkin {
                    env.b.pumpkin_stem
                } else {
                    env.b.melon_stem
                };
                return set_prop(blocks, default_of(env, stem), "age", "7");
            }
            keep_if(can_survive(region, state, pos), state)
        }
        Kind::Seagrass => {
            if !can_survive(region, state, pos) {
                return AIR;
            }
            region.schedule_fluid_tick(pos, Fluid::Water);
            state
        }
        Kind::SeaPickle => {
            if !can_survive(region, state, pos) {
                return AIR;
            }
            waterlogged_tick(region, state, pos);
            state
        }
        Kind::Propagule => {
            waterlogged_tick(region, state, pos);
            // Both the `UP` check and `VegetationBlock.updateShape` remove it when it cannot survive.
            keep_if(can_survive(region, state, pos), state)
        }
        // Young pitcher plants are one block high.
        Kind::PitcherCrop if int_prop(blocks, state, "age").unwrap_or(0) < 3 => {
            keep_if(can_survive(region, state, pos), state)
        }
        Kind::DoublePlant | Kind::TallSeagrass | Kind::SmallDripleaf | Kind::PitcherCrop => {
            waterlogged_tick(region, state, pos);
            let half = prop(blocks, state, "half");
            let toward_other = vertical && (half == Some("lower")) == (direction == Direction::Up);
            let other_half = neighbour_is(block) && prop(blocks, neighbour, "half") != half;
            keep_if(
                (!toward_other || other_half) && can_survive(region, state, pos),
                state,
            )
        }
        Kind::BigDripleaf => {
            if direction == Direction::Down && !can_survive(region, state, pos) {
                return AIR;
            }
            waterlogged_tick(region, state, pos);
            if direction == Direction::Up && neighbour_is(block) {
                copy_properties(blocks, default_of(env, env.b.big_dripleaf_stem), state)
            } else {
                state
            }
        }
        Kind::BigDripleafStem => {
            tick_if(region, pos, block, |r| vertical && !can_survive(r, state, pos));
            waterlogged_tick(region, state, pos);
            state
        }
        Kind::SugarCane | Kind::Cactus => {
            tick_if(region, pos, block, |r| !can_survive(r, state, pos));
            state
        }
        Kind::Bamboo => {
            tick_if(region, pos, block, |r| !can_survive(r, state, pos));
            let age = |s| int_prop(blocks, s, "age").unwrap_or(0);
            if direction == Direction::Up && neighbour_is(block) && age(neighbour) > age(state) {
                set_prop(blocks, state, "age", if age(state) == 0 { "1" } else { "0" })
            } else {
                state
            }
        }
        Kind::BambooSapling => {
            if !can_survive(region, state, pos) {
                AIR
            } else if direction == Direction::Up && neighbour_is(env.b.bamboo) {
                default_of(env, env.b.bamboo)
            } else {
                state
            }
        }
        Kind::ChorusFlower => {
            tick_if(region, pos, block, |r| {
                direction != Direction::Up && !can_survive(r, state, pos)
            });
            state
        }
        Kind::ChorusPlant => {
            if !can_survive(region, state, pos) {
                region.schedule_block_tick(pos, block);
                return state;
            }
            let connects = neighbour_is(block)
                || neighbour_is(env.b.chorus_flower)
                || direction == Direction::Down && env.t.supports_chorus_plant.contains(neighbour);
            set_bool(blocks, state, direction.name(), connects)
        }
        Kind::GrowingHead | Kind::GrowingBody => {
            growing_plant(region, kind, state, pos, direction, neighbour)
        }
        Kind::HangingMoss => {
            tick_if(region, pos, block, |r| !can_survive(r, state, pos));
            set_bool(blocks, state, "tip", !region.is(pos.below(), block))
        }
        Kind::HangingRoots => {
            if direction == Direction::Up && !can_survive(region, state, pos) {
                return AIR;
            }
            waterlogged_tick(region, state, pos);
            state
        }
        Kind::Vine => {
            if direction == Direction::Down {
                return state;
            }
            let updated = vine_updated_state(region, state, pos);
            keep_if(vine_has_faces(blocks, updated), updated)
        }
        Kind::Multiface => {
            waterlogged_tick(region, state, pos);
            let has_faces = |s| Direction::ALL.iter().any(|d| is_true(blocks, s, d.name()));
            let lost = is_true(blocks, state, direction.name())
                && !can_attach_to(region, direction, pos.relative(direction, 1));
            let kept = if lost {
                set_bool(blocks, state, direction.name(), false)
            } else {
                state
            };
            keep_if(has_faces(kept), kept)
        }
        Kind::MossyCarpet => {
            if !mossy_can_survive(region, state, pos) {
                return AIR;
            }
            let updated = mossy_updated_state(region, state, pos, false);
            keep_if(mossy_has_faces(blocks, updated), updated)
        }
        Kind::Snowy if direction == Direction::Up => {
            set_bool(blocks, state, "snowy", env.t.snow.contains(neighbour))
        }
        Kind::Snowy => state,
        Kind::HugeMushroom if neighbour_is(block) => set_bool(blocks, state, direction.name(), false),
        Kind::HugeMushroom => state,
        Kind::Leaves => {
            waterlogged_tick(region, state, pos);
            let from_neighbour = leaf_distance(env, neighbour).unwrap_or(7) + 1;
            let own = int_prop(blocks, state, "distance").unwrap_or(7);
            // Up to 26.3 only a correct distance next to a log needs no tick.
            let settled = own == from_neighbour && (from_neighbour == 1 || env.version >= McVersion::V26_4);
            tick_if(region, pos, block, |_| !settled);
            state
        }
        Kind::Liquid => {
            let f = blocks.flags(state);
            if f.is_fluid_source() || blocks.flags(neighbour).is_fluid_source() {
                region.schedule_fluid_tick(pos, f.fluid());
            }
            let column_base = env.t.enables_bubble_column_drag_down.contains(neighbour)
                || env.t.enables_bubble_column_push_up.contains(neighbour);
            tick_if(region, pos, block, |_| {
                direction == Direction::Down && column_base && bubbles_can_occupy(env, state)
            });
            state
        }
        Kind::BubbleColumn => {
            region.schedule_fluid_tick(pos, Fluid::Water);
            tick_if(region, pos, block, |r| {
                !can_survive(r, state, pos)
                    || direction == Direction::Down
                    || direction == Direction::Up && bubbles_can_occupy(env, neighbour)
            });
            state
        }
        Kind::CoralBlock => {
            schedule_coral_death(region, pos, block);
            state
        }
        Kind::PotentSulfur => potent_sulfur(region, state, pos),
        Kind::Speleothem => speleothem(region, state, pos, direction),
        Kind::Farmland | Kind::Path => {
            tick_if(region, pos, block, |r| {
                direction == Direction::Up && !can_survive(r, state, pos)
            });
            state
        }
        Kind::Fire => {
            if !can_survive(region, state, pos) {
                return AIR;
            }
            fire_state(region, state, pos)
        }
        Kind::SoulFire => keep_if(can_survive(region, state, pos), default_of(env, block)),
        Kind::NetherPortal => {
            let axis = if prop(blocks, state, "axis") == Some("z") {
                Axis::Z
            } else {
                Axis::X
            };
            let across = !vertical && direction.axis() != axis;
            keep_if(
                across || neighbour_is(block) || portal_is_complete(region, pos, axis),
                state,
            )
        }
        Kind::AlwaysTick => {
            region.schedule_block_tick(pos, block);
            state
        }
        Kind::Scaffolding => {
            waterlogged_tick(region, state, pos);
            region.schedule_block_tick(pos, block);
            state
        }
        Kind::ConcretePowder => {
            let touches_water = Direction::ALL.into_iter().any(|d| {
                let beside = blocks.flags(region.get(pos.relative(d, 1)));
                // Water below only counts when the powder itself is in water.
                (d != Direction::Down || region.flags(pos).is_water_fluid())
                    && beside.is_water_fluid()
                    && !beside.is_face_sturdy(d.opposite() as usize)
            });
            if touches_water {
                let powder = &blocks.block(block).name;
                let concrete = powder.path().trim_end_matches("_powder");
                return blocks.vanilla_default(concrete);
            }
            region.schedule_block_tick(pos, block);
            state
        }
        Kind::Stairs | Kind::CrossCollision | Kind::Fence | Kind::Wall => {
            waterlogged_tick(region, state, pos);
            connections::connect(region, kind, state, pos, direction, neighbour)
        }
        Kind::FenceGate => {
            if facing(blocks, state).clockwise().axis() != direction.axis() {
                return state;
            }
            let other = region.get(pos.relative(direction.opposite(), 1));
            let in_wall = env.t.walls.contains(neighbour) || env.t.walls.contains(other);
            set_bool(blocks, state, "in_wall", in_wall)
        }
        Kind::Door => {
            let half = prop(blocks, state, "half").unwrap_or("lower");
            let lower = half == "lower";
            if !vertical || lower != (direction == Direction::Up) {
                let falls = lower && direction == Direction::Down && !can_survive(region, state, pos);
                keep_if(!falls, state)
            } else if has_class(env, neighbour, class_bits::DOOR)
                && prop(blocks, neighbour, "half") != Some(half)
            {
                set_prop(blocks, neighbour, "half", half)
            } else {
                AIR
            }
        }
        Kind::Bed => {
            let part = prop(blocks, state, "part");
            let toward_other = if part == Some("foot") {
                facing(blocks, state)
            } else {
                facing(blocks, state).opposite()
            };
            if direction != toward_other {
                state
            } else if neighbour_is(block) && prop(blocks, neighbour, "part") != part {
                set_bool(blocks, state, "occupied", is_true(blocks, neighbour, "occupied"))
            } else {
                AIR
            }
        }
        Kind::Bell => bell(region, state, pos, direction, neighbour),
        Kind::Beehive => {
            if neighbour_is(env.b.fire) {
                // Bees would flee; looking for them is what vanilla's `getBlockEntity` leaves behind.
                region.block_entity(pos);
            }
            state
        }
        Kind::Campfire => {
            waterlogged_tick(region, state, pos);
            if direction == Direction::Down {
                set_bool(blocks, state, "signal_fire", neighbour_is(env.b.hay_block))
            } else {
                state
            }
        }
        Kind::Chest | Kind::CopperChest => {
            waterlogged_tick(region, state, pos);
            connections::chest(env, kind, state, direction, neighbour)
        }
        Kind::Jukebox => {
            // `JukeboxBlockEntity.isInPlaylistMode`.
            let above = region.get(pos.above());
            let has_entity = region.block_entity(pos.above()).is_some();
            let playlist = has_entity
                && env.behaviours.tags.jukebox_containers.contains(above)
                && prop(blocks, above, "type").is_none_or(|t| t == "single");
            set_bool(blocks, state, "playlist_mode", playlist)
        }
        Kind::NoteBlock => {
            if !vertical {
                return state;
            }
            let instrument = |p| blocks.instrument(region.block_of(p));
            let above = instrument(pos.above());
            let below = instrument(pos.below());
            let played = if plays_from_above(above) {
                above
            } else if plays_from_above(below) {
                "harp"
            } else {
                below
            };
            set_prop(blocks, state, "instrument", played)
        }
        Kind::Observer => {
            tick_if(region, pos, block, |_| {
                direction == facing(blocks, state) && !is_true(blocks, state, "powered")
            });
            state
        }
        Kind::PistonHead => {
            let base = facing(blocks, state).opposite();
            keep_if(direction != base || can_survive(region, state, pos), state)
        }
        Kind::RedstoneWire => redstone::wire(region, state, pos, direction, neighbour),
        Kind::Repeater => {
            if direction == Direction::Down && !Hold::Rigid.is_met(env, neighbour, direction) {
                AIR
            } else if direction.axis() != facing(blocks, state).axis() {
                let locked = redstone::repeater_is_locked(region, state, pos);
                set_bool(blocks, state, "locked", locked)
            } else {
                state
            }
        }
        Kind::TripWire => {
            if vertical {
                return state;
            }
            let connects = neighbour_is(block)
                || neighbour_is(env.b.tripwire_hook) && facing(blocks, neighbour) == direction.opposite();
            set_bool(blocks, state, direction.name(), connects)
        }
    }
}

fn keep_if(keep: bool, state: BlockState) -> BlockState {
    if keep { state } else { AIR }
}

fn tick_if(region: &mut Region, pos: BlockPos, block: BlockId, needed: impl FnOnce(&Region) -> bool) {
    if needed(region) {
        region.schedule_block_tick(pos, block);
    }
}

/// `tryScheduleDieTick` / `CoralBlock.updateShape`: the delay is drawn even though chunks do not keep it.
fn schedule_coral_death(region: &mut Region, pos: BlockPos, block: BlockId) {
    let wet = Direction::ALL
        .into_iter()
        .any(|d| region.flags(pos.relative(d, 1)).is_water_fluid());
    if !wet {
        region.random.next_int_bounded(40);
        region.schedule_block_tick(pos, block);
    }
}

/// `LiquidBlock.shouldBubbleColumnOccupy` for a liquid block.
fn bubbles_can_occupy(env: &FeatureEnv, state: BlockState) -> bool {
    let f = env.blocks.flags(state);
    env.behaviours.kind(env.blocks.block_of(state)) == Kind::Liquid
        && f.is_fluid_source()
        && env.behaviours.tags.bubble_column_fluids.contains(&f.fluid())
}

/// `NoteBlockInstrument.worksAboveNoteBlock`: mob heads.
fn plays_from_above(instrument: &str) -> bool {
    matches!(
        instrument,
        "zombie" | "skeleton" | "creeper" | "dragon" | "wither_skeleton" | "piglin" | "custom_head"
    )
}

/// `GrowingPlantHeadBlock.updateShape` / `GrowingPlantBodyBlock.updateShape`.
fn growing_plant(
    region: &mut Region,
    kind: Kind,
    state: BlockState,
    pos: BlockPos,
    direction: Direction,
    neighbour: BlockState,
) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let block = blocks.block_of(state);
    let plant = GrowingPlant::of(env, block);
    let is_plant = |s: BlockState| [plant.head, plant.body].contains(&blocks.block_of(s));
    let supported = direction != plant.direction.opposite() || can_survive(region, state, pos);
    if !supported {
        region.schedule_block_tick(pos, block);
    }
    // Berries carry over between the two blocks of cave vines.
    let convert = |to: BlockState| match prop(blocks, state, "berries") {
        Some(berries) => set_prop(blocks, to, "berries", berries),
        None => to,
    };
    let grown_over = direction == plant.direction && is_plant(neighbour);
    if kind == Kind::GrowingBody {
        if direction == plant.direction && !grown_over {
            let age = region.random.next_int_bounded(25).to_string();
            return convert(set_prop(blocks, default_of(env, plant.head), "age", &age));
        }
    } else if grown_over
        || direction == plant.direction.opposite()
            && supported
            && is_plant(region.get(pos.relative(plant.direction, 1)))
    {
        return convert(default_of(env, plant.body));
    }
    if plant.head == env.b.kelp {
        region.schedule_fluid_tick(pos, Fluid::Water);
    }
    state
}

/// `PotentSulfurBlock.validBlockState`.
fn potent_sulfur(region: &mut Region, state: BlockState, pos: BlockPos) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let tags = &env.behaviours.tags;
    let above = region.flags(pos.above());
    let below = region.get(pos.below());
    let f = blocks.flags(below);
    let steady = !f.has_fluid() || f.is_fluid_source();
    let current = prop(blocks, state, "potent_sulfur_state");
    let next = if !(above.is_water_fluid() && above.is_fluid_source()) {
        "dry"
    } else if tags.continuous_geyser.contains(below) && steady {
        "continuous"
    } else if tags.periodic_geyser.contains(below) && steady {
        if !matches!(current, Some("erupting" | "dormant"))
            && let Some(entity) = region.block_entity(pos)
        {
            entity.insert("countdown", -1i32);
        }
        if current == Some("erupting") {
            "erupting"
        } else {
            "dormant"
        }
    } else {
        "wet"
    };
    set_prop(blocks, state, "potent_sulfur_state", next)
}

/// `SpeleothemBlock.updateShape`.
fn speleothem(region: &mut Region, state: BlockState, pos: BlockPos, direction: Direction) -> BlockState {
    waterlogged_tick(region, state, pos);
    let env = region.env;
    let blocks = &env.blocks;
    let block = blocks.block_of(state);
    let tip = tip_direction(blocks, state);
    if direction.axis() != Axis::Y || tip == Direction::Down && region.has_block_tick(pos, block) {
        return state;
    }
    if direction == tip.opposite() && !can_survive(region, state, pos) {
        region.schedule_block_tick(pos, block);
        return state;
    }
    // `calculateSpeleothemThickness`.
    let thickness = |s| prop(blocks, s, "thickness");
    let front = region.get(pos.relative(tip, 1));
    let next = if is_speleothem(env, front, tip.opposite()) && blocks.block_of(front) == block {
        if thickness(state) == Some("tip_merge") || thickness(front) == Some("tip_merge") {
            "tip_merge"
        } else {
            "tip"
        }
    } else if !is_speleothem(env, front, tip) {
        "tip"
    } else if matches!(thickness(front), Some("tip" | "tip_merge")) {
        "frustum"
    } else if is_speleothem(env, region.get(pos.relative(tip.opposite(), 1)), tip) {
        "middle"
    } else {
        "base"
    };
    set_prop(blocks, state, "thickness", next)
}

/// `FireBlock.getStateWithAge`.
fn fire_state(region: &Region, state: BlockState, pos: BlockPos) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let below = region.get(pos.below());
    if env.behaviours.tags.soul_fire_base.contains(below) {
        return default_of(env, env.b.soul_fire);
    }
    let mut fire = default_of(env, env.b.fire);
    if !blocks.flags(below).can_burn() && !is_face_sturdy(env, below, Direction::Up) {
        for d in Direction::ALL.into_iter().filter(|d| *d != Direction::Down) {
            let burns = region.flags(pos.relative(d, 1)).can_burn();
            fire = set_bool(blocks, fire, d.name(), burns);
        }
    }
    copy_age(blocks, fire, state)
}

fn copy_age(blocks: &BlockRegistry, to: BlockState, from: BlockState) -> BlockState {
    set_prop(blocks, to, "age", prop(blocks, from, "age").unwrap_or("0"))
}

/// `BellBlock.updateShape`.
fn bell(
    region: &Region,
    state: BlockState,
    pos: BlockPos,
    direction: Direction,
    neighbour: BlockState,
) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let attachment = prop(blocks, state, "attachment");
    let support = bell_support(blocks, state);
    let double = attachment == Some("double_wall");
    if direction == support && !double && !can_survive(region, state, pos) {
        return AIR;
    }
    let front = facing(blocks, state);
    if direction.axis() == front.axis() {
        if double && !is_face_sturdy(env, neighbour, direction) {
            let single = set_prop(blocks, state, "attachment", "single_wall");
            return set_prop(blocks, single, "facing", direction.opposite().name());
        }
        if attachment == Some("single_wall")
            && direction == support.opposite()
            && is_face_sturdy(env, neighbour, front)
        {
            return set_prop(blocks, state, "attachment", "double_wall");
        }
    }
    state
}

/// `PortalShape.findAnyShape(level, pos, axis).isComplete()`.
fn portal_is_complete(region: &Region, mut pos: BlockPos, axis: Axis) -> bool {
    const MAX: i32 = 21;
    let env = region.env;
    let is_portal = |p| region.is(p, env.b.nether_portal);
    let is_frame = |p| env.behaviours.tags.portal_frame.contains(region.get(p));
    let is_empty = |p| {
        let s = region.get(p);
        env.blocks.flags(s).is_air() || env.t.fire.contains(s) || is_portal(p)
    };
    // `getDistanceUntilEdgeAboveFrame`: free blocks over a frame up to the frame's side.
    let distance_to_edge = |from: BlockPos, d: Direction| {
        (0..=MAX)
            .map(|i| (i, from.relative(d, i)))
            .find(|(_, p)| !is_empty(*p) || !is_frame(p.below()))
            .filter(|(_, p)| !is_empty(*p) && is_frame(*p))
            .map_or(0, |(i, _)| i)
    };
    let right = if axis == Axis::X {
        Direction::West
    } else {
        Direction::South
    };
    let min_y = region.min_y().max(pos.y - MAX);
    while pos.y > min_y && is_empty(pos.below()) {
        pos = pos.below();
    }
    let edge = distance_to_edge(pos, right.opposite()) - 1;
    if edge < 0 {
        return false;
    }
    let corner = pos.relative(right.opposite(), edge);
    let width = distance_to_edge(corner, right);
    if !(2..=MAX).contains(&width) {
        return false;
    }
    let at = |i: i32, y: i32| corner.relative(right, i).relative(Direction::Up, y);
    let mut portals = 0;
    let mut height = 0;
    'rows: while height < MAX {
        if !is_frame(at(-1, height)) || !is_frame(at(width, height)) {
            break;
        }
        for i in 0..width {
            if !is_empty(at(i, height)) {
                break 'rows;
            }
            portals += is_portal(at(i, height)) as i32;
        }
        height += 1;
    }
    height >= 3 && (0..width).all(|i| is_frame(at(i, height))) && portals == width * height
}
