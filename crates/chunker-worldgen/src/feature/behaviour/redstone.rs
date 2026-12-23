//! Redstone wire connections and repeater locks.

use chunker_data::blocks::BlockState;

use super::{Kind, class_bits, facing, has_class, is_face_sturdy, is_true, prop, set_prop};
use crate::feature::{FeatureEnv, Region};
use crate::structure::geom::{BlockPos, Direction};

/// `RedstoneWireBlock.canSurviveOn`.
pub(super) fn wire_can_stand_on(env: &FeatureEnv, below: BlockState) -> bool {
    is_face_sturdy(env, below, Direction::Up) || env.blocks.block_of(below) == env.b.hopper
}

/// `shouldRedstoneWireConnectTo(level, pos, direction)`; no direction for wire one level up or down.
fn connects_to_wire(env: &FeatureEnv, state: BlockState, direction: Option<Direction>) -> bool {
    match env.behaviours.kind(env.blocks.block_of(state)) {
        Kind::RedstoneWire => true,
        Kind::Repeater => {
            let front = facing(&env.blocks, state);
            direction.is_some_and(|d| d == front || d == front.opposite())
        }
        Kind::Observer => direction == Some(facing(&env.blocks, state)),
        _ => direction.is_some() && env.blocks.flags(state).is_signal_source(),
    }
}

/// `getConnectingSide`.
fn connecting_side(region: &Region, pos: BlockPos, d: Direction) -> &'static str {
    let env = region.env;
    let beside_pos = pos.relative(d, 1);
    let beside = region.get(beside_pos);
    let wire_at = |p| connects_to_wire(env, region.get(p), None);
    let can_climb = !region.flags(pos.above()).is_redstone_conductor()
        && (has_class(env, beside, class_bits::TRAPDOOR) || wire_can_stand_on(env, beside));
    if can_climb && wire_at(beside_pos.above()) {
        return if is_face_sturdy(env, beside, d.opposite()) {
            "up"
        } else {
            "side"
        };
    }
    let below = !env.blocks.flags(beside).is_redstone_conductor() && wire_at(beside_pos.below());
    if below || connects_to_wire(env, beside, Some(d)) {
        "side"
    } else {
        "none"
    }
}

/// `getConnectionState`: all sides anew. A wire without connections is a cross, unless `was_dot`; one
/// with connections on one axis only runs straight on.
fn connection_state(region: &Region, state: BlockState, pos: BlockPos, was_dot: bool) -> BlockState {
    let blocks = &region.env.blocks;
    // North, east, south, west.
    let mut sides = Direction::HORIZONTAL.map(|d| connecting_side(region, pos, d));
    let connected = sides.map(|s| s != "none");
    if !(was_dot && connected == [false; 4]) {
        for i in 0..4 {
            let across = connected[(i + 1) % 4] || connected[(i + 3) % 4];
            if !connected[i] && !across {
                sides[i] = "side";
            }
        }
    }
    let mut out = state;
    for (d, side) in Direction::HORIZONTAL.into_iter().zip(sides) {
        out = set_prop(blocks, out, d.name(), side);
    }
    out
}

/// `RedstoneWireBlock.updateShape`.
pub(super) fn wire(
    region: &Region,
    state: BlockState,
    pos: BlockPos,
    direction: Direction,
    neighbour: BlockState,
) -> BlockState {
    let blocks = &region.env.blocks;
    let connected = |d: Direction| prop(blocks, state, d.name()) != Some("none");
    match direction {
        Direction::Down if wire_can_stand_on(region.env, neighbour) => state,
        Direction::Down => BlockState::AIR,
        Direction::Up => {
            let dot = !Direction::HORIZONTAL.into_iter().any(connected);
            connection_state(region, state, pos, dot)
        }
        d => {
            let side = connecting_side(region, pos, d);
            let cross = Direction::HORIZONTAL.into_iter().all(connected);
            if (side != "none") == connected(d) && !cross {
                set_prop(blocks, state, d.name(), side)
            } else {
                connection_state(region, state, pos, false)
            }
        }
    }
}

/// `RepeaterBlock.isLocked`: a powered repeater or comparator points at its side.
pub(super) fn repeater_is_locked(region: &mut Region, state: BlockState, pos: BlockPos) -> bool {
    let env = region.env;
    let blocks = &env.blocks;
    let front = facing(blocks, state);
    [front.clockwise(), front.counter_clockwise()]
        .into_iter()
        .any(|d| {
            let side = pos.relative(d, 1);
            let diode = region.get(side);
            let block = blocks.block_of(diode);
            if !blocks.is_instance(block, "DiodeBlock")
                || facing(blocks, diode) != d
                || !is_true(blocks, diode, "powered")
            {
                return false;
            }
            // A comparator gives the strength its block entity remembers.
            env.behaviours.kind(block) == Kind::Repeater
                || region
                    .block_entity(side)
                    .and_then(|e| e.get_i32("OutputSignal"))
                    .is_some_and(|signal| signal > 0)
        })
}
