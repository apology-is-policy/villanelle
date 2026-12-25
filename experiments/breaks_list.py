TESTS = ["conformance", "documents", "policy_rules", "policy_stress", "generated_policies"]
B = [
 ('t-top-is-always-the-selector', 'src/text.rs', 'if is_word && self.peek_at(1) != &Tok::Dot {', 'if is_word {'),
 ('t-top-is-no-selector', 'src/text.rs', 'if is_word && self.peek_at(1) != &Tok::Dot {', 'if is_word && self.peek_at(1) != &Tok::Dot && false {'),
 ('t-retains-is-reserved', 'src/text.rs', '        "supervise" => Tok::Supervise,', '        "retains" => Tok::Mod,\n        "supervise" => Tok::Supervise,'),
 ('c-no-condition-at-a-capture', 'src/check.rs', '        self.captured_facts(&captured);\n', ''),
 ('c-old-and-new-are-one', 'src/check.rs', '            parameters: info.post_args.clone(),\n            old_parameters: info.old_args.clone(),\n            fields: Vec::new(),', '            parameters: info.old_args.clone(),\n            old_parameters: info.old_args.clone(),\n            fields: Vec::new(),'),
 ('c-new-stands-for-old', 'src/check.rs', '            parameters: info.post_args.clone(),\n            old_parameters: info.old_args.clone(),\n            fields: Vec::new(),', '            parameters: info.post_args.clone(),\n            old_parameters: info.post_args.clone(),\n            fields: Vec::new(),'),
 ('c-a-part-with-a-payload-is-read', 'src/check.rs', 'matches!(part, Expr::Var(VarRef::Field(_), _))\n                }) {\n                    let fact', 'matches!(part, Expr::Var(VarRef::Field(_), _)) && false\n                }) {\n                    let fact'),
 ('c-a-conjunction-is-one-part', 'src/check.rs', '                    parts.extend([&**right, &**left]);', '                    let _ = (left, right);'),
 ('c-one-half-of-a-conjunction', 'src/check.rs', '                    parts.extend([&**right, &**left]);', '                    let _ = right;\n                    parts.push(&**left);'),
 ('c-the-condition-holds-always', 'src/check.rs', '                    self.solver.add_fact(atom, fact);\n                }\n            }\n        }\n    }\n', '                    let _ = atom;\n                    self.solver.add_fact(bdd::TRUE, fact);\n                }\n            }\n        }\n    }\n'),
 ('c-the-atoms-in-another-order', 'src/check.rs', 'contract.iter().zip(&info.atoms)', 'contract.iter().zip(info.atoms.iter().rev())'),
 ('h-the-host-never-faults', 'src/host.rs', 'if self.faults && control.faults && rng.chance(1, 4) {', 'if self.faults && control.faults && rng.chance(0, 4) {'),
 ('h-the-host-faults-anywhere', 'src/host.rs', 'if self.faults && control.faults && rng.chance(1, 4) {', 'if self.faults && rng.chance(1, 4) {'),
 ('p-a-host-that-completes', 'src/fuzz/policies.rs', 'Arithmetic(host_of(program, self.host, slice).faulting())', 'Arithmetic(host_of(program, self.host, slice))'),
 ('p-faults-are-not-counted', 'src/fuzz/policies.rs', 'counts.host_faults += u64::from(trace.any(faults));', 'counts.host_faults += u64::from(trace.any(faults) && false);'),
]
