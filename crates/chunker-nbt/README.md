# chunker-nbt

A small, fast NBT (Named Binary Tag) reader and writer for Minecraft: Java Edition. Part of [chunker-worldgen](https://github.com/mochensky/chunker-worldgen).

## Features

- **Format** - big endian, Modified UTF-8 strings, every tag type.
- **Compounds** - keep insertion order, so the written output is deterministic.
- **Compression** - `read_compressed` / `write_compressed` for gzip files like `level.dat`.

## Quick start

```toml
[dependencies]
chunker-nbt = "0.3.1"
```

Run this example in a world folder containing `level.dat`.

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let level = chunker_nbt::read_compressed(std::fs::File::open("level.dat")?)?;
    println!("{:?}", level.get_compound("Data").and_then(|d| d.get_str("LevelName")));
    Ok(())
}
```

See the [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md) or [Russian](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md) guide for the full workspace.

## License

[MIT](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-nbt/LICENSE-MIT) or [Apache-2.0](https://github.com/mochensky/chunker-worldgen/blob/main/crates/chunker-nbt/LICENSE-APACHE), at your option.
