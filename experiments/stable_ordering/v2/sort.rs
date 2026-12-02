// The Rust baselines of the v2 comparison, timed over REPETITIONS calls
// through a function pointer hidden by `black_box`, each consuming an input
// made before the timer starts and keeping its result, as driver.c times the
// compiled Villanelle kernel, with the same inputs. `std` is the stable
// `sort_by_key` of ../sort.rs; `same` is the algorithm of sort.rails written
// in Rust, function for function, with safe indexing. The results are read
// and dropped after the timer.
// Usage: sort OPERATION INPUT N REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

#[derive(Clone, Copy)]
struct Record {
    key: u32,
    identity: u32,
}

fn sort_std(mut values: Vec<Record>) -> Vec<Record> {
    values.sort_by_key(|record| record.key);
    values
}

fn ascending_end(values: &[Record], low: usize) -> usize {
    let mut end = low + 1;
    while end < values.len() && values[end].key >= values[end - 1].key {
        end += 1;
    }
    end
}

fn descending_end(values: &[Record], low: usize) -> usize {
    let mut end = low + 1;
    while end < values.len() && values[end].key < values[end - 1].key {
        end += 1;
    }
    end
}

fn reverse(values: &mut [Record], low: usize, high: usize) {
    let (mut i, mut j) = (low, high);
    while j - i > 1 {
        let first = values[i];
        values[i] = values[j - 1];
        values[j - 1] = first;
        i += 1;
        j -= 1;
    }
}

fn insert(values: &mut [Record], low: usize, sorted: usize, high: usize) {
    for p in sorted..high {
        let moving = values[p];
        let mut q = p;
        while q > low && values[q - 1].key > moving.key {
            values[q] = values[q - 1];
            q -= 1;
        }
        values[q] = moving;
    }
}

fn extend(values: &mut [Record], low: usize, end: usize) -> usize {
    if end - low >= 16 {
        return end;
    }
    let high = if values.len() - low > 16 {
        low + 16
    } else {
        values.len()
    };
    if high == end {
        return end;
    }
    insert(values, low, end, high);
    high
}

fn prepare(values: &mut [Record]) -> usize {
    let n = values.len();
    let (mut low, mut runs) = (0, 0);
    while n - low > 1 {
        let end = if values[low + 1].key < values[low].key {
            let descending = descending_end(values, low);
            reverse(values, low, descending);
            descending
        } else {
            ascending_end(values, low)
        };
        low = extend(values, low, end);
        runs += 1;
    }
    runs + (n - low)
}

fn copy_range(source: &[Record], target: &mut [Record], from: usize, to: usize, count: usize) {
    for done in 0..count {
        target[to + done] = source[from + done];
    }
}

fn merge(source: &[Record], target: &mut [Record], low: usize, middle: usize, high: usize) {
    let (mut i, mut j) = (low, middle);
    loop {
        if i == middle {
            copy_range(source, target, j, j, high - j);
            return;
        }
        if j == high {
            copy_range(source, target, i, i + (high - middle), middle - i);
            return;
        }
        if source[j].key < source[i].key {
            target[i + (j - middle)] = source[j];
            j += 1;
        } else {
            target[i + (j - middle)] = source[i];
            i += 1;
        }
    }
}

fn merge_pass(source: &[Record], target: &mut [Record]) -> usize {
    let n = source.len();
    let (mut low, mut runs) = (0, 0);
    loop {
        if low == n {
            return runs;
        }
        let middle = ascending_end(source, low);
        if middle == n {
            merge(source, target, low, middle, middle);
            return runs + 1;
        }
        let high = ascending_end(source, middle);
        merge(source, target, low, middle, high);
        low = high;
        runs += 1;
    }
}

fn sort_same(mut values: Vec<Record>) -> Vec<Record> {
    if prepare(&mut values) <= 1 {
        return values;
    }
    let mut from = values;
    let mut into = from.clone();
    loop {
        let runs = merge_pass(&from, &mut into);
        if runs <= 1 {
            return into;
        }
        std::mem::swap(&mut from, &mut into);
    }
}

fn input(pattern: &str, n: usize, state: &mut u64) -> Vec<Record> {
    (0..n)
        .map(|i| {
            let key = match pattern {
                "mixed" => (i * 37 + 11) % 31,
                "sorted" => i / 3,
                "reverse" => (n - 1 - i) / 3,
                "equal" => 1,
                "random" => {
                    *state = state
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    ((*state >> 33) % n as u64) as usize
                }
                _ => panic!("unknown input {pattern}"),
            };
            Record {
                key: key as u32,
                identity: i as u32,
            }
        })
        .collect()
}

// As `digest` in driver.c: FNV-1a over the keys and identities in order.
fn digest(values: &[Record]) -> u64 {
    values.iter().fold(14695981039346656037u64, |h, record| {
        let h = (h ^ u64::from(record.key)).wrapping_mul(1099511628211);
        (h ^ u64::from(record.identity)).wrapping_mul(1099511628211)
    })
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let sort_fn: fn(Vec<Record>) -> Vec<Record> = match args[0].as_str() {
        "std" => sort_std,
        "same" => sort_same,
        _ => panic!("OPERATION is std or same"),
    };
    let pattern = args[1].as_str();
    let n: usize = args[2].parse().unwrap();
    let repetitions: usize = args[3].parse().unwrap();
    assert!(repetitions > 0);

    let mut state = 1u64;
    let counted_input = input(pattern, n, &mut state);
    #[cfg(allocation_counts)]
    let (counted, calls, peak, bytes) =
        allocations::measure_requests(|| black_box(sort_fn)(black_box(counted_input)));
    #[cfg(not(allocation_counts))]
    let (counted, calls, peak, bytes) = (black_box(sort_fn)(black_box(counted_input)), 0, 0, 0);

    let mut state = 1u64;
    let mut inputs: Vec<Vec<Record>> = (0..repetitions)
        .map(|_| input(pattern, n, &mut state))
        .collect();
    let mut results: Vec<Vec<Record>> = Vec::with_capacity(repetitions);
    let start = Instant::now();
    for values in inputs.iter_mut() {
        let values = std::mem::take(values);
        results.push(black_box(sort_fn)(values));
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    drop(inputs);

    let sum = results
        .iter()
        .fold(0u64, |sum, result| sum.wrapping_add(digest(result)));
    let first = digest(&results[0]);
    assert_eq!(digest(&counted), first);
    println!(
        "{elapsed:.3},{calls},{peak},{bytes},{},{first},{sum}",
        results[0].len()
    );
}
