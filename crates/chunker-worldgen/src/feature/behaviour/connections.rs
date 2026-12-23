//! Blocks that shape themselves after their neighbours: stairs, bars and panes, fences, walls, chests.

use chunker_data::blocks::{BlockRegistry, BlockState};

use super::survival::tip_direction;
use super::{
    Kind, class_bits, default_of, facing, has_class, is_face_sturdy, is_true, prop, set_bool, set_prop,
};
use crate::feature::provider::copy_properties;
use crate::feature::{FeatureEnv, Region};
use crate::math;
use crate::structure::geom::{Axis, BlockPos, Direction};

/// `ChestBlock.getConnectedDirection`.
fn chest_partner(blocks: &BlockRegistry, state: BlockState) -> Direction {
    if prop(blocks, state, "type") == Some("left") {
        facing(blocks, state).clockwise()
    } else {
        facing(blocks, state).counter_clockwise()
    }
}

/// `ChestBlock.updateShape` (+ `CopperChestBlock.updateShape`).
pub(super) fn chest(
    env: &FeatureEnv,
    kind: Kind,
    state: BlockState,
    direction: Direction,
    neighbour: BlockState,
) -> BlockState {
    let blocks = &env.blocks;
    let other = blocks.block_of(neighbour);
    // `chestCanConnectTo`.
    let connects = if kind == Kind::CopperChest {
        env.behaviours.kind(other) == Kind::CopperChest
    } else {
        blocks.block_of(state) == other
    };
    let kind_of = |s| prop(blocks, s, "type").unwrap_or("single");
    let mut out = state;
    if connects && direction.axis() != Axis::Y {
        if kind_of(state) == "single"
            && kind_of(neighbour) != "single"
            && facing(blocks, state) == facing(blocks, neighbour)
            && chest_partner(blocks, neighbour) == direction.opposite()
        {
            let opposite = if kind_of(neighbour) == "left" {
                "right"
            } else {
                "left"
            };
            out = set_prop(blocks, state, "type", opposite);
        }
    } else if chest_partner(blocks, state) == direction {
        out = set_prop(blocks, state, "type", "single");
    }
    // The halves of a double copper chest take the same oxidation.
    if kind == Kind::CopperChest
        && connects
        && kind_of(out) != "single"
        && chest_partner(blocks, out) == direction
    {
        out = copy_properties(blocks, default_of(env, other), out);
    }
    out
}

/// `Block.isExceptionForConnection`.
fn is_exception_for_connection(env: &FeatureEnv, state: BlockState) -> bool {
    let b = &env.b;
    let id = env.blocks.block_of(state);
    has_class(env, state, class_bits::LEAVES)
        || [b.barrier, b.carved_pumpkin, b.jack_o_lantern, b.melon, b.pumpkin].contains(&id)
        || env.t.shulker_boxes.contains(state)
}

/// `updateShape` of stairs, iron bars / panes, fences and walls.
pub(super) fn connect(
    region: &Region,
    kind: Kind,
    state: BlockState,
    pos: BlockPos,
    d: Direction,
    neighbour: BlockState,
) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    if !d.is_horizontal() {
        return if kind == Kind::Wall && d == Direction::Up {
            wall_shape(env, state, neighbour, pos.above(), wall_sides(blocks, state))
        } else {
            state
        };
    }
    let solid =
        || !is_exception_for_connection(env, neighbour) && is_face_sturdy(env, neighbour, d.opposite());
    // `FenceGateBlock.connectsToDirection`.
    let gate = || {
        has_class(env, neighbour, class_bits::FENCE_GATE)
            && facing(blocks, neighbour).axis() == d.clockwise().axis()
    };
    let bars = || has_class(env, neighbour, class_bits::IRON_BARS);
    let wall = || env.t.walls.contains(neighbour);
    match kind {
        Kind::Stairs => set_prop(blocks, state, "shape", stairs_shape(region, state, pos)),
        // `IronBarsBlock.attachsTo`
        Kind::CrossCollision => set_bool(blocks, state, d.name(), solid() || bars() || wall()),
        // `FenceBlock.connectsTo`
        Kind::Fence => {
            let wooden = |s| env.t.wooden_fences.contains(s);
            let same_fence = env.t.fences.contains(neighbour) && wooden(neighbour) == wooden(state);
            set_bool(blocks, state, d.name(), solid() || same_fence || gate())
        }
        // `WallBlock.connectsTo`
        _ => {
            let mut sides = wall_sides(blocks, state);
            let i = Direction::HORIZONTAL.iter().position(|s| *s == d).unwrap();
            sides[i] = wall() || solid() || bars() || gate();
            wall_shape(env, state, region.get(pos.above()), pos.above(), sides)
        }
    }
}

/// `StairBlock.getStairsShape`.
fn stairs_shape(region: &Region, state: BlockState, pos: BlockPos) -> &'static str {
    let env = region.env;
    let blocks = &env.blocks;
    let front = facing(blocks, state);
    let half = prop(blocks, state, "half");
    // Facing of a stair of the same half next to this one.
    let stair_at = |d: Direction| {
        let s = region.get(pos.relative(d, 1));
        (has_class(env, s, class_bits::STAIRS) && prop(blocks, s, "half") == half).then(|| facing(blocks, s))
    };
    let turns =
        |other: Direction, free: Direction| other.axis() != front.axis() && stair_at(free) != Some(front);
    if let Some(behind) = stair_at(front)
        && turns(behind, behind.opposite())
    {
        return if behind == front.counter_clockwise() {
            "outer_left"
        } else {
            "outer_right"
        };
    }
    if let Some(before) = stair_at(front.opposite())
        && turns(before, before)
    {
        return if before == front.counter_clockwise() {
            "inner_left"
        } else {
            "inner_right"
        };
    }
    "straight"
}

/// `WallBlock.isCovered`: whether the block above covers the post and the sides of a wall.
fn wall_cover(env: &FeatureEnv, above: BlockState, pos: BlockPos) -> (bool, [bool; 4]) {
    let blocks = &env.blocks;
    // Columns that stand off the middle of their block, by position: radius and largest offset in pixels.
    let block = blocks.block_of(above);
    let (radius, max_offset) = match env.behaviours.kind(block) {
        // Icicles stay in the middle.
        Kind::Speleothem if !blocks.is_instance(block, "IcicleBlock") => {
            match prop(blocks, above, "thickness") {
                Some("base") => (6.0, 2.0),
                Some("middle") => (5.0, 2.0),
                Some("frustum") => (4.0, 2.0),
                // Tips that point down do not reach the wall.
                Some("tip") if tip_direction(blocks, above) == Direction::Down => return (false, [false; 4]),
                _ => (3.0, 2.0),
            }
        }
        Kind::Bamboo => (1.5, 4.0),
        _ => {
            let outline = env.behaviours.tags.wall_outline.contains(above);
            return (
                blocks.covers_wall_post(above, outline),
                std::array::from_fn(|i| blocks.covers_wall_side(above, i, outline)),
            );
        }
    };
    // `BlockBehaviour.OffsetType.XZ`.
    let seed = math::get_seed(pos.x, 0, pos.z);
    let offset =
        |bits: i64| ((((bits & 15) as f32 / 15.0) as f64 - 0.5) * 8.0).clamp(-max_offset, max_offset);
    let (x, z) = (offset(seed), offset(seed >> 8));
    // Whether the column covers `from..to` on one axis.
    let spans = |offset: f64, from: f64, to: f64| {
        8.0 + offset - radius <= from + 1e-6 && 8.0 + offset + radius >= to - 1e-6
    };
    let (post_x, post_z) = (spans(x, 7.0, 9.0), spans(z, 7.0, 9.0));
    (
        post_x && post_z,
        [
            post_x && spans(z, 0.0, 9.0),
            post_z && spans(x, 7.0, 16.0),
            post_x && spans(z, 7.0, 16.0),
            post_z && spans(x, 0.0, 9.0),
        ],
    )
}

/// The connected sides of a wall in `Direction::HORIZONTAL` order.
fn wall_sides(blocks: &BlockRegistry, state: BlockState) -> [bool; 4] {
    Direction::HORIZONTAL.map(|d| prop(blocks, state, d.name()) != Some("none"))
}

/// `WallBlock.updateShape(level, state, topPos, topNeighbour, north, east, south, west)`.
fn wall_shape(
    env: &FeatureEnv,
    state: BlockState,
    above: BlockState,
    above_pos: BlockPos,
    sides: [bool; 4],
) -> BlockState {
    let blocks = &env.blocks;
    let (covers_post, covers_side) = wall_cover(env, above, above_pos);
    let mut out = state;
    let mut tall = [false; 4];
    for (i, d) in Direction::HORIZONTAL.into_iter().enumerate() {
        tall[i] = sides[i] && covers_side[i];
        let height = match (sides[i], tall[i]) {
            (false, _) => "none",
            (true, false) => "low",
            (true, true) => "tall",
        };
        out = set_prop(blocks, out, d.name(), height);
    }
    // `shouldRaisePost`
    let [north, east, south, west] = sides;
    let straight = north == south && east == west && (north || east);
    let high = tall[0] && tall[2] || tall[1] && tall[3];
    let post = has_class(env, above, class_bits::WALL) && is_true(blocks, above, "up")
        || !straight
        || !high && (env.t.wall_post_override.contains(above) || covers_post);
    set_bool(blocks, out, "up", post)
}
