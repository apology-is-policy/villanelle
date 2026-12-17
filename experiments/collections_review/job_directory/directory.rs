#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{collections::BTreeMap, hint::black_box, time::Instant};

const CHURN: usize = 16384;

// Match the Rails field order and retain all the accounting fields, even
// though only those in observe contribute to the sum in this workload.
#[repr(C)]
struct Job {
    id: u64,
    slot: usize,
    tube: usize,
    priority: u32,
    delay: u32,
    ttr: u32,
    reserves: u32,
    created: u64,
    deadline: u64,
    timeouts: u32,
    releases: u32,
    buries: u32,
    kicks: u32,
    data: Vec<u8>,
}
fn make(id: u64, slot: usize, priority: u32) -> Job {
    Job {
        id,
        slot,
        tube: 1,
        priority,
        delay: 2,
        ttr: 60,
        reserves: 0,
        created: id,
        deadline: id.wrapping_add(2),
        timeouts: 0,
        releases: 0,
        buries: 0,
        kicks: 0,
        data: vec![priority as u8, 0, 1, 2],
    }
}
fn observe(item: &Job, wanted: u64) -> u64 {
    assert_eq!(item.id, wanted);
    assert_eq!(item.data.len(), 4);
    item.id
        .wrapping_add(item.priority.into())
        .wrapping_add(item.data[0].into())
        .wrapping_add(item.slot as u64)
}

fn direct<T: AsRef<Job>>(pris: &[u32], steady: usize, probes: usize, wrap: fn(Job) -> T) -> u64 {
    let mut live = BTreeMap::new();
    let mut sum = 0u64;
    for (i, &priority) in pris.iter().enumerate() {
        let id = i as u64;
        if i < steady {
            assert!(live.insert(id, wrap(make(id, i, priority))).is_none());
            continue;
        }
        let old_id = (i - steady) as u64;
        let old = live.remove(&old_id).unwrap();
        sum = sum.wrapping_add(observe(old.as_ref(), old_id));
        assert!(live
            .insert(id, wrap(make(id, old.as_ref().slot, priority)))
            .is_none());
        for j in 0..probes {
            let target =
                id - ((priority as usize).wrapping_add(j.wrapping_mul(7919)) % steady) as u64;
            sum = sum.wrapping_add(observe(live[&target].as_ref(), target));
        }
    }
    sum
}

impl AsRef<Job> for Job {
    fn as_ref(&self) -> &Job {
        self
    }
}
fn inline_rows(pris: &[u32], steady: usize, probes: usize) -> u64 {
    direct(pris, steady, probes, std::convert::identity)
}
fn boxed_rows(pris: &[u32], steady: usize, probes: usize) -> u64 {
    direct(pris, steady, probes, Box::new)
}
fn indexed_rows(pris: &[u32], steady: usize, probes: usize) -> u64 {
    let mut live = BTreeMap::new();
    let mut rows = Vec::new();
    let mut sum = 0u64;
    for (i, &priority) in pris.iter().enumerate() {
        let id = i as u64;
        if i < steady {
            rows.push(make(id, i, priority));
            assert!(live.insert(id, i).is_none());
            continue;
        }
        let old_id = (i - steady) as u64;
        let slot = live.remove(&old_id).unwrap();
        sum = sum.wrapping_add(observe(&rows[slot], old_id));
        rows[slot] = make(id, slot, priority);
        assert!(live.insert(id, slot).is_none());
        for j in 0..probes {
            let target =
                id - ((priority as usize).wrapping_add(j.wrapping_mul(7919)) % steady) as u64;
            sum = sum.wrapping_add(observe(&rows[live[&target]], target));
        }
    }
    sum
}
#[cfg(allocation_counts)]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    allocations::measure_requests(f)
}

#[cfg(not(allocation_counts))]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let call: fn(&[u32], usize, usize) -> u64 = match args[0].as_str() {
        "inline" => inline_rows,
        "boxed" => boxed_rows,
        "indexed" => indexed_rows,
        _ => panic!("expected inline, boxed or indexed"),
    };
    let probes: usize = args[1].parse().unwrap();
    let steady: usize = args[2].parse().unwrap();
    let repetitions: usize = args[3].parse().unwrap();
    assert!(repetitions > 0);
    let mut state = 1729u64;
    let pris: Vec<u32> = (0..steady + CHURN)
        .map(|_| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 32) as u32
        })
        .collect();
    let (first, calls, peak, bytes) =
        counted(|| black_box(call)(black_box(&pris), black_box(steady), black_box(probes)));
    let mut total = 0u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        total = total.wrapping_add(black_box(call)(
            black_box(&pris),
            black_box(steady),
            black_box(probes),
        ));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},0,{first},{total}");
}
