//! `ChunkTerrainBuilder` of 26.4: noise columns, material rules and carving in one pass.

use rustc_hash::FxHashSet;

use super::{Rule, RuleContext};
use crate::biome::{BiomeId, ChunkBiomes};
use crate::block_set::StateSet;
use crate::chunk::ProtoChunk;
use crate::math::floor;
use crate::terrain::aquifer::Aquifer;
use crate::terrain::carver::CarvingMask;
use crate::terrain::column::{NoiseColumn, NoiseColumns};
use crate::terrain::material::{GenerationContext, MaterialSystem};
use crate::terrain::noise::NoiseChunk;
use chunker_data::blocks::BlockState;

/// What `fill_chunk` needs besides the noise.
pub struct FillInputs<'a> {
    pub anchors: GenerationContext,
    /// `None` when nothing is carved.
    pub mask: Option<&'a CarvingMask>,
    /// `#minecraft:uncarvable`.
    pub uncarvable: &'a StateSet,
}

fn set_block(chunk: &mut ProtoChunk, x: i32, y: i32, z: i32, state: BlockState) {
    chunk.set_block_raw(x, y, z, state);
}

impl MaterialSystem {
    /// `ChunkTerrainBuilder.fillChunk`.
    pub fn fill_chunk(
        &self,
        chunk: &mut ProtoChunk,
        nc: &mut NoiseChunk,
        columns: &NoiseColumns,
        inputs: FillInputs,
    ) {
        // The rules read the biomes while the blocks change.
        let biomes = std::mem::replace(&mut chunk.biomes, ChunkBiomes::Empty);
        let ChunkBiomes::Blocks(block_biomes) = &biomes else {
            panic!("the terrain of 26.4 needs per-block biomes");
        };
        let possible: FxHashSet<BiomeId> = (0..chunk.sections.len())
            .flat_map(|s| biomes.palette(s).iter().copied())
            .collect();
        let mut getter = |x: i32, y: i32, z: i32| block_biomes.get(x, y, z);
        let volume = nc.volume;
        let mut column = columns.new_column();
        let t = crate::terrain::profile::Timer::start();
        let mut ctx = RuleContext::new(
            self,
            &mut nc.ctx,
            columns.volume_with_blocks(),
            &mut getter,
            inputs.anchors,
            Some(&possible),
        );
        let rule = ctx.compile();
        t.lap(crate::terrain::profile::Phase::SurfaceCompile);
        for x in 0..volume.size_x {
            let bx = volume.block_x(x);
            for z in 0..volume.size_z {
                let bz = volume.block_z(z);
                columns.prepare(ctx.samplers, &mut nc.aquifer, x, z, &mut column);
                let initial_height = column.top_block_y() + 1;
                let surface_biome = block_biomes.get(bx, initial_height, bz);
                if Some(surface_biome) == self.eroded_badlands {
                    self.extend_eroded_badlands(&mut column, bx, bz);
                }
                self.fill_column(chunk, &mut ctx, &rule, &column, &mut nc.aquifer, &inputs, bx, bz);
                if self.frozen_oceans.contains(&Some(surface_biome)) {
                    let min_surface = ctx.get_min_surface_level();
                    self.frozen_ocean_extension(
                        chunk,
                        min_surface,
                        surface_biome,
                        bx,
                        bz,
                        initial_height,
                        &mut |chunk, y, state| {
                            if !chunk.is_outside_build_height(y)
                                && !inputs.mask.is_some_and(|m| m.is_carved(bx & 15, y, bz & 15))
                            {
                                set_block(chunk, bx, y, bz, state);
                                if chunk.blocks.flags(state).has_fluid() {
                                    chunk.mark_post_processing(bx, y, bz);
                                }
                            }
                        },
                    );
                }
            }
        }
        chunk.biomes = biomes;
    }

    /// `ChunkTerrainBuilder.fillColumn`.
    fn fill_column<'a>(
        &'a self,
        chunk: &mut ProtoChunk,
        ctx: &mut RuleContext<'a>,
        rule: &Rule<'a>,
        column: &NoiseColumn,
        aquifer: &mut Aquifer,
        inputs: &FillInputs,
        bx: i32,
        bz: i32,
    ) {
        let (min_y, max_y) = (chunk.min_y, chunk.max_y());
        ctx.update_xz(bx, bz, column.gradient_x, column.gradient_z);
        let mut solid_above = 0;
        let mut fluid_height = i32::MIN;
        let mut next_ceiling = i32::MAX;
        // The block that was the top of a solid run has been carved away: what comes below is
        // exposed now.
        let mut carved_top = false;
        for index in (0..=column.top_index()).rev() {
            let y = column.min_y + index;
            let in_range = y >= min_y && y <= max_y;
            let carved = inputs.mask.is_some_and(|m| m.is_carved(bx & 15, y, bz & 15));
            match column.at_index(index) {
                Some(BlockState::AIR) => {
                    solid_above = 0;
                    fluid_height = i32::MIN;
                    carved_top &= carved;
                    continue;
                }
                Some(fluid) => {
                    if fluid_height == i32::MIN {
                        fluid_height = y + 1;
                    }
                    if in_range {
                        set_block(chunk, bx, y, bz, fluid);
                        if column.fluid_update_at_index(index) {
                            chunk.mark_post_processing(bx, y, bz);
                        }
                    }
                    carved_top &= carved;
                    continue;
                }
                None => {}
            }
            if index <= next_ceiling {
                next_ceiling = column.ceiling_below(index);
            }
            solid_above += 1;
            if !in_range {
                continue;
            }
            let solid_below = index - next_ceiling + 1;
            ctx.update_y(solid_above, solid_below, fluid_height, y);
            let mut block = ctx.try_apply(rule, bx, y, bz);
            if carved
                && !block.is_some_and(|b| inputs.uncarvable.contains(b))
                && let Some(substance) = aquifer.compute_substance(ctx.samplers, bx, y, bz, 0.0)
            {
                carved_top |= solid_above == 1;
                if substance != BlockState::AIR {
                    set_block(chunk, bx, y, bz, substance);
                    if aquifer.should_schedule_fluid_update() {
                        chunk.mark_post_processing(bx, y, bz);
                    }
                }
                continue;
            }
            if carved_top {
                if block.is_some_and(|b| chunk.blocks.block_of(b) == self.dirt) {
                    ctx.update_y(1, solid_below, fluid_height, y);
                    block = ctx.try_apply(rule, bx, y, bz);
                }
                carved_top = false;
            }
            if let Some(block) = block {
                set_block(chunk, bx, y, bz, block);
                if chunk.blocks.flags(block).has_fluid() {
                    chunk.mark_post_processing(bx, y, bz);
                }
            }
        }
    }

    /// `SurfaceExtensions.extendErodedBadlands`.
    fn extend_eroded_badlands(&self, column: &mut NoiseColumn, x: i32, z: i32) {
        let Some(top) = self.eroded_badlands_top(x, z) else {
            return;
        };
        let start = floor(top).min(column.max_y());
        if column.top_block_y() + 1 > start {
            return;
        }
        for y in (column.min_y..=start).rev() {
            match column.get(y) {
                None => break,
                Some(b) if self.is_water(b) => return,
                Some(_) => {}
            }
        }
        for y in (column.min_y..=start).rev() {
            if !column.is_empty(y) {
                break;
            }
            column.set_solid(y);
        }
    }
}
