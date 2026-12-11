//! Compare random access to the same scalar from pre-existing byte or scalar positions.
use std::hint::black_box;
use std::time::Instant;

const STRIDE: usize = 64;
const TRIALS: usize = 11;
const QUERIES: usize = 2048;

fn corpus(pattern: &str, count: usize) -> String {
    pattern.chars().cycle().take(count).collect()
}

fn offsets(text: &str, count: usize, stride: usize) -> Vec<usize> {
    let mut result = Vec::with_capacity(count.div_ceil(stride) + 1);
    result.extend(text.char_indices().step_by(stride).map(|(byte, _)| byte));
    result.push(text.len());
    result
}

fn scan_one(text: &str, rank: usize) -> Option<&str> {
    let (begin, scalar) = text.char_indices().nth(rank)?;
    text.get(begin..begin + scalar.len_utf8())
}

fn fingerprint(slice: &str) -> u64 {
    slice.bytes().fold(0, |sum, b| sum * 257 + u64::from(b))
}

fn run(name: &str, pattern: &str, count: usize) {
    let text = corpus(pattern, count);
    let dense = offsets(&text, count, 1);
    let sparse = offsets(&text, count, STRIDE);
    let mut state = 0x134e_2caa_67b0_35d5_u64;
    let queries: Vec<_> = (0..QUERIES)
        .map(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let rank = ((state >> 24) as usize) % count;
            (rank, dense[rank], dense[rank + 1])
        })
        .collect();
    let answer: u64 = queries
        .iter()
        .map(|&(rank, _, _)| fingerprint(scan_one(&text, rank).unwrap()))
        .sum();
    for byte in 0..=text.len() {
        assert_eq!(
            text.get(byte..byte).is_some(),
            dense.binary_search(&byte).is_ok()
        );
    }
    assert!(text.get(text.len() + 1..).is_none());
    println!(
        "# {name} scalars={count} utf8_bytes={} dense_bytes={} sparse_bytes={} checksum={answer}",
        text.len(),
        dense.capacity() * size_of::<usize>(),
        sparse.capacity() * size_of::<usize>()
    );
    let methods = [
        "known_bytes",
        "scalar_scan",
        "scalar_sparse64",
        "scalar_dense",
    ];
    for trial in 0..=TRIALS {
        for j in 0..methods.len() {
            let method = (j + trial) % methods.len();
            let start = Instant::now();
            let checksum: u64 = match method {
                0 => black_box(&queries)
                    .iter()
                    .map(|&(_, begin, end)| {
                        fingerprint(black_box(text.as_str()).get(begin..end).unwrap())
                    })
                    .sum(),
                1 => black_box(&queries)
                    .iter()
                    .map(|&(rank, _, _)| fingerprint(scan_one(black_box(&text), rank).unwrap()))
                    .sum(),
                2 => black_box(&queries)
                    .iter()
                    .map(|&(rank, _, _)| {
                        let anchor = sparse[rank / STRIDE];
                        fingerprint(
                            scan_one(&black_box(text.as_str())[anchor..], rank % STRIDE).unwrap(),
                        )
                    })
                    .sum(),
                _ => black_box(&queries)
                    .iter()
                    .map(|&(rank, _, _)| {
                        fingerprint(
                            black_box(text.as_str())
                                .get(dense[rank]..dense[rank + 1])
                                .unwrap(),
                        )
                    })
                    .sum(),
            };
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(black_box(checksum), answer);
            if trial != 0 {
                println!(
                    "{name},{count},{},{trial},{QUERIES},{elapsed}",
                    methods[method]
                );
            }
        }
        for (strategy, stride) in [("build_dense", 1), ("build_sparse64", STRIDE)] {
            let start = Instant::now();
            let table = offsets(black_box(&text), count, stride);
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(table, if stride == 1 { &dense } else { &sparse }.as_slice());
            if trial != 0 {
                println!("{name},{count},{strategy},{trial},1,{elapsed}");
            }
        }
        let start = Instant::now();
        let sum: u64 = black_box(text.as_str())
            .char_indices()
            .map(|(byte, ch)| fingerprint(&text[byte..byte + ch.len_utf8()]))
            .sum();
        let elapsed = start.elapsed().as_nanos();
        let expected: u64 = dense
            .windows(2)
            .map(|p| fingerprint(&text[p[0]..p[1]]))
            .sum();
        assert_eq!(black_box(sum), expected);
        if trial != 0 {
            println!("{name},{count},stream_all,{trial},{count},{elapsed}");
        }
    }
}

fn main() {
    println!("corpus,scalars,method,trial,operations,nanoseconds");
    for (name, pattern) in [
        ("ascii", "map[key] = value; "),
        ("prose", "Příliš žluťoučký kůň. "),
        ("mixed", "aé中🦊e\u{301}👨\u{200d}👩\u{200d}👧\u{200d}👦\n"),
    ] {
        for count in [128, 32768] {
            run(name, pattern, count);
        }
    }
}
