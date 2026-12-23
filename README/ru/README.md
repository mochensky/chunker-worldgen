# chunker-worldgen

Библиотека на Rust для генерации миров Minecraft Java Edition. Позволяет создавать отдельные чанки в памяти или генерировать область существующего мира с записью в файлы Anvil.

Одна библиотека поддерживает **Minecraft Java Edition 26.3, 26.4 и 26.4.1**: версия - обычное значение, поэтому программа может работать сразу с несколькими версиями.

> [!NOTE]
> Поддерживаются версии данных `5023` (26.3), `5136` (26.4) и `5141` (26.4.1). Тесты сверяют отдельные этапы генерации с ванильным сервером. Порядок размещения объектов и случайные параметры сущностей могут отличаться между запусками.

## Содержание

- **Подготовка**
  - [Возможности](#возможности)
  - [Требования](#требования)
  - [Установка](#установка)
- **Генерация**
  - [Генерация чанков в памяти](#генерация-чанков-в-памяти)
  - [Предгенерация мира](#предгенерация-мира)
  - [Низкоуровневый API](#низкоуровневый-api)
- **Справка**
  - [Что не реализовано](#что-не-реализовано)
  - [Производительность](#производительность)
- **О проекте**
  - [Разработка](#разработка)
  - [Источники данных](#источники-данных)
  - [Особенности формата мира](#особенности-формата-мира)
  - [Лицензия](#лицензия)
  - [Структура проекта](#структура-проекта)

## Возможности

- **Биомы** - multi-noise источники с пресетами Верхнего мира и Незера, Энд, фиксированный и шахматный источники.
- **Рельеф** - noise fill, водоносные слои (aquifers), правила поверхности, рудные жилы, пещеры и каньоны, карты высот.
- **Структуры** - стартовые точки и ссылки всех типов структур: jigsaw-структуры (деревни, древние города, испытательные камеры, бастионы, ...), крепости Края с кольцами, шахты, крепости Незера, океанские монументы, особняки, города Края и остальные.
- **Подстройка рельефа** - beardifier: рельеф под деревнями, древними городами и другими структурами формируется как в ванилле.
- **Фичи** - весь шаг `features`: все размещаемые фичи (руды, деревья, озёра, жеоды, ...), части структур с процессорами, блок-сущности с таблицами лута, запланированные тики.
- **Мобы структур** - жители, железные големы, кошки и животные в деревнях, пиглины в бастионах, утопленники в подводных руинах, иллагеры в особняках и остальные, с ванильной донастройкой (`Mob.finalizeSpawn`): варианты по биому, типы жителей, снаряжение, зачарования, куриные жокеи и наездники на zombie nautilus.
- **Ванильные данные во время работы** - worldgen JSON и шаблоны структур читаются из официального jar сервера вместе с датапаками самого мира.
- **Ванильные форматы** - NBT чанков, region-файлы Anvil (`.mca` / `.mcc`), чтение и запись NBT.
- **Проверка по ванилле** - тесты запускают настоящие классы сервера и сравнивают результаты побитово.
- **Предгенерация** - `World` открывает папку сервера или мира и параллельно генерирует область с прогрессом, паузой, продолжением после перезапуска и превью карты.
- **Производительность** - [бенчмарк](#производительность) измеряет скорость генерации рельефа на вашем компьютере.

## Требования

- Rust 1.90+
- Доступ в интернет при первом запуске (чтобы скачать jar сервера у Mojang) или jar сервера на диске
- JDK 25 для инструментов проверки на Java. Сама библиотека работает без Java.

## Установка

### Вариант 1: crates.io (рекомендуется)

```toml
[dependencies]
chunker-worldgen = "0.3.0"
```

Добавьте в тот же раздел `[dependencies]` крейты, которые импортируете напрямую. Низкоуровневый пример также использует `serde_json`.

```toml
chunker-data = "0.3.0"
chunker-anvil = "0.3.0"
chunker-nbt = "0.3.0"
serde_json = { version = "1", features = ["arbitrary_precision"] }
```

Что делает каждый крейт:

- `chunker-worldgen` - генерация мира
- `chunker-data` - идентификаторы, датапаки, теги, реестр блоков, поиск и загрузка jar сервера
- `chunker-anvil` - region-файлы и сжатие чанков
- `chunker-nbt` - NBT

Генерация сильно нагружает процессор, поэтому собирайте в release. Чтобы debug-сборки тоже были пригодны, включите оптимизацию этих крейтов в dev-профиле:

```toml
[profile.dev.package.chunker-worldgen]
opt-level = 3
```

### Вариант 2: Git или локальная копия

Самый свежий код из репозитория:

```toml
[dependencies]
chunker-worldgen = { git = "https://github.com/mochensky/chunker-worldgen" }
```

Или локальная копия:

```bash
git clone https://github.com/mochensky/chunker-worldgen
```

```toml
[dependencies]
chunker-worldgen = { path = "../chunker-worldgen/crates/chunker-worldgen" }
chunker-data = { path = "../chunker-worldgen/crates/chunker-data" }
```

> [!TIP]
> Для чанков в памяти начните с `Generator`, для работы с готовым миром - с `World` и `JobSpec`. Низкоуровневые модули позволяют управлять отдельными этапами генерации.

## Генерация чанков в памяти

`Generator` нужны только версия и сид, папка мира не требуется. При первом запуске ванильный jar сервера скачивается у Mojang в `server-jars/`.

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

`generate` принимает диапазоны координат чанков и использует все ядра. Один вызов для большой области дешевле множества маленьких: для декорирования нужны и чанки вокруг области. `overworld.chunk_nbt(&chunk)` возвращает NBT, который сервер хранит в region-файлах.

`Detail` определяет, до какого этапа доводятся чанки:

| `Detail` | Результат |
|---|---|
| `Features` | готовый чанк: рельеф, руды, растения, деревья, структуры с лутом и мобами |
| `Terrain` | чанк до декорирования: рельеф, пещеры, жидкости и блоки поверхности |
| `Surface` | только блоки у поверхности, примерно вдвое быстрее `Terrain`. Режим для карт. Блоки глубже остаются воздухом, поэтому не сохраняйте такие чанки в мир. |

В `GeneratorOptions` есть и другие настройки:

```rust
use chunker_data::{Identifier, McVersion, PackSource};
use chunker_worldgen::{GeneratorOptions, StructureFilter};

let mut options = GeneratorOptions::new(McVersion::V26_3, 12345);
options.preset = Identifier::vanilla("large_biomes");
options.structures = StructureFilter::Only(vec![Identifier::vanilla("villages")]);
options.data_packs.push(PackSource::directory("my-world/datapacks/my_pack"));
options.server_jar = Some("server.jar".into());
```

- `preset` - пресет мира: `normal`, `large_biomes`, `amplified` или пресет из датапака.
- `structures` - `All`, `None` или `Only` с перечисленными структурами или наборами структур. Оставшиеся структуры стоят там же, где в ванилле.
- `data_packs` - датапаки поверх ванильного, последний важнее.
- `spawn` - сложность и время мира, см. [Сложность и время мира](#сложность-и-время-мира).
- `server_jar`, `cache_dir`, `allow_download` - откуда берутся ванильные данные.

Для существующих миров такая же настройка `structures` есть в `WorldOptions`.

## Предгенерация мира

> [!IMPORTANT]
> Остановите сервер или закройте одиночный мир и сделайте резервную копию перед записью в мир.

`World::open` читает папку мира или сервера. Перед записью задание захватывает `session.lock`. При `decorate: true` чанки сохраняются со статусом `features`. Сервер отвечает за освещение и начальный спавн мобов.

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

    while job.is_active() {
        let s = job.snapshot();
        println!("{}/{} chunks, {:.0} chunks/s", s.generated_chunks + s.skipped_chunks, s.total_chunks, s.chunks_per_second);
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    world.wait();
    if let Some(error) = job.snapshot().error {
        return Err(error.into());
    }
    Ok(())
}
```

Что делает задание:

- **Порядок** - сначала регионы ближе к центру; рельеф параллельно, затем шаг `features` в 9 фаз, чтобы соседние чанки никогда не декорировались одновременно.
- **Существующие чанки** - при `skip_existing: true` сохраняются без изменений. Значение `false` разрешает перезапись чанков в выбранной области.
- **Пауза и продолжение** - `world.pause()`, `world.resume()`, `world.cancel()`. Прогресс хранится в `<мир>/.chunker/job.json`: `World::open` находит незаконченное задание, а `resume()` продолжает его после перезапуска.
- **Только рельеф** - при `decorate: false` чанки сохраняются на этапе `terrain`. При их загрузке сервер размещает объекты и части структур.
- **Сложность и время** - читаются из мира (`level.dat` и `data/minecraft/world_clocks.dat`); от них зависит снаряжение мобов структур.
- **Превью карты** - `world.previews(&dimension)` хранит картинку карты 128x128 на регион (ванильные цвета карты и биомы) и обновляет её во время работы задания. В Незере карта показывает пол под бедроковым потолком. `PreviewStore::overview(level, x, z)` охватывает до `2^level × 2^level` регионов на один тайл.
- **Оценка размера** - `world.estimate_chunk_bytes(&spec)` генерирует пробные чанки области так же, как задание, и возвращает размер чанка на диске в байтах; оценка учитывает измерение, датапаки и версию.

Поля `JobSpec`:

| Поле | Значение |
|---|---|
| `dimension` | id измерения, например `minecraft:overworld`, `minecraft:the_nether` |
| `center_x`, `center_z` | центр в координатах блоков |
| `radius` | радиус в блоках (у прямоугольника - половина ширины по X) |
| `radius_z` | половина длины прямоугольника по Z. При `None` используется `radius`. Для других фигур поле игнорируется. |
| `shape` | `Square`, `Circle` или `Rectangle`; чанк входит в область, если в неё попадает его центр |
| `skip_existing` | `true` сохраняет существующие чанки, `false` разрешает их перезапись |
| `threads` | число рабочих потоков, `0` - все ядра |
| `decorate` | выполнять шаг `features` (структуры, фичи, мобы) |

Полный [пример pregenerate](../../crates/chunker-worldgen/examples/pregenerate.rs) продолжает приостановленное задание, если оно есть. Иначе он создаёт квадрат вокруг `0,0` в Верхнем мире.

```bash
cargo run --release --example pregenerate -- /path/to/server 512
```

## Низкоуровневый API

Части, из которых собрано задание, можно использовать напрямую. Шаги ниже генерируют рельеф отдельных чанков в памяти; полная программа - [`examples/terrain.rs`](../../crates/chunker-worldgen/examples/terrain.rs).

### Шаг 1: Загрузите ванильные данные

`vanilla::locate` ищет jar сервера: явно указанный путь, папку сервера (`versions/<v>/server-<v>.jar`, `cache/mojang_<v>.jar` у Paper, любой jar в папке), папку кэша. Если ничего не найдено и загрузка разрешена, он скачивает jar у Mojang и проверяет его SHA-1.

Выполните шаги с 1 по 4 по порядку внутри функции, которая возвращает `Result<(), Box<dyn std::error::Error>>`.

```rust
use std::path::Path;
use std::sync::Arc;
use chunker_data::{DataPacks, McVersion, PackSource, blocks::BlockRegistry, vanilla};
use chunker_worldgen::registry::WorldgenRegistries;

let server_dir = Path::new("vanilla/26.4");
let cache_dir = Path::new("target/server-jars");
let (seed, cx, cz) = (12345_i64, -12_i32, -56_i32);
let version = McVersion::V26_4;
let jar = vanilla::locate(version, None, Some(server_dir), cache_dir, true)?;

let mut packs = DataPacks::new();
packs.push(jar.vanilla_pack()?);
// Необязательный локальный датапак
let pack = Path::new("my-world/datapacks/my_pack");
if pack.is_dir() {
    packs.push(PackSource::directory(pack));
}

let registries = Arc::new(WorldgenRegistries::new(packs, BlockRegistry::for_version(version)));
```

### Шаг 2: Создайте генератор

Генератору нужны настройки шума и источник биомов измерения, те же, что в `world_gen_settings.dat` мира.

```rust
use chunker_data::Identifier;
use chunker_worldgen::biome::{BiomeRegistry, BiomeSource};
use chunker_worldgen::chunk::BlockEnv;
use chunker_worldgen::random_state::RandomState;
use chunker_worldgen::terrain::TerrainGenerator;

let biomes = BiomeRegistry::load(&registries.packs)?;
let env = BlockEnv::load(&registries)?;
let settings = registries.noise_settings(&Identifier::vanilla("overworld"))?;
let random_state = Arc::new(RandomState::new(registries.clone(), seed, &settings));
let source = Arc::new(BiomeSource::parse(
    &registries,
    &biomes,
    &serde_json::json!({ "type": "minecraft:multi_noise", "preset": "minecraft:overworld" }),
)?);
let generator = TerrainGenerator::new(&registries, biomes.clone(), settings, random_state, source, env.clone())?;
```

Генератор можно использовать из нескольких потоков одновременно, поэтому чанки можно генерировать параллельно.

### Шаг 3: Сгенерируйте чанк

Правила поверхности и карверы читают биомы соседних чанков, поэтому сначала вычисляются биомы чанков 3x3 вокруг нужного.

```rust
use chunker_worldgen::chunk::{ChunkStatus, HeightmapKind, ProtoChunk};
use chunker_worldgen::terrain::NeighborBiomes;

let resolvers: Vec<_> = (0..9)
    .map(|k| generator.resolve_biomes(cx + k % 3 - 1, cz + k / 3 - 1, -64, 384))
    .collect();
let neighbors = NeighborBiomes {
    center_x: cx,
    center_z: cz,
    chunks: std::array::from_fn(|k| &resolvers[k]),
    beardifier: None,
};

let mut chunk = ProtoChunk::new(env.clone(), cx, cz, -64, 384);
generator.fill_biomes(&mut chunk, &neighbors);
chunk.status = ChunkStatus::Biomes;
generator.build_terrain(&mut chunk, &neighbors);
chunk.status = ChunkStatus::Terrain;

let y = chunk.height_at(HeightmapKind::WorldSurfaceWg, 8, 8);
println!("surface: {} at y={y}", chunk.blocks.describe(chunk.get_block(8, y, 8)));
```

В `beardifier` передаются стартовые точки структур вокруг чанка; без них рельеф генерируется так, будто структур нет.

### Шаг 4: Сохраните чанк

> [!WARNING]
> `Region::empty` создаёт пустой регион. Если записать его поверх файла мира, весь регион будет заменён. Для примера используйте новую папку.

```rust
use chunker_anvil::{Compression, Region, RegionPos};
use chunker_worldgen::chunk::serialize::write_chunk;

let mut region = Region::empty(RegionPos::of_chunk(cx, cz));
let nbt = write_chunk(&chunk, &biomes, version.data_version(), 0);
let index = (cx & 31) as usize + (cz & 31) as usize * 32;
region.set_nbt(index, &nbt, Compression::Zlib, chunker_anvil::now_timestamp());
let output = Path::new("chunker-region-example");
std::fs::create_dir(output)?;
region.save(output)?;
```

Сервер, открывший мир, продолжает генерацию сохранённых чанков с их статуса: здесь с `terrain`, поэтому фичи, свет и мобов он добавит сам. Структур в таких чанках не будет: стартовые точки структур относятся к более раннему шагу, см. [Структуры и фичи](#структуры-и-фичи).

### Шаг 5: Запустите пример

```bash
cargo run --release --example terrain -- 12345 -12 -56 target/terrain-example 26.3
```

Все аргументы необязательные; без версии используется последняя. Команда выше выведет:

```
chunk  -12  -56: surface at y=70   minecraft:grass_block[snowy=false]
chunk  -11  -56: surface at y=62   minecraft:water[level=0]
...
wrote target/terrain-example/r.-1.-2.mca
```

### Сложность и время мира

Мобы структур зависят от мира: броня и зачарования выпадают чаще с ростом сложности и возраста мира. `World` читает их из мира сам; в низкоуровневом API задайте их в `FeatureEnv` измерения перед декорированием из `level.dat` (`difficulty_settings`, `Time`) и часов Верхнего мира в `data/minecraft/world_clocks.dat`:

```rust
use chunker_worldgen::entity::{Difficulty, SpawnSettings};
use chunker_worldgen::feature::FeatureEnv;

fn configure_spawn(features: &mut FeatureEnv) {

    features.spawn = SpawnSettings {
        difficulty: Difficulty::Hard,
        clock_time: 1_920_000,
        game_time: 1_920_000,
        halloween: false,
    };
}
```

По умолчанию это новый мир на нормальной сложности. Несколько значений ванилла берёт из незасеянного генератора самой сущности (бонусные атрибуты зомби, поворот шалкеров); с конкретным запуском ванилы они совпасть не могут и берутся из генератора, засеянного позицией сущности.

### Другие измерения

Незер и Энд работают так же, со своими настройками и источниками биомов:

| Измерение | Настройки шума | Источник биомов |
|---|---|---|
| Верхний мир | `minecraft:overworld` (а также `amplified`, `large_biomes`) | `{"type": "minecraft:multi_noise", "preset": "minecraft:overworld"}` |
| Незер | `minecraft:nether` | `{"type": "minecraft:multi_noise", "preset": "minecraft:nether"}` |
| Энд | `minecraft:end` | `{"type": "minecraft:the_end"}` |

Используйте высоту мира из типа измерения: `-64` и `384` для Верхнего мира, `0` и `256` для Незера и Энда.

### Чтение region-файлов и NBT

[`examples/read_region.rs`](../../crates/chunker-worldgen/examples/read_region.rs) выводит список чанков region-файла:

```rust
use chunker_anvil::{Region, RegionPos};

let region_dir = std::path::Path::new("target/terrain-example");
let (x, z) = (-1, -2);
let region = Region::load(region_dir, RegionPos::new(x, z))?;
for index in 0..1024 {
    let Some(raw) = region.get(index) else { continue };
    let nbt = raw.decode_nbt()?;
    // `Status` up to 26.3
    let status = nbt.get_str("status").or(nbt.get_str("Status"));
    println!("{index}: {}", status.unwrap_or("?"));
}
```

```bash
cargo run --release --example read_region -- target/terrain-example -1 -2
```

`chunker-nbt` читает и пишет обычный и сжатый NBT: `read_root`, `read_compressed`, `write_root`, `write_compressed` (например, `level.dat`).

### Структуры и фичи

Декорированному чанку нужны соседи: он декорируется вместе с 8 чанками вокруг, а стартовые точки структур берутся из чанков на расстоянии до 8. Задания делают это сами. Если нужны сами генераторы, `world.dimension(&id)` возвращает `Dimension` со всеми ними: `terrain` (`TerrainGenerator`), `structures` (`StructureGenerator`) и `features` (`FeatureEnv`, его использует `feature::decorate`).

## Что не реализовано

- `light` - сервер пересчитывает свет чанков, сохранённых без него.
- Начальный спавн мобов (шаг `spawn`) - сервер выполняет его при первой загрузке чанка.
- Смешивание со старыми чанками, плоский и отладочный типы мира.

## Производительность

### chunker и Chunky

На одних и тех же 4 225 чанках Верхнего мира с 24 рабочими потоками **chunker сократил время генерации на запущенном сервере на 42%**, с 6,99 до 4,08 с. С учётом предварительной генерации общее время до `full` снизилось с 6,99 до 6,81 с.

| Показатель | [Chunky на Paper](https://modrinth.com/plugin/chunky/version/IGu4woND) | chunker | chunker `--terrain-only` |
|---|---:|---:|---:|
| Статус после первого прохода | `full` | `features` | `terrain` |
| Первый проход | 6,99 с | **2,73 с** | **2,04 с** |
| Чанков/с за первый проход | 605 | **1 545** | **2 073** |
| Скорость первого прохода относительно Chunky | 1,00× | **2,56×** | **3,43×** |
| Время на запущенном сервере | 6,99 с | **4,08 с** | 5,12 с |
| Общее время до `full` | 6,99 с | **6,81 с** | 7,14 с |
| Чанков/с до `full` | 605 | **620** | 592 |

**Объём работы за первый проход различается.** Chunky работает внутри Paper и полностью генерирует чанки. Оба режима chunker работают при остановленном сервере. Серверу остаются освещение и начальный спавн мобов, а в режиме «Только рельеф» ещё и декорирование. После обоих режимов мы запустили Chunky на Paper и проверили, что каждый целевой чанк достиг `full`.

В таблице приведены медианы трёх запусков каждого варианта на Ryzen 9 9900X. Для расчёта общего времени этапы складывались внутри каждого прогона. Время на сервере включает `save-all flush`. Запуск и остановка сервера исключены. На этом ПК Paper по умолчанию выделил шесть рабочих потоков, с ними Chunky справился за 8,54 с (494 чанка/с). Во время генерации Paper также обрабатывает игровые тики и управляет загруженными чанками. Эти затраты отдельно не измерялись.

Разница в 0,18 с до `full` слишком мала, чтобы считать преимущество устойчивым по трём прогонам на одном участке.

<details>
<summary>Настройки сервера и методика замеров</summary>

- Paper 26.3, сборка 277, Chunky 1.5.120, Temurin 25.0.3, Windows x86-64. Для JVM доступны 24 логических процессора, параметры памяти `-Xms1G -Xmx3G`. У Paper один поток ввода-вывода. Игроков и других плагинов не было. Автопауза пустого сервера отключена.
- Каждый запуск начинался с копии одного мира Paper с сидом `12345`, включёнными структурами и пустым тестовым участком. Для каждого теста запускалась новая JVM. На этом компьютере Paper по умолчанию выделил шесть рабочих потоков. Для остальных запусков `chunk-system.worker-threads` выставлен в 24.
- Для Chunky выбран квадрат с центром `5120,-3072` и радиусом `511`. Для chunker использовались `--center=5128,-3064 --radius 512 --threads 24`. Программы по-разному определяют границы. После остановки сервера в файлах регионов проверены одни и те же 65×65 чанков с координатами X от `288` до `352` и Z от `-224` до `-160` включительно.
- Время chunker измерялось от запуска процесса до выхода. Время сервера отсчитывалось от сообщения о старте задания Chunky до подтверждения `save-all flush`. Для каждого прогона складывалось время обоих этапов, затем бралась медиана. Копирование мира и финальное сохранение при остановке исключены. Проверялся статус чанков, совпадение всех блоков не проверялось.

В тестах Chunky без предварительной генерации с 24 потоками медиана запуска Paper до сообщения `Done` составила 4,33 с. Ниже приведены [команды Chunky](https://github.com/pop4959/Chunky/wiki/Commands) для отдельного тестового мира. Перед сохранением дождитесь сообщения о завершении.

```text
chunky world <world-name>
chunky shape square
chunky center 5120 -3072
chunky radius 511
chunky start
```

```text
save-all flush
```

В отдельной проверке с созданием нового мира при каждом запуске сервера один Chunky справился за 5,72 с на 24 потоках и за 7,82 с на шести. На таких коротких тестах результат может зависеть от создания мира и прогрева JVM.

</details>

> [!IMPORTANT]
> В Paper 26.3 сборки 277 настройки генерации хранятся отдельно для каждого измерения. chunker не смог открыть такой мир напрямую. Только для теста в одноразовых копиях мира настройки Верхнего мира скопированы в стандартный для ванильного сервера путь на уровне мира. Неподдерживаемый датапак `paper` был пропущен.

### Предгенерация в 24 потока

На Ryzen 9 9900X утилита chunker генерировала **1 875 чанков/с** в режиме «Только рельеф» и **1 287 чанков/с** в обычном режиме. Без декорирования медианная скорость выросла **на 46%**.

| Режим | Медиана, чанков/с | Что остаётся серверу |
|---|---:|---|
| `--terrain-only` | **1 875** | Размещение частей структур, руд, деревьев и других объектов, освещение и начальный спавн мобов |
| Обычный | **1 287** | Освещение и начальный спавн мобов |

Это медианы итоговой скорости из `chunker generate` по девяти заданиям на режим с учётом записи регионов. Если включить запуск и завершение программы, получится 1 788 и 1 239 чанков/с соответственно.

**Результаты по участкам Верхнего мира**

| Центр в блоках (X, Z) | Только рельеф, чанков/с | Обычный режим, чанков/с |
|---|---:|---:|
| `0,0` | 1 875 | 1 218 |
| `5120,-3072` | 2 083 | 1 539 |
| `-8192,6144` | 1 737 | 1 287 |

В каждой строке приведена медиана трёх запусков на режим. Общая медиана рассчитана по всем девяти запускам каждого режима. Для каждого запуска использовалась пустая папка регионов и минимальные метаданные мира Minecraft 26.3 со стандартным пресетом, сидом `12345` и включёнными структурами. Тест проводился в Windows x86-64 с [исходным кодом chunker](https://github.com/mochensky/chunker/tree/d168441164215817663e0f1afc1e613af9935744), собранным через `cargo build --locked --release`, и локальным JAR-файлом сервера.

При радиусе 512 блоков на этих участках получается квадрат 64×64 чанка. Все 4 096 целевых чанков записаны без пропусков. В обычном режиме дополнительно сохраняется полоса шириной в один чанк по периметру, чтобы учесть объекты, выходящие за границу. Эти 260 чанков со статусом `terrain` не входят в счётчик скорости. В режиме «Только рельеф» программа рассчитывает стартовые точки структур и ссылки на них, чтобы сервер мог разместить части структур позже.

Для повтора используйте отдельную копию пустого тестового мира для каждой команды. Подставляйте координаты из таблицы в `--center`.

`--threads 0` использует все доступные логические процессоры, в этом тесте их было 24.

```bash
chunker --path /path/to/world-a generate --center=0,0 --radius 512 --threads 0 --terrain-only
chunker --path /path/to/world-b generate --center=0,0 --radius 512 --threads 0
```

### Сравнение с Java в один поток

На Ryzen 9 9900X тест генерации рельефа на Rust обработал **в 1,52 раза больше чанков в секунду**, чем Java-оракул. Обе реализации работали в один поток на одних и тех же 400 чанках Верхнего мира. В таблице приведены медианы пяти проходов.

| Реализация | Медиана времени на чанк | Чанков/с |
|---|---:|---:|
| chunker-worldgen 0.2.1 (Rust) | **5,17 мс** | **194** |
| Minecraft 26.3 (Java-оракул) | 7,85 мс | 127 |

Java-оракул вызывает методы ванильного сервера через reflection и создаёт временные соседние чанки. Это время входит в замер. Структуры, декорации, освещение и запись на диск исключены. Скорость полноценного сервера и плагина Chunky в этом тесте не измерялась.

**Условия теста**

- Windows x86-64, AMD Ryzen 9 9900X, Rust 1.99.0 (профиль release), Temurin 25.0.3 с максимальным размером кучи 2 ГБ.
- Minecraft 26.3, Верхний мир, сид `12345`. Координаты чанков по X от `300` до `319`, по Z от `-200` до `-181`. Каждый проход обрабатывает 400 чанков по рядам.
- Обе реализации определяют биомы в области 3×3 чанка, заполняют рельеф, применяют правила поверхности и вырезают пещеры. В Rust генератор используется повторно. Java-оракул создаёт генератор для каждого чанка и вызывает оригинальные классы сервера.
- Запуск процесса, загрузка реестров и вывод в консоль исключены. В Java два прогревочных и пять измеряемых проходов выполняются в одной JVM. В Rust для каждого из пяти проходов запускается отдельный процесс. Отношение скоростей рассчитано по медианам времени на чанк до округления числа чанков в секунду.

| Проход | 1 | 2 | 3 | 4 | 5 |
|---|---:|---:|---:|---:|---:|
| Rust (мс/чанк) | 5,03 | 5,00 | 5,21 | 5,36 | 5,17 |
| Java (мс/чанк) | 7,94 | 7,87 | 7,81 | 7,83 | 7,85 |

<details>
<summary>Как повторить замеры в Windows</summary>

Используйте [версию кода из теста](https://github.com/mochensky/chunker-worldgen/tree/f9296e3420257d7baabc72f998d79071e7bace0a). Добавьте Rust и JDK 25 в PATH. Сохраните код ниже в `TerrainBench.java` в корне репозитория. Он вызывает [Oracle.buildTerrain](https://github.com/mochensky/chunker-worldgen/blob/f9296e3420257d7baabc72f998d79071e7bace0a/tools/oracle/src/chunker/oracle/Oracle.java) с теми же координатами, что и [bench_terrain.rs](https://github.com/mochensky/chunker-worldgen/blob/f9296e3420257d7baabc72f998d79071e7bace0a/crates/chunker-worldgen/examples/bench_terrain.rs).

```java
package chunker.oracle;

import net.minecraft.SharedConstants;
import net.minecraft.server.Bootstrap;

public final class TerrainBench {
    static volatile Object sink;

    public static void main(String[] args) throws Exception {
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        var load = Oracle.class.getDeclaredMethod("loadRegistries");
        load.setAccessible(true);
        load.invoke(null);
        for (int pass = -2; pass < 5; pass++) {
            long start = System.nanoTime();
            for (int i = 0; i < 400; i++) {
                sink = Oracle.buildTerrain(12345L, "overworld", "minecraft:overworld",
                    300 + i % 20, -200 + i / 20, "carvers", -64, 384);
            }
            double seconds = (System.nanoTime() - start) / 1e9;
            System.out.printf(java.util.Locale.ROOT,
                "pass %d: %.4f s, %.2f ms/chunk, %.1f chunks/s%n",
                pass + 1, seconds, seconds * 2.5, 400 / seconds);
        }
        System.exit(0);
    }
}
```

Выполните команды в PowerShell из корня репозитория. Если файлы ванильного сервера уже подготовлены, пропустите первую команду.

```powershell
cargo xtask vanilla
cargo xtask oracle
cargo build --locked --release --example bench_terrain
$build = (Resolve-Path tools/oracle/build).Path
$cp = ".;$build;" + (Get-Content "$build/classpath.txt" -Raw).Trim()
javac -cp $cp -d target TerrainBench.java
java -Xmx2g -cp "target;$cp" chunker.oracle.TerrainBench
1..5 | ForEach-Object { & ./target/release/examples/bench_terrain.exe 400 }
```

</details>

## Разработка

### Подготовка

```bash
cargo xtask vanilla --version 26.4    # скачать сервер, извлечь данные, запустить отчёты datagen, декомпилировать
cargo xtask oracle --version 26.4     # скомпилировать Java-оракул против jar сервера
cargo test --release --workspace
```

Выполните первые две команды для `26.3` и `26.4`. Если файлов версии нет, её тесты пропускаются.

`cargo xtask vanilla` складывает всё в `vanilla/<version>/` (исключено из git): jar сервера и библиотеки, извлечённую папку `data/`, отчёты datagen и декомпилированные исходники в `src/`.

> [!IMPORTANT]
> Не добавляйте загруженные исходники и данные Mojang в Git.

Ещё две команды пересоздают таблицы, встроенные в `crates/chunker-data/data/<версия>/`:

```bash
cargo xtask blocks --version 26.4     # blocks.txt из отчётов datagen
cargo xtask extract --version 26.4    # остальные таблицы, через оракул
```

### Тесты

[`tools/oracle`](../../tools/oracle) - небольшая программа на Java, которая запускает настоящие классы сервера и отвечает на запросы: значения функций плотности, биомы, рельеф чанка, стартовые точки структур, результат декорирования области 3x3. Тесты в `crates/chunker-worldgen/tests/` обращаются к нему и сравнивают результаты побитово: биты float, id состояний блоков, карты высот, блок-сущности, тики и сущности.

| Тест | Что проверяет |
|---|---|
| `oracle_density` | функции noise router, точечную и объёмную выборку, все пресеты настроек шума |
| `oracle_biomes` | список параметров Верхнего мира по отчёту datagen, биомы чанков для четырёх источников |
| `oracle_terrain` | noise fill, правила поверхности и карверы в Верхнем мире, Незере и Энде |
| `oracle_structures` | кольца крепостей Края, все стартовые точки структур с их частями |
| `oracle_beardifier` | ядро beardifier, рельеф под структурами, которые его подстраивают |
| `oracle_java` | порядок обхода `java.util.HashSet` |
| `generator` | чанки в памяти: области, фильтр структур, `Detail::Surface` против полного рельефа (без Java) |
| `oracle_features` | порядок фич, декорированные чанки в разных биомах, части структур, полное декорирование |

Сущности сравниваются как полный NBT: обе стороны загружаются и снова сохраняются ванильными классами, поэтому значения по умолчанию не важны, важно только то, что задала генерация. Значения, которые ванилла берёт из незасеянного генератора сущности, в сравнение не входят.

Если файлы Java-оракула отсутствуют, зависимые от них тесты пропускают сравнения. Чтобы проверить совпадение с ванильным сервером, сначала подготовьте оракул.

Каждый оракул - это JVM, которая загружает весь сервер. Одновременно запускается не больше `CHUNKER_ORACLES` (по умолчанию 2) на тестовый бинарник, каждый с кучей `CHUNKER_ORACLE_XMX` (по умолчанию `2g`). Если JVM падает, тест завершается с ошибкой "oracle exited early"; её stderr сохраняется в `target/oracle-work/`.

### Дополнительные проверки

Медленные и исследовательские проверки помечены `#[ignore]` и настраиваются переменными окружения:

```bash
# Части заданных структур
CHUNKER_STRUCTURES=minecraft:monument cargo test --release --test oracle_features structure_pieces_match_vanilla -- --ignored

# Всё, что делает applyBiomeDecoration, вместе со структурами
CHUNKER_DIM=nether CHUNKER_STRUCTURES=1 cargo test --release --test oracle_features full_decoration_matches_vanilla -- --ignored

# Одна фича в заданной точке
CHUNKER_PLACE=minecraft:bush@-184,71,-888@12345 CHUNKER_FEATURE_CHUNKS=-12,-56 cargo test --test oracle_features single_feature -- --ignored
```

> [!NOTE]
> Если в `single_feature` данные блоков совпадают, а в конце ответа Java виден лишний разделитель `##`, проверьте, разместился ли хотя бы один блок. При пустом журнале размещения разделитель может попасть в сравнение.

**Другие переменные**

- `CHUNKER_DIM` - `overworld`, `nether` или `end`
- `CHUNKER_PIECE`, `CHUNKER_ALL_CHUNKS`, `CHUNKER_GRID_R` - сужают или расширяют `structure_pieces_match_vanilla`
- `CHUNKER_FEATURES` - фичи для `feature_hits`, который ищет чанки, где ванилла их размещает
- `CHUNKER_STRUCTURE_GRID`, `CHUNKER_STRUCTURE_SETS`, `CHUNKER_STRUCTURE_CHUNKS` - область поиска `oracle_structures`
- `CHUNKER_ORACLE_LOG=1` - при расхождении фич выводит первый отличающийся `setBlock`
- `CHUNKER_SABOTAGE=1` - намеренно ломает нашу сторону в тестах beardifier и фич; тогда они должны падать
- `CHUNKER_DIFFICULTY`, `CHUNKER_CLOCK`, `CHUNKER_GAME_TIME` - состояние мира для мобов структур (`hard` и часы `1920000` дают больше всего снаряжения и зачарований)
- `CHUNKER_ENTITY_LOG=<файл>` - дописывает ванильные сущности каждого сравнённого чанка, чтобы видеть, что покрыл прогон
- `CHUNKER_LOG_WINDOW=<n>` - выводит `n` вызовов `setBlock` вокруг первого расхождения

### Добавление шага генерации

1. Сначала добавьте команду оракула в `tools/oracle/src/common/chunker/oracle/` и тест.
2. Перенесите ванильный код и меняйте его, пока тест не пройдёт.
3. Намеренно сломайте его (сид + 1, пропущенный шаг) и убедитесь, что тест падает. Тест, который после этого проходит, ничего не проверяет.

### Правила побитовой точности

1. Функции плотности в 26.3 работают с `float`, координаты шума - с `double`. Сохраняйте типы операндов и порядок вычислений Java-кода: `int * float` приводит int, `float * double` расширяет float. Не используйте `mul_add`.
2. Не используйте `f32::max/min/signum/round` из Rust. Используйте `math::{max_f32, min_f32, signum_f32, round_f32}`: они повторяют поведение Java для NaN, знакового нуля и округления. То же для `floor_div` и `floor_mod`.
3. Целочисленная арифметика в Java переполняется по кругу. Используйте `wrapping_*` везде, где возможно переполнение (хэши, сиды).
4. Точечная выборка (`sample_value`) и объёмная (`sample_volume`) в ванилле дают разные результаты (`interpolated` накапливает шаги в объёмном режиме, `mul` пропускает второй аргумент при 0 только в точечном). Перенесены обе; всегда вызывайте ту, что вызывает ванилла.
5. Кэши меняют результаты: ячейка кэша, заполненная объёмной выборкой, отвечает на последующие точечные выборки внутри этого объёма. Порядок выборок через один `SamplerContext` должен совпадать с ванильным: построение aquifer, `doFill`, `buildSurface` (компиляция его правил заполняет плотности рудных жил), карверы.
6. Gson сохраняет десятичный текст чисел JSON, поэтому `Codec.FLOAT` - это `Float.parseFloat(text)`, а не `(float) Double.parseDouble(text)`. Используйте `codec::as_f32`.
7. Поиск в R-дереве `Climate` начинается с последнего результата текущего потока (`ThreadLocal` в ванилле), поэтому при равенстве результат зависит от истории. У нас тоже thread local.
8. Порядок компиляции правил поверхности и кэширование ленивых условий в точности следуют `MaterialRuleContext`.
9. `Math.sin` и `Math.cos` - интринсики HotSpot. `math::trig` округляет корректно, что совпадает с Java кроме примерно 0,15% входов. `Math.pow` и `Math.log` могут отличаться от системной libm на один ulp; они используются всего в нескольких местах.
10. В коде фич сохраняйте сравнения Java для NaN (`!(d < 0.0)` - не то же самое, что `d >= 0.0`), обходите `HashSet` через `java::JavaHashSet`, сохраняйте стабильность сортировок и сверяйте декомпилированные циклы с байткодом.
11. Ванилла меняет общие части структур в `postProcess` (позиции шаблонов, высоту земли у scattered-структур, флаги сундуков и спавнеров). Решает первый чанк, который размещает часть; это повторено через внутреннюю изменяемость.
12. Порядок `postProcess`: структуры по шагу генерации и порядку в реестре, стартовые точки одной структуры - в порядке `LongOpenHashSet` ссылок чанка. Все стартовые точки чанка используют одну общую область записи.

Декомпилированные исходники не всегда точны. Если код выглядит странно, проверьте байткод:

```bash
javap -c -p -cp vanilla/26.3/server-26.3.jar net.minecraft.world.level.levelgen.Aquifer
```

### Добавление версии Minecraft

`chunker_data::McVersion` перечисляет поддерживаемые версии. У каждой версии свои таблицы в `crates/chunker-data/data/<версия>/` и, где поведение ваниллы отличается, свои ветки в коде генерации.

1. Выполните `cargo xtask vanilla --version <v>` и `cargo xtask blocks --version <v>`, `cargo xtask oracle --version <v>`, `cargo xtask extract --version <v>`.
2. Добавьте вариант в `McVersion`.
3. Сравните декомпилированные пакеты `levelgen` с предыдущей версией и перенесите различия.
4. Расширьте тесты на новую версию.

### Стиль кода

- `cargo fmt --all -- --check` и `cargo clippy --workspace --all-targets -- -D warnings` должны проходить без предупреждений (проверяется в CI).
- Doc-комментарии называют ванильный оригинал (``/// `Aquifer.computeSubstance` ``), чтобы исходник было легко найти.
- Комментарии объясняют, почему код повторяет особенность ваниллы, а не что он делает.
- Никаких `unwrap()` на данных датапаков: возвращайте ошибки `anyhow` с контекстом.

Для горячего кода: не клонируйте `Arc` на каждый блок или выборку, разрешайте обращения к реестрам один раз на мир, берите буферы из пула `SamplerContext` вместо выделения памяти на каждый чанк.

## Источники данных

### Jar сервера и датапаки

Worldgen JSON (настройки шума, функции плотности, биомы, структуры, фичи, теги) и шаблоны структур читаются во время работы из jar сервера. Датапаки добавляются сверху в порядке `DataPacks.Enabled` из `level.dat`:

- `vanilla` - корень jar;
- `file/<имя>` - `<мир>/datapacks/<имя>` (папка или zip);
- любое другое имя - встроенный feature pack в jar (`data/minecraft/datapacks/<имя>/`).

Более поздние датапаки переопределяют ранние; теги объединяются, если в них не указан `replace`.

### Встроенные таблицы

Часть данных задаётся в Java-коде, а не в датапаке. Они извлекаются один раз для каждой версии и встраиваются из `crates/chunker-data/data/<версия>/`:

- `blocks.txt` - блоки, свойства и состояния в порядке реестра;
- `block_flags.txt` - свойства каждого состояния: воздух, жидкость, твёрдость, заменяемость, свет, прочные грани, коллизия, waterlogging и другие;
- `block_colors.txt` - цвет каждого состояния на карте;
- `block_classes.txt` - цепочка Java-классов каждого блока;
- `block_transforms.txt` - результат `rotate` и `mirror` для каждого состояния;
- `block_shapes.txt` - проверки соединения стен;
- `block_entities.nbt` - новая блок-сущность каждого блока до и после загрузки;
- `entity_attributes.txt` - значения атрибутов по умолчанию для каждого типа сущности;
- `item_enchantable.txt` - значение `enchantable` каждого предмета.

Списки параметров Верхнего мира и Незера ванилла тоже строит в коде. Они перенесены на Rust (`biome/overworld_builder.rs`) и проверяются по отчёту datagen.

## Особенности формата мира

- Измерения хранятся в `<мир>/dimensions/<namespace>/<path>/region`, включая Верхний мир.
- Настройки генерации мира лежат в `<мир>/data/minecraft/world_gen_settings.dat`. В старых мирах они были в `level.dat`.
- Статусы чанков: `empty`, `structure_starts`, `structure_references`, `noise_biomes`, `biomes`, `terrain`, `features`, `initialize_light`, `light`, `spawn`, `full`. Шаг `terrain` заменил `noise`, `surface` и `carvers`. `noise_biomes` появился в 26.4.
- С 26.4 чанк хранит статус в `status` (раньше `Status`), а биомы - для каждого блока (раньше для кубов 4x4x4).
- Состояние блока по умолчанию записывается в палитру просто id блока, любое другое - как `{"id": ..., "properties": {...}}`. Палитра, где есть и то и другое, оборачивает строки в `{"": "minecraft:stone"}`.
- Чанки размером от 256 секторов записываются в `c.<x>.<z>.mcc` рядом с region-файлом.

## Лицензия

MIT или Apache-2.0, на ваш выбор. См. [LICENSE-MIT](../../LICENSE-MIT) и [LICENSE-APACHE](../../LICENSE-APACHE).

Не является официальным продуктом Minecraft. Не одобрено и не связано с Mojang или Microsoft.

## Структура проекта

```
├── crates/
│   ├── chunker-anvil/           - файлы регионов и сжатие чанков
│   ├── chunker-data/            - датапаки, реестры и поиск JAR-файла
│   │   └── data/<version>/      - встроенные таблицы
│   ├── chunker-nbt/             - чтение и запись NBT
│   └── chunker-worldgen/
│       ├── examples/            - pregenerate, terrain, read_region, bench_terrain
│       ├── src/
│       │   ├── biome/           - Climate, источники биомов, OverworldBiomeBuilder, BiomeManager
│       │   ├── chunk/           - ProtoChunk, LevelChunkSection, Heightmap, сериализация чанка
│       │   ├── density/         - функции плотности: парсер, DensityFunctionCompiler, сэмплеры, CubicSpline
│       │   ├── entity/          - Mob.finalizeSpawn мобов структур, варианты при спавне, зачарование снаряжения
│       │   ├── feature/         - WorldGenRegion, размещаемые и настраиваемые фичи, поведение блоков, все типы фич, деревья
│       │   ├── job/             - задания предгенерации: порядок регионов, фазы рельефа и декорирования, запись регионов, продолжение
│       │   ├── math/            - Mth, семантика java.lang.Math, Interval, корректно округлённые sin/cos
│       │   ├── noise/           - шумы Перлина, симплекс, normal и blended
│       │   ├── random/          - LegacyRandomSource, XoroshiroRandomSource, WorldgenRandom, RandomSupport
│       │   ├── structure/       - размещение, стартовые точки, части, jigsaw, шаблоны, процессоры, все типы структур
│       │   ├── terrain/         - NoiseChunk, Aquifer, правила поверхности, карверы, Beardifier, buildTerrain
│       │   ├── world/           - World: открытие папки сервера или мира, датапаки, измерения, управление заданиями
│       │   ├── block_set.rs     - теги блоков как множества состояний
│       │   ├── codec.rs         - разбор чисел JSON
│       │   ├── generator.rs     - Generator: чанки по версии и сиду
│       │   ├── java.rs          - порядок обхода java.util.HashSet
│       │   ├── lib.rs           - публичные модули и экспорты
│       │   ├── preview.rs       - превью регионов и обзорные тайлы
│       │   ├── providers.rs     - IntProvider, FloatProvider, HeightProvider, WeightedList
│       │   ├── random_state.rs  - RandomState
│       │   ├── registry.rs      - реестры генерации мира
│       │   └── settings.rs      - NoiseGeneratorSettings, NoiseRouter
│       └── tests/               - сравнение с ванильным сервером
├── tools/oracle/                - Java-оракул
├── xtask/                       - vanilla, blocks, oracle, extract
└── Cargo.toml
```
