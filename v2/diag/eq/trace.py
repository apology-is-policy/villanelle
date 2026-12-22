# trace.py CHECKOUT : with VN2_CHOICE set, a compiler says which failed premises join the diagram because they leave a choice
import sys
p = sys.argv[1] + "/v2/src/facts/search.rs"; s = open(p).read()
end = "        self.join(choices)\n"; assert s.count(end) == 1
s = s.replace(end, '''        if std::env::var_os("VN2_CHOICE").is_some() {
            for &at in &choices {
                eprintln!("CHOICE {}", self.solver.kind(at));
            }
        }
''' + end)
start = "impl Solver {\n"; assert start in s
s = s.replace(start, start + '''    fn kind(&self, at: usize) -> String {
        let kind = |id: &TermId| {
            let text = format!("{:?}", self.terms[*id]);
            text.split([' ', '(', '{']).next().unwrap_or_default().to_string()
        };
        match self.part(at) {
            Part::Instance(Instance::Term(id)) => format!("term {}", kind(&id)),
            Part::Instance(Instance::Pair(a, b)) => format!("pair {} {}", kind(&a), kind(&b)),
            Part::Instance(Instance::Frame { .. }) => "frame".to_string(),
            Part::Instance(Instance::Extension { .. }) => "extension".to_string(),
            _ => "fact".to_string(),
        }
    }

''', 1)
open(p, "w").write(s)
