# chunker-nbt

A small, fast NBT (Named Binary Tag) reader and writer for Minecraft: Java Edition. Part of [chunker-worldgen](https://github.com/mochensky/chunker-worldgen).

> [!NOTE]
> This is an unofficial project. It is not affiliated with or endorsed by Mojang or Microsoft.

## Documentation:
 - ### [English](https://github.com/mochensky/chunker-worldgen/blob/main/README/en/README.md)
 - ### [Русский](https://github.com/mochensky/chunker-worldgen/blob/main/README/ru/README.md)

## Features

- **Format** - big endian, Modified UTF-8 strings, every tag type.
- **Compounds** - keep insertion order, so the written output is deterministic.
- **Values** - `Compound` and `List` with typed access: `get_str`, `get_i64`, `get_compound`, `get_list`, `get_long_array`.
- **Reading and writing** - `read_root` / `write_root` for plain NBT, `read_compressed` / `write_compressed` for gzip files like `level.dat`.

## Quick start

```toml
[dependencies]
chunker-nbt = "0.3.2"
```

Print the name of a world, run it in a folder with `level.dat`:

```rust
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let level = chunker_nbt::read_compressed(std::fs::File::open("level.dat")?)?;
    println!("{:?}", level.get_compound("Data").and_then(|d| d.get_str("LevelName")));
    Ok(())
}
```

## License

MIT or Apache-2.0
