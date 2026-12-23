//! `MossyCarpetBlock`: pale moss carpets that climb the walls around them.

use chunker_data::blocks::{BlockRegistry, BlockState};

use super::{can_attach_to, prop};
use crate::feature::Region;
use crate::structure::geom::{BlockPos, Direction};

/// `MossyCarpetBlock.placeAt(level, pos, random, flags)`.
pub fn place_mossy_carpet(region: &mut Region, pos: BlockPos, flags: u32) {
    let blocks = &region.env.blocks;
    let simple = blocks.block(region.env.b.pale_moss_carpet).default_state;
    let adjusted = mossy_updated_state(region, simple, pos, true);
    region.set(pos, adjusted, flags);
    // `createTopperWithSideChance(level, pos, random::nextBoolean)` with the region's random.
    let mut random = std::mem::replace(
        &mut region.random,
        crate::random::AnyRandom::Legacy(crate::random::LegacyRandom::new(0)),
    );
    let top = mossy_topper(region, pos, &mut random);
    region.random = random;
    if !region.env.blocks.flags(top).is_air() {
        region.set(pos.above(), top, flags);
        let updated = mossy_updated_state(region, adjusted, pos, true);
        region.set(pos, updated, flags);
    }
}

const SIDES: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

pub(super) fn mossy_has_faces(blocks: &BlockRegistry, s: BlockState) -> bool {
    prop(blocks, s, "bottom") == Some("true")
        || SIDES.iter().any(|d| prop(blocks, s, d.name()) != Some("none"))
}

/// `MossyCarpetBlock.getUpdatedState`.
pub(super) fn mossy_updated_state(
    region: &Region,
    mut state: BlockState,
    pos: BlockPos,
    mut create_sides: bool,
) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let carpet = env.b.pale_moss_carpet;
    let base = prop(blocks, state, "bottom") == Some("true");
    create_sides |= base;
    let mut above = None;
    let mut below = None;
    for d in SIDES {
        let face = d.name();
        let mut side = if can_attach_to(region, d, pos.relative(d, 1)) {
            if create_sides {
                "low"
            } else {
                prop(blocks, state, face).unwrap_or("none")
            }
        } else {
            "none"
        };
        if side == "low" {
            let a = *above.get_or_insert_with(|| region.get(pos.above()));
            if blocks.block_of(a) == carpet
                && prop(blocks, a, face) != Some("none")
                && prop(blocks, a, "bottom") != Some("true")
            {
                side = "tall";
            }
            if !base {
                let b = *below.get_or_insert_with(|| region.get(pos.below()));
                if blocks.block_of(b) == carpet && prop(blocks, b, face) == Some("none") {
                    side = "none";
                }
            }
        }
        state = blocks.with_property(state, face, side).unwrap_or(state);
    }
    state
}

/// `MossyCarpetBlock.createTopperWithSideChance`.
fn mossy_topper(region: &Region, pos: BlockPos, random: &mut dyn crate::random::RandomSource) -> BlockState {
    let env = region.env;
    let blocks = &env.blocks;
    let carpet = env.b.pale_moss_carpet;
    let above = pos.above();
    let previous = region.get(above);
    let is_carpet = blocks.block_of(previous) == carpet;
    if !((!is_carpet || prop(blocks, previous, "bottom") != Some("true"))
        && (is_carpet || blocks.flags(previous).can_be_replaced()))
    {
        return BlockState::AIR;
    }
    let no_base = blocks
        .with_property(blocks.block(carpet).default_state, "bottom", "false")
        .unwrap();
    let mut s = mossy_updated_state(region, no_base, above, true);
    for d in SIDES {
        if prop(blocks, s, d.name()) != Some("none") && !random.next_bool() {
            s = blocks.with_property(s, d.name(), "none").unwrap();
        }
    }
    if mossy_has_faces(blocks, s) && s != previous {
        s
    } else {
        BlockState::AIR
    }
}

pub(super) fn mossy_can_survive(region: &Region, state: BlockState, pos: BlockPos) -> bool {
    let blocks = &region.env.blocks;
    let below = region.get(pos.below());
    if prop(blocks, state, "bottom") == Some("true") {
        !blocks.flags(below).is_air()
    } else {
        blocks.block_of(below) == blocks.block_of(state) && prop(blocks, below, "bottom") == Some("true")
    }
}
