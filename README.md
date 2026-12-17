# chunker-worldgen

A Rust library for Minecraft Java Edition world generation. Generate individual chunks in memory or pre-generate an area of an existing world and save it as Anvil region files.

Only **Minecraft Java Edition 26.3** is currently supported. Support for other versions is planned.

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation

- ### [English](README/en/README.md)
- ### [Русский](README/ru/README.md)

## Features

- **World generation** - biomes, terrain, caves, structures, ores, trees and structure mobs in all three vanilla dimensions.
- **Data packs** - load vanilla data from the server JAR and apply the world's enabled packs in order.
- **Pre-generation** - run parallel jobs with progress reporting, map previews and resumable checkpoints.
- **World files** - read and write NBT and Anvil region files, including external chunks.
- **Verification** - compare selected generation steps against the original Java server classes.

## Performance

### Pre-generation with 24 threads

On a Ryzen 9 9900X, chunker generated **1,875 chunks/s** in terrain-only mode and **1,287 chunks/s** in the default mode. Skipping decoration increased median job throughput by **46%**.

| Mode | Median chunks/s | Work left for the server |
|---|---:|---|
| `--terrain-only` | **1,875** | Place structure pieces, ores, trees and other features, then handle lighting and initial mob spawning |
| Default | **1,287** | Handle lighting and initial mob spawning |

These are the final rates reported by `chunker generate` across nine jobs per mode, including region writes. With process startup and shutdown included, the medians were 1,788 and 1,239 chunks/s, respectively.

### Chunky on Paper

[Chunky](https://modrinth.com/plugin/chunky/version/IGu4woND) runs inside a Minecraft server. Paper keeps ticking and managing loaded chunks while the plugin runs. chunker writes region files with the server stopped. This leaves lighting and initial mob spawning for the server, plus decoration in terrain-only mode.

On the same **4,225 Overworld chunks**, the offline step took **2.73 s** by default or **2.04 s** with `--terrain-only`. The table includes the work needed to bring every target chunk to `full` with Paper and Chunky.

| Workflow | Offline step | Total to `full` | Chunks/s to `full` |
|---|---:|---:|---:|
| Chunky, 6 Paper workers (default here) | - | 8.54 s | 494 |
| Chunky, 24 Paper workers | - | 6.99 s | 605 |
| chunker + Chunky, 24 workers | 2.73 s | 6.81 s | 620 |
| chunker `--terrain-only` + Chunky, 24 workers | 2.04 s | 7.14 s | 592 |

Medians of three runs per workflow on the Ryzen 9 9900X. Timings include `save-all flush` and exclude Paper startup and shutdown. The test did not isolate the cost of server ticks.

With 24 workers, the default offline pass reduced median time spent on the running server from **6.99 s to 4.08 s** (42%). Total time to `full` changed by only 0.18 s. Three trials on one area are too few to establish a consistent overall lead.

> [!IMPORTANT]
> Paper 26.3 build 277 stored generation settings per dimension. chunker could not open that layout directly. For these tests only, a copy of the Overworld settings was placed at the vanilla world-level path in disposable copies. chunker skipped the unsupported `paper` data pack.

### Single-thread comparison with Java

On a Ryzen 9 9900X, the Rust terrain benchmark generated **1.52 times as many chunks per second** as the Java oracle. Both ran one generation thread over the same 400 Overworld chunks. The table shows medians across five runs.

| Implementation | Median time per chunk | Chunks/s |
|---|---:|---:|
| chunker-worldgen 0.2.1 (Rust) | **5.17 ms** | **194** |
| Minecraft 26.3 (Java oracle) | 7.85 ms | 127 |

The Java oracle calls the vanilla server classes through reflection and builds temporary neighbor chunks. These numbers include that overhead and exclude structures, decoration, lighting and disk writes. Full server and Chunky throughput can differ.

[Benchmark setup and individual results](README/en/README.md#performance)

## Quick start

Add the library to your `Cargo.toml`.

```toml
[dependencies]
chunker-worldgen = "0.2.1"
```

To try the [terrain example](crates/chunker-worldgen/examples/terrain.rs) with Rust 1.90 or later, run the following commands in a new checkout.

```bash
git clone https://github.com/mochensky/chunker-worldgen
cd chunker-worldgen
cargo run --release --example terrain
```

This generates 16 Overworld chunks and writes `target/terrain-example/r.-1.-2.mca`. The example uses the local vanilla server JAR if available and can download it from Mojang.

> [!IMPORTANT]
> Stop the server or close the single-player world and make a backup before writing to it.

To [pre-generate an existing world](README/en/README.md#pre-generating-a-world), replace `/path/to/server` with your server or world folder. The radius is in blocks.

```bash
cargo run --release --example pregenerate -- /path/to/server 512
```

## Related projects

[chunker](https://github.com/mochensky/chunker) - a command-line tool and web interface for pre-generating worlds with this library.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
