# chunker-anvil

Anvil region files (`.mca`, `.mcc`) of Minecraft: Java Edition: reading, writing and chunk compression (zlib, gzip, none). Part of [chunker-worldgen](https://github.com/mochensky/chunker-worldgen).

## Features

- **Read** - `Region::load` loads a region file; `RawChunk::decode_nbt` returns a chunk's NBT.
- **Write** - `Region::set_nbt` and `Region::save` (the whole file at once, through a temporary file).
- **Large chunks** - chunks of 256 sectors or more go to `c.<x>.<z>.mcc`, like the server does.
- **Other compressions** - existing chunks are copied as they are, so formats like LZ4 survive a rewrite.

## Quick start

```toml
[dependencies]
chunker-anvil = "0.3.0"
```

This reads the first slot of `region/r.0.0.mca`. Use the directory containing your region files.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use chunker_anvil::{Region, RegionPos};

    let region_dir = std::path::Path::new("region");
    let region = Region::load(region_dir, RegionPos::new(0, 0))?;
    if let Some(raw) = region.get(0) {
        println!("{:?}", raw.decode_nbt()?.get_str("Status"));
    }
    Ok(())
}
```

See the [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md) or [Russian](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md) guide for the full workspace.

## License

[MIT](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-anvil/LICENSE-MIT) or [Apache-2.0](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-anvil/LICENSE-APACHE), at your option.
