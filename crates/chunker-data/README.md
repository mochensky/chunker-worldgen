# chunker-data

Vanilla data for [chunker-worldgen](https://github.com/mochensky/chunker-worldgen): data packs, tags, block tables and the server JAR of Minecraft: Java Edition 26.3, 26.4 and 26.4.1.

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation:
 - ### [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md)
 - ### [Русский](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md)

## Features

- **Identifiers** - `namespace:path` resource locations.
- **Data packs** - layered lookup of JSON, NBT and tags, in the order of `level.dat`.
- **Blocks** - every block, property and state of a Minecraft version, with the properties world generation needs (`BlockFlags`, map colors, rotations).
- **Entities** - default attributes of entities and enchantability of items (`EntityTables`).
- **Server JAR** - `vanilla::locate` finds the JAR in a server folder or a cache or downloads it from Mojang with a SHA-1 check.

## Quick start

```toml
[dependencies]
chunker-data = "0.3.2"
```

The block and entity tables are embedded in the crate, the vanilla data pack is read from the server JAR.

```rust
use chunker_data::{McVersion, blocks::BlockRegistry};

fn main() {
    let version = McVersion::V26_4;
    let _blocks = BlockRegistry::for_version(version);
    println!("{}", version.data_version());
}
```

## License

MIT or Apache-2.0
