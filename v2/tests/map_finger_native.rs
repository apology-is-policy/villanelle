//! A walk of a map by `entry_at` reads two words of the root for every entry: where the leaf that it
//! reached last begins, and how many entries that leaf has. An Arm processor reads both with one
//! instruction. A block is aligned to 16 bytes, so a pair that begins at a multiple of 16 never
//! crosses a page. A pair that begins 8 bytes further on does in one block of 1,024, and an Apple M2
//! then took some ten times as long for each entry (review finding RB39, oracle section 16.661).
use std::process::Command;

use villanelle_v2::{codegen, load_surface};

const SCANS: &str = "\
control scan(entries: &u32 ⇀ u32) ■ scanned {count: usize, sum: u64}
│ ↻ each(position: usize := 0, sum: u64 := 0)
│ ║ Δ entry_at(entries, position)
│ ║ ├ item {key, value, next}
│ ║ └ finished → ■ scanned {position, sum}
│ ║ ↑ each(next, sum +% u64(key) +% u64(value))
╵

control texts(entries: &string ⇀ u32) ■ scanned {count: usize, sum: u64}
│ ↻ each(position: usize := 0, sum: u64 := 0)
│ ║ Δ entry_at(entries, position)
│ ║ ├ item {key, value, next}
│ ║ └ finished → ■ scanned {position, sum}
│ ║ ↑ each(next, sum +% u64(len(key)) +% u64(value))
╵
";

/// The base register and the offset of a pair of 8-byte words that `line` reads, unless they are the
/// function's own on the stack.
fn pair(line: &str) -> Option<(&str, i64)> {
    let operands = line.trim().strip_prefix("ldp\tx")?;
    let place = operands.split_once('[')?.1.split_once(']')?.0;
    let (base, offset) = place.split_once(", #").unwrap_or((place, "0"));
    (base != "sp").then(|| (base, offset.parse().unwrap()))
}

#[test]
fn a_walk_reads_no_pair_of_words_that_could_cross_a_page_rb39() {
    let module = codegen::emit_llvm(&load_surface(SCANS).unwrap(), 64).unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_map_finger_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("scans.ll"), module).unwrap();
    let done = Command::new("clang")
        .current_dir(&dir)
        .args(["--target=aarch64-linux-gnu", "-Wno-override-module"])
        .args(["-O3", "-S", "scans.ll", "-o", "scans.s"])
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{told}");
    let code = std::fs::read_to_string(dir.join("scans.s")).unwrap();
    for name in [
        "vn2_call_scan",
        "vn2_call_texts",
        "vn2_map_u32_u32_entry_at",
        "vn2_map_string_u32_entry_at",
    ] {
        let body = code.split_once(&format!("\n{name}:")).unwrap().1;
        let body = body.split_once("\n.Lfunc_end").unwrap().0;
        let pairs: Vec<(&str, i64)> = body.lines().filter_map(pair).collect();
        // The finger is read as a pair, or there would be nothing to hold.
        assert!(pairs.iter().any(|(_, at)| *at == 0), "{name}: {pairs:?}");
        assert!(
            pairs.iter().all(|(_, at)| at % 16 == 0),
            "{name}: {pairs:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}
