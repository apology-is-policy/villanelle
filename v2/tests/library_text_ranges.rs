//! A caller can recover from any pair of runtime byte positions.
use std::fmt::Write;
use villanelle_v2::{certificate, check, load_surface_file_with_templates, script};

const SOURCE: &str = include_str!("library_support/text_ranges.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/text_ranges.rails"
);

#[test]
fn every_pair_of_positions_selects_the_exact_bytes_or_invalid_range() {
    // The expected boundaries and scalar fragments are independent of the
    // implementation's UTF-8 predicate, including the combining accent.
    let boundaries = [0, 1, 5, 6, 8];
    let fragments = ["a", "🦊", "e", "́"];
    let mut cases = String::new();
    let mut valid = 0;
    for start in 0..=9 {
        for end in 0..=9 {
            let from = boundaries.iter().position(|&i| i == start);
            let to = boundaries.iter().position(|&i| i == end);
            let outcome = match (from, to) {
                (Some(a), Some(b)) if a <= b => {
                    valid += 1;
                    format!(
                        r#"found {{"{}"}}"#,
                        villanelle_v2::syntax::escape_string(&fragments[a..b].concat())
                    )
                }
                _ => "invalid_range {}".to_string(),
            };
            writeln!(
                cases,
                "//! run read(\"a🦊é\", {start}, {end}) => done {outcome}"
            )
            .unwrap();
        }
    }
    assert_eq!(valid, 15);
    cases.push_str(
        r#"
//! run nested("a🦊é", 1, 6, 4, 5) => done found {"e"}
//! run nested("a🦊é", 1, 6, 1, 4) => done invalid_range {}
//! run nested("a🦊é", 5, 8, 3, 3) => done found {""}
//! run nested("a🦊é", 5, 8, 3, 4) => done invalid_range {}
//! run read("", 0, 0) => done found {""}
"#,
    );
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n//! check\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (105, 105));
    let (typed, _) = load_surface_file_with_templates(FILE).unwrap();
    let proof = check::check(&typed).unwrap();
    let encoded = proof.certificate_text().unwrap();
    assert!(encoded.contains("scalar-boundary"));
    assert_eq!(
        certificate::validate(&encoded).unwrap(),
        proof.certificates.len()
    );
}
