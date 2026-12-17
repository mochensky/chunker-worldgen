# chunker-data

Data packs, block registries and server JAR lookup for [chunker-worldgen](https://github.com/mochensky/chunker-worldgen).

Only **Minecraft Java Edition 26.3** is currently supported. Support for other versions is planned.

## Features

- **Identifiers** - `namespace:path` resource locations.
- **Data packs** - layered lookup of JSON, NBT and tags, in the order of `level.dat`.
- **Blocks** - every block, property and state of a Minecraft version, with properties worldgen needs (`BlockFlags`, map colours, rotations).
- **Server jar** - `vanilla::locate` finds the jar in a server folder or a cache and downloads it from Mojang with a SHA-1 check.

## Quick start

```toml
[dependencies]
chunker-data = "0.2.1"
```

The block tables are embedded in the crate. Generation also needs the vanilla data pack from the server JAR.

```rust
use chunker_data::{McVersion, blocks::BlockRegistry};

fn main() {
    let version = McVersion::V26_3;
    let _blocks = BlockRegistry::for_version(version);
    println!("{}", version.data_version());
}
```

See the [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md) or [Russian](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md) guide for the full workspace.

## License

[MIT](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-data/LICENSE-MIT) or [Apache-2.0](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-data/LICENSE-APACHE), at your option.
