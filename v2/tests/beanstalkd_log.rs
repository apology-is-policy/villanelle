//! Version 5 and 7 records use fixed field widths and the measured upstream byte order.
use std::fmt::Write;

#[path = "support/beanstalkd.rs"]
mod beanstalkd;

#[test]
fn log_words_preserve_every_bit_and_reject_every_incomplete_prefix() {
    let mut cases = String::new();
    let sample = 0xffee_ddcc_bbaa_9988u64.to_le_bytes();
    for (width, name) in [(4, "word"), (8, "wide")] {
        for size in 0..width {
            writeln!(
                cases,
                "//! run read_{name}({:?}) => done incomplete {{}}",
                &sample[..size]
            )
            .unwrap();
        }
    }
    for value in (0..32).map(|i| 1u32 << i).chain([0, u32::MAX, 0x1234_abcd]) {
        let bytes = value.to_le_bytes();
        let mut output = vec![99];
        output.extend(bytes);
        writeln!(
            cases,
            "//! run write_word({value}) => done encoded {{{output:?}}}"
        )
        .unwrap();
        writeln!(
            cases,
            "//! run read_word({bytes:?}) => done read {{{value}}}"
        )
        .unwrap();
    }
    for value in (0..64)
        .map(|i| 1u64 << i)
        .chain([0, u64::MAX, 0xffee_ddcc_bbaa_9988])
    {
        let bytes = value.to_le_bytes();
        let mut output = vec![11, 55];
        output.extend(bytes);
        writeln!(
            cases,
            "//! run write_wide({value}) => done encoded {{{output:?}}}"
        )
        .unwrap();
        writeln!(
            cases,
            "//! run read_wide({bytes:?}) => done read {{{value}}}"
        )
        .unwrap();
    }
    writeln!(
        cases,
        "//! run read_word({sample:?}) => done read {{3148519816}}"
    )
    .unwrap();
    let mut long = sample.to_vec();
    long.push(1);
    writeln!(
        cases,
        "//! run read_wide({long:?}) => done read {{{}}}",
        u64::from_le_bytes(sample)
    )
    .unwrap();
    beanstalkd::check_cases("tests/beanstalkd/log_bytes.rails", &cases, 218);
}

#[test]
fn signed_log_times_include_both_ends_and_every_negative_power_of_two() {
    let mut cases = String::new();
    let sample = (-2i64).to_le_bytes();
    for size in 0..8 {
        writeln!(
            cases,
            "//! run read_signed({:?}) => done incomplete {{}}",
            &sample[..size]
        )
        .unwrap();
    }
    for value in (0..64).map(|i| -1i64 << i).chain([
        i64::MIN + 1,
        -3_600_000_000_001,
        -1_000_000_001,
        0,
        1,
        999_999_999,
        3_600_000_000_000,
        i64::MAX - 1,
        i64::MAX,
    ]) {
        let bytes = value.to_le_bytes();
        writeln!(
            cases,
            "//! run write_signed({value}) => done encoded {{{bytes:?}}}"
        )
        .unwrap();
        writeln!(
            cases,
            "//! run read_signed({bytes:?}) => done read {{{value}}}"
        )
        .unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_bytes.rails", &cases, 154);
}

#[derive(Clone, Copy)]
struct Record {
    id: u64,
    priority: u32,
    delay: i64,
    ttr: i64,
    size: u32,
    created: i64,
    deadline: i64,
    counts: [u32; 5],
    state: u8,
}

const SAMPLE: Record = Record {
    id: 0xfedc_ba98_7654_3210,
    priority: 0x1122_3344,
    delay: 4_000_000_000,
    ttr: 13_000_000_000,
    size: 7,
    created: -2,
    deadline: 9_876_543_210,
    counts: [1, 21, 301, 4001, 0x8877_6655],
    state: 1,
};

impl Record {
    fn arguments(self) -> String {
        let [reserves, timeouts, releases, buries, kicks] = self.counts;
        format!(
            "{}, {}, {}, {}, {}, {}, {}, {reserves}, {timeouts}, {releases}, {buries}, {kicks}, {}",
            self.id,
            self.priority,
            self.delay,
            self.ttr,
            self.size,
            self.created,
            self.deadline,
            self.state
        )
    }

    fn bytes(self) -> [u8; 80] {
        let mut bytes = [0; 80];
        bytes[..8].copy_from_slice(&self.id.to_le_bytes());
        bytes[8..12].copy_from_slice(&self.priority.to_le_bytes());
        bytes[16..24].copy_from_slice(&self.delay.to_le_bytes());
        bytes[24..32].copy_from_slice(&self.ttr.to_le_bytes());
        bytes[32..36].copy_from_slice(&self.size.to_le_bytes());
        bytes[40..48].copy_from_slice(&self.created.to_le_bytes());
        bytes[48..56].copy_from_slice(&self.deadline.to_le_bytes());
        for (i, count) in self.counts.iter().enumerate() {
            bytes[56 + 4 * i..60 + 4 * i].copy_from_slice(&count.to_le_bytes());
        }
        bytes[76] = self.state;
        bytes
    }
}

fn examples() -> impl Iterator<Item = Record> {
    (0..5).map(|state| Record { state, ..SAMPLE }).chain([
        Record {
            id: 1,
            priority: 0,
            size: 2,
            delay: i64::MIN,
            ttr: i64::MAX,
            created: i64::MAX,
            deadline: i64::MIN,
            counts: [0; 5],
            ..SAMPLE
        },
        Record {
            id: u64::MAX,
            priority: u32::MAX,
            size: i32::MAX as u32,
            delay: i64::MAX,
            ttr: i64::MIN,
            created: i64::MIN,
            deadline: i64::MAX,
            counts: [u32::MAX; 5],
            ..SAMPLE
        },
    ])
}

fn invalid_fields() -> [Record; 6] {
    [
        Record { size: 0, ..SAMPLE },
        Record { size: 1, ..SAMPLE },
        Record {
            size: 1 << 31,
            ..SAMPLE
        },
        Record {
            size: u32::MAX,
            ..SAMPLE
        },
        Record { state: 5, ..SAMPLE },
        Record {
            state: 255,
            ..SAMPLE
        },
    ]
}

#[test]
fn writing_a_log_record_checks_the_fields_before_appending_eighty_bytes() {
    let mut cases = String::new();
    for record in examples() {
        let mut data = vec![48, 23, 7];
        data.extend(record.bytes());
        writeln!(
            cases,
            "//! run encode({}) => done written {{{data:?}}}",
            record.arguments()
        )
        .unwrap();
    }
    for record in invalid_fields()
        .into_iter()
        .chain([Record { id: 0, ..SAMPLE }])
    {
        writeln!(
            cases,
            "//! run encode({}) => done invalid {{[48, 23, 7]}}",
            record.arguments()
        )
        .unwrap();
    }
    for left in [0, 79, 80, 81, u32::MAX] {
        let end = if left < 80 { "too_large" } else { "fits" };
        writeln!(cases, "//! run space({left}) => done {end} {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_record.rails", &cases, 19);
}

#[test]
fn the_reader_ignores_padding_and_checks_the_end_marker_before_the_other_fields() {
    let mut cases = String::new();
    for record in examples() {
        let mut bytes = record.bytes();
        writeln!(
            cases,
            "//! run decode({bytes:?}) => done found {{{}}}",
            record.arguments()
        )
        .unwrap();
        for range in [12..16, 36..40, 77..80] {
            bytes[range].fill(0xff);
        }
        writeln!(
            cases,
            "//! run decode({bytes:?}) => done found {{{}}}",
            record.arguments()
        )
        .unwrap();
        let mut more = bytes.to_vec();
        more.extend([31, 32, 33, 34]);
        writeln!(
            cases,
            "//! run decode({more:?}) => done found {{{}}}",
            record.arguments()
        )
        .unwrap();
    }
    for n in 0..80 {
        writeln!(
            cases,
            "//! run decode({:?}) => done incomplete {{}}",
            &SAMPLE.bytes()[..n]
        )
        .unwrap();
    }
    for bad in invalid_fields() {
        writeln!(
            cases,
            "//! run decode({:?}) => done invalid {{}}",
            bad.bytes()
        )
        .unwrap();
    }
    for mut bytes in [[0; 80], [255u8; 80]] {
        bytes[..8].fill(0);
        writeln!(cases, "//! run decode({bytes:?}) => done end {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_record.rails", &cases, 109);
}

#[test]
fn the_log_prefix_limits_the_tube_name_before_reading_any_part_of_the_job_id() {
    let mut cases = String::new();
    writeln!(cases, "//! run start() => done header {{[7, 0, 0, 0]}}").unwrap();
    for size in 0..4 {
        let part = &7u32.to_le_bytes()[..size];
        for op in ["version", "prefix"] {
            writeln!(cases, "//! run {op}({part:?}) => done incomplete {{}}").unwrap();
        }
    }
    for n in [0u32, 1, 5, 6, 7, 8, 263, u32::MAX] {
        let mut data = n.to_le_bytes().to_vec();
        let wanted = if n == 7 {
            "current {}".to_string()
        } else {
            format!("other {{{n}}}")
        };
        data.push(b'a');
        for data in [&data[..4], &data[..]] {
            writeln!(cases, "//! run version({data:?}) => done {wanted}").unwrap();
        }
    }
    for data in [vec![0; 4], vec![0, 0, 0, 0, 65, 66]] {
        writeln!(cases, "//! run prefix({data:?}) => done update {{4}}").unwrap();
    }
    for name in ["a", "default", "a.b/23;()$+-_", &"z".repeat(200)] {
        let mut data = (name.len() as u32).to_le_bytes().to_vec();
        for b in name.bytes() {
            writeln!(cases, "//! run prefix({data:?}) => done incomplete {{}}").unwrap();
            data.push(b);
        }
        let size = data.len();
        for _ in 0..2 {
            writeln!(
                cases,
                "//! run prefix({data:?}) => done full {{\"{name}\", {size}}}"
            )
            .unwrap();
            data.extend(b"letters");
        }
    }
    for name in [
        b"-".as_slice(),
        b"-name",
        b"a b",
        b"\x00",
        b"a\r",
        b"a\n",
        b"\xff",
    ] {
        let mut data = (name.len() as u32).to_le_bytes().to_vec();
        data.extend(name);
        writeln!(cases, "//! run prefix({data:?}) => done invalid {{}}").unwrap();
    }
    for size in [201u32, 256, 1 << 31, u32::MAX] {
        let data = size.to_le_bytes();
        writeln!(cases, "//! run prefix({data:?}) => done invalid {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_frame.rails", &cases, 267);
}

#[test]
fn log_frames_keep_update_records_short_and_leave_full_payloads_borrowed() {
    let mut cases = String::new();
    let mut encode = |r: Record, short: bool, name: &str, body: &[u8], valid: bool| {
        let header = if short {
            let mut raw = vec![0; 4];
            raw.extend(r.bytes());
            raw
        } else {
            let mut raw = (name.len() as u32).to_le_bytes().to_vec();
            raw.extend(name.as_bytes());
            raw.extend(r.bytes());
            raw
        };
        let payload = if short { &[][..] } else { body };
        let end = if valid {
            format!("written {{{header:?}, {payload:?}}}")
        } else {
            "invalid {}".to_string()
        };
        writeln!(
            cases,
            "//! run encode({}, {}, {}, {short}, {name:?}, {body:?}) => done {end}",
            r.id, r.size, r.state
        )
        .unwrap();
    };
    for state in 0..=4 {
        let r = Record { state, ..SAMPLE };
        encode(r, true, "ignored", b"ignored", true);
        if state > 0 {
            for (name, body) in [
                ("default", b"a\0\xff\r\n".as_slice()),
                ("x", b""),
                (&"z".repeat(200), b"x"),
            ] {
                encode(
                    Record {
                        size: body.len() as u32 + 2,
                        ..r
                    },
                    false,
                    name,
                    body,
                    true,
                );
            }
        }
    }
    for bad in invalid_fields()
        .into_iter()
        .chain([Record { id: 0, ..SAMPLE }])
    {
        for short in [false, true] {
            encode(bad, short, "default", b"abcde", false);
        }
    }
    for name in ["", "-x", "x y", "a:b", "♬", &"z".repeat(201)] {
        encode(SAMPLE, false, name, b"abcde", false);
    }
    for body in [b"".as_slice(), b"abcd", b"abcdef"] {
        encode(SAMPLE, false, "default", body, false);
    }
    encode(
        Record { state: 0, ..SAMPLE },
        false,
        "default",
        b"abcde",
        false,
    );
    beanstalkd::check_cases("tests/beanstalkd/log_frame.rails", &cases, 41);
}

fn frame(name: &[u8], record: Record, body: &[u8]) -> Vec<u8> {
    let mut bytes = (name.len() as u32).to_le_bytes().to_vec();
    bytes.extend(name);
    bytes.extend(record.bytes());
    if !name.is_empty() {
        bytes.extend(body);
        bytes.extend(b"\r\n");
    }
    bytes
}

#[test]
fn the_log_reader_lends_one_payload_and_preserves_a_following_record() {
    let mut cases = String::new();
    let mut test = |bytes: &[u8], end: &str| {
        writeln!(cases, "//! run decode({bytes:?}) => done {end}").unwrap();
    };
    let other = frame(b"", SAMPLE, b"");
    for r in examples() {
        let mut bytes = frame(b"", r, b"");
        for _ in 0..2 {
            test(
                &bytes,
                &format!("changed {{{}, {}, {}, 84}}", r.id, r.state, r.size),
            );
            bytes.extend(&other);
        }
    }
    for state in 1..=4 {
        for (name, body) in [
            ("default", b"x\r\n\xff\0".as_slice()),
            ("x", b""),
            (&"z".repeat(200), b"x"),
        ] {
            let r = Record {
                id: 65,
                size: body.len() as u32 + 2,
                state,
                ..SAMPLE
            };
            let mut bytes = frame(name.as_bytes(), r, body);
            let expected = format!("job {{65, {state}, {name:?}, {body:?}, {}}}", bytes.len());
            test(&bytes, &expected);
            bytes.extend(&other);
            test(&bytes, &expected);
        }
    }
    for r in invalid_fields() {
        test(&frame(b"", r, b""), "invalid {}");
        test(&frame(b"default", r, b"abcde"), "invalid {}");
    }
    let full = frame(b"default", SAMPLE, b"x\r\n\xff\0");
    assert_eq!((other.len(), full.len()), (84, 98));
    for raw in [&other, &full] {
        for n in 0..raw.len() {
            test(&raw[..n], "incomplete {}");
        }
    }
    test(&[0; 84], "end {}");
    test(
        &frame(b"default", Record { id: 0, ..SAMPLE }, b"abcde"),
        "end {}",
    );
    test(
        &frame(b"default", Record { state: 0, ..SAMPLE }, b"abcde"),
        "invalid {}",
    );
    test(&frame(b"-bad", SAMPLE, b"abcde"), "invalid {}");
    test(&201u32.to_le_bytes(), "invalid {}");
    test(
        &frame(
            b"a",
            Record {
                size: i32::MAX as u32,
                ..SAMPLE
            },
            b"",
        ),
        "incomplete {}",
    );
    for i in [96, 97] {
        let mut bad = full.clone();
        bad[i] = 0;
        test(&bad, "invalid {}");
    }
    beanstalkd::check_cases("tests/beanstalkd/log_frame.rails", &cases, 240);
}

fn copy_cases() -> Vec<(Vec<u8>, Option<Vec<u8>>)> {
    let version = 7u32.to_le_bytes().to_vec();
    let mut rows = vec![(version.clone(), Some(version.clone()))];
    let mut canonical = version.clone();
    let mut dirty = version.clone();
    let mut append = |name: &[u8], record: Record, body: &[u8]| {
        let mut bytes = frame(name, record, body);
        canonical.extend(&bytes);
        let start = 4 + name.len();
        for i in (12..16).chain(36..40).chain(77..80) {
            bytes[start + i] = 0xff;
        }
        dirty.extend(bytes);
    };
    append(b"default", SAMPLE, b"x\r\n\xff\0");
    append(b"", Record { state: 3, ..SAMPLE }, b"");
    append(
        &[b'z'; 200],
        Record {
            id: 1,
            size: 2,
            state: 4,
            ..SAMPLE
        },
        b"",
    );
    append(b"", Record { state: 0, ..SAMPLE }, b"");
    rows.push((dirty.clone(), Some(canonical.clone())));
    dirty.resize(4096, 0);
    rows.push((dirty.clone(), Some(canonical.clone())));
    let mut oversized = dirty.clone();
    oversized.push(0);
    rows.push((oversized, None));
    dirty[4095] = 1;
    rows.push((dirty, None));

    let mut exact = version.clone();
    exact.extend(frame(
        b"z",
        Record {
            size: 4007,
            ..SAMPLE
        },
        &[0xcc; 4005],
    ));
    assert_eq!(exact.len(), 4096);
    rows.push((exact.clone(), Some(exact.clone())));
    exact.push(0);
    rows.push((exact, None));
    for n in [0, 3, 5, 101, 103, 185, canonical.len() - 1] {
        rows.push((canonical[..n].to_vec(), None));
    }
    for (at, replacement) in [
        (0, 5),
        (4, 201),
        (8, b'-'),
        (15 + 76, 5),
        (100, 10),
        (101, 13),
    ] {
        let mut bad = canonical.clone();
        assert_ne!(bad[at], replacement);
        bad[at] = replacement;
        rows.push((bad, None));
    }
    rows
}

#[test]
fn the_compiled_codec_rewrites_only_complete_segments_and_clears_the_padding() {
    use std::{
        fs,
        io::Write as _,
        process::{Command, Stdio},
    };
    use villanelle_v2::{check, codegen, surface};

    let program = surface::elaborate_file("applications/beanstalkd/log_frame.rails")
        .unwrap()
        .resolve()
        .unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_log_copy_{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("copy");
    let cases = copy_cases();
    for bits in [32, 64] {
        fs::write(dir.join("module.h"), codegen::emit_c_header(&program, bits)).unwrap();
        let module = dir.join("module.ll");
        fs::write(&module, codegen::emit_llvm(&program, bits).unwrap()).unwrap();
        for opt in ["-O0", "-O2"] {
            let build = Command::new("clang")
                .args([
                    "-std=gnu11",
                    "-Wall",
                    "-Wextra",
                    "-Werror",
                    "-Wno-override-module",
                    opt,
                    "-I",
                ])
                .arg(&dir)
                .arg(&module)
                .arg("applications/beanstalkd/tests/log_copy.c")
                .arg("-o")
                .arg(&exe)
                .output()
                .unwrap();
            assert!(
                build.status.success(),
                "{}",
                String::from_utf8_lossy(&build.stderr)
            );
            for (i, (input, expected)) in cases.iter().enumerate() {
                let mut child = Command::new(&exe)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                child.stdin.take().unwrap().write_all(input).unwrap();
                let out = child.wait_with_output().unwrap();
                let label = format!("case {i} usize{bits} {opt}");
                assert_eq!(
                    out.status.code(),
                    Some(i32::from(expected.is_none())),
                    "{label}"
                );
                assert_eq!(
                    out.stdout,
                    expected.as_deref().unwrap_or_default(),
                    "{label}"
                );
            }
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn replay_requires_whole_durations_and_preserves_the_creation_time() {
    let mut cases = String::new();
    let mut sample = |id: u64, delay: i64, ttr: i64, size: u32, state: u8| {
        let whole = |n: i64| {
            (n % 1_000_000_000 == 0)
                .then(|| u32::try_from(n / 1_000_000_000).ok())
                .flatten()
        };
        let wanted = match (whole(delay), whole(ttr)) {
            (Some(d), Some(t))
                if id != 0
                    && (1..=4).contains(&state)
                    && t > 0
                    && (2..=2_147_483_647).contains(&size) =>
            {
                format!("header {{{id}, 23, 17, {d}, {t}, -2}}")
            }
            _ => "invalid {}".to_string(),
        };
        writeln!(
            cases,
            "//! run check({id}, {delay}, {ttr}, {size}, {state}) => done {wanted}"
        )
        .unwrap();
    };
    let second = 1_000_000_000;
    let last = i64::from(u32::MAX) * second;
    for n in [
        i64::MIN,
        -second,
        -1,
        0,
        1,
        second - 1,
        second,
        second + 1,
        2 * second,
        last - 1,
        last,
        last + 1,
        last + second,
        i64::MAX,
    ] {
        sample(1, n, 17 * second, 2, 1);
        sample(u64::MAX, 23 * second, n, i32::MAX as u32, 4);
    }
    for state in 0..=5 {
        sample(2, 0, second, 3, state);
    }
    sample(0, 0, second, 3, 1);
    sample(1, 0, second, 1, 1);
    sample(1, 0, second, 2_147_483_648, 1);
    beanstalkd::check_cases("tests/beanstalkd/replay_data.rails", &cases, 37);
}

fn check_replay(name: &str, source: &str, count: usize) {
    let cases = source
        .lines()
        .filter(|line| line.starts_with("//! run "))
        .collect::<Vec<_>>()
        .join("\n");
    beanstalkd::check_cases(&format!("tests/beanstalkd/{name}.rails"), &cases, count);
}

#[test]
fn restoring_an_id_keeps_deleted_and_out_of_order_ids_spent() {
    check_replay(
        "replay_slot",
        include_str!("beanstalkd/replay_slot.rails"),
        16,
    );
}

#[test]
fn stored_state_and_counters_replace_the_metadata_only_for_the_same_job() {
    check_replay(
        "replay_update",
        include_str!("beanstalkd/replay_update.rails"),
        14,
    );
}

#[test]
fn a_full_record_refuses_a_broken_order_and_an_index_that_names_another_job() {
    check_replay(
        "replay_damage",
        include_str!("beanstalkd/replay_damage.rails"),
        4,
    );
}

#[test]
fn repeated_full_records_keep_the_first_position_and_replace_the_owned_body() {
    check_replay("replay", include_str!("beanstalkd/replay.rails"), 33);
}

#[test]
fn the_segment_reader_limits_payloads_and_names_the_offset_of_a_failed_record() {
    let mut cases = String::new();
    let mut test = |bytes: &[u8], limit: u32, end: &str| {
        writeln!(cases, "//! run play({bytes:?}, {limit}) => done {end}").unwrap();
    };
    let version = 7u32.to_le_bytes().to_vec();
    for n in 0..4 {
        test(&version[..n], 16, "incomplete {0}");
    }
    for n in [0u32, 6, 8, u32::MAX] {
        test(&n.to_le_bytes(), 16, &format!("unsupported {{{n}}}"));
    }
    let job = Record {
        id: 1,
        priority: 19,
        size: 4,
        ..SAMPLE
    };
    let short = |record| frame(b"", record, b"");
    for len in [0, 1, 3, 4, 8, 83, 84, 85, 128] {
        let mut bytes = version.clone();
        bytes.resize(4 + len, 0);
        test(&bytes, 16, "read {4, 0, 1, 0, []}");
        if (1..84).contains(&len) {
            bytes[4 + len - 1] = 1;
            // A complete four-byte length of 2^24 is already invalid.
            test(
                &bytes,
                16,
                if len == 4 {
                    "invalid {4}"
                } else {
                    "incomplete {4}"
                },
            );
        }
    }
    for n in [0, 1, 13, 14, 15, 16, 17] {
        let body = vec![120; n];
        let mut bytes = version.clone();
        bytes.extend(frame(
            b"default",
            Record {
                size: n as u32 + 2,
                ..job
            },
            &body,
        ));
        let end = format!("read {{{}, 1, 2, 19, {body:?}}}", 97 + n);
        test(&bytes, 16, if n <= 16 { &end } else { "too_big {4}" });
        if n == 16 {
            test(&bytes, 15, "too_big {4}");
        } else {
            test(&bytes, n as u32, &end);
        }
    }
    let mut bytes = version;
    bytes.extend(short(Record { id: 99, ..job }));
    test(&bytes, 2, "read {88, 0, 1, 0, []}");
    bytes.extend(frame(b"default", job, &[0, 255]));
    test(&bytes, 2, "read {183, 1, 2, 19, [0, 255]}");
    let mut tail = |record: Vec<u8>, end: &str| {
        let mut input = bytes.clone();
        input.extend(record);
        test(&input, 2, end);
    };
    tail(frame(b"other", job, &[1, 2]), "other_tube {183}");
    tail(
        frame(b"default", Record { size: 5, ..job }, &[1, 2, 3]),
        "too_big {183}",
    );
    tail(
        frame(b"default", job, &[3, 4]),
        "read {278, 1, 2, 19, [3, 4]}",
    );
    tail(
        frame(b"default", Record { id: 2, ..job }, &[3, 4]),
        "read {278, 2, 3, 19, [0, 255]}",
    );
    tail(short(Record { size: 3, ..job }), "invalid {183}");
    tail(short(Record { ttr: 0, ..job }), "invalid {183}");
    tail(
        frame(b"default", Record { delay: 1, ..job }, &[1, 2]),
        "invalid {183}",
    );
    let mut trailer = frame(b"default", job, &[3, 4]);
    trailer.pop();
    tail(trailer.clone(), "incomplete {183}");
    trailer.push(13);
    tail(trailer, "invalid {183}");
    bytes.extend(short(Record {
        priority: 11,
        ..job
    }));
    test(&bytes, 2, "read {267, 1, 2, 11, [0, 255]}");
    bytes.extend(short(Record { state: 0, ..job }));
    test(&bytes, 2, "read {351, 0, 2, 0, []}");
    bytes.resize(512, 0);
    test(&bytes, 2, "read {351, 0, 2, 0, []}");
    // A complete zero ID ends the segment. Bytes after it are unused.
    bytes[511] = 9;
    test(&bytes, 2, "read {351, 0, 2, 0, []}");
    beanstalkd::check_cases("tests/beanstalkd/replay_segment.rails", &cases, 51);
}

#[test]
fn recovery_obeys_absolute_deadlines_and_recounts_buried_jobs() {
    check_replay(
        "replay_queues",
        include_str!("beanstalkd/replay_queues.rails"),
        25,
    );
}

#[test]
fn live_jobs_after_restart_are_independent_of_the_new_process_totals() {
    check_replay(
        "replay_finish",
        include_str!("beanstalkd/replay_finish.rails"),
        24,
    );
}

#[test]
fn a_second_segment_can_change_or_delete_jobs_from_an_earlier_one() {
    let mut cases = String::new();
    let mut run = |a: &[u8], b: &[u8], now: i64, want: &str| {
        writeln!(cases, "//! run pair({a:?}, {b:?}, {now}) => done {want}").unwrap();
    };
    let empty = 7u32.to_le_bytes().to_vec();
    let mut a = empty.clone();
    let mut b = empty.clone();
    let j = Record {
        id: 1,
        priority: 900,
        size: 4,
        state: 2,
        ..SAMPLE
    };
    let k = Record {
        id: 2,
        priority: 3,
        size: 2,
        state: 4,
        deadline: 41,
        ..SAMPLE
    };
    run(&a, &b, 0, "seen {4, 4, 1, 0, 0, 0, 0, 0, 0, 0, 0, []}");
    a.extend(frame(b"default", j, &[255, 0]));
    a.extend(frame(b"default", k, &[]));
    run(&a, &b, 40, "seen {192, 4, 3, 1, 1, 0, 1, 1, 2, 0, 0, []}");
    b.extend(frame(b"", Record { state: 3, ..j }, &[]));
    run(
        &a,
        &b,
        40,
        "seen {192, 88, 3, 0, 1, 1, 0, 0, 2, 1, 4002, [255, 0]}",
    );
    run(
        &a,
        &b,
        41,
        "seen {192, 88, 3, 1, 0, 1, 1, 2, 0, 1, 4002, [255, 0]}",
    );
    b.extend(frame(b"", Record { state: 0, ..k }, &[]));
    run(
        &a,
        &b,
        41,
        "seen {192, 172, 3, 0, 0, 1, 0, 0, 0, 1, 4002, [255, 0]}",
    );
    run(
        &empty,
        &b,
        41,
        "seen {4, 172, 1, 0, 0, 0, 0, 0, 0, 0, 0, []}",
    );
    run(&b, &a, 41, "seen {172, 192, 3, 2, 0, 0, 2, 2, 0, 0, 0, []}");
    b.extend(frame(b"default", Record { state: 1, ..j }, &[3, 4]));
    run(&a, &b, 41, "seen {192, 267, 3, 1, 0, 0, 1, 1, 0, 0, 0, []}");
    run(&a, &b[..266], 41, "rejected {2}");
    run(&a[..191], &b, 41, "rejected {1}");
    run(&[], &[], 41, "rejected {1}");
    run(&a, &[], 41, "rejected {2}");
    beanstalkd::check_cases("tests/beanstalkd/replay_pair.rails", &cases, 12);
}

#[test]
fn legacy_microseconds_fit_the_signed_clock_or_stop_before_multiplication() {
    let mut cases = String::new();
    let sample = 0xffee_ddcc_bbaa_9988u64.to_le_bytes();
    for size in 0..8 {
        writeln!(
            cases,
            "//! run time({:?}) => done incomplete {{}}",
            &sample[..size]
        )
        .unwrap();
    }
    let top = i64::MAX as u64 / 1000;
    for micros in (0..64).map(|i| 1u64 << i).chain([
        0,
        999,
        1_000_000,
        3_600_000_000,
        1_800_000_000_000_001,
        top - 1,
        top,
        top + 1,
        i64::MAX as u64,
        (i64::MAX as u64) + 2,
        u64::MAX,
    ]) {
        let bytes = micros.to_le_bytes();
        match i64::try_from(u128::from(micros) * 1000) {
            Ok(ns) => {
                writeln!(cases, "//! run time({bytes:?}) => done converted {{{ns}}}").unwrap()
            }
            Err(_) => writeln!(cases, "//! run time({bytes:?}) => done invalid {{}}").unwrap(),
        }
    }
    beanstalkd::check_cases("tests/beanstalkd/log_legacy.rails", &cases, 83);
}

#[test]
fn legacy_fixed_fields_end_at_the_state_and_scale_all_four_times() {
    let mut cases = String::new();
    let sample = Record {
        created: 1_800_000_000_000_001,
        ..SAMPLE
    };
    let raw = sample.bytes();
    for size in 0..77 {
        writeln!(
            cases,
            "//! run decode({:?}) => done incomplete {{}}",
            &raw[..size]
        )
        .unwrap();
    }
    let top = i64::MAX / 1000;
    for state in 0..=4 {
        let r = Record { state, ..sample };
        let mut bytes = r.bytes()[..77].to_vec();
        bytes[12..16].fill(0xff);
        bytes[36..40].fill(0x71);
        if state == 2 {
            bytes.extend([1, 2, 3, 4]);
        }
        let scaled = Record {
            delay: r.delay * 1000,
            ttr: r.ttr * 1000,
            created: r.created * 1000,
            deadline: r.deadline * 1000,
            ..r
        };
        writeln!(
            cases,
            "//! run decode({bytes:?}) => done found {{{}}}",
            scaled.arguments()
        )
        .unwrap();
    }
    let max = Record {
        delay: top,
        ttr: top,
        created: top,
        deadline: top,
        ..sample
    };
    let ns = top * 1000;
    let scaled = Record {
        delay: ns,
        ttr: ns,
        created: ns,
        deadline: ns,
        ..sample
    };
    writeln!(
        cases,
        "//! run decode({:?}) => done found {{{}}}",
        &max.bytes()[..77],
        scaled.arguments()
    )
    .unwrap();
    for offset in [16, 24, 40, 48] {
        for value in [top + 1, i64::MIN, -1] {
            let mut bytes = raw;
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            writeln!(
                cases,
                "//! run decode({:?}) => done invalid {{}}",
                &bytes[..77]
            )
            .unwrap();
        }
    }
    for bad in invalid_fields() {
        let r = Record { created: 0, ..bad };
        writeln!(
            cases,
            "//! run decode({:?}) => done invalid {{}}",
            &r.bytes()[..77]
        )
        .unwrap();
    }
    for padding in [0, 255] {
        let mut bytes = [padding; 77];
        bytes[..8].fill(0);
        writeln!(cases, "//! run decode({bytes:?}) => done end {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_legacy.rails", &cases, 103);
}

#[test]
fn legacy_prefix_checks_the_whole_size_before_converting_to_an_index() {
    let mut cases = String::new();
    for size in 0..8 {
        let data = &1u64.to_le_bytes()[..size];
        writeln!(cases, "//! run prefix({data:?}) => done incomplete {{}}").unwrap();
    }
    for n in 0..=200u64 {
        let mut data = n.to_le_bytes().to_vec();
        let name = "a".repeat(n as usize);
        data.extend(name.bytes());
        if n > 0 {
            let short = &data[..data.len() - 1];
            writeln!(cases, "//! run prefix({short:?}) => done incomplete {{}}").unwrap();
        }
        let used = data.len();
        if n % 2 == 0 {
            data.extend(b"letters");
        }
        let expected = if n == 0 {
            "update {8}".to_string()
        } else {
            format!("full {{\"{name}\", {used}}}")
        };
        writeln!(cases, "//! run prefix({data:?}) => done {expected}").unwrap();
    }
    for name in [b"-x".as_slice(), b"a b", b"b\0", b"\r", b"x\n", b"\xff"] {
        let mut data = (name.len() as u64).to_le_bytes().to_vec();
        data.extend(name);
        writeln!(cases, "//! run prefix({data:?}) => done invalid {{}}").unwrap();
    }
    for n in [
        201u64,
        256,
        u32::MAX as u64,
        1 << 32,
        (1 << 32) + 1,
        1 << 63,
        u64::MAX,
    ] {
        let mut data = n.to_le_bytes().to_vec();
        data.push(b'a');
        writeln!(cases, "//! run prefix({data:?}) => done invalid {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_five.rails", &cases, 422);
}

fn legacy_frame(name: &[u8], record: Record, body: &[u8]) -> Vec<u8> {
    let mut bytes = (name.len() as u64).to_le_bytes().to_vec();
    bytes.extend(name);
    bytes.extend(&record.bytes()[..77]);
    if !name.is_empty() {
        bytes.extend(body);
        bytes.extend(b"\r\n");
    }
    bytes
}

#[test]
fn legacy_updates_and_borrowed_jobs_stop_at_the_next_byte() {
    let mut cases = String::new();
    let mut test = |bytes: &[u8], end: &str| {
        writeln!(cases, "//! run decode({bytes:?}) => done {end}").unwrap();
    };
    let sample = Record {
        id: 65,
        created: 123,
        ..SAMPLE
    };
    let short = legacy_frame(b"", sample, b"");
    let full = legacy_frame(b"default", sample, b"x\r\n\xff\0");
    assert_eq!((short.len(), full.len()), (85, 99));
    for raw in [&short, &full] {
        for size in 0..raw.len() {
            test(&raw[..size], "incomplete {}");
        }
    }
    for state in 0..=4 {
        let r = Record { state, ..sample };
        let mut bytes = legacy_frame(b"", r, b"");
        let expected = format!("changed {{65, {state}, 7, 85}}");
        test(&bytes, &expected);
        bytes.extend(&full);
        test(&bytes, &expected);
    }
    for state in 1..=4 {
        for (name, body) in [
            ("default", b"x\r\n\xff\0".as_slice()),
            ("x", b""),
            (&"x".repeat(200), b"1"),
        ] {
            let r = Record {
                state,
                size: body.len() as u32 + 2,
                ..sample
            };
            let mut bytes = legacy_frame(name.as_bytes(), r, body);
            let expected = format!("job {{65, {state}, {name:?}, {body:?}, {}}}", bytes.len());
            test(&bytes, &expected);
            bytes.extend(&short);
            test(&bytes, &expected);
        }
    }
    for bad in invalid_fields() {
        let r = Record { created: 0, ..bad };
        test(&legacy_frame(b"", r, b""), "invalid {}");
        test(&legacy_frame(b"default", r, b"abcde"), "invalid {}");
    }
    test(&[0; 85], "end {}");
    test(
        &legacy_frame(b"x", Record { id: 0, ..SAMPLE }, b""),
        "end {}",
    );
    test(
        &legacy_frame(b"default", Record { state: 0, ..sample }, b"abcde"),
        "invalid {}",
    );
    test(&legacy_frame(b"-bad", sample, b"abcde"), "invalid {}");
    test(&201u64.to_le_bytes(), "invalid {}");
    test(
        &legacy_frame(
            b"a",
            Record {
                size: i32::MAX as u32,
                ..sample
            },
            b"",
        ),
        "incomplete {}",
    );
    test(&legacy_frame(b"", SAMPLE, b""), "invalid {}");
    for i in [97, 98] {
        let mut bytes = full.clone();
        bytes[i] = 0;
        test(&bytes, "invalid {}");
    }
    beanstalkd::check_cases("tests/beanstalkd/log_five.rails", &cases, 239);
}

#[test]
fn a_version_five_header_applies_to_every_frame_of_that_file() {
    let mut cases = String::new();
    let mut test = |bytes: &[u8], limit: u32, end: &str| {
        writeln!(cases, "//! run play({bytes:?}, {limit}) => done {end}").unwrap();
    };
    let version = 5u32.to_le_bytes().to_vec();
    for size in 0..4 {
        test(&version[..size], 2, "incomplete {0}");
    }
    for n in [4u32, 6, 0x10005] {
        test(&n.to_le_bytes(), 2, &format!("unsupported {{{n}}}"));
    }
    for n in [0, 1, 7, 8, 84, 85, 86, 120] {
        let mut data = version.clone();
        data.resize(4 + n, 0);
        test(&data, 2, "read {4, 0, 1, 0, []}");
        if (1..85).contains(&n) {
            data[4 + n - 1] = 1;
            test(
                &data,
                2,
                if n == 8 {
                    "invalid {4}"
                } else {
                    "incomplete {4}"
                },
            );
        }
    }
    let job = Record {
        id: 1,
        priority: 19,
        delay: 0,
        ttr: 1_000_000,
        created: 123_456_789,
        size: 4,
        ..SAMPLE
    };
    let short = |r| legacy_frame(b"", r, b"");
    let full = legacy_frame(b"default", job, &[0, 255]);
    assert_eq!(full.len(), 96);
    let mut bytes = version.clone();
    bytes.extend(short(Record { id: 99, ..job }));
    test(&bytes, 2, "read {89, 0, 1, 0, []}");
    bytes.extend(&full);
    test(&bytes, 1, "too_big {89}");
    test(&bytes, 2, "read {185, 1, 2, 19, [0, 255]}");
    let mut tail = |record: Vec<u8>, end: &str| {
        let mut input = bytes.clone();
        input.extend(record);
        test(&input, 2, end);
    };
    tail(legacy_frame(b"other", job, &[1, 2]), "other_tube {185}");
    tail(
        legacy_frame(b"default", Record { size: 5, ..job }, &[0, 1, 2]),
        "too_big {185}",
    );
    tail(
        legacy_frame(b"default", job, &[3, 4]),
        "read {281, 1, 2, 19, [3, 4]}",
    );
    tail(short(Record { delay: 1, ..job }), "invalid {185}");
    tail(short(Record { ttr: 0, ..job }), "invalid {185}");
    tail(
        short(Record {
            deadline: -1,
            ..job
        }),
        "invalid {185}",
    );
    tail(short(Record { size: 3, ..job }), "invalid {185}");
    let mut trailer = full.clone();
    trailer.pop();
    tail(trailer.clone(), "incomplete {185}");
    trailer.push(13);
    tail(trailer, "invalid {185}");
    tail(frame(b"default", job, &[1, 2]), "invalid {185}");
    bytes.extend(short(Record {
        priority: 11,
        ..job
    }));
    test(&bytes, 2, "read {270, 1, 2, 11, [0, 255]}");
    bytes.extend(short(Record { state: 0, ..job }));
    test(&bytes, 2, "read {355, 0, 2, 0, []}");
    bytes.resize(512, 0);
    test(&bytes, 2, "read {355, 0, 2, 0, []}");
    bytes[511] = 9;
    test(&bytes, 2, "read {355, 0, 2, 0, []}");
    let mut current = 7u32.to_le_bytes().to_vec();
    current.extend(full);
    test(&current, 2, "invalid {4}");
    beanstalkd::check_cases("tests/beanstalkd/replay_segment.rails", &cases, 37);
}

#[test]
fn the_next_file_selects_its_own_layout_and_retains_the_original_clock() {
    let mut cases = String::new();
    let mut run = |a: &[u8], b: &[u8], now: i64, want: &str| {
        writeln!(cases, "//! run pair({a:?}, {b:?}, {now}) => done {want}").unwrap();
    };
    let old = 5u32.to_le_bytes().to_vec();
    let current = 7u32.to_le_bytes().to_vec();
    let mut a = old.clone();
    let mut b = current.clone();
    let job = Record {
        id: 1,
        priority: 900,
        delay: 0,
        ttr: 1_000_000,
        created: 19,
        deadline: 0,
        size: 4,
        state: 1,
        ..SAMPLE
    };
    let other = Record {
        id: 2,
        priority: 3,
        size: 2,
        state: 4,
        delay: 1_000_000,
        deadline: 41,
        ..job
    };
    a.extend(legacy_frame(b"default", job, &[255, 0]));
    a.extend(legacy_frame(b"default", other, &[]));
    assert_eq!(a.len(), 194);
    run(
        &a,
        &b,
        40999,
        "seen {194, 4, 3, 1, 1, 0, 1, 1, 2, 0, 0, []}",
    );
    run(
        &a,
        &b,
        41000,
        "seen {194, 4, 3, 2, 0, 0, 2, 2, 0, 0, 0, []}",
    );
    let update = Record {
        state: 3,
        ttr: 1_000_000_000,
        created: 19000,
        ..job
    };
    b.extend(frame(b"", update, b""));
    run(
        &a,
        &b,
        40999,
        "seen {194, 88, 3, 0, 1, 1, 0, 0, 2, 1, 4002, [255, 0]}",
    );
    run(
        &a,
        &b,
        41000,
        "seen {194, 88, 3, 1, 0, 1, 1, 2, 0, 1, 4002, [255, 0]}",
    );
    run(
        &old,
        &b,
        40999,
        "seen {4, 88, 1, 0, 0, 0, 0, 0, 0, 0, 0, []}",
    );
    run(
        &b,
        &a,
        40999,
        "seen {88, 194, 3, 1, 1, 0, 1, 1, 2, 0, 0, []}",
    );
    b.extend(frame(
        b"",
        Record {
            id: 2,
            size: 2,
            state: 0,
            ..update
        },
        b"",
    ));
    run(
        &a,
        &b,
        41000,
        "seen {194, 172, 3, 0, 0, 1, 0, 0, 0, 1, 4002, [255, 0]}",
    );
    b.extend(frame(b"default", Record { state: 1, ..update }, &[4, 3]));
    run(
        &a,
        &b,
        41000,
        "seen {194, 267, 3, 1, 0, 0, 1, 1, 0, 0, 0, []}",
    );
    let mut late = old.clone();
    late.extend(legacy_frame(b"", Record { state: 3, ..job }, b""));
    run(
        &b,
        &late,
        41000,
        "seen {267, 89, 2, 0, 0, 1, 0, 0, 0, 1, 4002, [4, 3]}",
    );
    run(
        &a,
        &late,
        40999,
        "seen {194, 89, 3, 0, 1, 1, 0, 0, 2, 1, 4002, [255, 0]}",
    );
    late.extend(legacy_frame(
        b"",
        Record {
            deadline: -1,
            ..job
        },
        b"",
    ));
    run(&a, &late, 0, "rejected {2}");
    run(&late, &b, 0, "rejected {1}");
    a[0] = 7;
    run(&a, &b, 0, "rejected {1}");
    b[0] = 5;
    run(&current, &b, 0, "rejected {2}");
    beanstalkd::check_cases("tests/beanstalkd/replay_pair.rails", &cases, 14);
}

#[test]
fn only_a_full_record_changes_which_file_holds_the_job() {
    let mut cases = String::new();
    let mut run = |a: u32, first: &[u8], b: u32, second: &[u8], id: u64, want: &str| {
        writeln!(
            cases,
            "//! run source({a}, {first:?}, {b}, {second:?}, {id}) => done {want}"
        )
        .unwrap();
    };
    let job = Record {
        id: 1,
        priority: 11,
        delay: 0,
        ttr: 45_000_000_000,
        size: 6,
        created: 7,
        deadline: 0,
        ..SAMPLE
    };
    let buried = Record {
        state: 3,
        priority: 17,
        ..job
    };
    let other = Record {
        id: 2,
        priority: 12,
        state: 4,
        delay: 3_600_000_000_000,
        deadline: 3_600_000_000_007,
        size: 2,
        ..job
    };
    let empty = 7u32.to_le_bytes().to_vec();
    let mut first = empty.clone();
    first.extend(frame(b"default", job, b"a\0\xffb"));
    let mut second = empty.clone();
    second.extend(frame(b"", buried, b""));
    second.extend(frame(b"default", other, b""));
    let mut third = empty.clone();
    third.extend(frame(
        b"default",
        Record {
            id: 3,
            priority: 13,
            size: 5,
            ..job
        },
        b"end",
    ));
    third.extend(frame(b"default", buried, b"a\0\xffb"));
    run(1, &first, 2, &empty, 1, "seen {1, 11, [97, 0, 255, 98]}");
    run(1, &first, 2, &second, 1, "seen {1, 17, [97, 0, 255, 98]}");
    run(1, &first, 2, &second, 2, "seen {2, 12, []}");
    run(2, &second, 3, &third, 1, "seen {3, 17, [97, 0, 255, 98]}");
    run(2, &second, 3, &third, 2, "seen {2, 12, []}");
    run(2, &second, 3, &third, 3, "seen {3, 13, [101, 110, 100]}");
    run(2, &second, 3, &empty, 1, "missing {}");
    run(
        3,
        &first,
        987,
        &third,
        1,
        "seen {987, 17, [97, 0, 255, 98]}",
    );
    let mut old = 5u32.to_le_bytes().to_vec();
    old.extend(legacy_frame(
        b"default",
        Record {
            ttr: 45_000_000,
            ..job
        },
        b"a\0\xffb",
    ));
    run(8, &old, 9, &second, 1, "seen {8, 17, [97, 0, 255, 98]}");
    run(8, &old, 9, &third, 1, "seen {9, 17, [97, 0, 255, 98]}");
    let mut change = empty.clone();
    change.extend(frame(b"", Record { state: 0, ..job }, b""));
    run(8, &old, 91, &change, 1, "missing {}");
    change.extend(frame(b"default", other, b""));
    run(8, &old, 91, &change, 2, "seen {91, 12, []}");
    run(8, &old, 91, &change, 1, "missing {}");
    run(91, &first, 92, &[0], 1, "rejected {2}");
    run(91, &[0], 92, &second, 1, "rejected {1}");
    beanstalkd::check_cases("tests/beanstalkd/replay_pair.rails", &cases, 15);
}

#[test]
fn a_recovered_job_report_gives_the_file_holding_its_payload() {
    let mut cases = String::new();
    let mut data = 5u32.to_le_bytes().to_vec();
    let first = Record {
        id: 1,
        priority: 1,
        delay: 2_000_000,
        ttr: 3_000_000,
        size: 6,
        created: 1_000_000,
        deadline: 3_000_000,
        counts: [0; 5],
        state: 4,
    };
    let second = Record {
        id: 2,
        priority: 4,
        delay: 3_000_000,
        ttr: 2_000_000,
        size: 3,
        deadline: 4_000_000,
        ..first
    };
    data.extend(legacy_frame(b"test", first, b"test"));
    data.extend(legacy_frame(b"test", second, b"x"));
    let mut document = |bytes: &[u8], file: u32, id: u64, now: i64, text: String| {
        let header = format!("OK {}\r\n", text.len());
        writeln!(cases,"//! run report(\"test\", {bytes:?}, {file}, {id}, {now}) => done reply {{{:?}, {:?}, [13, 10]}}",header.as_bytes(),text.as_bytes()).unwrap();
    };
    for file in [1, 97, 2_147_483_647] {
        for (now, id, pri, age, delay, ttr, left, state) in [
            (1_500_000_000i64, 1, 1, 0, 2, 3, 1, "delayed"),
            (3_000_000_000, 1, 1, 2, 2, 3, 0, "ready"),
            (1_500_000_000, 2, 4, 0, 3, 2, 2, "delayed"),
            (3_000_000_000, 2, 4, 2, 3, 2, 1, "delayed"),
        ] {
            document(
                &data,
                file,
                id,
                now,
                format!(
                    "---\nid: {id}\ntube: \"test\"\nstate: {state}\npri: {pri}\nage: {age}\ndelay: {delay}\nttr: {ttr}\ntime-left: {left}\nfile: {file}\nreserves: 0\ntimeouts: 0\nreleases: 0\nburies: 0\nkicks: 0\n"
                ),
            );
        }
    }
    let mut current = 7u32.to_le_bytes().to_vec();
    current.extend(frame(
        b"test",
        Record {
            delay: 2_000_000_000,
            ttr: 3_000_000_000,
            created: 1_000_000_000,
            deadline: 3_000_000_000,
            ..first
        },
        b"test",
    ));
    let update = Record {
        priority: 17,
        delay: 0,
        ttr: 3_000_000_000,
        size: 6,
        created: 1_000_000_000,
        deadline: 0,
        counts: [1, 0, 0, 1, 0],
        state: 3,
        ..first
    };
    current.extend(frame(b"", update, b""));
    document(&current,73,1,3_000_000_000,
        "---\nid: 1\ntube: \"test\"\nstate: buried\npri: 17\nage: 2\ndelay: 0\nttr: 3\ntime-left: 0\nfile: 73\nreserves: 1\ntimeouts: 0\nreleases: 0\nburies: 2\nkicks: 0\n".to_string());
    writeln!(
        cases,
        "//! run report(\"test\", {data:?}, 1, 3, 0) => done missing {{}}"
    )
    .unwrap();
    writeln!(
        cases,
        "//! run report(\"default\", {data:?}, 1, 1, 0) => done rejected {{}}"
    )
    .unwrap();
    current.pop();
    writeln!(
        cases,
        "//! run report(\"test\", {current:?}, 1, 1, 0) => done rejected {{}}"
    )
    .unwrap();
    beanstalkd::check_cases("tests/beanstalkd/replay_report.rails", &cases, 16);
}

#[test]
fn a_server_snapshot_freezes_all_five_file_fields() {
    check_replay("log_stats", include_str!("beanstalkd/log_stats.rails"), 11);
}

#[test]
fn the_directory_scan_distinguishes_writer_hints_from_segments_to_read() {
    let mut cases = String::new();
    for number in [
        0u32,
        1,
        2,
        9,
        10,
        99,
        1_000_000_001,
        2_147_483_646,
        2_147_483_647,
    ] {
        for prefix in [
            "", "0", "00", "+", " ", " \t+", "\t+", "\n", "\x0b", "\x0c", "\r",
        ] {
            let name = format!("binlog.{prefix}{number}");
            let outcome = if prefix.is_empty() { "segment" } else { "hint" };
            writeln!(
                cases,
                "//! run scan({:?}) => done {outcome} {{{number}}}",
                name.as_bytes(),
            )
            .unwrap();
        }
    }
    for suffix in ["-0", " -00", "+00"] {
        let name = format!("binlog.{suffix}");
        writeln!(
            cases,
            "//! run scan({:?}) => done hint {{0}}",
            name.as_bytes()
        )
        .unwrap();
    }
    for suffix in [
        "-1",
        " -9",
        "2147483648",
        "21474836480",
        "+21474836497",
        "021474836480",
        "0002147483648",
        "+4294967296",
        "18446744073709551616",
        "999999999999999999990",
        &"8".repeat(248),
    ] {
        let name = format!("binlog.{suffix}");
        writeln!(
            cases,
            "//! run scan({:?}) => done unsupported {{}}",
            name.as_bytes()
        )
        .unwrap();
    }
    for i in 0..=7 {
        writeln!(
            cases,
            "//! run scan({:?}) => done other {{}}",
            &b"binlog."[..i]
        )
        .unwrap();
    }
    for name in [
        &b"binlog.9 "[..],
        b"binlog.9.tmp",
        b"xbinlog.9",
        b"Binlog.3",
        b"binlog.-",
        b"binlog.+",
        b"binlog. \t",
        b"binlog.  + 1",
        b"binlog.++1",
        b"binlog.9+",
        b"binlog.9\n",
        b"binlog.99\0",
        b"binlog.99999999999999999999.tmp",
        b"binlog.\x089",
        b"binlog.\x0e9",
        b"binlog./",
        b"binlog.:",
        b"binlog.\xff",
        b"binlo\xfe.3",
        b"binlog.1.1",
        b"binlog.-1x",
        b"binlog.2 0",
        b"binlog.0x2",
    ] {
        writeln!(cases, "//! run scan({name:?}) => done other {{}}").unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_name.rails", &cases, 144);
}

#[test]
fn an_interrupted_burial_keeps_the_job_until_the_first_byte_is_replaced() {
    let mut cases = String::new();
    let job = Record {
        id: 1,
        priority: 11,
        size: 6,
        ..SAMPLE
    };
    let mut prefix = 7u32.to_le_bytes().to_vec();
    prefix.extend(frame(b"default", job, b"a\0\xffb"));
    let change = frame(
        b"",
        Record {
            priority: 91,
            state: 3,
            ..job
        },
        b"",
    );
    let later = Record { id: 2, ..job };
    let next = frame(b"default", later, b"cdef");
    assert_eq!((prefix.len(), change.len(), next.len()), (101, 84, 97));
    // The writer replaces 255 in the first byte last. A start after any cut
    // before that ends this file at the last whole record.
    let kept = "done read {101, 1, 2, 11, [97, 0, 255, 98]}";
    for record in [&change, &next] {
        for n in 1..=record.len() {
            let mut bytes = prefix.clone();
            bytes.extend(&record[..n]);
            bytes.resize(101 + record.len() + 9, 0);
            bytes[101] = 255;
            writeln!(cases, "//! run play({bytes:?}, 4) => {kept}").unwrap();
        }
    }
    // Any other length over 200 is damage, and so is 255 in version 5.
    for first in [201, 254] {
        let mut bytes = prefix.clone();
        bytes.extend(&change);
        bytes[101] = first;
        writeln!(
            cases,
            "//! run after_error({bytes:?}) => done retained {{101, 11, [97, 0, 255, 98]}}"
        )
        .unwrap();
    }
    cases.push_str("//! run play([5, 0, 0, 0, 255, 0, 0, 0, 0, 0, 0, 0], 4) => done invalid {4}\n");
    writeln!(
        cases,
        "//! run after_error({prefix:?}) => done loaded {{101}}"
    )
    .unwrap();
    prefix.extend(change);
    writeln!(
        cases,
        "//! run after_error({prefix:?}) => done loaded {{185}}"
    )
    .unwrap();
    writeln!(
        cases,
        "//! run play({prefix:?}, 4) => done read {{185, 1, 2, 91, [97, 0, 255, 98]}}"
    )
    .unwrap();
    // The first record of a file can be the unfinished one.
    for bytes in [&[7, 0, 0, 0, 255][..], &[7, 0, 0, 0, 255, 0, 0, 0, 9]] {
        writeln!(
            cases,
            "//! run play({bytes:?}, 4) => done read {{4, 0, 1, 0, []}}"
        )
        .unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/replay_segment.rails", &cases, 189);
}

#[test]
fn refilling_a_header_replaces_every_byte_or_leaves_it_alone() {
    fn header(name: &[u8], record: Record) -> Vec<u8> {
        let mut bytes = (name.len() as u32).to_le_bytes().to_vec();
        bytes.extend(name);
        bytes.extend(record.bytes());
        bytes
    }
    let mut cases = String::new();
    let mut fill =
        |old: &[u8], record: Record, short: bool, name: &str, body: &[u8], valid: bool| {
            let end = if valid {
                let bytes = header(if short { b"" } else { name.as_bytes() }, record);
                format!("written {{{bytes:?}}}")
            } else {
                format!("invalid {{{old:?}}}")
            };
            writeln!(
                cases,
                "//! run refill({old:?}, {}, {}, {}, {short}, {name:?}, {body:?}) => done {end}",
                record.id, record.size, record.state
            )
            .unwrap();
        };
    let long = header(&[b'q'; 200], Record { id: 2, ..SAMPLE });
    for old in [&[][..], &[255], &header(b"", SAMPLE), &long] {
        for state in 0..=4 {
            fill(old, Record { state, ..SAMPLE }, true, "-x", b"", true);
        }
        fill(old, SAMPLE, false, "default", b"\xff\0abc", true);
        fill(old, Record { size: 2, ..SAMPLE }, false, "x", b"", true);
        fill(old, SAMPLE, false, &"z".repeat(200), b"abcde", true);
    }
    for bad in invalid_fields()
        .into_iter()
        .chain([Record { id: 0, ..SAMPLE }])
    {
        for short in [false, true] {
            fill(&long, bad, short, "x", b"abcde", false);
        }
    }
    for name in ["", "-x", "x y", "x:y", "♬", &"z".repeat(201)] {
        fill(&long, SAMPLE, false, name, b"abcde", false);
    }
    fill(&long, SAMPLE, false, "abc", b"abcd", false);
    fill(
        &long,
        Record { state: 0, ..SAMPLE },
        false,
        "x",
        b"abcde",
        false,
    );
    beanstalkd::check_cases("tests/beanstalkd/log_frame.rails", &cases, 54);
}

#[test]
fn log_space_separates_new_reservations_from_bytes_written() {
    check_replay("log_space", include_str!("beanstalkd/log_space.rails"), 31);
}

#[test]
fn one_log_file_separates_occupied_reserved_and_free_bytes() {
    check_replay(
        "log_capacity",
        include_str!("beanstalkd/log_capacity.rails"),
        106,
    );
}

#[test]
fn moving_a_reservation_conserves_space_and_leaves_both_write_positions_alone() {
    check_replay(
        "log_transfer",
        include_str!("beanstalkd/log_transfer.rails"),
        63,
    );
}

#[test]
fn log_alignment_uses_the_whole_partial_record_or_asks_for_another_file() {
    let mut cases = String::new();
    // With four bytes used at the tail both transfers could fit. Completing
    // the record in the first file has priority, including an exact fit.
    for partial in 1..84 {
        let missing = 84 - partial;
        let held = 227 + 84 + partial;
        let exact = 1024 - (227 + 168);
        for (used, last, reserved, due, first, left, right) in [
            (exact, 4, missing, 227, held, 395, 0),
            (exact - 1, 4, 84, 227, held, 395, partial),
            (exact + 1, 4, missing, 227, held, 311, 84),
            (exact, 4, missing - 1, 227, held, 311, 83),
            (1024 - partial, 1024 - partial, 0, 0, partial, 0, partial),
        ] {
            writeln!(
                cases,
                "//! run align(1024, {used}, {first}, {last}, {reserved}, {due}) => done aligned {{{used}, {left}, {last}, {right}}}"
            ).unwrap();
        }
        let last = 1025 - partial;
        writeln!(
            cases,
            "//! run align(1024, {exact}, {held}, {last}, 0, 227) => done need_file {{{partial}, {exact}, {held}, {last}, 0}}"
        ).unwrap();
    }
    for (size, a, x, b, y, due, end) in [
        (4, 4, 0, 4, 0, 0, "aligned"),
        (4096, 2578, 1512, 4, 84, 0, "aligned"),
        (4096, 4, 227, 4, 0, 227, "aligned"),
        (4096, 4, 311, 8, 1, 227, "aligned"),
        (4096, 4, 227, 4, 0, 143, "aligned"),
        (4096, 4, 226, 4, 84, 227, "inconsistent"),
        (4096, 3, 84, 4, 0, 0, "inconsistent"),
        (4096, 4, 84, 3, 0, 0, "inconsistent"),
        (4096, 4, 1, 4096, 1, 0, "inconsistent"),
        (4096, 4096, 1, 4, 84, 0, "inconsistent"),
        (4096, 4, 84, 4, u32::MAX, 0, "inconsistent"),
        (4096, 4, 84, 4, 0, u32::MAX, "inconsistent"),
    ] {
        writeln!(
            cases,
            "//! run align({size}, {a}, {x}, {b}, {y}, {due}) => done {end} {{{a}, {x}, {b}, {y}}}"
        )
        .unwrap();
    }
    beanstalkd::check_cases("tests/beanstalkd/log_align.rails", &cases, 510);
}

#[test]
fn a_full_charge_can_skip_the_current_writer_more_than_once() {
    check_replay("log_step", include_str!("beanstalkd/log_step.rails"), 26);
}

#[test]
fn the_current_writer_books_a_whole_charge_or_keeps_its_counts() {
    check_replay("log_plan", include_str!("beanstalkd/log_plan.rails"), 90);
}

#[test]
fn book_then_write_keeps_the_open_files_in_order_across_repeated_advances() {
    check_replay("log_model", include_str!("beanstalkd/log_model.rails"), 56);
}

#[test]
fn recovery_orders_file_numbers_once_and_keeps_hints_out_of_the_list() {
    check_replay("log_order", include_str!("beanstalkd/log_order.rails"), 85);
}

#[test]
fn a_full_record_in_the_shared_replay_order_must_keep_its_first_tube_and_links() {
    check_replay("log_jobs", include_str!("beanstalkd/log_jobs.rails"), 25);
}

#[test]
fn short_records_keep_the_global_order_or_release_exactly_one_job_slot() {
    check_replay("log_walk", include_str!("beanstalkd/log_walk.rails"), 35);
}

#[test]
fn a_new_log_job_chooses_a_tube_but_a_live_job_keeps_its_first_name() {
    check_replay("log_names", include_str!("beanstalkd/log_names.rails"), 88);
}

#[test]
fn a_short_record_follows_the_job_and_only_its_last_deletion_releases_a_name() {
    check_replay(
        "log_change",
        include_str!("beanstalkd/log_change.rails"),
        47,
    );
}

#[test]
fn every_live_job_enters_its_own_queue_once_before_recovered_tubes_are_published() {
    check_replay(
        "log_finish",
        include_str!("beanstalkd/log_finish.rails"),
        32,
    );
}

#[test]
fn a_damaged_book_gives_no_queue_even_where_nothing_else_reads_the_part() {
    check_replay(
        "rebuild_damage",
        include_str!("beanstalkd/rebuild_damage.rails"),
        9,
    );
}

#[test]
fn a_group_without_files_and_a_job_without_a_tube_are_inconsistent() {
    check_replay(
        "writer_damage",
        include_str!("beanstalkd/writer_damage.rails"),
        5,
    );
}

#[test]
fn named_segments_keep_the_first_tube_and_report_the_first_unread_frame() {
    let mut cases = String::new();
    let mut test = |bytes: &[u8], limit: u32, damage: u8, end: &str| {
        writeln!(
            cases,
            "//! run play({bytes:?}, {limit}, {damage}) => done {end}"
        )
        .unwrap();
    };
    let expected = |used: usize, next: u64, names: &[u8], jobs: &[u64], bodies: &[u8]| {
        format!("read {{{used}, {next}, {names:?}, {jobs:?}, {bodies:?}}}")
    };
    let empty = expected(4, 1, b"default\0", &[], &[]);
    for n in 0..4 {
        test(&[7, 0, 0][..n], 2, 0, "incomplete {0}");
    }
    for n in [0_u32, 4, 6, 8, 0x10005, u32::MAX] {
        test(&n.to_le_bytes(), 2, 0, &format!("unsupported {{{n}}}"));
    }
    for version in [5_u32, 7] {
        let v = version.to_le_bytes().to_vec();
        let encode = if version == 5 { legacy_frame } else { frame };
        let record = Record {
            id: 1,
            priority: 19,
            size: 4,
            created: 0,
            delay: 0,
            ttr: if version == 5 {
                13_000_000
            } else {
                13_000_000_000
            },
            deadline: if version == 5 { 99 } else { 99_000 },
            ..SAMPLE
        };
        let red = encode(b"red", record, b"A\0");
        let later = Record {
            id: 7,
            priority: 17,
            state: 2,
            ..record
        };
        let blue = encode(b"blue", later, &[0, 255]);
        let short = |r| encode(b"", r, b"");
        let mut bytes = v.clone();
        for n in [0, 1, 3, 7, 12, 83, 84, 85, 124] {
            let mut padded = v.clone();
            padded.resize(4 + n, 0);
            test(&padded, 2, 0, &empty);
            if matches!(n, 1 | 3 | 12 | 83) {
                padded[3 + n] = 1;
                test(&padded, 2, 0, "incomplete {4}");
            }
        }
        let mut gap = v.clone();
        gap.extend(short(later));
        test(&gap, 2, 0, &expected(gap.len(), 1, b"default\0", &[], &[]));
        let mut stale = v.clone();
        stale.extend(short(record));
        test(&stale, 2, 2, "stale {}");
        bytes.extend(&red);
        let one = expected(bytes.len(), 2, b"default\0red\0", &[1, 2, 19, 1], b"A\0");
        test(&bytes, 2, 0, &one);
        test(&bytes, 1, 0, "too_big {4}");
        test(&bytes, 2, 1, "stale {}");
        for n in [1, red.len() - 4, red.len() - 2, red.len() - 1] {
            test(&bytes[..4 + n], 2, 0, "incomplete {4}");
        }
        let start = bytes.len();
        for n in [1, blue.len() - 4, blue.len() - 2, blue.len() - 1] {
            let mut data = bytes.clone();
            data.extend(&blue[..n]);
            test(&data, 2, 0, &format!("incomplete {{{start}}}"));
        }
        let mut bad = blue.clone();
        *bad.last_mut().unwrap() = 0;
        for tail in [
            bad,
            encode(b"-bad", later, b"\0B"),
            encode(b"blue", Record { state: 5, ..later }, b"\0B"),
            encode(b"blue", Record { ttr: 0, ..later }, b"\0B"),
            encode(b"other", Record { size: 3, ..record }, b"F"),
            short(Record { size: 3, ..record }),
            short(Record { ttr: 0, ..record }),
        ] {
            let mut data = bytes.clone();
            data.extend(tail);
            test(&data, 2, 0, &format!("invalid {{{start}}}"));
        }
        let mut big = bytes.clone();
        big.extend(encode(b"blue", Record { size: 5, ..later }, b"BIG"));
        test(&big, 2, 0, &format!("too_big {{{start}}}"));
        // An unfinished record ends a file that the port wrote.
        let mut torn = bytes.clone();
        torn.extend(&blue);
        torn[start] = 255;
        if version == 7 {
            test(&torn, 2, 0, &one);
        } else {
            test(&torn, 2, 0, &format!("invalid {{{start}}}"));
        }
        bytes.extend(blue);
        let names = b"default\0red\0blue\0";
        test(
            &bytes,
            2,
            0,
            &expected(
                bytes.len(),
                8,
                names,
                &[1, 2, 19, 1, 7, 3, 17, 1],
                &[65, 0, 0, 255],
            ),
        );
        bytes.extend(encode(
            b"green",
            Record {
                priority: 3,
                state: 3,
                ..record
            },
            b"C\0",
        ));
        bytes.extend(short(Record { state: 4, ..later }));
        let pair = expected(
            bytes.len(),
            8,
            names,
            &[1, 2, 3, 3, 7, 3, 17, 4],
            &[67, 0, 0, 255],
        );
        test(&bytes, 2, 0, &pair);
        for n in [1, 12, 83, 84, 85, 86, 120] {
            let mut padded = bytes.clone();
            padded.resize(bytes.len() + n, 0);
            test(&padded, 2, 0, &pair);
        }
        bytes.extend(short(Record { state: 0, ..record }));
        test(
            &bytes,
            2,
            0,
            &expected(
                bytes.len(),
                8,
                b"default\0blue\0",
                &[7, 3, 17, 4],
                &[0, 255],
            ),
        );
        bytes.extend(short(Record { state: 0, ..record }));
        bytes.extend(encode(b"gold", Record { id: 9, ..record }, b"\0D"));
        test(
            &bytes,
            2,
            0,
            &expected(
                bytes.len(),
                10,
                b"default\0blue\0gold\0",
                &[7, 3, 17, 4, 9, 2, 19, 1],
                &[0, 255, 0, 68],
            ),
        );
    }
    beanstalkd::check_cases("tests/beanstalkd/log_segments.rails", &cases, 102);
}

#[test]
fn startup_counts_whole_job_reservations_before_opening_any_writer() {
    check_replay(
        "log_preallocate",
        include_str!("beanstalkd/log_preallocate.rails"),
        219,
    );
}

#[test]
fn restart_builds_a_private_queue_and_reserves_only_live_jobs() {
    check_replay(
        "log_resume",
        include_str!("beanstalkd/log_resume.rails"),
        116,
    );
}

#[test]
fn startup_reserves_only_whole_short_records_within_the_planned_range() {
    check_replay(
        "log_initial",
        include_str!("beanstalkd/log_initial.rails"),
        506,
    );
}

#[test]
fn live_and_removed_jobs_encode_their_actual_state_and_deadline() {
    check_replay("log_job", include_str!("beanstalkd/log_job.rails"), 80);
}

#[test]
fn log_capture_tracks_the_live_ticket_and_its_tube_through_reuse() {
    check_replay(
        "log_capture",
        include_str!("beanstalkd/log_capture.rails"),
        64,
    );
}

#[test]
fn restarting_from_live_records_preserves_the_body_source_and_drops_the_lease() {
    check_replay(
        "log_roundtrip",
        include_str!("beanstalkd/log_roundtrip.rails"),
        73,
    );
}

#[test]
fn count_only_files_that_exist_and_keep_the_current_writer() {
    check_replay(
        "log_retained",
        include_str!("beanstalkd/log_retained.rails"),
        240,
    );
}

#[test]
fn a_full_record_replaces_all_live_bytes_previously_charged_to_its_job() {
    check_replay("log_usage", include_str!("beanstalkd/log_usage.rails"), 144);
}

#[test]
fn the_jobs_in_the_log_stand_in_the_order_of_their_last_full_record() {
    check_replay(
        "log_living",
        include_str!("beanstalkd/log_living.rails"),
        184,
    );
}

/// The model knows the length of each record in its file and nothing else.
#[test]
fn a_replay_charges_each_job_with_its_last_full_record_and_what_follows_it() {
    let mut cases = String::new();
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut draw = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let (mut moved, mut grown, mut gone, mut ignored) = (0, 0, 0, 0);
    for case in 0..64 {
        let mut jobs: Vec<(u64, u64)> = Vec::new();
        let mut files = Vec::new();
        for version in [case & 1, case >> 1 & 1].map(|old| 7 - 2 * old) {
            let encode = if version == 5 { legacy_frame } else { frame };
            let mut file = (version as u32).to_le_bytes().to_vec();
            for _ in 0..draw(10) {
                let id = 1 + draw(4);
                let body = vec![b'x'; 5 * id as usize];
                let record = Record {
                    id,
                    delay: 0,
                    ttr: 3_000 * if version == 5 { 1_000 } else { 1_000_000 },
                    size: body.len() as u32 + 2,
                    created: 7,
                    deadline: 0,
                    state: [1, 3][draw(2) as usize],
                    ..SAMPLE
                };
                let at = jobs.iter().position(|job| job.0 == id);
                let bytes = match draw(5) {
                    0 | 1 => {
                        let name = [&b"a"[..], b"blue", b"longer-name"][draw(3) as usize];
                        let bytes = encode(name, record, &body);
                        moved += usize::from(at.is_some_and(|at| at + 1 < jobs.len()));
                        at.map(|at| jobs.remove(at));
                        jobs.push((id, bytes.len() as u64));
                        bytes
                    }
                    2 | 3 => {
                        let bytes = encode(b"", record, b"");
                        match at {
                            Some(at) => jobs[at].1 += bytes.len() as u64,
                            None => ignored += 1,
                        }
                        grown += usize::from(at.is_some());
                        bytes
                    }
                    _ => {
                        gone += usize::from(at.is_some());
                        at.map(|at| jobs.remove(at));
                        encode(b"", Record { state: 0, ..record }, b"")
                    }
                };
                file.extend(bytes);
            }
            files.push(file);
        }
        let (ids, bytes): (Vec<_>, Vec<_>) = jobs.into_iter().unzip();
        let total: u64 = bytes.iter().sum();
        writeln!(
            cases,
            "//! run charged({:?}, {:?}) => done seen {{{ids:?}, {bytes:?}, {total}}}",
            files[0], files[1]
        )
        .unwrap();
    }
    // What the sequences reach, so that no change to them leaves a rule out.
    assert!(moved > 20 && grown > 40 && gone > 20 && ignored > 10);
    beanstalkd::check_cases("tests/beanstalkd/log_charged.rails", &cases, 64);
}

#[test]
fn the_log_allows_only_the_copies_paid_for_by_files_and_live_jobs() {
    check_replay(
        "log_budget",
        include_str!("beanstalkd/log_budget.rails"),
        315,
    );
}
