//! The port's command window. Each run is held to a byte count, including
//! the delimiter, so consuming even one byte of the next frame fails.
use std::fmt::Write;
use villanelle_v2::{check, codegen, differential, host, script, surface};

const WIRE: &str = "applications/beanstalkd/wire.rails";

fn check_frames(cases: &str, count: usize) {
    let report = script::check_surface_file(WIRE, cases);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (count, count));
    let module = surface::elaborate_file(WIRE).unwrap();
    let (program, runs) = script::native_surface_runs(&module, cases).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    assert_eq!(runs.len(), count);
    for bits in [32, 64] {
        let mut expected = Vec::new();
        for (run, case) in runs.iter().zip(cases.lines()) {
            let result = differential::compare(
                &program,
                &run.entry,
                run.arguments.clone(),
                &mut host::Script::default(),
                &run.config(bits),
            );
            assert_eq!(result.verdict, differential::Verdict::Same, "{case}");
            let end = case.split_once(" => ").unwrap().1;
            assert_eq!(result.oracle.end.to_string(), end, "{bits} bits, {case}");
            assert!(result.oracle.trace.is_empty(), "{case}");
            expected.push(end);
        }
        for level in [0, 2] {
            let native = codegen::run_native_batch(&program, &runs, bits, level).unwrap();
            assert_eq!(native.len(), count);
            for (i, ((end, trace), want)) in native.iter().zip(&expected).enumerate() {
                assert_eq!(&end.to_string(), want, "case {i}, {bits} bits, -O{level}");
                assert!(trace.is_empty(), "case {i}, {bits} bits, -O{level}");
            }
        }
    }
}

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
    check_frames(&cases, 33);
}
