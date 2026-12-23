//! `NoiseColumn` and the column half of `NoiseChunk` of 26.4: terrain is built a column at a time
//! from solid / fluid / air, and the material rule places every solid block.

use chunker_data::blocks::BlockState;

use super::aquifer::{Aquifer, WAY_BELOW_MIN_Y};
use super::noise::{NoiseChunk, NoiseTerrain};
use crate::density::{DensityVolume, SamplerContext};

/// `NoiseColumn`: `None` is solid.
#[derive(Clone, Debug)]
pub struct NoiseColumn {
    pub min_y: i32,
    blocks: Vec<Option<BlockState>>,
    fluid_updates: Vec<bool>,
    /// Index of the highest non-air block, -1 without one.
    top_index: i32,
    pub gradient_x: i32,
    pub gradient_z: i32,
}

impl NoiseColumn {
    pub fn new(min_y: i32, size_y: i32) -> Self {
        let size = size_y.max(0) as usize;
        Self {
            min_y,
            blocks: vec![Some(BlockState::AIR); size],
            fluid_updates: vec![false; size],
            top_index: -1,
            gradient_x: 0,
            gradient_z: 0,
        }
    }

    pub fn top_index(&self) -> i32 {
        self.top_index
    }

    /// `topBlockY`: the highest non-air block, `min_y - 1` without one.
    pub fn top_block_y(&self) -> i32 {
        self.min_y + self.top_index
    }

    pub fn max_y(&self) -> i32 {
        self.min_y + self.blocks.len() as i32 - 1
    }

    pub fn at_index(&self, index: i32) -> Option<BlockState> {
        self.blocks[index as usize]
    }

    pub fn fluid_update_at_index(&self, index: i32) -> bool {
        self.fluid_updates[index as usize]
    }

    /// `getBlock`: air outside the column.
    pub fn get(&self, y: i32) -> Option<BlockState> {
        let i = y - self.min_y;
        if i >= 0 && i < self.blocks.len() as i32 {
            self.blocks[i as usize]
        } else {
            Some(BlockState::AIR)
        }
    }

    pub fn is_solid(&self, y: i32) -> bool {
        self.get(y).is_none()
    }

    pub fn is_empty(&self, y: i32) -> bool {
        self.get(y) == Some(BlockState::AIR)
    }

    pub fn set_solid(&mut self, y: i32) {
        self.set(y - self.min_y, None);
    }

    /// Writes a solid or fluid block by index.
    pub fn set(&mut self, index: i32, block: Option<BlockState>) {
        self.blocks[index as usize] = block;
        self.top_index = self.top_index.max(index);
    }

    /// `findTopSolidBlockY`, `min_y - 1` without one.
    pub fn top_solid_y(&self) -> i32 {
        (0..=self.top_index)
            .rev()
            .find(|&i| self.blocks[i as usize].is_none())
            .map_or(self.min_y - 1, |i| self.min_y + i)
    }

    /// `getCeilingBelowIndex`: index of the lowest solid block of the run below `index`.
    pub fn ceiling_below(&self, index: i32) -> i32 {
        (0..index)
            .rev()
            .find(|&i| self.blocks[i as usize].is_some())
            .map_or(WAY_BELOW_MIN_Y, |i| i + 1)
    }

    fn reset(&mut self) {
        self.blocks.fill(Some(BlockState::AIR));
        self.fluid_updates.fill(false);
        self.top_index = -1;
    }
}

/// The final density of a volume and the top of each of its columns.
pub struct NoiseColumns {
    volume: DensityVolume,
    density: Vec<f32>,
    /// Index of the highest non-air block per column, `x + z * size_x`.
    tops: Vec<i32>,
}

impl NoiseColumns {
    pub fn new(terrain: &NoiseTerrain, nc: &mut NoiseChunk) -> Self {
        let volume = nc.volume;
        let mut density = nc.ctx.acquire(volume.size());
        terrain
            .final_density
            .sample_volume(&mut nc.ctx, &mut density, &volume);
        let mut tops = Vec::with_capacity((volume.size_x * volume.size_z) as usize);
        for z in 0..volume.size_z {
            for x in 0..volume.size_x {
                let (bx, bz) = (volume.block_x(x), volume.block_z(z));
                let top = (0..volume.size_y).rev().find(|&y| {
                    let d = density[volume.index(x, y, z)] as f64;
                    nc.aquifer
                        .compute_substance(&mut nc.ctx, bx, volume.block_y(y), bz, d)
                        != Some(BlockState::AIR)
                });
                tops.push(top.unwrap_or(-1));
            }
        }
        Self {
            volume,
            density,
            tops,
        }
    }

    /// Returns the density buffer to the pool of the noise chunk.
    pub fn release(self, nc: &mut NoiseChunk) {
        nc.ctx.release(self.density);
    }

    pub fn new_column(&self) -> NoiseColumn {
        NoiseColumn::new(self.volume.min_y, self.volume.size_y)
    }

    /// `NoiseChunk.prepareColumn`.
    pub fn prepare(
        &self,
        ctx: &mut SamplerContext,
        aquifer: &mut Aquifer,
        x: i32,
        z: i32,
        column: &mut NoiseColumn,
    ) {
        let v = &self.volume;
        let top = |x: i32, z: i32| {
            self.tops[(x.clamp(0, v.size_x - 1) + z.clamp(0, v.size_z - 1) * v.size_x) as usize]
        };
        column.reset();
        column.gradient_x = top(x + 1, z) - top(x - 1, z);
        column.gradient_z = top(x, z + 1) - top(x, z - 1);
        let (bx, bz) = (v.block_x(x), v.block_z(z));
        for y in 0..=top(x, z) {
            let d = self.density[v.index(x, y, z)] as f64;
            let block = aquifer.compute_substance(ctx, bx, v.block_y(y), bz, d);
            if block != Some(BlockState::AIR) {
                column.set(y, block);
                column.fluid_updates[y as usize] = block.is_some() && aquifer.should_schedule_fluid_update();
            }
        }
    }

    /// `volumeWithBlocks`: the volume cut above the highest block.
    pub fn volume_with_blocks(&self) -> DensityVolume {
        let v = &self.volume;
        let highest = self.tops.iter().copied().max().unwrap_or(-1);
        DensityVolume::blocks(
            v.size_x,
            (highest + 1).max(1),
            v.size_z,
            v.min_x,
            v.min_y,
            v.min_z,
        )
    }
}

impl NoiseTerrain {
    /// `NoiseBasedChunkGenerator.getBaseColumn` of 26.4.
    pub fn base_column(&self, x: i32, z: i32, dim_min_y: i32, dim_height: i32) -> NoiseColumn {
        let (min_y, height) = self.clamped_noise_range(dim_min_y, dim_height);
        let mut column = NoiseColumn::new(min_y, height);
        if height > 0 {
            let volume = DensityVolume::blocks(1, height, 1, x, min_y, z);
            let mut nc = self.noise_chunk_for(volume, Default::default());
            let columns = NoiseColumns::new(self, &mut nc);
            columns.prepare(&mut nc.ctx, &mut nc.aquifer, 0, 0, &mut column);
        }
        column
    }
}
