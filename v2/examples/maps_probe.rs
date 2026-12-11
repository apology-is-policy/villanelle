use std::{fs, path::PathBuf};
use villanelle_v2::fuzz;
fn main() {
    let dir = PathBuf::from(std::env::args_os().nth(1).unwrap());
    fs::create_dir_all(&dir).unwrap();
    for seed in 1..=3000 {
        fs::write(dir.join(format!("{seed}.core")), fuzz::program_in(seed, 5).print()).unwrap();
    }
}
