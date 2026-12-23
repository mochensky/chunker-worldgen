//! Biome generation compared with vanilla.

mod common;

use std::sync::Arc;

use chunker_data::{Identifier, McVersion};
use chunker_worldgen::biome::climate::unquantize;
use chunker_worldgen::biome::manager::BiomeManager;
use chunker_worldgen::biome::{
    BiomeRegistry, BiomeSource, BlockBiomes, ClimateSampler, overworld_parameters,
};
use chunker_worldgen::density::SamplerContext;
use chunker_worldgen::random_state::RandomState;
use common::{Oracle, per_version, vanilla_registries, workspace_root};
use serde_json::{Value, json};

// The ported `OverworldBiomeBuilder` must reproduce the data generator report entry by entry.
per_version! {
    fn overworld_preset_matches_datagen_report(version) {
        let path =
            workspace_root().join(format!(
                "vanilla/{version}/generated/reports/biome_parameters/minecraft/overworld.json"
            ));
        let Ok(text) = std::fs::read_to_string(&path) else {
            eprintln!("skipping: {} missing", path.display());
            return;
        };
        let report: Value = serde_json::from_str(&text).unwrap();
        let entries = report["biomes"].as_array().unwrap();
        let ours = overworld_parameters(version);
        assert_eq!(ours.len(), entries.len());
        let param = |p: chunker_worldgen::biome::climate::Parameter| -> Value {
            if p.min == p.max {
                json!(unquantize(p.min))
            } else {
                json!([unquantize(p.min), unquantize(p.max)])
            }
        };
        let to_f32 = |v: &Value| -> Value {
            match v {
                Value::Array(a) => Value::Array(
                    a.iter()
                        .map(|x| json!(x.to_string().parse::<f32>().unwrap()))
                        .collect(),
                ),
                x => json!(x.to_string().parse::<f32>().unwrap()),
            }
        };
        for (i, ((p, biome), e)) in ours.iter().zip(entries).enumerate() {
            assert_eq!(
                e["biome"].as_str().unwrap(),
                format!("minecraft:{biome}"),
                "entry {i}"
            );
            let pr = &e["parameters"];
            for (name, ours) in [
                ("temperature", p.temperature),
                ("humidity", p.humidity),
                ("continentalness", p.continentalness),
                ("erosion", p.erosion),
                ("depth", p.depth),
                ("weirdness", p.weirdness),
            ] {
                assert_eq!(param(ours), to_f32(&pr[name]), "entry {i} {name}");
            }
            assert_eq!(
                json!(unquantize(p.offset)),
                to_f32(&pr["offset"]),
                "entry {i} offset"
            );
        }
    }
}

fn rle(names: &[String]) -> String {
    let mut out = String::from("ok");
    let mut i = 0;
    while i < names.len() {
        let mut j = i;
        while j < names.len() && names[j] == names[i] {
            j += 1;
        }
        out.push_str(&format!(" {}*{}", names[i], j - i));
        i = j;
    }
    out
}

fn check(
    version: McVersion,
    source_name: &str,
    source_json: Value,
    settings_id: &str,
    seed: i64,
    chunks: &[(i32, i32)],
) {
    let Some(reg) = vanilla_registries(version) else {
        return;
    };
    let Some(mut oracle) = Oracle::start(version) else {
        return;
    };
    let biomes = BiomeRegistry::load(&reg.packs).unwrap();
    let settings = reg.noise_settings(&Identifier::new(settings_id)).unwrap();
    let state = Arc::new(RandomState::new(reg.clone(), seed, &settings));
    let climate = ClimateSampler::new(&state, &settings.router);
    let source = BiomeSource::parse(&reg, &biomes, &source_json).unwrap();
    let queries: Vec<String> = chunks
        .iter()
        .map(|(x, z)| format!("biomes {seed} {source_name} {settings_id} {x} {z}"))
        .collect();
    let answers = oracle.query_batch(&queries);
    for ((cx, cz), answer) in chunks.iter().zip(answers) {
        let mut ctx = SamplerContext::cached(Default::default());
        let r = source.resolve_chunk(
            &climate,
            &mut ctx,
            *cx,
            *cz,
            settings.noise.min_y,
            settings.noise.height,
        );
        let mut names = Vec::new();
        for section in 0..r.size_y / 4 {
            for x in 0..4 {
                for y in 0..4 {
                    for z in 0..4 {
                        let b = r.get(r.min_qx + x, r.min_qy + section * 4 + y, r.min_qz + z);
                        names.push(biomes.name(b).path().to_owned());
                    }
                }
            }
        }
        assert_eq!(rle(&names), answer, "{source_name} chunk {cx},{cz}");
    }
}

fn chunks() -> Vec<(i32, i32)> {
    let mut v = vec![(0, 0), (-1, -1), (100, -250), (-3000, 1500), (12345, 678)];
    for i in 0..40 {
        v.push((i * 97 - 2000, 1500 - i * 61));
    }
    v
}

per_version! {
    fn overworld_biomes_match_vanilla(version) {
        let src = json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"});
        check(version, "overworld", src.clone(), "minecraft:overworld", 12345, &chunks());
        check(version, "overworld", src, "minecraft:large_biomes", -42, &chunks());
    }
}

per_version! {
    fn nether_and_end_biomes_match_vanilla(version) {
        check(
            version, "nether",
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"}),
            "minecraft:nether",
            99,
            &chunks(),
        );
        check(
            version, "the_end",
            json!({"type": "minecraft:the_end"}),
            "minecraft:end",
            99,
            &chunks(),
        );
    }
}

/// The biomes 26.4 stores per block.
#[test]
fn block_biomes_match_vanilla() {
    let version = McVersion::V26_4;
    let Some(reg) = vanilla_registries(version) else {
        return;
    };
    let Some(mut oracle) = Oracle::start(version) else {
        return;
    };
    let biomes = BiomeRegistry::load(&reg.packs).unwrap();
    let seed = 4242;
    for (name, settings_id, json, min_y, height) in [
        (
            "overworld",
            "minecraft:overworld",
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}),
            -64,
            384,
        ),
        (
            "nether",
            "minecraft:nether",
            json!({"type": "minecraft:multi_noise", "preset": "minecraft:nether"}),
            0,
            256,
        ),
        (
            "the_end",
            "minecraft:end",
            json!({"type": "minecraft:the_end"}),
            0,
            256,
        ),
    ] {
        let settings = reg.noise_settings(&Identifier::new(settings_id)).unwrap();
        let state = Arc::new(RandomState::new(reg.clone(), seed, &settings));
        let climate = ClimateSampler::new(&state, &settings.router);
        let source = BiomeSource::parse(&reg, &biomes, &json).unwrap();
        let queries: Vec<String> = chunks()
            .iter()
            .map(|(x, z)| format!("blockbiomes {seed} {name} {settings_id} {x} {z} {min_y} {height}"))
            .collect();
        let mut mixed = 0;
        for ((cx, cz), answer) in chunks().into_iter().zip(oracle.query_batch(&queries)) {
            let around: Vec<_> = (0..9)
                .map(|i| {
                    let mut ctx = SamplerContext::cached(Default::default());
                    let (x, z) = (cx + i % 3 - 1, cz + i / 3 - 1);
                    source.resolve_chunk(&climate, &mut ctx, x, z, min_y, height)
                })
                .collect();
            let stored = BlockBiomes::zoom(&BiomeManager::new(seed), std::array::from_fn(|i| &around[i]));
            let mut names = Vec::with_capacity(256 * height as usize);
            for y in min_y..min_y + height {
                for z in 0..16 {
                    for x in 0..16 {
                        names.push(biomes.name(stored.get(x, y, z)).path().to_owned());
                    }
                }
            }
            mixed += (names.iter().any(|n| *n != names[0])) as usize;
            assert_eq!(rle(&names), answer, "{name} chunk {cx},{cz}");
        }
        assert!(mixed > 0, "{name}: no chunk with several biomes");
    }
}
