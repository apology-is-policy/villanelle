C='src/check/policies.rs'; K='src/kernel/policies.rs'; Q='src/kernel/resources.rs'
s=(C,"        gone.retain(|atom| inside.contains(atom) || !named.contains(atom));","        gone.retain(|atom| inside.contains(atom) || (false && !named.contains(atom)));")
k=(K,"        if names.is_subset(named) {","        if true || names.is_subset(named) {")
B=[
("search-keeps-the-loops-own",[s]),("kernel-takes-the-loops-own",[k]),("both-keep-the-loops-own",[s,k]),
("search-knows-nothing-of-the-loop",[(C,"            for &formula in &told.formulas {\n                can_be = diagram.and(can_be, formula);","            for &formula in &told.formulas {\n                can_be = diagram.and(can_be, bdd::TRUE);")]),
("others-of-a-decision-lost",[(C,"            pending.extend(&told.others);\n","")]),
("no-proof-is-asked",[(C,"        Ok(match self.happens(at, gone, \"PL3\")? {\n            true => all,","        Ok(match self.happens(at, gone, \"PL3\")? && false {\n            true => all,")]),
("kernel-takes-no-proof",[(K,"                    if !self.is_excluded(others) {","                    if others != bdd::FALSE {")]),
("kernel-takes-no-proof-of-a-resource",[(Q,"                    if goes && !self.kernel.is_excluded(others) {","                    if goes && others != bdd::FALSE {")]),
("kernel-asks-nothing-at-a-round",[(K,"                    if !self.is_excluded(others) {","                    if false && !self.is_excluded(others) {")]),
("kernel-asks-nothing-at-a-round-of-a-resource",[(Q,"                    if goes && !self.kernel.is_excluded(others) {","                    if false && goes && !self.kernel.is_excluded(others) {")]),
("names-before-lost",[(K,"        let mut named = self.named.clone();\n","        let mut named = BTreeSet::new();\n")]),
("names-before-lost-of-a-resource",[(Q,"        let mut named = self.named.clone();\n","        let mut named = BTreeSet::new();\n")]),
("names-within-lost",[(K,"        self.names_within(block, &mut named)?;\n","")]),
("names-of-inner-blocks-lost",[(K,"        for block in within {\n            self.names_within(block, named)?;\n        }\n","        let _ = within;\n")]),
("skipped-statements-name-nothing",[(K,"            self.names_in(step, &mut named)?;\n            self.named = named;\n","            if after.is_some() {\n                self.names_in(step, &mut named)?;\n            }\n            self.named = named;\n")]),
("skipped-statements-name-nothing-of-a-resource",[(Q,"            self.names_in(step, &mut named)?;\n            self.named = named;\n","            if after.is_some() {\n                self.names_in(step, &mut named)?;\n            }\n            self.named = named;\n")]),
("names-of-the-sets-lost",[(K,"        for formula in sets.into_iter().flatten().chain([step.guard]) {","        for formula in sets.into_iter().flatten().take(0).chain([step.guard]) {")]),
("a-resource-names-the-loops-own",[s,(Q,"        self.kernel.is_known_before(head.values(), &named)?;\n","        let _ = &named;\n")]),
]
