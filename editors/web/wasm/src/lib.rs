//! Browser WASM C-ABI and JSON RPC bridge over `villanelle-v2`.
//!
//! Keeps zero external dependencies so it builds offline alongside `v2/`.

pub mod json;

use json::{Json, obj};
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, Once};
use villanelle_v2::differential::{Verdict, compare};
use villanelle_v2::host::{Answer, Arithmetic, Completion, Host, Scheduled, Script};
use villanelle_v2::oracle::{Config, End, Event, Value};
use villanelle_v2::typed::{BorrowMode, Control, Kind, Program, Type};
use villanelle_v2::{certificate, check, codegen, counts, expand, script, surface};

static INIT_HOOK: Once = Once::new();
static LAST_PANIC: Mutex<String> = Mutex::new(String::new());

fn ensure_panic_hook() {
    INIT_HOOK.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = info.payload().downcast_ref::<String>() {
                s.clone()
            } else if info.payload().is::<counts::OutOfTime>() {
                "OUT_OF_TIME".to_string()
            } else {
                info.to_string()
            };
            if let Ok(mut slot) = LAST_PANIC.lock() {
                *slot = msg;
            }
        }));
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn vn2_alloc(len: usize) -> *mut u8 {
    ensure_panic_hook();
    if len == 0 {
        return std::ptr::NonNull::<u8>::dangling().as_ptr();
    }
    let mut buf = vec![0u8; len].into_boxed_slice();
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// # Safety
/// `ptr` and `len` must match a slice previously returned by `vn2_alloc` or `vn2_call`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vn2_dealloc(ptr: *mut u8, len: usize) {
    if len == 0 || ptr.is_null() {
        return;
    }
    let slice = unsafe { std::slice::from_raw_parts_mut(ptr, len) };
    drop(unsafe { Box::from_raw(slice as *mut [u8]) });
}

#[unsafe(no_mangle)]
pub extern "C" fn vn2_last_panic_ptr() -> *const u8 {
    match LAST_PANIC.lock() {
        Ok(guard) => guard.as_ptr(),
        Err(_) => std::ptr::null(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn vn2_last_panic_len() -> usize {
    match LAST_PANIC.lock() {
        Ok(guard) => guard.len(),
        Err(_) => 0,
    }
}

/// Executes a UTF-8 JSON request at `(ptr, len)` and returns `(out_ptr << 32) | out_len`.
///
/// # Safety
/// `(ptr, len)` must point to valid UTF-8 bytes in WASM linear memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vn2_call(ptr: *const u8, len: usize) -> u64 {
    ensure_panic_hook();
    if let Ok(mut slot) = LAST_PANIC.lock() {
        slot.clear();
    }
    let bytes = if len == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(ptr, len) }
    };
    let response = match std::str::from_utf8(bytes) {
        Ok(req_str) => handle_json(req_str),
        Err(err) => obj([
            ("ok", Json::Bool(false)),
            ("error", Json::Str(format!("invalid UTF-8 request: {err}"))),
        ])
        .to_json_string(),
    };
    let mut boxed = response.into_bytes().into_boxed_slice();
    let out_len = boxed.len();
    let out_ptr = boxed.as_mut_ptr();
    std::mem::forget(boxed);
    ((out_ptr as usize as u64) << 32) | (out_len as u64)
}

pub fn handle_json(req_str: &str) -> String {
    let req = match json::parse(req_str) {
        Ok(val) => val,
        Err(err) => {
            return obj([("ok", Json::Bool(false)), ("error", Json::Str(err))]).to_json_string();
        }
    };
    let resp = match req.get_str("op") {
        Some("format") => op_format(&req),
        Some("analyze") => op_analyze(&req),
        Some("check") => op_check(&req),
        Some("emit") => op_emit(&req),
        Some("run_directives") => op_run_directives(&req),
        Some("step_interactive") => op_step_interactive(&req),
        Some("validate_certificates") => op_validate_certificates(&req),
        Some(other) => obj([
            ("ok", Json::Bool(false)),
            ("error", Json::Str(format!("unknown op `{other}`"))),
        ]),
        None => obj([
            ("ok", Json::Bool(false)),
            ("error", Json::Str("missing `op` field".to_string())),
        ]),
    };
    resp.to_json_string()
}

// ---------------------------------------------------------------------------
// In-memory Virtual File System helpers
// ---------------------------------------------------------------------------

fn extract_vfs(req: &Json) -> (String, BTreeMap<String, String>) {
    let entry = req.get_str("entryFile").unwrap_or("main.rails").to_string();
    let mut vfs = BTreeMap::new();
    if let Some(files_obj) = req.get("files").and_then(Json::as_obj) {
        for (k, v) in files_obj {
            if let Some(s) = v.as_str() {
                vfs.insert(k.clone(), s.to_string());
            }
        }
    }
    if !vfs.contains_key(&entry)
        && let Some(src) = req.get_str("source")
    {
        vfs.insert(entry.clone(), src.to_string());
    }
    (entry, vfs)
}

const BUILTIN_STDLIB: &[(&str, &str)] = &[
    (
        "prelude.txt",
        include_str!("../../../../docs/v2/corpus/prelude.txt"),
    ),
    (
        "membership.txt",
        include_str!("../../../../docs/v2/corpus/library/membership.txt"),
    ),
    (
        "ordered_search.txt",
        include_str!("../../../../docs/v2/corpus/library/ordered_search.txt"),
    ),
    (
        "ordering.txt",
        include_str!("../../../../docs/v2/corpus/library/ordering.txt"),
    ),
    (
        "partition.txt",
        include_str!("../../../../docs/v2/corpus/library/partition.txt"),
    ),
    (
        "reduction.txt",
        include_str!("../../../../docs/v2/corpus/library/reduction.txt"),
    ),
    (
        "search.txt",
        include_str!("../../../../docs/v2/corpus/library/search.txt"),
    ),
    (
        "sequence_batches.txt",
        include_str!("../../../../docs/v2/corpus/library/sequence_batches.txt"),
    ),
    (
        "traversal.txt",
        include_str!("../../../../docs/v2/corpus/library/traversal.txt"),
    ),
];

fn lookup_vfs(vfs: &BTreeMap<String, String>, path: &str) -> Result<String, String> {
    if let Some(content) = vfs.get(path) {
        return Ok(content.clone());
    }
    let trimmed = path.trim_start_matches("./").trim_start_matches("../");
    if let Some(content) = vfs.get(trimmed) {
        return Ok(content.clone());
    }
    let basename = path.rsplit('/').next().unwrap_or(path);
    if let Some(content) = vfs.get(basename) {
        return Ok(content.clone());
    }
    let lib_key = format!("library/{basename}");
    if let Some(content) = vfs.get(&lib_key) {
        return Ok(content.clone());
    }
    // Match stem across `.txt` / `.rails` extensions so tabs named `ordering.rails`
    // also satisfy `import "ordering.txt" as ordering` seamlessly if desired.
    if let Some((stem, _)) = basename.rsplit_once('.') {
        for candidate in [format!("{stem}.rails"), format!("{stem}.txt")] {
            if let Some(content) = vfs.get(&candidate) {
                return Ok(content.clone());
            }
        }
    }
    for (std_name, std_src) in BUILTIN_STDLIB {
        if basename == *std_name {
            return Ok((*std_src).to_string());
        }
        if let Some((stem, _)) = basename.rsplit_once('.')
            && let Some((std_stem, _)) = std_name.rsplit_once('.')
            && stem == std_stem
        {
            return Ok((*std_src).to_string());
        }
    }
    Err(format!("file `{path}` not found in workspace"))
}

fn split_imported_file(msg: &str) -> (Option<String>, String) {
    if let Some(rest) = msg.strip_prefix("in `")
        && let Some((file, after)) = rest.split_once("`: ")
    {
        return (Some(file.to_string()), after.to_string());
    }
    (None, msg.to_string())
}

fn elaborate_vfs(entry: &str, vfs: &BTreeMap<String, String>) -> Result<surface::Elaborated, Json> {
    surface::elaborate_with_files(entry, &mut |path| lookup_vfs(vfs, path)).map_err(|err| {
        let (file, message) = split_imported_file(&err.message);
        obj([
            ("ok", Json::Bool(false)),
            ("stage", Json::Str("surface".to_string())),
            (
                "errors",
                Json::Arr(vec![obj([
                    ("file", file.map(Json::Str).unwrap_or(Json::Null)),
                    ("control", Json::Null),
                    ("line", Json::Int(err.line as i64)),
                    ("clause", Json::Str(err.clause.to_string())),
                    ("message", Json::Str(message)),
                    ("counterexample", Json::Null),
                ])]),
            ),
        ])
    })
}

fn resolve_vfs(elaborated: &surface::Elaborated) -> Result<(Program, Option<Program>), Json> {
    let program = elaborated.resolve().map_err(|err| {
        obj([
            ("ok", Json::Bool(false)),
            ("stage", Json::Str("resolve".to_string())),
            (
                "errors",
                Json::Arr(vec![obj([
                    ("file", Json::Null),
                    ("control", Json::Null),
                    ("line", Json::Int(err.line as i64)),
                    ("clause", Json::Str(err.clause.to_string())),
                    ("message", Json::Str(err.message)),
                    ("counterexample", Json::Null),
                ])]),
            ),
        ])
    })?;
    let templates = elaborated.resolve_templates().transpose().map_err(|err| {
        obj([
            ("ok", Json::Bool(false)),
            ("stage", Json::Str("resolve_templates".to_string())),
            (
                "errors",
                Json::Arr(vec![obj([
                    ("file", Json::Null),
                    ("control", Json::Null),
                    ("line", Json::Int(err.line as i64)),
                    ("clause", Json::Str(err.clause.to_string())),
                    ("message", Json::Str(err.message)),
                    ("counterexample", Json::Null),
                ])]),
            ),
        ])
    })?;
    Ok((program, templates))
}

// ---------------------------------------------------------------------------
// 1. Format (`[G10]`)
// ---------------------------------------------------------------------------

fn op_format(req: &Json) -> Json {
    if req.get("files").is_some() || req.get_str("entryFile").is_some() {
        let (entry, vfs) = extract_vfs(req);
        return match surface::format_with_files(&entry, &mut |path| lookup_vfs(&vfs, path)) {
            Ok(formatted) => obj([
                ("ok", Json::Bool(true)),
                ("formatted", Json::Str(formatted)),
            ]),
            Err(err) => {
                let (file, message) = split_imported_file(&err.message);
                obj([
                    ("ok", Json::Bool(false)),
                    ("file", file.map(Json::Str).unwrap_or(Json::Null)),
                    ("line", Json::Int(err.line as i64)),
                    ("clause", Json::Str(err.clause.to_string())),
                    ("error", Json::Str(message)),
                ])
            }
        };
    }
    let Some(source) = req.get_str("source") else {
        return obj([
            ("ok", Json::Bool(false)),
            ("error", Json::Str("missing `source`".to_string())),
        ]);
    };
    match surface::format(source) {
        Ok(formatted) => obj([
            ("ok", Json::Bool(true)),
            ("formatted", Json::Str(formatted)),
        ]),
        Err(err) => obj([
            ("ok", Json::Bool(false)),
            ("line", Json::Int(err.line as i64)),
            ("clause", Json::Str(err.clause.to_string())),
            ("error", Json::Str(err.message)),
        ]),
    }
}

// ---------------------------------------------------------------------------
// 2. Analyze (fast ~120ms parse + resolve + contract/directive metadata)
// ---------------------------------------------------------------------------

fn pass_mode(program: &Program, ty: &Type) -> &'static str {
    match ty {
        Type::Ref(BorrowMode::Shared, _) => "shared",
        Type::Ref(BorrowMode::Exclusive, _) => "exclusive",
        other if program.kind(other) == Kind::Must => "move_must",
        _ => "value",
    }
}

fn default_value_suggestion(program: &Program, ty: &Type, next_res_id: &mut u64) -> String {
    match ty.deref_type() {
        Type::Bool => "false".to_string(),
        Type::Int(_) => "0".to_string(),
        Type::String => "\"\"".to_string(),
        Type::Vector(_) => "[]".to_string(),
        Type::Map(_, _) => "∅".to_string(),
        Type::Resource(_, name) => {
            let id = *next_res_id;
            *next_res_id += 1;
            format!("{name}#{id}")
        }
        Type::Struct(sid, name) => {
            let fields: Vec<String> = program.structs[*sid]
                .fields
                .iter()
                .map(|f| default_value_suggestion(program, &f.ty, next_res_id))
                .collect();
            format!("{name} {{{}}}", fields.join(", "))
        }
        Type::Variant(vid, name) => {
            if let Some(first) = program.variants[*vid].constructors.first() {
                let fields: Vec<String> = first
                    .fields
                    .iter()
                    .map(|f| default_value_suggestion(program, &f.ty, next_res_id))
                    .collect();
                if fields.is_empty() {
                    format!("{name}::{} {{}}", first.name)
                } else {
                    format!("{name}::{} {{{}}}", first.name, fields.join(", "))
                }
            } else {
                format!("{name} {{}}")
            }
        }
        _ => "0".to_string(),
    }
}

#[derive(Clone, Debug)]
struct DirectiveBlock {
    line: u32,
    kind: &'static str,
    text: String,
    summary: String,
}

fn collect_directive_blocks(source: &str) -> Vec<DirectiveBlock> {
    let mut blocks: Vec<DirectiveBlock> = Vec::new();
    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = (idx + 1) as u32;
        let trimmed = raw_line.trim_end_matches('\r');
        let Some(after) = trimmed.strip_prefix("//!") else {
            continue;
        };
        let body = after.trim();
        if body.is_empty() {
            continue;
        }
        let is_new = body.starts_with("run ")
            || body == "check"
            || body.starts_with("reject ")
            || body.starts_with("warn ");
        if is_new {
            let kind = if body.starts_with("run ") {
                "run"
            } else if body == "check" {
                "check"
            } else if body.starts_with("reject ") {
                "reject"
            } else {
                "warn"
            };
            blocks.push(DirectiveBlock {
                line: line_no,
                kind,
                text: trimmed.to_string(),
                summary: body.to_string(),
            });
        } else if let Some(last) = blocks.last_mut() {
            last.text.push('\n');
            last.text.push_str(trimmed);
            last.summary.push(' ');
            last.summary.push_str(body);
        }
    }
    blocks
}

fn warnings_json(warnings: &[surface::Warning]) -> Json {
    Json::Arr(
        warnings
            .iter()
            .map(|w| {
                obj([
                    ("control", Json::Str(w.control.clone())),
                    ("line", Json::Int(w.line as i64)),
                    ("clause", Json::Str(w.clause.to_string())),
                    ("message", Json::Str(w.message.clone())),
                ])
            })
            .collect(),
    )
}

fn op_analyze(req: &Json) -> Json {
    let (entry, vfs) = extract_vfs(req);
    let entry_source = vfs.get(&entry).cloned().unwrap_or_default();
    let directives = collect_directive_blocks(&entry_source);

    let elaborated = match elaborate_vfs(&entry, &vfs) {
        Ok(el) => el,
        Err(err_json) => return err_json,
    };
    let (program, templates) = match resolve_vfs(&elaborated) {
        Ok(pair) => pair,
        Err(err_json) => return err_json,
    };

    // Reverse map coreName -> surfaceName in entry file
    let mut reverse_renamed = BTreeMap::new();
    for (surf, core) in &elaborated.renamed {
        reverse_renamed.insert(core.clone(), surf.clone());
    }

    let mut next_res = 1u64;
    let mut seen_names = std::collections::BTreeSet::new();
    let mut controls_json: Vec<Json> = Vec::new();
    let mut push_controls_from = |prog: &Program, is_template: bool| {
        for c in &prog.controls {
            let display_name = reverse_renamed
                .get(&c.name)
                .cloned()
                .unwrap_or_else(|| c.name.clone());
            if !seen_names.insert(display_name.clone()) {
                continue;
            }
            let params: Vec<Json> = c
                .parameters
                .iter()
                .map(|p| {
                    obj([
                        ("name", Json::Str(p.name.clone())),
                        ("ty", Json::Str(p.ty.to_string())),
                        ("passMode", Json::Str(pass_mode(prog, &p.ty).to_string())),
                        (
                            "defaultValue",
                            Json::Str(default_value_suggestion(prog, &p.ty, &mut next_res)),
                        ),
                    ])
                })
                .collect();
            let contract: Vec<Json> = c
                .contract
                .iter()
                .map(|alt| {
                    let fields: Vec<Json> = alt
                        .fields
                        .iter()
                        .map(|f| {
                            obj([
                                ("name", Json::Str(f.name.clone())),
                                ("ty", Json::Str(f.ty.to_string())),
                            ])
                        })
                        .collect();
                    obj([
                        ("name", Json::Str(alt.name.clone())),
                        ("fields", Json::Arr(fields)),
                    ])
                })
                .collect();
            let uses: Vec<Json> = c.uses.iter().cloned().map(Json::Str).collect();
            controls_json.push(obj([
                ("name", Json::Str(display_name)),
                ("coreName", Json::Str(c.name.clone())),
                ("public", Json::Bool(c.public)),
                ("isAsync", Json::Bool(c.is_async)),
                ("isExtern", Json::Bool(c.body.is_none() || is_template)),
                ("isPure", Json::Bool(c.is_pure(prog))),
                ("faults", Json::Bool(c.faults)),
                ("parameters", Json::Arr(params)),
                ("contract", Json::Arr(contract)),
                ("uses", Json::Arr(uses)),
            ]));
        }
    };
    push_controls_from(&program, false);
    if let Some(tmpl) = &templates {
        push_controls_from(tmpl, true);
    }

    let directives_json: Vec<Json> = directives
        .iter()
        .map(|d| {
            obj([
                ("line", Json::Int(d.line as i64)),
                ("kind", Json::Str(d.kind.to_string())),
                ("summary", Json::Str(d.summary.clone())),
            ])
        })
        .collect();

    obj([
        ("ok", Json::Bool(true)),
        ("errors", Json::Arr(Vec::new())),
        ("warnings", warnings_json(&elaborated.warnings)),
        ("controls", Json::Arr(controls_json)),
        ("directives", Json::Arr(directives_json)),
    ])
}

// ---------------------------------------------------------------------------
// 3. Check (Phase 3 Checker + Proved badges + Counterexamples + Certificates)
// ---------------------------------------------------------------------------

fn check_error_json(err: &check::Error) -> Json {
    obj([
        ("file", Json::Null),
        ("control", Json::Str(err.control.clone())),
        ("line", Json::Int(err.line as i64)),
        ("clause", Json::Str(err.clause.to_string())),
        ("message", Json::Str(err.message.clone())),
        (
            "counterexample",
            err.counterexample
                .as_ref()
                .map(|c| Json::Str(c.to_string()))
                .unwrap_or(Json::Null),
        ),
    ])
}

fn counts_json(c: &counts::Counts) -> Json {
    obj([
        ("summary", Json::Str(c.to_string())),
        ("queries", Json::Int(c.queries as i64)),
        ("candidates", Json::Int(c.candidates as i64)),
        ("lemmasReused", Json::Int(c.lemmas_reused as i64)),
        ("theoryChecks", Json::Int(c.theory_checks as i64)),
        ("rows", Json::Int(c.rows as i64)),
        ("refuted", Json::Int(c.refuted as i64)),
        ("models", Json::Int(c.models as i64)),
        ("premises", Json::Int(c.premises as i64)),
        ("nodes", Json::Int(c.nodes as i64)),
        ("tableaus", Json::Int(c.tableaus as i64)),
        ("exchanges", Json::Int(c.exchanges as i64)),
        ("entries", Json::Int(c.entries as i64)),
        ("splits", Json::Int(c.splits as i64)),
        ("omegaTests", Json::Int(c.omega_tests as i64)),
        ("splinters", Json::Int(c.splinters as i64)),
    ])
}

fn op_check(req: &Json) -> Json {
    let (entry, vfs) = extract_vfs(req);
    let include_certs = req.get_bool("includeCertificates").unwrap_or(false);
    let tick_limit = req.get_u64("tickLimit");

    let elaborated = match elaborate_vfs(&entry, &vfs) {
        Ok(el) => el,
        Err(err_json) => return err_json,
    };
    let (program, templates) = match resolve_vfs(&elaborated) {
        Ok(pair) => pair,
        Err(err_json) => return err_json,
    };

    let mut all_warnings = elaborated.warnings.clone();
    let counts_before = counts::now();
    counts::set_tick_limit(tick_limit);

    // First try full check_with_templates so we collect all certificates & warnings when valid.
    let full_result = villanelle_v2::check_with_templates(&program, templates.as_ref());
    let elapsed_counts = counts::now().since(&counts_before);
    counts::set_tick_limit(None);

    match full_result {
        Ok(reports) => {
            let mut proved_items = Vec::new();
            let mut total_certs = 0usize;
            for rep in &reports {
                all_warnings.extend(rep.warnings.iter().cloned());
                total_certs += rep.certificates.len();
                for p in &rep.certificates {
                    proved_items.push(obj([
                        ("control", Json::Str(p.control.clone())),
                        ("line", Json::Int(p.line as i64)),
                        ("clause", Json::Str(p.clause.to_string())),
                    ]));
                }
            }
            let (cert_text, validated_count) = if include_certs {
                let mut text = format!("{}\n", certificate::HEADER);
                let mut write_err = None;
                for rep in &reports {
                    if let Err(e) = rep.write_certificates(&mut text) {
                        write_err = Some(e);
                        break;
                    }
                }
                if let Some(e) = write_err {
                    (
                        Json::Str(format!("# certificate write error: {e}")),
                        Json::Null,
                    )
                } else {
                    let count = certificate::validate(&text).ok();
                    (
                        Json::Str(text),
                        count.map(|n| Json::Int(n as i64)).unwrap_or(Json::Null),
                    )
                }
            } else {
                (Json::Null, Json::Null)
            };

            obj([
                ("ok", Json::Bool(true)),
                ("stage", Json::Str("checked".to_string())),
                ("errors", Json::Arr(Vec::new())),
                ("warnings", warnings_json(&all_warnings)),
                ("proved", Json::Arr(proved_items)),
                ("certificateCount", Json::Int(total_certs as i64)),
                ("certificateText", cert_text),
                ("validatedCount", validated_count),
                ("counts", counts_json(&elapsed_counts)),
            ])
        }
        Err(first_err) => {
            // Also run check_each so errors in subsequent controls are not hidden!
            counts::set_tick_limit(tick_limit);
            let mut errors = Vec::new();
            match check::check_each(&program) {
                Ok(verdicts) => {
                    for (_, maybe_err) in verdicts {
                        if let Some(e) = maybe_err {
                            errors.push(check_error_json(&e));
                        }
                    }
                }
                Err(e) => errors.push(check_error_json(&e)),
            }
            counts::set_tick_limit(None);
            if errors.is_empty() {
                // Error was in generic template bounds (`templates`)
                errors.push(check_error_json(&first_err));
            }
            let total_counts = counts::now().since(&counts_before);
            obj([
                ("ok", Json::Bool(false)),
                ("stage", Json::Str("check".to_string())),
                ("errors", Json::Arr(errors)),
                ("warnings", warnings_json(&all_warnings)),
                ("proved", Json::Arr(Vec::new())),
                ("certificateCount", Json::Int(0)),
                ("certificateText", Json::Null),
                ("validatedCount", Json::Null),
                ("counts", counts_json(&total_counts)),
            ])
        }
    }
}

fn op_validate_certificates(req: &Json) -> Json {
    let Some(text) = req.get_str("text") else {
        return obj([
            ("ok", Json::Bool(false)),
            ("error", Json::Str("missing `text`".to_string())),
        ]);
    };
    match certificate::validate(text) {
        Ok(count) => obj([
            ("ok", Json::Bool(true)),
            ("validatedCount", Json::Int(count as i64)),
        ]),
        Err(err) => obj([("ok", Json::Bool(false)), ("error", Json::Str(err))]),
    }
}

// ---------------------------------------------------------------------------
// 4. Emit Lowered Artifacts (.core, Theorem 4 expanded, LLVM IR, C ABI header)
// ---------------------------------------------------------------------------

fn op_emit(req: &Json) -> Json {
    let (entry, vfs) = extract_vfs(req);
    let usize_bits = req.get_u64("usizeBits").unwrap_or(64) as u32;

    let elaborated = match elaborate_vfs(&entry, &vfs) {
        Ok(el) => el,
        Err(err_json) => return err_json,
    };
    let closed = match elaborated.closed_program() {
        Ok(tree) => tree,
        Err(err) => {
            return obj([
                ("ok", Json::Bool(false)),
                ("error", Json::Str(err.to_string())),
            ]);
        }
    };
    let core_text = closed.print();
    let expanded_text = match expand::expansion(&closed) {
        Ok(exp) => {
            let mut out = String::new();
            for kept in &exp.kept {
                out.push_str(&format!("// {kept}\n"));
            }
            out.push_str(&exp.program.print());
            out
        }
        Err(err) => format!("// expansion error: {err}"),
    };
    let (program, _) = match resolve_vfs(&elaborated) {
        Ok(pair) => pair,
        Err(err_json) => return err_json,
    };
    let llvm_ir = match codegen::emit_llvm(&program, usize_bits) {
        Ok(ir) => ir,
        Err(err) => format!("; LLVM IR emission error: {err}\n"),
    };
    let c_header = match codegen::check_symbol_names(&program)
        .and_then(|()| codegen::check_c_names(&program))
    {
        Ok(()) => codegen::emit_c_header(&program, usize_bits),
        Err(err) => format!("/* C header error: {err} */\n"),
    };

    obj([
        ("ok", Json::Bool(true)),
        ("coreText", Json::Str(core_text)),
        ("expandedText", Json::Str(expanded_text)),
        ("llvmIr", Json::Str(llvm_ir)),
        ("cHeader", Json::Str(c_header)),
    ])
}

// ---------------------------------------------------------------------------
// 5. Batch `//! run` Directive Runner (Mode 1)
// ---------------------------------------------------------------------------

fn strip_directives(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for line in source.lines() {
        if line.trim_end_matches('\r').starts_with("//!") {
            out.push('\n'); // preserve exact source line numbers!
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn op_run_directives(req: &Json) -> Json {
    let (entry, vfs) = extract_vfs(req);
    let entry_source = vfs.get(&entry).cloned().unwrap_or_default();
    let blocks = collect_directive_blocks(&entry_source);
    if blocks.is_empty() {
        return obj([
            ("ok", Json::Bool(true)),
            ("totalRuns", Json::Int(0)),
            ("passedRuns", Json::Int(0)),
            ("scenarios", Json::Arr(Vec::new())),
        ]);
    }

    let base_code = strip_directives(&entry_source);
    let mut scenarios = Vec::new();
    let mut total_runs = 0usize;
    let mut passed_runs = 0usize;

    for block in &blocks {
        if block.kind != "run" {
            continue;
        }
        total_runs += 1;
        let single_source = format!("{base_code}\n{}\n", block.text);
        let mut single_vfs = vfs.clone();
        single_vfs.insert(entry.clone(), single_source.clone());

        let rep = script::check_surface_with_files(&entry, &single_source, &mut |path| {
            lookup_vfs(&single_vfs, path)
        });
        let passed = rep.failures.is_empty();
        if passed {
            passed_runs += 1;
        }
        let rules_obj = Json::Obj(
            rep.rules
                .iter()
                .map(|(k, v)| ((*k).to_string(), Json::Int(*v as i64)))
                .collect(),
        );
        scenarios.push(obj([
            ("line", Json::Int(block.line as i64)),
            ("summary", Json::Str(block.summary.clone())),
            ("directive", Json::Str(block.text.clone())),
            ("passed", Json::Bool(passed)),
            ("compared", Json::Bool(rep.compared > 0)),
            (
                "failures",
                Json::Arr(rep.failures.into_iter().map(Json::Str).collect()),
            ),
            ("rules", rules_obj),
        ]));
    }

    // Also run the full file directive report once to catch `//! check` / `//! warn` / `//! reject`
    let overall =
        script::check_surface_with_files(&entry, &entry_source, &mut |path| lookup_vfs(&vfs, path));

    obj([
        ("ok", Json::Bool(overall.failures.is_empty())),
        ("totalRuns", Json::Int(total_runs as i64)),
        ("passedRuns", Json::Int(passed_runs as i64)),
        ("scenarios", Json::Arr(scenarios)),
        (
            "overallFailures",
            Json::Arr(overall.failures.into_iter().map(Json::Str).collect()),
        ),
    ])
}

// ---------------------------------------------------------------------------
// 6. Interactive Host Stepper ("Play as the Environment", Mode 2)
// ---------------------------------------------------------------------------

const PAUSE_TOKEN: &str = "__VN2_INTERACTIVE_PAUSE__";

#[derive(Clone, Debug)]
enum ReplayDecision {
    Call {
        control: String,
        answer: Answer,
        display_answer: String,
    },
    Waiting {
        choice: usize,
    },
    Turn {
        choice: usize,
    },
    CancelRoot,
}

#[derive(Clone, Debug)]
struct HistoryEntry {
    step_index: usize,
    kind: &'static str,
    label: String,
    detail: String,
}

#[derive(Clone, Debug)]
struct WritableParam {
    index: usize,
    name: String,
    ty: String,
    current_value: String,
}

#[derive(Clone, Debug)]
struct PromptField {
    name: String,
    ty: String,
    default_value: String,
}

#[derive(Clone, Debug)]
struct PromptAlternative {
    name: String,
    fields: Vec<PromptField>,
}

#[derive(Clone, Debug)]
enum PendingPrompt {
    HostCall {
        control_name: String,
        is_async: bool,
        is_cancellable: bool,
        faults: bool,
        arguments: Vec<String>,
        writable_params: Vec<WritableParam>,
        alternatives: Vec<PromptAlternative>,
    },
    PickWaiting {
        options: Vec<(usize, String, Vec<String>)>,
    },
}

struct InteractiveHost<'p> {
    program: &'p Program,
    decisions: VecDeque<ReplayDecision>,
    consumed: usize,
    history: Vec<HistoryEntry>,
    recorded_script: VecDeque<(String, Answer)>,
    recorded_waiting: VecDeque<usize>,
    recorded_turns: VecDeque<usize>,
    recorded_cancel_decisions: VecDeque<bool>,
    root_cancelled: bool,
    prompt: Option<PendingPrompt>,
    next_resource_id: u64,
}

impl Host for InteractiveHost<'_> {
    fn should_cancel_root(&mut self, _turn: u64) -> bool {
        if self.root_cancelled {
            return false;
        }
        if matches!(self.decisions.front(), Some(ReplayDecision::CancelRoot)) {
            self.decisions.pop_front();
            let idx = self.consumed;
            self.consumed += 1;
            self.root_cancelled = true;
            self.recorded_cancel_decisions.push_back(true);
            self.history.push(HistoryEntry {
                step_index: idx,
                kind: "cancel_root",
                label: "Cancel root task".to_string(),
                detail: "withdrew pending cancellable waits".to_string(),
            });
            return true;
        }
        self.recorded_cancel_decisions.push_back(false);
        false
    }

    fn pick_turn(&mut self, ready_count: usize) -> usize {
        if ready_count > 1
            && let Some(ReplayDecision::Turn { choice }) = self.decisions.front().cloned()
        {
            self.decisions.pop_front();
            let idx = self.consumed;
            self.consumed += 1;
            let chosen = choice.min(ready_count - 1);
            self.recorded_turns.push_back(chosen);
            self.history.push(HistoryEntry {
                step_index: idx,
                kind: "turn",
                label: format!("Task turn #{chosen}"),
                detail: format!("selected ready task {chosen} of {ready_count}"),
            });
            return chosen;
        }
        self.recorded_turns.push_back(0);
        0
    }

    fn pick_waiting(&mut self, waiting: &[(&Control, &[Value])]) -> usize {
        if waiting.len() <= 1 {
            self.recorded_waiting.push_back(0);
            return 0;
        }
        match self.decisions.front().cloned() {
            Some(ReplayDecision::Waiting { choice }) => {
                self.decisions.pop_front();
                let idx = self.consumed;
                self.consumed += 1;
                let chosen = choice.min(waiting.len() - 1);
                let (ctrl, args) = waiting[chosen];
                let args_str: Vec<String> = args.iter().map(Value::to_string).collect();
                self.recorded_waiting.push_back(chosen);
                self.history.push(HistoryEntry {
                    step_index: idx,
                    kind: "waiting",
                    label: format!("Wake `{}` (#{chosen})", ctrl.name),
                    detail: format!("{}({})", ctrl.name, args_str.join(", ")),
                });
                chosen
            }
            Some(ReplayDecision::Call { control, .. }) => {
                if let Some(pos) = waiting.iter().position(|(c, _)| c.name == control) {
                    self.recorded_waiting.push_back(pos);
                    pos
                } else {
                    self.recorded_waiting.push_back(0);
                    0
                }
            }
            None => {
                let options = waiting
                    .iter()
                    .enumerate()
                    .map(|(i, (c, args))| {
                        (
                            i,
                            c.name.clone(),
                            args.iter().map(Value::to_string).collect(),
                        )
                    })
                    .collect();
                self.prompt = Some(PendingPrompt::PickWaiting { options });
                0
            }
            _ => {
                self.recorded_waiting.push_back(0);
                0
            }
        }
    }

    fn call(
        &mut self,
        control: &Control,
        arguments: &[Value],
        _config: &Config,
    ) -> Result<Answer, String> {
        if self.prompt.is_some() {
            return Err(PAUSE_TOKEN.to_string());
        }
        // Scan already- seen resource IDs in arguments so suggestions never collide
        for val in arguments {
            bump_resource_counter(val, &mut self.next_resource_id);
        }

        if let Some(front) = self.decisions.pop_front() {
            let idx = self.consumed;
            self.consumed += 1;
            match front {
                ReplayDecision::Call {
                    control: expected_name,
                    answer,
                    display_answer,
                } => {
                    if expected_name != control.name {
                        return Err(format!(
                            "recorded step expected `{expected_name}`, but `{}` was called",
                            control.name
                        ));
                    }
                    for val in match &answer.completion {
                        Completion::Returned { payload, .. } => payload.as_slice(),
                        Completion::Fault(_) => &[],
                    } {
                        bump_resource_counter(val, &mut self.next_resource_id);
                    }
                    let args_str: Vec<String> = arguments.iter().map(Value::to_string).collect();
                    self.history.push(HistoryEntry {
                        step_index: idx,
                        kind: "call",
                        label: format!("{}({})", control.name, args_str.join(", ")),
                        detail: display_answer,
                    });
                    self.recorded_script
                        .push_back((control.name.clone(), answer.clone()));
                    return Ok(answer);
                }
                other => {
                    return Err(format!(
                        "unexpected replay step `{other:?}` when `{}` was called",
                        control.name
                    ));
                }
            }
        }

        // Queue exhausted -> capture rich PendingPrompt::HostCall for the UI!
        let args_str: Vec<String> = arguments.iter().map(Value::to_string).collect();
        let mut writable_params = Vec::new();
        for (p_idx, param) in control.parameters.iter().enumerate() {
            if matches!(param.ty, Type::Ref(BorrowMode::Exclusive, _)) {
                let current_val = arguments
                    .get(p_idx)
                    .map(Value::to_string)
                    .unwrap_or_default();
                writable_params.push(WritableParam {
                    index: p_idx,
                    name: param.name.clone(),
                    ty: param.ty.deref_type().to_string(),
                    current_value: current_val,
                });
            }
        }
        let mut next_res = self.next_resource_id;
        let alternatives = control
            .contract
            .iter()
            .map(|alt| {
                let fields = alt
                    .fields
                    .iter()
                    .map(|f| PromptField {
                        name: f.name.clone(),
                        ty: f.ty.to_string(),
                        default_value: default_value_suggestion(self.program, &f.ty, &mut next_res),
                    })
                    .collect();
                PromptAlternative {
                    name: alt.name.clone(),
                    fields,
                }
            })
            .collect();

        self.prompt = Some(PendingPrompt::HostCall {
            control_name: control.name.clone(),
            is_async: control.is_async,
            is_cancellable: control.is_cancellable(),
            faults: control.faults,
            arguments: args_str,
            writable_params,
            alternatives,
        });
        Err(PAUSE_TOKEN.to_string())
    }
}

fn bump_resource_counter(val: &Value, next_id: &mut u64) {
    if let Value::Resource { id, .. } = val
        && *id >= *next_id
    {
        *next_id = *id + 1;
    }
}

fn parse_replay_steps(
    program: &Program,
    steps_json: &[Json],
) -> Result<VecDeque<ReplayDecision>, String> {
    let mut out = VecDeque::with_capacity(steps_json.len());
    for (idx, item) in steps_json.iter().enumerate() {
        let kind = item.get_str("kind").unwrap_or("call");
        match kind {
            "cancel_root" => out.push_back(ReplayDecision::CancelRoot),
            "turn" => {
                let choice = item.get("choice").and_then(Json::as_usize).unwrap_or(0);
                out.push_back(ReplayDecision::Turn { choice });
            }
            "waiting" => {
                let choice = item.get("choice").and_then(Json::as_usize).unwrap_or(0);
                out.push_back(ReplayDecision::Waiting { choice });
            }
            "call" => {
                let ctrl_name = item
                    .get_str("control")
                    .ok_or_else(|| format!("step {idx}: missing `control`"))?;
                let ctrl_ref = program.control(ctrl_name).map(|cid| &program.controls[cid]);
                let comp_kind = item.get_str("completionType").unwrap_or("returned");
                let completion = if comp_kind == "fault" {
                    let msg = item.get_str("faultMessage").unwrap_or("host fault");
                    Completion::Fault(msg.to_string())
                } else {
                    let alt_name = item
                        .get_str("alternative")
                        .ok_or_else(|| format!("step {idx}: missing `alternative`"))?;
                    let raw_payload = item.get("payload").and_then(Json::as_arr).unwrap_or(&[]);
                    let alt_def =
                        ctrl_ref.and_then(|c| c.contract.iter().find(|a| a.name == alt_name));
                    let mut payload = Vec::with_capacity(raw_payload.len());
                    for (f_idx, val_json) in raw_payload.iter().enumerate() {
                        let val_str = val_json.as_str().ok_or_else(|| {
                            format!("step {idx}: payload[{f_idx}] must be string")
                        })?;
                        let exp_ty = alt_def.and_then(|a| a.fields.get(f_idx).map(|f| &f.ty));
                        let parsed = script::parse_answer_value(program, ctrl_ref, val_str, exp_ty)
                            .map_err(|e| format!("step {idx} `{ctrl_name}` field {f_idx}: {e}"))?;
                        payload.push(parsed);
                    }
                    Completion::Returned {
                        alternative: alt_name.to_string(),
                        payload,
                    }
                };

                let mut writes = Vec::new();
                if let Some(writes_arr) = item.get("writes").and_then(Json::as_arr) {
                    for w in writes_arr {
                        if let (Some(p_idx), Some(val_str)) =
                            (w.get("index").and_then(Json::as_usize), w.get_str("value"))
                        {
                            let exp_ty = ctrl_ref
                                .and_then(|c| c.parameters.get(p_idx))
                                .map(|p| p.ty.deref_type());
                            let val = script::parse_value(program, val_str, exp_ty)
                                .map_err(|e| format!("step {idx} write[{p_idx}]: {e}"))?;
                            writes.push((p_idx, val));
                        }
                    }
                }

                let display_answer = match &completion {
                    Completion::Returned {
                        alternative,
                        payload,
                    } => {
                        if payload.is_empty() {
                            alternative.clone()
                        } else {
                            let ps: Vec<String> = payload.iter().map(Value::to_string).collect();
                            format!("{alternative} {{{}}}", ps.join(", "))
                        }
                    }
                    Completion::Fault(msg) => format!("fault \"{msg}\""),
                };

                out.push_back(ReplayDecision::Call {
                    control: ctrl_name.to_string(),
                    answer: Answer { completion, writes },
                    display_answer,
                });
            }
            other => return Err(format!("step {idx}: unknown step kind `{other}`")),
        }
    }
    Ok(out)
}

fn format_directive_answer(name: &str, ans: &Answer, ctrl: Option<&Control>) -> String {
    let mut base = match &ans.completion {
        Completion::Returned {
            alternative,
            payload,
        } => {
            if payload.is_empty() {
                format!("{name} -> {alternative}")
            } else {
                let ps: Vec<String> = payload.iter().map(Value::to_string).collect();
                format!("{name} -> {alternative} {{{}}}", ps.join(", "))
            }
        }
        Completion::Fault(msg) => {
            let escaped = msg.replace('\\', "\\\\").replace('"', "\\\"");
            format!("{name} -> fault \"{escaped}\"")
        }
    };
    for (idx, val) in &ans.writes {
        let pname = ctrl
            .and_then(|c| c.parameters.get(*idx))
            .map(|p| p.name.as_str())
            .unwrap_or("arg");
        base.push_str(&format!(" ~{pname} <- {val}"));
    }
    base
}

fn build_saved_directive(
    program: &Program,
    surface_entry: &str,
    args: &[Value],
    script_answers: &VecDeque<(String, Answer)>,
    end: &End,
) -> Option<String> {
    let args_str: Vec<String> = args.iter().map(Value::to_string).collect();
    let expect_str = match end {
        End::Done {
            alternative,
            payload,
        } => {
            if payload.is_empty() {
                format!("done {alternative}")
            } else {
                let ps: Vec<String> = payload.iter().map(Value::to_string).collect();
                format!("done {alternative} {{{}}}", ps.join(", "))
            }
        }
        End::Faulted(msg) => {
            let escaped = msg.replace('\\', "\\\\").replace('"', "\\\"");
            format!("faulted \"{escaped}\"")
        }
        End::Terminated(code) => format!("terminated {code}"),
        End::Stuck(s) => format!("stuck X{} {}", s.state, s.clause),
        // A run at rest ([E-Rest] of the core): a directive expects it by
        // the one word.
        End::Deadlocked => "deadlocked".to_string(),
        _ => return None,
    };

    let mut line = format!("//! run {surface_entry}({})", args_str.join(", "));
    if !script_answers.is_empty() {
        let items: Vec<String> = script_answers
            .iter()
            .map(|(cname, ans)| {
                let ctrl = program.control(cname).map(|cid| &program.controls[cid]);
                format_directive_answer(cname, ans, ctrl)
            })
            .collect();
        line.push_str(&format!(" with [{}]", items.join("; ")));
    }
    line.push_str(&format!(" => {expect_str}"));
    Some(line)
}

fn op_step_interactive(req: &Json) -> Json {
    let (entry_file, vfs) = extract_vfs(req);
    let Some(surface_entry) = req.get_str("entry") else {
        return obj([
            ("ok", Json::Bool(false)),
            (
                "error",
                Json::Str("missing `entry` control name".to_string()),
            ),
        ]);
    };
    let fuel = req.get_u64("fuel").unwrap_or(100_000);

    let elaborated = match elaborate_vfs(&entry_file, &vfs) {
        Ok(el) => el,
        Err(err_json) => return err_json,
    };
    let (program, _) = match resolve_vfs(&elaborated) {
        Ok(pair) => pair,
        Err(err_json) => return err_json,
    };

    let core_entry = elaborated
        .renamed
        .get(surface_entry)
        .cloned()
        .unwrap_or_else(|| surface_entry.to_string());

    let Some(ctrl_id) = program.control(&core_entry) else {
        return obj([
            ("ok", Json::Bool(false)),
            (
                "error",
                Json::Str(format!("control `{surface_entry}` not found in program")),
            ),
        ]);
    };
    let entry_ctrl = &program.controls[ctrl_id];

    // Parse entry arguments
    let raw_args = req.get("args").and_then(Json::as_arr).unwrap_or(&[]);
    if raw_args.len() != entry_ctrl.parameters.len() {
        return obj([
            ("ok", Json::Bool(false)),
            (
                "error",
                Json::Str(format!(
                    "`{surface_entry}` expects {} argument(s), got {}",
                    entry_ctrl.parameters.len(),
                    raw_args.len()
                )),
            ),
        ]);
    }
    let mut parsed_args = Vec::with_capacity(raw_args.len());
    for (i, arg_json) in raw_args.iter().enumerate() {
        let Some(arg_str) = arg_json.as_str() else {
            return obj([
                ("ok", Json::Bool(false)),
                ("error", Json::Str(format!("argument {i} must be a string"))),
            ]);
        };
        let exp_ty = &entry_ctrl.parameters[i].ty;
        match script::parse_value(&program, arg_str, Some(exp_ty)) {
            Ok(v) => parsed_args.push(v),
            Err(e) => {
                return obj([
                    ("ok", Json::Bool(false)),
                    (
                        "error",
                        Json::Str(format!(
                            "parameter `{}` ({}): {e}",
                            entry_ctrl.parameters[i].name, exp_ty
                        )),
                    ),
                ]);
            }
        }
    }

    let raw_steps = req.get("steps").and_then(Json::as_arr).unwrap_or(&[]);
    let decisions = match parse_replay_steps(&program, raw_steps) {
        Ok(d) => d,
        Err(e) => return obj([("ok", Json::Bool(false)), ("error", Json::Str(e))]),
    };

    let mut next_res_id = 1u64;
    for v in &parsed_args {
        bump_resource_counter(v, &mut next_res_id);
    }

    let interactive = InteractiveHost {
        program: &program,
        decisions,
        consumed: 0,
        history: Vec::new(),
        recorded_script: VecDeque::new(),
        recorded_waiting: VecDeque::new(),
        recorded_turns: VecDeque::new(),
        recorded_cancel_decisions: VecDeque::new(),
        root_cancelled: false,
        prompt: None,
        next_resource_id: next_res_id,
    };
    let mut host = Arithmetic(interactive);
    let config = Config {
        fuel,
        ..Config::default()
    };

    let oracle_run = villanelle_v2::oracle::run(
        &program,
        &core_entry,
        parsed_args.clone(),
        &mut host,
        &config,
    );
    let inner = host.0;

    let history_json: Vec<Json> = inner
        .history
        .iter()
        .map(|h| {
            obj([
                ("stepIndex", Json::Int(h.step_index as i64)),
                ("kind", Json::Str(h.kind.to_string())),
                ("label", Json::Str(h.label.clone())),
                ("detail", Json::Str(h.detail.clone())),
            ])
        })
        .collect();

    let trace_json: Vec<Json> = oracle_run
        .trace
        .iter()
        .map(|ev: &Event| Json::Str(ev.to_string()))
        .collect();

    // Did we pause waiting on an interactive decision?
    if matches!(&oracle_run.end, End::HostFailed(msg) if msg == PAUSE_TOKEN)
        && let Some(prompt) = inner.prompt
    {
        let prompt_json = match prompt {
            PendingPrompt::HostCall {
                control_name,
                is_async,
                is_cancellable,
                faults,
                arguments,
                writable_params,
                alternatives,
            } => {
                let alts_json: Vec<Json> = alternatives
                    .into_iter()
                    .map(|alt| {
                        let fs: Vec<Json> = alt
                            .fields
                            .into_iter()
                            .map(|f| {
                                obj([
                                    ("name", Json::Str(f.name)),
                                    ("ty", Json::Str(f.ty)),
                                    ("defaultValue", Json::Str(f.default_value)),
                                ])
                            })
                            .collect();
                        obj([("name", Json::Str(alt.name)), ("fields", Json::Arr(fs))])
                    })
                    .collect();
                let writes_json: Vec<Json> = writable_params
                    .into_iter()
                    .map(|w| {
                        obj([
                            ("index", Json::Int(w.index as i64)),
                            ("name", Json::Str(w.name)),
                            ("ty", Json::Str(w.ty)),
                            ("currentValue", Json::Str(w.current_value)),
                        ])
                    })
                    .collect();
                obj([
                    ("promptKind", Json::Str("call".to_string())),
                    ("control", Json::Str(control_name)),
                    ("isAsync", Json::Bool(is_async)),
                    ("isCancellable", Json::Bool(is_cancellable)),
                    (
                        "canCancelRoot",
                        Json::Bool(entry_ctrl.is_async && !inner.root_cancelled),
                    ),
                    ("faults", Json::Bool(faults)),
                    (
                        "arguments",
                        Json::Arr(arguments.into_iter().map(Json::Str).collect()),
                    ),
                    ("writableParams", Json::Arr(writes_json)),
                    ("alternatives", Json::Arr(alts_json)),
                ])
            }
            PendingPrompt::PickWaiting { options } => {
                let opts_json: Vec<Json> = options
                    .into_iter()
                    .map(|(idx, cname, args)| {
                        obj([
                            ("choice", Json::Int(idx as i64)),
                            ("control", Json::Str(cname)),
                            (
                                "arguments",
                                Json::Arr(args.into_iter().map(Json::Str).collect()),
                            ),
                        ])
                    })
                    .collect();
                obj([
                    ("promptKind", Json::Str("waiting".to_string())),
                    (
                        "canCancelRoot",
                        Json::Bool(entry_ctrl.is_async && !inner.root_cancelled),
                    ),
                    ("options", Json::Arr(opts_json)),
                ])
            }
        };

        return obj([
            ("ok", Json::Bool(true)),
            ("status", Json::Str("paused".to_string())),
            ("prompt", prompt_json),
            ("history", Json::Arr(history_json)),
            ("trace", Json::Arr(trace_json)),
            ("stepsExecuted", Json::Int(oracle_run.steps as i64)),
        ]);
    }

    // Execution finished! Run differential comparison against Erased semantics when eligible.
    let mut replay_sched = Scheduled {
        inner: Arithmetic(Script {
            answers: inner.recorded_script.clone(),
        }),
        turns: inner.recorded_turns,
        waiting: inner.recorded_waiting,
        cancel_at_turn: None,
        cancel_decisions: inner.recorded_cancel_decisions,
    };
    let compared = compare(
        &program,
        &core_entry,
        parsed_args.clone(),
        &mut replay_sched,
        &config,
    );
    let (parity, erased_end_str, diff_detail) = match &compared.verdict {
        Verdict::Same => (
            "same",
            compared
                .erased
                .as_ref()
                .map(|r| r.end.to_string())
                .unwrap_or_default(),
            Json::Null,
        ),
        Verdict::NotCompared => ("not_compared", String::new(), Json::Null),
        Verdict::Differ(diff) => (
            "differ",
            compared
                .erased
                .as_ref()
                .map(|r| r.end.to_string())
                .unwrap_or_default(),
            Json::Str(diff.clone()),
        ),
    };

    let (end_kind, stuck_info) = match &oracle_run.end {
        End::Done { .. } => ("done", Json::Null),
        End::Faulted(_) => ("faulted", Json::Null),
        End::Terminated(_) => ("terminated", Json::Null),
        End::Stuck(s) => (
            "stuck",
            obj([
                ("state", Json::Int(s.state as i64)),
                ("clause", Json::Str(s.clause.to_string())),
                ("control", Json::Str(s.control.clone())),
                ("line", Json::Int(s.line as i64)),
                ("detail", Json::Str(s.detail.clone())),
            ]),
        ),
        End::HostViolation(_) => ("violation", Json::Null),
        End::HostFailed(_) => ("host-failed", Json::Null),
        End::OutOfFuel => ("fuel", Json::Null),
        End::Exhausted => ("exhausted", Json::Null),
        End::Deadlocked => ("deadlocked", Json::Null),
        End::NotAnExecution(_) => ("not-an-execution", Json::Null),
    };

    let rules_obj = Json::Obj(
        oracle_run
            .rules
            .iter()
            .map(|(k, v)| ((*k).to_string(), Json::Int(*v as i64)))
            .collect(),
    );
    let saved_directive = build_saved_directive(
        &program,
        surface_entry,
        &parsed_args,
        &inner.recorded_script,
        &oracle_run.end,
    );

    obj([
        ("ok", Json::Bool(true)),
        ("status", Json::Str("finished".to_string())),
        ("endKind", Json::Str(end_kind.to_string())),
        ("oracleEnd", Json::Str(oracle_run.end.to_string())),
        ("erasedEnd", Json::Str(erased_end_str)),
        ("parity", Json::Str(parity.to_string())),
        ("diffDetail", diff_detail),
        ("stuck", stuck_info),
        ("history", Json::Arr(history_json)),
        ("trace", Json::Arr(trace_json)),
        ("stepsExecuted", Json::Int(oracle_run.steps as i64)),
        ("rules", rules_obj),
        (
            "savedDirective",
            saved_directive.map(Json::Str).unwrap_or(Json::Null),
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SHOW_FILE: &str = "\
extern resource handle on fault release
extern control open(path: &string) ■ opened {file: handle} │ not_found │ denied uses io
extern control read(file: &handle) ■ data {contents: string} │ failed uses io
extern control close(file: handle) ■ closed │ failed uses io

control show_file(path: &string) ■ shown {contents: string} │ missing │ failed uses io
│ Δ open(path)
│ ├ opened {file}
│ ├ not_found → ■ missing
│ └ denied    → ■ failed
│ Δ read(file): data {contents} │ failed
│ Δ close(▾file): closed │ failed
│
╞═ data ∧ closed: ■ shown {contents}
╞═ read.failed ∨ close.failed: ■ failed
╵

//! check
//! run show_file(\"notes.txt\") with [open -> not_found] => done missing
//! run show_file(\"notes.txt\") with [open -> opened {handle#1}; read -> failed; close -> closed] => done failed
//! run show_file(\"notes.txt\") with [open -> opened {handle#1}; read -> data {\"hi\"}; close -> closed] => done shown {\"hi\"}
";

    #[test]
    fn analyze_check_emit_and_run_directives_roundtrip() {
        let req = obj([
            ("op", Json::Str("check".to_string())),
            ("entryFile", Json::Str("show_file.rails".to_string())),
            ("source", Json::Str(SAMPLE_SHOW_FILE.to_string())),
            ("includeCertificates", Json::Bool(true)),
        ])
        .to_json_string();
        let res = json::parse(&handle_json(&req)).expect("valid response json");
        assert_eq!(res.get_bool("ok"), Some(true), "check failed: {res:?}");
        assert!(res.get_u64("validatedCount").unwrap_or(0) > 0);

        // Plain-to-Rails formatting
        let plain = "control spend(total: u32, used: u32) exits left {value: u32} | over {\n    if used > total => exit over\n    exit left {total - used}\n}\n";
        let fmt_req = obj([
            ("op", Json::Str("format".to_string())),
            ("source", Json::Str(plain.to_string())),
        ])
        .to_json_string();
        let fmt_res = json::parse(&handle_json(&fmt_req)).unwrap();
        assert_eq!(fmt_res.get_bool("ok"), Some(true));
        assert!(
            fmt_res
                .get_str("formatted")
                .unwrap()
                .contains("│ ? used > total")
        );

        // Batch directives
        let run_req = obj([
            ("op", Json::Str("run_directives".to_string())),
            ("entryFile", Json::Str("show_file.rails".to_string())),
            ("source", Json::Str(SAMPLE_SHOW_FILE.to_string())),
        ])
        .to_json_string();
        let run_res = json::parse(&handle_json(&run_req)).unwrap();
        assert_eq!(run_res.get_bool("ok"), Some(true), "{run_res:?}");
        assert_eq!(run_res.get_u64("totalRuns"), Some(3));
        assert_eq!(run_res.get_u64("passedRuns"), Some(3));
    }

    #[test]
    fn interactive_stepper_pauses_replays_and_saves_directive() {
        // Step 0: start with zero answers -> pauses on `open("notes.txt")`
        let step0 = obj([
            ("op", Json::Str("step_interactive".to_string())),
            ("entryFile", Json::Str("show_file.rails".to_string())),
            ("source", Json::Str(SAMPLE_SHOW_FILE.to_string())),
            ("entry", Json::Str("show_file".to_string())),
            (
                "args",
                Json::Arr(vec![Json::Str("\"notes.txt\"".to_string())]),
            ),
            ("steps", Json::Arr(Vec::new())),
        ])
        .to_json_string();
        let r0 = json::parse(&handle_json(&step0)).unwrap();
        assert_eq!(r0.get_str("status"), Some("paused"));
        assert_eq!(
            r0.get("prompt").and_then(|p| p.get_str("control")),
            Some("open")
        );

        // Step 1..3: supply `open -> opened {handle#1}`, `read -> failed`, `close -> closed`
        let step3 = obj([
            ("op", Json::Str("step_interactive".to_string())),
            ("entryFile", Json::Str("show_file.rails".to_string())),
            ("source", Json::Str(SAMPLE_SHOW_FILE.to_string())),
            ("entry", Json::Str("show_file".to_string())),
            (
                "args",
                Json::Arr(vec![Json::Str("\"notes.txt\"".to_string())]),
            ),
            (
                "steps",
                Json::Arr(vec![
                    obj([
                        ("kind", Json::Str("call".to_string())),
                        ("control", Json::Str("open".to_string())),
                        ("alternative", Json::Str("opened".to_string())),
                        (
                            "payload",
                            Json::Arr(vec![Json::Str("handle#1".to_string())]),
                        ),
                    ]),
                    obj([
                        ("kind", Json::Str("call".to_string())),
                        ("control", Json::Str("read".to_string())),
                        ("alternative", Json::Str("failed".to_string())),
                        ("payload", Json::Arr(Vec::new())),
                    ]),
                    obj([
                        ("kind", Json::Str("call".to_string())),
                        ("control", Json::Str("close".to_string())),
                        ("alternative", Json::Str("closed".to_string())),
                        ("payload", Json::Arr(Vec::new())),
                    ]),
                ]),
            ),
        ])
        .to_json_string();
        let r3 = json::parse(&handle_json(&step3)).unwrap();
        assert_eq!(r3.get_str("status"), Some("finished"));
        assert_eq!(r3.get_str("oracleEnd"), Some("done failed {}"));
        assert_eq!(r3.get_str("parity"), Some("same"));
        let saved = r3.get_str("savedDirective").unwrap();
        assert!(saved.contains("//! run show_file(\"notes.txt\")"));
        assert!(saved.contains("=> done failed"));
    }

    /// A task that waits for a link that nothing gives is at rest, and the
    /// execution ends `deadlocked` ([E-Rest] of the core). The stepper
    /// reports that end by its own kind and saves the directive that
    /// expects it; with the root cancelled, the same task ends `done`.
    #[test]
    fn interactive_stepper_reports_a_run_at_rest_as_deadlocked() {
        let source = "\
async control waits() ■ rested {n: u32}
│ Δ promise(): made {giver: promise<u32>, ~taker}
│ n := Δ await take(~taker)
│ ├ given {value} → value
│ ├ abandoned     → 1
│ └ cancelled     → 2
│ abandon(▾giver)
│ ■ rested {n}
╵
";
        let step = |steps: Vec<Json>| {
            let request = obj([
                ("op", Json::Str("step_interactive".to_string())),
                ("entryFile", Json::Str("waits.rails".to_string())),
                ("source", Json::Str(source.to_string())),
                ("entry", Json::Str("waits".to_string())),
                ("args", Json::Arr(Vec::new())),
                ("steps", Json::Arr(steps)),
            ])
            .to_json_string();
            json::parse(&handle_json(&request)).expect("valid response json")
        };
        let at_rest = step(Vec::new());
        assert_eq!(at_rest.get_str("status"), Some("finished"), "{at_rest:?}");
        assert_eq!(at_rest.get_str("endKind"), Some("deadlocked"));
        assert_eq!(at_rest.get_str("oracleEnd"), Some("deadlocked"));
        assert_eq!(at_rest.get_str("erasedEnd"), Some("deadlocked"));
        assert_eq!(at_rest.get_str("parity"), Some("same"));
        assert_eq!(
            at_rest.get_str("savedDirective"),
            Some("//! run waits() => deadlocked")
        );
        let cancelled = step(vec![obj([("kind", Json::Str("cancel_root".to_string()))])]);
        assert_eq!(
            cancelled.get_str("status"),
            Some("finished"),
            "{cancelled:?}"
        );
        assert_eq!(cancelled.get_str("endKind"), Some("done"));
        assert_eq!(cancelled.get_str("oracleEnd"), Some("done rested {2}"));
    }

    #[test]
    fn check_surface_with_files_prefers_supplied_entry_source_over_stale_vfs() {
        let stale_entry =
            "pub control f(x: u32) ■ ok {v: u32}\n│ ■ ok {0}\n╵\n//! run f(7) => done ok {7}\n";
        let fresh_entry =
            "pub control f(x: u32) ■ ok {v: u32}\n│ ■ ok {x}\n╵\n//! run f(7) => done ok {7}\n";
        let rep = script::check_surface_with_files("main.rails", fresh_entry, &mut |path| {
            if path == "main.rails" {
                Ok(stale_entry.to_string())
            } else {
                Err("missing".to_string())
            }
        });
        assert!(
            rep.failures.is_empty(),
            "expected supplied fresh_entry to pass, got: {:?}",
            rep.failures
        );
    }
}
