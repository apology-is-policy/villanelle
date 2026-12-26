import pathlib
def sub(p,a,b):
    t=pathlib.Path(p).read_text(); assert t.count(a)==1,p; pathlib.Path(p).write_text(t.replace(a,b))
sub('src/check/policies.rs','''                fault.expect("the line of an operation that faults")
''','''                match fault.expect("the line of an operation that faults") {
                    PolicyTarget::Forbidden => PolicyTarget::State(state),
                    other => other,
                }
''')
sub('src/kernel/policies.rs','None) => fault.ok_or("a fault leads nowhere")?,','''None) => match fault.ok_or("a fault leads nowhere")? {
            PolicyTarget::Forbidden => PolicyTarget::State(state),
            other => other,
        },''')
