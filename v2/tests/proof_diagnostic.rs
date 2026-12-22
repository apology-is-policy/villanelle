use villanelle_v2::{check, fuzz, load};
fn go(name: &str, text: &str) {
    let program = load(text).expect("a program");
    match check::check(&program) {
        Err(error) => println!("{name}: check: {error}"),
        Ok(checked) => match checked.prove_readings() {
            Ok(count) => println!("{name}: {count} readings"),
            Err(error) => println!("{name}: FAILS {error}"),
        },
    }
}
#[test]
fn the_unproved_readings() {
    go("small", include_str!("../diag/small.core"));
    for slice in [3, 4, 5] {
        for seed in 1..=60 {
            go(
                &format!("slice {slice} seed {seed}"),
                &fuzz::program_in(seed, slice).print(),
            );
        }
    }
}
