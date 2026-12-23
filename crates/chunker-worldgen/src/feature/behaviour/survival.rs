//! `BlockState.canSurvive`.

use chunker_data::McVersion;
use chunker_data::blocks::{BlockId, BlockRegistry, BlockState, Fluid};

use super::carpet::mossy_can_survive;
use super::{
    Attachment, Hold, Kind, Side, Support, class_bits, facing, has_class, int_prop, is_face_sturdy, is_true,
    prop,
};
use crate::feature::{FeatureEnv, Region};
use crate::structure::geom::{BlockPos, Direction};

/// `mayPlaceOn(below)` of a block.
fn may_place_on(region: &Region, block: BlockId, below_pos: BlockPos) -> bool {
    let env = region.env;
    let below = region.get(below_pos);
    let f = env.blocks.flags(below);
    match &env.behaviours.supports[block.0 as usize] {
        Support::None => true,
        Support::Tag(t) => t.contains(below),
        Support::SolidRender => f.is_solid_render(),
        Support::SturdyUpExcept(t) => f.is_face_sturdy(1) && !t.contains(below),
        Support::CenterOr(t) => t.contains(below) || f.is_sturdy_center_up(),
        Support::LilyPad { fluids, blocks } => {
            (holds_in_fluid(env, fluids, below) || blocks.contains(below))
                && region.fluid(below_pos.above()) == Fluid::Empty
        }
        Support::SeaPickle => f.collision_face_up_nonempty() || f.is_face_sturdy(1),
        Support::SmallDripleaf { dry, wet } => {
            let here = region.flags(below_pos.above());
            dry.contains(below) || here.is_water_fluid() && here.is_fluid_source() && wet.contains(below)
        }
    }
}

/// A fluid of the tag carries plants on it; since 26.4 only its source blocks do.
fn holds_in_fluid(env: &FeatureEnv, fluids: &[Fluid], state: BlockState) -> bool {
    let f = env.blocks.flags(state);
    fluids.contains(&f.fluid()) && (f.is_fluid_source() || env.version < McVersion::V26_4)
}

impl Attachment {
    /// The direction of the block this one holds on to.
    pub(super) fn direction(self, blocks: &BlockRegistry, state: BlockState) -> Direction {
        match self.side {
            Side::Below => Direction::Down,
            Side::Above => Direction::Up,
            Side::Behind => facing(blocks, state).opposite(),
            Side::Front => facing(blocks, state),
            Side::Face => match prop(blocks, state, "face") {
                Some("ceiling") => Direction::Up,
                Some("floor") => Direction::Down,
                _ => facing(blocks, state).opposite(),
            },
            Side::Hanging if is_true(blocks, state, "hanging") => Direction::Up,
            Side::Hanging => Direction::Down,
        }
    }
}

impl Hold {
    /// Whether `support`, which lies in direction `toward`, holds the block.
    pub(super) fn is_met(self, env: &FeatureEnv, support: BlockState, toward: Direction) -> bool {
        let f = env.blocks.flags(support);
        match self {
            Hold::Full => f.is_face_sturdy(toward.opposite() as usize),
            Hold::Center if toward == Direction::Up => f.supports_center_down(),
            Hold::Center => f.is_sturdy_center_up(),
            Hold::Rigid => f.is_sturdy_rigid_up(),
            Hold::RigidOrCenter => f.is_sturdy_rigid_up() || f.is_sturdy_center_up(),
            Hold::Solid => f.is_solid(),
            Hold::Cocoa => env.behaviours.tags.cocoa.contains(support),
        }
    }
}

/// The two blocks of a `GrowingPlantBlock` and where it grows.
pub(super) struct GrowingPlant {
    pub head: BlockId,
    pub body: BlockId,
    pub direction: Direction,
}

impl GrowingPlant {
    pub fn of(env: &FeatureEnv, block: BlockId) -> Self {
        let b = &env.b;
        let (head, body, direction) = [
            (b.kelp, b.kelp_plant, Direction::Up),
            (b.twisting_vines, b.twisting_vines_plant, Direction::Up),
            (b.weeping_vines, b.weeping_vines_plant, Direction::Down),
        ]
        .into_iter()
        .find(|p| p.0 == block || p.1 == block)
        .unwrap_or((b.cave_vines, b.cave_vines_plant, Direction::Down));
        Self {
            head,
            body,
            direction,
        }
    }
}

/// `BlockState.canSurvive(level, pos)`.
pub fn can_survive(region: &Region, state: BlockState, pos: BlockPos) -> bool {
    let env = region.env;
    let blocks = &env.blocks;
    let block = blocks.block_of(state);
    let beh = &env.behaviours;
    let tags = &beh.tags;
    let get = |d: Direction| region.get(pos.relative(d, 1));
    let is = |s: BlockState, b: BlockId| blocks.block_of(s) == b;
    match beh.kind(block) {
        Kind::Default
        | Kind::Snowy
        | Kind::HugeMushroom
        | Kind::Leaves
        | Kind::Liquid
        | Kind::CoralBlock
        | Kind::PotentSulfur
        | Kind::NetherPortal
        | Kind::AlwaysTick
        | Kind::ConcretePowder
        | Kind::Stairs
        | Kind::CrossCollision
        | Kind::Fence
        | Kind::FenceGate
        | Kind::Wall
        | Kind::Bed
        | Kind::Beehive
        | Kind::Campfire
        | Kind::Chest
        | Kind::CopperChest
        | Kind::Jukebox
        | Kind::NoteBlock
        | Kind::Observer
        | Kind::TripWire => true,
        Kind::Attached(a) => {
            let d = a.direction(blocks, state);
            a.hold.is_met(env, get(d), d)
                // `SporeBlossomBlock` stays out of water.
                && !(block == env.b.spore_blossom && region.flags(pos).is_water_fluid())
        }
        Kind::Standing(hold) => hold.is_met(env, get(Direction::Down), Direction::Down),
        Kind::Door => {
            let below = get(Direction::Down);
            if prop(blocks, state, "half") == Some("lower") {
                is_face_sturdy(env, below, Direction::Up)
            } else {
                is(below, block)
            }
        }
        Kind::Vegetation | Kind::Seagrass | Kind::SeaPickle | Kind::AttachedStem => {
            may_place_on(region, block, pos.below())
        }
        Kind::Crop => region.raw_brightness(pos, 0) >= 8 && may_place_on(region, block, pos.below()),
        Kind::Propagule => {
            if is_true(blocks, state, "hanging") {
                tags.hanging_propagule.contains(get(Direction::Up))
            } else {
                may_place_on(region, block, pos.below())
            }
        }
        Kind::LeafLitter => is_face_sturdy(env, get(Direction::Down), Direction::Up),
        Kind::HangingRoots => is_face_sturdy(env, get(Direction::Up), Direction::Down),
        Kind::HangingMoss => {
            can_attach_to(region, Direction::Up, pos.above()) || is(get(Direction::Up), block)
        }
        Kind::Carpet => !region.is_empty_block(pos.below()),
        Kind::MossyCarpet => mossy_can_survive(region, state, pos),
        Kind::Bamboo | Kind::BambooSapling => env.t.supports_bamboo.contains(get(Direction::Down)),
        Kind::Vine => vine_has_faces(blocks, vine_updated_state(region, state, pos)),
        Kind::Multiface => {
            let mut faces = Direction::ALL
                .into_iter()
                .filter(|d| is_true(blocks, state, d.name()))
                .peekable();
            faces.peek().is_some() && faces.all(|d| can_attach_to(region, d, pos.relative(d, 1)))
        }
        Kind::DoublePlant | Kind::TallSeagrass | Kind::SmallDripleaf | Kind::PitcherCrop => {
            let kind = beh.kind(block);
            if prop(blocks, state, "half") == Some("upper") {
                let below = get(Direction::Down);
                return is(below, block) && prop(blocks, below, "half") == Some("lower");
            }
            let here = region.flags(pos);
            may_place_on(region, block, pos.below())
                && (kind != Kind::TallSeagrass || here.is_water_fluid() && here.fluid_amount() == 8)
                && (kind != Kind::PitcherCrop || region.raw_brightness(pos, 0) >= 8)
        }
        Kind::BigDripleaf => {
            let below = get(Direction::Down);
            is(below, block) || is(below, env.b.big_dripleaf_stem) || tags.big_dripleaf.contains(below)
        }
        Kind::BigDripleafStem => {
            let (below, above) = (get(Direction::Down), get(Direction::Up));
            (is(below, block) || tags.big_dripleaf.contains(below))
                && (is(above, block) || is(above, env.b.big_dripleaf))
        }
        Kind::Mushroom => {
            let below = get(Direction::Down);
            if env.version >= McVersion::V26_4 {
                // Light matters only for spreading.
                Hold::Center.is_met(env, below, Direction::Down)
            } else {
                env.t.overrides_mushroom_light_requirement.contains(below)
                    || (region.raw_brightness(pos, 0) < 13 && may_place_on(region, block, pos.below()))
            }
        }
        Kind::SugarCane => {
            let below = get(Direction::Down);
            is(below, block)
                || env.t.supports_sugar_cane.contains(below)
                    && Direction::HORIZONTAL.into_iter().any(|d| {
                        let beside = region.get(pos.below().relative(d, 1));
                        tags.sugar_cane_fluids.contains(&blocks.flags(beside).fluid())
                            || env.t.supports_sugar_cane_adjacently.contains(beside)
                    })
        }
        Kind::Cactus => {
            let below = get(Direction::Down);
            (is(below, block) || tags.cactus.contains(below))
                && !region.flags(pos.above()).liquid()
                && Direction::HORIZONTAL.into_iter().all(|d| {
                    let f = blocks.flags(get(d));
                    !f.is_solid() && !f.is_lava_fluid()
                })
        }
        Kind::ChorusPlant => {
            let below = get(Direction::Down);
            let holds = |s: BlockState| is(s, block) || env.t.supports_chorus_plant.contains(s);
            let enclosed = !region.is_empty_block(pos.above()) && !blocks.flags(below).is_air();
            for d in Direction::HORIZONTAL {
                let beside = pos.relative(d, 1);
                if region.is(beside, block) {
                    if enclosed {
                        return false;
                    }
                    if holds(region.get(beside.below())) {
                        return true;
                    }
                }
            }
            holds(below)
        }
        Kind::ChorusFlower => {
            let below = get(Direction::Down);
            let plant = env.b.chorus_plant;
            if is(below, plant) || tags.chorus_flower.contains(below) {
                return true;
            }
            // Hanging in the air it needs exactly one stem and nothing else around.
            let beside = Direction::HORIZONTAL.map(get);
            blocks.flags(below).is_air()
                && beside.iter().filter(|s| is(**s, plant)).count() == 1
                && beside.iter().all(|s| is(*s, plant) || blocks.flags(*s).is_air())
        }
        Kind::GrowingHead | Kind::GrowingBody => {
            let plant = GrowingPlant::of(env, block);
            let support = get(plant.direction.opposite());
            (plant.head != env.b.kelp || !tags.cannot_support_kelp.contains(support))
                && (is(support, plant.head)
                    || is(support, plant.body)
                    || is_face_sturdy(env, support, plant.direction))
        }
        Kind::Frogspawn => {
            let below = get(Direction::Down);
            (holds_in_fluid(env, &tags.frogspawn_fluids, below) || tags.frogspawn.contains(below))
                && region.fluid(pos) == Fluid::Empty
        }
        Kind::SnowLayer => {
            let below = get(Direction::Down);
            !env.t.cannot_support_snow_layer.contains(below)
                && (env.t.support_override_snow_layer.contains(below)
                    || blocks.flags(below).collision_face_full_up()
                    || is(below, block) && prop(blocks, below, "layers") == Some("8"))
        }
        Kind::BubbleColumn => {
            let below = get(Direction::Down);
            is(below, block)
                || env.t.enables_bubble_column_push_up.contains(below)
                || env.t.enables_bubble_column_drag_down.contains(below)
        }
        Kind::Speleothem => {
            let tip = tip_direction(blocks, state);
            let behind = get(tip.opposite());
            is_face_sturdy(env, behind, tip) || is_speleothem(env, behind, tip) && is(behind, block)
        }
        Kind::Farmland => {
            let above = get(Direction::Up);
            !blocks.flags(above).is_solid() || tags.maintains_farmland.contains(above)
        }
        Kind::Path => {
            let above = get(Direction::Up);
            !blocks.flags(above).is_solid() || has_class(env, above, class_bits::FENCE_GATE)
        }
        Kind::Fire => {
            is_face_sturdy(env, get(Direction::Down), Direction::Up)
                || Direction::ALL
                    .into_iter()
                    .any(|d| blocks.flags(get(d)).can_burn())
        }
        Kind::SoulFire => tags.soul_fire_base.contains(get(Direction::Down)),
        Kind::Scaffolding => scaffolding_distance(region, pos) < 7,
        Kind::Bell => {
            let d = bell_support(blocks, state);
            let hold = if d == Direction::Up {
                Hold::Center
            } else {
                Hold::Full
            };
            hold.is_met(env, get(d), d)
        }
        Kind::PistonHead => {
            let direction = facing(blocks, state);
            let base = get(direction.opposite());
            let b = &env.b;
            let piston = if prop(blocks, state, "type") == Some("sticky") {
                b.sticky_piston
            } else {
                b.piston
            };
            (is(base, b.moving_piston) || is(base, piston) && is_true(blocks, base, "extended"))
                && facing(blocks, base) == direction
        }
        Kind::RedstoneWire => super::redstone::wire_can_stand_on(env, get(Direction::Down)),
        Kind::Repeater => Hold::Rigid.is_met(env, get(Direction::Down), Direction::Down),
    }
}

/// `BellBlock.getConnectedDirection(state).getOpposite()`: where the bell hangs or stands.
pub(super) fn bell_support(blocks: &BlockRegistry, state: BlockState) -> Direction {
    match prop(blocks, state, "attachment") {
        Some("floor") => Direction::Down,
        Some("ceiling") => Direction::Up,
        _ => facing(blocks, state),
    }
}

/// `ScaffoldingBlock.getDistance`.
fn scaffolding_distance(region: &Region, pos: BlockPos) -> i32 {
    let env = region.env;
    let distance = |s: BlockState| {
        (env.blocks.block_of(s) == env.b.scaffolding)
            .then(|| int_prop(&env.blocks, s, "distance"))
            .flatten()
    };
    let below = region.get(pos.below());
    let start = match distance(below) {
        Some(d) => d,
        None if is_face_sturdy(env, below, Direction::Up) => return 0,
        None => 7,
    };
    Direction::HORIZONTAL
        .into_iter()
        .filter_map(|d| distance(region.get(pos.relative(d, 1))))
        .fold(start, |best, d| best.min(d + 1))
}

pub(super) fn tip_direction(blocks: &BlockRegistry, state: BlockState) -> Direction {
    if prop(blocks, state, "vertical_direction") == Some("down") {
        Direction::Down
    } else {
        Direction::Up
    }
}

/// `SpeleothemBlock.isSpeleothemWithDirection`.
pub(super) fn is_speleothem(env: &FeatureEnv, state: BlockState, tip: Direction) -> bool {
    env.behaviours.tags.speleothems.contains(state)
        && env.behaviours.kind(env.blocks.block_of(state)) == Kind::Speleothem
        && tip_direction(&env.blocks, state) == tip
}

const VINE_FACES: [&str; 5] = ["up", "north", "east", "south", "west"];

pub(super) fn vine_has_faces(blocks: &BlockRegistry, state: BlockState) -> bool {
    VINE_FACES.iter().any(|f| is_true(blocks, state, f))
}

/// `MultifaceBlock.canAttachTo`: the neighbour's support or collision face toward us is full.
pub fn can_attach_to(region: &Region, toward: Direction, neighbour: BlockPos) -> bool {
    let f = region.flags(neighbour);
    let i = toward.opposite() as usize;
    f.is_face_sturdy(i) || f.collision_face_full(i)
}

/// `VineBlock.getUpdatedState`.
pub(super) fn vine_updated_state(region: &Region, mut state: BlockState, pos: BlockPos) -> BlockState {
    let blocks = &region.env.blocks;
    let vine = blocks.block_of(state);
    let above_pos = pos.above();
    if is_true(blocks, state, "up") {
        // Vanilla tests the wrong (top) face of the block above.
        let holds = can_attach_to(region, Direction::Down, above_pos);
        state = super::set_bool(blocks, state, "up", holds);
    }
    for d in Direction::HORIZONTAL {
        if is_true(blocks, state, d.name()) {
            let holds = can_attach_to(region, d, pos.relative(d, 1)) || {
                let above = region.get(above_pos);
                blocks.block_of(above) == vine && is_true(blocks, above, d.name())
            };
            state = super::set_bool(blocks, state, d.name(), holds);
        }
    }
    state
}
