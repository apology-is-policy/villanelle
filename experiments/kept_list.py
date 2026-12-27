C='src/check/resources.rs'; K='src/kernel/resources.rs'
own_s=(C,"                    for &(at, state) in &own.kept {","                    for &(at, state) in own.kept.iter().take(0) {")
own_k=(K,"            let own = own.iter().flat_map(|own| &own.kept);","            let own = own.iter().take(0).flat_map(|own| &own.kept);")
same_s=(C,"                    for &(at, state) in &summary.kept {","                    for &(at, state) in summary.kept.iter().filter(|(at, _)| *at == slot) {")
same_k=(K,"work.kept.iter().filter(|(at, _)| at == here)","work.kept.iter().filter(|(at, _)| at == here && *at == slot)")
B=[
("own-forgotten-by-both",[own_s,own_k]),
("own-forgotten-by-the-kernel",[own_k]),
("own-forgotten-by-the-search",[own_s]),
("other-parameter-forgotten-by-both",[same_s,same_k]),
("other-parameter-forgotten-by-the-kernel",[same_k]),
("wrong-parameter-in-both",[(C,"                summary.kept.insert((slot, held.state));","                summary.kept.insert((slot * 0, held.state));"),(K,"summary.kept.contains(&(slot, state))","summary.kept.contains(&(slot * 0, state))")]),
("moves-into-the-parameter-of-a-control",[(K,"        let is_of_parameter = self.flow.kind == Kind::Control\n","        let is_of_parameter = false && self.flow.kind == Kind::Control\n")]),
("nothing-moves-into-a-boundarys-parameter",[(K,"        let is_of_parameter = self.flow.kind == Kind::Control\n","        let is_of_parameter = self.flow.kind != Kind::Contingency\n")]),
("nothing-moves-into-a-contingencys-parameter",[(K,"        let is_of_parameter = self.flow.kind == Kind::Control\n","        let is_of_parameter = self.flow.kind != Kind::Work\n")]),
]
