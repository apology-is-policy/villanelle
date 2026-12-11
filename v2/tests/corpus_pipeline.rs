//! A public parser result is passed directly to the imported interpreter.
#[path = "support/settings.rs"]
mod comparisons;

#[test]
fn the_parser_lends_its_actual_result_to_the_interpreter() {
    let source = include_str!("corpus_pipeline/evaluate.rails");
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/corpus_pipeline/evaluate.rails"
    );
    let (body, first_run) = source.split_once("//! run ").unwrap();
    comparisons::check_native_cases(file, body, &format!("//! run {first_run}"), 14);
}
