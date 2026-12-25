TESTS = ["policy_rules", "policy_certificates"]
B = [
 ('skeletons-are-all-kept', 'src/check/policies.rs', 'skeletons.bodies.retain(|body, _| named.contains(body));', 'let _ = named;'),
 ('s-a-spawn-names-nothing', 'src/check/skeletons.rs', 'Act::Task(vec![self.control(*control)])', '{ let _ = control; Act::Task(Vec::new()) }'),
 ('s-an-await-names-nothing', 'src/check/skeletons.rs', '| Operation::AwaitTake { .. } => return Act::Task(vec![self.named(operation)]),', '| Operation::AwaitTake { .. } => return Act::Task(Vec::new()),'),
 ('s-await-first-names-nothing', 'src/check/skeletons.rs', 'Act::Task(operands.map(|one| self.named(&one.op_kind)).collect())', 'Act::Task(operands.map(|one| self.named(&one.op_kind)).take(0).collect())'),
 ('s-an-async-boundary-names-nothing', 'src/check/skeletons.rs', 'return Some(Act::Task(vec![enters(work), enters(work + 1)]));', 'return Some(Act::Task(vec![enters(work), enters(work + 1)][..0].to_vec()));'),
 ('k-what-is-false-is-not-excluded', 'src/kernel/policies.rs', 'histories == bdd::FALSE || self.kernel.refuted.contains(&histories)', 'self.kernel.refuted.contains(&histories)'),
 ('k-a-goal-is-known-before-its-proof', 'src/kernel.rs', '        let mut total = goal;\n', '        let mut total = goal;\n        self.refuted.insert(goal);\n'),
 ('k-depth-is-a-count', 'src/kernel/policies.rs', '        self.depth -= 1;\n', ''),
 ('k-a-call-does-not-fault', 'src/kernel/policies.rs', 'ends.extend(summary.faults.iter().map(|&end| (None, end)));', ''),
 ('k-a-line-is-of-the-beginning', 'src/kernel/policies.rs', 'let target = match (self.rule(enters, end)?, with) {', 'let target = match (self.rule(enters, state)?, with) {'),
 ('k-a-silent-boundary-does-not-fault', 'src/kernel/policies.rs', '            if faults {\n', '            if faults && false {\n'),
 ('k-a-contingency-does-not-go-on', 'src/kernel/policies.rs', 'on.extend(&end.on);', ''),
 ('k-a-contingency-does-not-fault', 'src/kernel/policies.rs', 'for &state in &end.faults {', 'for &state in end.faults.iter().take(0) {'),
 ('k-the-first-node-alone', 'src/kernel/policies.rs', 'open.extend([node.low, node.high]);', ''),
 ('t-the-memory-has-no-policies', 'src/check.rs', '        validate_policies(&self.policies, &tables, &mut kernels)\n', '        let _ = (&tables, &mut kernels);\n        Ok(())\n'),
 ('what-tasks-enter-is-not-in-the-table', 'src/check/policies.rs', 'Act::Task(named) => named.iter().filter_map(|enters| enters.body).collect(),', 'Act::Task(named) => named.iter().filter_map(|enters| enters.body).take(0).collect(),'),
]
