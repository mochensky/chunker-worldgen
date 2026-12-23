//! `CrevasseFeature` (26.4): two branches walked over the surface, carved and partly filled.

use std::sync::Arc;

use anyhow::Result;
use chunker_data::blocks::{BlockId, BlockState};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::Value;

use crate::codec::{f32_field, field, i32_field};
use crate::feature::Region;
use crate::feature::predicate::BlockPredicate;
use crate::feature::provider::StateProvider;
use crate::feature::registry::Parser;
use crate::math;
use crate::providers::IntProvider;
use crate::random::RandomSource;
use crate::structure::geom::{BlockPos, Direction};

pub struct Crevasse {
    max_width: i32,
    max_length: i32,
    min_footprint: i32,
    cursor_search_range: i32,
    column_search_range: i32,
    twistiness: f32,
    tapering: f32,
    turn_factor: f32,
    carve_depth: IntProvider,
    fill_depth: IntProvider,
    surface_block: Arc<StateProvider>,
    fill_block: Arc<StateProvider>,
    carvable: BlockPredicate,
    acceptable_barrier: BlockPredicate,
}

/// `CrevasseFeature.CarveColumn`.
#[derive(Clone, Copy)]
struct CarveColumn {
    surface: BlockPos,
    original_block: BlockState,
    depth: i32,
}

impl CarveColumn {
    fn bottom_y(&self) -> i32 {
        self.surface.y - self.depth
    }
}

/// Columns by x and z.
type Columns = FxHashMap<(i32, i32), CarveColumn>;

fn neighbours(p: BlockPos) -> impl Iterator<Item = BlockPos> {
    Direction::HORIZONTAL.into_iter().map(move |d| p.relative(d, 1))
}

fn has_steep_neighbour(columns: &Columns, column: &CarveColumn) -> bool {
    neighbours(column.surface).any(|n| {
        columns
            .get(&(n.x, n.z))
            .is_some_and(|c| (column.surface.y - c.surface.y).abs() > 1)
    })
}

/// `removeDisconnectedColumns`: keeps what is connected to the origin without steps over 1 block.
fn connected(columns: &Columns, origin: BlockPos) -> Columns {
    let mut out = Columns::default();
    let Some(first) = columns.get(&(origin.x, origin.z)) else {
        return out;
    };
    if has_steep_neighbour(columns, first) {
        return out;
    }
    let mut seen: FxHashSet<(i32, i32)> = FxHashSet::default();
    seen.insert((origin.x, origin.z));
    let mut queue = vec![*first];
    while let Some(column) = queue.pop() {
        out.insert((column.surface.x, column.surface.z), column);
        for n in neighbours(column.surface) {
            if let Some(next) = columns.get(&(n.x, n.z))
                && !seen.contains(&(n.x, n.z))
                && !has_steep_neighbour(columns, next)
            {
                seen.insert((n.x, n.z));
                queue.push(*next);
            }
        }
    }
    out
}

impl Crevasse {
    pub fn parse(p: &Parser, json: &Value) -> Result<Self> {
        let int = |n: &str| IntProvider::parse(field(json, n)?);
        Ok(Self {
            max_width: i32_field(json, "max_width")?,
            max_length: i32_field(json, "max_length")?,
            min_footprint: i32_field(json, "min_footprint")?,
            cursor_search_range: i32_field(json, "cursor_surface_search_range")?,
            column_search_range: i32_field(json, "column_surface_search_range")?,
            twistiness: f32_field(json, "twistiness")?,
            tapering: f32_field(json, "tapering")?,
            turn_factor: f32_field(json, "turn_factor")?,
            carve_depth: int("carve_depth")?,
            fill_depth: int("fill_depth")?,
            surface_block: p.provider(field(json, "surface_block")?)?,
            fill_block: p.provider(field(json, "fill_block")?)?,
            carvable: BlockPredicate::parse(p, field(json, "carvable_blocks")?)?,
            acceptable_barrier: BlockPredicate::parse(p, field(json, "acceptable_barrier")?)?,
        })
    }

    /// `findCarvableSurface`: the highest carvable block below air around `center`.
    fn find_surface(&self, region: &Region, center: BlockPos, range: i32) -> Option<BlockPos> {
        let mut pos = center.above_n(range / 2);
        let mut air_above = region.flags(pos.above()).is_air();
        let min_y = region.min_y().max(pos.y - range);
        while pos.y >= min_y {
            if air_above && self.carvable.test(region, pos) {
                return Some(pos);
            }
            air_above = region.flags(pos).is_air();
            pos = pos.below();
        }
        None
    }

    /// `appendBranchColumns`.
    fn append_branch(
        &self,
        columns: &mut Columns,
        region: &Region,
        origin: BlockPos,
        length: i32,
        carve_depth: i32,
        mut yaw: f32,
        random: &mut dyn RandomSource,
    ) {
        let mut cursor_x = origin.x as f64;
        let mut cursor_z = origin.z as f64;
        let mut previous_y = origin.y;
        let mut acceleration = 0.0f32;
        for step in 0..length {
            cursor_x += math::trig::cos(yaw as f64);
            cursor_z += math::trig::sin(yaw as f64);
            let direction = random.next_gaussian() as f32;
            let magnitude = random.next_float();
            acceleration = acceleration * 0.5 + direction * magnitude * self.twistiness;
            yaw += acceleration * self.turn_factor;
            let (bx, bz) = (math::floor(cursor_x), math::floor(cursor_z));
            let Some(surface) = self.find_surface(
                region,
                BlockPos::new(bx, previous_y, bz),
                self.cursor_search_range,
            ) else {
                continue;
            };
            let taper = 1.0 - step as f32 / length as f32 * self.tapering;
            let radius = (self.max_width as f32 * 0.5 * taper).max(0.5);
            let max_depth = ((carve_depth as f32 * taper) as i32).max(1);
            let expanded = math::ceil(radius as f64);
            for x in bx - expanded..=bx + expanded {
                for z in bz - expanded..=bz + expanded {
                    let (dx, dz) = ((x - bx) as f32, (z - bz) as f32);
                    if dx * dx + dz * dz > radius * radius || columns.contains_key(&(x, z)) {
                        continue;
                    }
                    let center = BlockPos::new(x, surface.y, z);
                    let Some(top) = self.find_surface(region, center, self.column_search_range) else {
                        continue;
                    };
                    let mut depth = 1;
                    while depth < max_depth && self.carvable.test(region, top.offset(0, -depth, 0)) {
                        depth += 1;
                    }
                    columns.insert(
                        (x, z),
                        CarveColumn {
                            surface: top,
                            original_block: region.get(top),
                            depth: depth - 1,
                        },
                    );
                }
            }
            previous_y = surface.y;
        }
    }

    /// Puts the surface block where the carved or filled block at `at` would be left open.
    fn seal(&self, region: &mut Region, column: &CarveColumn, at: BlockPos, placed: BlockId) {
        if region.block_of(at) != placed {
            region.set(at, column.original_block, 2);
        }
    }

    /// `carveColumn`.
    fn carve_column(
        &self,
        region: &mut Region,
        columns: &Columns,
        column: &CarveColumn,
        fill_level: i32,
        random: &mut dyn RandomSource,
    ) {
        let bottom = column.bottom_y();
        let mut carved = false;
        for y in (bottom..=column.surface.y).rev() {
            let pos = BlockPos::new(column.surface.x, y, column.surface.z);
            let fill = self
                .fill_block
                .get_optional(region, random, pos)
                .filter(|_| y <= fill_level);
            if fill.is_none()
                && neighbours(pos).any(|n| region.fluid(n) != chunker_data::blocks::Fluid::Empty)
            {
                break;
            }
            let state = fill.unwrap_or(BlockState::AIR);
            let placed = region.env.blocks.block_of(state);
            for n in neighbours(pos) {
                let open = columns
                    .get(&(n.x, n.z))
                    .is_some_and(|c| y >= c.bottom_y() && y <= c.surface.y);
                if !open && !self.acceptable_barrier.test(region, n) {
                    self.seal(region, column, n, placed);
                }
            }
            region.set(pos, state, 2);
            if fill.is_some() && y == bottom && !self.acceptable_barrier.test(region, pos.below()) {
                self.seal(region, column, pos.below(), placed);
            }
            carved = true;
        }
        if carved && let Some(state) = self.surface_block.get_optional(region, random, column.surface) {
            region.set(column.surface, state, 2);
        }
    }

    pub fn place(&self, region: &mut Region, random: &mut dyn RandomSource, origin: BlockPos) -> bool {
        let carve_depth = self.carve_depth.sample(random);
        if origin.y <= region.min_y() + carve_depth {
            return false;
        }
        let length = self.max_length / 2;
        let yaw = random.next_float() * (std::f64::consts::PI * 2.0) as f32;
        let fill_depth = self.fill_depth.sample(random);
        let mut columns = Columns::default();
        for direction in 0..2 {
            let yaw = yaw + direction as f32 * std::f32::consts::PI;
            self.append_branch(&mut columns, region, origin, length, carve_depth, yaw, random);
        }
        let columns = connected(&columns, origin);
        if (columns.len() as i32) < self.min_footprint {
            return false;
        }
        let Some(lowest) = columns.values().map(|c| c.surface.y).min() else {
            return false;
        };
        let fill_level = (origin.y - fill_depth).min(lowest - 1);
        let mut sorted: Vec<&CarveColumn> = columns.values().collect();
        sorted.sort_by_key(|c| (c.surface.x, c.surface.z));
        for column in sorted {
            self.carve_column(region, &columns, column, fill_level, random);
        }
        true
    }
}
