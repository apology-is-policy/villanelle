//! A loop of the source starts at a multiple of 32 bytes in the machine code,
//! wherever a linker puts its function (review finding RB37).
use std::collections::{BTreeMap, BTreeSet};
use std::process::Command;

use villanelle_v2::{check, codegen::emit_llvm, load_surface, resolve, text};

const LOOPS: &str = "\
control find(xs: &[u32], x: u32) ■ found {i: usize} │ absent
│ ↻ scan(i: usize := 0)
│ ║ ⊢ i ≤ len(xs)
│ ║ ? i = len(xs) → ■ absent
│ ║ ? xs[i] = x → ■ found {i}
│ ║ ↑ scan(i + 1)
╵

control rows(n: u32, m: u32) ⊢ n ≤ 100 ∧ m ≤ 100 ■ total {value: u32}
│ ↻ outer(i: u32 := 0, sum: u32 := 0)
│ ║ ⊢ i ≤ n ∧ sum ≤ i * 100
│ ║ ? i = n → ■ total {sum}
│ ║ ↻ inner(j: u32 := 0, row: u32 := sum)
│ ║ ║ ⊢ j ≤ m ∧ row ≤ sum + j
│ ║ ║ ? j = m → ↑ outer(i + 1, row)
│ ║ ║ ? j = 3 → ↑ inner(j + 1, row)
│ ║ ║ ↑ inner(j + 1, row + 1)
╵

control plain(n: u32) ■ done {k: u32}
│ ■ done {n}
╵
";

/// The loops of a module by the function and the body: how often the body is
/// entered, and the node that each branch back to it names.
fn loops(ir: &str) -> BTreeMap<(String, usize), (usize, Vec<usize>)> {
    let (mut found, mut function) = (BTreeMap::new(), String::new());
    for line in ir.lines() {
        if let Some(rest) = line.strip_prefix("define ") {
            let name = &rest[rest.find('@').unwrap() + 1..];
            function = name[..name.find('(').unwrap()].into();
        }
        let Some(target) = line.trim().strip_prefix("br label %b") else {
            continue;
        };
        let Some((body, rest)) = target.split_once("_entry") else {
            continue;
        };
        let loop_of = found
            .entry((function.clone(), body.parse().unwrap()))
            .or_insert((0, Vec::new()));
        match rest.strip_prefix(", !llvm.loop !") {
            Some(node) => loop_of.1.push(node.parse().unwrap()),
            None => {
                assert_eq!(rest, "", "{line}");
                loop_of.0 += 1;
            }
        }
    }
    found
}

/// A loop is entered at one place, all the branches back to it name one node,
/// and the module defines the nodes that it names and no other. (A contingency
/// is entered from each fault that it takes, and names none.)
fn holds(ir: &str) -> BTreeMap<(String, usize), (usize, Vec<usize>)> {
    let found = loops(ir);
    let mut named = BTreeSet::new();
    for (at, (entries, nodes)) in &found {
        if let Some(first) = nodes.first() {
            assert_eq!(*entries, 1, "{at:?}");
            assert!(nodes.iter().all(|node| node == first), "{at:?}: {nodes:?}");
            assert!(named.insert(*first), "{at:?}: the node of another loop");
        }
    }
    let defined: Vec<&str> = ir.lines().filter(|line| line.starts_with('!')).collect();
    let mut expected: Vec<String> = named
        .iter()
        .map(|node| format!("!{node} = distinct !{{!{node}, !0}}"))
        .collect();
    if !named.is_empty() {
        expected.insert(0, "!0 = !{!\"llvm.loop.align\", i32 32}".into());
    }
    assert_eq!(defined, expected);
    found
}

#[test]
fn each_loop_asks_for_its_alignment_by_a_node_of_its_own_rb37() {
    let program = load_surface(LOOPS).unwrap();
    check::check(&program).unwrap().revalidate().unwrap();
    for bits in [64, 32] {
        let found = holds(&emit_llvm(&program, bits).unwrap());
        let mut backs: Vec<usize> = found
            .values()
            .map(|(_, nodes)| nodes.len())
            .filter(|&count| count > 0)
            .collect();
        backs.sort_unstable();
        assert_eq!(backs, [1, 1, 2], "{bits} bits: {found:?}");
    }

    // `recover ↑ go` goes back to a loop too ([E-Contingency]). The file has
    // four of them and no other `↑`.
    let source = include_str!("slice2/checked_faults_and_boundaries.core");
    let program = resolve::resolve(&text::parse(source).unwrap()).unwrap();
    for bits in [64, 32] {
        let found = holds(&emit_llvm(&program, bits).unwrap());
        let backs: usize = found.values().map(|(_, nodes)| nodes.len()).sum();
        assert_eq!(backs, 4, "{bits} bits: {found:?}");
    }

    // A module without a loop names no node.
    let plain = &LOOPS[LOOPS.find("control plain").unwrap()..];
    let ir = emit_llvm(&load_surface(plain).unwrap(), 64).unwrap();
    assert!(!ir.contains("llvm.loop"), "{ir}");
}

#[test]
fn the_machine_code_of_a_small_loop_starts_at_a_multiple_of_32_rb37() {
    let program = load_surface(LOOPS).unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_loop_alignment_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("loops.ll"), emit_llvm(&program, 64).unwrap()).unwrap();
    let built = Command::new("clang")
        .current_dir(&dir)
        .args(["-O2", "-S", "-Wno-override-module"])
        .args(["-x", "ir", "loops.ll", "-o", "loops.s"])
        .output()
        .unwrap();
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let code = std::fs::read_to_string(dir.join("loops.s")).unwrap();
    let start = code.find("vn2_call_find:").expect("the function `find`");
    let lines: Vec<&str> = code[start..].lines().collect();
    let head = lines
        .iter()
        .position(|line| line.contains("This Inner Loop Header"))
        .expect("the loop of `find`");
    let aligned = lines[..head]
        .iter()
        .rev()
        .find_map(|line| line.trim().strip_prefix(".p2align"))
        .unwrap_or_else(|| panic!("the loop is not aligned:\n{code}"));
    let power = aligned.trim().split(',').next().unwrap().trim();
    assert_eq!(power, "5", "{code}");
    let _ = std::fs::remove_dir_all(&dir);
}
