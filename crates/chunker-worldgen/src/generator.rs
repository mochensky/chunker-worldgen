//! Generating chunks without a world folder: a version, a seed and the data of the server jar.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use anyhow::{Context, Result, bail};
use chunker_data::blocks::BlockRegistry;
use chunker_data::vanilla;
use chunker_data::{DataPacks, Identifier, McVersion, PackSource};
use chunker_nbt::Compound;
use parking_lot::Mutex;
use rayon::prelude::*;
use rustc_hash::FxHashMap;
use serde_json::Value;

use crate::biome::{BiomeRegistry, BiomeResolver};
use crate::chunk::serialize::write_chunk;
use crate::chunk::{BlockEnv, ProtoChunk};
use crate::entity::SpawnSettings;
use crate::job::pipeline::{decorate_chunk, refresh_starts};
use crate::registry::WorldgenRegistries;
use crate::structure::registry::StructureRegistry;
use crate::structure::template::TemplateManager;
use crate::world::{Dimension, DimensionInfo};

/// Which structures are generated.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StructureFilter {
    /// Every structure, like vanilla.
    #[default]
    All,
    /// No structures (`generate-structures=false`).
    None,
    /// Only the structure sets with these ids and the sets that contain a structure with one of
    /// these ids: `minecraft:villages` or `minecraft:village_plains` for the villages. A set is kept
    /// or left out as a whole, so what is kept stands where vanilla puts it.
    Only(Vec<Identifier>),
}

/// How to set up a [`Generator`]. Start with [`GeneratorOptions::new`] and change what you need.
#[derive(Clone)]
#[non_exhaustive]
pub struct GeneratorOptions {
    pub version: McVersion,
    pub seed: i64,
    /// The world preset whose dimensions are generated: `minecraft:normal`,
    /// `minecraft:large_biomes`, `minecraft:amplified` or one of a data pack.
    pub preset: Identifier,
    pub structures: StructureFilter,
    /// Data packs on top of the vanilla one, the last one wins.
    pub data_packs: Vec<PackSource>,
    /// Difficulty and time of the world, which the equipment of structure mobs depends on.
    pub spawn: SpawnSettings,
    /// The server jar to read vanilla data from; looked up in `cache_dir` when `None`.
    pub server_jar: Option<PathBuf>,
    /// Where downloaded server jars are kept.
    pub cache_dir: PathBuf,
    /// Whether the server jar may be downloaded from Mojang when it is missing.
    pub allow_download: bool,
}

impl GeneratorOptions {
    /// A default world of `version`. Mojang's server jar is downloaded into `server-jars/` on the
    /// first use.
    pub fn new(version: McVersion, seed: i64) -> Self {
        Self {
            version,
            seed,
            preset: Identifier::vanilla("normal"),
            structures: StructureFilter::All,
            data_packs: Vec::new(),
            spawn: SpawnSettings::default(),
            server_jar: None,
            cache_dir: PathBuf::from("server-jars"),
            allow_download: true,
        }
    }
}

/// Settings of one dimension that differ from the world's. Vanilla has none; Paper servers keep them
/// per world in `spigot.yml`, in Paper's own settings and in the dimension's folder. [`World`] reads
/// them from there.
///
/// [`World`]: crate::World
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct DimensionOverrides {
    /// The world seed of this dimension.
    pub seed: Option<i64>,
    /// Whether the dimension has structures; [`StructureFilter`] applies on top.
    pub generate_structures: Option<bool>,
    /// The salt of structure sets placed on a grid, such as `minecraft:villages`.
    pub structure_salts: BTreeMap<Identifier, i32>,
    /// The salt of the random choice of chunks for `minecraft:mineshafts` and
    /// `minecraft:buried_treasures`.
    pub frequency_salts: BTreeMap<Identifier, i32>,
    /// The seed of structure sets placed in rings: `minecraft:strongholds`.
    pub ring_seeds: BTreeMap<Identifier, i64>,
    /// The seed of features (`worldgen/feature`).
    pub feature_seeds: BTreeMap<Identifier, i64>,
    /// Bedrock without the rough edge.
    pub flat_bedrock: bool,
}

type StructureData = (Arc<StructureRegistry>, Arc<TemplateManager>);

/// Generates the chunks of a world that doesn't have to exist on disk.
///
/// ```no_run
/// use chunker_data::McVersion;
/// use chunker_worldgen::{Detail, Generator, GeneratorOptions};
///
/// # fn main() -> anyhow::Result<()> {
/// let generator = Generator::new(GeneratorOptions::new(McVersion::V26_4, 12345))?;
/// let overworld = generator.dimension("minecraft:overworld")?;
/// for chunk in overworld.generate(0..=3, 0..=3, Detail::Features) {
///     println!("{} {}: {}", chunk.x, chunk.z, chunk.blocks.describe(chunk.get_block(8, 63, 8)));
/// }
/// # Ok(())
/// # }
/// ```
pub struct Generator {
    pub registries: Arc<WorldgenRegistries>,
    pub biomes: Arc<BiomeRegistry>,
    pub env: Arc<BlockEnv>,
    seed: i64,
    overrides: FxHashMap<Identifier, DimensionOverrides>,
    spawn: SpawnSettings,
    structures: StructureFilter,
    /// The `dimensions` of the world gen settings.
    configs: Vec<(Identifier, Value)>,
    dimensions: Mutex<FxHashMap<Identifier, Arc<Dimension>>>,
    /// Loaded on first use.
    structure_data: OnceLock<StructureData>,
}

impl Generator {
    /// Reads the vanilla data and sets up the dimensions of the preset.
    pub fn new(options: GeneratorOptions) -> Result<Self> {
        let jar = vanilla::locate(
            options.version,
            options.server_jar.as_deref(),
            None,
            &options.cache_dir,
            options.allow_download,
        )?;
        let mut packs = DataPacks::new();
        packs.push(jar.vanilla_pack()?);
        for pack in options.data_packs {
            packs.push(pack);
        }
        let preset = packs.require_json("worldgen/world_preset", &options.preset)?;
        let configs = preset
            .get("dimensions")
            .and_then(Value::as_object)
            .with_context(|| format!("world preset {} has no dimensions", options.preset))?
            .iter()
            .map(|(id, json)| {
                let id = Identifier::parse(id).with_context(|| format!("bad dimension id {id}"))?;
                Ok((id, json.clone()))
            })
            .collect::<Result<_>>()?;
        Self::with_dimensions(
            packs,
            options.version,
            options.seed,
            configs,
            options.structures,
            options.spawn,
        )
    }

    /// A generator for dimensions given like in the world gen settings: `(id, {type, generator})`.
    pub fn with_dimensions(
        packs: DataPacks,
        version: McVersion,
        seed: i64,
        dimensions: Vec<(Identifier, Value)>,
        structures: StructureFilter,
        spawn: SpawnSettings,
    ) -> Result<Self> {
        let registries = Arc::new(WorldgenRegistries::new(
            packs,
            BlockRegistry::for_version(version),
        ));
        Ok(Self {
            biomes: BiomeRegistry::load(&registries.packs)?,
            env: BlockEnv::load(&registries)?,
            registries,
            seed,
            overrides: FxHashMap::default(),
            spawn,
            structures,
            configs: dimensions,
            dimensions: Mutex::default(),
            structure_data: OnceLock::new(),
        })
    }

    pub fn version(&self) -> McVersion {
        self.registries.version()
    }

    pub fn seed(&self) -> i64 {
        self.seed
    }

    /// Gives dimensions their own seeds and settings, like Paper servers do.
    pub fn with_overrides(
        mut self,
        overrides: impl IntoIterator<Item = (Identifier, DimensionOverrides)>,
    ) -> Self {
        self.overrides = overrides.into_iter().collect();
        self.dimensions = Mutex::default();
        self
    }

    /// The seed a dimension is generated with.
    pub fn dimension_seed(&self, id: &Identifier) -> i64 {
        self.overrides(id).and_then(|o| o.seed).unwrap_or(self.seed)
    }

    pub(crate) fn overrides(&self, id: &Identifier) -> Option<&DimensionOverrides> {
        self.overrides.get(id)
    }

    /// The dimensions and whether they can be generated.
    pub fn dimensions(&self) -> Vec<DimensionInfo> {
        self.configs
            .iter()
            .map(|(id, json)| Dimension::describe(&self.registries, id, json))
            .collect()
    }

    /// The generator of a dimension, set up on first use.
    pub fn dimension(&self, id: &str) -> Result<Arc<Dimension>> {
        let id = Identifier::parse(id).with_context(|| format!("bad dimension id {id}"))?;
        let mut dimensions = self.dimensions.lock();
        if let Some(d) = dimensions.get(&id) {
            return Ok(d.clone());
        }
        let json = self
            .configs
            .iter()
            .find(|(d, _)| *d == id)
            .map(|(_, json)| json)
            .with_context(|| format!("there is no dimension {id}"))?;
        let has_structures = self.overrides(&id).and_then(|o| o.generate_structures);
        let structures = match self.structures {
            StructureFilter::None => None,
            _ if has_structures == Some(false) => None,
            _ => Some(self.structure_data().context("loading structures")?),
        };
        let dimension = Arc::new(Dimension::build(self, structures, &id, json)?);
        dimensions.insert(id, dimension.clone());
        Ok(dimension)
    }

    pub(crate) fn spawn(&self) -> SpawnSettings {
        self.spawn
    }

    /// The structure sets to keep, `None` for all.
    pub(crate) fn wanted_sets(&self, registry: &StructureRegistry) -> Result<Option<Vec<usize>>> {
        let StructureFilter::Only(ids) = &self.structures else {
            return Ok(None);
        };
        let mut wanted = Vec::new();
        for id in ids {
            let before = wanted.len();
            wanted.extend(registry.sets.iter().enumerate().filter_map(|(i, set)| {
                let named = set.id == *id;
                let contains = set
                    .structures
                    .iter()
                    .any(|&(s, _)| registry.structures[s].id == *id);
                (named || contains).then_some(i)
            }));
            if wanted.len() == before {
                bail!("no structure or structure set {id}");
            }
        }
        Ok(Some(wanted))
    }

    fn structure_data(&self) -> Result<StructureData> {
        if let Some(d) = self.structure_data.get() {
            return Ok(d.clone());
        }
        let registry = Arc::new(StructureRegistry::load(&self.registries, &self.biomes)?);
        let templates = Arc::new(TemplateManager::new(
            Arc::new(self.registries.packs.clone()),
            self.registries.blocks.clone(),
        ));
        Ok(self.structure_data.get_or_init(|| (registry, templates)).clone())
    }
}

/// How far [`Dimension::generate`] takes the chunks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Detail {
    /// Only the blocks around the surface, for maps and previews: about twice as fast as
    /// `Terrain`, but **not vanilla's chunk**. Everything deeper stays air and there are no
    /// structures, trees or other features. Don't write such chunks into a world. Dimensions
    /// without a surface to estimate (the Nether, the End) get the whole terrain.
    Surface,
    /// Vanilla's chunk before decoration: terrain, caves, fluids, surface blocks and the space
    /// made for structures.
    Terrain,
    /// The finished chunk: ores, plants, trees, structures with their loot and mobs.
    Features,
}

impl Dimension {
    /// Generates the chunks with these chunk coordinates, row by row (Z, then X).
    ///
    /// Works on all threads of the current rayon pool; use `ThreadPool::install` to limit them. The
    /// result only depends on the seed and the area. Decoration spills over into neighbouring
    /// chunks, so with [`Detail::Features`] the ring around the area is decorated as well: one call
    /// for a large area costs much less than many small ones. Where decorations of neighbouring
    /// chunks overlap, their order decides, and it is not fixed in vanilla either: such blocks may
    /// differ from a server's and between areas.
    pub fn generate(
        &self,
        x: RangeInclusive<i32>,
        z: RangeInclusive<i32>,
        detail: Detail,
    ) -> Vec<ProtoChunk> {
        if x.is_empty() || z.is_empty() {
            return Vec::new();
        }
        // Rings around the area: decorated chunks, and the terrain they reach into.
        let ring = if detail == Detail::Features { 2 } else { 0 };
        let terrain = Area::new(&x, &z, ring);
        let biome_area = Area::new(&x, &z, ring + 1);
        let biomes: Vec<BiomeResolver> = biome_area
            .positions()
            .into_par_iter()
            .map(|(cx, cz)| self.resolve_biomes(cx, cz))
            .collect();
        let starts = self.start_cache();
        let chunks: Vec<ProtoChunk> = terrain
            .positions()
            .into_par_iter()
            .map(|(cx, cz)| {
                let neighbor = |dx, dz| &biomes[biome_area.index(cx + dx, cz + dz)];
                if detail == Detail::Surface {
                    self.generate_surface(cx, cz, neighbor)
                } else {
                    self.generate_terrain(cx, cz, neighbor, &starts)
                }
            })
            .collect();
        if detail != Detail::Features {
            return chunks;
        }

        let chunks: Vec<Mutex<ProtoChunk>> = chunks.into_iter().map(Mutex::new).collect();
        let decorated = Area::new(&x, &z, 1).positions();
        // Chunks of one phase have disjoint 3x3 neighbourhoods.
        for phase in 0..9 {
            decorated
                .par_iter()
                .filter(|(cx, cz)| cx.rem_euclid(3) + 3 * cz.rem_euclid(3) == phase)
                .for_each(|&(cx, cz)| {
                    let mut around: Vec<_> = (0..9)
                        .map(|i| chunks[terrain.index(cx - 1 + i % 3, cz - 1 + i / 3)].lock())
                        .collect();
                    let around = around.iter_mut().map(|c| &mut **c).collect();
                    decorate_chunk(self, &starts, cx, cz, around, [true; 9]);
                });
        }
        chunks
            .into_iter()
            .map(Mutex::into_inner)
            .filter(|c| x.contains(&c.x) && z.contains(&c.z))
            .map(|mut c| {
                refresh_starts(self, &starts, &mut c);
                c
            })
            .collect()
    }

    /// The chunk NBT that the server stores in its region files.
    pub fn chunk_nbt(&self, chunk: &ProtoChunk) -> Compound {
        write_chunk(
            chunk,
            &self.biomes,
            self.terrain.version.data_version(),
            self.features.spawn.game_time,
        )
    }
}

/// A rectangle of chunks, stored row by row.
struct Area {
    min_x: i32,
    min_z: i32,
    size_x: i32,
    size_z: i32,
}

impl Area {
    fn new(x: &RangeInclusive<i32>, z: &RangeInclusive<i32>, ring: i32) -> Self {
        Self {
            min_x: x.start() - ring,
            min_z: z.start() - ring,
            size_x: x.end() - x.start() + 1 + 2 * ring,
            size_z: z.end() - z.start() + 1 + 2 * ring,
        }
    }

    fn positions(&self) -> Vec<(i32, i32)> {
        (0..self.size_z)
            .flat_map(|z| (0..self.size_x).map(move |x| (self.min_x + x, self.min_z + z)))
            .collect()
    }

    fn index(&self, x: i32, z: i32) -> usize {
        ((z - self.min_z) * self.size_x + (x - self.min_x)) as usize
    }
}
