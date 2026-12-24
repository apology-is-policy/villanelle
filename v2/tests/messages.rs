//! What a message calls a declaration, and which file it is about ([U21] of
//! `docs/v2/surface.md`, findings RS69 and RS70): the reader gives the
//! declarations of a program names of their own, and a message writes each
//! as the file it is about would.

use villanelle_v2::{check, script, surface};

const UNIT: &str = "\
pub struct pack {x: u32}

pub control half(p: pack, by: u32) ■ got {v: u32}
│ ■ got {p.x ÷ by}
╵

pub struct bag<t> {v: t}

pub control pair() ■ got {p: pack}
│ ■ got {pack {8}}
╵
";

type Files<'a> = &'a [(&'a str, String)];

fn read_from<'a>(files: Files<'a>) -> impl FnMut(&str) -> Result<String, String> + Send + 'a {
    move |path: &str| {
        files
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, text)| text.clone())
            .ok_or_else(|| format!("no file `{path}`"))
    }
}

/// The message that refuses the program, from the reader, the resolver or
/// the checker.
fn refusal(files: Files) -> String {
    let elaborated = match surface::elaborate_with_files(files[0].0, &mut read_from(files)) {
        Ok(elaborated) => elaborated,
        Err(error) => return error.to_string(),
    };
    if let Some(Err(error)) = elaborated.resolve_templates() {
        return error.to_string();
    }
    let program = match elaborated.resolve() {
        Ok(program) => program,
        Err(error) => return error.to_string(),
    };
    match check::check(&program) {
        Ok(_) => "accepted".to_string(),
        Err(error) => error.to_string(),
    }
}

/// What the directives of the entry file report.
fn failures(files: Files) -> Vec<String> {
    script::check_surface_with_files(files[0].0, &files[0].1, &mut read_from(files)).failures
}

fn entry(body: &str) -> String {
    format!(
        "import \"lib/unit.rails\" as unit\n\npub control sample() ■ answer {{n: u32}}\n{body}\n╵\n"
    )
}

/// Compares every message before it fails, so that one run shows them all.
fn compare(cases: &[(Vec<(&str, String)>, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .map(|(files, expected)| (refusal(files), expected))
        .filter(|(said, expected)| said != *expected)
        .map(|(said, expected)| format!("expected {expected}\n     got {said}\n"))
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.concat());
}

#[test]
fn a_message_writes_an_imported_name_through_the_import_rs69() {
    let unit = |text: &str| ("lib/unit.rails", text.to_string());
    let with = |body: &str| vec![("entry.rails", entry(body)), unit(UNIT)];
    let safe = UNIT.replace("÷ by", "+% by");
    let writes = "\
extern control emit(x: u32) ■ sent
    uses console.write

pub control two(x: u32) ■ low
    uses console.write
│ Δ emit(x): sent → ■ low
╵
";
    let twice = "\
import \"lib/unit.rails\" as unit

pub control unit__half(x: u32) ■ low
│ ■ low
╵

";
    let sample = "pub control sample() ■ answer {n: u32}";
    compare(&[
        (
            with("│ p := unit.pack {7}\n│ ■ answer {p.y}"),
            "line 5: struct `unit.pack` has no field `y` [C1]",
        ),
        (
            with("│ ■ answer {unit.pack {7}}"),
            "line 4: `unit.pack` has type unit.pack, and u32 is expected [C1]",
        ),
        (
            with("│ Δ unit.half(unit.pack {7}): got {v} → ■ answer {v}"),
            "line 4: `unit.half` takes 2 values, and 1 are given [C1]",
        ),
        (
            with("│ b: unit.bag<u32> := unit.bag {7}\n│ ■ answer {b.q}"),
            "line 5: struct `unit.bag⟨u32⟩` has no field `q` [C1]",
        ),
        (
            with("│ ■ answer {7}"),
            "unit.half:4: divisor may be zero [P5] — on the entry history with by = 0",
        ),
        (
            vec![
                ("entry.rails", entry("│ Δ unit.two(3): low → ■ answer {1}")),
                unit(writes),
            ],
            "sample:4: `unit.two` uses effect `console.write`, which `sample` does not allow [F3]",
        ),
        // The entry file may use the very name that the reader would give.
        (
            vec![
                (
                    "entry.rails",
                    format!("{twice}{sample}\n│ Δ unit__half(1, 2): low → ■ answer {{1}}\n╵\n"),
                ),
                unit(&safe),
            ],
            "line 8: `unit__half` takes 1 values, and 2 are given [C1]",
        ),
        (
            vec![
                (
                    "entry.rails",
                    format!("{twice}{sample}\n│ Δ unit.half(3): got {{v}} → ■ answer {{v}}\n╵\n"),
                ),
                unit(&safe),
            ],
            "line 8: `unit.half` takes 2 values, and 1 are given [C1]",
        ),
    ]);
}

#[test]
fn a_message_names_a_file_that_the_entry_file_does_not_import_by_its_stem_rs69() {
    let first = "\
import \"unit.rails\" as inner

pub control make() ■ made {p: inner.pack}
│ Δ inner.pair(): got {p} → ■ made {p}
╵
";
    let program = |entry: &str, first: &str| {
        vec![
            ("entry.rails", entry.to_string()),
            ("lib/first.rails", first.to_string()),
            ("lib/unit.rails", UNIT.replace("÷ by", "+% by")),
        ]
    };
    let head = "import \"lib/first.rails\" as one\n\npub control sample() ■ answer {n: u32}\n";
    let good = format!("{head}│ Δ one.make(): made {{p}} → ■ answer {{p.x}}\n╵\n");
    compare(&[
        (program(&good, first), "accepted"),
        (
            program(&good.replace("p.x", "p.y"), first),
            "line 4: struct `unit.pack` has no field `y` [C1]",
        ),
        (
            program(&good, &first.replace("■ made {p}", "■ made {p.x}")),
            "line 4: in `lib/first.rails`: `inner.pack.x` has type u32, and inner.pack is expected [C1]",
        ),
    ]);
}

/// What is said of the types given for the parameters of a generic declaration
/// names it as anything else is named: through the import in the entry file,
/// and bare in its own.
#[test]
fn a_message_about_a_use_of_a_generic_declaration_names_it_as_its_file_would_rs73() {
    let more = "
pub trait sized
│ control size(it: &self) ■ got {n: u32}
╵

pub control each<t, u: sized>(x: t, y: u) ■ done
│ ■ done
╵

pub control ask<t>(x: u32) ■ done
│ ■ done
╵

pub copy struct two<t: copy> {a: t, b: t}
";
    let safe = UNIT.replace("÷ by", "+% by");
    let uses = |body: &str| {
        vec![
            ("entry.rails", entry(&format!("{body}\n│ ■ answer {{7}}"))),
            ("lib/unit.rails", format!("{safe}{more}")),
        ]
    };
    let inside = |line: &str| {
        let own = format!("\ncontrol own() ■ done\n│ {line}\n│ ■ done\n╵\n");
        vec![
            ("entry.rails", entry("│ ■ answer {7}")),
            ("lib/unit.rails", format!("{safe}{own}{more}")),
        ]
    };
    compare(&[
        (uses("│ x: u32 := 1"), "accepted"),
        (
            uses("│ Δ unit.ask(7): done"),
            "line 4: the type parameter `t` of `unit.ask` is not given by the types of its arguments [U20]",
        ),
        (
            uses("│ Δ unit.each(u32(1)): done"),
            "line 4: `unit.each` takes 2 arguments, and 1 are given [U20]",
        ),
        (
            uses("│ Δ unit.each(u32(1), u32(2)): done"),
            "line 4: `u32` has no implementation of `unit.sized`, which bounds the type parameter `u` of `unit.each` [U25]",
        ),
        (
            uses("│ p := unit.two {\"a\", \"b\"}"),
            "line 4: the type parameter `t` of `unit.two` takes a type of the kind `copy`, and `string` has the kind `drop` [U29]",
        ),
        (
            inside("Δ ask(7): done"),
            "line 14: in `lib/unit.rails`: the type parameter `t` of `ask` is not given by the types of its arguments [U20]",
        ),
        (
            inside("Δ each(u32(1), u32(2)): done"),
            "line 14: in `lib/unit.rails`: `u32` has no implementation of `sized`, which bounds the type parameter `u` of `each` [U25]",
        ),
    ]);
}

#[test]
fn an_error_of_an_imported_file_names_the_file_with_its_line_rs70() {
    let with = |text: String| {
        vec![
            ("entry.rails", entry("│ ■ answer {7}")),
            ("lib/unit.rails", text),
        ]
    };
    let generic = "
pub control open<t>(b: bag<t>) ■ got {v: t}
│ ■ got {b.q}
╵
";
    compare(&[
        (
            with(UNIT.replace("p.x", "p.y")),
            "line 4: in `lib/unit.rails`: struct `pack` has no field `y` [C1]",
        ),
        (
            with(UNIT.replace("pack {8}", "8")),
            "line 10: in `lib/unit.rails`: the integer 8 stands where pack is expected [C1]",
        ),
        (
            with(format!("{UNIT}{generic}")),
            "line 14: in `lib/unit.rails`: struct `bag⟨‹open.t›⟩` has no field `q` [C1]",
        ),
        // What the reader itself refuses named the file before.
        (
            with(UNIT.replace("÷ by", "÷")),
            "line 4: in `lib/unit.rails`: expected an expression, found rightbrace [G8]",
        ),
        (
            with(UNIT.replace("v: u32}", "v: u33}")),
            "line 3: in `lib/unit.rails`: `u33` is not a declared type [C1]",
        ),
    ]);
}

/// A message of the reader about an imported file writes the names of that file
/// as the file does, and not as the entry file would (`unit.half`).
#[test]
fn a_message_of_the_reader_writes_names_as_the_file_it_is_about_rs69() {
    let with = |line: &str| {
        let more = format!(
            "\npub control twice(p: pack) ■ low {{v: u32}} │ none\n│ {line}\n│ ■ none\n╵\n\n\
             control sides(p: pack) ■ low {{v: u32}} │ high\n│ ■ high\n╵\n"
        );
        vec![
            ("entry.rails", entry("│ ■ answer {7}")),
            ("lib/unit.rails", format!("{UNIT}{more}")),
        ]
    };
    compare(&[
        (
            with("v := sides(p)"),
            "line 14: in `lib/unit.rails`: `v := sides(…)` binds the one field of the one alternative of an operation that has exactly that, and `sides` has 2 alternatives; decide it with `Δ` [U6]",
        ),
        (
            with("Δ sides(p): low {v} │ high → ■ high"),
            "line 14: in `lib/unit.rails`: `high` is not an alternative of `twice` [U15]",
        ),
        (
            with("forward sides(p)"),
            "line 14: in `lib/unit.rails`: `forward sides` requires `high` to be an own entry of `twice` [U14]",
        ),
        (
            with("v: bag<u8, u8> := 1"),
            "line 14: in `lib/unit.rails`: `bag` takes 1 types, and 2 are given [U24]",
        ),
    ]);
}

/// The resolver goes through the declarations of all files kind by kind, and
/// says of each error which declaration it is about.
#[test]
fn an_error_in_any_kind_of_declaration_names_its_file_rs70() {
    let with = |unit: &str| {
        // Each kind of declaration in the entry file too, which would be named
        // where the file of the faulty one is not noted.
        let own = "\
struct mine {k: u8}
variant yours: here │ there
outcome ours: ok
function own(x: u8): u8 := x

boundary quiet(tag: u8)
│ terminate
╵
contingency(m: string)
│ terminate
╵
";
        vec![
            ("entry.rails", format!("{}\n{own}", entry("│ ■ answer {7}"))),
            (
                "lib/unit.rails",
                format!("{unit}\npub control go() ■ done\n│ ■ done\n╵\n"),
            ),
        ]
    };
    let guard = "\
boundary guard(tag: &string)
│ terminate
╵
contingency(m: string)
│ terminate
╵
";
    let apply = "\
pub control apply(value: &cell<u8>, probe: (&cell<u8>) ■ done) ■ done
│ Δ probe(value): done
│ ■ done
╵

control tell(x: &cell<u8>) ■ done
│ ■ done
╵

pub control both(own: &cell<u8>) ■ done
│ Δ apply(own, tell): done
│ ■ done
╵
";
    compare(&[
        (
            with("pub copy variant word\n├ letters {text: string}\n└ none\n"),
            "line 1: in `lib/unit.rails`: `copy variant word` has a field whose type is not `copy` [T1]",
        ),
        (
            with("pub variant word\n├ letters {text: string}\n└ letters {n: u8}\n"),
            "line 1: in `lib/unit.rails`: variant `word` lists constructor `letters` twice [W7]",
        ),
        (
            with("pub struct ring {next: ring}\n"),
            "line 1: in `lib/unit.rails`: type `ring` contains itself by value [T1]",
        ),
        // The kind of `late` is not known yet where `map<late, u8>` is read.
        (
            with("pub struct outer {m: map<late, u8>}\npub struct late {x: f64}\n"),
            "line 1: in `lib/unit.rails`: the key type late of a map holds a float, which has no order of its own [C1]",
        ),
        (
            with(
                "pub variant outer\n├ some {m: map<late, u8>}\n└ none\npub variant late\n├ w {x: f64}\n└ n\n",
            ),
            "line 1: in `lib/unit.rails`: the key type late of a map holds a float, which has no order of its own [C1]",
        ),
        (
            with(
                "extern resource handle\npub outcome outer: some {m: future<late>} │ none\npub struct late {r: handle}\n",
            ),
            "line 2: in `lib/unit.rails`: `future⟨late⟩` is of a type of the kind `must`: what is promised is `copy` or `drop`, since what was given and is not taken is destroyed with the future [W17]",
        ),
        (
            with("pub copy struct word {text: string}\n"),
            "line 1: in `lib/unit.rails`: `copy struct word` has a field whose type is not `copy` [T1]",
        ),
        (
            with("struct a {x: u8}\nstruct a {x: u8}\n"),
            "line 2: in `lib/unit.rails`: type `a` is declared twice [C1]",
        ),
        (
            with("variant a: b │ c\nvariant a: b │ c\n"),
            "line 2: in `lib/unit.rails`: type `a` is declared twice [C1]",
        ),
        (
            with("extern resource a\nextern resource a\n"),
            "line 2: in `lib/unit.rails`: type `a` is declared twice [C1]",
        ),
        (
            with("pub struct a {x: u8, x: u8}\n"),
            "line 1: in `lib/unit.rails`: the field `x` is named twice [W4]",
        ),
        (
            with("pub outcome a: ok {n: &u8}\n"),
            "line 1: in `lib/unit.rails`: `outcome⟨K⟩` is not allowed when a payload contains a borrow [T6]",
        ),
        (
            with("pub function f(x: u32, x: u32): u32 := x\n"),
            "line 1: in `lib/unit.rails`: the parameter `x` is named twice [W4]",
        ),
        (
            with("pub function f(x: u32): u32 := true\n"),
            "line 1: in `lib/unit.rails`: a bool stands where u32 is expected [C1]",
        ),
        (
            with("pub control h(x: u32) ⊢ x ■ done\n│ ■ done\n╵\n"),
            "line 1: in `lib/unit.rails`: `x` has the type u32, and bool is expected [C1]",
        ),
        (
            with(
                "boundary guard(tag: u8)\n│ x: u8 := true\n│ terminate\n╵\ncontingency(m: string)\n│ terminate\n╵\n",
            ),
            "line 2: in `lib/unit.rails`: a bool stands where u8 is expected [C1]",
        ),
        // A declaration of the host has one name in every file ([U23]), and is
        // still written in one of them.
        (
            with("extern control h(x: cell<u8>) ■ done uses io\n"),
            "line 1: in `lib/unit.rails`: the parameter `x` of the extern control `h` has the type `cell⟨u8⟩`, which holds a cell: a host is lent the contents, by an opening [W16]",
        ),
        (
            with(guard),
            "line 1: in `lib/unit.rails`: boundary parameter `tag` has type `&string`, which contains a borrow or view [F6]",
        ),
        (
            with(apply),
            "line 11: in `lib/unit.rails`: `tell` is given for a parameter of control type, and is not pure [W14]",
        ),
    ]);
}

#[test]
fn a_message_writes_a_name_that_shares_an_operation_as_declared_rs69() {
    let alone = |text: &str| vec![("entry.rails", text.to_string())];
    compare(&[
        (
            alone("pub control trim(x: u32) ■ got {v: u32}\n│ ■ got {x + 1}\n╵\n"),
            "trim:2: arithmetic result may overflow `u32` [P5] — on the entry history with x = 4294967295",
        ),
        (
            alone(
                "control apply(trim: (u32) → u32) ■ got {v: u32}\n│ ■ got {trim(1, 2)}\n╵\n\n\
                 pub control sample() ■ answer {n: u32}\n\
                 │ Δ apply(x ↦ x): got {v} → ■ answer {v}\n╵\n",
            ),
            "line 2: `trim` takes 1 arguments, and 2 are given [C1]",
        ),
    ]);
}

#[test]
fn a_run_ends_with_the_names_of_the_files_and_its_own_strings_rs69() {
    let unit = format!(
        "{UNIT}\npub control name() ■ got {{s: string, p: pack}}\n\
         │ ■ got {{\"\\\" unit__half\", pack {{8}}}}\n╵\n"
    );
    let files = |entry: String| vec![("entry.rails", entry), ("lib/unit.rails", unit.clone())];
    let zero = entry("│ Δ unit.half(unit.pack {7}, 0): got {v} → ■ answer {v}");
    assert_eq!(
        failures(&files(format!(
            "{zero}\n//! run sample() => done answer {{7}}\n"
        ))),
        [
            "line 7: run sample: expected done answer {7}, got: stuck X7 E-Arith at unit.half:4: 7 ÷ 0: the divisor is zero"
        ]
    );
    let text = "\
import \"lib/unit.rails\" as unit

pub control sample() ■ answer {s: string, p: unit.pack}
│ Δ unit.name(): got {s, p} → ■ answer {s, p}
╵
";
    assert_eq!(
        failures(&files(format!(
            "{text}\n//! run sample() => done answer {{\"unit.half\", unit.pack {{8}}}}\n"
        ))),
        [
            "line 7: run sample: expected done answer {\"unit.half\", unit.pack {8}}, \
             got: done answer {\"\\\" unit__half\", unit.pack {8}}"
        ]
    );
}

/// What is wrong in an imported file is said with the names of that file,
/// by the reader and of the control of an implementation too.
#[test]
fn a_message_about_an_imported_file_has_the_names_of_that_file_rs69() {
    let short = "\
pub control half(n: u32) ■ got {v: u32}
│ ■ got {n ÷ 2}
╵

pub control both() ■ got {v: u32}
│ Δ half(): got {v} → ■ got {v}
╵
";
    let rule = "\
pub trait measure
│ type item
│ control size(rule: &self, value: &item) ■ small │ large {excess: u8}
╵

pub struct up_to {limit: u8}

pub control floor(x: u8) ⊢ x ≥ 1 ■ got {v: u8}
│ ■ got {x - 1}
╵

implement measure for up_to
│ type item := u8
│ control size(rule: &self, value: &u8) ■ small │ large {excess: u8}
│ │ ? value ≤ rule.limit → ■ small
│ │ Δ floor(value - value): got {v} → ■ large {v}
│ ╵
╵
";
    let files = |unit: &str| {
        vec![
            ("entry.rails", entry("│ ■ answer {1}")),
            ("lib/unit.rails", unit.to_string()),
        ]
    };
    compare(&[
        (
            files(short),
            "line 6: in `lib/unit.rails`: `half` takes 1 values, and 0 are given [C1]",
        ),
        (
            files(rule),
            "unit.measure⟨unit.up_to⟩.size:16: precondition of `floor` may not hold [P3] \
             — on the entry history with value = 1",
        ),
    ]);
}

/// The control of an implementation has a name that begins with its trait's, and
/// a message about it is about the file of the implementation, not the trait's.
#[test]
fn a_message_about_an_implementation_is_about_its_own_file_rs70() {
    let with = |line: &str| {
        let rule = format!(
            "\
import \"unit.rails\" as unit

pub struct up_to {{limit: u8}}

pub control floor(x: u8) ⊢ x ≥ 1 ■ got {{v: u8}}
│ ■ got {{x - 1}}
╵

implement unit.measure for up_to
│ control size(rule: &self, value: u8) ■ small │ large {{excess: u8}}
│ │ ? value ≤ rule.limit → ■ small
│ │ {line}
│ ╵
╵
"
        );
        let measure = "\
pub trait measure
│ control size(rule: &self, value: u8) ■ small │ large {excess: u8}
╵
";
        let entry = entry("│ ■ answer {1}").replace("lib/unit.rails", "lib/rule.rails");
        vec![
            ("entry.rails", entry),
            ("lib/rule.rails", rule),
            ("lib/unit.rails", measure.to_string()),
        ]
    };
    compare(&[
        (with("■ large {value - rule.limit}"), "accepted"),
        (
            with("■ large {value - rule.top}"),
            "line 12: in `lib/rule.rails`: struct `up_to` has no field `top` [C1]",
        ),
        (
            with("Δ floor(value - value): got {v} → ■ large {v}"),
            "unit.measure⟨unit.up_to⟩.size:12: precondition of `floor` may not hold [P3] \
             — on the entry history with value = 1",
        ),
    ]);
}

/// A warning names the control as the entry file does, and what it is about
/// as the file of the control does.
#[test]
fn a_warning_has_the_names_of_its_file_rs69() {
    let unit = "\
pub control one(x: u32)
    ■ low
    ■ high ⇐ x ≥ 5
│ ? x ≥ 5 → ■ high
│ ■ low
╵

pub control pick() ■ got {v: u32}
│ Δ one(3)
│ ├ low  → ■ got {1}
│ └ high → ■ got {2}
╵
";
    let files = [
        ("entry.rails", entry("│ ■ answer {1}")),
        ("lib/unit.rails", unit.to_string()),
    ];
    let elaborated = surface::elaborate_with_files("entry.rails", &mut read_from(&files));
    let program = elaborated.unwrap().resolve().unwrap();
    let warnings = check::check(&program).unwrap().warnings;
    let said: Vec<String> = warnings
        .iter()
        .map(|w| format!("{}:{}: {} [{}]", w.control, w.line, w.message, w.clause))
        .collect();
    assert_eq!(
        said,
        [
            "unit.pick:9: the alternative `high` of `one` cannot happen here; mark its arm `→ ⊥` [U16]"
        ]
    );
}

/// A counterexample is a run, and a name that the run never gave a value has
/// none in it ([M2]). A report said `k = 0` and `v = 0` of such names.
#[test]
fn a_counterexample_shows_the_names_that_have_a_value_rc59() {
    let refusal = |source: &str| {
        let program = villanelle_v2::load(source).expect("a program");
        check::check(&program).expect_err("a refusal").to_string()
    };
    let decided = "\
extern control e() ■ { ok {v : u8} │ no {} } uses io
control c(x : u8, z : u8) ■ { some {n : u8} } uses io
⊤ ▷ t : ? x ≥ 1
t.true ▷ k : u8 := z
¬t.true ▷ g : u8 := z
⊤ ▷ d : Δ e() ▸ ok {v} │ no {}
⊤ ▷ ■ some {200 ÷ z}
";
    assert_eq!(
        refusal(decided),
        "c:7: divisor may be zero [P5] — on history [t.false, d.no] with g = 0, x = 0, z = 0"
    );
    assert_eq!(
        refusal(&decided.replace("⊤ ▷ ■ some {200 ÷ z}", "t.true ∧ d.ok ▷ ■ some {200 ÷ z}")),
        "c:7: divisor may be zero [P5] — on history [t.true, d.ok] with k = 0, v = 0, x = 1, z = 0"
    );
    // A name of a boundary or of a loop's body is gone after it.
    let boundary = "\
control c(n : u8) ■ { some {k : u8} } uses io
⊤ ▷ b : boundary {
    ⊤ ▷ v : u8 := n
} contingency (m : string) {
    ⊤ ▷ ⊥
}
⊤ ▷ ■ some {10 ÷ n}
";
    assert_eq!(
        refusal(boundary),
        "c:7: divisor may be zero [P5] — on history [b.done] with n = 0"
    );
    let in_a_loop = "\
control c(n : u8) ■ { some {k : u8} } uses io
⊤ ▷ ~w : u8 := 1
⊤ ▷ l : ↻ turn(i : u8 := 0) {
    ⊤ ▷ b : boundary {
        ⊤ ▷ ~v : u8 := n
        ⊤ ▷ v ← 3
        ⊤ ▷ w ← 2
    } contingency (m : string) {
        ⊤ ▷ ⊥
    }
    ⊤ ▷ □ stop {}
} ▸ stop {}
⊤ ▷ ■ some {10 ÷ n}
";
    assert_eq!(
        refusal(in_a_loop),
        "c:13: divisor may be zero [P5] — on history [l.stop, b.done] with n = 0, w = 2"
    );
    // The same for the length of a name ([M7]), and no remark compares it.
    let vector = "\
control c(x : u8, y : [i16]) ⊢ len(y) = 3 ■ { some {n : usize} }
⊤ ▷ t : ? x ≥ 1
t.true ▷ ~m : [i16] := y
t.true ▷ ⊢ len(m) = 3
⊤ ▷ m[1] ← 4
⊤ ▷ ■ some {0}
";
    assert_eq!(
        refusal(vector),
        "c:5: `m` may not be bound on this history [O2] — on history [t.false] with len(y) = 3, x = 0"
    );
}

/// A directive names a type as its file does (section 6 of
/// `docs/v2/oracle.md`): an imported variant, struct and instance, a view in
/// the answer of a host, a type of a file that the entry does not import, by
/// its stem, and a type of the entry that shares its name with a control.
#[test]
fn a_directive_writes_a_type_as_its_file_does_rs71() {
    let shapes = "\
import \"inner.rails\" as inner

pub copy struct pack {x: u32}

pub struct pair<t> {a: t, b: t}

pub view struct window {seen: &pack}

pub variant shape
├ dot
└ square {side: pack}

pub control side(s: shape) ■ got {p: pack} │ none
│ Δ s
│ ├ dot           → ■ none
│ └ square {side} → ■ got {side}
╵

pub control deep() ■ got {d: inner.depth}
│ ■ got {inner.depth.at {3}}
╵
";
    let inner = "pub variant depth\n├ top\n└ at {n: u32}\n";
    let head = "\
import \"lib/shapes.rails\" as shapes
import \"lib/shapes.rails\" as also

variant signal
├ off
└ on {n: u32}

extern control look(p: &shapes.pack) ■ seen {w: shapes.window ∈ p}

pub control signal(s: signal) ■ answer {s: signal}
│ ■ answer {s}
╵

pub control sides(s: shapes.shape, t: shapes.pair<shapes.pack>) ■ got {p: shapes.pack} │ none
│ Δ shapes.side(s)
│ ├ got {p} → ■ got {t.b}
│ └ none    → ■ none
╵

pub control watch(p: &shapes.pack) ■ got {x: u32}
│ Δ look(p): seen {w} → ■ got {w.seen.x}
╵

pub control deep() ■ got {d: shapes.pack} │ far
│ Δ shapes.deep(): got {d} → ■ far
╵

";
    let run = |directive: &str| {
        let files = vec![
            ("entry.rails", format!("{head}//! run {directive}\n")),
            ("lib/shapes.rails", shapes.to_string()),
            ("lib/inner.rails", inner.to_string()),
        ];
        failures(&files)
    };
    for accepted in [
        "sides(shapes.shape.dot, shapes.pair⟨shapes.pack⟩ {shapes.pack {1}, shapes.pack {2}}) => done none",
        "sides(shapes.shape.square {shapes.pack {7}}, shapes.pair⟨shapes.pack⟩ {shapes.pack {1}, shapes.pack {2}}) => done got {shapes.pack {2}}",
        "sides(also.shape.square {also.pack {7}}, also.pair⟨shapes.pack⟩ {also.pack {1}, shapes.pack {2}}) => done got {also.pack {2}}",
        "sides(shapes__shape.dot, shapes__pair⟨shapes__pack⟩ {shapes__pack {1}, shapes__pack {2}}) => done none",
        "watch(shapes.pack {4}) with [look -> seen {shapes.window {&p}}] => done got {4}",
        "signal(signal.on {3}) => done answer {signal.on {3}}",
    ] {
        assert_eq!(run(accepted), [""; 0], "{accepted}");
    }
    for (refused, said) in [
        (
            "signal(signal.up) => done answer {signal.off}",
            "`signal` has no constructor `up`",
        ),
        (
            "signal(shapes.signal.off) => done answer {signal.off}",
            "`shapes.signal` is not a variant in this program",
        ),
        (
            "sides(shape.dot, 1) => done none",
            "`shape` is not a variant in this program",
        ),
        (
            "sides(shapes.shape.round, 1) => done none",
            "`shapes.shape` has no constructor `round`",
        ),
        (
            "watch(pack {4}) => done got {4}",
            "`pack` is not a struct in this program",
        ),
        (
            "watch(inner.pack {4}) => done got {4}",
            "`inner` is not a variant in this program",
        ),
    ] {
        assert_eq!(run(refused), [format!("line 28: {said}")], "{refused}");
    }
}
