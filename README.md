# chunker-worldgen

A Rust library for Minecraft Java Edition 26.3 world generation. Generate individual chunks in memory or pre-generate an area of an existing world and save it as Anvil region files.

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
