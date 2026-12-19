//! Version 7 records use fixed field widths and the measured upstream byte order.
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
