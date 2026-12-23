# chunker-worldgen

A Rust library for Minecraft Java Edition world generation. Generate individual chunks in memory or pre-generate an area of an existing world and save it as Anvil region files.

## Supported versions

| Minecraft Java Edition | Data version | `McVersion` | Since |
|---|---|---|---|
| 26.4.1 | `5141` | `V26_4_1` | 0.3.0 |
| 26.4 | `5136` | `V26_4` | 0.3.0 |
| 26.3 | `5023` | `V26_3` | 0.1.0 |

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation

- ### [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md)
- ### [Русский](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md)

## Features

- **World generation** - biomes, terrain, caves, structures, ores, trees and structure mobs in all three vanilla dimensions.
- **Chunks in memory** - finished chunks, terrain or only the surface from a version and a seed, with a choice of structures.
- **Data packs** - load vanilla data from the server JAR and apply the world's enabled packs in order.
- **Pre-generation** - run parallel jobs with progress reporting, map previews and resumable checkpoints.
- **World files** - read and write NBT and Anvil region files, including external chunks.
- **Verification** - compare selected generation steps against the original Java server classes.

## Quick start

```toml
[dependencies]
chunker-worldgen = "0.3.0"
```

### Chunks in memory

This example also needs `chunker-data` in `[dependencies]`. The vanilla server JAR is downloaded from Mojang into `server-jars/` on the first run.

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

### An existing world

> [!IMPORTANT]
> Stop the server or close the single-player world and make a backup before writing to it.

This example starts a new job in `my-server` and skips existing chunks. The library can download the vanilla server JAR from Mojang when needed.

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
    world.wait();
    if let Some(error) = job.snapshot().error {
        return Err(error.into());
    }
    Ok(())
}
```

For progress reporting and recovery after a restart, see [pregenerate.rs](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-worldgen/examples/pregenerate.rs).

## License

[MIT](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-worldgen/LICENSE-MIT) or [Apache-2.0](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-worldgen/LICENSE-APACHE), at your option.
