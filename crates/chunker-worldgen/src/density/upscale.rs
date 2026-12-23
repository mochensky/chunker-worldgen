//! `densityfunction.op.upscale` of 26.4: sampling an input on a coarse grid and interpolating it.

use super::DensityVolume;
use super::context::SamplerContext;
use super::sampler::SamplerRef;
use crate::math::{Interval, cube_f32, floor_div, floor_mod, mth_cos_v2, square_f32};

/// `UpscaleFunction.Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UpscaleMode {
    NearestNeighbor,
    InterpolateLinear,
    InterpolateCosine,
    InterpolateCubic,
    BSplineCubic,
}

impl UpscaleMode {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "nearest_neighbor" => Self::NearestNeighbor,
            "interpolate_linear" => Self::InterpolateLinear,
            "interpolate_cosine" => Self::InterpolateCosine,
            "interpolate_cubic" => Self::InterpolateCubic,
            "b_spline_cubic" => Self::BSplineCubic,
            _ => return None,
        })
    }

    fn samples_before(self) -> i32 {
        match self {
            Self::InterpolateCubic | Self::BSplineCubic => 1,
            _ => 0,
        }
    }

    fn samples_after(self) -> i32 {
        match self {
            Self::NearestNeighbor => 0,
            Self::InterpolateLinear | Self::InterpolateCosine => 1,
            Self::InterpolateCubic | Self::BSplineCubic => 2,
        }
    }

    fn sample_count(self) -> i32 {
        self.samples_before() + 1 + self.samples_after()
    }

    fn exact_on_vertex(self) -> bool {
        self != Self::BSplineCubic
    }
}

/// `UpscaleFunction.Axis`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct UpscaleAxis {
    pub mode: UpscaleMode,
    pub cell_size: i32,
}

/// `Upscaler.AxisPlan`.
#[derive(Clone, Copy)]
struct AxisPlan {
    mode: UpscaleMode,
    exactly_aligned: bool,
    sample_count: i32,
    sample_min: i32,
    sample_step: i32,
    cell_count: i32,
    min_cell_output: i32,
    cell_size: i32,
}

fn is_multiple(v: i32, of: i32) -> bool {
    v % of == 0
}

impl UpscaleAxis {
    /// `Axis.planUpsample`; `None` = the steps don't fit the cells, sample every block instead.
    fn plan(&self, min: i32, size: i32, step: i32) -> Option<AxisPlan> {
        let step = if size == 1 { self.cell_size } else { step };
        let max = min + (size - 1) * step;
        let exact = self.mode.exact_on_vertex();
        if is_multiple(step, self.cell_size) && is_multiple(min, self.cell_size) && exact {
            return Some(AxisPlan {
                mode: UpscaleMode::NearestNeighbor,
                exactly_aligned: true,
                sample_count: size,
                sample_min: min,
                sample_step: step,
                cell_count: size,
                min_cell_output: 0,
                cell_size: 1,
            });
        }
        if !is_multiple(self.cell_size, step) {
            return None;
        }
        let min_cell = floor_div(min, self.cell_size);
        let max_cell = floor_div(max, self.cell_size);
        let min_sample = min_cell - self.mode.samples_before();
        let max_aligned = exact && is_multiple(max, self.cell_size);
        let max_sample = max_cell + (self.mode.samples_after() - max_aligned as i32).max(0);
        let relative = min_cell * self.cell_size - min;
        let (min_cell_output, cell_size) = if step != 1 && size != 1 {
            if !is_multiple(relative, step) {
                return None;
            }
            (relative / step, self.cell_size / step)
        } else {
            (relative, self.cell_size)
        };
        Some(AxisPlan {
            mode: self.mode,
            exactly_aligned: false,
            sample_count: max_sample - min_sample + 1,
            sample_min: min_sample * self.cell_size,
            sample_step: self.cell_size,
            cell_count: max_cell - min_cell + 1,
            min_cell_output,
            cell_size,
        })
    }

    /// `Coefficients.modifyRange` over every position in a cell.
    pub fn modify_range(&self, input: Interval) -> Interval {
        let ranges: Vec<Interval> = (0..self.cell_size)
            .map(|i| Coefficients::at(self.mode, i, self.cell_size).modify_range(input))
            .collect();
        Interval::encapsulating_all(&ranges)
    }
}

/// `Upscaler.Coefficients`: the weights of the samples around a position.
#[derive(Clone, Copy)]
enum Coefficients {
    Nearest,
    Linear(f32, f32),
    Cubic([f32; 4]),
}

impl Coefficients {
    fn at(mode: UpscaleMode, index: i32, cell_size: i32) -> Self {
        let a = index as f32 / cell_size as f32;
        match mode {
            UpscaleMode::NearestNeighbor => Self::Nearest,
            UpscaleMode::InterpolateLinear => Self::Linear(1.0 - a, a),
            UpscaleMode::InterpolateCosine => {
                // `Ease.inOutSine`.
                let a = -(mth_cos_v2((std::f32::consts::PI * a) as f64) - 1.0) / 2.0;
                Self::Linear(1.0 - a, a)
            }
            UpscaleMode::InterpolateCubic => Self::Cubic([
                -0.5 * cube_f32(a) + square_f32(a) - 0.5 * a,
                1.5 * cube_f32(a) - 2.5 * square_f32(a) + 1.0,
                -1.5 * cube_f32(a) + 2.0 * square_f32(a) + 0.5 * a,
                0.5 * cube_f32(a) - 0.5 * square_f32(a),
            ]),
            UpscaleMode::BSplineCubic => Self::Cubic([
                cube_f32(1.0 - a) / 6.0,
                (3.0 * cube_f32(a) - 6.0 * square_f32(a) + 4.0) / 6.0,
                (-3.0 * cube_f32(a) + 3.0 * square_f32(a) + 3.0 * a + 1.0) / 6.0,
                cube_f32(a) / 6.0,
            ]),
        }
    }

    /// Weighs `sample(0..)`, the samples along one axis.
    #[inline(always)]
    fn multiply(&self, sample: impl Fn(usize) -> f32) -> f32 {
        match self {
            Self::Nearest => sample(0),
            Self::Linear(c1, c2) => c1 * sample(0) + c2 * sample(1),
            Self::Cubic([c1, c2, c3, c4]) => {
                c1 * sample(0) + c2 * sample(1) + c3 * sample(2) + c4 * sample(3)
            }
        }
    }

    fn modify_range(&self, input: Interval) -> Interval {
        let all: &[f32] = match self {
            Self::Nearest => &[1.0],
            Self::Linear(c1, c2) => &[*c1, *c2],
            Self::Cubic(c) => c,
        };
        let mut sum = Interval::of_exact(0.0);
        for &c in all {
            sum = Interval::add(sum, Interval::mul(input, Interval::of_exact(c)));
        }
        sum
    }
}

/// One output position along an axis: its cell and the weights inside the cell.
struct Position {
    cell: i32,
    in_cell: i32,
    coefficients: Coefficients,
}

impl AxisPlan {
    fn positions(&self, size: i32) -> Vec<Position> {
        let table: Vec<Coefficients> = (0..self.cell_size)
            .map(|i| Coefficients::at(self.mode, i, self.cell_size))
            .collect();
        (0..size)
            .map(|out| {
                let relative = out - self.min_cell_output;
                let (cell, in_cell) = (relative / self.cell_size, relative % self.cell_size);
                debug_assert!(relative >= 0 && cell < self.cell_count);
                Position {
                    cell,
                    in_cell,
                    coefficients: table[in_cell as usize],
                }
            })
            .collect()
    }

    /// Index of a cell's `offset`-th sample; past the end the last one repeats (its weight is 0).
    #[inline(always)]
    fn sample(&self, cell: i32, offset: usize) -> usize {
        (cell + offset as i32).min(self.sample_count - 1) as usize
    }
}

/// `UpscaleFunction.Sampler` and `NearestNeighborSampler`.
#[derive(Debug)]
pub struct Upscale {
    pub input: SamplerRef,
    pub x: UpscaleAxis,
    pub y: UpscaleAxis,
    pub z: UpscaleAxis,
}

impl Upscale {
    fn all_nearest(&self) -> bool {
        [self.x, self.y, self.z]
            .iter()
            .all(|a| a.mode == UpscaleMode::NearestNeighbor)
    }

    pub fn sample_value(&self, ctx: &mut SamplerContext, x: i32, y: i32, z: i32) -> f32 {
        let (sx, sy, sz) = (self.x.cell_size, self.y.cell_size, self.z.cell_size);
        let (ix, iy, iz) = (floor_mod(x, sx), floor_mod(y, sy), floor_mod(z, sz));
        if self.all_nearest() {
            return self.input.sample_value(ctx, x - ix, y - iy, z - iz);
        }
        let on_vertex = |i: i32, a: &UpscaleAxis| i == 0 && a.mode.exact_on_vertex();
        if on_vertex(ix, &self.x) && on_vertex(iy, &self.y) && on_vertex(iz, &self.z) {
            return self.input.sample_value(ctx, x, y, z);
        }
        let vol = DensityVolume::new(
            self.x.mode.sample_count(),
            self.y.mode.sample_count(),
            self.z.mode.sample_count(),
            x - ix - self.x.mode.samples_before() * sx,
            y - iy - self.y.mode.samples_before() * sy,
            z - iz - self.z.mode.samples_before() * sz,
            sx,
            sy,
            sz,
        );
        let mut buf = ctx.acquire(vol.size());
        self.input.sample_volume(ctx, &mut buf, &vol);
        let cx = Coefficients::at(self.x.mode, ix, sx);
        let cy = Coefficients::at(self.y.mode, iy, sy);
        let cz = Coefficients::at(self.z.mode, iz, sz);
        let v = cy.multiply(|sy| {
            cz.multiply(|sz| cx.multiply(|sx| buf[vol.index(sx as i32, sy as i32, sz as i32)]))
        });
        ctx.release(buf);
        v
    }

    pub fn sample_volume(&self, ctx: &mut SamplerContext, out: &mut [f32], vol: &DensityVolume) {
        if self.all_nearest() {
            return self.sample_nearest(ctx, out, vol);
        }
        let plans = |v: &DensityVolume| {
            Some((
                self.x.plan(v.min_x, v.size_x, v.step_x)?,
                self.y.plan(v.min_y, v.size_y, v.step_y)?,
                self.z.plan(v.min_z, v.size_z, v.step_z)?,
            ))
        };
        if let Some((x, y, z)) = plans(vol) {
            return self.sample_and_upscale(ctx, out, vol, x, y, z);
        }
        // `sampleAndUpscaleFallback`
        let bv = DensityVolume::blocks(
            (vol.size_x - 1) * vol.step_x + 1,
            (vol.size_y - 1) * vol.step_y + 1,
            (vol.size_z - 1) * vol.step_z + 1,
            vol.min_x,
            vol.min_y,
            vol.min_z,
        );
        let (x, y, z) = plans(&bv).expect("single blocks fit any cell");
        let mut bb = ctx.acquire(bv.size());
        self.sample_and_upscale(ctx, &mut bb, &bv, x, y, z);
        for z in 0..vol.size_z {
            for x in 0..vol.size_x {
                for y in 0..vol.size_y {
                    out[vol.index(x, y, z)] = bb[bv.index(x * vol.step_x, y * vol.step_y, z * vol.step_z)];
                }
            }
        }
        ctx.release(bb);
    }

    fn sample_nearest(&self, ctx: &mut SamplerContext, out: &mut [f32], vol: &DensityVolume) {
        let (sx, sy, sz) = (self.x.cell_size, self.y.cell_size, self.z.cell_size);
        if vol.fits_on_grid(sx, sy, sz) {
            return self.input.sample_volume(ctx, out, vol);
        }
        // First cell and number of cells along an axis.
        let cells = |min: i32, size: i32, step: i32, cell: i32| {
            let first = floor_div(min, cell);
            (first, floor_div(min + (size - 1) * step, cell) - first + 1)
        };
        let (min_x, count_x) = cells(vol.min_x, vol.size_x, vol.step_x, sx);
        let (min_y, count_y) = cells(vol.min_y, vol.size_y, vol.step_y, sy);
        let (min_z, count_z) = cells(vol.min_z, vol.size_z, vol.step_z, sz);
        let cv = DensityVolume::new(
            count_x,
            count_y,
            count_z,
            min_x * sx,
            min_y * sy,
            min_z * sz,
            sx,
            sy,
            sz,
        );
        let mut cb = ctx.acquire(cv.size());
        self.input.sample_volume(ctx, &mut cb, &cv);
        let mut index = 0;
        for z in 0..vol.size_z {
            let cz = floor_div(vol.block_z(z), sz) - min_z;
            for x in 0..vol.size_x {
                let cx = floor_div(vol.block_x(x), sx) - min_x;
                let column = cv.index(cx, 0, cz);
                for y in 0..vol.size_y {
                    out[index] = cb[column + (floor_div(vol.block_y(y), sy) - min_y) as usize];
                    index += 1;
                }
            }
        }
        ctx.release(cb);
    }

    /// `sampleAndUpscale` + `PolymorphicUpscaler.doUpscale`. Vanilla walks cell by cell; a value only
    /// depends on the samples around it, so this walks the output and interpolates X, Z, then Y
    /// with the same float operations.
    fn sample_and_upscale(
        &self,
        ctx: &mut SamplerContext,
        out: &mut [f32],
        vol: &DensityVolume,
        x: AxisPlan,
        y: AxisPlan,
        z: AxisPlan,
    ) {
        if x.exactly_aligned && y.exactly_aligned && z.exactly_aligned {
            return self.input.sample_volume(ctx, out, vol);
        }
        let cv = DensityVolume::new(
            x.sample_count,
            y.sample_count,
            z.sample_count,
            x.sample_min,
            y.sample_min,
            z.sample_min,
            x.sample_step,
            y.sample_step,
            z.sample_step,
        );
        let mut cb = ctx.acquire(cv.size());
        self.input.sample_volume(ctx, &mut cb, &cv);

        let (px, py, pz) = (
            x.positions(vol.size_x),
            y.positions(vol.size_y),
            z.positions(vol.size_z),
        );
        // The runs of `py` in one cell, `(cell, first, last)`, and the offsets inside the cells.
        let mut runs_y: Vec<(i32, usize, usize)> = Vec::with_capacity(y.cell_count as usize);
        for (i, p) in py.iter().enumerate() {
            match runs_y.last_mut() {
                Some((cell, _, last)) if *cell == p.cell => *last = i + 1,
                _ => runs_y.push((p.cell, i, i + 1)),
            }
        }
        let in_cell_y: Vec<f32> = py.iter().map(|p| p.in_cell as f32).collect();
        let ny = cv.size_y as usize;
        let mut plane = ctx.acquire(cv.size_z as usize * ny);
        let mut column = ctx.acquire(ny);
        // A linear Z next to a nearest Y is stepped instead of weighed (`fillCellZy`).
        let step_z = z.mode == UpscaleMode::InterpolateLinear && y.mode == UpscaleMode::NearestNeighbor;
        let (inv_y, inv_z) = (1.0 / y.cell_size as f32, 1.0 / z.cell_size as f32);
        for (ox, px) in px.iter().enumerate() {
            for sz in 0..cv.size_z as usize {
                let base = |offset: usize| {
                    let start = cv.index(x.sample(px.cell, offset) as i32, 0, sz as i32);
                    &cb[start..start + ny]
                };
                weigh(&px.coefficients, base, &mut plane[sz * ny..(sz + 1) * ny]);
            }
            for (oz, pz) in pz.iter().enumerate() {
                let base = |offset: usize| {
                    let start = z.sample(pz.cell, offset) * ny;
                    &plane[start..start + ny]
                };
                if step_z {
                    let (s0, s1) = (base(0), base(1));
                    for (o, (&v0, &v1)) in column.iter_mut().zip(s0.iter().zip(s1)) {
                        *o = v0 + (v1 - v0) * inv_z * pz.in_cell as f32;
                    }
                } else {
                    weigh(&pz.coefficients, base, &mut column);
                }
                let start = vol.index(ox as i32, 0, oz as i32);
                let out = &mut out[start..start + vol.size_y as usize];
                match y.mode {
                    UpscaleMode::NearestNeighbor => {
                        for (o, p) in out.iter_mut().zip(&py) {
                            *o = column[p.cell as usize];
                        }
                    }
                    UpscaleMode::InterpolateLinear => {
                        // Cell by cell: the slope is the same inside one.
                        for (cell, first, last) in &runs_y {
                            let v0 = column[*cell as usize];
                            let slope = (column[y.sample(*cell, 1)] - v0) * inv_y;
                            for (o, p) in out[*first..*last].iter_mut().zip(&in_cell_y[*first..*last]) {
                                *o = v0 + slope * p;
                            }
                        }
                    }
                    _ => {
                        for (o, p) in out.iter_mut().zip(&py) {
                            *o = p.coefficients.multiply(|i| column[y.sample(p.cell, i)]);
                        }
                    }
                }
            }
        }
        ctx.release(column);
        ctx.release(plane);
        ctx.release(cb);
    }
}

/// Weighs whole rows of samples, `row(offset)` being the row of a cell's `offset`-th sample.
#[inline(always)]
fn weigh<'a>(coefficients: &Coefficients, row: impl Fn(usize) -> &'a [f32], out: &mut [f32]) {
    match coefficients {
        Coefficients::Nearest => out.copy_from_slice(row(0)),
        Coefficients::Linear(c1, c2) => {
            for (o, (a, b)) in out.iter_mut().zip(row(0).iter().zip(row(1))) {
                *o = c1 * a + c2 * b;
            }
        }
        Coefficients::Cubic([c1, c2, c3, c4]) => {
            let (a, b, c, d) = (row(0), row(1), row(2), row(3));
            for (i, o) in out.iter_mut().enumerate() {
                *o = c1 * a[i] + c2 * b[i] + c3 * c[i] + c4 * d[i];
            }
        }
    }
}
