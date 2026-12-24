"""breaks670.py V2 PART PARTS: each break of the bounds on a kind alone, and the tests that notice it (PARTS 0 only checks the places)."""
import pathlib, re, subprocess, sys
root, part, parts = pathlib.Path(sys.argv[1]), int(sys.argv[2]), int(sys.argv[3])
G, S, T, R, X = "src/surface/generics.rs", "src/surface.rs", "src/typed.rs", "src/resolve.rs", "src/text.rs"
STAND = "let kind = kind.unwrap_or(Kind::Must);"
B = [
 ("a-vector-is-copy", G, "                    pending.push(*inner);\n                    Kind::Drop\n", "                    pending.push(*inner);\n                    Kind::Copy\n"),
 ("a-vector-holds-nothing", G, "                    pending.push(*inner);\n                    Kind::Drop\n", "                    let _ = inner;\n                    Kind::Drop\n"),
 ("a-map-holds-nothing", G, "                    pending.extend([*key, *value]);\n", "                    let _ = (key, value);\n"),
 ("a-promise-is-drop", G, "                | Type::Promise(_) => Kind::Must,\n", "                => Kind::Must,\n                Type::Promise(_) => Kind::Drop,\n"),
 ("text-and-futures-are-copy", G, "Type::String | Type::Ref(BorrowMode::Exclusive, _) | Type::Future(_) => Kind::Drop,", "Type::String | Type::Ref(BorrowMode::Exclusive, _) | Type::Future(_) => Kind::Copy,"),
 ("an-exclusive-borrow-is-copy", G, "                | Type::Ref(BorrowMode::Shared, _)\n                | Type::Callable(_) => Kind::Copy,", "                | Type::Ref(_, _)\n                | Type::Callable(_) => Kind::Copy,"),
 ("fields-without-the-arguments", G, "            map.insert(generic.name.clone(), ty.clone());\n            if let Some(bound) = &generic.bound\n                && let Some(members)", "            if let Some(bound) = &generic.bound\n                && let Some(members)"),
 ("fields-without-the-members", G, "                bind_members(&generic.name, members, &mut map);\n            }\n        }\n        for field in fields {", "                let _ = members;\n            }\n        }\n        for field in fields {"),
 ("a-copy-struct-is-drop", G, "TopDecl::Struct(st, ..) if st.is_copy || st.is_view => {", "TopDecl::Struct(st, ..) if st.is_view => {"),
 ("a-view-is-drop", G, "TopDecl::Struct(st, ..) if st.is_copy || st.is_view => {", "TopDecl::Struct(st, ..) if st.is_copy => {"),
 ("a-copy-variant-is-drop", G, "if var.is_copy { Kind::Copy } else { Kind::Drop },", "Kind::Drop,"),
 ("no-kind-is-held", G, "                if found > asked {\n                    return Err(", "                if false && found > asked {\n                    return Err("),
 ("the-kind-itself-is-refused", G, "                if found > asked {\n                    return Err(", "                if found >= asked {\n                    return Err("),
 ("arguments-of-a-written-type-not-held", G, "                    self.check_written(argument, line)?;\n", "                    let _ = argument;\n"),
 ("a-written-type-not-held", G, "        self.walk_type(ty, line, None)?;\n        self.check_written(&written, line)", "        let _ = &written;\n        self.walk_type(ty, line, None)"),
 ("a-signature-of-a-trait-not-held", G, "                self.check_written(&written, line)\n", "                let _ = &written;\n                Ok(())\n"),
 ("an-associated-type-not-held", G, "                if found > asked {\n                    return fail(", "                if false && found > asked {\n                    return fail("),
 ("a-call-not-held", G, "        self.check_bounds(template, &types)?;\n", ""),
 ("an-instance-not-held", G, "if let Err((clause, message)) = self.check_bounds(template, arguments) {", "if let (Err((clause, message)), true) = (self.check_bounds(template, arguments), false) {"),
 ("stand-in-always-must", G, STAND, "let kind = kind.map_or(Kind::Must, |_| Kind::Must);"),
 ("stand-in-copy-under-drop", G, STAND, "let kind = kind.map_or(Kind::Must, |_| Kind::Copy);"),
 ("stand-in-drop-under-copy", G, STAND, "let kind = kind.map_or(Kind::Must, |_| Kind::Drop);"),
 ("stand-in-drop-without-a-bound", G, STAND, "let kind = kind.unwrap_or(Kind::Drop);"),
 ("stand-in-copy-without-a-bound", G, STAND, "let kind = kind.unwrap_or(Kind::Copy);"),
 ("a-member-has-no-kind", G, "stand(&member_type, declared.kinds.get(member).copied());", "stand(&member_type, None);"),
 ("a-member-has-the-parameters-kind", G, "stand(&member_type, declared.kinds.get(member).copied());", "stand(&member_type, generic.kind);"),
 ("a-copied-view-keeps-its-exclusive-borrow", G, "generic.kind != Some(Kind::Copy) || *mode == BorrowMode::Shared", "true || *mode == BorrowMode::Shared"),
 ("every-view-loses-its-exclusive-borrow", G, "generic.kind != Some(Kind::Copy) || *mode == BorrowMode::Shared", "*mode == BorrowMode::Shared"),
 ("self-is-copy-in-a-trait", G, "let kind = kinds.get(name).copied().unwrap_or(Kind::Must);", "let kind = kinds.get(name).copied().unwrap_or(Kind::Copy);"),
 ("a-fault-keeps-it", T, "self.on_fault_release || self.kind != Kind::Must", "self.on_fault_release"),
 ("a-fault-keeps-it-under-drop", T, "self.on_fault_release || self.kind != Kind::Must", "self.on_fault_release || self.kind == Kind::Copy"),
 ("a-fault-lets-go-of-all", T, "self.on_fault_release || self.kind != Kind::Must", "true"),
 ("drop-is-cloned", R, "Type::Resource(id, _) => self.resources[*id].kind == Kind::Copy,", "Type::Resource(id, _) => self.resources[*id].kind != Kind::Must,"),
 ("copy-is-not-cloned", R, "Type::Resource(id, _) => self.resources[*id].kind == Kind::Copy,", "Type::Resource(id, _) => { let _ = id; false }"),
 ("the-typed-copy-is-not-cloned", T, "Type::Resource(id, _) => self.resources[*id].kind == Kind::Copy,", "Type::Resource(id, _) => { let _ = id; false }"),
 ("the-typed-kind-is-must", T, "Type::Resource(id, _) => self.resources[*id].kind,", "Type::Resource(id, _) => { let _ = id; Kind::Must }"),
 ("the-resolved-kind-is-must", R, "Type::Resource(id, _) => self.resources[*id].kind,", "Type::Resource(id, _) => { let _ = id; Kind::Must }"),
 ("a-copy-stand-in-is-no-resource", T, "                Type::Resource(_, _) => true,\n", "                Type::Resource(id, _) => program.resources[*id].kind == Kind::Must,\n"),
 ("the-core-text-reads-stand-ins", X, "lex_with(source, false)", "lex_with(source, true)"),
 ("the-name-of-a-promise-does-not", X, "tokens: lex_with(source, true)?,", "tokens: lex_with(source, false)?,"),
 ("a-kind-before-a-dot", S, "Tok::Name(word) if self.peek_next() != &Tok::Dot => bound_kind(word),", "Tok::Name(word) => bound_kind(word),"),
 ("a-trait-named-drop", S, "                if bound_kind(&name).is_some() {", "                if false && bound_kind(&name).is_some() {"),
 ("two-kinds-in-a-bound", S, "if kind.is_some() && self.peek_kind().is_some() {", "if false && self.peek_kind().is_some() {"),
 ("the-formatter-loses-the-kind", S, "(Some(kind), Some(bound)) => Some(format!(\"{} + {bound}\", kind.name())),", "(Some(_), Some(bound)) => Some(bound.clone()),"),
 ("an-implementation-bounds", S, "                if block == Block::Implement {\n                    return fail(\n                        line_no,\n                        \"U29\",", "                if false && block == Block::Implement {\n                    return fail(\n                        line_no,\n                        \"U29\","),
]
if len(sys.argv) > 4: B = [b for b in B if b[0] in sys.argv[4:]]  # only these
kept = {f: (root / f).read_text() for f in {b[1] for b in B}}
bad = [f"{n}: {kept[f].count(o)} places" for n, f, o, _ in B if kept[f].count(o) != 1]
if bad: sys.exit("\n".join(bad))
if parts == 0: sys.exit(f"{len(B)} breaks, each at one place")
TESTS = ["kind_bounds", "generated_generics", "generics", "iterators", "promises_rails"]
def tests():
    try: r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", *(a for t in TESTS for a in ("--test", t))], cwd=root, capture_output=True, text=True, timeout=900)
    except subprocess.TimeoutExpired: return "1 tests fail (no end within 15 minutes)"
    # Which file a test belongs to: cargo names the file on standard error, the tests come on standard output.
    if r.returncode and not re.search(r"^test result", r.stdout, re.M): return "DOES NOT BUILD " + r.stderr[-600:].replace("\n", " ")
    files = r.stdout.split("\nrunning ")[1:]
    names = re.findall(r"Running tests/(\w+)\.rs", r.stderr)
    found = {n: len(re.findall(r"^test \S+ \.\.\. FAILED", t, re.M)) for n, t in zip(names, files)}
    found = {n: c for n, c in found.items() if c}
    return f"{sum(found.values())} tests fail {found}" if found else "NOTHING NOTICES IT" if r.returncode == 0 else "NO ANSWER " + r.stderr[-300:].replace("\n", " ")
if part == 0: print(f"unbroken: {tests()}", flush=True)
for name, file, old, new in B[part::parts]:
    (root / file).write_text(kept[file].replace(old, new)); print(f"{name}: {tests()}", flush=True); (root / file).write_text(kept[file])
