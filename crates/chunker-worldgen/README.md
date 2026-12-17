# chunker-worldgen

A Rust library for Minecraft Java Edition world generation. Generate individual chunks in memory or pre-generate an area of an existing world and save it as Anvil region files.

Only **Minecraft Java Edition 26.3** is currently supported. Support for other versions is planned.

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation

- ### [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md)
- ### [Русский](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md)

## Features

- **World generation** - biomes, terrain, caves, structures, ores, trees and structure mobs in all three vanilla dimensions.
- **Data packs** - load vanilla data from the server JAR and apply the world's enabled packs in order.
- **Pre-generation** - run parallel jobs with progress reporting, map previews and resumable checkpoints.
- **World files** - read and write NBT and Anvil region files, including external chunks.
- **Verification** - compare selected generation steps against the original Java server classes.

## Quick start

```toml
[dependencies]
chunker-worldgen = "0.2.1"
```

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
