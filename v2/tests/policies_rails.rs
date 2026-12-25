//! Policies in Rails ([Y13], [U30], [U31], [U32] of `docs/v2/surface.md`):
//! what the reader makes of one, how the formatter writes it, and that the
//! policies of `docs/v2/policies.md` are read as that page has them.

use std::collections::BTreeMap;

use villanelle_v2::surface::{self, Elaborated};
use villanelle_v2::syntax::Declaration;
use villanelle_v2::{resolve, text};

const PAGE: &str = include_str!("../../docs/v2/policies.md");

/// The operations that the policies of this file speak of.
const HOST: &str = "\
extern resource link on fault release
extern control dial(host: &string) ■ up {to: link} │ …troubles faults uses net.open
extern control read(from: &~link) ■ some {byte: u8} │ closed faults uses net.read
extern control peek(from: &link) ■ ready │ quiet uses net.read
extern control copy_all(from: &~link, to: &~link) ■ done uses net.read, net.write
extern control pause(turns: u8) ■ done uses clock

outcome troubles: slow │ stuck

boundary guard(held: u8)
│ Δ emit(\"held {held}\"): done
╵
contingency(why: string)
│ escalate
╵

control tick(turns: u8) ■ ok │ …troubles uses clock
│ Δ pause(turns): done
│ ■ ok
╵

control tock(turns: u8) ■ auto
│ Δ tick(turns): ok │ …troubles → ■ late
│ ■ ok
╵

";

fn program(rest: &str) -> String {
    format!("{HOST}{rest}\n")
}

fn elaborated(source: &str) -> Elaborated {
    surface::elaborate_with_warnings(source).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// The policies and requirements of the core program, and the resources that
/// keep one, as the core text writes them without indentation. The program
/// resolves, and so does its print.
fn core(elaborated: &Elaborated) -> String {
    elaborated
        .resolve()
        .unwrap_or_else(|error| panic!("{error}"));
    let mut closed = elaborated.closed_program().expect("a closed program");
    let printed = closed.print();
    let read = text::parse(&printed).unwrap_or_else(|error| panic!("{error}\n{printed}"));
    resolve::resolve(&read).unwrap_or_else(|error| panic!("{error}\n{printed}"));
    closed.declarations.retain(|declaration| match declaration {
        Declaration::Policy(_) | Declaration::Require(_) => true,
        Declaration::Resource(resource) => !resource.keeps.is_empty(),
        _ => false,
    });
    let lines: Vec<String> = closed
        .print()
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| line.trim().to_string())
        .collect();
    lines.join("\n")
}

/// `HOST` with `rest` is read as the policies `expected`, and the formatter
/// leaves it as it is.
fn read_as(rest: &str, expected: &str) {
    let source = program(rest);
    assert_eq!(core(&elaborated(&source)), expected, "{rest}");
    formats_to(rest, rest);
}

/// The formatter writes `HOST` with `written` as `HOST` with `canonical`,
/// which it leaves alone and which says the same.
fn formats_to(written: &str, canonical: &str) {
    let formatted = surface::format(&program(written)).expect("formats");
    let formatted = formatted.strip_prefix(HOST).expect("the operations stay");
    assert_eq!(formatted, format!("{canonical}\n"));
    let again = surface::format(&program(canonical)).expect("formats");
    assert_eq!(again, program(canonical));
    assert_eq!(
        core(&elaborated(&program(written))),
        core(&elaborated(&program(canonical)))
    );
}

/// The reader refuses `HOST` with `rest` by `clause`, `line` lines after the
/// first one of `rest`, with `words` in the reason.
fn refused(clause: &str, line: usize, words: &str, rest: &str) {
    let source = program(rest);
    let of = |clause_found: &str, at: u32, message: &str| {
        assert!(
            clause_found == clause
                && message.contains(words)
                && at as usize == HOST.lines().count() + line + 1,
            "[{clause}] {words}: line {at}: {message} [{clause_found}]\n{rest}"
        );
    };
    match surface::elaborate_with_warnings(&source) {
        Err(error) => of(error.clause, error.line, &error.message),
        Ok(elaborated) => match elaborated.resolve() {
            Err(error) => of(error.clause, error.line, &error.message),
            Ok(_) => panic!("[{clause}] nothing refuses it\n{rest}"),
        },
    }
}

/// [U30]: an alternative without an arrow stays, a group stands for its
/// alternatives without a step of their own, and the steps of the core are in
/// the order of the contract, `fault` last. That of `tock` is inferred, with
/// `late` first.
#[test]
fn the_lines_of_a_policy_are_those_of_the_core() {
    read_as(
        "\
policy polite
│ closed
│ ├ dial: up → open │ stuck → ⊥ │ …troubles │ fault → closed
│ ├ tock: ok │ late → open
│ ├ emit: done → ⊥
│ ├ uses net.read → ⊥
│ └ ■ late → ⊥
│ open
│ ├ tick
│ │ ├ ok → closed
│ │ └ …troubles
│ └ ■ → ⊥
╵

require tock satisfies polite",
        "\
policy polite {
closed {
dial ▸ up → open │ slow → closed │ stuck → ⊥ │ fault → closed
tock ▸ late → open │ ok → closed
emit ▸ done → ⊥
uses net.read → ⊥
■ late → ⊥
}
open {
tick ▸ ok → closed │ slow → open │ stuck → open
■ → ⊥
}
}
require tock satisfies polite",
    );
}

/// [U30], [U31]: a policy with a subject, kept by a resource.
#[test]
fn a_policy_with_a_subject_is_kept_by_its_resource() {
    let rest = "\
policy listens(c: link)
│ up
│ ├ read(c): some │ closed → down │ fault → down
│ ├ peek(c)         → ⊥
│ └ copy_all(to: c) → ⊥
│ down
╵

policy rests(c: link)
│ on
╵";
    let kept = program(rest).replace(
        "extern resource link on",
        "extern resource link keeps listens, rests on",
    );
    assert_eq!(surface::format(&kept).expect("formats"), kept);
    assert_eq!(
        core(&elaborated(&kept)),
        "\
extern resource link keeps listens, rests on fault release
policy listens(c : link) {
up {
read(c) ▸ some → up │ closed → down │ fault → down
peek(c) → ⊥
copy_all(to: c) → ⊥
}
down {}
}
policy rests(c : link) {
on {}
}"
    );
    let resolved = elaborated(&kept).resolve().expect("resolves");
    assert_eq!(resolved.resources[0].keeps, [0, 1]);
}

/// [W19], [U30]: a line for a generic control is one for each instance of the
/// program, and so is a requirement. The line of one without an instance is
/// read all the same. The program of the abstract instances has no policy.
#[test]
fn a_generic_control_stands_for_its_instances() {
    let source = program(
        "\
control keep<item: copy>(x: item) ■ kept {y: item}
│ ■ kept {x}
╵

control never<item: copy>(x: item) ■ kept {y: item}
│ ■ kept {x}
╵

control main() ■ ok
│ Δ keep(u8(1)): kept {a}
│ Δ keep(u16(2)): kept {b}
│ ■ ok
╵

policy once
│ on
│ ├ keep: kept → off
│ └ never → ⊥
│ off
╵

require keep satisfies once",
    );
    let read = elaborated(&source);
    assert_eq!(
        core(&read),
        "\
policy once {
on {
keep⟨u8⟩ ▸ kept → off
keep⟨u16⟩ ▸ kept → off
}
off {}
}
require keep⟨u8⟩ satisfies once
require keep⟨u16⟩ satisfies once"
    );
    let abstract_ones = read
        .resolve_templates()
        .expect("templates")
        .expect("resolve");
    assert!(abstract_ones.policies.is_empty() && !abstract_ones.has_policies_in_force());
    let wrong = source.replace("never → ⊥", "never: lost → off");
    let error = surface::elaborate_with_warnings(&wrong).expect_err("no alternative");
    assert!(
        error
            .message
            .contains("`lost` is no alternative of `never`"),
        "{error}"
    );
}

/// [Y13], [G8], [G9], [G10]: the plain form, the words and what is too wide
/// for a line are written on rails, and the rest as it was.
#[test]
fn the_formatter_draws_a_policy() {
    formats_to(
        "\
pub policy p(c: link) {
    up {
        read(c): some | closed -> down | fault -> impossible;
        peek(c): ready | quiet
        copy_all(to: c) -> impossible copy_all(from: c) -> impossible
    }

    ┄ Nothing more.
    down {
        uses net.read -> impossible ┄ at all
    }
}",
        "\
pub policy p(c: link)
│ up
│ ├ read(c): some │ closed → down │ fault → ⊥
│ ├ peek(c): ready │ quiet
│ ├ copy_all(to: c)   → ⊥
│ └ copy_all(from: c) → ⊥
│ ┄ Nothing more.
│ down
│ └ uses net.read → ⊥ ┄ at all
╵",
    );
    // Lines of one kind next to each other are aligned, and no others.
    formats_to(
        "\
policy p
│ first ┄ begins
│ ┄ on a line of its own
│ ├ tick: ok→second│…troubles
│ ├ emit:   done
│ ├ dial → ⊥
│ ├ peek → ⊥
│ ├ uses clock → ⊥
│ ├ uses net.write → ⊥
│ ├ ■ → ⊥
│ └ ■ late → ⊥
│
│
│ second
│ ├ tick
│ │ ├ ok
│ │ ├ slow → first
│ │ └ stuck → ⊥ ┄ never
│ └ dial
│   ├ up → ⊥
│   ├ …troubles
│   └ fault
│
╵",
        "\
policy p
│ first ┄ begins
│ ┄ on a line of its own
│ ├ tick: ok → second │ …troubles
│ ├ emit: done
│ ├ dial → ⊥
│ ├ peek → ⊥
│ ├ uses clock     → ⊥
│ ├ uses net.write → ⊥
│ ├ ■      → ⊥
│ └ ■ late → ⊥
│
│ second
│ ├ tick
│ │ ├ ok
│ │ ├ slow  → first
│ │ └ stuck → ⊥ ┄ never
│ └ dial
│   ├ up → ⊥
│   ├ …troubles
│   └ fault
╵",
    );
    // 100 columns, and two more: the steps go below the operation.
    for (length, wide) in [(35, false), (36, true)] {
        let state = "s".repeat(length);
        let policy = |lines: &str| {
            format!("policy p\n│ {state}\n{lines}│ └ emit: done\n╵").replace("STATE", &state)
        };
        let on_one_line = policy("│ ├ tick: ok → STATE │ …troubles → STATE\n");
        let below = policy("│ ├ tick\n│ │ ├ ok        → STATE\n│ │ └ …troubles → STATE\n");
        let width = on_one_line.lines().map(|line| line.chars().count()).max();
        assert_eq!(width, Some(if wide { 102 } else { 100 }));
        formats_to(&on_one_line, if wide { &below } else { &on_one_line });
    }
    formats_to(
        "policy p { on {} }\nrequire tick satisfies\n    p",
        "policy p\n│ on\n╵\nrequire tick satisfies\n        p",
    );
}

/// [Y13]: how the rails of a policy stand.
#[test]
fn y13_the_rails_of_a_policy() {
    for (line, words, rest) in [
        (0, "the rail of `p` is not closed", "policy p\n│ on"),
        (0, "unexpected tokens after the name", "policy p: on"),
        (1, "stand on its rail `│ `", "policy p\non\n╵"),
        (2, "must stand alone", "policy p\n│ on\n╵ on"),
        (
            1,
            "the first line of a policy names a state",
            "policy p\n│ └ emit → ⊥\n╵",
        ),
        (3, "end with `└`", "policy p\n│ on\n│ ├ emit → ⊥\n│ off\n╵"),
        (2, "begins with `└ `", "policy p\n│ on\n│ ├ emit → ⊥\n╵"),
        (
            3,
            "no line of the state may follow `└`",
            "policy p\n│ on\n│ └ emit → ⊥\n│ └ tick → ⊥\n╵",
        ),
        (1, "a state stands alone", "policy p\n│  on\n╵"),
        (1, "unexpected", "policy p\n│ on off\n╵"),
        (2, "unexpected", "policy p\n│ on\n│ └ emit → ⊥ emit → ⊥\n╵"),
        (
            3,
            "unexpected",
            "policy p\n│ on\n│ └ emit\n│   └ done → on on\n╵",
        ),
        (
            2,
            "a step stands below the operation",
            "policy p\n│ on\n│ │ └ done\n╵",
        ),
        (
            3,
            "a step stands below the operation",
            "policy p\n│ on\n│ └ emit → ⊥\n│   └ done\n╵",
        ),
        (
            3,
            "a step stands below the operation",
            "policy p\n│ on\n│ └ emit: done\n│   └ done\n╵",
        ),
        (
            3,
            "carries the rail",
            "policy p\n│ on\n│ ├ emit\n│   └ done\n│ └ tick → ⊥\n╵",
        ),
        (
            3,
            "carries the rail",
            "policy p\n│ on\n│ └ emit\n│ │ └ done\n╵",
        ),
        (
            4,
            "no step of the operation may follow `└`",
            "policy p\n│ on\n│ └ emit\n│   └ done\n│   └ done\n╵",
        ),
        (
            4,
            "the steps of the operation above end",
            "policy p\n│ on\n│ ├ emit\n│ │ ├ done\n│ └ tick → ⊥\n╵",
        ),
        (
            3,
            "the steps of the operation above end",
            "policy p\n│ on\n│ └ emit\n│ off\n╵",
        ),
        (
            3,
            "begins with `└ `",
            "policy p\n│ on\n│ └ emit\n│   ├ done\n╵",
        ),
    ] {
        refused("Y13", line, words, rest);
    }
}

#[test]
fn u30_a_policy_names_operations_and_their_alternatives() {
    let on = |line: &str| format!("policy p\n│ on\n│ └ {line}\n│ off\n╵");
    for (words, line) in [
        (
            "`lost` is no alternative of `peek`",
            "peek: ready │ quiet │ lost",
        ),
        ("does not say where `quiet` leads", "peek: ready"),
        ("does not say where `stuck` leads", "tick: ok │ slow"),
        ("does not say where `late` leads", "tock: ok"),
        (
            "`ready` is listed twice",
            "peek: ready │ quiet │ ready → off",
        ),
        (
            "`troubles` is listed twice",
            "tick: ok │ …troubles │ …troubles → off",
        ),
        (
            "does not include an outcome group `troubles`",
            "peek: ready │ …troubles",
        ),
        (
            "does not include an outcome group `others`",
            "peek: ready │ …others",
        ),
        (
            "every alternative of `…troubles` has a step",
            "tick: ok │ slow │ stuck │ …troubles",
        ),
        ("does not say where `fault` leads", "read: some │ closed"),
        (
            "the signature of `peek` does not say `faults`",
            "peek: ready │ quiet │ fault",
        ),
        (
            "`fault` is listed twice",
            "read: some │ closed │ fault │ fault",
        ),
        ("`knock` is no control of the program", "knock → ⊥"),
        ("`push` is no control of the program", "push → ⊥"),
        ("`guard` is a named boundary", "guard → ⊥"),
        ("expected `→ ⊥`", "uses net.read"),
        ("expected `⊥` after `→`", "emit → off"),
        ("expected `⊥` after `→`", "■ ok → off"),
        ("expected the name of an operation", "↑ on"),
        ("a state of the policy or `⊥`", "emit: done →"),
    ] {
        refused("U30", 2, words, &on(line));
    }
    refused("U30", 0, "has no state", "policy p\n╵");
    refused("U30", 0, "has no state", "policy p {}");
    refused(
        "U30",
        0,
        "expected `→ ⊥`, or `:`",
        "policy p { on { emit } }",
    );
    refused(
        "G9",
        0,
        "unexpected tokens after a policy",
        "policy p { on {} } on",
    );
    refused("U22", 2, "`tick.ok` names no control", &on("tick.ok → ⊥"));
    // What `resolve` asks ([W19], [W21]), at the line of the program.
    refused(
        "W19",
        2,
        "`up` is no state of the policy `p`",
        &on("emit: done → up"),
    );
    refused("W21", 2, "the policy `p` has none", &on("peek(c) → ⊥"));
    refused(
        "W19",
        3,
        "two states `on`",
        "policy p\n│ on\n│ off\n│ on\n╵",
    );
}

#[test]
fn u31_a_file_says_what_its_controls_satisfy() {
    let with = |rest: &str| format!("policy p\n│ on\n╵\npolicy s(c: link)\n│ on\n╵\n{rest}");
    for (clause, words, rest) in [
        (
            "U31",
            "`pause` is no control that this file defines",
            "require pause satisfies p",
        ),
        (
            "U31",
            "`emit` is no control that this file defines",
            "require emit satisfies p",
        ),
        (
            "U31",
            "`knock` is no control that this file defines",
            "require knock satisfies p",
        ),
        (
            "U31",
            "`q` is no policy of this file",
            "require tick satisfies q",
        ),
        (
            "U31",
            "`tock` is no policy of this file",
            "require tick satisfies tock",
        ),
        ("U31", "expected `satisfies`", "require tick keeps p"),
        (
            "U31",
            "unexpected tokens after `require`",
            "require tick satisfies p p",
        ),
        (
            "U31",
            "a requirement is not `pub`",
            "pub require tick satisfies p",
        ),
        (
            "U31",
            "`q` is no policy of this file",
            "extern resource wire keeps q",
        ),
        (
            "W20",
            "the policy `s` has a subject",
            "require tick satisfies s",
        ),
        (
            "W20",
            "is required of `tick` twice",
            "require tick satisfies p, p",
        ),
        (
            "W21",
            "has no subject of the type `wire`",
            "extern resource wire keeps s",
        ),
    ] {
        refused(clause, 6, words, &with(rest));
    }
    refused(
        "U23",
        0,
        "is the name of a host declaration",
        "policy peek\n│ on\n╵",
    );
    refused(
        "C1",
        3,
        "declared twice",
        "policy p\n│ on\n╵\npolicy p\n│ on\n╵",
    );
}

/// [U32], once for each policy and state.
#[test]
fn u32_warnings_about_a_policy() {
    let source = program(
        "\
policy unused
│ on
╵
pub policy offered
│ on
│ ├ tick → ⊥
│ ├ tock: ok → on │ late → reached
│ └ peek: ready → ⊥ │ quiet
│ alone
│ └ emit: done → alone
│ reached
│ └ emit: done → on
╵
policy kept(c: link)
│ on
╵
policy required
│ on
╵
require tick satisfies required",
    )
    .replace("link on fault", "link keeps kept on fault");
    let first = HOST.lines().count() as u32 + 1;
    let warnings = elaborated(&source).warnings;
    let found: Vec<(&str, u32, &str, &str)> = warnings
        .iter()
        .map(|w| {
            (
                w.control.as_str(),
                w.line - first,
                w.clause,
                w.message.as_str(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "unused",
                0,
                "U32",
                "nothing requires this policy or keeps it"
            ),
            ("offered", 8, "U32", "no line leads to the state `alone`"),
        ]
    );
}

fn elaborate_files(files: &[(&str, &str)]) -> Result<Elaborated, surface::Error> {
    let files: BTreeMap<&str, &str> = files.iter().copied().collect();
    surface::elaborate_with_files("main.rails", &mut |name| {
        files
            .get(name)
            .map(|text| text.to_string())
            .ok_or_else(|| format!("no `{name}`"))
    })
}

/// [U21], [U22], [U31]: a policy of another file is named with the import,
/// may speak of what its file keeps to itself, and names the controls of the
/// files that its own imports.
#[test]
fn a_policy_of_another_file() {
    let steps = "\
pub control start(n: u8) ■ ready │ failed
│ ■ ready
╵
pub outcome troubles: slow │ stuck
";
    let rules = "\
import \"steps.rails\" as steps
extern control listen() ■ heard
control inner(n: u8) ■ ok │ …steps.troubles
│ ■ ok
╵
control start(n: u8) ■ ok
│ Δ inner(n): ok │ …steps.troubles
│ Δ listen(): heard
│ ■ ok
╵
pub policy recovers_first
│ starting
│ ├ steps.start: ready → open │ failed
│ ├ start: ok
│ ├ inner: ok │ …steps.troubles → open
│ └ listen → ⊥
│ open
╵
policy hidden
│ on
╵
require start satisfies hidden
";
    let main = "\
import \"rules.rails\" as rules
control start(n: u8) ■ ok
│ ■ ok
╵
require start satisfies rules.recovers_first
";
    let files = [
        ("steps.rails", steps),
        ("rules.rails", rules),
        ("main.rails", main),
    ];
    let read = elaborate_files(&files).unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(
        core(&read),
        "\
pub policy rules__recovers_first {
starting {
steps__start ▸ ready → open │ failed → starting
rules__start ▸ ok → starting
rules__inner ▸ ok → starting │ slow → open │ stuck → open
listen → ⊥
}
open {}
}
policy rules__hidden {
on {}
}
require rules__start satisfies rules__hidden
require start satisfies rules__recovers_first"
    );
    assert_eq!(read.warnings, []);
    let with = |name: &str, from: &str, to: &str| {
        let mut files = files.map(|(name, text)| (name, text.to_string()));
        for (file, text) in &mut files {
            if *file == name {
                assert_eq!(text.matches(from).count(), 1, "{from}");
                *text = text.replace(from, to);
            }
        }
        let files = files.each_ref().map(|(name, text)| (*name, text.as_str()));
        match elaborate_files(&files) {
            Err(error) => error.to_string(),
            Ok(read) => read.resolve().expect_err("refused").to_string(),
        }
    };
    for (name, from, to, words) in [
        (
            "main.rails",
            "rules.recovers_first",
            "rules.hidden",
            "`hidden` is not `pub`",
        ),
        (
            "main.rails",
            "rules.recovers_first",
            "recovers_first",
            "is no policy of this file",
        ),
        (
            "main.rails",
            "rules.recovers_first",
            "rules.start",
            "`rules.start` is a control, where a policy",
        ),
        (
            "main.rails",
            "require start",
            "require rules.start",
            "is no control that this file defines",
        ),
        (
            "rules.rails",
            "steps.start:",
            "steps.begin:",
            "no declaration `begin`",
        ),
        (
            "rules.rails",
            "│ failed\n",
            "\n",
            "in `rules.rails`: the line for `steps.start` does not say where `failed` leads",
        ),
        (
            "rules.rails",
            "failed\n",
            "failed → shut\n",
            "in `rules.rails`: `shut` is no state of the policy `recovers_first`",
        ),
    ] {
        let error = with(name, from, to);
        assert!(error.contains(words), "{words}: {error}");
    }
}

/// The policies of `docs/v2/policies.md`, with the operations of the two
/// servers as their files declare them: each is read, and stands on the page
/// as the formatter writes it.
#[test]
fn the_policies_of_the_page_are_read() {
    let host = "\
import \"admission.rails\" as admission
extern resource http_connection on fault release
extern resource queue_connection on fault release
extern control file_read() ■ read │ missing │ read_failed │ too_large
extern control file_replace() ■ replaced │ write_failed │ commit_uncertain │ too_large
extern control http_receive(c: &~http_connection) ■ request │ malformed │ headers_too_large
    │ body_too_large │ unsupported_transfer │ unsupported_expectation │ timed_out │ cancelled
    │ disconnected │ failed
extern control http_send(c: &~http_connection) ■ sent │ failed
extern control http_reply_failure(c: &~http_connection) ■ sent │ unavailable │ failed
extern control http_finish(c: &http_connection) ■ finished
extern control http_close(c: http_connection) ■ closed
extern control http_accept() ■ accepted │ idle │ failed │ cancelled
extern control queue_accept() ■ accepted │ failed
extern control queue_read(c: &~queue_connection) ■ received │ disconnected │ failed │ cancelled
extern control queue_write(c: &~queue_connection) ■ wrote │ disconnected │ failed │ cancelled
extern control queue_retire() ■ removed │ failed
extern control queue_segment_sync() ■ synced │ failed
extern control queue_writer_sync() ■ synced │ failed
extern control queue_directory_sync() ■ synced │ failed
";
    let defined = "\
control NAME() ■ done
│ ■ done
╵
";
    let mut count = 0;
    let mut rest = PAGE;
    while let Some((_, after)) = rest.split_once("```text\n") {
        let (block, after) = after.split_once("```").expect("a closed block");
        rest = after;
        assert!(block.contains("policy "), "{block}");
        count += 1;
        // What a block says is kept replaces the declaration without it.
        let mut source = host.to_string();
        let mut said = String::new();
        for line in block.lines() {
            match line.strip_prefix("extern resource ") {
                Some(declared) => {
                    let name = declared.split(' ').next().expect("a name");
                    source = source.replace(
                        &format!("extern resource {name} on fault release\n"),
                        &format!("{line}\n"),
                    );
                }
                None => said.push_str(&format!("{line}\n")),
            }
            if let Some(required) = line.strip_prefix("require ") {
                let name = required.split(' ').next().expect("a name");
                source.push_str(&defined.replace("NAME", name));
            }
        }
        let source = format!("{source}{}\n", said.trim_end());
        let mut files = |name: &str| match name {
            "main.rails" => Ok(source.clone()),
            "admission.rails" => {
                Ok("pub control start() ■ ready │ failed\n│ ■ ready\n╵\n".to_string())
            }
            other => Err(format!("no `{other}`")),
        };
        let read = surface::elaborate_with_files("main.rails", &mut files)
            .unwrap_or_else(|error| panic!("{error}\n{source}"));
        let program = read
            .resolve()
            .unwrap_or_else(|error| panic!("{error}\n{source}"));
        assert_eq!(program.policies.len(), 1, "{source}");
        assert_eq!(
            program.has_policies_in_force(),
            !block.contains("pub policy")
        );
        let formatted = surface::format_with_files("main.rails", &mut files).expect("formats");
        assert_eq!(formatted, source);
    }
    assert_eq!(count, 7);
}
