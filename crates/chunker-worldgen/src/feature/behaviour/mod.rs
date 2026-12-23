//! Block behaviour used during worldgen: `canSurvive`, `updateShape`, post-processing positions and
//! fresh block entities.
//!
//! What vanilla spreads over a hundred block classes is one [`Kind`] per block here, found through the
//! block's class chain like Java finds the overriding method: the most specific listed class wins.

mod block_entity;
mod carpet;
mod connections;
mod redstone;
mod survival;
mod update;

use std::sync::Arc;

use anyhow::Result;
use chunker_data::Identifier;
use chunker_data::McVersion;
use chunker_data::blocks::{BlockId, BlockRegistry, BlockState, Fluid};

use super::{FeatureEnv, Region};
use crate::block_set::StateSet;
use crate::registry::WorldgenRegistries;
use crate::structure::geom::{BlockPos, Direction};

pub use block_entity::{
    beehive_occupant, is_randomizable_container, load_block_entity, new_block_entity, set_spawner_entity,
};
pub use carpet::place_mossy_carpet;
pub use survival::{can_attach_to, can_survive};
pub use update::update_shape;

/// Where the block is that an [`Attachment`] holds on to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
    /// Opposite `facing` (wall torches, ladders).
    Behind,
    /// Toward `facing` (cocoa).
    Front,
    /// `face` and `facing` of levers and buttons.
    Face,
    /// `hanging` of lanterns.
    Hanging,
}

/// What an [`Attachment`] needs from that block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// `isFaceSturdy` (full support).
    Full,
    /// `canSupportCenter`.
    Center,
    /// `canSupportRigidBlock`.
    Rigid,
    RigidOrCenter,
    /// `isSolid`.
    Solid,
    /// `#supports_cocoa`.
    Cocoa,
}

/// The water tick of a waterlogged block that may fall off in the same update.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaterTick {
    Always,
    /// Not when the update removes the block.
    IfKept,
}

/// A block that goes away when the block it holds on to no longer supports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attachment {
    pub side: Side,
    pub hold: Hold,
    pub water: WaterTick,
    /// Living coral: schedules its death out of water.
    pub coral: bool,
}

/// Behaviour family of a block (most specific vanilla class that matters for worldgen).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// No reaction besides the water tick of waterlogged blocks.
    Default,
    Attached(Attachment),
    /// Needs support below when placed, but does not react to losing it (rails, candles).
    Standing(Hold),
    /// `VegetationBlock`: `canSurvive` is `mayPlaceOn(below)`, removed when it cannot survive.
    Vegetation,
    /// `CropBlock`: vegetation that needs light.
    Crop,
    PitcherCrop,
    AttachedStem,
    /// `SeagrassBlock`: vegetation that schedules a water tick when it stays.
    Seagrass,
    /// `SeaPickleBlock`.
    SeaPickle,
    /// `MangrovePropaguleBlock` (hanging ones need supporting leaves above).
    Propagule,
    /// `LeafLitterBlock`: needs a sturdy top face below.
    LeafLitter,
    Mushroom,
    DoublePlant,
    /// `TallSeagrassBlock`: double plant whose lower half needs full water.
    TallSeagrass,
    SmallDripleaf,
    BigDripleaf,
    BigDripleafStem,
    SugarCane,
    Cactus,
    Bamboo,
    BambooSapling,
    ChorusPlant,
    ChorusFlower,
    /// `GrowingPlantHeadBlock` / `GrowingPlantBodyBlock`: kelp, nether vines and cave vines.
    GrowingHead,
    GrowingBody,
    HangingMoss,
    /// `HangingRootsBlock`: needs a sturdy bottom face above.
    HangingRoots,
    Vine,
    /// `MultifaceBlock` (glow lichen, sculk veins, resin): faces need something to attach to.
    Multiface,
    Carpet,
    /// `MossyCarpetBlock` (pale moss carpets with side growth).
    MossyCarpet,
    Frogspawn,
    SnowLayer,
    Snowy,
    HugeMushroom,
    Leaves,
    Liquid,
    BubbleColumn,
    /// `CoralBlock`: schedules its death out of water.
    CoralBlock,
    PotentSulfur,
    Speleothem,
    /// `FarmlandBlock` and `PathBlock`: turn to dirt under a solid block.
    Farmland,
    Path,
    Fire,
    SoulFire,
    NetherPortal,
    /// Always schedules a tick (falling blocks, creaking hearts).
    AlwaysTick,
    ConcretePowder,
    Scaffolding,
    /// `StairBlock`: shape from the neighbouring stairs.
    Stairs,
    /// `IronBarsBlock` (bars and glass panes).
    CrossCollision,
    Fence,
    FenceGate,
    Wall,
    /// `DoorBlock`: halves copy each other.
    Door,
    Bed,
    Bell,
    Beehive,
    Campfire,
    /// `ChestBlock`: double chests connect and fall apart.
    Chest,
    /// `CopperChestBlock`: connects to every copper chest (`#copper_chests`).
    CopperChest,
    Jukebox,
    NoteBlock,
    Observer,
    PistonHead,
    RedstoneWire,
    Repeater,
    TripWire,
}

const fn attached(side: Side, hold: Hold) -> Kind {
    Kind::Attached(Attachment {
        side,
        hold,
        water: WaterTick::IfKept,
        coral: false,
    })
}

const fn attached_wet(side: Side, hold: Hold) -> Kind {
    Kind::Attached(Attachment {
        side,
        hold,
        water: WaterTick::Always,
        coral: false,
    })
}

const fn living_coral(side: Side) -> Kind {
    Kind::Attached(Attachment {
        side,
        hold: Hold::Full,
        water: WaterTick::IfKept,
        coral: true,
    })
}

/// Vanilla classes that override `canSurvive` or `updateShape`. A class that is missing here and only
/// schedules a water tick when waterlogged needs no entry.
const KINDS: &[(&str, Kind)] = &[
    ("Block", Kind::Default),
    // Held by one neighbour.
    ("BannerBlock", attached(Side::Below, Hold::Solid)),
    ("WallBannerBlock", attached(Side::Behind, Hold::Solid)),
    ("StandingSignBlock", attached(Side::Below, Hold::Solid)),
    ("WallSignBlock", attached(Side::Behind, Hold::Solid)),
    ("CeilingHangingSignBlock", attached(Side::Above, Hold::Center)),
    ("CakeBlock", attached(Side::Below, Hold::Solid)),
    ("CandleCakeBlock", attached(Side::Below, Hold::Solid)),
    (
        "BasePressurePlateBlock",
        attached(Side::Below, Hold::RigidOrCenter),
    ),
    ("BaseTorchBlock", attached(Side::Below, Hold::Center)),
    ("WallTorchBlock", attached(Side::Behind, Hold::Full)),
    ("RedstoneWallTorchBlock", attached(Side::Behind, Hold::Full)),
    ("LanternBlock", attached_wet(Side::Hanging, Hold::Center)),
    ("LadderBlock", attached(Side::Behind, Hold::Full)),
    ("TripWireHookBlock", attached(Side::Behind, Hold::Full)),
    (
        "FaceAttachedHorizontalDirectionalBlock",
        attached(Side::Face, Hold::Full),
    ),
    ("GrindstoneBlock", Kind::Default),
    ("CocoaBlock", attached(Side::Front, Hold::Cocoa)),
    ("ShelfMushroomBlock", attached(Side::Behind, Hold::Full)),
    ("SporeBlossomBlock", attached(Side::Above, Hold::Center)),
    ("AmethystClusterBlock", attached_wet(Side::Behind, Hold::Full)),
    (
        "AbstractCrystalClusterBlock",
        attached_wet(Side::Behind, Hold::Full),
    ),
    ("BaseCoralPlantTypeBlock", attached_wet(Side::Below, Hold::Full)),
    ("BaseCoralWallFanBlock", attached_wet(Side::Behind, Hold::Full)),
    ("CoralPlantBlock", living_coral(Side::Below)),
    ("CoralFanBlock", living_coral(Side::Below)),
    ("CoralWallFanBlock", living_coral(Side::Behind)),
    ("ComparatorBlock", attached(Side::Below, Hold::Rigid)),
    ("BaseRailBlock", Kind::Standing(Hold::Rigid)),
    ("CandleBlock", Kind::Standing(Hold::Center)),
    // Plants.
    ("VegetationBlock", Kind::Vegetation),
    ("CropBlock", Kind::Crop),
    ("PitcherCropBlock", Kind::PitcherCrop),
    ("AttachedStemBlock", Kind::AttachedStem),
    ("SeagrassBlock", Kind::Seagrass),
    ("SeaPickleBlock", Kind::SeaPickle),
    ("MangrovePropaguleBlock", Kind::Propagule),
    ("LeafLitterBlock", Kind::LeafLitter),
    ("MushroomBlock", Kind::Mushroom),
    ("DoublePlantBlock", Kind::DoublePlant),
    ("TallSeagrassBlock", Kind::TallSeagrass),
    ("SmallDripleafBlock", Kind::SmallDripleaf),
    ("BigDripleafBlock", Kind::BigDripleaf),
    ("BigDripleafStemBlock", Kind::BigDripleafStem),
    ("SugarCaneBlock", Kind::SugarCane),
    ("CactusBlock", Kind::Cactus),
    ("BambooStalkBlock", Kind::Bamboo),
    ("BambooSaplingBlock", Kind::BambooSapling),
    ("ChorusPlantBlock", Kind::ChorusPlant),
    ("ChorusFlowerBlock", Kind::ChorusFlower),
    ("GrowingPlantHeadBlock", Kind::GrowingHead),
    ("GrowingPlantBodyBlock", Kind::GrowingBody),
    ("HangingMossBlock", Kind::HangingMoss),
    ("HangingRootsBlock", Kind::HangingRoots),
    ("VineBlock", Kind::Vine),
    ("MultifaceBlock", Kind::Multiface),
    ("CarpetBlock", Kind::Carpet),
    ("MossyCarpetBlock", Kind::MossyCarpet),
    ("FrogspawnBlock", Kind::Frogspawn),
    ("HugeMushroomBlock", Kind::HugeMushroom),
    ("LeavesBlock", Kind::Leaves),
    ("CoralBlock", Kind::CoralBlock),
    // Terrain.
    ("SnowLayerBlock", Kind::SnowLayer),
    ("SnowyBlock", Kind::Snowy),
    ("LiquidBlock", Kind::Liquid),
    ("BubbleColumnBlock", Kind::BubbleColumn),
    ("PotentSulfurBlock", Kind::PotentSulfur),
    ("SpeleothemBlock", Kind::Speleothem),
    ("FarmlandBlock", Kind::Farmland),
    ("PathBlock", Kind::Path),
    ("FireBlock", Kind::Fire),
    ("SoulFireBlock", Kind::SoulFire),
    ("NetherPortalBlock", Kind::NetherPortal),
    ("FallingBlock", Kind::AlwaysTick),
    ("BrushableBlock", Kind::AlwaysTick),
    ("CreakingHeartBlock", Kind::AlwaysTick),
    ("ConcretePowderBlock", Kind::ConcretePowder),
    // Building blocks.
    ("ScaffoldingBlock", Kind::Scaffolding),
    ("StairBlock", Kind::Stairs),
    ("IronBarsBlock", Kind::CrossCollision),
    ("FenceBlock", Kind::Fence),
    ("FenceGateBlock", Kind::FenceGate),
    ("WallBlock", Kind::Wall),
    ("DoorBlock", Kind::Door),
    ("AbstractBedBlock", Kind::Bed),
    ("BellBlock", Kind::Bell),
    ("BeehiveBlock", Kind::Beehive),
    ("CampfireBlock", Kind::Campfire),
    ("ChestBlock", Kind::Chest),
    ("CopperChestBlock", Kind::CopperChest),
    ("JukeboxBlock", Kind::Jukebox),
    ("NoteBlock", Kind::NoteBlock),
    ("ObserverBlock", Kind::Observer),
    ("PistonHeadBlock", Kind::PistonHead),
    ("RedstoneWireBlock", Kind::RedstoneWire),
    ("RepeaterBlock", Kind::Repeater),
    ("TripWireBlock", Kind::TripWire),
];

/// `mayPlaceOn(belowState, level, belowPos)`.
#[derive(Clone)]
pub enum Support {
    None,
    Tag(Arc<StateSet>),
    /// Mushrooms: `isSolidRender`.
    SolidRender,
    /// Seagrass: sturdy top face and not in `#cannot_support_seagrass`.
    SturdyUpExcept(Arc<StateSet>),
    /// Cactus flowers: the tag or a top face that supports its center.
    CenterOr(Arc<StateSet>),
    /// Lily pads: supporting fluid (or block) with no fluid above.
    LilyPad {
        fluids: Vec<Fluid>,
        blocks: Arc<StateSet>,
    },
    /// Sea pickles: a collision top face or a sturdy top face.
    SeaPickle,
    /// Small dripleaves: their own tag, in water that of all vegetation.
    SmallDripleaf {
        dry: Arc<StateSet>,
        wet: Arc<StateSet>,
    },
}

/// `VegetationBlock.mayPlaceOn` overrides: class and tag.
const PLANT_TAGS: &[(&str, &str)] = &[
    ("VegetationBlock", "supports_vegetation"),
    ("AzaleaBlock", "supports_azalea"),
    ("DryVegetationBlock", "supports_dry_vegetation"),
    ("WitherRoseBlock", "supports_wither_rose"),
    ("NetherSproutsBlock", "supports_nether_sprouts"),
    ("NetherWartBlock", "supports_nether_wart"),
    ("CropBlock", "supports_crops"),
    ("PitcherCropBlock", "supports_crops"),
    ("MangrovePropaguleBlock", "supports_mangrove_propagule"),
];

/// Tags of the reactions in this module.
struct Tags {
    big_dripleaf: Arc<StateSet>,
    cactus: Arc<StateSet>,
    chorus_flower: Arc<StateSet>,
    cocoa: Arc<StateSet>,
    frogspawn: Arc<StateSet>,
    maintains_farmland: Arc<StateSet>,
    portal_frame: Arc<StateSet>,
    speleothems: Arc<StateSet>,
    soul_fire_base: Arc<StateSet>,
    cannot_support_kelp: Arc<StateSet>,
    continuous_geyser: Arc<StateSet>,
    periodic_geyser: Arc<StateSet>,
    hanging_propagule: Arc<StateSet>,
    /// `#wall_side_shape_override` (26.4).
    wall_outline: Arc<StateSet>,
    /// `#jukebox_containers` (26.4).
    jukebox_containers: Arc<StateSet>,
    sugar_cane_fluids: Vec<Fluid>,
    frogspawn_fluids: Vec<Fluid>,
    bubble_column_fluids: Vec<Fluid>,
}

/// Per-block behaviour table of a world.
pub struct Behaviours {
    kinds: Vec<Kind>,
    supports: Vec<Support>,
    tags: Tags,
    /// Per block: `class_bits` flags.
    class_bits: Vec<u8>,
}

/// Class facts used by connection rules.
mod class_bits {
    pub const IRON_BARS: u8 = 1;
    pub const FENCE_GATE: u8 = 2;
    pub const WALL: u8 = 4;
    pub const LEAVES: u8 = 8;
    pub const STAIRS: u8 = 16;
    pub const DOOR: u8 = 32;
    pub const TRAPDOOR: u8 = 64;
}

/// The entry of the most specific class in a chain like `SaplingBlock>VegetationBlock>Block`.
fn of_class<T: Copy>(table: &[(&str, T)], chain: &str) -> Option<T> {
    chain
        .split('>')
        .find_map(|class| table.iter().find(|(c, _)| *c == class).map(|(_, v)| *v))
}

fn fluid_tag(reg: &WorldgenRegistries, name: &str) -> Result<Vec<Fluid>> {
    let fluids = reg
        .packs
        .resolve_tag("fluid", &Identifier::vanilla(name), &|i| {
            Fluid::from_id(&i.to_string()).is_some()
        })?
        .iter()
        .filter_map(|i| Fluid::from_id(&i.to_string()))
        .collect();
    Ok(super::registry::fluids_of(reg.version(), fluids))
}

impl Behaviours {
    pub fn load(reg: &WorldgenRegistries) -> Result<Self> {
        let blocks = &reg.blocks;
        let tag = |name: &str| reg.block_tag(&Identifier::vanilla(name));
        // Tags of 26.4 that older data packs lack.
        let new_tag = |name: &str| {
            if reg.version() >= McVersion::V26_4 {
                tag(name)
            } else {
                Ok(Arc::new(StateSet::empty(blocks)))
            }
        };
        let count = blocks.blocks().len();
        let mut kinds = Vec::with_capacity(count);
        let mut supports = Vec::with_capacity(count);
        let mut bits = Vec::with_capacity(count);
        for (i, info) in blocks.blocks().iter().enumerate() {
            let id = BlockId(i as u16);
            let has = |c: &str| blocks.is_instance(id, c);
            let name = info.name.path();
            let chain = blocks.class_chain(id);
            kinds.push(of_class(KINDS, chain).unwrap_or(Kind::Default));
            supports.push(if !has("VegetationBlock") {
                Support::None
            } else if has("NetherRootsBlock") || has("NetherFungusBlock") {
                Support::Tag(tag(&format!("supports_{name}"))?)
            } else if has("StemBlock") || has("AttachedStemBlock") {
                Support::Tag(tag(&format!(
                    "supports_{}",
                    name.trim_start_matches("attached_")
                ))?)
            } else if has("SeagrassBlock") || has("TallSeagrassBlock") {
                Support::SturdyUpExcept(tag("cannot_support_seagrass")?)
            } else if has("LilyPadBlock") {
                Support::LilyPad {
                    fluids: fluid_tag(reg, "supports_lily_pad")?,
                    blocks: tag("supports_lily_pad")?,
                }
            } else if has("CactusFlowerBlock") {
                Support::CenterOr(tag("support_override_cactus_flower")?)
            } else if has("SmallDripleafBlock") {
                Support::SmallDripleaf {
                    dry: tag("supports_small_dripleaf")?,
                    wet: tag("supports_vegetation")?,
                }
            } else if has("SeaPickleBlock") {
                Support::SeaPickle
            } else if has("MushroomBlock") {
                Support::SolidRender
            } else {
                Support::Tag(tag(of_class(PLANT_TAGS, chain).unwrap_or("supports_vegetation"))?)
            });
            bits.push(
                [
                    ("IronBarsBlock", class_bits::IRON_BARS),
                    ("FenceGateBlock", class_bits::FENCE_GATE),
                    ("WallBlock", class_bits::WALL),
                    ("LeavesBlock", class_bits::LEAVES),
                    ("StairBlock", class_bits::STAIRS),
                    ("DoorBlock", class_bits::DOOR),
                    ("TrapDoorBlock", class_bits::TRAPDOOR),
                ]
                .iter()
                .filter(|(class, _)| has(class))
                .fold(0, |bits, (_, bit)| bits | bit),
            );
        }
        Ok(Self {
            kinds,
            supports,
            class_bits: bits,
            tags: Tags {
                big_dripleaf: tag("supports_big_dripleaf")?,
                cactus: tag("supports_cactus")?,
                chorus_flower: tag("supports_chorus_flower")?,
                cocoa: tag("supports_cocoa")?,
                frogspawn: tag("supports_frogspawn")?,
                maintains_farmland: tag("maintains_farmland")?,
                portal_frame: tag("nether_portal_frame")?,
                speleothems: tag("speleothems")?,
                soul_fire_base: tag("soul_fire_base_blocks")?,
                cannot_support_kelp: tag("cannot_support_kelp")?,
                continuous_geyser: tag("causes_continuous_geyser_eruptions")?,
                periodic_geyser: tag("causes_periodic_geyser_eruptions")?,
                hanging_propagule: tag("supports_hanging_mangrove_propagule")?,
                wall_outline: new_tag("wall_side_shape_override")?,
                jukebox_containers: new_tag("jukebox_containers")?,
                sugar_cane_fluids: fluid_tag(reg, "supports_sugar_cane_adjacently")?,
                frogspawn_fluids: fluid_tag(reg, "supports_frogspawn")?,
                bubble_column_fluids: fluid_tag(reg, "bubble_column_can_occupy")?,
            },
        })
    }

    #[inline]
    pub fn kind(&self, block: BlockId) -> Kind {
        self.kinds[block.0 as usize]
    }
}

/// `isFaceSturdy(level, pos, direction)` (full support).
pub fn is_face_sturdy(env: &FeatureEnv, state: BlockState, d: Direction) -> bool {
    env.blocks.flags(state).is_face_sturdy(d as usize)
}

/// `BlockBehaviour.Properties.postProcess`: mushrooms mark themselves, soul sand and magma the block above.
pub fn post_process_pos(env: &FeatureEnv, state: BlockState, p: BlockPos) -> Option<BlockPos> {
    let b = &env.b;
    let block = env.blocks.block_of(state);
    if block == b.brown_mushroom || block == b.red_mushroom {
        Some(p)
    } else if block == b.soul_sand || block == b.magma_block {
        Some(p.above())
    } else {
        None
    }
}

/// `LeavesBlock.getOptionalDistanceAt`.
pub fn leaf_distance(env: &FeatureEnv, state: BlockState) -> Option<i32> {
    if env.t.prevents_nearby_leaf_decay.contains(state) {
        Some(0)
    } else {
        int_prop(&env.blocks, state, "distance")
    }
}

fn prop<'a>(blocks: &'a BlockRegistry, state: BlockState, name: &str) -> Option<&'a str> {
    blocks.get_property(state, name)
}

/// A boolean property that is there and true.
fn is_true(blocks: &BlockRegistry, state: BlockState, name: &str) -> bool {
    prop(blocks, state, name) == Some("true")
}

fn int_prop(blocks: &BlockRegistry, state: BlockState, name: &str) -> Option<i32> {
    prop(blocks, state, name).and_then(|v| v.parse().ok())
}

/// The `facing` property (north for a state without one).
fn facing(blocks: &BlockRegistry, state: BlockState) -> Direction {
    prop(blocks, state, "facing")
        .and_then(Direction::by_name)
        .unwrap_or(Direction::North)
}

fn set_prop(blocks: &BlockRegistry, state: BlockState, name: &str, value: &str) -> BlockState {
    blocks.with_property(state, name, value).unwrap_or(state)
}

fn set_bool(blocks: &BlockRegistry, state: BlockState, name: &str, value: bool) -> BlockState {
    set_prop(blocks, state, name, if value { "true" } else { "false" })
}

fn has_class(env: &FeatureEnv, state: BlockState, bit: u8) -> bool {
    env.behaviours.class_bits[env.blocks.block_of(state).0 as usize] & bit != 0
}

/// The default state of a block by id.
fn default_of(env: &FeatureEnv, block: BlockId) -> BlockState {
    env.blocks.block(block).default_state
}

/// `scheduleTick(pos, Fluids.WATER, ..)` of waterlogged blocks.
fn waterlogged_tick(region: &mut Region, state: BlockState, pos: BlockPos) {
    if is_true(&region.env.blocks, state, "waterlogged") {
        region.schedule_fluid_tick(pos, Fluid::Water);
    }
}
