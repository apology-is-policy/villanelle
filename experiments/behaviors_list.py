O='src/oracle/policies.rs'; M='src/oracle.rs'; C='src/check/policies.rs'; K='src/kernel/policies.rs'; W='src/check/skeletons.rs'; R='src/resolve/policies.rs'
host_s=(C,"                                waits.insert(next);\n                            }\n                            let how","                                let _ = &mut waits;\n                            }\n                            let how")
host_k=(K,"                        waits.extend(is_of_the_host.then_some(next));\n                        if enters.body","                        let _ = is_of_the_host;\n                        if enters.body")
callee_s=(C,"                    waits.extend(&summary.waits);","                    let _ = &summary.waits;")
callee_k=(K,"                        waits.extend(&summary.waits);","                        let _ = &summary.waits;")
chain_s=(C,"                    waits.extend(next);\n","")
chain_k=(K,"                        waits.insert(next);\n","")
op_s=(C,"                            waits.extend(next.filter(|_| is_of_the_host(operand)));\n","")
op_k=(K,"                                waits.extend(is_of_the_host.then_some(next));\n                                self.resume(&mut after, others, Some(with), (state, next), on)?;","                                self.resume(&mut after, others, Some(with), (state, next), on)?;")
work_s=(C,"                    waits.extend(work.waits);\n","")
work_k=(K,"                    waits.extend(&work.waits);\n","")
cont_s=(C,"                        waits.extend(end.waits);\n","")
cont_k=(K,"                        waits.extend(&end.waits);\n","")
unl_s=(C,"        let unlisted = self.machine.is_behavior.then_some(&PolicyRule::Forbidden);","        let unlisted = (self.machine.is_behavior && false).then_some(&PolicyRule::Forbidden);")
unl_k=(K,"    let is_missing = machine.is_behavior && event.is_some();","    let is_missing = false && machine.is_behavior && event.is_some();")
B=[
("members-inherit",[(O,"        watching.retain(|watch| !self.program.policies[watch.policy].is_behavior);","        watching.retain(|watch| watch.policy < usize::MAX);")]),
("unlisted-begins",[(O,"                None if policy.is_behavior => UNLISTED.to_string(),","                None if policy.is_behavior && false => UNLISTED.to_string(),")]),
("unlisted-completes",[(O,"            if policy.is_behavior {\n                return Err(UNLISTED.to_string());\n            }\n            return Ok(state);","            return Ok(state);")]),
("own-controls-are-seen",[(O,"                let is_seen = !policy.is_behavior || program.controls[id].body.is_none();","                let is_seen = true || !policy.is_behavior || program.controls[id].body.is_none();")]),
("spawn-no-step",[(M,"                self.step_policies(Watched::Spawn(*control), Completed::With(0), &[])?;\n","")]),
("cancel-no-step",[(M,"                    self.step_policies(Watched::Cancel(member), Completed::With(0), &[])?;\n","                    let _ = member;\n")]),
("empty-no-step",[(M,"                    let with = Completed::With(empty_idx);\n                    self.step_policies(Watched::Next(prod_id), with, &[])?;\n","")]),
("next-no-step",[(M,"                    let with = Completed::With(alternative);\n                    self.step_policies(Watched::Next(prod_id), with, &[])?;\n","")]),
("next-in-first-no-step",[(M,"                        self.step_policies(Watched::Next(*member), completed, &[])?;\n","                        let _ = member;\n")]),
("next-does-not-begin",[(M,"                self.begin(Watched::Next(*prod_id), &[])?;\n                self.park_current","                self.park_current")]),
("next-in-first-does-not-begin",[(M,"                FirstPart::Next { prod_id, .. } => self.begin(Watched::Next(*prod_id), &[])?,","                FirstPart::Next { .. } => {}")]),
("exits-are-free",[(R,"            no_exit_with: others.cloned().collect(),","            no_exit_with: others.take(0).cloned().collect(),")]),
("fault-is-free",[(R,"        let mut fault = faults.then_some(PolicyTarget::Forbidden);","        let mut fault = faults.then_some(PolicyTarget::State(0));")]),
("unlisted-in-search-and-kernel",[unl_s,unl_k]),
("unlisted-in-kernel",[unl_k]),
("next-unseen",[(W,"                let event = Some(PolicyEvent::Next(*member));","                let event = Some(PolicyEvent::Next(*member)).filter(|_| false);")]),
("next-operand-unseen",[(W,"            Operation::AwaitNext(_, member) => (Some(PolicyEvent::Next(member)), false),","            Operation::AwaitNext(..) => (None, false),")]),
("host-wait-both",[host_s,host_k]),("host-wait-kernel",[host_k]),("host-wait-search",[host_s]),
("callee-waits-both",[callee_s,callee_k]),("callee-waits-kernel",[callee_k]),
("chain-wait-both",[chain_s,chain_k]),("chain-wait-kernel",[chain_k]),
("operand-wait-both",[op_s,op_k]),("operand-wait-kernel",[op_k]),
("work-waits-both",[work_s,work_k]),("work-waits-kernel",[work_k]),
("contingency-waits-both",[cont_s,cont_k]),("contingency-waits-kernel",[cont_k]),
("kernel-takes-any-wait",[(K,"            if !self.is_root && !self.beginning.summary.waits.contains(&state) {","            if false && !self.is_root && !self.beginning.summary.waits.contains(&state) {")]),
("kernel-allows-turns",[(K,"    if machine.is_behavior\n        && (","    if machine.is_behavior\n        && false\n        && (")]),
("kernel-spawn-stays",[(K,"                return self.of_a_set(PolicyEvent::Spawn(member), &reach);","                let _ = member;\n                return Ok(reach);")]),
("kernel-cancel-stays",[(K,"                return self.of_a_set(PolicyEvent::Cancel(*member), &reach);","                let _ = member;\n                return Ok(reach);")]),
("silent-with-sets-both",[(C,"        Act::Cancel(member) => vec![step(PolicyEvent::Cancel(*member))],","        Act::Cancel(_) => Vec::new(),"),(K,"            Act::Cancel(member) => events.push(PolicyEvent::Cancel(*member)),","            Act::Cancel(_) => {}")]),
("own-controls-seen-by-kernel",[(K,"    let is_seen = !machine.is_behavior || enters.body.is_none();","    let is_seen = true || !machine.is_behavior || enters.body.is_none();")]),
]
