//! Biomes as a chunk stores them: per quart up to 26.3, per block since 26.4.

use super::manager::{BiomeManager, fiddle_vector};
use super::{BiomeId, BiomeResolver};

/// The biomes of a chunk.
#[derive(Clone)]
pub enum ChunkBiomes {
    /// Not generated yet.
    Empty,
    /// One biome per 4x4x4 cell; blocks look theirs up through [`BiomeManager::get_biome`].
    Quarts(BiomeResolver),
    /// One biome per block, already zoomed.
    Blocks(BlockBiomes),
}

/// Per-block biomes, a section at a time.
#[derive(Clone)]
pub struct BlockBiomes {
    min_y: i32,
    sections: Vec<SectionBiomes>,
}

#[derive(Clone)]
struct SectionBiomes {
    /// Every biome vanilla puts into the section's palette. The first one may not occur in a block:
    /// generation still counts it as present.
    palette: Vec<BiomeId>,
    /// Palette indices ordered `(y << 8) | (z << 4) | x`; `None` when the section has one biome.
    /// A section sees at most 216 noise biomes, so a byte is enough.
    cells: Option<Box<[u8; 4096]>>,
}

impl ChunkBiomes {
    /// The palette of a section (biomes may repeat).
    pub fn palette(&self, section: usize) -> &[BiomeId] {
        match self {
            ChunkBiomes::Empty => &[],
            ChunkBiomes::Quarts(r) => &r.biomes[section * 64..(section + 1) * 64],
            ChunkBiomes::Blocks(b) => &b.sections[section].palette,
        }
    }

    /// The stored values of a section in container order (y, z, x): 64 or 4096 of them, or a
    /// single one when they are all the same.
    pub fn container(&self, section: usize) -> Vec<BiomeId> {
        match self {
            ChunkBiomes::Empty => Vec::new(),
            ChunkBiomes::Quarts(_) => self.palette(section).to_vec(),
            ChunkBiomes::Blocks(b) => {
                let s = &b.sections[section];
                match &s.cells {
                    None => vec![s.palette[0]],
                    Some(cells) => cells.iter().map(|&i| s.palette[i as usize]).collect(),
                }
            }
        }
    }
}

impl BlockBiomes {
    /// `ChunkAccess.getBiome`: the y is clamped to the chunk.
    #[inline]
    pub fn get(&self, x: i32, y: i32, z: i32) -> BiomeId {
        let y = (y - self.min_y).clamp(0, self.sections.len() as i32 * 16 - 1);
        let s = &self.sections[(y >> 4) as usize];
        match &s.cells {
            None => s.palette[0],
            Some(cells) => s.palette[cells[(((y & 15) << 8) | ((z & 15) << 4) | (x & 15)) as usize] as usize],
        }
    }

    /// `CachedChunkBiomeResolver`: the noise biomes of the 3x3 chunks (index `(dz + 1) * 3 + dx + 1`)
    /// zoomed to blocks for the one in the center.
    pub fn zoom(manager: &BiomeManager, chunks: [&BiomeResolver; 9]) -> Self {
        let center = chunks[4];
        let sections = center.size_y / 4;
        let (min_qx, min_qy, min_qz) = (center.min_qx - 1, center.min_qy - 1, center.min_qz - 1);
        let size_y = (center.size_y + 2) as usize;
        let mut noise = vec![BiomeId(0); 36 * size_y];
        for x in 0..6 {
            for z in 0..6 {
                let chunk = chunks[(((z + 3) >> 2) * 3 + ((x + 3) >> 2)) as usize];
                for y in 0..size_y {
                    noise[(x * 6 + z) as usize * size_y + y] =
                        chunk.get(min_qx + x, min_qy + y as i32, min_qz + z);
                }
            }
        }
        let at = |x: usize, y: usize, z: usize| noise[(x * 6 + z) * size_y + y];
        let sections = (0..sections as usize)
            .map(|section| {
                let base = section * 4;
                let first = at(1, base + 1, 1);
                let uniform = (0..36).all(|c| {
                    let column = c * size_y + base;
                    noise[column..column + 6].iter().all(|b| *b == first)
                });
                if uniform {
                    return SectionBiomes {
                        palette: vec![first],
                        cells: None,
                    };
                }
                let mut palette = vec![first];
                let mut index = |b: BiomeId| match palette.iter().position(|p| *p == b) {
                    Some(i) => i as u8,
                    None => {
                        palette.push(b);
                        (palette.len() - 1) as u8
                    }
                };
                let mut cells = Box::new([0u8; 4096]);
                // The cells between quart centers; the blocks of the outer ones belong half to the
                // neighbours.
                let range = |q: usize| (q * 4).max(2) - 2..(q * 4 + 2).min(16);
                for qx in 0..5 {
                    for qz in 0..5 {
                        for qy in 0..5 {
                            let corners: [BiomeId; 8] = std::array::from_fn(|i| {
                                at(qx + (i >> 2), base + qy + (i >> 1 & 1), qz + (i & 1))
                            });
                            if corners.iter().all(|c| *c == corners[0]) {
                                let id = index(corners[0]);
                                for y in range(qy) {
                                    for z in range(qz) {
                                        for x in range(qx) {
                                            cells[(y << 8) | (z << 4) | x] = id;
                                        }
                                    }
                                }
                                continue;
                            }
                            let fiddles: [[f64; 3]; 8] = std::array::from_fn(|i| {
                                fiddle_vector(
                                    manager.zoom_seed,
                                    min_qx + (qx + (i >> 2)) as i32,
                                    min_qy + (base + qy + (i >> 1 & 1)) as i32,
                                    min_qz + (qz + (i & 1)) as i32,
                                )
                            });
                            for x in range(qx) {
                                for z in range(qz) {
                                    for y in range(qy) {
                                        let fract = |v: usize| ((v + 2) & 3) as f64 / 4.0;
                                        let f = [fract(x), fract(y), fract(z)];
                                        let corner = nearest_corner(&fiddles, f);
                                        cells[(y << 8) | (z << 4) | x] = index(corners[corner]);
                                    }
                                }
                            }
                        }
                    }
                }
                SectionBiomes {
                    palette,
                    cells: Some(cells),
                }
            })
            .collect();
        BlockBiomes {
            min_y: center.min_qy << 2,
            sections,
        }
    }
}

/// The corner of a cell (bits x, y, z) nearest to `fract` after its fiddle; the first one wins ties.
fn nearest_corner(fiddles: &[[f64; 3]; 8], fract: [f64; 3]) -> usize {
    let mut best = 0;
    let mut best_distance = f64::INFINITY;
    for (i, fiddle) in fiddles.iter().enumerate() {
        let axis = |a: usize| {
            let far = (i >> (2 - a) & 1) as f64;
            let d = fract[a] - far + fiddle[a];
            d * d
        };
        let distance = axis(0) + axis(1) + axis(2);
        if best_distance > distance {
            best = i;
            best_distance = distance;
        }
    }
    best
}
