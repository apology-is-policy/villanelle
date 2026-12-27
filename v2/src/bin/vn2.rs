//! `vn2`: the command line of the v2 oracle.

use std::process::ExitCode;
use villanelle_v2::host::{Arithmetic, Host, Script};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{Config, End, Value, run};
use villanelle_v2::{
    certificate, check, codegen, counts, erased, expand, fuzz, load, load_surface_file, resolve,
    script, surface, text,
};

const USAGE: &str = "\
vn2 test FILE...                          carry out the directives of core or Rails files
vn2 check FILE... [--certificates] [--counts]
                                          check core or Rails files in the Phase 3 checker;
                                          with --certificates, print the certificate text;
                                          with --counts, the work of the search as counts
vn2 validate FILE...                      read certificate texts and validate them in the kernel
vn2 format FILE... [--write | --check]    format Rails files into canonical Rails glyph form
vn2 expand FILE                           expand decisions on defined controls (Theorem 4)
vn2 emit-llvm FILE [--usize 32|64] [--align-loops yes|no]
                                          emit Phase 4 typed LLVM IR for a core or Rails file;
                                          its loops ask for a multiple of 32 bytes where vn2 runs
                                          on x86-64, or as --align-loops says
vn2 emit-c FILE [--usize 32|64]           emit Phase 4 typed C ABI header for a core or Rails file
vn2 run FILE ENTRY [VALUE...] [OPTIONS]   run one control in the oracle
vn2 print FILE                            print a core or Rails program in the core glyph form
vn2 fuzz [OPTIONS]                        try generated programs in reader, oracle and checker
vn2 audit [--slice N] [--seeds N] [--count N] [--draw N] [--out DIR]
                                          draw accepted mutants at random for the audit

Options of `run`:
  --arithmetic   the host computes the checked arithmetic of the prelude
  --usize 32     the greatest usize is 2^32 - 1 (default: 2^64 - 1)
  --fuel N       stop after N steps (default: 1000000)
  --erased       run under the erased semantics, which checks nothing
  --refuse-frame CALLEE N   refuse the next frame of CALLEE after granting N

Options of `fuzz`:
  --seed N       the first seed (default: 1); a program is a function of its seed
  --count N      the number of seeds (default: 100)
  --slice N      1 for scalars and decisions (default), 2 for programs with data,
                 3 for programs with borrows and hosts that lend and write,
                 4 for programs with async controls and hosts that cancel,
                 5 for those with limits, checked arithmetic, data equality, recursion and boxed trees
  --mutants      try the mutants of each program too
  --native       compile each accepted program and run it too (needs clang)
  --policies     try policies that are drawn for each program and for programs about a resource, and nothing else
  --contracts    try the behaviors that are found for the controls of each program, and nothing else
  --show         print the core programs and try nothing
  --show-rails   print the generated Rails walks of the slice-5 seeds and try nothing
  --out DIR      write each finding to a file in DIR
  --fuel N       steps of one run (default: 200000)
  --mutant-fuel N  steps of one run of a mutant (default: 20000)
  --seconds N    time for the checker on one program (default: 20)
";

fn is_core_file(path: &str) -> bool {
    path.ends_with(".core")
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn test(files: &[String]) -> Result<bool, String> {
    let mut failed = 0;
    let mut runs = 0;
    let mut compared = 0;
    for path in files {
        let source = read(path)?;
        let report = if is_core_file(path) {
            script::check(&source)
        } else {
            script::check_surface_entry(path, &source)
        };
        runs += report.runs;
        compared += report.compared;
        for failure in &report.failures {
            println!("{path}: {failure}");
        }
        failed += report.failures.len();
    }
    println!(
        "{} files, {runs} runs, {compared} of them compared with the erased semantics, {failed} failures",
        files.len()
    );
    Ok(failed == 0)
}

fn value(text: &str) -> Result<Value, String> {
    match text {
        "true" => Ok(Value::Bool(true)),
        "false" => Ok(Value::Bool(false)),
        digits => Int::parse(digits)
            .map(Value::Int)
            .ok_or(format!("`{digits}` is not a value")),
    }
}

fn run_one(arguments: &[String]) -> Result<bool, String> {
    let [path, entry, rest @ ..] = arguments else {
        return Err(USAGE.to_string());
    };
    let source = read(path)?;
    let program = if is_core_file(path) {
        load(&source)?
    } else {
        load_surface_file(path)?
    };
    let mut config = Config::default();
    let mut arithmetic = false;
    let mut erase = false;
    let mut values = Vec::new();
    let mut rest = rest.iter();
    while let Some(argument) = rest.next() {
        match argument.as_str() {
            "--arithmetic" => arithmetic = true,
            "--erased" => erase = true,
            "--usize" => {
                let bits = rest
                    .next()
                    .and_then(|bits| bits.parse().ok())
                    .ok_or("--usize 32 or 64")?;
                config.usize_max = Config::with_usize_bits(bits).usize_max;
            }
            "--refuse-frame" => {
                let callee = rest.next().ok_or("--refuse-frame CALLEE N")?;
                if !program.functions.iter().any(|f| f.name == *callee)
                    && !program
                        .controls
                        .iter()
                        .any(|c| c.body.is_some() && c.name == *callee)
                {
                    return Err(format!("no defined function or control named `{callee}`"));
                }
                let after = rest
                    .next()
                    .and_then(|n| n.parse().ok())
                    .ok_or("--refuse-frame CALLEE N")?;
                config.frame_refusal = Some(villanelle_v2::oracle::FrameRefusal {
                    callee: callee.clone(),
                    after,
                });
            }
            "--fuel" => {
                config.fuel = rest
                    .next()
                    .and_then(|fuel| fuel.parse().ok())
                    .ok_or("--fuel N")?;
            }
            other => values.push(value(other)?),
        }
    }
    let mut host = Arithmetic(Script::default());
    let host: &mut dyn Host = if arithmetic { &mut host } else { &mut host.0 };
    if erase {
        let outcome = erased::run(&program, entry, values, host, &config);
        for event in &outcome.trace {
            println!("{event}");
        }
        println!("{}", program.origins.shown(&outcome.end.to_string()));
        return Ok(matches!(outcome.end, erased::End::Done { .. }));
    }
    let outcome = run(&program, entry, values, host, &config);
    for event in &outcome.trace {
        println!("{event}");
    }
    println!("{}", program.origins.shown(&outcome.end.to_string()));
    Ok(matches!(outcome.end, End::Done { .. }))
}

fn check_files(arguments: &[String]) -> Result<bool, String> {
    let mut show_certificates = false;
    let mut show_counts = false;
    let mut files = Vec::new();
    for argument in arguments {
        match argument.as_str() {
            "--certificates" => show_certificates = true,
            "--counts" => show_counts = true,
            _ => files.push(argument),
        }
    }
    if files.is_empty() {
        return Err(USAGE.to_string());
    }
    // With `--certificates` the output is one certificate text, and what is
    // not a part of it is on lines that begin with `#`.
    let note = if show_certificates { "# " } else { "" };
    if show_certificates {
        println!("{}", certificate::HEADER);
    }
    let mut failed = 0usize;
    let mut total_certificates = 0usize;
    let counts_before = counts::now();
    for path in &files {
        let source = read(path)?;
        // A program with generic declarations is checked with the program
        // of their abstract instances (section 4 of the core).
        let programs = if is_core_file(path) {
            load(&source).map(|program| ((program, None), Vec::new()))
        } else {
            villanelle_v2::load_surface_file_with_warnings(path)
        };
        // A warning goes beside the output, which may be a certificate text,
        // and changes neither the verdict nor the exit (surface, section 8).
        let warn = |warnings: &[surface::Warning]| {
            for warning in warnings {
                eprintln!("{path}: {warning}");
            }
        };
        let report = programs
            .and_then(|((program, templates), warnings)| {
                warn(&warnings);
                villanelle_v2::check_with_templates(&program, templates.as_ref())
                    .map_err(|error| error.to_string())
            })
            .and_then(|reports| {
                let mut text = String::new();
                let mut certificates = 0;
                for report in &reports {
                    warn(&report.warnings);
                    if show_certificates {
                        report.write_certificates(&mut text)?;
                    }
                    certificates += report.count();
                }
                Ok((certificates, text))
            });
        match report {
            Ok((certificates, text)) => {
                total_certificates += certificates;
                if show_certificates {
                    println!("# {path}");
                    print!("{text}");
                }
            }
            Err(error) => {
                println!("{note}{path}: {error}");
                failed += 1;
            }
        }
    }
    if show_counts {
        println!("{note}{}", counts::now().since(&counts_before));
    }
    println!(
        "{note}{} files checked, {total_certificates} certificates validated, {failed} failures",
        files.len()
    );
    Ok(failed == 0)
}

fn validate_files(files: &[String]) -> Result<bool, String> {
    let mut failed = 0usize;
    let mut total_certificates = 0usize;
    for path in files {
        match certificate::validate(&read(path)?) {
            Ok(certificates) => total_certificates += certificates,
            Err(error) => {
                println!("{path}: {error}");
                failed += 1;
            }
        }
    }
    println!(
        "{} texts read, {total_certificates} certificates validated, {failed} failures",
        files.len()
    );
    Ok(failed == 0)
}

fn format_files(arguments: &[String]) -> Result<bool, String> {
    let mut write_in_place = false;
    let mut check_only = false;
    let mut files = Vec::new();
    for argument in arguments {
        match argument.as_str() {
            "--write" => write_in_place = true,
            "--check" => check_only = true,
            _ => files.push(argument),
        }
    }
    if files.is_empty() || (write_in_place && check_only) {
        return Err(USAGE.to_string());
    }
    let mut ok = true;
    for path in &files {
        let source = read(path)?;
        let formatted = match surface::format_file_source(path, &source) {
            Ok(text) => text,
            Err(error) => {
                println!("{path}:{error}");
                ok = false;
                continue;
            }
        };
        if check_only {
            if formatted != source {
                println!("{path}: not in canonical Rails form");
                ok = false;
            }
        } else if write_in_place {
            if formatted != source {
                std::fs::write(path, formatted).map_err(|error| format!("{path}: {error}"))?;
            }
        } else {
            print!("{formatted}");
        }
    }
    Ok(ok)
}

/// The arguments of `emit-llvm` and of `emit-c`: the file, the width of `usize`,
/// and for a module whether its loops ask for their place (finding RB37).
fn parse_emit_args(arguments: &[String], module: bool) -> Result<(&str, u32, bool), String> {
    let [path, options @ ..] = arguments else {
        return Err(USAGE.to_string());
    };
    let (mut usize_bits, mut align) = (64, cfg!(target_arch = "x86_64"));
    for option in options.chunks(2) {
        match option {
            [flag, bits] if flag == "--usize" => {
                usize_bits = match bits.as_str() {
                    "32" => 32,
                    "64" => 64,
                    _ => return Err("--usize 32 or 64".to_string()),
                }
            }
            [flag, answer] if module && flag == "--align-loops" => {
                align = match answer.as_str() {
                    "yes" => true,
                    "no" => false,
                    _ => return Err("--align-loops yes or no".to_string()),
                }
            }
            _ => return Err(USAGE.to_string()),
        }
    }
    Ok((path, usize_bits, align))
}

/// `vn2 audit [--slice N] [--seeds N] [--count N] [--draw N]`: draws `count`
/// accepted mutants (100) of the programs of seeds 1 to `seeds` (25 for slice
/// 1, 40 for the others, as the standing campaigns) and prints each with its
/// change, after running it harder than a campaign does.
fn audit_command(arguments: &[String]) -> Result<bool, String> {
    let mut slice = 1u8;
    let mut seeds: Option<u64> = None;
    let mut count = 100usize;
    let mut draw = 1u64;
    let mut out: Option<String> = None;
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        let mut number = |what: &str| -> Result<u64, String> {
            rest.next()
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| format!("`{what}` takes a number"))
        };
        match argument.as_str() {
            "--slice" => slice = number("--slice")? as u8,
            "--seeds" => seeds = Some(number("--seeds")?),
            "--count" => count = number("--count")? as usize,
            "--draw" => draw = number("--draw")?,
            "--out" => out = Some(rest.next().ok_or("`--out` takes a directory")?.clone()),
            _ => return Err(USAGE.to_string()),
        }
    }
    let seeds = seeds.unwrap_or(if slice == 1 { 25 } else { 40 });
    std::panic::set_hook(Box::new(|_| {}));
    let drawn = villanelle_v2::audit::sample(slice, seeds, count, draw, Default::default());
    for sampled in &drawn.sample {
        println!("{}", sampled.show());
        if let Some(dir) = &out {
            let name = format!("{dir}/seed{}-mutant{}", sampled.seed, sampled.index);
            std::fs::write(format!("{name}.program.core"), &sampled.program)
                .and_then(|()| std::fs::write(format!("{name}.mutant.core"), &sampled.mutant))
                .map_err(|error| format!("{dir}: {error}"))?;
        }
    }
    println!(
        "slice {slice}, seeds 1 to {seeds}, draw {draw}: {} accepted mutants kept; {} refused by resolve, {} rejected, {} not answered in time; {} gaps",
        drawn.sample.len(),
        drawn.refused,
        drawn.rejected,
        drawn.timed_out,
        drawn.gaps.len()
    );
    if let Some(line) = drawn.lent_runs() {
        println!("{line}");
    }
    for (records, heading, label, suffix) in [
        (
            &drawn.limits,
            "draws reached the checker search limit [J6]",
            "LIMIT",
            "limit",
        ),
        (
            &drawn.failures,
            "draws ended in an internal checker failure",
            "CHECKER FAILURE",
            "checker-failure",
        ),
    ] {
        if records.is_empty() {
            continue;
        }
        println!("{} {heading}", records.len());
        for record in records {
            let diagnostic = format!(
                "{label}: seed {}, mutant {}: {}",
                record.seed, record.index, record.detail
            );
            println!("{diagnostic}");
            if let Some(dir) = &out {
                let stem = format!("{dir}/seed{}-mutant{}-{suffix}", record.seed, record.index);
                std::fs::write(format!("{stem}.core"), &record.source)
                    .map_err(|error| format!("{stem}.core: {error}"))?;
                if suffix == "checker-failure" {
                    std::fs::write(format!("{stem}.txt"), format!("{diagnostic}\n"))
                        .map_err(|error| format!("{stem}.txt: {error}"))?;
                }
            }
        }
    }
    for gap in &drawn.gaps {
        println!("GAP: {gap}");
    }
    Ok(drawn.gaps.is_empty() && drawn.limits.is_empty() && drawn.failures.is_empty())
}

/// `vn2 fuzz [--seed N] [--count N] [--slice N] [--mutants] [--show] [--out DIR]`.
fn fuzz_command(arguments: &[String]) -> Result<bool, String> {
    let mut first = 1u64;
    let mut count = 100u64;
    let mut show = false;
    let mut show_rails = false;
    let mut out: Option<String> = None;
    let mut options = fuzz::Options::default();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        let mut number = |what: &str| -> Result<u64, String> {
            rest.next()
                .and_then(|text| text.parse().ok())
                .ok_or_else(|| format!("`{what}` takes a number"))
        };
        match argument.as_str() {
            "--seed" => first = number("--seed")?,
            "--count" => count = number("--count")?,
            "--fuel" => options.fuel = number("--fuel")?,
            "--mutant-fuel" => options.mutant_fuel = number("--mutant-fuel")?,
            "--seconds" => options.seconds = number("--seconds")?,
            "--mutants" => options.mutants = true,
            "--native" => options.native = true,
            "--policies" => options.policies = fuzz::Policies::Both,
            "--contracts" => options.behaviors = true,
            "--slice" => options.slice = number("--slice")? as u8,
            "--show" => show = true,
            "--show-rails" => show_rails = true,
            "--out" => out = Some(rest.next().ok_or("`--out` takes a directory")?.clone()),
            _ => return Err(USAGE.to_string()),
        }
    }
    if show_rails {
        if show || options.slice != 5 {
            return Err(
                "`--show-rails` takes `--slice 5` and is a separate display from `--show`".into(),
            );
        }
        for seed in first..first + count {
            for source in [
                fuzz::rails_walk_source(seed, options.fuel),
                fuzz::generic_source(seed, options.fuel),
            ]
            .into_iter()
            .flatten()
            {
                println!("┄ seed {seed}\n{source}");
            }
        }
        return Ok(true);
    }
    if show {
        for seed in first..first + count {
            println!(
                "┄ seed {seed}\n{}",
                fuzz::program_in(seed, options.slice).print()
            );
            if options.policies != fuzz::Policies::None
                && let Some(source) = fuzz::link_source(seed, options.slice)
            {
                println!("┄ seed {seed}, about links\n{source}");
            }
        }
        return Ok(true);
    }
    // A panic of the checker is a finding, and is reported as one.
    std::panic::set_hook(Box::new(|_| {}));
    let report = fuzz::campaign(first, count, &options);
    println!("{}", report.summary());
    for finding in &report.findings {
        println!("seed {} {}: {}", finding.seed, finding.kind, finding.detail);
    }
    if let Some(directory) = out {
        std::fs::create_dir_all(&directory).map_err(|error| format!("{directory}: {error}"))?;
        let native = if options.native { " --native" } else { "" };
        let mutants = if options.mutants {
            format!(" --mutants --mutant-fuel {}", options.mutant_fuel)
        } else {
            String::new()
        };
        for (index, finding) in report.findings.iter().enumerate() {
            let stem = format!("{directory}/seed{}-{}-{index}", finding.seed, finding.kind);
            if let Some(core) = &finding.reference_core {
                let path = format!("{stem}-reference.core");
                std::fs::write(&path, core).map_err(|error| format!("{path}: {error}"))?;
            }
            let extension = match finding.language {
                fuzz::FindingLanguage::Core => "core",
                fuzz::FindingLanguage::Rails => "rails",
            };
            let replay = if options.behaviors {
                format!(
                    "--contracts --slice {} --seed {} --count 1",
                    options.slice, finding.seed
                )
            } else if options.policies != fuzz::Policies::None {
                format!(
                    "--policies --slice {} --seed {} --count 1",
                    options.slice, finding.seed
                )
            } else if finding.language == fuzz::FindingLanguage::Rails
                || matches!(finding.kind, "limit" | "checker-error")
            {
                format!(
                    "--slice {} --seed {} --count 1 --fuel {} --seconds {}{mutants}{native}",
                    options.slice, finding.seed, options.fuel, options.seconds
                )
            } else {
                format!("--seed {} --count 1", finding.seed)
            };
            let path = format!("{stem}.{extension}");
            let text = format!(
                "┄ vn2 fuzz {replay}: {}\n┄ {}\n{}",
                finding.kind,
                finding.detail.replace('\n', " "),
                finding.program
            );
            std::fs::write(&path, text).map_err(|error| format!("{path}: {error}"))?;
        }
    }
    Ok(report.findings.is_empty())
}

/// A draft: the behaviors of the public controls and of their members in the
/// core text, once the checker has judged them.
fn contract(path: &str) -> Result<bool, String> {
    let program = if is_core_file(path) {
        load(&read(path)?)?
    } else {
        load_surface_file(path)?
    };
    let since = std::time::Instant::now();
    let behaviors = check::behaviors(&program, &check::contracted(&program))
        .map_err(|error| error.to_string())?;
    let found = since.elapsed();
    for behavior in &behaviors {
        let states = &behavior.declaration.states;
        let lines: usize = states.iter().map(|state| state.lines.len()).sum();
        println!(
            "// {}{}: {} states, {lines} lines",
            if behavior.is_member {
                "member"
            } else {
                "public"
            },
            if behavior.is_larger {
                ", recursive"
            } else {
                ""
            },
            states.len(),
        );
        println!("{}", behavior.declaration.print());
    }
    let all: Vec<_> = behaviors.into_iter().map(|one| one.declaration).collect();
    let program = resolve::with_behaviors(&program, &all).map_err(|error| error.to_string())?;
    let since = std::time::Instant::now();
    let verdict = check::check(&program);
    eprintln!("found in {found:?}, judged in {:?}", since.elapsed());
    match verdict {
        Ok(checked) => {
            checked.revalidate()?;
            Ok(true)
        }
        Err(error) => Err(format!("the checker refuses what was found: {error}")),
    }
}

/// Each command runs on a stack of `surface::STACK_BYTES`, which a program
/// within the limits of [G13] of the surface needs in every stage.
fn main() -> ExitCode {
    surface::on_stack(command)
}

fn command() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let result = match arguments.split_first() {
        Some((command, rest)) if command == "fuzz" => fuzz_command(rest),
        Some((command, rest)) if command == "audit" => audit_command(rest),
        Some((command, rest)) if command == "test" && !rest.is_empty() => test(rest),
        Some((command, rest)) if command == "check" && !rest.is_empty() => check_files(rest),
        Some((command, rest)) if command == "validate" && !rest.is_empty() => validate_files(rest),
        Some((command, rest)) if command == "format" && !rest.is_empty() => format_files(rest),
        Some((command, [path])) if command == "expand" => read(path).and_then(|source| {
            let tree = if is_core_file(path) {
                text::parse(&source).map_err(|error| error.to_string())?
            } else {
                surface::elaborate_file(path)
                    .map_err(|error| error.to_string())?
                    .closed_program()
                    .map_err(|error| error.to_string())?
            };
            let expansion = expand::expansion(&tree).map_err(|error| error.to_string())?;
            for kept in &expansion.kept {
                println!("// {kept}");
            }
            print!("{}", expansion.program.print());
            Ok(true)
        }),
        Some((command, rest)) if command == "emit-llvm" => {
            parse_emit_args(rest, true).and_then(|(path, usize_bits, align)| {
                let source = read(path)?;
                let program = if is_core_file(path) {
                    load(&source)?
                } else {
                    load_surface_file(path)?
                };
                let module = codegen::emit_llvm(&program, usize_bits)?;
                if align {
                    print!("{}", codegen::align_loops(&module));
                } else {
                    print!("{module}");
                }
                Ok(true)
            })
        }
        Some((command, rest)) if command == "emit-c" => {
            parse_emit_args(rest, false).and_then(|(path, usize_bits, _)| {
                let source = read(path)?;
                let program = if is_core_file(path) {
                    load(&source)?
                } else {
                    load_surface_file(path)?
                };
                codegen::check_symbol_names(&program)?;
                codegen::check_c_names(&program)?;
                print!("{}", codegen::emit_c_header(&program, usize_bits));
                Ok(true)
            })
        }
        Some((command, [path])) if command == "contract" => contract(path),
        Some((command, rest)) if command == "run" => run_one(rest),
        Some((command, [path])) if command == "print" => read(path).and_then(|source| {
            let tree = if is_core_file(path) {
                text::parse(&source).map_err(|error| error.to_string())?
            } else {
                surface::elaborate_file(path)
                    .map_err(|error| error.to_string())?
                    .closed_program()
                    .map_err(|error| error.to_string())?
            };
            print!("{}", tree.print());
            Ok(true)
        }),
        _ => Err(USAGE.to_string()),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}
