# chunker-anvil

A reader and writer of Anvil region files (`.mca`, `.mcc`) of Minecraft: Java Edition, with zlib, gzip and uncompressed chunks. Part of [chunker-worldgen](https://github.com/mochensky/chunker-worldgen).

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation:
 - ### [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md)
 - ### [Русский](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md)

## Features

- **Reading** - `Region::load` loads a region file, `RawChunk::decode_nbt` returns the NBT of a chunk.
- **Presence** - `Region::read_presence` tells which chunks exist by the header alone, without loading the file.
- **Writing** - `Region::set_nbt` and `Region::save`: the whole file at once, through a temporary file.
- **Large chunks** - chunks of 256 sectors or more go to `c.<x>.<z>.mcc`, like the server does.
- **Other compressions** - existing chunks are copied as they are, so formats like LZ4 survive a rewrite.

## Quick start

```toml
[dependencies]
chunker-anvil = "0.3.3"
```

Print the status of the first chunk of `region/r.0.0.mca`, where `region` is a folder with region files:

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use chunker_anvil::{Region, RegionPos};

    let region_dir = std::path::Path::new("region");
    let region = Region::load(region_dir, RegionPos::new(0, 0))?;
    if let Some(raw) = region.get(0) {
        let chunk = raw.decode_nbt()?;
        // "status" since Minecraft 26.4, "Status" before
        println!("{:?}", chunk.get_str("status").or(chunk.get_str("Status")));
    }
    Ok(())
}
```

## License

MIT or Apache-2.0
