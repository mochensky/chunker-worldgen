//! WorldFiles discovery: paths, `level.dat`, world gen settings, data packs, dimensions, `session.lock`.

use std::fs;
use std::path::{Path, PathBuf};

use super::paper;
use crate::entity::{Difficulty, SpawnSettings};
use crate::generator::DimensionOverrides;
use anyhow::{Context, Result, bail};
use chunker_data::vanilla::ServerJar;
use chunker_data::{DataPacks, Identifier, McVersion, PackSource};
use chunker_nbt::{Compound, Tag};
use serde_json::Value;

/// An opened world folder (held locked while generating).
pub struct WorldFiles {
    pub dir: PathBuf,
    pub server_dir: Option<PathBuf>,
    pub level_name: String,
    pub data_version: i32,
    pub version: McVersion,
    pub seed: i64,
    /// Dimensions with their own seed or settings (Paper and servers based on it).
    pub overrides: Vec<(Identifier, DimensionOverrides)>,
    pub generate_structures: bool,
    pub enabled_packs: Vec<String>,
    /// Raw `dimensions` map from the world gen settings (NBT converted to JSON).
    pub dimensions: Vec<(Identifier, Value)>,
    /// `region-file-compression` from server.properties (informational; chunker writes zlib).
    pub region_compression: Option<String>,
    /// Difficulty and time of the world, for `finalizeSpawn` of structure mobs.
    pub spawn: SpawnSettings,
    lock: Option<fs::File>,
}

/// World gen settings and clocks relative to the world folder, or in Paper's layout to a dimension's.
pub(super) const WORLD_GEN_SETTINGS: &str = "data/minecraft/world_gen_settings.dat";
const WORLD_CLOCKS: &str = "data/minecraft/world_clocks.dat";

/// Folder of a dimension's files.
pub(super) fn dimension_dir(world: &Path, dimension: &Identifier) -> PathBuf {
    world
        .join("dimensions")
        .join(dimension.namespace())
        .join(dimension.path())
}

pub(super) fn read_world_gen_settings(path: &Path) -> Result<Compound> {
    chunker_nbt::read_compressed(fs::File::open(path)?)
        .with_context(|| format!("reading {}", path.display()))?
        .get_compound("data")
        .cloned()
        .with_context(|| format!("{} has no data", path.display()))
}

pub(super) fn seed_of(settings: &Compound) -> Result<i64> {
    settings
        .get_i64("seed")
        .context("world gen settings without seed")
}

pub(super) fn dimensions_of(settings: &Compound) -> Vec<(Identifier, Value)> {
    settings
        .get_compound("dimensions")
        .map(|d| {
            d.iter()
                .filter_map(|(k, v)| Some((Identifier::parse(k)?, nbt_to_json(v))))
                .collect()
        })
        .unwrap_or_default()
}

/// `level.dat` difficulty and game time, and the overworld clock (`data/minecraft/world_clocks.dat`).
fn spawn_settings(dir: &Path, data: &Compound) -> SpawnSettings {
    let difficulty = data
        .get_compound("difficulty_settings")
        .and_then(|d| d.get_str("difficulty"))
        .and_then(Difficulty::by_name)
        .or_else(|| data.get_i32("Difficulty").and_then(Difficulty::by_id))
        .unwrap_or(Difficulty::Normal);
    // Paper also leaves a file at vanilla's place, but only the dimension's one goes on.
    let clocks = fs::File::open(dimension_dir(dir, &Identifier::vanilla("overworld")).join(WORLD_CLOCKS))
        .or_else(|_| fs::File::open(dir.join(WORLD_CLOCKS)))
        .ok()
        .and_then(|f| chunker_nbt::read_compressed(f).ok());
    let clock_time = clocks
        .as_ref()
        .and_then(|c| {
            c.get_compound("data")?
                .get_compound("minecraft:overworld")?
                .get_i64("total_ticks")
        })
        .or_else(|| data.get_i64("DayTime"))
        .unwrap_or(0);
    SpawnSettings {
        difficulty,
        clock_time,
        game_time: data.get_i64("Time").unwrap_or(0),
        halloween: is_halloween(),
    }
}

/// `SpecialDates.isHalloween()`: October 31 (UTC here; vanilla uses the server's time zone).
fn is_halloween() -> bool {
    let Ok(now) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) else {
        return false;
    };
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = (now.as_secs() / 86400) as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    month == 10 && day == 31
}

/// Removes the Windows `\\?\` verbatim prefix added by `canonicalize`, for readable paths.
fn strip_verbatim(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => PathBuf::from(rest.to_owned()),
        _ => p,
    }
}

/// Converts NBT (as written by `JsonOps`-compatible codecs) into JSON for the shared parsers.
pub fn nbt_to_json(tag: &Tag) -> Value {
    match tag {
        Tag::Byte(v) => Value::from(*v as i64),
        Tag::Short(v) => Value::from(*v as i64),
        Tag::Int(v) => Value::from(*v as i64),
        Tag::Long(v) => Value::from(*v),
        Tag::Float(v) => serde_json::Number::from_f64(*v as f64)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        Tag::Double(v) => serde_json::Number::from_f64(*v)
            .map(Value::Number)
            .unwrap_or(Value::Null),
        Tag::String(s) => Value::String(s.clone()),
        Tag::ByteArray(a) => Value::Array(a.iter().map(|v| Value::from(*v as i64)).collect()),
        Tag::IntArray(a) => Value::Array(a.iter().map(|v| Value::from(*v as i64)).collect()),
        Tag::LongArray(a) => Value::Array(a.iter().map(|v| Value::from(*v)).collect()),
        Tag::List(l) => Value::Array(l.iter().map(nbt_to_json).collect()),
        Tag::Compound(c) => Value::Object(c.iter().map(|(k, v)| (k.to_owned(), nbt_to_json(v))).collect()),
    }
}

/// Locks a file like Java's `FileChannel.tryLock`, until it is closed.
///
/// On Linux the standard library uses `flock`, which doesn't see the `fcntl` lock of a Java server. An
/// open file description lock does, and unlike a plain `fcntl` lock it stays when the process closes
/// another handle of the same file. Elsewhere both kinds of locks see each other.
fn try_lock(file: &fs::File) -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::fd::AsRawFd;

        // SAFETY: `flock` is plain data, zero is valid for every field (`l_pid` has to be 0).
        let mut lock: libc::flock = unsafe { std::mem::zeroed() };
        lock.l_type = libc::F_WRLCK as _;
        lock.l_whence = libc::SEEK_SET as _;
        // SAFETY: the descriptor is open and `lock` lives through the call.
        if unsafe { libc::fcntl(file.as_raw_fd(), libc::F_OFD_SETLK, &lock) } == 0 {
            return true;
        }
        let error = std::io::Error::last_os_error().raw_os_error();
        if matches!(error, Some(libc::EAGAIN | libc::EACCES)) {
            return false;
        }
        // The file system doesn't know these locks.
    }
    file.try_lock().is_ok()
}

fn read_properties(path: &Path) -> Vec<(String, String)> {
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned()))
        .collect()
}

impl WorldFiles {
    /// Opens a world from either a server directory (with `server.properties`) or a world directory.
    pub fn open(path: &Path) -> Result<WorldFiles> {
        let path = strip_verbatim(
            fs::canonicalize(path).with_context(|| format!("{} does not exist", path.display()))?,
        );
        let (dir, server_dir, props) = if path.join("level.dat").is_file() {
            let parent = path.parent().map(Path::to_path_buf);
            let props = parent
                .as_ref()
                .map(|p| read_properties(&p.join("server.properties")))
                .unwrap_or_default();
            let server = parent.filter(|p| p.join("server.properties").is_file());
            (path.clone(), server, props)
        } else if path.join("server.properties").is_file() {
            let props = read_properties(&path.join("server.properties"));
            let level = props
                .iter()
                .find(|(k, _)| k == "level-name")
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| "world".into());
            (path.join(level), Some(path.clone()), props)
        } else {
            bail!(
                "{} is neither a world folder (level.dat) nor a server folder (server.properties)",
                path.display()
            );
        };
        if !dir.join("level.dat").is_file() {
            bail!(
                "no level.dat in {} — start the server once so it creates the world, then stop it and run chunker",
                dir.display()
            );
        }
        let level = chunker_nbt::read_compressed(fs::File::open(dir.join("level.dat"))?)
            .context("reading level.dat")?;
        let data = level.get_compound("Data").context("level.dat has no Data")?;
        let data_version = data.get_i32("DataVersion").unwrap_or(0);
        let version = McVersion::from_data_version(data_version).with_context(|| {
            let supported: Vec<&str> = McVersion::ALL.iter().map(|v| v.id()).collect();
            format!(
                "the world was saved by an unsupported Minecraft version (data version {data_version}; supported: {})",
                supported.join(", ")
            )
        })?;
        let level_name = data.get_str("LevelName").unwrap_or("world").to_owned();
        let enabled_packs: Vec<String> = data
            .get_compound("DataPacks")
            .and_then(|d| d.get_list("Enabled"))
            .map(|l| l.iter().filter_map(|t| t.as_str().map(str::to_owned)).collect())
            .unwrap_or_else(|| vec!["vanilla".to_owned()]);

        // 26.x keeps world gen settings in data/minecraft/world_gen_settings.dat; older worlds in level.dat.
        let wgs_path = dir.join(WORLD_GEN_SETTINGS);
        let (wgs, dimensions, overrides) = if wgs_path.is_file() {
            let wgs = read_world_gen_settings(&wgs_path)?;
            let dimensions = dimensions_of(&wgs);
            (wgs, dimensions, Vec::new())
        } else if let Some(paper) = paper::read(&dir, server_dir.as_deref())? {
            (paper.overworld, paper.dimensions, paper.overrides)
        } else if let Some(c) = data.get_compound("WorldGenSettings") {
            (c.clone(), dimensions_of(c), Vec::new())
        } else {
            bail!("world has no world gen settings");
        };
        let seed = seed_of(&wgs)?;
        let generate_structures = wgs
            .get_bool("generate_structures")
            .or(wgs.get_bool("generate_features"))
            .unwrap_or(true);
        let spawn = spawn_settings(&dir, data);
        let region_compression = props
            .iter()
            .find(|(k, _)| k == "region-file-compression")
            .map(|(_, v)| v.clone());
        Ok(WorldFiles {
            dir,
            server_dir,
            level_name,
            data_version,
            version,
            seed,
            overrides,
            generate_structures,
            enabled_packs,
            dimensions,
            region_compression,
            spawn,
            lock: None,
        })
    }

    /// Takes `session.lock` like the server does. Fails if the server (or another tool) runs.
    pub fn lock(&mut self) -> Result<()> {
        if self.lock.is_some() {
            return Ok(());
        }
        let path = self.dir.join("session.lock");
        let file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)?;
        if !try_lock(&file) {
            bail!(
                "the world is in use ({} is locked). Stop the Minecraft server before pre-generating",
                path.display()
            );
        }
        self.lock = Some(file);
        Ok(())
    }

    pub fn unlock(&mut self) {
        // Closing the file releases the lock.
        self.lock = None;
    }

    pub fn is_locked_by_us(&self) -> bool {
        self.lock.is_some()
    }

    /// Checks whether another process holds `session.lock` (best effort, without keeping it).
    pub fn is_in_use(&self) -> bool {
        if self.lock.is_some() {
            return false;
        }
        let path = self.dir.join("session.lock");
        let Ok(file) = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
        else {
            return false;
        };
        !try_lock(&file)
    }

    /// `DimensionType.getStorageFolder`: `dimensions/<ns>/<path>/region`.
    pub fn region_dir(&self, dimension: &Identifier) -> PathBuf {
        dimension_dir(&self.dir, dimension).join("region")
    }

    /// Builds the data pack stack in the order configured in `level.dat`.
    pub fn data_packs(&self, jar: &ServerJar) -> Result<DataPacks> {
        let mut packs = DataPacks::new();
        for name in &self.enabled_packs {
            if name == "vanilla" {
                packs.push(jar.vanilla_pack()?);
            } else if let Some(file) = name.strip_prefix("file/") {
                let p = self.dir.join("datapacks").join(file);
                if p.is_dir() {
                    packs.push(PackSource::directory(p));
                } else if p.is_file() {
                    packs.push(PackSource::zip_file(&p)?);
                } else {
                    tracing::warn!("enabled data pack {name} not found, skipping");
                }
            } else if let Some(pack) = jar.builtin_pack(name)? {
                packs.push(pack);
            } else if name != "paper" {
                // Paper's own pack only adds a chat type.
                tracing::warn!("enabled data pack {name} is not supported, skipping");
            }
        }
        if packs.sources().is_empty() {
            packs.push(jar.vanilla_pack()?);
        }
        Ok(packs)
    }
}

impl Drop for WorldFiles {
    fn drop(&mut self) {
        self.unlock();
    }
}

#[cfg(test)]
mod tests {
    use chunker_nbt::write_compressed;

    use super::*;

    fn compound(entries: Vec<(&str, Tag)>) -> Compound {
        let mut c = Compound::new();
        for (k, v) in entries {
            c.insert(k, v);
        }
        c
    }

    fn save(path: PathBuf, root: Compound) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        write_compressed(&root, fs::File::create(path).unwrap()).unwrap();
    }

    fn settings(seed: i64) -> Compound {
        let dimension =
            |settings: &str| Tag::Compound(compound(vec![("type", Tag::String(settings.into()))]));
        let dimensions = compound(vec![
            ("minecraft:overworld", dimension("minecraft:overworld")),
            ("minecraft:the_nether", dimension("minecraft:the_nether")),
        ]);
        let data = compound(vec![
            ("seed", Tag::Long(seed)),
            ("generate_structures", Tag::Byte(1)),
            ("dimensions", Tag::Compound(dimensions)),
        ]);
        compound(vec![("data", Tag::Compound(data))])
    }

    fn clocks(ticks: i64) -> Compound {
        let clock = compound(vec![("total_ticks", Tag::Long(ticks))]);
        let data = compound(vec![("minecraft:overworld", Tag::Compound(clock))]);
        compound(vec![("data", Tag::Compound(data))])
    }

    fn world(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("chunker-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let data = compound(vec![("DataVersion", Tag::Int(5023))]);
        save(
            dir.join("level.dat"),
            compound(vec![("Data", Tag::Compound(data))]),
        );
        save(dir.join(WORLD_CLOCKS), clocks(0));
        dir
    }

    #[test]
    fn lock_is_exclusive() {
        let dir = world("lock");
        save(dir.join(WORLD_GEN_SETTINGS), settings(7));
        let mut first = WorldFiles::open(&dir).unwrap();
        let mut second = WorldFiles::open(&dir).unwrap();
        first.lock().unwrap();
        assert!(second.lock().is_err());
        assert!(second.is_in_use());
        // Looking at the lock must not release it.
        assert!(second.lock().is_err());
        first.unlock();
        assert!(!second.is_in_use());
        second.lock().unwrap();
        drop((first, second));
        fs::remove_dir_all(dir).unwrap();
    }

    /// The lock of a Java server is an ordinary `fcntl` one.
    #[cfg(target_os = "linux")]
    #[test]
    fn lock_sees_a_java_server() {
        use std::os::fd::AsRawFd;

        let dir = world("java-lock");
        save(dir.join(WORLD_GEN_SETTINGS), settings(7));
        let server = fs::File::create(dir.join("session.lock")).unwrap();
        let mut lock: libc::flock = unsafe { std::mem::zeroed() };
        lock.l_type = libc::F_WRLCK as _;
        lock.l_whence = libc::SEEK_SET as _;
        // A process loses such a lock when it closes any handle of the file, and here the "server" is
        // this very process: take the lock again before each look.
        let start = || {
            assert_eq!(
                unsafe { libc::fcntl(server.as_raw_fd(), libc::F_SETLK, &lock) },
                0
            )
        };
        let mut files = WorldFiles::open(&dir).unwrap();
        start();
        assert!(files.is_in_use());
        start();
        assert!(files.lock().is_err());
        drop(server);
        files.lock().unwrap();
        drop(files);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn vanilla_layout() {
        let dir = world("vanilla");
        save(dir.join(WORLD_GEN_SETTINGS), settings(7));
        let files = WorldFiles::open(&dir).unwrap();
        assert_eq!((files.seed, files.dimensions.len()), (7, 2));
        assert!(files.overrides.is_empty());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn paper_layout_with_a_seed_per_dimension() {
        let dir = world("paper");
        assert!(WorldFiles::open(&dir).is_err());
        let nether = Identifier::vanilla("the_nether");
        let overworld = dimension_dir(&dir, &Identifier::vanilla("overworld"));
        save(overworld.join(WORLD_GEN_SETTINGS), settings(7));
        save(overworld.join(WORLD_CLOCKS), clocks(42));
        save(dimension_dir(&dir, &nether).join(WORLD_GEN_SETTINGS), settings(7));
        let files = WorldFiles::open(&dir).unwrap();
        assert_eq!((files.seed, files.dimensions.len()), (7, 2));
        assert_eq!(files.overrides[0].1.seed, None);
        assert_eq!(files.spawn.clock_time, 42);

        save(dimension_dir(&dir, &nether).join(WORLD_GEN_SETTINGS), settings(8));
        let files = WorldFiles::open(&dir).unwrap();
        assert_eq!(files.overrides[0].0, nether);
        assert_eq!(files.overrides[0].1.seed, Some(8));
        fs::remove_dir_all(dir).unwrap();
    }
}
