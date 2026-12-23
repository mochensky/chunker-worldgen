//! `BlockPredicate`.

use std::sync::Arc;

use anyhow::{Context, Result, bail};
use chunker_data::blocks::{BlockFlags, BlockState, Fluid};
use serde_json::Value;

use super::Region;
use super::registry::{BiomeSet, Parser};
use crate::block_set::StateSet;
use crate::chunk::HeightmapKind;
use crate::codec::{as_array, field, type_name};
use crate::structure::geom::{BlockPos, Direction};
use crate::terrain::material::VerticalAnchor;

#[derive(Debug)]
pub enum BlockPredicate {
    MatchingBlocks(BlockPos, Arc<StateSet>),
    MatchingBlockTag(BlockPos, Arc<StateSet>),
    MatchingFluids(BlockPos, Vec<Fluid>, Vec<FluidProperty>),
    /// Since 26.4: below the first free block of a heightmap.
    BelowHeightmap(HeightmapKind),
    MatchingBiomes(BiomeSet),
    HasSturdyFace(BlockPos, Direction),
    Solid(BlockPos),
    Replaceable(BlockPos),
    WouldSurvive(BlockPos, BlockState),
    InsideWorldBounds(BlockPos),
    AnyOf(Vec<BlockPredicate>),
    AllOf(Vec<BlockPredicate>),
    Not(Box<BlockPredicate>),
    True,
    Unobstructed,
    HeightRange(VerticalAnchor, VerticalAnchor),
    VolumeMatch(BlockPos, BlockPos, Box<BlockPredicate>),
}

/// One property of a `StatePropertiesPredicate` on a fluid state of 26.4 (`source`, `level`), as an
/// inclusive range of its values. Nothing matches an unknown property or value.
#[derive(Debug)]
pub struct FluidProperty {
    source: bool,
    range: Option<(i32, i32)>,
}

impl FluidProperty {
    fn parse_all(json: &Value) -> Result<Vec<Self>> {
        let object = json.as_object().context("fluid properties are not an object")?;
        object
            .iter()
            .map(|(name, matcher)| {
                let source = name == "source";
                let value = |v: &Value| -> Result<Option<i32>> {
                    let text = crate::codec::as_str(v)?;
                    Ok(match name.as_str() {
                        "source" => text.parse::<bool>().ok().map(i32::from),
                        "level" => text.parse().ok().filter(|l| (1..=8).contains(l)),
                        _ => None,
                    })
                };
                let range = match matcher {
                    Value::Object(o) => {
                        let bound = |key: &str, open: i32| o.get(key).map_or(Ok(Some(open)), value);
                        bound("min", i32::MIN)?.zip(bound("max", i32::MAX)?)
                    }
                    exact => value(exact)?.map(|v| (v, v)),
                };
                Ok(Self { source, range })
            })
            .collect()
    }

    fn matches(&self, flags: &BlockFlags) -> bool {
        let value = if self.source {
            flags.is_fluid_source() as i32
        } else {
            flags.fluid_amount() as i32
        };
        flags.has_fluid() && self.range.is_some_and(|(min, max)| value >= min && value <= max)
    }
}

pub fn parse_offset(json: &Value, name: &str) -> Result<BlockPos> {
    match json.get(name) {
        None => Ok(BlockPos::ZERO),
        Some(v) => {
            let a = as_array(v)?;
            if a.len() != 3 {
                bail!("expected 3 coordinates in {name}");
            }
            Ok(BlockPos::new(
                crate::codec::as_i32(&a[0])?,
                crate::codec::as_i32(&a[1])?,
                crate::codec::as_i32(&a[2])?,
            ))
        }
    }
}

impl BlockPredicate {
    pub fn parse(p: &Parser, json: &Value) -> Result<Self> {
        let offset = || parse_offset(json, "offset");
        Ok(match type_name(json)?.as_str() {
            "matching_blocks" => {
                BlockPredicate::MatchingBlocks(offset()?, p.block_set(field(json, "blocks")?)?)
            }
            "matching_block_tag" => {
                BlockPredicate::MatchingBlockTag(offset()?, p.tag(crate::codec::str_field(json, "tag")?)?)
            }
            "matching_fluids" => BlockPredicate::MatchingFluids(
                offset()?,
                p.fluid_set(field(json, "fluids")?)?,
                match json.get("state") {
                    Some(state) => FluidProperty::parse_all(state)?,
                    None => Vec::new(),
                },
            ),
            "below_heightmap" => BlockPredicate::BelowHeightmap(HeightmapKind::from_key(
                crate::codec::str_field(json, "heightmap")?,
            )?),
            "matching_biomes" => BlockPredicate::MatchingBiomes(p.biome_set(field(json, "biomes")?)?),
            "has_sturdy_face" => BlockPredicate::HasSturdyFace(
                offset()?,
                Direction::parse(crate::codec::str_field(json, "direction")?)?,
            ),
            "solid" => BlockPredicate::Solid(offset()?),
            "replaceable" => BlockPredicate::Replaceable(offset()?),
            "would_survive" => BlockPredicate::WouldSurvive(offset()?, p.state(field(json, "state")?)?),
            "inside_world_bounds" => BlockPredicate::InsideWorldBounds(offset()?),
            "any_of" => BlockPredicate::AnyOf(Self::list(p, json)?),
            "all_of" => BlockPredicate::AllOf(Self::list(p, json)?),
            "not" => BlockPredicate::Not(Box::new(Self::parse(p, field(json, "predicate")?)?)),
            "true" => BlockPredicate::True,
            "unobstructed" => BlockPredicate::Unobstructed,
            "height_range" => BlockPredicate::HeightRange(
                VerticalAnchor::parse(field(json, "min_inclusive")?)?,
                VerticalAnchor::parse(field(json, "max_inclusive")?)?,
            ),
            "volume_match" => BlockPredicate::VolumeMatch(
                parse_offset(json, "min")?,
                parse_offset(json, "max")?,
                Box::new(Self::parse(p, field(json, "match")?)?),
            ),
            other => bail!("unknown block predicate {other}"),
        })
    }

    fn list(p: &Parser, json: &Value) -> Result<Vec<BlockPredicate>> {
        as_array(field(json, "predicates")?)?
            .iter()
            .map(|v| Self::parse(p, v))
            .collect()
    }

    pub fn test(&self, region: &Region, pos: BlockPos) -> bool {
        let env = region.env;
        match self {
            BlockPredicate::MatchingBlocks(o, set) | BlockPredicate::MatchingBlockTag(o, set) => {
                set.contains(region.get(pos.add(*o)))
            }
            BlockPredicate::MatchingFluids(o, fluids, properties) => {
                let flags = region.flags(pos.add(*o));
                fluids.contains(&flags.fluid()) && properties.iter().all(|p| p.matches(&flags))
            }
            BlockPredicate::BelowHeightmap(kind) => pos.y < region.first_available(*kind, pos.x, pos.z),
            BlockPredicate::MatchingBiomes(set) => set.contains(region.biome(pos)),
            BlockPredicate::HasSturdyFace(o, d) => {
                let at = pos.add(*o);
                super::behaviour::is_face_sturdy(env, region.get(at), *d)
            }
            BlockPredicate::Solid(o) => region.flags(pos.add(*o)).is_solid(),
            BlockPredicate::Replaceable(o) => region.flags(pos.add(*o)).can_be_replaced(),
            BlockPredicate::WouldSurvive(o, state) => {
                super::behaviour::can_survive(region, *state, pos.add(*o))
            }
            BlockPredicate::InsideWorldBounds(o) => !region.is_outside_build_height(pos.add(*o).y),
            BlockPredicate::AnyOf(list) => list.iter().any(|p| p.test(region, pos)),
            BlockPredicate::AllOf(list) => list.iter().all(|p| p.test(region, pos)),
            BlockPredicate::Not(p) => !p.test(region, pos),
            BlockPredicate::True => true,
            // No entities exist in a `WorldGenRegion`.
            BlockPredicate::Unobstructed => true,
            BlockPredicate::HeightRange(min, max) => {
                let ctx = &env.gen_ctx;
                pos.y >= min.resolve(ctx) && pos.y <= max.resolve(ctx)
            }
            BlockPredicate::VolumeMatch(min, max, m) => {
                for ox in min.x..=max.x {
                    for oz in min.z..=max.z {
                        for oy in min.y..=max.y {
                            if !m.test(region, pos.offset(ox, oy, oz)) {
                                return false;
                            }
                        }
                    }
                }
                true
            }
        }
    }
}
