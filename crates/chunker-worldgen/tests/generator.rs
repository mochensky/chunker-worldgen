//! The generator without a world folder: areas, details and the structure filter. Needs the server
//! jars (`cargo xtask vanilla --version V`), like the oracle tests, but no Java.

mod common;

use std::path::Path;

use chunker_data::blocks::BlockState;
use chunker_data::{Identifier, McVersion};
use chunker_nbt::Compound;
use chunker_worldgen::chunk::{HeightmapKind, ProtoChunk};
use chunker_worldgen::{Detail, Generator, GeneratorOptions, StructureFilter};
use common::per_version;

fn generator(version: McVersion, structures: StructureFilter) -> Option<Generator> {
    let jar =
        Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../vanilla/{version}/server-{version}.jar"));
    if !jar.is_file() {
        eprintln!("skipping: {} missing", jar.display());
        return None;
    }
    let mut options = GeneratorOptions::new(version, 12345);
    options.server_jar = Some(jar);
    options.allow_download = false;
    options.structures = structures;
    Some(Generator::new(options).unwrap())
}

fn starts(nbt: &Compound) -> Vec<String> {
    nbt.get_compound("structures")
        .and_then(|s| s.get_compound("starts"))
        .map(|s| s.iter().map(|(id, _)| id.to_owned()).collect())
        .unwrap_or_default()
}

/// The top block of a column and the height of its ground.
fn surface(chunk: &mut ProtoChunk, x: i32, z: i32) -> (i32, BlockState, i32) {
    let y = chunk.height_at(HeightmapKind::WorldSurface, x, z);
    (
        y,
        chunk.get_block(x, y, z),
        chunk.height_at(HeightmapKind::OceanFloor, x, z),
    )
}

per_version! {
    fn areas_give_the_same_chunks(version) {
        let Some(generator) = generator(version, StructureFilter::All) else { return };
        let dimension = generator.dimension("minecraft:overworld").unwrap();
        let area = dimension.generate(-3..=1, 4..=6, Detail::Terrain);
        let positions: Vec<_> = area.iter().map(|c| (c.x, c.z)).collect();
        let expected: Vec<_> = (4..=6).flat_map(|z| (-3..=1).map(move |x| (x, z))).collect();
        assert_eq!(positions, expected);
        let one = dimension.generate(0..=0, 5..=5, Detail::Terrain);
        assert_eq!(dimension.chunk_nbt(&one[0]), dimension.chunk_nbt(&area[8]));

        let features = dimension.generate(-1..=1, 4..=5, Detail::Features);
        let again = dimension.generate(-1..=1, 4..=5, Detail::Features);
        assert_eq!(features.len(), 6);
        for (a, b) in features.iter().zip(&again) {
            assert_eq!(dimension.chunk_nbt(a), dimension.chunk_nbt(b));
        }
        #[allow(clippy::reversed_empty_ranges)]
        let nothing = dimension.generate(1..=0, 0..=5, Detail::Terrain);
        assert!(nothing.is_empty());
    }

    fn every_dimension_generates(version) {
        let Some(generator) = generator(version, StructureFilter::All) else { return };
        let dimensions = generator.dimensions();
        assert_eq!(dimensions.len(), 3);
        for info in dimensions {
            let dimension = generator.dimension(&info.id).unwrap();
            for detail in [Detail::Surface, Detail::Features] {
                let chunks = dimension.generate(0..=1, 0..=0, detail);
                assert!(chunks.iter().all(|c| c.highest_filled_section_index() >= 0), "{} {detail:?}", info.id);
            }
        }
        assert!(generator.dimension("minecraft:nowhere").is_err());
    }

    fn structure_filter_keeps_the_places(version) {
        let Some(all) = generator(version, StructureFilter::All) else { return };
        let area = |g: &Generator| {
            let d = g.dimension("minecraft:overworld").unwrap();
            let chunks = d.generate(-24..=7, -64..=-33, Detail::Terrain);
            chunks.iter().map(|c| starts(&d.chunk_nbt(c))).collect::<Vec<_>>()
        };
        let all = area(&all);
        let villages: Vec<Vec<String>> = all
            .iter()
            .map(|ids| ids.iter().filter(|id| id.contains(":village_")).cloned().collect())
            .collect();
        assert!(villages.iter().any(|v| !v.is_empty()), "no village in the area");
        assert_ne!(all, villages, "only villages in the area");

        for id in ["villages", "village_plains"] {
            let only = StructureFilter::Only(vec![Identifier::vanilla(id)]);
            assert_eq!(area(&generator(version, only).unwrap()), villages, "{id}");
        }
        let none = area(&generator(version, StructureFilter::None).unwrap());
        assert!(none.iter().all(Vec::is_empty));

        let unknown = StructureFilter::Only(vec![Identifier::vanilla("villagez")]);
        let error = generator(version, unknown).unwrap().dimension("minecraft:overworld");
        assert!(error.err().unwrap().to_string().contains("villagez"));
    }

    fn surface_detail_matches_the_terrain(version) {
        // Structures make space in the terrain, which the surface alone doesn't know.
        let Some(generator) = generator(version, StructureFilter::None) else { return };
        let dimension = generator.dimension("minecraft:overworld").unwrap();
        let (mut columns, mut different, mut whole) = (0, 0, 0);
        for i in 0..24 {
            let (x, z) = (i * 397 - 4000, i * 1013 - 9000);
            let mut fast = dimension.generate(x..=x + 7, z..=z + 7, Detail::Surface);
            let mut full = dimension.generate(x..=x + 7, z..=z + 7, Detail::Terrain);
            for (a, b) in fast.iter_mut().zip(&mut full) {
                let bottom = a.min_y;
                whole += (a.get_block(8, bottom, 8) != BlockState::AIR) as i32;
                for c in 0..256 {
                    columns += 1;
                    different += (surface(a, c & 15, c >> 4) != surface(b, c & 15, c >> 4)) as i32;
                }
            }
        }
        assert!(different * 10_000 <= columns, "{different} of {columns} columns differ");
        assert!(whole < 80, "{whole} chunks built whole");
    }
}
