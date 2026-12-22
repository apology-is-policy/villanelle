// The map of compiled Villanelle in Rust, for the baselines `tree` of maps.rs
// and maps_u32.rs: the algorithm and the representation of
// v2/src/codegen/map_tree.ll (oracle sections 16.45 to 16.47), so that the
// criterion of phase 4 can be measured for it. It has the operations of the
// four workloads: insert, get, entry_at and pop_first.
//
// A map of one leaf is a sorted array, searched by halves. Past 64 entries it
// is a counted B+tree: leaves of 16 to 64 entries, each in storage for 64,
// under nodes of 8 to 32 children, a node one block that holds its separators
// and its children's counts in place, searched from the first key on. The
// first leaf gives its entries up from the front without moving the rest; the
// root holds the leaf that entry_at reached last.
use std::{cell::Cell, cmp::Ordering, mem::MaybeUninit, ptr};

const LEAF_MAX: usize = 64;
const LEAF_MIN: usize = 16;
const INNER_MAX: usize = 32;
const INNER_MIN: usize = 8;

pub trait Key: Ord + Clone {
    type Probe: ?Sized;
    fn order(&self, probe: &Self::Probe) -> Ordering;
    fn probe(&self) -> &Self::Probe;
}

impl Key for String {
    type Probe = str;
    fn order(&self, probe: &str) -> Ordering {
        self.as_str().cmp(probe)
    }
    fn probe(&self) -> &str {
        self
    }
}

impl Key for u32 {
    type Probe = u32;
    fn order(&self, probe: &u32) -> Ordering {
        self.cmp(probe)
    }
    fn probe(&self) -> &u32 {
        self
    }
}

type Entry<K> = (K, u32);

// The entries of a leaf: those of `items` from `start` on. The ones before it
// were moved out.
struct Leaf<K> {
    items: Vec<MaybeUninit<Entry<K>>>,
    start: usize,
}

impl<K: Key> Leaf<K> {
    fn new() -> Self {
        Leaf {
            items: Vec::new(),
            start: 0,
        }
    }
    fn full_size() -> Self {
        Leaf {
            items: Vec::with_capacity(LEAF_MAX),
            start: 0,
        }
    }
    fn len(&self) -> usize {
        self.items.len() - self.start
    }
    fn live(&self) -> &[Entry<K>] {
        // SAFETY: start is at most the length, and the entries from it on are
        // initialized.
        unsafe {
            let first = self.items.as_ptr().add(self.start).cast::<Entry<K>>();
            std::slice::from_raw_parts(first, self.len())
        }
    }
    // Moves the entries to the front of the storage.
    fn front(&mut self) {
        if self.start > 0 {
            self.items.drain(..self.start);
            self.start = 0;
        }
    }
    fn put(&mut self, at: usize, key: K, value: u32) {
        self.front();
        self.items.insert(at, MaybeUninit::new((key, value)));
    }
    fn find(&self, probe: &K::Probe) -> Result<usize, usize> {
        let live = self.live();
        for (i, entry) in live.iter().enumerate() {
            match entry.0.order(probe) {
                Ordering::Less => {}
                Ordering::Equal => return Ok(i),
                Ordering::Greater => return Err(i),
            }
        }
        Err(live.len())
    }
    fn replace(&mut self, at: usize, value: u32) -> u32 {
        // SAFETY: the entry is one of the live ones.
        let entry = unsafe { self.items[self.start + at].assume_init_mut() };
        std::mem::replace(&mut entry.1, value)
    }
    // Moves the last `n` entries to the front of a new leaf.
    fn split_off(&mut self, at: usize) -> Leaf<K> {
        self.front();
        let mut right = Leaf::full_size();
        right.items.extend(self.items.drain(at..));
        right
    }
    fn pop_first(&mut self) -> Option<Entry<K>> {
        let first = self.items.get(self.start)?;
        // SAFETY: the entry is live, and is not after start moves past it.
        let entry = unsafe { first.assume_init_read() };
        self.start += 1;
        Some(entry)
    }
}

impl<K> Drop for Leaf<K> {
    fn drop(&mut self) {
        for item in &mut self.items[self.start..] {
            // SAFETY: the entries from start on are initialized.
            unsafe { item.assume_init_drop() }
        }
    }
}

enum Child<K> {
    Leaf(Leaf<K>),
    Node(Box<Node<K>>),
}

// The data of the leaf that entry_at reached last, the position of its first
// entry and its number of entries; 0 for none. Only a root's is ever set.
type Finger<K> = Cell<(*const Entry<K>, usize, usize)>;

struct Node<K> {
    finger: Finger<K>,
    // The first `n` children and counts and the first `n - 1` separators are
    // initialized: separator j - 1 is no more than any key under child j and
    // more than any key under child j - 1.
    n: usize,
    separators: [MaybeUninit<K>; INNER_MAX],
    children: [MaybeUninit<Child<K>>; INNER_MAX + 1],
    counts: [usize; INNER_MAX + 1],
}

impl<K> Drop for Node<K> {
    fn drop(&mut self) {
        for child in &mut self.children[..self.n] {
            // SAFETY: the first n children are initialized.
            unsafe { child.assume_init_drop() }
        }
        for separator in &mut self.separators[..self.n.saturating_sub(1)] {
            // SAFETY: so are the first n - 1 separators.
            unsafe { separator.assume_init_drop() }
        }
    }
}

// Puts `item` at `at` of the first `len` items of `row`, which has room.
fn open<T: Copy>(row: &mut [T], len: usize, at: usize, item: T) {
    row.copy_within(at..len, at + 1);
    row[at] = item;
}

// The same for items that own what they hold; the last one is given up.
fn open_owned<T>(row: &mut [MaybeUninit<T>], len: usize, at: usize, item: T) {
    row[at..=len].rotate_right(1);
    row[at] = MaybeUninit::new(item);
}

// Moves `n` items out of `from` into `to`. SAFETY: the items are not used
// again where they were, and those of `to` were not initialized.
unsafe fn carry<T>(from: &[MaybeUninit<T>], to: &mut [MaybeUninit<T>]) {
    debug_assert_eq!(from.len(), to.len());
    unsafe { ptr::copy_nonoverlapping(from.as_ptr(), to.as_mut_ptr(), from.len()) }
}

type Split<K> = (K, Child<K>, usize);

impl<K: Key> Node<K> {
    fn empty() -> Box<Self> {
        Box::new(Node {
            finger: Cell::new((ptr::null(), 0, 0)),
            n: 0,
            separators: [const { MaybeUninit::uninit() }; INNER_MAX],
            children: [const { MaybeUninit::uninit() }; INNER_MAX + 1],
            counts: [0; INNER_MAX + 1],
        })
    }
    fn child(&self, at: usize) -> &Child<K> {
        debug_assert!(at < self.n);
        // SAFETY: the first n children are initialized.
        unsafe { self.children[at].assume_init_ref() }
    }
    fn child_mut(&mut self, at: usize) -> &mut Child<K> {
        debug_assert!(at < self.n);
        // SAFETY: as in `child`.
        unsafe { self.children[at].assume_init_mut() }
    }
    fn separators(&self) -> &[K] {
        // SAFETY: the first n - 1 separators are initialized.
        unsafe { std::slice::from_raw_parts(self.separators.as_ptr().cast(), self.n - 1) }
    }
    // The child under which the key is.
    fn under(&self, probe: &K::Probe) -> usize {
        let separators = self.separators();
        separators
            .iter()
            .position(|separator| separator.order(probe) == Ordering::Greater)
            .unwrap_or(separators.len())
    }
    fn insert(&mut self, key: K, value: u32) -> (Option<u32>, Option<Split<K>>) {
        let at = self.under(key.probe());
        let (old, split) = match self.child_mut(at) {
            Child::Leaf(leaf) => insert_in_leaf(leaf, key, value),
            Child::Node(node) => node.insert(key, value),
        };
        if old.is_none() {
            self.counts[at] += 1;
        }
        let Some((separator, right, count)) = split else {
            return (old, None);
        };
        self.counts[at] -= count;
        open_owned(&mut self.separators, self.n - 1, at, separator);
        open_owned(&mut self.children, self.n, at + 1, right);
        open(&mut self.counts, self.n, at + 1, count);
        self.n += 1;
        (old, (self.n > INNER_MAX).then(|| self.split()))
    }
    // A node of one child too many keeps the first half of them.
    fn split(&mut self) -> Split<K> {
        let (n, middle) = (self.n, self.n / 2);
        let mut right = Node::empty();
        // SAFETY: the node gives up the children from the middle on and the
        // separators from the one before the middle on.
        let up = unsafe {
            carry(&self.children[middle..n], &mut right.children[..n - middle]);
            carry(
                &self.separators[middle..n - 1],
                &mut right.separators[..n - 1 - middle],
            );
            self.separators[middle - 1].assume_init_read()
        };
        right.counts[..n - middle].copy_from_slice(&self.counts[middle..n]);
        right.n = n - middle;
        self.n = middle;
        let count = right.counts[..right.n].iter().sum();
        (up, Child::Node(right), count)
    }
    fn pop_first(&mut self) -> Option<Entry<K>> {
        let (entry, short) = match self.child_mut(0) {
            Child::Leaf(leaf) => (leaf.pop_first()?, leaf.len() < LEAF_MIN),
            Child::Node(node) => (node.pop_first()?, node.n < INNER_MIN),
        };
        self.counts[0] -= 1;
        if short {
            self.mend_first();
        }
        Some(entry)
    }
    // The first child is short: it merges with the second where both fit in
    // one, and shares with it otherwise.
    fn mend_first(&mut self) {
        // SAFETY: a node has two children at least, and one separator.
        let [first, second] = &mut self.children[..2] else {
            unreachable!()
        };
        let (first, second) = unsafe { (first.assume_init_mut(), second.assume_init_mut()) };
        let separator = unsafe { self.separators[0].assume_init_mut() };
        let merged = match (first, second) {
            (Child::Leaf(a), Child::Leaf(b)) => {
                a.front();
                let (la, lb) = (a.len(), b.len());
                if la + lb <= LEAF_MAX {
                    a.items.extend(b.items.drain(b.start..));
                    b.items.clear();
                    b.start = 0;
                    true
                } else {
                    let more = (la + lb) / 2 - la;
                    // SAFETY: the entries move, and start passes them.
                    a.items.extend(
                        b.items[b.start..b.start + more]
                            .iter()
                            .map(|entry| unsafe { MaybeUninit::new(entry.assume_init_read()) }),
                    );
                    b.start += more;
                    self.counts[0] += more;
                    self.counts[1] -= more;
                    *separator = b.live()[0].0.clone();
                    false
                }
            }
            (Child::Node(a), Child::Node(b)) => {
                let all = a.n + b.n;
                let more = if all <= INNER_MAX { b.n } else { all / 2 - a.n };
                let (an, left) = (a.n, b.n - more);
                // SAFETY: b gives up its first `more` children, and the
                // separators before and after them go between the children of
                // a and up; what is left of b moves to its front.
                unsafe {
                    carry(&b.children[..more], &mut a.children[an..an + more]);
                    carry(
                        &b.separators[..more - 1],
                        &mut a.separators[an..an + more - 1],
                    );
                    let up = ptr::from_mut(separator);
                    a.separators[an - 1] = MaybeUninit::new(up.read());
                    if left > 0 {
                        up.write(b.separators[more - 1].assume_init_read());
                        let children = b.children.as_mut_ptr();
                        ptr::copy(children.add(more), children, left);
                        let separators = b.separators.as_mut_ptr();
                        ptr::copy(separators.add(more), separators, left - 1);
                    }
                }
                a.counts[an..an + more].copy_from_slice(&b.counts[..more]);
                let moved: usize = b.counts[..more].iter().sum();
                b.counts.copy_within(more..more + left, 0);
                (a.n, b.n) = (an + more, left);
                if left > 0 {
                    self.counts[0] += moved;
                    self.counts[1] -= moved;
                } else {
                    // The separator went into a: take its place out as it is.
                    self.close_second(false);
                    return;
                }
                false
            }
            _ => unreachable!("siblings are at one depth"),
        };
        if merged {
            self.close_second(true);
        }
    }
    // The second child is empty: it and the first separator leave the node.
    fn close_second(&mut self, owns_separator: bool) {
        self.counts[0] += self.counts[1];
        // SAFETY: both are initialized; the rest move over them.
        unsafe {
            self.children[1].assume_init_drop();
            if owns_separator {
                self.separators[0].assume_init_drop();
            }
            let children = self.children.as_mut_ptr();
            ptr::copy(children.add(2), children.add(1), self.n - 2);
            let separators = self.separators.as_mut_ptr();
            ptr::copy(separators.add(1), separators, self.n - 2);
        }
        self.counts.copy_within(2..self.n, 1);
        self.n -= 1;
    }
    // The leaf that holds position `at`, and the position of its first entry.
    fn seek(&self, at: usize) -> (&Leaf<K>, usize) {
        let (mut node, mut left) = (self, at);
        loop {
            let mut i = 0;
            while left >= node.counts[i] {
                left -= node.counts[i];
                i += 1;
            }
            match node.child(i) {
                Child::Leaf(leaf) => return (leaf, at - left),
                Child::Node(under) => node = under,
            }
        }
    }
    fn entry_at(&self, at: usize) -> &Entry<K> {
        let (data, first, n) = self.finger.get();
        if at.wrapping_sub(first) < n {
            // SAFETY: the finger is a leaf of this tree, and every change of
            // the map forgets it.
            return unsafe { &*data.add(at - first) };
        }
        let (leaf, first) = self.seek(at);
        let live = leaf.live();
        self.finger.set((live.as_ptr(), first, live.len()));
        &live[at - first]
    }
}

fn insert_in_leaf<K: Key>(
    leaf: &mut Leaf<K>,
    key: K,
    value: u32,
) -> (Option<u32>, Option<Split<K>>) {
    match leaf.find(key.probe()) {
        Ok(at) => (Some(leaf.replace(at, value)), None),
        Err(at) if leaf.len() < LEAF_MAX => {
            leaf.put(at, key, value);
            (None, None)
        }
        Err(at) => (None, Some(split_leaf(leaf, at, key, value))),
    }
}

// Splits a full leaf and puts the key at `at` of the whole.
fn split_leaf<K: Key>(leaf: &mut Leaf<K>, at: usize, key: K, value: u32) -> Split<K> {
    const HALF: usize = LEAF_MAX / 2;
    let mut right = leaf.split_off(HALF);
    if at <= HALF {
        leaf.put(at, key, value);
    } else {
        right.put(at - HALF, key, value);
    }
    let (separator, count) = (right.live()[0].0.clone(), right.len());
    (separator, Child::Leaf(right), count)
}

pub struct Tree<K> {
    root: Child<K>,
    len: usize,
}

impl<K: Key> Default for Tree<K> {
    fn default() -> Self {
        Tree {
            root: Child::Leaf(Leaf::new()),
            len: 0,
        }
    }
}

impl<K: Key> Tree<K> {
    pub fn len(&self) -> usize {
        self.len
    }
    pub fn insert(&mut self, key: K, value: u32) -> Option<u32> {
        let (old, split) = match &mut self.root {
            Child::Leaf(leaf) => {
                match leaf
                    .live()
                    .binary_search_by(|entry| entry.0.order(key.probe()))
                {
                    Ok(at) => return Some(leaf.replace(at, value)),
                    Err(at) if leaf.len() < LEAF_MAX => {
                        leaf.put(at, key, value);
                        (None, None)
                    }
                    Err(at) => (None, Some(split_leaf(leaf, at, key, value))),
                }
            }
            Child::Node(node) => {
                node.finger.set((ptr::null(), 0, 0));
                node.insert(key, value)
            }
        };
        if old.is_none() {
            self.len += 1;
        }
        if let Some((separator, right, count)) = split {
            let mut root = Node::empty();
            let left = std::mem::replace(&mut self.root, Child::Leaf(Leaf::new()));
            root.children[0] = MaybeUninit::new(left);
            root.children[1] = MaybeUninit::new(right);
            root.separators[0] = MaybeUninit::new(separator);
            root.counts[..2].copy_from_slice(&[self.len - count, count]);
            root.n = 2;
            self.root = Child::Node(root);
        }
        old
    }
    pub fn get(&self, probe: &K::Probe) -> Option<u32> {
        let mut node = match &self.root {
            Child::Leaf(leaf) => {
                let live = leaf.live();
                let at = live.binary_search_by(|entry| entry.0.order(probe)).ok()?;
                return Some(live[at].1);
            }
            Child::Node(node) => node,
        };
        loop {
            match node.child(node.under(probe)) {
                Child::Leaf(leaf) => return leaf.find(probe).ok().map(|at| leaf.live()[at].1),
                Child::Node(under) => node = under,
            }
        }
    }
    pub fn entry_at(&self, at: usize) -> Option<&Entry<K>> {
        if at >= self.len {
            return None;
        }
        Some(match &self.root {
            Child::Leaf(leaf) => &leaf.live()[at],
            Child::Node(node) => node.entry_at(at),
        })
    }
    pub fn pop_first(&mut self) -> Option<Entry<K>> {
        let entry = match &mut self.root {
            Child::Leaf(leaf) => leaf.pop_first()?,
            Child::Node(node) => {
                node.finger.set((ptr::null(), 0, 0));
                let entry = node.pop_first()?;
                if node.n == 1 {
                    // SAFETY: the one child left; the node then has none.
                    let only = unsafe { node.children[0].assume_init_read() };
                    node.n = 0;
                    self.root = only;
                }
                entry
            }
        };
        self.len -= 1;
        Some(entry)
    }
}
