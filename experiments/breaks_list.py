TESTS = ["policy_tasks", "policy_rules", "policy_runs", "policy_certificates", "policies", "generated_policies"]
P, K, S, C, T = "src/check/policies.rs", "src/kernel/policies.rs", "src/check/skeletons.rs", "src/check.rs", "src/certificate/policies.rs"
B = [
 # what the check of a body says of its sets
 ("c-no-set-is-there", C, "sets: self.available_sets(|_| true),", "sets: self.available_sets(|_| false),"),
 ("c-only-faulting-sets", C, "sets: self.available_sets(|_| true),", "sets: self.available_sets(|producer| producer.faults),"),
 ("c-no-member-faults", C, "                faults: self.available_sets(|producer| producer.faults),", "                faults: self.available_sets(|_| false),"),
 ("c-every-member-faults", C, "                faults: self.available_sets(|producer| producer.faults),", "                faults: self.available_sets(|_| true),"),
 # skeletons
 ("w-a-site-cancelled-of-another", S, "atoms[arm.alternative] = Some(*atom);", "atoms[0] = Some(*atom); let _ = arm;"),
 ("w-an-operand-does-not-fault", S, "                self.program.controls[id].faults,\n            ),\n            _ => (None, false),", "                self.program.controls[id].faults && false,\n            ),\n            _ => (None, false),"),
 ("w-a-boundary-is-not-async", S, "around: is_async.then(|| self.around(place)),", "around: (is_async && false).then(|| self.around(place)),"),
 # who else is there
 ("s-a-spawned-thread-is-alone", P, "        if walk.others != Others::Nobody {\n            return Ok(vec![(walk.others, histories)]);\n        }\n", ""),
 ("s-availability-is-not-asked", P, 'if with != bdd::FALSE && self.happens(walk, with, "PL5")? {', "if with != bdd::FALSE {"),
 ("s-nobody-where-a-set-may-not-be", P, "            parts.push((Others::Nobody, without));", "            let _ = without;"),
 ("s-a-set-means-anyone", P, "            parts.push((Others::Spawned, with));", "            parts.push((Others::Anyone, with));"),
 ("s-roots-and-spawned-swapped", P, "            Others::Spawned => &mut self.turns.roots,\n            Others::Anyone => &mut self.turns.spawned,", "            Others::Spawned => &mut self.turns.spawned,\n            Others::Anyone => &mut self.turns.roots,"),
 ("s-a-body-that-waits-is-not-walked-again", P, "            self.pending.extend(&self.waiting);", ""),
 ("s-a-root-sees-roots", P, "            Others::Spawned => reached(state, spawned),", "            Others::Spawned => reached(state, spawned.iter().chain(roots).collect::<Vec<_>>()),"),
 ("s-a-member-does-not-see-roots", P, "Others::Anyone => reached(state, spawned.iter().chain(roots).collect::<Vec<_>>()),", "Others::Anyone => { let _ = roots; reached(state, spawned) }"),
 ("s-one-turn-of-others-only", P, "            if begins == from && reached.insert(ends) {\n                pending.push(ends);\n            }", "            if begins == from {\n                reached.insert(ends);\n            }"),
 # faults of members
 ("s-a-member-fault-among-members-only", P, "for arrives in self.after_others(walk, Others::Anyone, state) {", "for arrives in self.after_others(walk, Others::Spawned, state) {"),
 ("s-a-member-fault-in-the-state-of-the-await", P, "for arrives in self.after_others(walk, Others::Anyone, state) {", "for arrives in [state] {"),
 ("s-no-member-faults-at-supervise", P, "                if let Some(around) = around {\n                    self.member_faults(walk, around, at.now, histories)?;\n                }", ""),
 # waiting
 ("s-the-host-completes-at-once", P, "                for begins in self.after_others(walk, others, at.now) {\n                    let Some(callee)", "                for begins in [at.now] {\n                    let Some(callee)"),
 ("s-no-turns-after-the-completion", P, "                            for next in self.after_others(walk, others, next) {\n                                self.goes_on(walk, &mut after, with, At::new(next), on)?;\n                            }\n                        }\n                        continue;", "                            for next in [next] {\n                                self.goes_on(walk, &mut after, with, At::new(next), on)?;\n                            }\n                        }\n                        continue;"),
 ("s-a-completion-is-no-turn", P, "                            self.turn(others, (begins, next));\n                            for", "                            for"),
 ("s-the-turn-is-cut-at-an-exit", P, "self.goes_on(walk, &mut after, with, ends.to(next), on)?;", "self.goes_on(walk, &mut after, with, At::new(next), on)?;"),
 ("s-an-awaited-control-is-alone", P, "let summary = self.summary(walk, (callee, others), begins, way);", "let summary = self.summary(walk, (callee, Others::Nobody), begins, way);"),
 ("s-a-run-is-not-alone", P, "let summary = self.summary(walk, (callee, Others::Nobody), at.now, way);", "let summary = self.summary(walk, (callee, walk.others), at.now, way);"),
 # await first
 ("s-first-operands-begin-one-by-one", P, "                    continue 'reach;", "                    break;"),
 ("s-first-cancels-none", P, "                            next = self.completes(walk, of(operand), with, state, on)?;", "                            next = self.completes(walk, of(operand), with, state, on)?.map(|_| state);"),
 ("s-first-cancels-in-reverse", P, "for operand in operands.iter().filter(|operand| operand.event.is_some()) {", "for operand in operands.iter().rev().filter(|operand| operand.event.is_some()) {"),
 ("s-first-has-no-turn", P, "                    for (with, on, next) in ends {\n                        self.turn(others, (begins, next));", "                    for (with, on, next) in ends {"),
 ("s-first-does-not-wait-for-others", P, "                for begins in self.after_others(walk, others, at.now) {\n                    // Each way", "                for begins in [at.now] {\n                    // Each way"),
 # spawn
 ("s-no-cut-at-a-spawn", P, "            self.turn(thread, (at.since, at.now));\n", "            let _ = thread;\n"),
 ("s-the-turn-goes-on-after-a-spawn", P, "            add(self.diagram(walk), &mut after, At::new(at.now), histories);\n        }\n        Ok(after)", "            add(self.diagram(walk), &mut after, at, histories);\n        }\n        Ok(after)"),
 ("s-a-member-begins-at-the-spawn", P, "            for begins in self.after_others(walk, Others::Anyone, at.now) {\n                let ends", "            for begins in [at.now] {\n                let ends"),
 ("s-a-member-is-taken-for-a-root", P, "let summary = self.summary(walk, (member, Others::Anyone), begins, way);", "let summary = self.summary(walk, (member, Others::Spawned), begins, way);"),
 ("s-the-end-of-a-member-is-no-turn", P, "                        self.turn(Others::Anyone, (ends.since, next));", "                        let _ = (ends.since, next);"),
 ("s-the-last-turn-of-a-member-from-its-end", P, "                        self.turn(Others::Anyone, (ends.since, next));", "                        self.turn(Others::Anyone, (ends.now, next));"),
 ("s-a-silent-member-has-no-end", P, "                        all.map(|with| (with, At::new(begins))).collect()", "                        all.map(|with| (with, At::new(begins))).take(0).collect()"),
 # async boundaries
 ("s-the-work-of-a-boundary-is-alone", P, "let work = self.summary(walk, (work, others), at.now, way);", "let work = self.summary(walk, (work, Others::Nobody), at.now, way);"),
 ("s-the-turn-goes-on-over-an-async-boundary", P, "                    if around.is_some() {\n                        end\n                    } else {", "                    if around.is_some() && false {\n                        end\n                    } else {"),
 ("s-no-cut-at-supervise", P, "                self.turn(others, (at.since, at.now));\n                let (mut on", "                let (mut on"),
 # kernel
 ("k-turns-are-not-looked-up", K, "        if begins == ends || known.contains(&(begins, ends)) {", "        if begins == ends || known.contains(&(begins, ends)) || true {"),
 ("k-others-do-nothing", K, "        let mut seen = BTreeSet::from([state]);\n", "        let mut seen = BTreeSet::from([state]);\n        if others != Others::Nobody { return seen; }\n"),
 ("k-no-fault-arrives", K, "        let on = self.kernel.diagram.and(on, faults);\n", "        let on = self.kernel.diagram.and(on, faults);\n        let on = self.kernel.diagram.minus(on, on);\n"),
 ("k-the-end-of-a-member-is-not-looked-at", K, "                        self.is_turn(Others::Anyone, end.since, next)?;", "                        let _ = (end.since, next);"),
 ("k-first-without-cancelled", K, "                            (_, Some(_), None) => {\n                                return Err(\"an operand has no `cancelled`\".to_string());\n                            }\n", "                            (_, Some(_), None) => None,\n"),
 ("k-a-body-with-others-is-any-body", K, "        let summary = self.summaries.get(&(body, others, state)).copied();", "        let all = [others, Others::Nobody, Others::Spawned, Others::Anyone];\n        let summary = all.iter().find_map(|others| self.summaries.get(&(body, *others, state)).copied());"),
 ("t-sets-and-faults-swapped", T, '    format!("n{} n{}", around.sets, around.faults)', '    format!("n{} n{}", around.faults, around.sets)'),
]
