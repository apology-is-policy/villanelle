TESTS = ["policies", "documents"]
R, T, S, C, E, K, O = "src/resolve/policies.rs", "src/text.rs", "src/syntax.rs", "src/closing.rs", "src/expand.rs", "src/check.rs", "src/oracle.rs"
Y = "src/typed.rs"
B = [
 ("policy-declared-twice", R, "                .any(|other| other.name == policy.name)", "                .any(|_| false)"),
 ("subject-of-any-name", R, "let Some(id) = program.resources.iter().position(|r| r.name == *resource) else {", "let Some(id) = program.resources.iter().position(|r| r.name == *resource).or(Some(0)) else {"),
 ("no-state-is-fine", R, "if source.states.is_empty() {", "if false {"),
 ("two-states-of-one-name", R, "            .any(|earlier| earlier.name == state.name)", "            .any(|_| false)"),
 ("forbidden-line-twice", R, """                    let found = self.event(event, line.line)?;
                    if state.lines.iter().any(|other| other.event == found) {
                        return twice(line.line, &event.operation);
                    }
                    state.lines.push(PolicyLine {
                        event: found,
                        rule: PolicyRule::Forbidden,""", """                    let found = self.event(event, line.line)?;
                    state.lines.push(PolicyLine {
                        event: found,
                        rule: PolicyRule::Forbidden,"""),
 ("steps-line-twice", R, """                    if state.lines.iter().any(|other| other.event == found) {
                        return twice(line.line, &event.operation);
                    }
                    let rule""", "                    let rule"),
 ("effect-twice", R, "if effects.contains(&effect.as_str()) {", "if false {"),
 ("exit-in-a-subject-policy", R, "                    if self.subject.is_some() {\n                        return fail(", "                    if false {\n                        return fail("),
 ("exit-line-twice", R, "None if state.no_exit =>", "None if false =>"),
 ("exit-with-line-twice", R, "Some(name) if state.no_exit_with.contains(name) =>", "Some(_) if false =>\n                            return twice(line.line, \"\"),\n                        Some(name) if false =>"),
 ("exit-line-forgotten", R, "None => state.no_exit = true,", "None => {}"),
 ("effect-before-the-own-line", R, "if state.lines.iter().all(|line| line.event != event) {", "if true {"),
 ("effect-of-defined-controls-too", R, "if control.body.is_some() || !control.uses", "if !control.uses"),
 ("effect-of-any-name", R, "!control.uses.iter().any(|used| used == effect)", "control.uses.is_empty()"),
 ("effect-forgets-emit", R, "if self.subject.is_none() && effect == BuiltinOp::EMIT_EFFECT {", "if false {"),
 ("effect-is-always-emit-too", R, "if self.subject.is_none() && effect == BuiltinOp::EMIT_EFFECT {", "if self.subject.is_none() {"),
 ("capability-control", R, "if name.contains(\"⟩.\") {", "if false {"),
 ("subject-where-there-is-none", R, "            (None, Some(_)) => {\n                return fail(", "            (None, Some(_)) if self.program.controls.is_empty() => {\n                return fail("),
 ("another-name-for-the-subject", R, "if given.name != subject {", "if false {"),
 ("first-of-two-parameters", R, "            (Some(first), Some(_)) => fail(", "            (Some(index), Some(_)) if index == 0 => Ok(PolicyEvent::Given(id, index)),\n            (Some(first), Some(_)) => fail("),
 ("the-other-parameter", R, ".find(|&index| control.parameters[index].name == *written)", ".find(|&index| control.parameters[index].name != *written)"),
 ("fault-that-is-not-said", R, "                if !faults {\n", "                if false {\n"),
 ("alternative-twice", R, "if slot.replace(target).is_some() {", "if slot.replace(target).is_some() && steps.is_empty() {"),
 ("fault-left-out", R, "if faults && fault.is_none() {", "if false {"),
 ("alternatives-turned", R, "                    .iter()\n                    .position(|alternative| alternative == written)", "                    .iter()\n                    .rev()\n                    .position(|alternative| alternative == written)"),
 ("state-before", R, "Some(state) => Ok(PolicyTarget::State(state)),", "Some(state) => Ok(PolicyTarget::State(state.saturating_sub(1))),"),
 ("shared-borrow-changes", R, "if changes && matches!", "if false && matches!"),
 ("shared-borrow-may-not-stay", R, "if *next != state));", "if *next != state || true));"),
 ("exclusive-borrow-may-not-change", R, "Type::Ref(crate::typed::BorrowMode::Shared, _)", "Type::Ref(_, _)"),
 ("fault-changes-unseen", R, "            .chain(fault)\n", "            .chain(None::<&PolicyTarget>)\n"),
 ("given-by-value-alone", R, "Type::Ref(_, inner) => is(inner),", "Type::Ref(_, _) => false,"),
 ("given-any-resource", R, "Type::Resource(id, _) if *id == resource)", "Type::Resource(..) if resource < usize::MAX)"),
 ("required-of-the-host", R, "        .filter(|&id| program.controls[id].body.is_some());", "        .filter(|_| true);"),
 ("required-with-a-subject", R, "        if policy.subject.is_some() {", "        if false {"),
 ("required-twice", R, "if program.controls[control].satisfies.contains(&id) {", "if false {"),
 ("exit-that-the-control-lacks", R, "if contract.iter().all(|own| own.name != *alternative) {", "if false {"),
 ("kept-of-another-type", R, "if program.policies[id].subject != Some(resource) {", "if program.policies[id].subject.is_none() {"),
 ("kept-without-a-subject", R, "if program.policies[id].subject != Some(resource) {", "if program.policies[id].subject.is_some_and(|other| other != resource) {"),
 ("kept-twice", R, "if program.resources[resource].keeps.contains(&id) {", "if false {"),
 ("kept-is-not-noted", R, "        program.resources[resource].keeps.push(id);\n", ""),
 ("print-forgets-keeps", S, "if !res.keeps.is_empty() {", "if false {"),
 ("print-forgets-pub", S, "    if policy.public {\n        out.push_str(\"pub \");\n    }\n", ""),
 ("print-forgets-the-parameter", S, "        if let Some(parameter) = &subject.parameter {\n", "        if let Some(parameter) = &subject.parameter\n            && subject.name.is_empty()\n        {\n"),
 ("print-forgets-the-exit", S, "PolicyRule::Exit(Some(alternative)) => {\n                    let _ = write!(out, \"■ {alternative} → ⊥\");", "PolicyRule::Exit(Some(_)) => {\n                    let _ = write!(out, \"■ → ⊥\");"),
 ("policy-is-a-word-everywhere", T, "matches!(self.peek(), Tok::Name(w) if w == word) && matches!(self.peek_at(1), Tok::Name(_))", "matches!(self.peek(), Tok::Name(w) if w == word)"),
 ("instances-are-not-named", C, "        self.name_instances_in_policies();\n", ""),
 ("instances-get-one-line", C, "for index in 0..state.lines.len() {", "for index in 0..state.lines.len().min(0) {"),
 ("expansion-keeps-what-is-kept", E, "                resource.keeps.clear();\n", ""),
 ("expansion-keeps-policies", E, "Declaration::Policy(_) | Declaration::Require(_) => {}", "Declaration::Require(_) => {}"),
 ("checker-says-nothing", K, "    let Some((of, policy)) = required.or(kept) else {", "    let Some((of, policy)) = required.or(kept).filter(|_| false) else {"),
 ("checker-forgets-what-is-kept", K, "required.or(kept)", "required.or(kept.filter(|_| false))"),
 ("oracle-says-nothing", O, "if program.has_policies_in_force() {", "if false {"),
 ("nothing-kept-is-in-force", Y, ".any(|resource| !resource.keeps.is_empty())", ".any(|_| false)"),
]
