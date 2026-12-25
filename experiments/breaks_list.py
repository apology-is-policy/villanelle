TESTS = ['policy_rules', 'policy_runs', 'policies']
B = [
 ('an-arm-is-its-position', 'src/check/policies.rs', 'atoms[arm.alternative] = atom;', 'atoms[position] = atom;'),
 ('emit-is-silent', 'src/check/policies.rs', 'named.emits && self.events.contains(&PolicyEvent::Emit)\n', 'named.emits && false\n'),
 ('a-boundary-is-silent', 'src/check/policies.rs', '|| named.boundaries.iter().any(|id| self.boundaries[*id])', '|| named.boundaries.iter().any(|id| self.boundaries[*id] && false)'),
 ('a-loop-has-one-round', 'src/check/policies.rs', 'add(self.diagram(walk), &mut next, state, histories);\n                }\n                if next == head', 'let _ = (state, histories);\n                }\n                if next == head'),
 ('the-atoms-go-round', 'src/check/policies.rs', 'let around = diagram.exists(histories, &inside);', 'let around = { let _ = &inside; histories };'),
 ('all-goes-round', 'src/check/policies.rs', 'let around = diagram.exists(histories, &inside);', 'let around = { let _ = (&inside, histories); bdd::TRUE };'),
 ('a-refused-body-stays', 'src/check.rs', '                    certificates.drop_body();\n', ''),
 ('nothing-is-asked', 'src/check/policies.rs', 'if !walk.asks || self.judge.possible.get(&question) == Some(&false) {', 'if walk.asks || !walk.asks || self.judge.possible.get(&question) == Some(&false) {'),
 ('nothing-leaves', 'src/check/policies.rs', 'innermost.push(reach.clone());', 'let _ = innermost;'),
 ('one-state-leaves', 'src/check/policies.rs', 'for (state, histories) in leaves.into_iter().flatten() {', 'for (state, histories) in leaves.into_iter().flatten().take(1) {'),
 ('one-leave-is-seen', 'src/check/policies.rs', 'for (state, histories) in leaves.into_iter().flatten() {', 'for (state, histories) in leaves.into_iter().take(1).flatten() {'),
 ('a-boundary-has-no-end', 'src/check/policies.rs', 'return Ok(After::States(end));', 'let _ = end; return Ok(After::States(States::new()));'),
 ('a-boundary-ends-as-it-began', 'src/check/policies.rs', 'return Ok(After::States(end));', 'return Ok(After::States(if end.is_empty() { end } else { reach.clone() }));'),
]
