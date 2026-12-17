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

> [!IMPORTANT]
> Paper 26.3 build 277 stored generation settings per dimension. chunker could not open that layout directly. For these tests only, a copy of the Overworld settings was placed at the vanilla world-level path in disposable copies. chunker skipped the unsupported `paper` data pack.

### Pre-generation with 24 threads

On a Ryzen 9 9900X, chunker generated **1,875 chunks/s** in terrain-only mode and **1,287 chunks/s** in the default mode. Skipping decoration increased median job throughput by **46%**.

| Mode | Median chunks/s | Work left for the server |
|---|---:|---|
| `--terrain-only` | **1,875** | Place structure pieces, ores, trees and other features, then handle lighting and initial mob spawning |
| Default | **1,287** | Handle lighting and initial mob spawning |

These are the final rates reported by `chunker generate` across nine jobs per mode, including region writes. With process startup and shutdown included, the medians were 1,788 and 1,239 chunks/s, respectively.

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
