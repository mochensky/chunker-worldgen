//! Density functions compared bit-for-bit with vanilla via the Java oracle.

mod common;

use chunker_data::{Identifier, McVersion};
use chunker_worldgen::density::{DensityVolume, Df, SamplerContext, axes};
use chunker_worldgen::random_state::RandomState;
use chunker_worldgen::registry::WorldgenRegistries;
use common::{Oracle, java_hash, per_version, vanilla_order, vanilla_registries};
use serde_json::{Value, json};
use std::sync::Arc;

/// Checks one oracle answer.
type Check = Box<dyn Fn(&str)>;

const ROUTER_FIELDS: &[&str] = &[
    "temperature",
    "vegetation",
    "continents",
    "erosion",
    "depth",
    "ridges",
    "chunk_surface_level",
    "final_density",
];

fn router_fn(settings: &chunker_worldgen::settings::NoiseGeneratorSettings, field: &str) -> Df {
    let r = &settings.router;
    match field {
        "temperature" => r.temperature.clone(),
        "vegetation" => r.vegetation.clone(),
        "continents" => r.continents.clone(),
        "erosion" => r.erosion.clone(),
        "depth" => r.depth.clone(),
        "ridges" => r.ridges.clone(),
        "chunk_surface_level" => r.chunk_surface_level.clone(),
        "final_density" => r.final_density.clone(),
        _ => unreachable!(),
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self, bound: i32) -> i32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) % bound as u64) as i32
    }
}

fn check_settings(version: McVersion, settings_id: &str, seed: i64, points: usize, volumes: &[[i32; 9]]) {
    let Some(reg) = vanilla_registries(version) else {
        return;
    };
    let settings = reg.noise_settings(&Identifier::new(settings_id)).unwrap();
    let functions: Vec<(String, Df)> = ROUTER_FIELDS
        .iter()
        .map(|f| (format!("router.{f}"), router_fn(&settings, f)))
        .collect();
    check_functions(version, &reg, settings_id, seed, &functions, points, volumes);
}

/// Compares functions with vanilla, at random points and over whole volumes.
fn check_functions(
    version: McVersion,
    reg: &Arc<WorldgenRegistries>,
    settings_id: &str,
    seed: i64,
    functions: &[(String, Df)],
    points: usize,
    volumes: &[[i32; 9]],
) {
    let Some(mut oracle) = Oracle::start(version) else {
        return;
    };
    let settings = reg.noise_settings(&Identifier::new(settings_id)).unwrap();
    let state = Arc::new(RandomState::new(reg.clone(), seed, &settings));
    let (min_y, height) = (settings.noise.min_y, settings.noise.height);

    let mut rng = Lcg(seed as u64 ^ 0x9E3779B97F4A7C15);
    let mut queries = Vec::new();
    let mut expected: Vec<Check> = Vec::new();
    for (name, f) in functions {
        let sampler = state.sampler(f);
        for _ in 0..points {
            let x = rng.next(60000) - 30000;
            let y = min_y + rng.next(height);
            let z = rng.next(60000) - 30000;
            queries.push(format!("density {seed} {settings_id} {name} {x} {y} {z}"));
            let uncached = sampler.sample_value(&mut SamplerContext::uncached(), x, y, z);
            let cached = sampler.sample_value(&mut SamplerContext::cached(Default::default()), x, y, z);
            let name = name.clone();
            expected.push(Box::new(move |line: &str| {
                let want = format!("ok {} {}", uncached.to_bits() as i32, cached.to_bits() as i32);
                assert_eq!(line, want, "density {name} at {x} {y} {z}");
            }));
        }
        for &v in volumes {
            let vol = DensityVolume::new(v[3], v[4], v[5], v[0], v[1], v[2], v[6], v[7], v[8]);
            let mut buf = vec![0.0f32; vol.size()];
            sampler.sample_volume(&mut SamplerContext::cached(Default::default()), &mut buf, &vol);
            queries.push(format!(
                "volume {seed} {settings_id} {name} {} {} {} {} {} {} {} {} {}",
                v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]
            ));
            let name = name.clone();
            let buf = vanilla_order(version, &vol, &buf);
            expected.push(Box::new(move |line: &str| {
                let mut parts = line.split(' ').skip(1);
                let hash: i64 = parts.next().unwrap().parse().unwrap();
                for p in parts {
                    let (idx, bits) = p.split_once(':').unwrap();
                    let idx: usize = idx.parse().unwrap();
                    let bits: i32 = bits.parse().unwrap();
                    assert_eq!(buf[idx].to_bits() as i32, bits, "volume {name} {v:?} index {idx}");
                }
                assert_eq!(java_hash(&buf), hash, "volume {name} {v:?} hash");
            }));
        }
    }
    let answers = oracle.query_batch(&queries);
    for (line, check) in answers.iter().zip(expected.iter()) {
        check(line);
    }
}

/// Volumes that hit every way of fitting a grid: single blocks, steps that divide a cell, that are
/// multiples of it, that fit neither, single columns, unaligned corners.
const ODD_VOLUMES: &[[i32; 9]] = &[
    [-37, 13, 71, 7, 9, 5, 1, 1, 1],
    [512, 0, 512, 5, 1, 5, 4, 1, 4],
    [510, -8, -513, 6, 12, 7, 2, 2, 2],
    [64, -16, -32, 3, 5, 3, 8, 16, 16],
    [5, 7, -11, 4, 6, 4, 3, 5, 3],
    [-3, -64, 9, 1, 128, 1, 1, 1, 1],
];

per_version! {
    /// Every density function in the vanilla registry, not only what the routers reach.
    fn registered_functions_match_vanilla(version) {
        let Some(reg) = vanilla_registries(version) else {
            return;
        };
        let functions: Vec<(String, Df)> = reg
            .packs
            .list("worldgen/density_function")
            .into_iter()
            .map(|id| {
                let f = reg.parse_density_function(&json!(id.as_str())).unwrap();
                (id.to_string(), f)
            })
            // `find_top_surface` takes single layers only.
            .filter(|(_, f)| f.domain_axes() & axes::Y != 0 || f.domain_axes() == 0)
            .collect();
        assert!(functions.len() > 20);
        check_functions(version, &reg, "minecraft:overworld", 99, &functions, 6, ODD_VOLUMES);
    }
}

/// The nodes 26.4 added, with modes and cell sizes the vanilla data does not use.
#[test]
fn upscale_and_domain_warp_match_vanilla() {
    let version = McVersion::V26_4;
    let Some(reg) = vanilla_registries(version) else {
        return;
    };
    let noise = |xz: f64, y: f64| json!({"type": "noise", "noise": "minecraft:cave_layer", "xz_scale": xz, "y_scale": y});
    let axis = |mode: &str, size: i32| json!({"mode": mode, "cell_size": size});
    const MODES: [&str; 5] = [
        "nearest_neighbor",
        "interpolate_linear",
        "interpolate_cosine",
        "interpolate_cubic",
        "b_spline_cubic",
    ];
    let mut all = Vec::new();
    for x in MODES {
        for y in MODES {
            for z in ["nearest_neighbor", "interpolate_linear", "interpolate_cubic"] {
                all.push(json!({"type": "upscale", "input": noise(3.0, 5.0),
                    "x": axis(x, 4), "y": axis(y, 8), "z": axis(z, 6)}));
            }
        }
    }
    let times = |f: Value, by: f64| json!({"type": "mul", "left": f, "right": by});
    let nested = json!({"type": "upscale", "input": noise(1.0, 1.0),
        "x": axis("interpolate_linear", 4), "y": axis("interpolate_linear", 8), "z": axis("interpolate_linear", 4)});
    all.extend([
        json!({"type": "domain_warp", "input": noise(1.0, 1.0), "offset_x": times(noise(2.0, 2.0), 9.0),
            "offset_y": times(noise(3.0, 1.0), 6.5), "offset_z": times(noise(1.0, 3.0), 12.0)}),
        json!({"type": "domain_warp", "input": noise(1.0, 1.0), "offset_y": times(noise(3.0, 1.0), 400.0)}),
        json!({"type": "domain_warp", "input": noise(1.0, 0.0), "offset_x": times(noise(2.0, 2.0), 30.0)}),
        json!({"type": "domain_warp", "input": noise(1.0, 1.0), "offset_x": -3.7, "offset_y": 5.2, "offset_z": 11.9}),
        json!({"type": "domain_warp", "input": nested, "offset_x": times(noise(2.0, 2.0), 9.0)}),
        json!({"type": "gradient", "axis": "y", "from_coordinate": {"above_bottom": 8},
            "to_coordinate": {"relative_to_sea_level": 3}, "from_value": 1.5, "to_value": -2.0}),
        json!({"type": "gradient", "axis": "y", "from_coordinate": {"below_top": 20},
            "to_coordinate": 100, "from_value": 0.1, "to_value": 0.7}),
        json!({"type": "clamp", "input": noise(2.0, 2.0), "min": 0.0, "max": 0.25}),
        json!({"type": "clamp", "input": noise(2.0, 2.0), "min": -100.0, "max": 0.0}),
    ]);
    let functions: Vec<(String, Df)> = all
        .iter()
        .map(|j| (j.to_string(), reg.parse_density_function(j).unwrap()))
        .collect();
    check_functions(
        version,
        &reg,
        "minecraft:overworld",
        7,
        &functions,
        4,
        ODD_VOLUMES,
    );
}

per_version! {
    fn overworld_density_matches_vanilla(version) {
        check_settings(
            version, "minecraft:overworld",
            12345,
            40,
            &[
                [0, -64, 0, 16, 384, 16, 1, 1, 1],
                [-4096, -64, 3200, 16, 384, 16, 1, 1, 1],
                [160, -64, -320, 5, 49, 5, 4, 8, 4],
                [-37, 13, 71, 7, 9, 5, 1, 1, 1],
                [512, 0, 512, 5, 1, 5, 4, 1, 4],
            ],
        );
    }
}

per_version! {
    fn other_overworld_presets_match_vanilla(version) {
        let vols = [
            [1024, -64, -2048, 16, 384, 16, 1, 1, 1],
            [32, -64, 32, 3, 49, 3, 4, 8, 4],
        ];
        check_settings(version, "minecraft:amplified", -987654321, 15, &vols);
        check_settings(version, "minecraft:large_biomes", 42, 15, &vols);
    }
}

per_version! {
    fn nether_and_end_density_match_vanilla(version) {
        check_settings(version, "minecraft:nether", 777, 20, &[[48, 0, -96, 16, 128, 16, 1, 1, 1]]);
        check_settings(
            version, "minecraft:end",
            777,
            20,
            &[
                [1000, 0, -64, 16, 128, 16, 1, 1, 1],
                [0, 0, 0, 16, 128, 16, 1, 1, 1],
            ],
        );
    }
}
