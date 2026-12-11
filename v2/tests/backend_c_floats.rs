//! The ordinary C interface carries binary32 and binary64 in both directions.
#[path = "support/c_host.rs"]
mod c_host;
#[path = "support/settings.rs"]
mod comparisons;

#[test]
fn a_c_caller_and_an_extern_exchange_floats_at_their_declared_widths() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/backend_c_floats/host.rails"
    );
    let (source, runs) = include_str!("backend_c_floats/host.rails")
        .split_once("//! check")
        .unwrap();
    comparisons::check_native_cases(path, source, runs, 7);
    c_host::run(
        path,
        include_str!("backend_c_floats/host.c"),
        "float_abi",
        |_, _, _, _| {},
    );
}
