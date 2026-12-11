//! Owned-record movement microbench. Compile with rustc --edition 2021 -C opt-level=3.
//! Rows own real heap strings. Counting and timing instantiate separate kernels.
use std::{
    hint::black_box,
    mem::{self, MaybeUninit},
    ptr,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

#[repr(C)]
struct Row {
    key: u8,
    id: String,
}
static DROPS: AtomicUsize = AtomicUsize::new(0);
impl Drop for Row {
    fn drop(&mut self) {
        DROPS.fetch_add(1, Relaxed);
    }
}
#[derive(Default)]
struct Count {
    comparisons: usize,
    writes: usize,
    peak: usize,
    fail: usize,
}
impl Count {
    #[inline(always)]
    fn less<const C: bool>(&mut self, a: &Row, b: &Row) -> bool {
        if C {
            self.comparisons += 1;
            if self.fail != 0 && self.comparisons == self.fail {
                panic!("comparison");
            }
        }
        a.key < b.key
    }
    #[inline(always)]
    fn write<const C: bool>(&mut self, count: usize) {
        if C {
            self.writes += count;
        }
    }
    fn observe<const C: bool>(&mut self, elements: usize) {
        if C {
            self.peak = self.peak.max(elements);
        }
    }
}
struct Group {
    left_before: usize,
    choices: u64,
    visited: u64,
}
struct Scratch {
    rows: Vec<MaybeUninit<Row>>,
    groups: Vec<Group>,
}
fn scratch(n: usize, k: Kernel) -> Scratch {
    let mut store = Scratch {
        rows: Vec::new(),
        groups: Vec::new(),
    };
    if matches!(k, Kernel::Guarded | Kernel::RotateBuffer) {
        store.rows = Vec::with_capacity(n / 2);
    }
    if k == Kernel::PlanSwap
        && n.div_ceil(64) <= (n / 2).saturating_mul(mem::size_of::<Row>()) / mem::size_of::<Group>()
    {
        store.groups = Vec::with_capacity(n.div_ceil(64));
    }
    store
}

fn reverse<const C: bool>(v: &mut [Row], s: &mut Count) {
    for lo in 0..v.len() / 2 {
        v.swap(lo, v.len() - 1 - lo);
        s.write::<C>(2);
    }
}
fn extend<const C: bool>(v: &mut [Row], p: usize, binary: bool, use_rotation: bool, s: &mut Count) {
    let pos = if binary {
        let (mut lo, mut hi) = (0, p);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            if s.less::<C>(&v[p], &v[mid]) {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        lo
    } else {
        let mut q = p;
        while q > 0 && s.less::<C>(&v[p], &v[q - 1]) {
            q -= 1;
        }
        q
    };
    if pos == p {
        return;
    }
    if use_rotation {
        v[pos..=p].rotate_right(1);
        s.write::<C>(p - pos + 1);
    } else {
        for i in (pos + 1..=p).rev() {
            v.swap(i - 1, i);
            s.write::<C>(2);
        }
    }
}

// On unwind, [gap,gap+count) is the ONLY uninitialized part of the input.
// Exactly count live objects occupy [buf,buf+count) in separately reserved storage.
// Copy only those owners back; the discarded bits in the raw scratch have no destructor.
struct Gap {
    buf: *mut Row,
    gap: *mut Row,
    count: usize,
}
impl Drop for Gap {
    fn drop(&mut self) {
        unsafe {
            ptr::copy_nonoverlapping(self.buf, self.gap, self.count);
        }
    }
}
fn guarded<const C: bool>(v: &mut [Row], mid: usize, work: &mut Scratch, s: &mut Count) {
    let n = v.len();
    let k = mid.min(n - mid);
    if k == 0 {
        return;
    }
    assert!(work.rows.capacity() >= k);
    s.observe::<C>(k * mem::size_of::<Row>());
    let base = v.as_mut_ptr();
    let buf = work.rows.as_mut_ptr().cast::<Row>();
    unsafe {
        if mid <= n - mid {
            ptr::copy_nonoverlapping(base, buf, mid);
            s.write::<C>(mid);
            let mut gap = Gap {
                buf,
                gap: base,
                count: mid,
            };
            let mut right = mid;
            while gap.count > 0 && right < n {
                let take_right = s.less::<C>(&*base.add(right), &*gap.buf);
                if take_right {
                    ptr::copy_nonoverlapping(base.add(right), gap.gap, 1);
                    right += 1;
                } else {
                    ptr::copy_nonoverlapping(gap.buf, gap.gap, 1);
                    gap.buf = gap.buf.add(1);
                    gap.count -= 1;
                }
                gap.gap = gap.gap.add(1);
                s.write::<C>(1);
            }
            s.write::<C>(gap.count);
        } else {
            ptr::copy_nonoverlapping(base.add(mid), buf, k);
            s.write::<C>(k);
            let mut gap = Gap {
                buf,
                gap: base.add(mid),
                count: k,
            };
            let mut left = mid;
            while gap.count > 0 && left > 0 {
                let take_left = s.less::<C>(&*buf.add(gap.count - 1), &*base.add(left - 1));
                let dest = gap.gap.add(gap.count - 1);
                if take_left {
                    left -= 1;
                    ptr::copy_nonoverlapping(base.add(left), dest, 1);
                    gap.gap = gap.gap.sub(1);
                } else {
                    gap.count -= 1;
                    ptr::copy_nonoverlapping(buf.add(gap.count), dest, 1);
                }
                s.write::<C>(1);
            }
            s.write::<C>(gap.count);
        }
    }
}

// Independently usable checked range rotation. No comparator is called while the
// input contains a gap. All potentially failing checks precede the first copy.
fn rotate<const C: bool>(
    v: &mut [Row],
    at: usize,
    buffer: bool,
    work: &mut Scratch,
    s: &mut Count,
) {
    let n = v.len();
    let k = at.min(n - at);
    if k == 0 {
        return;
    }
    if !buffer {
        reverse::<C>(&mut v[..at], s);
        reverse::<C>(&mut v[at..], s);
        reverse::<C>(v, s);
        return;
    }
    assert!(work.rows.capacity() >= k);
    s.observe::<C>(k * mem::size_of::<Row>());
    let base = v.as_mut_ptr();
    let buf = work.rows.as_mut_ptr().cast::<Row>();
    unsafe {
        if at <= n - at {
            ptr::copy_nonoverlapping(base, buf, k);
            ptr::copy(base.add(at), base, n - at);
            ptr::copy_nonoverlapping(buf, base.add(n - at), k);
        } else {
            ptr::copy_nonoverlapping(base.add(at), buf, k);
            ptr::copy(base, base.add(k), at);
            ptr::copy_nonoverlapping(buf, base, k);
        }
    }
    s.write::<C>(n + k);
}
fn rotate_merge<const C: bool>(
    v: &mut [Row],
    mid: usize,
    buffer: bool,
    work: &mut Scratch,
    s: &mut Count,
) {
    let n = v.len();
    if mid == 0 || mid == n || !s.less::<C>(&v[mid], &v[mid - 1]) {
        return;
    }
    if n == 2 {
        v.swap(0, 1);
        s.write::<C>(2);
        return;
    }
    let (a, b) = if mid > n - mid {
        let a = mid / 2;
        let (mut lo, mut hi) = (mid, n);
        while lo < hi {
            let i = lo + (hi - lo) / 2;
            if s.less::<C>(&v[i], &v[a]) {
                lo = i + 1;
            } else {
                hi = i;
            }
        }
        (a, lo)
    } else {
        let b = mid + (n - mid) / 2;
        let (mut lo, mut hi) = (0, mid);
        while lo < hi {
            let i = lo + (hi - lo) / 2;
            if s.less::<C>(&v[b], &v[i]) {
                hi = i;
            } else {
                lo = i + 1;
            }
        }
        (lo, b)
    };
    rotate::<C>(&mut v[a..b], mid - a, buffer, work, s);
    let sep = a + (b - mid);
    let (left, right) = v.split_at_mut(sep);
    rotate_merge::<C>(left, a, buffer, work, s);
    rotate_merge::<C>(right, b - sep, buffer, work, s);
}

// Each group describes 64 destinations. A set bit consumes the next left item.
// Compute every comparison before moving an owner, then follow permutation cycles.
fn plan_merge<const C: bool>(v: &mut [Row], mid: usize, work: &mut Scratch, s: &mut Count) {
    let n = v.len();
    if mid == 0 || mid == n || !s.less::<C>(&v[mid], &v[mid - 1]) {
        return;
    }
    let blocks = n.div_ceil(64);
    if blocks > work.groups.capacity() {
        rotate_merge::<C>(v, mid, false, work, s);
        return;
    }
    s.observe::<C>(blocks * mem::size_of::<Group>());
    work.groups.clear();
    let (mut left, mut right) = (0, mid);
    for start in (0..n).step_by(64) {
        let mut group = Group {
            left_before: left,
            choices: 0,
            visited: 0,
        };
        for dest in start..(start + 64).min(n) {
            let from_left = right == n || (left < mid && !s.less::<C>(&v[right], &v[left]));
            if from_left {
                group.choices |= 1u64 << (dest - start);
                left += 1;
            } else {
                right += 1;
            }
        }
        work.groups.push(group);
    }
    for start in 0..n {
        if work.groups[start / 64].visited & (1u64 << (start % 64)) != 0 {
            continue;
        }
        let mut dest = start;
        loop {
            let group = &mut work.groups[dest / 64];
            let bit = 1u64 << (dest % 64);
            let earlier_left =
                group.left_before + (group.choices & (bit - 1)).count_ones() as usize;
            let source = if group.choices & bit != 0 {
                earlier_left
            } else {
                mid + (dest - earlier_left)
            };
            group.visited |= bit;
            if source == start {
                break;
            }
            v.swap(dest, source);
            s.write::<C>(2);
            dest = source;
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
enum Kernel {
    Guarded,
    RotateBuffer,
    SwapMerge,
    PlanSwap,
    RustSort,
    ReverseSwap,
    RustReverse,
    LinearSwap,
    BinarySwap,
    LinearShift,
    BinaryShift,
}
impl Kernel {
    fn run<const C: bool>(self, v: &mut [Row], mid: usize, work: &mut Scratch, s: &mut Count) {
        use Kernel::*;
        match self {
            Guarded => {
                if mid > 0 && mid < v.len() && s.less::<C>(&v[mid], &v[mid - 1]) {
                    guarded::<C>(v, mid, work, s);
                }
            }
            RotateBuffer | SwapMerge => rotate_merge::<C>(v, mid, self == RotateBuffer, work, s),
            PlanSwap => plan_merge::<C>(v, mid, work, s),
            RustSort => v.sort_by(|x, y| {
                if C {
                    s.comparisons += 1;
                }
                x.key.cmp(&y.key)
            }),
            ReverseSwap => reverse::<C>(v, s),
            RustReverse => v.reverse(),
            LinearSwap | BinarySwap | LinearShift | BinaryShift => extend::<C>(
                v,
                v.len() - 1,
                matches!(self, BinarySwap | BinaryShift),
                matches!(self, LinearShift | BinaryShift),
                s,
            ),
        }
    }
}
#[derive(Clone, Copy, Debug)]
enum Pattern {
    Interleaved,
    Few,
    Disjoint,
    Ordered,
    Irregular,
}
fn keys(n: usize, mid: usize, p: Pattern, seed: u64) -> Vec<u8> {
    let mut random = seed | 1;
    let mut rnd = || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random >> 32) as u8
    };
    let mut keys = Vec::with_capacity(n);
    for (right, count) in [(false, mid), (true, n - mid)] {
        let mut part: Vec<_> = (0..count)
            .map(|i| match p {
                Pattern::Interleaved => (i * 125 / count.max(1) * 2 + usize::from(right)) as u8,
                Pattern::Few => rnd() % 8,
                Pattern::Irregular => rnd(),
                Pattern::Disjoint => {
                    if right {
                        rnd() % 100
                    } else {
                        150 + rnd() % 100
                    }
                }
                Pattern::Ordered => {
                    if right {
                        150 + rnd() % 100
                    } else {
                        rnd() % 100
                    }
                }
            })
            .collect();
        part.sort_unstable();
        keys.extend(part);
    }
    keys
}
fn owned(keys: &[u8]) -> Vec<Row> {
    keys.iter()
        .enumerate()
        .map(|(i, &key)| Row {
            key,
            id: i.to_string(),
        })
        .collect()
}
fn verify(v: &[Row], keys: &[u8], sorted: bool) {
    assert_eq!(v.len(), keys.len());
    let mut seen = vec![false; v.len()];
    let mut prev = None;
    for row in v {
        let id: usize = row.id.parse().unwrap();
        assert!(!seen[id]);
        seen[id] = true;
        assert_eq!(row.key, keys[id]);
        if sorted {
            if let Some((key, index)) = prev {
                assert!(key < row.key || (key == row.key && index < id));
            }
        }
        prev = Some((row.key, id));
    }
}
fn check_interrupts() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut total = 0;
    for &n in &[0, 1, 2, 3, 7, 18, 33] {
        for mid in 0..=n {
            for p in [Pattern::Interleaved, Pattern::Few, Pattern::Irregular] {
                let mut keys = keys(n, mid, p, 19);
                keys.splice(0..0, [201, 203]);
                keys.extend_from_slice(&[11, 7]);
                for k in [
                    Kernel::Guarded,
                    Kernel::RotateBuffer,
                    Kernel::SwapMerge,
                    Kernel::PlanSwap,
                ] {
                    let mut s = Count::default();
                    let mut w = scratch(n, k);
                    let initial = DROPS.load(Relaxed);
                    let mut rows = owned(&keys);
                    k.run::<true>(&mut rows[2..2 + n], mid, &mut w, &mut s);
                    verify(&rows, &keys, false);
                    let ids: Vec<usize> = rows[2..2 + n]
                        .iter()
                        .map(|r| r.id.parse().unwrap())
                        .collect();
                    for pair in ids.windows(2) {
                        assert!((keys[pair[0]], pair[0]) < (keys[pair[1]], pair[1]));
                    }
                    assert_eq!((rows[0].id.as_str(), rows[1].id.as_str()), ("0", "1"));
                    assert_eq!(rows[2 + n].id, (2 + n).to_string());
                    assert_eq!(rows[3 + n].id, (3 + n).to_string());
                    drop(rows);
                    assert_eq!(DROPS.load(Relaxed) - initial, keys.len());
                    for fault in 1..=s.comparisons {
                        let before = DROPS.load(Relaxed);
                        let mut rows = owned(&keys);
                        let mut c = Count {
                            fail: fault,
                            ..Default::default()
                        };
                        let ret = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            k.run::<true>(&mut rows[2..2 + n], mid, &mut w, &mut c)
                        }));
                        assert!(ret.is_err());
                        verify(&rows, &keys, false);
                        assert_eq!(rows[0].id, "0");
                        assert_eq!(rows[1].id, "1");
                        assert_eq!(rows[2 + n].id, (2 + n).to_string());
                        assert_eq!(rows[3 + n].id, (3 + n).to_string());
                        drop(rows);
                        assert_eq!(DROPS.load(Relaxed) - before, keys.len());
                        total += 1;
                    }
                }
            }
        }
    }
    std::panic::set_hook(hook);
    eprintln!("checked {total} injected comparator failures with ownership/identity/sentinels/drop counts");
}

fn measure(label: &str, keys: &[u8], mid: usize, kernels: &[Kernel], reverse_expected: bool) {
    let n = keys.len();
    let batches = (8192 / n).clamp(8, 128);
    let mut samples = vec![Vec::<u128>::new(); kernels.len()];
    let mut counts = Vec::new();
    for &k in kernels {
        let mut rows = owned(keys);
        let mut work = scratch(n, k);
        let mut count = Count::default();
        k.run::<true>(&mut rows, mid, &mut work, &mut count);
        verify(&rows, keys, !reverse_expected);
        if reverse_expected {
            assert!(rows
                .iter()
                .enumerate()
                .all(|(i, r)| r.id == (n - 1 - i).to_string()));
        }
        counts.push(count);
    }
    for trial in 0..13 {
        for j in 0..kernels.len() {
            let idx = (j + trial) % kernels.len();
            let k = kernels[idx];
            let mut inputs: Vec<_> = (0..batches).map(|_| owned(keys)).collect();
            let mut work = scratch(n, k);
            let mut s = Count::default();
            let start = Instant::now();
            for rows in &mut inputs {
                k.run::<false>(black_box(rows), black_box(mid), &mut work, &mut s);
            }
            let elapsed = start.elapsed().as_nanos();
            black_box(&inputs);
            for rows in &inputs {
                verify(rows, keys, !reverse_expected);
                if reverse_expected {
                    assert!(rows
                        .iter()
                        .enumerate()
                        .all(|(i, r)| r.id == (n - 1 - i).to_string()));
                }
            }
            if trial > 0 {
                samples[idx].push(elapsed / batches as u128);
            }
        }
    }
    for (i, k) in kernels.iter().enumerate() {
        let s = &counts[i];
        samples[i].sort_unstable();
        let t = &samples[i];
        let writes = if matches!(k, Kernel::RustSort | Kernel::RustReverse) {
            "NA".into()
        } else {
            (s.writes * mem::size_of::<Row>()).to_string()
        };
        let peak = if *k == Kernel::RustSort {
            "NA".into()
        } else {
            s.peak.to_string()
        };
        println!(
            "{label},{n},{mid},{k:?},{},{writes},{peak},{},{},{},{}",
            s.comparisons,
            t[2],
            (t[5] + t[6]) / 2,
            t[9],
            batches
        );
    }
}
fn main() {
    assert_eq!(mem::size_of::<Row>(), 32);
    check_interrupts();
    println!("pattern,n,mid,kernel,comparisons,logical_row_write_bytes,scratch_used_bytes,p25_ns,median_ns,p75_ns,batch");
    use Kernel::*;
    for n in [32, 128, 512, 2048, 8192] {
        for (split, mid) in [("left", n / 4), ("equal", n / 2), ("right", 3 * n / 4)] {
            for p in [
                Pattern::Interleaved,
                Pattern::Few,
                Pattern::Irregular,
                Pattern::Disjoint,
                Pattern::Ordered,
            ] {
                let keys = keys(n, mid, p, 0x3461);
                measure(
                    &format!("{split}-{p:?}"),
                    &keys,
                    mid,
                    &[Guarded, RotateBuffer, SwapMerge, PlanSwap, RustSort],
                    false,
                );
            }
        }
    }
    for n in [16, 32, 128] {
        let keys: Vec<u8> = (1..=n as u8).rev().collect();
        measure("reverse", &keys, n, &[ReverseSwap, RustReverse], true);
        for (s, key) in [("early", 0), ("middle", (n / 4) as u8), ("end", 255)] {
            let mut keys: Vec<_> = (0..n - 1).map(|i| (i / 2) as u8).collect();
            keys.push(key);
            measure(
                &format!("insert-{s}"),
                &keys,
                n - 1,
                &[LinearSwap, BinarySwap, LinearShift, BinaryShift],
                false,
            );
        }
    }
}
