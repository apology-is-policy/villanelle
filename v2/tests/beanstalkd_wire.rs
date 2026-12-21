//! The port's command window. Each run is held to a byte count, including
//! the delimiter, so consuming even one byte of the next frame fails.
use std::fmt::Write;
use villanelle_v2::{check, script, surface};

const WIRE: &str = "applications/beanstalkd/wire.rails";

#[path = "support/beanstalkd.rs"]
mod beanstalkd;
use beanstalkd::check_cases;

#[test]
fn command_window_preserves_a_split_delimiter_and_the_next_frame() {
    let mut cases = String::new();
    let mut frame = |bytes: &[u8], discarding: bool, end: &str| {
        writeln!(
            cases,
            "//! run command_line({bytes:?}, {discarding}) => done {end}"
        )
        .unwrap();
    };

    let line = b"put 0 0 1 4\r\n";
    for split in 0..line.len() {
        frame(&line[..split], false, "incomplete {}");
    }
    frame(line, false, "line {13}");
    frame(b"put 0 0 1 4\r\n\0\r\n\xff\r\nquit\r\n", false, "line {13}");
    frame(b"\r\nquit\r\n", false, "line {2}");
    frame(b"stats\r\nquit\r\n", false, "line {7}");
    for bad in [0, 10, 13] {
        frame(&[bad, b'x', 13, 10, b'q'], false, "bad_format {4}");
    }
    frame(b"\r\r\n", false, "bad_format {3}");

    // Upstream testserv.c, cttest_longest_command.
    let longest = format!("pause-tube {} 4294967295\r\n", "a".repeat(200));
    assert_eq!(longest.len(), 224);
    frame(&longest.as_bytes()[..223], false, "incomplete {}");
    frame(&longest.as_bytes()[1..], false, "line {223}");
    frame(longest.as_bytes(), false, "line {224}");
    frame(
        format!("{longest}stats\r\n").as_bytes(),
        false,
        "line {224}",
    );

    // One byte too many. The first window ends in CR. Even when it
    // arrives alone again, keep it and the discard mode until LF.
    let over = format!("x{longest}");
    frame(&over.as_bytes()[..224], false, "discard {223}");
    frame(over.as_bytes(), false, "discard {223}");
    frame(&over.as_bytes()[223..224], true, "incomplete {}");
    frame(&over.as_bytes()[223..], true, "bad_format {2}");

    // cttest_too_long_commandline. Feed the retained suffix after each
    // discard, then resume with the put and its one-byte binary body.
    let input = format!("{}\r\nput 0 0 1 1\r\nA\r\n", "a".repeat(500));
    let bytes = input.as_bytes();
    frame(bytes, false, "discard {223}");
    frame(&bytes[223..], true, "discard {223}");
    frame(&bytes[446..], true, "bad_format {56}");
    frame(&bytes[502..], false, "line {13}");
    assert_eq!(&bytes[515..], b"A\r\n");
    check_cases(WIRE, &cases, 33);
}

#[test]
fn decimal_fields_stop_at_a_space_and_reject_overflow() {
    let mut cases = String::new();
    let mut field = |control: &str, input: &str, start: usize, end: &str| {
        let bytes = input.as_bytes();
        writeln!(cases, "//! run {control}({bytes:?}, {start}) => done {end}").unwrap();
    };
    for width in ["decimal", "decimal32"] {
        for bad in [
            "", "  ", "-1", "+1", "1a", "1\t", " 1\0", "/1", "1:", "１２",
        ] {
            field(width, bad, 0, "bad_format {}");
        }
        field(width, "0", 0, "number {0, 1}");
        field(width, "9", 1, "bad_format {}");
        field(width, "0", 2, "bad_format {}");
        field(width, "put  0042 93", 4, "number {42, 9}");
        field(width, "put  0042 93", 9, "number {93, 12}");
        field(width, "4294967295", 0, "number {4294967295, 10}");
        field(width, "18446744073709551616", 0, "bad_format {}");
        field(width, "20000000000000000000", 0, "bad_format {}");
        field(width, &"9".repeat(200), 0, "bad_format {}");
    }
    field("decimal", "4294967296", 0, "number {4294967296, 10}");
    field("decimal32", "4294967296", 0, "bad_format {}");
    field(
        "decimal",
        "18446744073709551615 ",
        0,
        "number {18446744073709551615, 20}",
    );
    field(
        "decimal",
        &format!("{}7", "0".repeat(199)),
        0,
        "number {7, 200}",
    );
    check_cases(WIRE, &cases, 42);
}

#[test]
fn tube_names_follow_the_protocol_at_every_byte_and_at_both_limits() {
    let mut cases = String::new();
    let mut field = |bytes: &[u8], start: usize, expected: Option<(&str, usize)>| {
        let end = match expected {
            Some((name, pos)) => format!("name {{\"{name}\", {pos}}}"),
            None => "bad_format {}".to_string(),
        };
        writeln!(cases, "//! run tube_name({bytes:?}, {start}) => done {end}").unwrap();
    };

    for byte in 0u8..=255 {
        let allowed = byte.is_ascii_alphanumeric() || b"-+/;.$_()".contains(&byte);
        let name = char::from(byte).to_string();
        field(&[byte], 0, (allowed && byte != b'-').then_some((&name, 1)));
        let pair = format!("A{name}");
        let expected = if byte == b' ' {
            Some(("A", 1))
        } else {
            allowed.then_some((pair.as_str(), 2))
        };
        field(&[b'A', byte], 0, expected);
    }
    field(b"", 0, None);
    field(b"use ", 4, None);
    field(b"use ", 5, None);
    field(b"use -a", 4, None);
    field(b"pause-tube a-b 42", 11, Some(("a-b", 14)));
    let longest = "0123456789".repeat(20);
    field(longest.as_bytes(), 0, Some((&longest, 200)));
    field(format!("use {longest}Z").as_bytes(), 4, None);
    field(
        format!("pause-tube {longest} 4294967295").as_bytes(),
        11,
        Some((&longest, 211)),
    );
    check_cases(WIRE, &cases, 520);
}

#[test]
fn all_commands_distinguish_bad_fields_from_an_unknown_verb() {
    let mut cases = String::new();
    let mut command = |line: &[u8], end: &str| {
        writeln!(cases, "//! run parse({line:?}) => done {end}").unwrap();
    };
    let bad = "bad_format {}";
    let unknown = "unknown_command {}";
    let valid = [
        ("put 1 2 3 4", "put {1, 2, 3, 4}"),
        ("use ruby", "use_tube {\"ruby\"}"),
        ("watch a_b", "watch {\"a_b\"}"),
        ("ignore default", "ignore {\"default\"}"),
        ("pause-tube jobs 42", "pause_tube {\"jobs\", 42}"),
        ("reserve", "reserve {}"),
        ("reserve-with-timeout 0", "reserve_with_timeout {0}"),
        ("reserve-job 23", "reserve_job {23}"),
        ("delete 81", "delete {81}"),
        ("release 42 3 19", "release {42, 3, 19}"),
        ("bury 7 12", "bury {7, 12}"),
        ("touch 0001", "touch {1}"),
        ("peek 11", "peek {11}"),
        ("peek-ready", "peek_ready {}"),
        ("peek-delayed", "peek_delayed {}"),
        ("peek-buried", "peek_buried {}"),
        ("kick 3", "kick {3}"),
        ("kick-job 2", "kick_job {2}"),
        ("stats", "stats {}"),
        ("stats-job 14", "stats_job {14}"),
        ("stats-tube main", "stats_tube {\"main\"}"),
        ("list-tubes", "list_tubes {}"),
        ("list-tube-used", "list_tube_used {}"),
        ("list-tubes-watched", "list_tubes_watched {}"),
        ("quit", "quit {}"),
    ];
    for (line, end) in valid {
        command(line.as_bytes(), end);
        command(format!("{line} extra").as_bytes(), bad);
        if let Some((verb, _)) = line.split_once(' ') {
            command(verb.as_bytes(), bad);
        }
    }
    for malformed in [
        "put -1 0 100 1",
        "put 512 -1 100 0",
        "put 0 0 x 1",
        "put 0 0 1 10b",
        "put 4294967296 0 1 0",
        "put 0 0 0 4294967296",
        "put 1 2 3",
        "delete 18446744073709551616",
        "reserve-with-timeout 2147483648",
        "release 111foo",
        "release 18446744073709551615 abc 1",
        "release 18446744073709551615 1 abc",
        "kick-job 111a",
        "bury 111abc 2",
        "bury 111 222abc",
        "peek foo111",
        "touch 111a",
        "stats-job 111ABC",
        "use -jobs",
        "watch x:",
        "pause-tube jobs",
        "pause-tube jobs -1",
        "kick +1",
        "kick 4294967296",
        "kick 4294967297",
        "ignore  jobs",
    ] {
        command(malformed.as_bytes(), bad);
    }
    command(b"kick 4294967295", "kick {4294967295}");
    command(
        b"touch  18446744073709551615",
        "touch {18446744073709551615}",
    );
    command(
        b"reserve-with-timeout 2147483647",
        "reserve_with_timeout {2147483647}",
    );
    command(b"put 4294967295 0 0 1", "put {4294967295, 0, 0, 1}");
    let tube = "a".repeat(200);
    command(
        format!("pause-tube {tube} 4294967295").as_bytes(),
        &format!("pause_tube {{\"{tube}\", 4294967295}}"),
    );
    command(format!("use {tube}Z").as_bytes(), bad);
    for line in [
        b"".as_slice(),
        b"no-such-command",
        b"reserveX",
        b"STATS",
        b"\xff",
        b" stats",
    ] {
        command(line, unknown);
    }
    check_cases("applications/beanstalkd/commands.rails", &cases, 104);
}

#[test]
fn put_bodies_use_the_declared_size_and_drain_oversize_frames() {
    let mut cases = String::new();
    let mut body = |bytes: &[u8], size: u32, limit: u32, end: &str| {
        writeln!(
            cases,
            "//! run job_body({bytes:?}, {size}, {limit}) => done {end}"
        )
        .unwrap();
    };
    let input = b"\0\xff\r\nB\r\nquit\r\n";
    for split in 0..7 {
        body(
            &input[..split],
            5,
            5,
            &format!("incomplete {{{}}}", 7 - split),
        );
    }
    body(&input[..7], 5, 5, "body {[0, 255, 13, 10, 66], 7}");
    body(input, 5, 5, "body {[0, 255, 13, 10, 66], 7}");
    body(b"\r\nquit\r\n", 0, 0, "body {[], 2}");
    body(b"A\r\n", 1, 65535, "body {[65], 3}");
    body(b"Ax\nquit\r\n", 1, 5, "expected_crlf {3}");
    body(b"A\rxquit\r\n", 1, 5, "expected_crlf {3}");
    body(b"\n\r", 0, 5, "expected_crlf {2}");
    body(b"A\r", 1, 0, "discard {1}");
    body(b"Axxquit\r\n", 1, 0, "job_too_big {3}");
    body(input, 5, 4, "job_too_big {7}");
    body(&input[..3], 5, 4, "discard {4}");
    body(&[], 65535, 65535, "incomplete {65537}");
    body(&[], 65536, 65535, "discard {65538}");
    body(&[], 1073741824, 1073741824, "incomplete {1073741826}");
    body(&[], 1073741825, 1073741824, "discard {1073741827}");
    body(&[], u32::MAX, 65535, "discard {4294967297}");
    body(&[], 0, 1073741825, "invalid_limit {}");

    // Continue the split oversize frame. The CR LF inside the body
    // is not a delimiter. No command byte enters the discarded prefix.
    for (bytes, left, end) in [
        (&input[3..6], 4u64, "discard {1}"),
        (&input[6..], 1, "job_too_big {1}"),
        (&input[3..], 4, "job_too_big {4}"),
        (&input[3..7], 4, "job_too_big {4}"),
        (&input[..2], 4294967297, "discard {4294967295}"),
        (&input[..0], 1, "discard {1}"),
    ] {
        writeln!(cases, "//! run skip_body({bytes:?}, {left}) => done {end}").unwrap();
    }
    check_cases("applications/beanstalkd/body.rails", &cases, 30);
}

#[test]
fn a_request_stops_before_the_next_header_even_on_error() {
    let mut cases = String::new();
    let mut read = |bytes: &[u8], limit: u32, result: &str| {
        writeln!(cases, "//! run read({bytes:?}, {limit}) => done {result}").unwrap();
    };

    // Every cut before the trailer ends still needs more input.
    let put = b"put 4 5 6 4\r\n\0\r\n\xff\r\n";
    assert_eq!(put.len(), 19);
    for split in 0..put.len() {
        read(&put[..split], 4, "incomplete {}");
    }
    let pipeline = [put.as_slice(), b"use jobs\r\nquit\r\n"].concat();
    read(&pipeline, 4, "put {4, 5, 6, [0, 13, 10, 255], 19}");
    read(&pipeline[19..], 4, "use_tube {\"jobs\", 10}");
    read(&pipeline[29..], 4, "quit {6}");
    read(&pipeline, 3, "job_too_big {19}");
    read(&pipeline[..16], 3, "discard_body {3}");
    read(&pipeline, u32::MAX, "invalid_limit {}");
    read(b"put 0 0 0 0\r\n\r\nquit\r\n", 0, "put {0, 0, 0, [], 15}");
    read(b"put 1 2 3 1\r\nQxxquit\r\n", 1, "expected_crlf {16}");
    read(
        b"put 0 0 1 4294967295\r\nX",
        65535,
        "discard_body {4294967296}",
    );
    read(b"put 0 0 1 x\r\nquit\r\n", 4, "bad_format {13}");
    read(b"st\0ats\r\nquit\r\n", 4, "bad_format {8}");
    read(b"other\r\nquit\r\n", 4, "unknown_command {7}");
    read(&[b'x'; 224], 4, "discard_line {223}");

    for (line, label, fields) in [
        ("watch jobs", "watch", "\"jobs\", "),
        ("ignore jobs", "ignore", "\"jobs\", "),
        ("pause-tube a 1", "pause_tube", "\"a\", 1, "),
        ("reserve", "reserve", ""),
        ("reserve-with-timeout 2", "reserve_with_timeout", "2, "),
        ("reserve-job 8", "reserve_job", "8, "),
        ("delete 9", "delete", "9, "),
        ("release 7 5 1", "release", "7, 5, 1, "),
        ("bury 9 5", "bury", "9, 5, "),
        ("touch 6", "touch", "6, "),
        ("peek 4", "peek", "4, "),
        ("peek-ready", "peek_ready", ""),
        ("peek-delayed", "peek_delayed", ""),
        ("peek-buried", "peek_buried", ""),
        ("kick 3", "kick", "3, "),
        ("kick-job 1", "kick_job", "1, "),
        ("stats", "stats", ""),
        ("stats-job 2", "stats_job", "2, "),
        ("stats-tube a", "stats_tube", "\"a\", "),
        ("list-tubes", "list_tubes", ""),
        ("list-tube-used", "list_tube_used", ""),
        ("list-tubes-watched", "list_tubes_watched", ""),
    ] {
        read(
            format!("{line}\r\nquit\r\n").as_bytes(),
            4,
            &format!("{label} {{{fields}{}}}", line.len() + 2),
        );
    }
    check_cases("applications/beanstalkd/request.rails", &cases, 54);
}

const LOANS: &str = "tests/beanstalkd/loans.rails";

fn stuck_and_rejected(field: &str, input: &[u8]) {
    let client = include_str!("beanstalkd/loans.rails");
    let read = format!("│ │ ┆ bytes := len({field})\n");
    let push = "│ │ ┆ buffer.push(33)\n";
    let mut broken = client.replace(&format!("{read}{push}"), &format!("{push}{read}"));
    assert_ne!(broken, client);
    writeln!(broken, "//! run consume({input:?}) => stuck X4 B1").unwrap();
    let report = script::check_surface_entry(LOANS, &broken);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 0));
    assert!(report.stuck.contains("X4 B1"));
    let module = surface::elaborate_with_files(LOANS, &mut |path| {
        if path == LOANS {
            Ok(broken.clone())
        } else {
            std::fs::read_to_string(path).map_err(|e| e.to_string())
        }
    })
    .unwrap();
    let program = module.resolve().unwrap();
    match check::check(&program) {
        Ok(_) => panic!("buffer grew before the last use of {field}"),
        Err(error) => {
            assert_eq!(error.clause, "L3");
            assert!(error.to_string().contains("cannot write `buffer`"));
        }
    }
}

#[test]
fn a_buffer_can_grow_only_after_the_last_use_of_the_borrowed_request_field() {
    let mut cases = String::new();
    for (field, input, size) in [
        ("data", b"put 1 2 3 2\r\n\0\xff\r\n".as_slice(), 2),
        ("tube", b"use jobs\r\n", 4),
    ] {
        stuck_and_rejected(field, input);
        writeln!(
            cases,
            "//! run consume({input:?}) => done measured {{{size}, {}}}",
            input.len() + 1
        )
        .unwrap();
    }
    check_cases(LOANS, &cases, 2);
}

#[test]
fn status_replies_preserve_counts_ids_and_the_line_ending() {
    let mut cases = String::new();
    for word in [
        "DELETED",
        "RELEASED",
        "BURIED",
        "KICKED",
        "TOUCHED",
        "PAUSED",
        "NOT_FOUND",
        "NOT_IGNORED",
        "DEADLINE_SOON",
        "TIMED_OUT",
        "OUT_OF_MEMORY",
        "INTERNAL_ERROR",
        "DRAINING",
        "BAD_FORMAT",
        "UNKNOWN_COMMAND",
        "EXPECTED_CRLF",
        "JOB_TOO_BIG",
    ] {
        writeln!(
            cases,
            "//! run line(status.{}) => done ready {{\"{word}\\r\\n\"}}",
            word.to_ascii_lowercase()
        )
        .unwrap();
    }
    for (form, word, number) in [
        ("inserted", "INSERTED", 1u64),
        ("inserted", "INSERTED", u64::MAX),
        ("put_buried", "BURIED", 41),
        ("put_buried", "BURIED", u64::MAX),
        ("kick_count", "KICKED", 0),
        ("kick_count", "KICKED", u64::from(u32::MAX)),
        ("watching", "WATCHING", 1),
        ("watching", "WATCHING", 93),
    ] {
        writeln!(
            cases,
            "//! run line(status.{form} {{{number}}}) => done ready {{\"{word} {number}\\r\\n\"}}"
        )
        .unwrap();
    }
    for tube in ["queue-1", &"x".repeat(200)] {
        writeln!(
            cases,
            "//! run using_tube({tube:?}) => done ready {{\"USING {tube}\\r\\n\"}}"
        )
        .unwrap();
    }
    for bad in ["", "-a", "two words", "a\r\nb", "✓", &"x".repeat(201)] {
        writeln!(cases, "//! run using_tube({bad:?}) => done invalid {{}}").unwrap();
    }
    check_cases("applications/beanstalkd/reply.rails", &cases, 33);
}

#[test]
fn the_size_of_a_reply_counts_body_bytes_without_the_last_delimiter() {
    let mut cases = String::new();
    let all: Vec<_> = (0..=u8::MAX).collect();
    for data in [&[][..], b"\0\xff\r\n", "a🦊é".as_bytes(), b"\r\n\r\n", &all] {
        for (tag, start) in [
            ("payload.reserved {17}", "RESERVED 17"),
            (
                "payload.found {18446744073709551615}",
                "FOUND 18446744073709551615",
            ),
            ("payload.ok", "OK"),
        ] {
            writeln!(
                cases,
                "//! run with_body({tag}, {data:?}) => done prepared {{\"{start} {}\\r\\n\", {data:?}}}",
                data.len()
            )
            .unwrap();
        }
    }
    check_cases("applications/beanstalkd/reply.rails", &cases, 15);
}

#[test]
fn a_short_write_leaves_exactly_the_unsent_parts_of_the_reply() {
    let mut cases = String::new();
    for (kind, head, body, tail) in [
        (0, b"PAUSED\r\n".as_slice(), b"".as_slice(), b"".as_slice()),
        (1, b"USING fox\r\n", b"", b""),
        (2, b"OK 0\r\n", b"", b"\r\n"),
        (3, b"FOUND 7 4\r\n", b"\0\xff\r\n", b"\r\n"),
    ] {
        let total = head.len() + body.len() + tail.len();
        let mut writes = |sizes: &[usize]| {
            let mut used = 0;
            let mut sent = 0;
            for &size in sizes {
                if size == 0 || size > total - sent {
                    break;
                }
                sent += size;
                used += 1;
            }
            let refused = used < sizes.len();
            let end = if sent == total {
                format!("finished {{{used}, {refused}}}")
            } else {
                let mut skip = sent;
                let [h, b, t] = [head, body, tail].map(|part| {
                    let take = skip.min(part.len());
                    skip -= take;
                    &part[take..]
                });
                format!("left {{{used}, {refused}, {h:?}, {b:?}, {t:?}}}")
            };
            writeln!(cases, "//! run writes({kind}, {sizes:?}) => done {end}").unwrap();
        };
        for cut in 0..=total {
            let mut sizes: Vec<_> = (cut > 0).then_some(cut).into_iter().collect();
            writes(&sizes);
            let rest = total - cut;
            if cut != 0 && rest != 0 {
                writes(&[cut, rest]);
            }
            for count in [0, rest + 1] {
                sizes.push(count);
                writes(&sizes);
                sizes.pop();
            }
        }
        writes(&vec![1; total]);
        writes(&[u32::MAX as usize]);
    }
    writeln!(cases, "//! run writes(4, []) => done bad_name {{}}").unwrap();
    for (h, b, t) in [(12, 0, 0), (0, 5, 0), (0, 0, 3)] {
        writeln!(cases, "//! run damaged({h}, {b}, {t}) => done caught {{}}").unwrap();
    }
    writeln!(cases, "//! run short_header() => done caught {{}}").unwrap();
    check_cases("tests/beanstalkd/output.rails", &cases, 197);
}

#[test]
fn tube_lists_keep_the_given_order_and_only_count_document_bytes() {
    let mut cases = String::new();
    let long = "x".repeat(200);
    for names in [
        vec![],
        vec!["default"],
        vec!["z", "a", "Z"],
        vec!["a", "z", "Z"],
        vec!["a", "a"],
        vec!["$()+-./;_", "123"],
        vec![&long, "default", &long],
    ] {
        let mut body = String::from("---\n");
        for name in &names {
            writeln!(body, "- {name}").unwrap();
        }
        let header = format!("OK {}\r\n", body.len());
        writeln!(
            cases,
            "//! run show({names:?}) => done sent {{{:?}, {:?}, [13, 10]}}",
            header.as_bytes(),
            body.as_bytes()
        )
        .unwrap();
    }
    for bad in [
        "",
        "-bad",
        "x ",
        "a b",
        "a:b",
        "a\nb",
        "é",
        &"x".repeat(201),
    ] {
        let prefix = b"---\n- red\n";
        writeln!(
            cases,
            "//! run show([\"red\", {bad:?}, \"blue\"]) => done invalid {{{prefix:?}}}"
        )
        .unwrap();
    }
    for (left, size, result) in [
        (0, 0, "too_large"),
        (2, 0, "too_large"),
        (3, 0, "fits"),
        (3, 1, "too_large"),
        (4, 1, "fits"),
        (202, 200, "too_large"),
        (203, 200, "fits"),
    ] {
        writeln!(cases, "//! run space({left}, {size}) => done {result} {{}}").unwrap();
    }
    check_cases("tests/beanstalkd/listing.rails", &cases, 22);
}

#[test]
fn the_size_before_a_put_suffix_still_counts() {
    let mut cases = String::new();
    for (line, size) in [
        ("put 1 0 1 3x", 3u32),
        ("put 1 0 1 3 ", 3),
        ("put 1 0 1 3 extra", 3),
        ("put 0 0 0 0!", 0),
        ("put 1 2 3   0009x2", 9),
        ("put 1 2 3 19 7", 19),
        ("put 4294967295 4294967295 4294967295 4294967295!", u32::MAX),
    ] {
        let bytes = line.as_bytes();
        writeln!(cases, "//! run parse({bytes:?}) => done bad_format {{}}").unwrap();
        writeln!(
            cases,
            "//! run trailing_put({bytes:?}) => done extra {{{size}}}"
        )
        .unwrap();
    }
    for line in [
        "",
        "PUT 1 2 3 4x",
        "putx 1 2 3 4x",
        "bury 1 2 3 4x",
        "put",
        "put 1 2 3",
        "put 1 2 3  ",
        "put 1 2 3 4",
        "put 1 2 3   04",
        "put 1 2 3 -1x",
        "put 1 2 3 +1x",
        "put 1 2 3 x",
        "put x 2 3 4x",
        "put 1 2x 3 4x",
        "put 1 2 3x 4x",
        "put 1 2 3 4294967296x",
        "put 1 2 3 18446744073709551616x",
        "put 4294967296 2 3 4x",
        "put 1 4294967296 3 4x",
        "put 1 2 4294967296 4x",
    ] {
        let bytes = line.as_bytes();
        writeln!(cases, "//! run trailing_put({bytes:?}) => done other {{}}").unwrap();
    }
    check_cases("applications/beanstalkd/commands.rails", &cases, 34);
}

#[test]
fn the_size_limit_precedes_trailing_put_bytes() {
    let mut cases = String::new();
    let mut read = |bytes: &[u8], limit: u32, result: &str| {
        writeln!(cases, "//! run read({bytes:?}, {limit}) => done {result}").unwrap();
    };

    for head in ["put 1 0 1 5x", "put 1 0 1 5 extra", "put 1 0 1 5 "] {
        let header = head.len() + 2;
        let pipeline = format!("{head}\r\nquit\r\n!peek-ready\r\n");
        let bytes = pipeline.as_bytes();
        for n in 0..7 {
            read(
                &bytes[..header + n],
                4,
                &format!("discard_body {{{}}}", 7 - n),
            );
        }
        read(bytes, 4, &format!("job_too_big {{{}}}", header + 7));
        read(bytes, 5, &format!("bad_format {{{header}}}"));
        read(&bytes[header + 7..], 4, "peek_ready {12}");
    }
    read(
        b"put 1 0 1 4294967295x\r\n!",
        4,
        "discard_body {4294967296}",
    );
    read(b"put 1 0 1 4294967296x\r\nquit\r\n", 4, "bad_format {23}");
    read(b"put 1 0 1 0x\r\nquit\r\n", 0, "bad_format {14}");
    read(b"put 1 0 1 1x\r\na\r\nquit\r\n", 0, "job_too_big {17}");
    read(
        b"put 1 0 1 4294967295x\r\n!",
        1_073_741_824,
        "discard_body {4294967296}",
    );
    read(b"put 1 0 1 1x\r\n", 1_073_741_825, "invalid_limit {}");
    check_cases("applications/beanstalkd/request.rails", &cases, 36);
}

#[test]
fn the_duration_can_be_counted_before_the_pause_name_is_rejected() {
    let mut cases = String::new();
    let mut pause = |line: &[u8], counted: bool| {
        let outcome = if counted { "counted" } else { "other" };
        writeln!(
            cases,
            "//! run invalid_pause({line:?}) => done {outcome} {{}}"
        )
        .unwrap();
    };

    for line in [
        "pause-tube - 0",
        "pause-tube -x 1",
        "pause-tube -a-b 31",
        "pause-tube -+/;.$_()    4294967295",
        "pause-tube -0   000",
    ] {
        pause(line.as_bytes(), true);
    }
    for n in [199, 200, 201, 202] {
        let name = "a".repeat(n);
        pause(format!("pause-tube {name} 2").as_bytes(), n > 200);
        pause(format!("pause-tube {name}x 0").as_bytes(), n >= 200);
        pause(format!("pause-tube {name} x").as_bytes(), false);
    }
    for line in [
        "",
        "pause-tube",
        "pause-tube ",
        "pause-tube  1",
        "pause-tube -x",
        "pause-tube -x ",
        "pause-tube -x 2x",
        "pause-tube -x 2 ",
        "pause-tube -x 2 3",
        "pause-tube -x -1",
        "pause-tube -x 4294967296",
        "pause-tube -? 1",
        "pause-tube x-y 1",
        "pause-tube default 1",
        "use -x 1",
        "watch -x 1",
        "pause-tubeX -x 1",
    ] {
        pause(line.as_bytes(), false);
    }
    pause(b"pause-tube -\xff 2", false);
    check_cases("applications/beanstalkd/commands.rails", &cases, 35);
}

#[test]
fn the_server_clock_converts_whole_seconds_and_prints_six_fractional_digits() {
    let mut cases = String::new();
    let wrap = 4_294_967_296_000_000_000i64;
    let times = [
        i64::MIN,
        -wrap,
        -1_000_000_001,
        -1,
        0,
        1,
        999_999_999,
        1_000_000_000,
        wrap - 1,
        wrap,
        wrap + 1,
        i64::MAX,
    ];
    for start in times {
        for now in times {
            let elapsed = (i128::from(now) - i128::from(start)) / 1_000_000_000;
            let seconds = elapsed as u32;
            writeln!(
                cases,
                "//! run uptime({start}, {now}) => done elapsed {{{seconds}}}"
            )
            .unwrap();
        }
    }
    for seconds in [0, 71, u64::MAX] {
        for us in [
            0,
            1,
            9,
            10,
            99,
            100,
            999,
            1_000,
            9_999,
            10_000,
            99_999,
            100_000,
            500_036,
            999_999,
            1_000_000,
            u32::MAX,
        ] {
            let end = if us < 1_000_000 {
                format!("text {{\"{seconds}.{us:06}\"}}")
            } else {
                "invalid {}".to_string()
            };
            writeln!(cases, "//! run cpu({seconds}, {us}) => done {end}").unwrap();
        }
    }
    check_cases("applications/beanstalkd/metrics.rails", &cases, 192);
}

#[test]
fn the_instance_and_host_fields_keep_byte_order_and_quote_each_scalar() {
    let mut cases = String::new();
    let bytes: Vec<u8> = (0..=255).collect();
    for eight in bytes.chunks_exact(8) {
        let expected = eight.iter().fold(String::new(), |mut s, byte| {
            write!(s, "{byte:02x}").unwrap();
            s
        });
        writeln!(
            cases,
            "//! run instance({eight:?}) => done encoded {{{expected:?}}}"
        )
        .unwrap();
    }
    for n in (0..=16).filter(|n| *n != 8) {
        let wrong = &bytes[..n];
        writeln!(cases, "//! run instance({wrong:?}) => done invalid {{}}").unwrap();
    }

    let mut quote = |field: &str| {
        let raw = field.as_bytes();
        let mut expected = String::from("\"");
        for ch in field.chars() {
            match ch {
                '"' | '\\' => write!(expected, "\\{ch}").unwrap(),
                ' '..='~' => expected.push(ch),
                '\0'..='\u{ffff}' => write!(expected, "\\u{:04x}", ch as u32).unwrap(),
                _ => write!(expected, "\\U{:08x}", ch as u32).unwrap(),
            }
        }
        expected.push('"');
        writeln!(
            cases,
            "//! run quote({raw:?}) => done encoded {{{expected:?}}}"
        )
        .unwrap();
    };
    for byte in 0..=127u8 {
        quote(&char::from(byte).to_string());
    }
    for field in [
        "",
        "some host",
        "line\nid: 2\r",
        "\"\\",
        "a: b # c",
        "\u{80}\u{85}\u{9f}",
        "\u{ff}\u{100}\u{7ff}\u{800}",
        "a🦊e\u{301}",
        "\u{2028}\u{2029}",
        "\u{d7ff}\u{e000}",
        "\u{feff}\u{ffff}",
        "\u{10000}\u{10ffff}",
    ] {
        quote(field);
    }
    for invalid in [
        b"\x80".as_slice(),
        b"\xff",
        b"\xc0\x80",
        b"\xf0\x9f",
        b"\xed\xa0\x80",
        b"\xf4\x90\x80\x80",
    ] {
        writeln!(cases, "//! run quote({invalid:?}) => done invalid {{}}").unwrap();
    }
    check_cases("applications/beanstalkd/identity.rails", &cases, 194);
}

#[test]
fn the_command_lines_follow_the_protocol_order_even_when_totals_repeat() {
    let mut cases = String::new();
    let names = [
        "put",
        "peek",
        "peek-ready",
        "peek-delayed",
        "peek-buried",
        "reserve",
        "reserve-with-timeout",
        "delete",
        "release",
        "use",
        "watch",
        "ignore",
        "bury",
        "kick",
        "touch",
        "stats",
        "stats-job",
        "stats-tube",
        "list-tubes",
        "list-tube-used",
        "list-tubes-watched",
        "pause-tube",
    ];
    let mut show = |values: &[u64]| {
        let mut lines = String::new();
        if values.len() == names.len() {
            for (name, value) in names.iter().zip(values) {
                writeln!(lines, "cmd-{name}: {value}").unwrap();
            }
            writeln!(
                cases,
                "//! run show({values:?}) => done written {{{lines:?}}}"
            )
            .unwrap();
        } else {
            writeln!(cases, "//! run show({values:?}) => done wrong_length {{}}").unwrap();
        }
    };
    show(&[]);
    show(&[0; 21]);
    show(&[1; 23]);
    show(&[0; 22]);
    show(&[u64::MAX; 22]);
    show(&(1..=22).collect::<Vec<_>>());
    for i in 0..22 {
        let mut counts = [0; 22];
        counts[i] = u64::MAX;
        show(&counts);
    }
    check_cases("tests/beanstalkd/summary.rails", &cases, 28);
}
