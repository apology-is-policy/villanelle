//! A loop starts at a multiple of 32 bytes in the machine code, wherever a
//! linker puts its function, where the module is made for x86-64 (review
//! finding RB37). This asks for a Clang that
//! reads the wish of a module, as 18 does and 15 does not.
//!
//! And a control that counts up to a place gives that place without saying
//! that a loop counted it (review finding RB38).
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::process::Command;

use villanelle_v2::{check, codegen, load, load_surface, load_surface_file, script, typed};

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

/// One block of a function of the IR: where it goes, and the node that its
/// last instruction names.
#[derive(Default)]
struct Block {
    goes_to: Vec<String>,
    node: Option<usize>,
}

/// The functions of a module by their blocks, the entry first.
fn functions(ir: &str) -> Vec<(String, Vec<(String, Block)>)> {
    let mut all: Vec<(String, Vec<(String, Block)>)> = Vec::new();
    let mut inside = false;
    for line in ir.lines() {
        if let Some(rest) = line.strip_prefix("define ") {
            let name = &rest[rest.find('@').unwrap() + 1..];
            all.push((name[..name.find('(').unwrap()].into(), Vec::new()));
            inside = true;
            continue;
        }
        if line == "}" {
            inside = false;
        }
        if !inside {
            continue;
        }
        let blocks = &mut all.last_mut().unwrap().1;
        let code = line.split(';').next().unwrap();
        if !line.starts_with(' ') {
            if let Some((label, _)) = code.split_once(':') {
                blocks.push((label.into(), Block::default()));
            }
            continue;
        }
        if blocks.is_empty() {
            blocks.push((String::new(), Block::default()));
        }
        let block = &mut blocks.last_mut().unwrap().1;
        let label = |rest: &str| -> String {
            rest.chars()
                .take_while(|c| c.is_alphanumeric() || "._$-".contains(*c))
                .collect()
        };
        block
            .goes_to
            .extend(code.split("label %").skip(1).map(label));
        if let Some((_, node)) = code.split_once("!llvm.loop !") {
            block.node = Some(node.trim().parse().unwrap());
        }
    }
    all
}

/// The natural loops of a function: by its head, the blocks that go back to
/// it. A head lies on every way from the entry to such a block.
fn natural_loops(blocks: &[(String, Block)]) -> BTreeMap<usize, BTreeSet<usize>> {
    let at: HashMap<&str, usize> = blocks
        .iter()
        .enumerate()
        .map(|(index, (label, _))| (label.as_str(), index))
        .collect();
    let next: Vec<Vec<usize>> = blocks
        .iter()
        .map(|(_, block)| block.goes_to.iter().map(|to| at[to.as_str()]).collect())
        .collect();
    let reached = |without: Option<usize>| -> BTreeSet<usize> {
        let (mut seen, mut left) = (BTreeSet::new(), vec![0]);
        while let Some(block) = left.pop() {
            if Some(block) != without && seen.insert(block) {
                left.extend(&next[block]);
            }
        }
        seen
    };
    let alive = reached(None);
    let mut loops: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    let heads: BTreeSet<usize> = alive
        .iter()
        .flat_map(|&block| next[block].clone())
        .collect();
    for head in heads {
        let around = reached(Some(head));
        for &block in &alive {
            if next[block].contains(&head) && !around.contains(&block) {
                loops.entry(head).or_default().insert(block);
            }
        }
    }
    loops
}

/// Holds every natural loop of the module to one node of its own on each
/// branch that closes it, and gives how many loops each function has. A
/// branch that closes two loops can name one node only.
fn holds(ir: &str) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    let mut named = BTreeSet::new();
    for (name, blocks) in functions(ir) {
        let loops = natural_loops(&blocks);
        let mut closing = BTreeMap::new();
        for backs in loops.values() {
            for back in backs {
                *closing.entry(*back).or_insert(0) += 1;
            }
        }
        for (head, backs) in &loops {
            let nodes: BTreeSet<Option<usize>> = backs
                .iter()
                .filter(|&back| closing[back] == 1)
                .map(|&back| blocks[back].1.node)
                .collect();
            let at = format!("{name}, the loop at {}", blocks[*head].0);
            assert!(nodes.len() <= 1, "{at}: {nodes:?}");
            if let Some(node) = nodes.first() {
                let node = node.unwrap_or_else(|| panic!("{at} has no node"));
                assert!(named.insert(node), "{at} has the node of another");
            }
        }
        counts.insert(name, loops.len());
    }
    let defined: Vec<&str> = ir.lines().filter(|line| line.starts_with('!')).collect();
    for node in &named {
        let written = format!("!{node} = distinct !{{!{node}, !0}}");
        assert!(defined.contains(&written.as_str()), "{written}");
    }
    let wish = "!0 = !{!\"llvm.loop.align\", i32 32}";
    assert_eq!(defined.contains(&wish), !named.is_empty());
    counts
}

/// The module for x86-64.
fn module(program: &typed::Program, bits: u32) -> String {
    codegen::align_loops(&codegen::emit_llvm(program, bits).unwrap())
}

fn checked(program: &typed::Program) {
    check::check(program).unwrap().revalidate().unwrap();
}

#[test]
fn every_loop_of_a_module_asks_for_its_alignment_rb37() {
    let program = load_surface(LOOPS).unwrap();
    checked(&program);
    for bits in [64, 32] {
        let counts = holds(&module(&program, bits));
        let of = |control: usize| counts[&format!("vn2_ctrl_{control}")];
        assert_eq!([of(0), of(1), of(2)], [1, 2, 0], "{bits} bits: {counts:?}");
    }

    // The loops that the backend writes itself: a merge of the sort, the
    // helpers of maps, vectors, texts, task sets and links; and a `recover ↑`.
    for path in [
        "library_support/float_order.rails",
        "slice2/op_maps.core",
        "slice2/checked_faults_and_boundaries.core",
        "slice4/checked_member_owner_faults.core",
        "promises/callees.core",
        "../applications/beanstalkd/server.rails",
    ] {
        let path = format!("{}/tests/{path}", env!("CARGO_MANIFEST_DIR"));
        let program = match path.ends_with(".core") {
            true => load(&std::fs::read_to_string(&path).unwrap()),
            false => load_surface_file(&path),
        };
        let counts = holds(&module(&program.unwrap(), 64));
        assert!(counts.values().sum::<usize>() > 0, "{path}");
    }

    // The module of a test run can have them too.
    let source = include_str!("slice1/checked_loop_latch.core");
    let (program, specs) = script::native_runs(source).unwrap();
    let ir = codegen::emit_native_harness_llvm(&program, &specs, 64).unwrap();
    assert!(holds(&codegen::align_loops(&ir))["vn2_ctrl_2"] == 2);

    // A module without a loop names no node.
    let plain = &LOOPS[LOOPS.find("control plain").unwrap()..];
    let ir = module(&load_surface(plain).unwrap(), 64);
    assert!(!ir.contains("llvm.loop"), "{ir}");
}

/// The controls of a module that give a value through an empty piece of
/// assembly, by their numbers, each as often as it does.
fn giving(ir: &str) -> Vec<usize> {
    let mut control = None;
    let mut found = Vec::new();
    for line in ir.lines() {
        if line.starts_with("define ") {
            let name = line.split_once("@vn2_ctrl_").map(|(_, name)| name);
            control = name.and_then(|name| name[..name.find('(')?].parse().ok());
        }
        if line.contains(" asm ") {
            found.push(control.expect("a control of the program"));
        }
    }
    found
}

#[test]
fn only_a_scan_gives_the_place_where_it_stopped_without_its_count_rb38() {
    let program = load_surface(LOOPS).unwrap();
    let find = giving(&codegen::emit_llvm(&program, 64).unwrap());
    assert_eq!(find, [0]);
    let harness = codegen::emit_native_harness_llvm(&program, &[], 64).unwrap();
    assert_eq!(giving(&harness), find, "a test runs the code of a program");

    // The two scans for the end of a run and the pass that counts the runs.
    let sort = include_str!("../../experiments/stable_ordering/v2/sort.rails");
    // A search for a bound halves its range, and `first_match` gives the
    // element that it found, not its place.
    let bounds = include_str!("../../experiments/ordered_bounds/v2/bounds.rails");
    let first = include_str!("../../experiments/first_match/v2/search.rails");
    for (source, expected) in [
        (sort, vec![0, 0, 1, 1, 8]),
        (bounds, vec![]),
        (first, vec![]),
    ] {
        let program = load_surface(source).unwrap();
        for bits in [64, 32] {
            let ir = codegen::emit_llvm(&program, bits).unwrap();
            assert_eq!(giving(&ir), expected, "{bits} bits");
        }
    }
}

#[test]
fn the_machine_code_of_a_small_loop_starts_at_a_multiple_of_32_rb37() {
    let program = load_surface(LOOPS).unwrap();
    let dir = std::env::temp_dir().join(format!("vn2_loop_alignment_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("loops.ll"), module(&program, 64)).unwrap();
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

#[test]
fn a_module_asks_for_the_place_of_its_loops_on_x86_64_alone_rb37() {
    let dir = std::env::temp_dir().join(format!("vn2_loop_option_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("loops.rails");
    std::fs::write(&file, LOOPS).unwrap();
    let vn2 = |options: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vn2"));
        let out = command.arg(options[0]).arg(&file).args(&options[1..]);
        let out = out.output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        out.status.success().then_some(text)
    };
    let program = load_surface(LOOPS).unwrap();
    for (bits, width) in [(64, "64"), (32, "32")] {
        let plain = codegen::emit_llvm(&program, bits).unwrap();
        assert!(!plain.contains("llvm.loop"));
        let wished = codegen::align_loops(&plain);
        assert_ne!(wished, plain);
        let here = if cfg!(target_arch = "x86_64") {
            &wished
        } else {
            &plain
        };
        for (options, module) in [
            (&["emit-llvm", "--usize", width][..], here),
            (
                &["emit-llvm", "--usize", width, "--align-loops", "yes"],
                &wished,
            ),
            (
                &["emit-llvm", "--align-loops", "no", "--usize", width],
                &plain,
            ),
        ] {
            assert_eq!(vn2(options).as_ref(), Some(module), "{options:?}");
        }
    }
    for refused in [
        &["emit-llvm", "--align-loops"][..],
        &["emit-llvm", "--align-loops", "32"],
        &["emit-llvm", "--usize", "16"],
        &["emit-c", "--align-loops", "yes"],
    ] {
        assert_eq!(vn2(refused), None, "{refused:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
