//! Java collection semantics that leak into worldgen results.
//!
//! Vanilla iterates `HashSet<BlockPos>`s while consuming randomness or mutating the world (tree
//! decorators, vegetation patches, leaf distance propagation), so the iteration order of
//! `java.util.HashMap` has to be reproduced: power-of-two tables, `h ^ (h >>> 16)` spreading, tail
//! insertion, order preserving splits on resize, and red-black tree bins.
//!
//! Tree bins do occur: in a table of 64 buckets `x`, `z` and `x + 1`, `z - 1` share a bucket
//! (31 * 31 % 64 == 1), so any patch with 9 positions on a diagonal gets one.

use crate::structure::geom::BlockPos;

/// `Object.hashCode()` of a key.
pub trait JavaHash {
    fn java_hash(&self) -> i32;
}

impl JavaHash for BlockPos {
    /// `Vec3i.hashCode`.
    #[inline]
    fn java_hash(&self) -> i32 {
        (self.y.wrapping_add(self.z.wrapping_mul(31)))
            .wrapping_mul(31)
            .wrapping_add(self.x)
    }
}

/// `HashMap.hash`.
#[inline]
fn spread(h: i32) -> u32 {
    let h = h as u32;
    h ^ (h >> 16)
}

/// `HashMap.TREEIFY_THRESHOLD`, `UNTREEIFY_THRESHOLD`, `MIN_TREEIFY_CAPACITY`.
const TREEIFY: usize = 8;
const UNTREEIFY: usize = 6;
const MIN_TREEIFY_CAPACITY: usize = 64;

#[derive(Clone)]
enum Bucket<T> {
    /// A chain in insertion order.
    List(Vec<(u32, T)>),
    Tree(Box<TreeBin<T>>),
}

impl<T: PartialEq + Copy> Bucket<T> {
    fn new() -> Self {
        Bucket::List(Vec::new())
    }

    fn find(&self, h: u32, value: &T) -> bool {
        match self {
            Bucket::List(l) => l.iter().any(|(bh, v)| *bh == h && v == value),
            Bucket::Tree(t) => t.find(h, value).is_some(),
        }
    }

    fn get(&self, i: usize) -> Option<(u32, T)> {
        match self {
            Bucket::List(l) => l.get(i).copied(),
            Bucket::Tree(t) => t.order.get(i).map(|&n| t.nodes[n].entry),
        }
    }

    /// The entries in iteration order.
    fn iter(&self) -> impl Iterator<Item = (u32, T)> + '_ {
        (0..).map_while(|i| self.get(i))
    }

    /// Removes an entry; `movable` is false for `Iterator.remove`.
    fn remove(&mut self, h: u32, value: &T, movable: bool) -> bool {
        match self {
            Bucket::List(l) => match l.iter().position(|(bh, v)| *bh == h && v == value) {
                Some(i) => {
                    l.remove(i);
                    true
                }
                None => false,
            },
            Bucket::Tree(t) => {
                let Some(n) = t.find(h, value) else { return false };
                if !t.remove(n, movable) {
                    *self = Bucket::List(self.iter().collect());
                }
                true
            }
        }
    }
}

type Link = Option<usize>;
const LEFT: usize = 0;
const RIGHT: usize = 1;

#[derive(Clone)]
struct Node<T> {
    entry: (u32, T),
    parent: Link,
    child: [Link; 2],
    red: bool,
}

/// `HashMap.TreeNode`s of one bucket: a red-black tree by hash, plus the `next` order iteration
/// follows, whose first element is kept the root of the tree.
#[derive(Clone)]
struct TreeBin<T> {
    nodes: Vec<Node<T>>,
    /// Node indices in `next` order (removed nodes stay behind in `nodes`).
    order: Vec<usize>,
    root: usize,
}

impl<T: PartialEq + Copy> TreeBin<T> {
    /// `TreeNode.treeify`.
    fn new(entries: impl IntoIterator<Item = (u32, T)>) -> Self {
        let mut t = TreeBin {
            nodes: Vec::new(),
            order: Vec::new(),
            root: 0,
        };
        for entry in entries {
            let x = t.push_node(entry);
            t.order.push(x);
            if x > 0 {
                let (parent, side) = t.leaf_for(entry.0);
                t.attach(x, parent, side);
            } else {
                t.nodes[0].red = false;
            }
        }
        t.move_root_to_front();
        t
    }

    fn push_node(&mut self, entry: (u32, T)) -> usize {
        self.nodes.push(Node {
            entry,
            parent: None,
            child: [None; 2],
            red: false,
        });
        self.nodes.len() - 1
    }

    fn side_of(&self, node: usize, h: u32) -> usize {
        // Hashes compare as signed ints. Equal ones are ordered by `identityHashCode` in Java, so
        // vanilla itself does not reproduce them.
        if (h as i32) > (self.nodes[node].entry.0 as i32) {
            RIGHT
        } else {
            LEFT
        }
    }

    fn leaf_for(&self, h: u32) -> (usize, usize) {
        let mut p = self.root;
        loop {
            let side = self.side_of(p, h);
            match self.nodes[p].child[side] {
                Some(next) => p = next,
                None => return (p, side),
            }
        }
    }

    fn attach(&mut self, x: usize, parent: usize, side: usize) {
        self.nodes[x].parent = Some(parent);
        self.nodes[parent].child[side] = Some(x);
        self.balance_insertion(x);
    }

    fn find(&self, h: u32, value: &T) -> Option<usize> {
        self.order
            .iter()
            .copied()
            .find(|&n| self.nodes[n].entry.0 == h && self.nodes[n].entry.1 == *value)
    }

    /// `putTreeVal` for a key that is not present: it follows its tree parent in iteration order.
    fn insert(&mut self, entry: (u32, T)) {
        let (parent, side) = self.leaf_for(entry.0);
        let x = self.push_node(entry);
        let at = self.position(parent);
        self.order.insert(at + 1, x);
        self.attach(x, parent, side);
        self.move_root_to_front();
    }

    fn position(&self, node: usize) -> usize {
        self.order
            .iter()
            .position(|&n| n == node)
            .expect("node of the bin")
    }

    fn move_root_to_front(&mut self) {
        let at = self.position(self.root);
        self.order[..=at].rotate_right(1);
    }

    fn is_red(&self, n: Link) -> bool {
        n.is_some_and(|n| self.nodes[n].red)
    }

    fn side_in(&self, parent: usize, node: usize) -> usize {
        if self.nodes[parent].child[LEFT] == Some(node) {
            LEFT
        } else {
            RIGHT
        }
    }

    /// Puts `new` where `old` hangs.
    fn replace_child(&mut self, old: usize, new: usize) {
        let parent = self.nodes[old].parent;
        self.nodes[new].parent = parent;
        match parent {
            None => self.root = new,
            Some(p) => {
                let side = self.side_in(p, old);
                self.nodes[p].child[side] = Some(new);
            }
        }
    }

    /// `rotateLeft` (`side` = left) or `rotateRight`: `p` goes down to `side`.
    fn rotate(&mut self, p: usize, side: usize) {
        let other = 1 - side;
        let Some(r) = self.nodes[p].child[other] else {
            return;
        };
        let inner = self.nodes[r].child[side];
        self.nodes[p].child[other] = inner;
        if let Some(i) = inner {
            self.nodes[i].parent = Some(p);
        }
        if self.nodes[p].parent.is_none() {
            self.nodes[r].red = false;
        }
        self.replace_child(p, r);
        self.nodes[r].child[side] = Some(p);
        self.nodes[p].parent = Some(r);
    }

    fn balance_insertion(&mut self, mut x: usize) {
        self.nodes[x].red = true;
        loop {
            let Some(mut xp) = self.nodes[x].parent else {
                self.nodes[x].red = false;
                self.root = x;
                return;
            };
            let Some(grand) = self.nodes[xp].parent.filter(|_| self.nodes[xp].red) else {
                return;
            };
            let side = self.side_in(grand, xp);
            let uncle = self.nodes[grand].child[1 - side];
            if let Some(u) = uncle.filter(|&u| self.nodes[u].red) {
                self.nodes[u].red = false;
                self.nodes[xp].red = false;
                self.nodes[grand].red = true;
                x = grand;
                continue;
            }
            if self.nodes[xp].child[1 - side] == Some(x) {
                x = xp;
                self.rotate(x, side);
                xp = self.nodes[x].parent.expect("rotated under its child");
            }
            self.nodes[xp].red = false;
            if let Some(grand) = self.nodes[xp].parent {
                self.nodes[grand].red = true;
                self.rotate(grand, 1 - side);
            }
        }
    }

    /// `removeTreeNode`; false when the bin became too small and has to be a list again.
    fn remove(&mut self, p: usize, movable: bool) -> bool {
        let at = self.position(p);
        self.order.remove(at);
        if self.order.is_empty() {
            return false;
        }
        let [left, right] = self.nodes[self.root].child;
        let too_small = right.is_none() || left.is_none_or(|l| self.nodes[l].child[LEFT].is_none());
        if movable && too_small {
            return false;
        }
        let [pl, pr] = self.nodes[p].child;
        if let (Some(pl), Some(pr)) = (pl, pr) {
            // Swap with the successor, which has no left child.
            let mut s = pr;
            while let Some(next) = self.nodes[s].child[LEFT] {
                s = next;
            }
            let red = self.nodes[s].red;
            self.nodes[s].red = self.nodes[p].red;
            self.nodes[p].red = red;
            let sr = self.nodes[s].child[RIGHT];
            let sp = self.nodes[s].parent;
            self.replace_child(p, s);
            if s == pr {
                self.nodes[p].parent = Some(s);
                self.nodes[s].child[RIGHT] = Some(p);
            } else {
                self.nodes[p].parent = sp;
                self.nodes[sp.expect("below p")].child[LEFT] = Some(p);
                self.nodes[s].child[RIGHT] = Some(pr);
                self.nodes[pr].parent = Some(s);
            }
            self.nodes[p].child = [None, sr];
            if let Some(sr) = sr {
                self.nodes[sr].parent = Some(p);
            }
            self.nodes[s].child[LEFT] = Some(pl);
            self.nodes[pl].parent = Some(s);
        }
        let [pl, pr] = self.nodes[p].child;
        let replacement = pl.or(pr);
        if let Some(r) = replacement {
            if self.nodes[p].parent.is_none() {
                self.nodes[r].red = false;
            }
            self.replace_child(p, r);
        }
        if !self.nodes[p].red {
            self.balance_deletion(replacement.unwrap_or(p));
        }
        if replacement.is_none()
            && let Some(pp) = self.nodes[p].parent.take()
        {
            let side = self.side_in(pp, p);
            self.nodes[pp].child[side] = None;
        }
        if movable {
            self.move_root_to_front();
        }
        true
    }

    fn balance_deletion(&mut self, mut x: usize) {
        while x != self.root {
            let xp = self.nodes[x].parent.expect("not the root");
            if self.nodes[x].red {
                self.nodes[x].red = false;
                return;
            }
            let side = self.side_in(xp, x);
            let other = 1 - side;
            if let Some(sibling) = self.nodes[xp].child[other].filter(|&s| self.nodes[s].red) {
                self.nodes[sibling].red = false;
                self.nodes[xp].red = true;
                self.rotate(xp, side);
            }
            let Some(mut sibling) = self.nodes[xp].child[other] else {
                x = xp;
                continue;
            };
            let near = self.nodes[sibling].child[side];
            if !self.is_red(near) && !self.is_red(self.nodes[sibling].child[other]) {
                self.nodes[sibling].red = true;
                x = xp;
                continue;
            }
            if !self.is_red(self.nodes[sibling].child[other]) {
                if let Some(near) = near {
                    self.nodes[near].red = false;
                }
                self.nodes[sibling].red = true;
                self.rotate(sibling, other);
                sibling = self.nodes[xp].child[other].expect("the near child moved up");
            }
            self.nodes[sibling].red = self.nodes[xp].red;
            if let Some(far) = self.nodes[sibling].child[other] {
                self.nodes[far].red = false;
            }
            self.nodes[xp].red = false;
            self.rotate(xp, side);
            return;
        }
    }
}

/// `java.util.HashSet` (backed by `HashMap` with default load factor 0.75).
#[derive(Clone)]
pub struct JavaHashSet<T> {
    table: Vec<Bucket<T>>,
    len: usize,
    threshold: usize,
}

impl<T: JavaHash + PartialEq + Copy> Default for JavaHashSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: JavaHash + PartialEq + Copy> JavaHashSet<T> {
    /// `new HashSet<>()`: the table is allocated on first insert with 16 buckets.
    pub fn new() -> Self {
        Self {
            table: Vec::new(),
            len: 0,
            threshold: 0,
        }
    }

    /// `new HashSet<>(initialCapacity)`.
    pub fn with_capacity(initial: usize) -> Self {
        let cap = initial.max(1).next_power_of_two();
        Self {
            table: Vec::new(),
            len: 0,
            threshold: cap,
        }
    }

    /// `new HashSet<>(collection)`.
    pub fn from_iter_java(items: impl IntoIterator<Item = T>, size: usize) -> Self {
        let mut set = Self::with_capacity(((size as f32 / 0.75) as usize + 1).max(16));
        for i in items {
            set.insert(i);
        }
        set
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    fn resize(&mut self) {
        let old_cap = self.table.len();
        let (new_cap, new_thr) = if old_cap > 0 {
            (old_cap * 2, (old_cap * 2) * 3 / 4)
        } else if self.threshold > 0 {
            // Initial capacity was stored in the threshold (`HashMap(int)`).
            (self.threshold, self.threshold * 3 / 4)
        } else {
            (16, 12)
        };
        let mut table = vec![Bucket::new(); new_cap];
        for (i, bucket) in std::mem::take(&mut self.table).into_iter().enumerate() {
            // Every bucket splits in two.
            let is_low = |h: u32| (h as usize) & (new_cap - 1) == i;
            let was_tree = matches!(bucket, Bucket::Tree(_));
            let (low, high): (Vec<_>, Vec<_>) = bucket.iter().partition(|(h, _)| is_low(*h));
            if low.is_empty() && high.is_empty() {
                continue;
            }
            let whole = low.is_empty() || high.is_empty();
            for (at, part) in [(i, low), (i + old_cap, high)] {
                if part.is_empty() {
                    continue;
                }
                table[at] = match &bucket {
                    // `TreeNode.split`: a bin that moves as a whole keeps its tree.
                    Bucket::Tree(_) if part.len() > UNTREEIFY && whole => bucket.clone(),
                    _ if was_tree && part.len() > UNTREEIFY => Bucket::Tree(Box::new(TreeBin::new(part))),
                    _ => Bucket::List(part),
                };
            }
        }
        self.table = table;
        self.threshold = new_thr;
    }

    /// `add`; returns false when already present.
    pub fn insert(&mut self, value: T) -> bool {
        if self.table.is_empty() {
            self.resize();
        }
        let h = spread(value.java_hash());
        let n = self.table.len();
        let bucket = &mut self.table[(h as usize) & (n - 1)];
        if bucket.find(h, &value) {
            return false;
        }
        match bucket {
            Bucket::Tree(t) => t.insert((h, value)),
            Bucket::List(l) => {
                l.push((h, value));
                if l.len() > TREEIFY {
                    if n < MIN_TREEIFY_CAPACITY {
                        // `treeifyBin` grows a small table instead.
                        self.resize();
                    } else {
                        *bucket = Bucket::Tree(Box::new(TreeBin::new(std::mem::take(l))));
                    }
                }
            }
        }
        self.len += 1;
        if self.len > self.threshold {
            self.resize();
        }
        true
    }

    pub fn contains(&self, value: &T) -> bool {
        if self.table.is_empty() {
            return false;
        }
        let h = spread(value.java_hash());
        self.table[(h as usize) & (self.table.len() - 1)].find(h, value)
    }

    pub fn remove(&mut self, value: &T) -> bool {
        if self.table.is_empty() {
            return false;
        }
        let h = spread(value.java_hash());
        let n = self.table.len();
        let removed = self.table[(h as usize) & (n - 1)].remove(h, value, true);
        self.len -= removed as usize;
        removed
    }

    /// `iterator().next()` followed by `iterator.remove()`.
    pub fn pop_first(&mut self) -> Option<T> {
        for bucket in &mut self.table {
            if let Some((h, value)) = bucket.get(0) {
                bucket.remove(h, &value, false);
                self.len -= 1;
                return Some(value);
            }
        }
        None
    }

    /// Iteration in `HashMap` order.
    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        self.table.iter().flat_map(|b| b.iter().map(|(_, v)| v))
    }

    pub fn to_vec(&self) -> Vec<T> {
        self.iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iteration_follows_java_hash_order() {
        // java: new HashSet<>(List.of(new BlockPos(0,0,0), new BlockPos(1,0,0), new BlockPos(0,1,0), new BlockPos(0,0,1)))
        // hashes: 0, 1, 31, 961 -> buckets (16): 0, 1, 15, 1 (961 & 15 = 1, after 1)
        let mut s = JavaHashSet::new();
        for p in [
            BlockPos::new(0, 0, 0),
            BlockPos::new(1, 0, 0),
            BlockPos::new(0, 1, 0),
            BlockPos::new(0, 0, 1),
        ] {
            s.insert(p);
        }
        let order: Vec<_> = s.iter().collect();
        assert_eq!(
            order,
            vec![
                BlockPos::new(0, 0, 0),
                BlockPos::new(1, 0, 0),
                BlockPos::new(0, 0, 1),
                BlockPos::new(0, 1, 0)
            ]
        );
    }
}
