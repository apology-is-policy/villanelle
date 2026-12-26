use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;
use villanelle_v2::fuzz::{self, Policies};
#[test]
fn scan() {
    let next = AtomicU64::new(0);
    let all: Vec<(u8, u64)> = [2u8, 3, 4].iter().flat_map(|&s| (1..=130).map(move |n| (s, n))).collect();
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| loop {
                let at = next.fetch_add(1, Ordering::Relaxed) as usize;
                let Some(&(slice, seed)) = all.get(at) else { return };
                let options = fuzz::Options { slice, seconds: 60, policies: Policies::OfSlice, ..fuzz::Options::default() };
                let began = Instant::now();
                let r = fuzz::campaign(seed, 1, &options);
                let kinds: Vec<String> = r.findings.iter().map(|f| f.kind.to_string()).collect();
                let c = r.policies;
                println!("SCAN {slice} {seed} found {kinds:?} faults {} broken {} refused {} further {} accepted {} spawning {} limited {} others {} turns {} ms {}", c.host_faults, c.broken, c.refused, c.refused_broken, c.accepted, c.spawning, c.limited, c.accepted_among_others, c.turns, began.elapsed().as_millis());
            });
        }
    });
}
