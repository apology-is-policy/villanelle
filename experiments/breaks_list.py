TESTS = ["policy_tasks", "policy_rules", "policy_runs", "policy_certificates", "policies", "generated_policies"]
P, K, S = "src/check/policies.rs", "src/kernel/policies.rs", "src/check/skeletons.rs"
B = [
 # those of checkpoint 2 that nothing noticed
 ("w-a-site-cancelled-of-another", S, "atoms[arm.alternative] = Some(*atom);", "atoms[0] = Some(*atom); let _ = arm;"),
 ("s-a-run-is-not-alone", P, "let summary = self.summary(walk, (callee, Others::Nobody), at.now, way);", "let summary = self.summary(walk, (callee, walk.others), at.now, way);"),
 ("s-first-does-not-wait-for-others", P, "                for begins in self.after_others(walk, others, at.now) {\n                    // Each way", "                for begins in [at.now] {\n                    // Each way"),
 ("s-no-member-faults-at-supervise", P, "                if let Some(around) = around {\n                    self.member_faults(walk, around, at.now, histories)?;\n                }", ""),
 ("s-first-has-no-turn", P, "                    for (with, on, next, how) in ends {\n                        self.turn(walk, others, (begins, next), how);", "                    for (with, on, next, how) in ends {\n                        let _ = how;"),
 # the turns that a refusal names
 ("l-names-no-turn", P, 'if refused.error.clause != "PL6" || found.is_empty() {', 'if refused.error.clause != "PL6" || !found.is_empty() || found.is_empty() {'),
 ("l-alone-is-not-tried", P, "if let Some(alone) = again(&found) {", "if let Some(alone) = again(&found).filter(|_| false) {"),
 ("l-every-turn-stays", P, "                Some(less) => refused = less,", "                Some(less) => {\n                    let _ = less;\n                    without.remove(&turn);\n                }"),
 ("l-a-needed-turn-is-left-out", P, "                None => {\n                    without.remove(&turn);\n                }", "                None => {}"),
 ("l-turns-are-never-left-out", P, "        if self.without.contains(&turn) {\n            return;\n        }\n", ""),
 ("l-begins-and-ends-swapped", P, "[turn.begins, turn.ends]", "[turn.ends, turn.begins]"),
 ("l-cancelled-is-a-wait", P, "(Some(0), on, next, How::Cancelled)", '(Some(0), on, next, How::Before("waits"))'),
 ("l-another-line", P, "let (body, line) = (walk.body, walk.line);", "let (body, line) = (walk.body, walk.line + 1);"),
 ("l-roots-are-members", P, "        let of_member = others == Others::Anyone;", "        let of_member = others != Others::Nobody;"),
 # what the kernel takes for impossible
 ("k-the-very-formula", K, ".any(|goal| diagram.minus(histories, *goal) == bdd::FALSE)", ".any(|goal| {\n                    let _ = &diagram;\n                    histories == *goal\n                })"),
 ("k-the-other-way-round", K, ".any(|goal| diagram.minus(histories, *goal) == bdd::FALSE)", ".any(|goal| diagram.minus(*goal, histories) == bdd::FALSE)"),
 ("k-an-overlap-is-enough", K, ".any(|goal| diagram.minus(histories, *goal) == bdd::FALSE)", ".any(|goal| diagram.and(histories, *goal) != bdd::FALSE)"),
 ("k-a-silent-boundary-keeps-all", K, "            if self.is_excluded(histories) {\n                continue;\n            }\n            if is_silent {", "            if !is_silent && self.is_excluded(histories) {\n                continue;\n            }\n            if is_silent {"),
 ("k-a-silent-boundary-has-no-fault", K, "                if faults {\n                    self.fault(at, histories)?;\n                }\n                continue;", "                let _ = faults;\n                continue;"),
]
