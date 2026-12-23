//! Benchmark of a whole pre-generation job, region files included.
//!
//! ```text
//! cargo run --release --example bench_world -- <world> <center x> <center z> [radius] [threads] [terrain]
//! ```
//!
//! `<world>` is a world or server folder without chunks in the area: use a fresh copy for every run.
//! `terrain` leaves out the `features` step. The time covers the job, not opening the world.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use chunker_worldgen::job::{JobSpec, Shape};
use chunker_worldgen::{World, WorldOptions};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize, default: Option<i32>| -> Result<i32> {
        match args.get(i) {
            Some(a) => a.parse().with_context(|| format!("not a number: {a}")),
            None => default.context("usage: bench_world <world> <x> <z> [radius] [threads] [terrain]"),
        }
    };
    let (center_x, center_z) = (number(1, None)?, number(2, None)?);
    let world = World::open(WorldOptions {
        path: PathBuf::from(&args[0]),
        cache_dir: PathBuf::from("target/server-jars"),
        allow_download: true,
        ..Default::default()
    })?;
    let spec = JobSpec {
        dimension: "minecraft:overworld".into(),
        center_x,
        center_z,
        radius: number(3, Some(512))?,
        radius_z: None,
        shape: Shape::Square,
        skip_existing: true,
        threads: number(4, Some(0))? as usize,
        decorate: args.get(5).is_none_or(|a| a != "terrain"),
    };
    world.dimension(&chunker_data::Identifier::vanilla("overworld"))?;
    let start = Instant::now();
    let job = world.start(spec)?;
    world.wait();
    let seconds = start.elapsed().as_secs_f64();
    let result = job.snapshot();
    ensure!(result.error.is_none(), "{}", result.error.unwrap_or_default());
    ensure!(
        result.skipped_chunks == 0,
        "the area already has {} chunks",
        result.skipped_chunks
    );
    println!(
        "{} chunks in {seconds:.2} s = {:.0} chunks/s",
        result.generated_chunks,
        result.generated_chunks as f64 / seconds
    );
    Ok(())
}
