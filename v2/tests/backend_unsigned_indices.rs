//! An ordinary vector element uses the entire unsigned index on the native target.
#[path = "support/c_host.rs"]
mod c_host;
#[path = "support/settings.rs"]
mod comparisons;

#[test]
fn borrow_read_and_lend_a_vector_element_by_its_unsigned_position() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/backend_unsigned_indices/index.rails"
    );
    let source = include_str!("backend_unsigned_indices/index.rails");
    let (source, runs) = source.split_once("//! run ").unwrap();
    comparisons::check_native_cases(file, source, &format!("//! run {runs}"), 2);
    c_host::run(
        file,
        include_str!("backend_unsigned_indices/index.c"),
        "unsigned_indices",
        |_, _, _, _| {},
    );
}
