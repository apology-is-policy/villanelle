//! What a C host is given of a value narrower than 32 bits, and what a C
//! caller is given of a `bool` payload (review, RB4 and RB5).
#[path = "support/c_host.rs"]
mod c_host;
#[path = "support/settings.rs"]
mod comparisons;

/// The convention of C on Apple silicon and, as Clang and GCC take it, on
/// x86-64 has the caller widen such a value to 32 bits. A host at `-O2` reads
/// the whole register. And the place of a payload is the caller's: it is
/// written where the alternative is taken, and may be null for another.
#[test]
fn a_c_host_is_given_narrow_values_widened_and_payloads_where_they_are_taken_rb4_rb5() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/c_narrow_values/host.rails"
    );
    let (source, runs) = include_str!("c_narrow_values/host.rails")
        .split_once("//! check")
        .unwrap();
    comparisons::check_native_cases(path, source, runs, 6);
    c_host::run(
        path,
        include_str!("c_narrow_values/host.c"),
        "narrow_values",
        |_, _, _, ir| {
            let wish = "i8 signext, i8 zeroext, i16 signext, i16 zeroext, i8 zeroext, i8 signext";
            let host = ir
                .lines()
                .find(|l| l.starts_with("declare i32 @vn2_ext_widen("));
            assert!(host.unwrap().contains(wish), "{host:?}");
        },
    );
}
