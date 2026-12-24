# chunker-worldgen

![chunker-worldgen](https://raw.githubusercontent.com/mochensky/chunker-worldgen/main/README/assets/banner_en.png)

A Rust library that generates [Minecraft: Java Edition](https://www.minecraft.net) worlds exactly like the vanilla server, block for block, but faster: creates chunks in memory from a version and a seed or pre-generates an area of an existing world on all CPU cores.

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation:
 - ### [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md)
 - ### [Русский](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md)

## Features

**Generation**

- generates the chunks of a vanilla server, block for block: biomes, terrain, caves, structures, ores, trees and structure mobs;
- works in the Overworld, the Nether and the End and takes the world's data packs into account;
- makes chunks in memory from a version and a seed: finished, terrain only or just the surface for maps;
- generates all structures, none or only the chosen ones.

**Worlds**

- opens worlds of the vanilla server and of Paper, with the seeds from `spigot.yml` and the Paper settings and the worlds created by plugins;
- pre-generates an area on all CPU cores with progress, pause and resume after a restart;
- draws map previews of the terrain and biomes;
- reads and writes NBT and Anvil region files.

**Accuracy**

- the tests run the real classes of the Minecraft server and compare the results bit by bit;
- all vanilla data is read from the official server JAR, the library contains no Mojang files.

## Supported versions

| Minecraft Java Edition | Data version | `McVersion` | Since |
|---|---|---|---|
| 26.4.1 | `5141` | `V26_4_1` | 0.3.0 |
| 26.4 | `5136` | `V26_4` | 0.3.0 |
| 26.3 | `5023` | `V26_3` | 0.1.0 |

## Quick start

```toml
[dependencies]
chunker-worldgen = "0.3.2"
chunker-data = "0.3.2"
```

### Chunks in memory

Generate 16 finished chunks of the Overworld. On the first run the library downloads the server JAR from Mojang into `server-jars/`.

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

## Also

[chunker](https://github.com/mochensky/chunker) - a ready-to-use program built on this library, from me. It pre-generates a world while the server is stopped, with a live map in the browser. Use it if you need a tool rather than a library.

## License

MIT or Apache-2.0
