# chunker-worldgen

A Rust library for Minecraft Java Edition world generation. Generate individual chunks in memory or pre-generate an area of an existing world and save it as Anvil region files.

Supports **Minecraft Java Edition 26.3, 26.4 and 26.4.1** in one library: the version is an ordinary value, so a program can work with several versions at once.

> [!NOTE]
> The supported data versions are `5023` (26.3), `5136` (26.4) and `5141` (26.4.1). Tests compare individual generation steps with vanilla. Decoration order and unseeded entity values can vary between runs.

## Contents

- **Setup**
  - [Features](#features)
  - [Requirements](#requirements)
  - [Installation](#installation)
- **Generation**
  - [Generating chunks in memory](#generating-chunks-in-memory)
  - [Pre-generating a world](#pre-generating-a-world)
  - [Lower-level API](#lower-level-api)
- **Reference**
  - [What is not implemented](#what-is-not-implemented)
  - [Performance](#performance)
- **Project details**
  - [Development](#development)
  - [Data sources](#data-sources)
  - [World format notes](#world-format-notes)
  - [License](#license)
  - [Project structure](#project-structure)

## Features

- **Biomes** - multi-noise sources with the Overworld and Nether presets, The End, fixed and checkerboard sources.
- **Terrain** - noise fill, aquifers, surface rules, ore veins, caves and canyons, heightmaps.
- **Structures** - starts and references of every structure type: jigsaw structures (villages, ancient cities, trial chambers, bastions, ...), strongholds with their rings, mineshafts, fortresses, monuments, mansions, End cities and the rest.
- **Terrain adaptation** - the beardifier: terrain under villages, ancient cities and other structures is shaped like in vanilla.
- **Features** - the whole `features` step: every placed feature (ores, trees, lakes, geodes, ...), structure pieces with processors, block entities with loot tables, scheduled ticks.
- **Structure mobs** - villagers, iron golems, cats and farm animals in villages, piglins in bastions, drowned in ocean ruins, illagers in mansions and the rest, finalized like vanilla (`Mob.finalizeSpawn`): variants by biome, villager types, equipment, enchantments, chicken and zombie nautilus jockeys.
- **Vanilla data at runtime** - worldgen JSON and structure templates are read from the official server jar, together with the world's own data packs.
- **Vanilla formats** - chunk NBT, Anvil region files (`.mca` / `.mcc`), NBT reading and writing.
- **Verified against vanilla** - the tests run the real server classes and compare the results bit for bit.
- **Pre-generation** - `World` opens a server or world folder and generates an area in parallel, with progress, pause, resume after a restart and map previews.
- **Performance** - use [the benchmark](#performance) to measure terrain generation on your hardware.

## Requirements

- Rust 1.90+
- Internet access on the first run (to download the server jar from Mojang), or a server jar on disk
- JDK 25 for the Java verification tools. The Rust library runs without Java.

## Installation

### Option 1: crates.io (recommended)

```toml
[dependencies]
chunker-worldgen = "0.3.0"
```

Add any crates you import directly to the same `[dependencies]` section. The lower-level example also uses `serde_json`.

```toml
chunker-data = "0.3.0"
chunker-anvil = "0.3.0"
chunker-nbt = "0.3.0"
serde_json = { version = "1", features = ["arbitrary_precision"] }
```

What each crate does:

- `chunker-worldgen` - world generation
- `chunker-data` - identifiers, data packs, tags, block registry, server jar lookup and download
- `chunker-anvil` - region files and chunk compression
- `chunker-nbt` - NBT

Generation is CPU-heavy, so build in release mode. To keep debug builds usable, optimize these crates in your dev profile:

```toml
[profile.dev.package.chunker-worldgen]
opt-level = 3
```

### Option 2: Git or a local copy

The latest code from the repository:

```toml
[dependencies]
chunker-worldgen = { git = "https://github.com/mochensky/chunker-worldgen" }
```

Or a local copy:

```bash
git clone https://github.com/mochensky/chunker-worldgen
```

```toml
[dependencies]
chunker-worldgen = { path = "../chunker-worldgen/crates/chunker-worldgen" }
chunker-data = { path = "../chunker-worldgen/crates/chunker-data" }
```

> [!TIP]
> Start with `Generator` for chunks in memory and with `World` and `JobSpec` for existing worlds. Use the lower-level modules when you need to control individual generation steps.

## Generating chunks in memory

`Generator` needs a version and a seed, no world folder. The vanilla server JAR is downloaded from Mojang into `server-jars/` on the first run.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use chunker_data::McVersion;
    use chunker_worldgen::{Detail, Generator, GeneratorOptions};

    let generator = Generator::new(GeneratorOptions::new(McVersion::V26_4, 12345))?;
    let overworld = generator.dimension("minecraft:overworld")?;

    for chunk in overworld.generate(0..=3, 0..=3, Detail::Features) {
        let block = chunk.blocks.describe(chunk.get_block(chunk.x * 16, 62, chunk.z * 16));
        println!("{} {}: {block}", chunk.x, chunk.z);
    }
    Ok(())
}
```

`generate` takes ranges of chunk coordinates and works on all cores. One call for a large area costs less than many small ones, because decoration also needs the chunks around the area. `overworld.chunk_nbt(&chunk)` returns the NBT that the server stores in region files.

`Detail` says how far the chunks are taken:

| `Detail` | Result |
|---|---|
| `Features` | the finished chunk: terrain, ores, plants, trees, structures with loot and mobs |
| `Terrain` | the chunk before decoration: terrain, caves, fluids and surface blocks |
| `Surface` | only the blocks around the surface, about twice as fast as `Terrain`. Meant for maps. Deeper blocks stay air, so don't save such chunks to a world. |

`GeneratorOptions` has more settings:

```rust
use chunker_data::{Identifier, McVersion, PackSource};
use chunker_worldgen::{GeneratorOptions, StructureFilter};

let mut options = GeneratorOptions::new(McVersion::V26_3, 12345);
options.preset = Identifier::vanilla("large_biomes");
options.structures = StructureFilter::Only(vec![Identifier::vanilla("villages")]);
options.data_packs.push(PackSource::directory("my-world/datapacks/my_pack"));
options.server_jar = Some("server.jar".into());
```

- `preset` - a world preset: `normal`, `large_biomes`, `amplified` or one from a data pack.
- `structures` - `All`, `None` or `Only` the listed structures or structure sets. The remaining structures stay where vanilla puts them.
- `data_packs` - data packs on top of the vanilla one, the last one wins.
- `spawn` - difficulty and world time, see [Difficulty and time of the world](#difficulty-and-time-of-the-world).
- `server_jar`, `cache_dir`, `allow_download` - where the vanilla data comes from.

`WorldOptions` has the same `structures` option for existing worlds.

## Pre-generating a world

> [!IMPORTANT]
> Stop the server or close the single-player world and make a backup before writing to it.

`World::open` reads the server or world folder. A job takes `session.lock` before writing. With `decorate: true` it saves chunks at `features`, leaving lighting and initial mob spawning to the server.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use std::path::PathBuf;
    use chunker_worldgen::job::{JobSpec, Shape};
    use chunker_worldgen::{World, WorldOptions};

    let world = World::open(WorldOptions {
        path: PathBuf::from("my-server"),
        server_jar: None,
        cache_dir: PathBuf::from("cache"),
        allow_download: true,
        ..Default::default()
    })?;

    let job = world.start(JobSpec {
        dimension: "minecraft:overworld".into(),
        center_x: 0,
        center_z: 0,
        radius: 1024,
        radius_z: None,
        shape: Shape::Square,
        skip_existing: true,
        threads: 0,
        decorate: true,
    })?;

    while job.is_active() {
        let s = job.snapshot();
        println!("{}/{} chunks, {:.0} chunks/s", s.generated_chunks + s.skipped_chunks, s.total_chunks, s.chunks_per_second);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    world.wait();
    if let Some(error) = job.snapshot().error {
        return Err(error.into());
    }
    Ok(())
}
```

What the job does:

- **Order** - regions nearest to the center first; terrain in parallel, then the `features` step in 9 phases, so that neighbouring chunks are never decorated at the same time.
- **Existing chunks** - `skip_existing: true` preserves saved chunks. Setting it to `false` allows regeneration of existing chunks in the selected area.
- **Pause and resume** - `world.pause()`, `world.resume()`, `world.cancel()`. Progress is saved in `<world>/.chunker/job.json`: `World::open` finds an unfinished job, and `resume()` continues it after a restart.
- **Terrain only** - `decorate: false` saves chunks at `terrain`. The server places features and structure pieces when the chunks load.
- **Difficulty and time** - read from the world (`level.dat` and `data/minecraft/world_clocks.dat`); structure mobs get their equipment from them.
- **Map previews** - `world.previews(&dimension)` keeps a 128x128 map image per region (vanilla map colours and biomes), updated while the job runs. In the Nether the map shows the floor below the bedrock roof. `PreviewStore::overview(level, x, z)` covers up to `2^level × 2^level` regions per tile.
- **Size estimate** - `world.estimate_chunk_bytes(&spec)` generates sample chunks of the area like the job does and returns the bytes per chunk on disk, so it follows the dimension, the data packs and the version.

`JobSpec` fields:

| Field | Meaning |
|---|---|
| `dimension` | dimension id, e.g. `minecraft:overworld`, `minecraft:the_nether` |
| `center_x`, `center_z` | center in block coordinates |
| `radius` | radius in blocks (half the width along x for a rectangle) |
| `radius_z` | half the rectangle length along Z. `None` uses `radius`. Other shapes ignore this field. |
| `shape` | `Square`, `Circle` or `Rectangle`; a chunk belongs to the area when its center does |
| `skip_existing` | `true` preserves existing chunks, `false` allows replacement |
| `threads` | worker threads, `0` for all CPUs |
| `decorate` | run the `features` step (structures, features, mobs) |

The complete [pregenerate example](../../crates/chunker-worldgen/examples/pregenerate.rs) resumes a paused job if one exists. Otherwise it starts a square around `0,0` in the Overworld.

```bash
cargo run --release --example pregenerate -- /path/to/server 512
```

## Lower-level API

The parts a job is built from can be used directly. The steps below generate the terrain of single chunks in memory; the full program is [`examples/terrain.rs`](../../crates/chunker-worldgen/examples/terrain.rs).

### Step 1: Load the vanilla data

`vanilla::locate` looks for the server jar: an explicit path, a server folder (`versions/<v>/server-<v>.jar`, Paper's `cache/mojang_<v>.jar`, any jar in the folder), a cache folder. If nothing is found and downloading is allowed, it downloads the jar from Mojang and checks its SHA-1.

Run steps 1 to 4 in order inside a function that returns `Result<(), Box<dyn std::error::Error>>`.

```rust
use std::path::Path;
use std::sync::Arc;
use chunker_data::{DataPacks, McVersion, PackSource, blocks::BlockRegistry, vanilla};
use chunker_worldgen::registry::WorldgenRegistries;

let server_dir = Path::new("vanilla/26.4");
let cache_dir = Path::new("target/server-jars");
let (seed, cx, cz) = (12345_i64, -12_i32, -56_i32);
let version = McVersion::V26_4;
let jar = vanilla::locate(version, None, Some(server_dir), cache_dir, true)?;

let mut packs = DataPacks::new();
packs.push(jar.vanilla_pack()?);
// Optional local data pack
let pack = Path::new("my-world/datapacks/my_pack");
if pack.is_dir() {
    packs.push(PackSource::directory(pack));
}

let registries = Arc::new(WorldgenRegistries::new(packs, BlockRegistry::for_version(version)));
```

### Step 2: Create a generator

A generator needs the dimension's noise settings and biome source, the same values as in the world's `world_gen_settings.dat`.

```rust
use chunker_data::Identifier;
use chunker_worldgen::biome::{BiomeRegistry, BiomeSource};
use chunker_worldgen::chunk::BlockEnv;
use chunker_worldgen::random_state::RandomState;
use chunker_worldgen::terrain::TerrainGenerator;

let biomes = BiomeRegistry::load(&registries.packs)?;
let env = BlockEnv::load(&registries)?;
let settings = registries.noise_settings(&Identifier::vanilla("overworld"))?;
let random_state = Arc::new(RandomState::new(registries.clone(), seed, &settings));
let source = Arc::new(BiomeSource::parse(
    &registries,
    &biomes,
    &serde_json::json!({ "type": "minecraft:multi_noise", "preset": "minecraft:overworld" }),
)?);
let generator = TerrainGenerator::new(&registries, biomes.clone(), settings, random_state, source, env.clone())?;
```

The generator can be shared between threads, so chunks can be generated in parallel.

### Step 3: Generate a chunk

Surface rules and carvers read the biomes of the neighbouring chunks, so the biomes of the 3x3 chunks around the target are resolved first.

```rust
use chunker_worldgen::chunk::{ChunkStatus, HeightmapKind, ProtoChunk};
use chunker_worldgen::terrain::NeighborBiomes;

let resolvers: Vec<_> = (0..9)
    .map(|k| generator.resolve_biomes(cx + k % 3 - 1, cz + k / 3 - 1, -64, 384))
    .collect();
let neighbors = NeighborBiomes {
    center_x: cx,
    center_z: cz,
    chunks: std::array::from_fn(|k| &resolvers[k]),
    beardifier: None,
};

let mut chunk = ProtoChunk::new(env.clone(), cx, cz, -64, 384);
generator.fill_biomes(&mut chunk, &neighbors);
chunk.status = ChunkStatus::Biomes;
generator.build_terrain(&mut chunk, &neighbors);
chunk.status = ChunkStatus::Terrain;

let y = chunk.height_at(HeightmapKind::WorldSurfaceWg, 8, 8);
println!("surface: {} at y={y}", chunk.blocks.describe(chunk.get_block(8, y, 8)));
```

`beardifier` takes the structure starts around the chunk; without them the terrain is generated as if there were no structures.

### Step 4: Save the chunk

> [!WARNING]
> `Region::empty` starts a new region. Saving it over a world file would replace the entire region. Use a new output directory for this example.

```rust
use chunker_anvil::{Compression, Region, RegionPos};
use chunker_worldgen::chunk::serialize::write_chunk;

let mut region = Region::empty(RegionPos::of_chunk(cx, cz));
let nbt = write_chunk(&chunk, &biomes, version.data_version(), 0);
let index = (cx & 31) as usize + (cz & 31) as usize * 32;
region.set_nbt(index, &nbt, Compression::Zlib, chunker_anvil::now_timestamp());
let output = Path::new("chunker-region-example");
std::fs::create_dir(output)?;
region.save(output)?;
```

A server that opens the world continues generating saved chunks from their status: here from `terrain`, so it adds features, light and mobs itself. Structures are not added to such chunks: structure starts belong to an earlier step, see [Structures and features](#structures-and-features).

### Step 5: Run the example

```bash
cargo run --release --example terrain -- 12345 -12 -56 target/terrain-example 26.3
```

All arguments are optional; without a version the latest one is used. The command above prints:

```
chunk  -12  -56: surface at y=70   minecraft:grass_block[snowy=false]
chunk  -11  -56: surface at y=62   minecraft:water[level=0]
...
wrote target/terrain-example/r.-1.-2.mca
```

### Difficulty and time of the world

Structure mobs depend on the world: their armor and enchantments get more likely with the difficulty and the age of the world. `World` reads them from the world; with the lower-level API, set them on the `FeatureEnv` of the dimension before decorating, from `level.dat` (`difficulty_settings`, `Time`) and the overworld clock in `data/minecraft/world_clocks.dat`:

```rust
use chunker_worldgen::entity::{Difficulty, SpawnSettings};
use chunker_worldgen::feature::FeatureEnv;

fn configure_spawn(features: &mut FeatureEnv) {

    features.spawn = SpawnSettings {
        difficulty: Difficulty::Hard,
        clock_time: 1_920_000,
        game_time: 1_920_000,
        halloween: false,
    };
}
```

The default is a new world on normal difficulty. A few values vanilla takes from an unseeded random of each entity (bonus attributes of zombies, the yaw of shulkers) can't match a particular vanilla run; they are drawn from a random seeded by the entity position.

### Other dimensions

The Nether and the End work the same way with their own settings and biome sources:

| Dimension | Noise settings | Biome source |
|---|---|---|
| Overworld | `minecraft:overworld` (also `amplified`, `large_biomes`) | `{"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}` |
| Nether | `minecraft:nether` | `{"type": "minecraft:multi_noise", "preset": "minecraft:nether"}` |
| End | `minecraft:end` | `{"type": "minecraft:the_end"}` |

Use the build height of the dimension type: `-64` and `384` for the Overworld, `0` and `256` for the Nether and the End.

### Reading region files and NBT

[`examples/read_region.rs`](../../crates/chunker-worldgen/examples/read_region.rs) lists the chunks of a region file:

```rust
use chunker_anvil::{Region, RegionPos};

let region_dir = std::path::Path::new("target/terrain-example");
let (x, z) = (-1, -2);
let region = Region::load(region_dir, RegionPos::new(x, z))?;
for index in 0..1024 {
    let Some(raw) = region.get(index) else { continue };
    let nbt = raw.decode_nbt()?;
    // `Status` up to 26.3
    let status = nbt.get_str("status").or(nbt.get_str("Status"));
    println!("{index}: {}", status.unwrap_or("?"));
}
```

```bash
cargo run --release --example read_region -- target/terrain-example -1 -2
```

`chunker-nbt` reads and writes plain and compressed NBT: `read_root`, `read_compressed`, `write_root`, `write_compressed` (for example, `level.dat`).

### Structures and features

A decorated chunk needs its neighbours: it is decorated together with the 8 chunks around it, and structure starts come from chunks up to 8 away. Jobs take care of that. If you need the generators themselves, `world.dimension(&id)` returns the `Dimension` with all of them: `terrain` (`TerrainGenerator`), `structures` (`StructureGenerator`) and `features` (`FeatureEnv`, used by `feature::decorate`).

## What is not implemented

- `light` - the server relights chunks saved without light.
- Initial mob spawning (the `spawn` step) - the server runs it when the chunk first loads.
- Blending of old chunks, flat and debug world types.

## Performance

### chunker vs. Chunky

On the same 4,225 Overworld chunks with 24 workers, **chunker cut the time spent generating on a running server by 42%**, from 6.99 s to 4.08 s. Including the offline step, the total time to `full` fell from 6.99 s to 6.81 s.

| Metric | [Chunky on Paper](https://modrinth.com/plugin/chunky/version/IGu4woND) | chunker | chunker `--terrain-only` |
|---|---:|---:|---:|
| Status after the first pass | `full` | `features` | `terrain` |
| First pass | 6.99 s | **2.73 s** | **2.04 s** |
| Chunks/s in the first pass | 605 | **1,545** | **2,073** |
| First-pass throughput vs. Chunky | 1.00× | **2.56×** | **3.43×** |
| Time on the running server | 6.99 s | **4.08 s** | 5.12 s |
| Total time to `full` | 6.99 s | **6.81 s** | 7.14 s |
| Chunks/s to `full` | 605 | **620** | 592 |

**The first pass covers different work.** Chunky runs inside Paper and produces fully generated chunks. Both chunker modes run offline. Paper still handles lighting and initial mob spawning, plus decoration in terrain-only mode. We ran Chunky on Paper to finish both sets of pre-generated chunks and verified every target chunk reached `full`.

Medians of three runs per workflow on a Ryzen 9 9900X. Each total is the median of the paired times. Server time includes `save-all flush` and excludes startup and shutdown. With Paper's default six workers on this machine, Chunky alone took 8.54 s (494 chunks/s). Paper also handles game ticks and loaded chunks during generation. We did not measure that overhead separately.

The 0.18 s difference to `full` is too small to establish a consistent overall lead from three runs on one area.

<details>
<summary>Server setup and timing</summary>

- Paper 26.3 build 277, Chunky 1.5.120, Temurin 25.0.3 on Windows x86-64. The JVM had 24 logical CPUs available, `-Xms1G -Xmx3G` and one Paper I/O thread. No players joined. Chunky was the only plugin. Empty-server pausing was disabled.
- Each trial started from a copy of the same Paper world with seed `12345`, structures enabled and no target chunks generated. Each server used a fresh JVM. The default Paper worker count on this machine was six. For the other runs, `chunk-system.worker-threads` was set to 24.
- Chunky used a square centered at `5120,-3072` with radius `511`. chunker used `--center=5128,-3064 --radius 512 --threads 24`. The tools select boundaries differently. Reading the region files after shutdown confirmed the same 65×65 target chunks in every run, X `288..352` and Z `-224..-160` inclusive.
- The offline time covers the entire chunker process. Server time runs from the Chunky task start message through confirmation of `save-all flush`. Each combined result sums both stages of the same trial before taking the median. World copying and the final shutdown save are excluded. The test checks chunk status, not block equality.

Paper startup to `Done` took a median of 4.33 s in the 24-worker Chunky-only runs. Use the [Chunky console commands](https://github.com/pop4959/Chunky/wiki/Commands) below in a disposable world. Wait for the completion message before saving.

```text
chunky world <world-name>
chunky shape square
chunky center 5120 -3072
chunky radius 511
chunky start
```

```text
save-all flush
```

In a separate check that created a new world at each server launch, Chunky alone took 5.72 s with 24 workers and 7.82 s with six. World creation and JVM warm-up can affect these short runs.

</details>

> [!IMPORTANT]
> Paper 26.3 build 277 stored generation settings per dimension. chunker could not open that layout directly. For these tests only, a copy of the Overworld settings was placed at the vanilla world-level path in disposable copies. chunker skipped the unsupported `paper` data pack.

### Pre-generation with 24 threads

On a Ryzen 9 9900X, chunker generated **1,875 chunks/s** in terrain-only mode and **1,287 chunks/s** in the default mode. Skipping decoration increased median job throughput by **46%**.

| Mode | Median chunks/s | Work left for the server |
|---|---:|---|
| `--terrain-only` | **1,875** | Place structure pieces, ores, trees and other features, then handle lighting and initial mob spawning |
| Default | **1,287** | Handle lighting and initial mob spawning |

These are the final rates reported by `chunker generate` across nine jobs per mode, including region writes. With process startup and shutdown included, the medians were 1,788 and 1,239 chunks/s, respectively.

**Overworld results by area**

| Center in blocks (X, Z) | Terrain only, chunks/s | Default, chunks/s |
|---|---:|---:|
| `0,0` | 1,875 | 1,218 |
| `5120,-3072` | 2,083 | 1,539 |
| `-8192,6144` | 1,737 | 1,287 |

Each row shows the median of three runs per mode. The headline uses all nine runs per mode. Each run started with an empty region directory and minimal world metadata for Minecraft 26.3, the vanilla normal preset, seed `12345` and structures enabled. Tests used the Windows x86-64 [chunker release build](https://github.com/mochensky/chunker/tree/d168441164215817663e0f1afc1e613af9935744) built with `cargo build --locked --release` and a local server JAR.

A 512-block radius here covers a 64×64 square of chunks. All 4,096 target chunks were saved and none were skipped. The default mode also saved a one-chunk border of 260 terrain chunks for features crossing the boundary. The rates count only target chunks. Terrain-only mode still computes structure starts and references so the server can place the pieces later.

To repeat the jobs, use a fresh copy of the same empty test world for each command and change `--center` for each row.

`--threads 0` uses all available logical CPUs, which was 24 in this test.

```bash
chunker --path /path/to/world-a generate --center=0,0 --radius 512 --threads 0 --terrain-only
chunker --path /path/to/world-b generate --center=0,0 --radius 512 --threads 0
```

### Single-thread comparison with Java

On a Ryzen 9 9900X, the Rust terrain benchmark generated **1.52 times as many chunks per second** as the Java oracle. Both ran one generation thread over the same 400 Overworld chunks. The table shows medians across five runs.

| Implementation | Median time per chunk | Chunks/s |
|---|---:|---:|
| chunker-worldgen 0.2.1 (Rust) | **5.17 ms** | **194** |
| Minecraft 26.3 (Java oracle) | 7.85 ms | 127 |

The Java oracle calls the vanilla server classes through reflection and builds temporary neighbor chunks. These numbers include that overhead and exclude structures, decoration, lighting and disk writes. Full server and Chunky throughput can differ.

**Test setup**

- Windows x86-64, AMD Ryzen 9 9900X, Rust 1.99.0 (release profile), Temurin 25.0.3 with a 2 GB maximum heap.
- Minecraft 26.3, Overworld, seed `12345`, chunk coordinates X from `300` to `319` and Z from `-200` to `-181`. Each pass visits all 400 chunks in row order.
- Both paths resolve biomes for a 3×3 neighborhood, fill terrain, apply surface rules and carve caves. The Rust benchmark reuses the terrain generator. The Java oracle constructs a generator per chunk and uses the original server classes.
- The timer excludes startup, registry loading and console output. Java runs two warm-up passes before five timed passes in the same JVM. Rust runs five separate release processes. The ratio uses median time per chunk before rounding throughput.

| Run | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|
| Rust (ms/chunk) | 5.03 | 5.00 | 5.21 | 5.36 | 5.17 |
| Java (ms/chunk) | 7.94 | 7.87 | 7.81 | 7.83 | 7.85 |

<details>
<summary>Reproduce the benchmark on Windows</summary>

Use [the measured revision](https://github.com/mochensky/chunker-worldgen/tree/f9296e3420257d7baabc72f998d79071e7bace0a) with Rust and JDK 25 on your PATH. Save the following file as `TerrainBench.java` in the repository root. It calls [Oracle.buildTerrain](https://github.com/mochensky/chunker-worldgen/blob/f9296e3420257d7baabc72f998d79071e7bace0a/tools/oracle/src/chunker/oracle/Oracle.java) with the same coordinates as [bench_terrain.rs](https://github.com/mochensky/chunker-worldgen/blob/f9296e3420257d7baabc72f998d79071e7bace0a/crates/chunker-worldgen/examples/bench_terrain.rs).

```java
package chunker.oracle;

import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;

public final class TerrainBench {
    static volatile Object sink;

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var load = Oracle.class.getDeclaredMethod("loadRegistries");
        load.setAccessible(true);
        load.invoke(null);
        for (int pass = -2; pass < 5; pass++) {
            long start = System.nanoTime();
            for (int i = 0; i < 400; i++) {
                sink = Oracle.buildTerrain(12345L, "overworld", "minecraft:overworld",
                    300 + i % 20, -200 + i / 20, "carvers", -64, 384);
            }
            double seconds = (System.nanoTime() - start) / 1e9;
            System.out.printf(java.util.Locale.ROOT,
                "pass %d: %.4f s, %.2f ms/chunk, %.1f chunks/s%n",
                pass + 1, seconds, seconds * 2.5, 400 / seconds);
        }
        System.exit(0);
    }
}
```

Run these commands in PowerShell from the repository root. If the vanilla files are already available, skip the first command.

```powershell
cargo xtask vanilla
cargo xtask oracle
cargo build --locked --release --example bench_terrain
$build = (Resolve-Path tools/oracle/build).Path
$cp = ".;$build;" + (Get-Content "$build/classpath.txt" -Raw).Trim()
javac -cp $cp -d target TerrainBench.java
java -Xmx2g -cp "target;$cp" chunker.oracle.TerrainBench
1..5 | ForEach-Object { & ./target/release/examples/bench_terrain.exe 400 }
```

</details>

## Development

### Setup

```bash
cargo xtask vanilla --version 26.4    # download the server, extract its data, run the datagen reports, decompile it
cargo xtask oracle --version 26.4     # compile the Java oracle against the server jar
cargo test --release --workspace
```

Run the first two commands for `26.3` and `26.4`. The tests of a version are skipped when its files are missing.

`cargo xtask vanilla` puts everything into `vanilla/<version>/` (excluded from git): the server jar and libraries, the extracted `data/`, the datagen reports and the decompiled sources in `src/`.

> [!IMPORTANT]
> Keep the downloaded Mojang code and data out of Git.

Two more commands regenerate the tables embedded in `crates/chunker-data/data/<version>/`:

```bash
cargo xtask blocks --version 26.4     # blocks.txt from the datagen reports
cargo xtask extract --version 26.4    # the other tables, via the oracle
```

### Tests

[`tools/oracle`](../../tools/oracle) is a small Java program that boots the real server classes and answers queries: density samples, biomes, the terrain of a chunk, structure starts, the result of decorating a 3x3 region. The tests in `crates/chunker-worldgen/tests/` ask it and compare the results bit for bit: raw float bits, block state ids, heightmaps, block entities, ticks and entities.

| Test | What it checks |
|---|---|
| `oracle_density` | noise router functions, point and volume sampling, every noise settings preset |
| `oracle_biomes` | the Overworld parameter list against the datagen report, chunk biomes of four sources |
| `oracle_terrain` | noise fill, surface rules and carvers in the Overworld, the Nether and the End |
| `oracle_structures` | stronghold rings, every structure start with its pieces |
| `oracle_beardifier` | the beard kernel, terrain under structures that adapt it |
| `oracle_java` | iteration order of `java.util.HashSet` |
| `generator` | chunks in memory: areas, the structure filter, `Detail::Surface` against the whole terrain (no Java) |
| `oracle_features` | feature order, decorated chunks in sample biomes, structure pieces, full decoration |

Entities are compared as complete NBT: both sides are loaded and saved again by the vanilla classes, so defaults don't matter, only what generation set. Values vanilla draws from an unseeded random of the entity are left out of the comparison.

Tests that need the Java oracle skip their comparisons when the required files are missing. A passing Rust test suite alone does not confirm vanilla parity.

Each oracle is a JVM that loads the whole server. At most `CHUNKER_ORACLES` (2 by default) run at the same time per test binary, each with `CHUNKER_ORACLE_XMX` (`2g` by default) of heap. If a JVM dies, the test fails with "oracle exited early"; its stderr is kept in `target/oracle-work/`.

### Additional checks

Slow and exploratory checks are marked `#[ignore]` and configured with environment variables:

```bash
# Structure pieces of the given structures
CHUNKER_STRUCTURES=minecraft:monument cargo test --release --test oracle_features structure_pieces_match_vanilla -- --ignored

# Everything applyBiomeDecoration does, structures included
CHUNKER_DIM=nether CHUNKER_STRUCTURES=1 cargo test --release --test oracle_features full_decoration_matches_vanilla -- --ignored

# One configured feature at a position
CHUNKER_PLACE=minecraft:bush@-184,71,-888@12345 CHUNKER_FEATURE_CHUNKS=-12,-56 cargo test --test oracle_features single_feature -- --ignored
```

> [!NOTE]
> If `single_feature` reports matching block data and the only extra text is a trailing `##` on the Java side, check whether the feature placed any blocks. An empty placement log can leave that separator in the comparison.

**Other variables**

- `CHUNKER_DIM` - `overworld`, `nether` or `end`
- `CHUNKER_PIECE`, `CHUNKER_ALL_CHUNKS`, `CHUNKER_GRID_R` - narrow or widen `structure_pieces_match_vanilla`
- `CHUNKER_FEATURES` - features for `feature_hits`, which searches chunks where vanilla places them
- `CHUNKER_STRUCTURE_GRID`, `CHUNKER_STRUCTURE_SETS`, `CHUNKER_STRUCTURE_CHUNKS` - the search area of `oracle_structures`
- `CHUNKER_ORACLE_LOG=1` - a failing feature comparison prints the first differing `setBlock`
- `CHUNKER_SABOTAGE=1` - breaks our side on purpose in the beardifier and feature tests; they must fail then
- `CHUNKER_DIFFICULTY`, `CHUNKER_CLOCK`, `CHUNKER_GAME_TIME` - the world state for structure mobs (`hard` with a clock of `1920000` gives the most equipment and enchantments)
- `CHUNKER_ENTITY_LOG=<file>` - appends vanilla's entities of every compared chunk, to see what a run covered
- `CHUNKER_LOG_WINDOW=<n>` - prints `n` `setBlock` calls around the first difference

### Adding a generation step

1. Add an oracle command in `tools/oracle/src/common/chunker/oracle/` and a test first.
2. Port the vanilla code and change it until the test passes.
3. Break it on purpose (seed + 1, a skipped step) and make sure the test fails. A test that passes after that checks nothing.

### Bit-exactness rules

1. Density functions in 26.3 are `float`, noise coordinates are `double`. Keep every operand type and the evaluation order of the Java code: `int * float` converts the int, `float * double` widens the float. Do not use `mul_add`.
2. Do not use `f32::max/min/signum/round` from Rust. Use `math::{max_f32, min_f32, signum_f32, round_f32}`: they keep Java's behaviour for NaN, signed zero and rounding. The same goes for `floor_div` and `floor_mod`.
3. Integer arithmetic in Java wraps around. Use `wrapping_*` wherever an overflow is possible (hashes, seeds).
4. Point sampling (`sample_value`) and volume sampling (`sample_volume`) give different results in vanilla (`interpolated` accumulates steps in volume mode, `mul` skips the second argument on 0 only in point mode). Both are ported; always call the one vanilla calls.
5. Caches change results: a cache cell filled by a volume sample answers later point samples inside that volume. The order of sampling through one `SamplerContext` must be the same as in vanilla: aquifer construction, `doFill`, `buildSurface` (its rule compilation fills ore vein densities), carvers.
6. Gson keeps the decimal text of JSON numbers, so `Codec.FLOAT` is `Float.parseFloat(text)`, not `(float) Double.parseDouble(text)`. Use `codec::as_f32`.
7. The `Climate` R-tree search starts from the last result of the current thread (a `ThreadLocal` in vanilla), so ties depend on history. We use a thread local too.
8. Surface rule compilation order and the caching of lazy conditions follow `MaterialRuleContext` exactly.
9. `Math.sin` and `Math.cos` are HotSpot intrinsics. `math::trig` is correctly rounded, which matches Java except for about 0.15% of inputs. `Math.pow` and `Math.log` may differ from the platform libm by one ulp; they are used in only a few places.
10. In feature code, keep Java's comparisons for NaN (`!(d < 0.0)` is not `d >= 0.0`), iterate `HashSet`s through `java::JavaHashSet`, keep sorts stable, and check decompiled loops against the bytecode.
11. Vanilla changes shared structure pieces in `postProcess` (template positions, ground heights of scattered pieces, chest and spawner flags). The first chunk that places a piece decides, which is mirrored with interior mutability.
12. `postProcess` order: structures by generation step and registry order, starts of one structure in the order of the chunk's reference `LongOpenHashSet`. All starts of a chunk share one writable box.

The decompiled sources are not always exact. If a piece of code looks strange, check the bytecode:

```bash
javap -c -p -cp vanilla/26.3/server-26.3.jar net.minecraft.world.level.levelgen.Aquifer
```

### Adding a Minecraft version

`chunker_data::McVersion` lists the supported versions. Each version has its own tables in `crates/chunker-data/data/<version>/` and, where vanilla behaviour differs, its own branches in the generation code.

1. Run `cargo xtask vanilla --version <v>` and `cargo xtask blocks --version <v>`, `cargo xtask oracle --version <v>`, `cargo xtask extract --version <v>`.
2. Add the `McVersion` variant.
3. Compare the decompiled `levelgen` packages with the previous version and port the differences.
4. Extend the tests to the new version.

### Code style

- `cargo fmt --all -- --check` and `cargo clippy --workspace --all-targets -- -D warnings` must pass without warnings (checked by CI).
- Doc comments name the vanilla original (``/// `Aquifer.computeSubstance` ``), so the source is easy to find.
- Comments explain why the code follows a vanilla quirk, not what it does.
- No `unwrap()` on data pack input: return `anyhow` errors with context.

For hot code: do not clone an `Arc` per block or sample, resolve registry lookups once per world, take buffers from the `SamplerContext` pool instead of allocating per chunk.

## Data sources

### Server jar and data packs

Worldgen JSON (noise settings, density functions, biomes, structures, features, tags) and structure templates are read at runtime from the server jar. Data packs are added on top in the order of `DataPacks.Enabled` from `level.dat`:

- `vanilla` - the root of the jar;
- `file/<name>` - `<world>/datapacks/<name>` (a folder or a zip);
- any other name - a built-in feature pack in the jar (`data/minecraft/datapacks/<name>/`).

Later packs override earlier ones; tags are merged unless they set `replace`.

### Embedded tables

Some data is defined in Java code, not in the data pack. It is extracted once per version and embedded from `crates/chunker-data/data/<version>/`:

- `blocks.txt` - blocks, properties and states in registry order;
- `block_flags.txt` - properties of each state: air, fluid, solid, replaceable, light, sturdy faces, collision, waterlogging and others;
- `block_colors.txt` - map colour of each state;
- `block_classes.txt` - the Java class chain of each block;
- `block_transforms.txt` - the result of `rotate` and `mirror` for each state;
- `block_shapes.txt` - wall connection tests;
- `block_entities.nbt` - a new block entity of each block, before and after loading;
- `entity_attributes.txt` - default attribute values of each entity type;
- `item_enchantable.txt` - the `enchantable` value of each item.

The Overworld and Nether parameter lists are built in code by vanilla too. They are ported as Rust (`biome/overworld_builder.rs`) and checked against the datagen report.

## World format notes

- Dimensions are stored in `<world>/dimensions/<namespace>/<path>/region`, the Overworld included.
- World generation settings are in `<world>/data/minecraft/world_gen_settings.dat`. Older worlds kept them in `level.dat`.
- Chunk statuses: `empty`, `structure_starts`, `structure_references`, `noise_biomes`, `biomes`, `terrain`, `features`, `initialize_light`, `light`, `spawn`, `full`. The `terrain` step replaced `noise`, `surface` and `carvers`. `noise_biomes` exists since 26.4.
- Since 26.4 a chunk stores its status in `status` (`Status` before) and biomes per block (per 4x4x4 blocks before).
- A default block state in a palette is written as the bare block id, any other state as `{"id": ..., "properties": {...}}`. A palette that mixes both wraps the strings as `{"": "minecraft:stone"}`.
- Chunks of 256 sectors or more are written to `c.<x>.<z>.mcc` next to the region file.

## License

MIT or Apache-2.0, at your option. See [LICENSE-MIT](../../LICENSE-MIT) and [LICENSE-APACHE](../../LICENSE-APACHE).

Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.

## Project structure

```
├── crates/
│   ├── chunker-anvil/           - region files and chunk compression
│   ├── chunker-data/            - data packs, registries and server JAR lookup
│   │   └── data/<version>/      - embedded tables
│   ├── chunker-nbt/             - NBT reader and writer
│   └── chunker-worldgen/
│       ├── examples/            - pregenerate, terrain, read_region, bench_terrain
│       ├── src/
│       │   ├── biome/           - Climate, biome sources, OverworldBiomeBuilder, BiomeManager
│       │   ├── chunk/           - ProtoChunk, LevelChunkSection, Heightmap, chunk serialization
│       │   ├── density/         - density functions: parser, DensityFunctionCompiler, samplers, CubicSpline
│       │   ├── entity/          - Mob.finalizeSpawn of structure mobs, spawn variants, enchanting of spawn equipment
│       │   ├── feature/         - WorldGenRegion, placed and configured features, block behaviour, every feature type, trees
│       │   ├── job/             - pre-generation jobs: region order, terrain and decoration phases, region writing, resume
│       │   ├── math/            - Mth, java.lang.Math semantics, Interval, correctly rounded sin/cos
│       │   ├── noise/           - Perlin, simplex, normal and blended noise
│       │   ├── random/          - LegacyRandomSource, XoroshiroRandomSource, WorldgenRandom, RandomSupport
│       │   ├── structure/       - placement, starts, pieces, jigsaw, templates, processors, every structure type
│       │   ├── terrain/         - NoiseChunk, Aquifer, surface rules, carvers, Beardifier, buildTerrain
│       │   ├── world/           - World: opening a server or world folder, data packs, dimensions, job control
│       │   ├── block_set.rs     - block tags as sets of states
│       │   ├── codec.rs         - JSON number parsing
│       │   ├── generator.rs     - Generator: chunks from a version and a seed
│       │   ├── java.rs          - java.util.HashSet iteration order
│       │   ├── lib.rs           - public modules and exports
│       │   ├── preview.rs       - region previews and overview tiles
│       │   ├── providers.rs     - IntProvider, FloatProvider, HeightProvider, WeightedList
│       │   ├── random_state.rs  - RandomState
│       │   ├── registry.rs      - world generation registries
│       │   └── settings.rs      - NoiseGeneratorSettings, NoiseRouter
│       └── tests/               - comparisons with vanilla
├── tools/oracle/                - Java verification tool
├── xtask/                       - vanilla, blocks, oracle, extract
└── Cargo.toml
```
