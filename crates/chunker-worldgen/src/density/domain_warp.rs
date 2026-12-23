//! `DomainWarpFunction` of 26.4: sampling an input at positions moved by other functions.

use super::DensityVolume;
use super::context::SamplerContext;
use super::sampler::SamplerRef;

/// `DomainWarpFunction.Sampler`, and `FlatXzSampler` when `offset_y` is `None` (the input does not
/// depend on Y and is sampled at y = 0).
#[derive(Debug)]
pub struct DomainWarp {
    pub input: SamplerRef,
    pub offset_x: SamplerRef,
    pub offset_y: Option<SamplerRef>,
    pub offset_z: SamplerRef,
}

/// How many single values cost about as much as one block of a volume.
const VALUE_TO_VOLUME_COST: i64 = 16;

impl DomainWarp {
    pub fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let ox = self.offset_x.sample_value(ctx, x, y, z) as i32;
        let wy = match &self.offset_y {
            Some(s) => y.wrapping_add(s.sample_value(ctx, x, y, z) as i32),
            None => 0,
        };
        let oz = self.offset_z.sample_value(ctx, x, y, z) as i32;
        self.input
            .sample_value(ctx, x.wrapping_add(ox), wy, z.wrapping_add(oz))
    }

    pub fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], vol: &DensityVolume) {
        let mut positions = vec![[0i32; 3]; vol.size()];
        self.offset_x.sample_volume(ctx, out, vol);
        let (min_x, max_x) = shift(&mut positions, 0, out, vol, |x, _, _| vol.block_x(x));
        let (min_y, max_y) = match &self.offset_y {
            Some(s) => {
                s.sample_volume(ctx, out, vol);
                shift(&mut positions, 1, out, vol, |_, y, _| vol.block_y(y))
            }
            None => (0, 0),
        };
        self.offset_z.sample_volume(ctx, out, vol);
        let (min_z, max_z) = shift(&mut positions, 2, out, vol, |_, _, z| vol.block_z(z));

        // `shouldSampleNaively`
        let len = |min: i32, max: i32| max as i64 - min as i64 + 1;
        let count = len(min_x, max_x)
            .checked_mul(len(min_y, max_y))
            .and_then(|v| v.checked_mul(len(min_z, max_z)));
        if count.is_some_and(|c| c > i32::MAX as i64 || c > vol.size() as i64 * VALUE_TO_VOLUME_COST) {
            for (o, p) in out.iter_mut().zip(&positions) {
                *o = self.input.sample_value(ctx, p[0], p[1], p[2]);
            }
            return;
        }
        let iv = DensityVolume::blocks(
            max_x - min_x + 1,
            max_y - min_y + 1,
            max_z - min_z + 1,
            min_x,
            min_y,
            min_z,
        );
        let mut ib = ctx.acquire(iv.size());
        self.input.sample_volume(ctx, &mut ib, &iv);
        for (o, p) in out.iter_mut().zip(&positions) {
            *o = ib[iv.index(p[0] - min_x, p[1] - min_y, p[2] - min_z)];
        }
        ctx.release(ib);
    }
}

/// Stores `block + offset` as one coordinate of every position and returns its range.
fn shift(
    positions: &mut [[i32; 3]],
    axis: usize,
    offsets: &[f32],
    vol: &DensityVolume,
    block: impl Fn(i32, i32, i32) -> i32,
) -> (i32, i32) {
    let (mut min, mut max) = (i32::MAX, i32::MIN);
    let mut index = 0;
    for z in 0..vol.size_z {
        for x in 0..vol.size_x {
            for y in 0..vol.size_y {
                let v = block(x, y, z).wrapping_add(offsets[index] as i32);
                min = min.min(v);
                max = max.max(v);
                positions[index][axis] = v;
                index += 1;
            }
        }
    }
    (min, max)
}
