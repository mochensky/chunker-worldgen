# chunker-worldgen

A Rust library for Minecraft world generation. Generate individual chunks in memory or write an area of an existing world to Anvil region files. For a ready-to-use command-line tool and web interface, see [chunker](https://github.com/mochensky/chunker).

## Supported versions

| Minecraft Java Edition | Data version | `McVersion` | Since |
|---|---|---|---|
| 26.4.1 | `5141` | `V26_4_1` | 0.3.0 |
| 26.4 | `5136` | `V26_4` | 0.3.0 |
| 26.3 | `5023` | `V26_3` | 0.1.0 |

## Documentation

- [English](README/en/README.md)
- [Русский](README/ru/README.md)

## Quick start

### Add the library

Add [chunker-worldgen](https://crates.io/crates/chunker-worldgen) to `Cargo.toml` in your Rust project.

```toml
[dependencies]
chunker-worldgen = "0.3.0"
```

See [Generating chunks in memory](README/en/README.md#generating-chunks-in-memory) for chunks from a version and a seed and [Pre-generating a world](README/en/README.md#pre-generating-a-world) for a complete example using `World` and `JobSpec`.

### Run the terrain example

To try the library on its own, use Rust 1.90 or later and run the [terrain example](crates/chunker-worldgen/examples/terrain.rs).

```bash
git clone https://github.com/mochensky/chunker-worldgen
cd chunker-worldgen
cargo run --release --example terrain
```

The example generates 16 Overworld chunks in `target/terrain-example/r.-1.-2.mca`. It downloads the vanilla server JAR from Mojang if needed.

## Features

- **[World generation](README/en/README.md#lower-level-api)** - biomes, terrain, caves, structures, ores, trees and structure mobs in all three vanilla dimensions.
- **[Chunks in memory](README/en/README.md#generating-chunks-in-memory)** - finished chunks, terrain or only the surface from a version and a seed, with a choice of structures.
- **Data packs** - load vanilla data from the server JAR and apply the world's enabled packs in order.
- **[Pre-generation](README/en/README.md#pre-generation-with-24-threads)** - run parallel jobs with progress reporting, map previews and resumable checkpoints.
- **World files** - read and write NBT and Anvil region files, including external chunks.
- **[Verification](README/en/README.md#development)** - compare selected generation steps against the original Java server classes.

<a id="performance"></a>

See [Limitations](README/en/README.md#what-is-not-implemented) for unsupported world types and generation steps.

## Benchmarks

### Pre-generation (24 threads)

A job generates and saves finished Overworld chunks: terrain, structures and features, without lighting.

| chunker-worldgen | Minecraft | Chunks/s | Terrain only, chunks/s |
|---|---|---:|---:|
| **0.3.0** | 26.4.1 | **1,512** | **2,068** |
| **0.3.0** | 26.3 | **1,485** | **2,020** |
| 0.2.1 | 26.3 | 1,284 | 1,843 |

Medians of nine runs over three areas of 4,096 chunks on a Ryzen 9 9900X.

[View the results by area](README/en/README.md#pre-generation-with-24-threads)

### Terrain generation in Rust and Java

On the same 400 Overworld chunks the Rust benchmark processed **1.60x as many chunks per second** as the Java test harness on 26.4 and **1.57x** as many on 26.3.

| Minecraft | Implementation | Median time per chunk | Chunks/s |
|---|---|---:|---:|
| 26.4 | chunker-worldgen 0.3.0 | **4.26 ms** | **235** |
| 26.4 | Java oracle | 6.81 ms | 147 |
| 26.3 | chunker-worldgen 0.3.0 | **5.02 ms** | **199** |
| 26.3 | Java oracle | 7.88 ms | 127 |

Medians of five single-threaded runs on a Ryzen 9 9900X. The Java harness uses reflection and builds temporary neighbor chunks. This test excludes structures, decoration, lighting and disk writes.

[Reproduce the terrain benchmark](README/en/README.md#single-thread-comparison-with-java)

### chunker vs. Chunky (24 workers)

Measured on Minecraft 26.3 with chunker built on chunker-worldgen 0.2.1.

[chunker](https://github.com/mochensky/chunker) uses this library for offline generation. It processed **1,545 vs. 605 chunks/s** on the same 4,225 Overworld chunks. chunker saves decorated chunks offline. Chunky runs inside Paper and finishes lighting and initial mob spawning in the same pass.

| First pass | Chunks/s | First-pass speedup | Saved status | Total to `full` |
|---|---:|---:|---|---:|
| **chunker** | **1,545** | **2.56x** | `features` | **6.81 s** |
| chunker `--terrain-only` | **2,073** | **3.43x** | `terrain` | 7.14 s |
| [Chunky on Paper](https://modrinth.com/plugin/chunky/version/IGu4woND) | 605 | 1.00x | `full` | 6.99 s |

**Time to fully generated chunks** includes Chunky finishing the remaining work after either offline mode. With default chunker settings, time on the running server fell by **42%** (6.99 s to 4.08 s). Total time fell by 0.18 s.

Medians of three runs on a Ryzen 9 9900X with 24 workers, using adapted copies of a Paper world. Timings exclude server startup and shutdown.

[View the Chunky test setup](README/en/README.md#chunker-vs-chunky)

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.
