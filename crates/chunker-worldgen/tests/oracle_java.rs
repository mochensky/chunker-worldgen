//! Java collections compared with the real ones.

mod common;

use chunker_data::McVersion;
use chunker_worldgen::java::JavaHashSet;
use chunker_worldgen::structure::geom::BlockPos;
use common::Oracle;

/// Iteration order of `HashSet<BlockPos>` through adds, removes and iterator removals, dense enough
/// for tree bins to appear, split and shrink.
#[test]
fn hash_set_order_matches_java() {
    let Some(mut oracle) = Oracle::start(McVersion::V26_4) else {
        return;
    };
    let mut state = 0x2545F4914F6CDD1Du64;
    let mut next = |bound: i32| -> i32 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        ((state >> 33) % bound as u64) as i32
    };
    let mut queries = Vec::new();
    let mut expected = Vec::new();
    for case in 0..600 {
        let mut set = JavaHashSet::new();
        let mut query = String::from("hashset");
        // Boxes under 31 wide: positions with equal hashes have no defined order in Java.
        let (size_x, size_y, size_z) = (4 + next(26), 1 + next(4), 4 + next(26));
        let (x0, y0, z0) = (next(4000) - 2000, next(300) - 64, next(4000) - 2000);
        let removals = [0, 10, 35][case % 3];
        for _ in 0..20 + next(500) {
            let p = BlockPos::new(x0 + next(size_x), y0 + next(size_y), z0 + next(size_z));
            let roll = next(100);
            if roll < removals / 2 {
                set.pop_first();
                query.push_str(" p");
            } else if roll < removals {
                set.remove(&p);
                query.push_str(&format!(" -{},{},{}", p.x, p.y, p.z));
            } else {
                set.insert(p);
                query.push_str(&format!(" +{},{},{}", p.x, p.y, p.z));
            }
        }
        let order: Vec<String> = set.iter().map(|p| format!(" {},{},{}", p.x, p.y, p.z)).collect();
        assert_eq!(order.len(), set.len());
        queries.push(query);
        expected.push(format!("ok{}", order.concat()));
    }
    for (i, (answer, ours)) in oracle.query_batch(&queries).iter().zip(&expected).enumerate() {
        assert_eq!(answer, ours, "case {i}");
    }
}
