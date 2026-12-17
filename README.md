# chunker-worldgen

A Rust library for Minecraft world generation. Generate individual chunks in memory or write an area of an existing world to Anvil region files. For a ready-to-use command-line tool and web interface, see [chunker](https://github.com/mochensky/chunker).

Currently supports **Minecraft Java Edition 26.3** only. Support for other versions is planned.

[crates.io](https://crates.io/crates/chunker-worldgen) · [Quick start](#quick-start) · [Features](#features) · [Benchmarks](#benchmarks) · [Documentation](#documentation)

## Quick start

### Add the library

Add the following dependency to `Cargo.toml` in your Rust project.

```toml
[dependencies]
chunker-worldgen = "0.2.1"
```

See [Pre-generating a world](README/en/README.md#pre-generating-a-world) for a complete example using `World` and `JobSpec`.

### Run the terrain example

To try the library on its own, use Rust 1.90 or later and run the [terrain example](crates/chunker-worldgen/examples/terrain.rs).

```bash
git clone https://github.com/mochensky/chunker-worldgen
cd chunker-worldgen
cargo run --release --example terrain
```

The example generates 16 Overworld chunks in `target/terrain-example/r.-1.-2.mca`. It downloads the vanilla server JAR from Mojang if needed.

## Features

- **World generation** - biomes, terrain, caves, structures, ores, trees and structure mobs in all three vanilla dimensions.
- **Data packs** - load vanilla data from the server JAR and apply the world's enabled packs in order.
- **Pre-generation** - run parallel jobs with progress reporting, map previews and resumable checkpoints.
- **World files** - read and write NBT and Anvil region files, including external chunks.
- **Verification** - compare selected generation steps against the original Java server classes.

<a id="performance"></a>

## Benchmarks

### chunker vs. Chunky (24 workers)

[chunker](https://github.com/mochensky/chunker) uses this library for offline generation. It processed **1,545 vs. 605 chunks/s** on the same 4,225 Overworld chunks. chunker saves decorated chunks offline. Chunky runs inside Paper and finishes lighting and initial mob spawning in the same pass.

| First pass | Chunks/s | First-pass speedup | Saved status | Total to `full` |
|---|---:|---:|---|---:|
| **chunker** | **1,545** | **2.56x** | `features` | **6.81 s** |
| chunker `--terrain-only` | **2,073** | **3.43x** | `terrain` | 7.14 s |
| [Chunky on Paper](https://modrinth.com/plugin/chunky/version/IGu4woND) | 605 | 1.00x | `full` | 6.99 s |

**Time to fully generated chunks** includes Chunky finishing the remaining work after either offline mode. With default chunker settings, time on the running server fell by **42%** (6.99 s to 4.08 s). Total time fell by 0.18 s.

Medians of three runs on a Ryzen 9 9900X with 24 workers, using adapted copies of a Paper world. Timings exclude server startup and shutdown.

### Terrain generation in Rust and Java

The Rust benchmark processed **1.52x as many chunks per second** as the Java test harness on the same 400 Overworld chunks.

| Implementation | Median time per chunk | Chunks/s |
|---|---:|---:|
| chunker-worldgen 0.2.1 | **5.17 ms** | **194** |
| Minecraft 26.3 via the Java oracle | 7.85 ms | 127 |

Medians of five single-threaded runs on a Ryzen 9 9900X. The Java harness uses reflection and builds temporary neighbor chunks. This test excludes structures, decoration, lighting and disk writes.

[Reproduce the benchmark](README/en/README.md#single-thread-comparison-with-java) · [24-thread pre-generation](README/en/README.md#pre-generation-with-24-threads) · [chunker vs. Chunky](README/en/README.md#chunker-vs-chunky)

## Documentation

[English guide](README/en/README.md) · [Русский](README/ru/README.md)

[Lower-level API](README/en/README.md#lower-level-api) · [Limitations](README/en/README.md#what-is-not-implemented) · [Development](README/en/README.md#development)

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.

This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.
