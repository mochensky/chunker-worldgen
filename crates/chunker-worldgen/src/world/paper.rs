//! Worlds of Paper and the servers based on it: their folder layout and the settings of `spigot.yml`
//! and Paper that change what is generated.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::Result;
use chunker_anvil::{Region, RegionPos};
use chunker_data::Identifier;
use chunker_nbt::Compound;
use serde_json::Value;

use super::files::{WORLD_GEN_SETTINGS, dimension_dir, dimensions_of, read_world_gen_settings, seed_of};
use crate::generator::DimensionOverrides;

/// What the settings files of a Paper world say.
pub(super) struct PaperSettings {
    /// The world gen settings of the overworld.
    pub overworld: Compound,
    pub dimensions: Vec<(Identifier, Value)>,
    pub overrides: Vec<(Identifier, DimensionOverrides)>,
}

/// Reads a world where every dimension has a whole copy of vanilla's settings in its own folder, and
/// its own seed and generator count. Worlds created by plugins are dimensions as well.
pub(super) fn read(dir: &Path, server_dir: Option<&Path>) -> Result<Option<PaperSettings>> {
    let overworld_id = Identifier::vanilla("overworld");
    let path = dimension_dir(dir, &overworld_id).join(WORLD_GEN_SETTINGS);
    if !path.is_file() {
        return Ok(None);
    }
    let overworld = read_world_gen_settings(&path)?;
    let seed = seed_of(&overworld)?;
    let spigot = server_dir.map(|s| Yaml::read(&s.join("spigot.yml")));
    let defaults = server_dir.map(|s| Yaml::read(&s.join("config/paper-world-defaults.yml")));

    let mut dimensions = dimensions_of(&overworld);
    for id in plugin_worlds(dir) {
        if dimensions.iter().any(|(d, _)| *d == id) {
            continue;
        }
        match plugin_world(dir, &id) {
            Ok(Some(config)) => dimensions.push((id, config)),
            Ok(None) => tracing::warn!(
                "world {id} has no generated chunks to tell its type by, skipping; visit it once on the server"
            ),
            Err(e) => tracing::warn!("skipping world {id}: {e:#}"),
        }
    }

    let mut overrides = Vec::new();
    for (id, config) in &mut dimensions {
        let folder = dimension_dir(dir, id);
        let mut own = DimensionOverrides::default();
        let path = folder.join(WORLD_GEN_SETTINGS);
        if *id != overworld_id && path.is_file() {
            let settings = read_world_gen_settings(&path)?;
            own.seed = Some(seed_of(&settings)?).filter(|s| *s != seed);
            own.generate_structures = settings.get_bool("generate_structures");
            if let Some((_, own_config)) = dimensions_of(&settings).into_iter().find(|(d, _)| d == id) {
                *config = own_config;
            }
        }
        if let Some(yaml) = spigot.as_ref().and_then(Option::as_ref) {
            read_spigot(yaml, id, &mut own);
        }
        let world_config = Yaml::read(&folder.join("paper-world.yml"));
        let default_config = defaults.as_ref().and_then(Option::as_ref);
        for yaml in default_config.into_iter().chain(&world_config) {
            read_paper(yaml, &mut own);
        }
        if own != DimensionOverrides::default() {
            overrides.push((id.clone(), own));
        }
    }
    Ok(Some(PaperSettings {
        overworld,
        dimensions,
        overrides,
    }))
}

/// Dimension folders with world gen settings, `dimensions/<namespace>/<path>`; a path may have several
/// parts.
fn plugin_worlds(dir: &Path) -> Vec<Identifier> {
    fn visit(folder: &Path, namespace: &str, path: &str, depth: usize, out: &mut Vec<Identifier>) {
        if folder.join(WORLD_GEN_SETTINGS).is_file() {
            out.extend(Identifier::parse(&format!("{namespace}:{path}")));
            return;
        }
        if depth == 0 {
            return;
        }
        for (name, sub) in folders(folder) {
            let path = if path.is_empty() {
                name
            } else {
                format!("{path}/{name}")
            };
            visit(&sub, namespace, &path, depth - 1, out);
        }
    }
    let mut out = Vec::new();
    for (namespace, folder) in folders(&dir.join("dimensions")) {
        visit(&folder, &namespace, "", 4, &mut out);
    }
    out.sort();
    out
}

fn folders(dir: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
        .collect()
}

/// The configuration of a world created by a plugin (`CraftServer.createWorld`): one of the vanilla
/// dimensions of its own settings. The server doesn't store which one, the plugin says it on every
/// start; the chunks that are already there tell it too.
fn plugin_world(dir: &Path, id: &Identifier) -> Result<Option<Value>> {
    let folder = dimension_dir(dir, id);
    let Some(kind) = kind_of_chunks(&folder.join("region"))? else {
        return Ok(None);
    };
    let settings = read_world_gen_settings(&folder.join(WORLD_GEN_SETTINGS))?;
    Ok(dimensions_of(&settings)
        .into_iter()
        .find(|(d, _)| *d == kind)
        .map(|(_, config)| config))
}

fn kind_of_chunks(region_dir: &Path) -> Result<Option<Identifier>> {
    for file in fs::read_dir(region_dir).into_iter().flatten().flatten() {
        let Some(pos) = file.file_name().to_str().and_then(RegionPos::parse_file_name) else {
            continue;
        };
        let region = Region::load(region_dir, pos)?;
        for chunk in (0..1024).filter_map(|i| region.get(i)) {
            if let Some(kind) = chunk.decode_nbt().ok().as_ref().and_then(kind_of_chunk) {
                return Ok(Some(Identifier::vanilla(kind)));
            }
        }
    }
    Ok(None)
}

fn kind_of_chunk(chunk: &Compound) -> Option<&'static str> {
    for section in chunk.get_list("sections")?.iter() {
        let palette = section
            .as_compound()
            .and_then(|s| s.get_compound("biomes"))
            .and_then(|b| b.get_list("palette"));
        for biome in palette
            .into_iter()
            .flat_map(|p| p.iter())
            .filter_map(|b| b.as_str())
        {
            match biome.strip_prefix("minecraft:").unwrap_or(biome) {
                "nether_wastes" | "soul_sand_valley" | "crimson_forest" | "warped_forest"
                | "basalt_deltas" => {
                    return Some("the_nether");
                }
                "the_end" | "end_highlands" | "end_midlands" | "small_end_islands" | "end_barrens" => {
                    return Some("the_end");
                }
                _ => {}
            }
        }
        // Only the overworld goes below zero; with biomes of data packs that is all there is.
        if palette.is_some() && chunk.get_i32("yPos")? < 0 {
            return Some("overworld");
        }
    }
    None
}

/// `SpigotWorldConfig.initWorldGenSeeds` and the sets it is used for. The value replaces the salt of the
/// data packs even when the file holds the default.
const STRUCTURE_SALTS: [(&str, &str, i32); 18] = [
    ("villages", "seed-village", 10387312),
    ("desert_pyramids", "seed-desert", 14357617),
    ("igloos", "seed-igloo", 14357618),
    ("jungle_temples", "seed-jungle", 14357619),
    ("swamp_huts", "seed-swamp", 14357620),
    ("ocean_monuments", "seed-monument", 10387313),
    ("shipwrecks", "seed-shipwreck", 165745295),
    ("ocean_ruins", "seed-ocean", 14357621),
    ("pillager_outposts", "seed-outpost", 165745296),
    ("end_cities", "seed-endcity", 10387313),
    ("nether_complexes", "seed-nether", 30084232),
    ("woodland_mansions", "seed-mansion", 10387319),
    ("nether_fossils", "seed-fossil", 14357921),
    ("ruined_portals", "seed-portal", 34222645),
    ("ancient_cities", "seed-ancientcity", 20083232),
    ("trail_ruins", "seed-trailruins", 83469867),
    ("trial_chambers", "seed-trialchambers", 94251327),
    ("abandoned_camp", "seed-abandonedcamp", 91231127),
];

fn read_spigot(yaml: &Yaml, id: &Identifier, out: &mut DimensionOverrides) {
    // `getInt`: the world's own section, then the default one, then the default of the code.
    let get = |key: &str| {
        yaml.get(&["world-settings", id.as_str(), key])
            .or_else(|| yaml.get(&["world-settings", "default", key]))
    };
    // A number in quotes is a string for Bukkit's `getInt`, which then takes the next value.
    let int = |key: &str, default: i32| {
        ["default", id.as_str()]
            .iter()
            .filter_map(|section| yaml.get(&["world-settings", section, key])?.int())
            .next_back()
            .map_or(default, |v| v as i32)
    };
    for (set, key, default) in STRUCTURE_SALTS {
        out.structure_salts
            .insert(Identifier::vanilla(set), int(key, default));
    }
    out.frequency_salts.insert(
        Identifier::vanilla("buried_treasures"),
        int("seed-buriedtreasure", 10387320),
    );
    if let Some(salt) = get("seed-mineshaft").and_then(|v| v.text.parse().ok()) {
        out.frequency_salts
            .insert(Identifier::vanilla("mineshafts"), salt);
    }
    if let Some(seed) = get("seed-stronghold").and_then(|v| v.text.parse().ok()) {
        out.ring_seeds.insert(Identifier::vanilla("strongholds"), seed);
    }
}

/// `feature-seeds` and `environment.generate-flat-bedrock` of `WorldConfiguration`; the world's own file
/// is read after the defaults.
fn read_paper(yaml: &Yaml, out: &mut DimensionOverrides) {
    for (feature, value) in yaml.children(&["feature-seeds", "features"]) {
        let (Some(id), Ok(seed)) = (Identifier::parse(feature), value.text.parse::<i64>()) else {
            continue;
        };
        // -1 stands for "not set".
        if seed == -1 {
            out.feature_seeds.remove(&id);
        } else {
            out.feature_seeds.insert(id, seed);
        }
    }
    if let Some(v) = yaml.get(&["environment", "generate-flat-bedrock"]) {
        out.flat_bedrock = v.text.eq_ignore_ascii_case("true");
    }
}

/// The scalars of a YAML file by their path. Reads what the server writes: nested block mappings, with
/// comments, quotes and one-line `{a: b}` mappings; lists and multi-line strings are skipped.
#[derive(Default)]
struct Yaml(BTreeMap<Vec<String>, Scalar>);

struct Scalar {
    text: String,
    quoted: bool,
}

impl Scalar {
    fn parse(s: &str) -> Scalar {
        let s = s.trim();
        for quote in ['\'', '"'] {
            if let Some((text, _)) = s.strip_prefix(quote).and_then(|r| r.split_once(quote)) {
                return Scalar {
                    text: text.to_owned(),
                    quoted: true,
                };
            }
        }
        let end = if s.starts_with('#') { Some(0) } else { s.find(" #") };
        Scalar {
            text: s[..end.unwrap_or(s.len())].trim_end().to_owned(),
            quoted: false,
        }
    }

    fn int(&self) -> Option<i64> {
        self.text.replace('_', "").parse().ok().filter(|_| !self.quoted)
    }
}

/// Splits `key: value`; the key may contain colons (`minecraft:overworld:`) and be in quotes.
fn key_value(line: &str) -> Option<(String, &str)> {
    for quote in ['\'', '"'] {
        if let Some((key, rest)) = line.strip_prefix(quote).and_then(|r| r.split_once(quote)) {
            return Some((key.to_owned(), rest.trim_start().strip_prefix(':')?));
        }
    }
    if let Some((key, value)) = line.split_once(": ") {
        return Some((key.trim_end().to_owned(), value));
    }
    Some((line.trim_end().strip_suffix(':')?.to_owned(), ""))
}

impl Yaml {
    fn read(path: &Path) -> Option<Yaml> {
        fs::read_to_string(path).ok().map(|text| Yaml::parse(&text))
    }

    fn parse(text: &str) -> Yaml {
        let mut out = Yaml::default();
        // The open mappings: indentation and key.
        let mut path: Vec<(usize, String)> = Vec::new();
        // Lines deeper than this belong to a list item or a multi-line string.
        let mut skip: Option<usize> = None;
        for line in text.trim_start_matches('\u{feff}').lines() {
            let content = line.trim();
            if content.is_empty() || content.starts_with('#') || content == "---" {
                continue;
            }
            let indent = line.len() - line.trim_start().len();
            if skip.is_some_and(|s| indent > s) {
                continue;
            }
            skip = None;
            if content == "-" || content.starts_with("- ") {
                skip = Some(indent);
                continue;
            }
            let Some((key, value)) = key_value(content) else {
                continue;
            };
            path.retain(|(i, _)| *i < indent);
            path.push((indent, key));
            let keys = || path.iter().map(|(_, k)| k.clone());
            let value = value.trim();
            if value.starts_with(['|', '>']) {
                skip = Some(indent);
            } else if let Some((entries, _)) = value.strip_prefix('{').and_then(|v| v.split_once('}')) {
                for (key, value) in entries.split(',').filter_map(|e| key_value(e.trim())) {
                    out.0.insert(keys().chain([key]).collect(), Scalar::parse(value));
                }
            } else if !value.is_empty() && !value.starts_with('#') {
                out.0.insert(keys().collect(), Scalar::parse(value));
            }
        }
        out
    }

    fn get(&self, path: &[&str]) -> Option<&Scalar> {
        self.0
            .get(&path.iter().map(|p| (*p).to_owned()).collect::<Vec<_>>())
    }

    fn children<'a>(&'a self, path: &'a [&str]) -> impl Iterator<Item = (&'a str, &'a Scalar)> {
        self.0.iter().filter_map(move |(k, v)| {
            let (last, parent) = k.split_last()?;
            parent
                .iter()
                .map(String::as_str)
                .eq(path.iter().copied())
                .then_some((last.as_str(), v))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spigot_seeds_of_a_world() {
        let yaml = Yaml::parse(
            "# comment\nadvancements:\n  disabled:\n  - minecraft:story/disabled\nworld-settings:\n  default:\n    \
             seed-village: 5 # own\n    seed-igloo: '7'\n    seed-mineshaft: default\n    seed-stronghold: 99\n    \
             max-tick-time:\n      tile: 50\n    seed-desert: 6\n  minecraft:the_nether:\n    seed-village: -8\n    \
             seed-mineshaft: '12'\n",
        );
        let read = |world: &str| {
            let mut out = DimensionOverrides::default();
            read_spigot(&yaml, &Identifier::vanilla(world), &mut out);
            out
        };
        let salt = |o: &DimensionOverrides, set: &str| o.structure_salts[&Identifier::vanilla(set)];
        let overworld = read("overworld");
        assert_eq!(salt(&overworld, "villages"), 5);
        assert_eq!(salt(&overworld, "desert_pyramids"), 6);
        assert_eq!(salt(&overworld, "igloos"), 14357618);
        assert_eq!(overworld.ring_seeds[&Identifier::vanilla("strongholds")], 99);
        assert_eq!(overworld.frequency_salts.len(), 1);
        let nether = read("the_nether");
        assert_eq!(salt(&nether, "villages"), -8);
        assert_eq!(salt(&nether, "desert_pyramids"), 6);
        assert_eq!(nether.frequency_salts[&Identifier::vanilla("mineshafts")], 12);
    }

    #[test]
    fn paper_settings_of_a_world() {
        let defaults = "environment:\n  generate-flat-bedrock: true\nfeature-seeds:\n  features:\n    \
                        minecraft:ore_coal: 4\n    minecraft:oak: 5\n";
        let world = "feature-seeds:\n  features: {minecraft:oak: -1, 'minecraft:lake_lava': -6}\n";
        let mut out = DimensionOverrides::default();
        read_paper(&Yaml::parse(defaults), &mut out);
        read_paper(&Yaml::parse(world), &mut out);
        assert!(out.flat_bedrock);
        let seeds: Vec<(&str, i64)> = out.feature_seeds.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        assert_eq!(seeds, [("minecraft:lake_lava", -6), ("minecraft:ore_coal", 4)]);
    }
}
