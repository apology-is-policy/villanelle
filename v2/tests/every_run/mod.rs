//! Runs a program in the oracle in every way: every answer of the host, every
//! order of the turns and of the completions, and a cancellation at every
//! turn. A host that is given a resource by value closes it or gives it back,
//! and can make a new one wherever it gives one.

use std::collections::BTreeSet;
use villanelle_v2::host::{Answer, Completion, Host};
use villanelle_v2::int::Int;
use villanelle_v2::oracle::{self, Config, End, RuntimeStep, Value};
use villanelle_v2::typed::{Control, Parameter, Program, Type};

/// A host that makes the choices it is given, and after them the first of
/// each. It writes down how many there were at each.
#[derive(Default)]
struct Chosen {
    choices: Vec<(usize, usize)>,
    made: usize,
    /// The resources that the host has made in this run.
    resources: u64,
}

/// A run makes no more choices than this in another way than the first.
const CHOICES: usize = 14;

impl Chosen {
    fn choose(&mut self, count: usize) -> usize {
        if count == 1 {
            return 0;
        }
        let at = self.made;
        self.made += 1;
        match self.choices.get(at) {
            Some((chosen, _)) => *chosen,
            None if at < CHOICES => {
                self.choices.push((0, count));
                0
            }
            None => 0,
        }
    }

    /// Goes on to the choices of the next run, if there is one.
    fn next(&mut self) -> bool {
        self.made = 0;
        self.resources = 0;
        while let Some((chosen, count)) = self.choices.pop() {
            if chosen + 1 < count {
                self.choices.push((chosen + 1, count));
                return true;
            }
        }
        false
    }

    /// A value of a payload field. `given` are the resources that the
    /// operation was given by value and that are not in the payload yet.
    fn value(&mut self, field: &Parameter, given: &mut Vec<Value>, arguments: &[Value]) -> Value {
        match &field.ty {
            Type::Int(_) => Value::Int(Int::from_u64(0)),
            Type::Resource(ty, name) => {
                let with = self.choose(given.len() + 1);
                if with > 0 {
                    return given.remove(with - 1);
                }
                self.resources += 1;
                Value::Resource {
                    ty: *ty,
                    name: name.clone(),
                    id: self.resources,
                }
            }
            Type::Vector(_) => {
                let count = self.choose(given.len() + 1);
                Value::Vector(given.drain(..count).collect())
            }
            Type::Ref(mode, _) => {
                let mut places = Vec::new();
                for &origin in &field.origins {
                    let found = resources(&arguments[origin]);
                    places.extend(found.into_iter().map(|(steps, _)| (origin, steps)));
                }
                let with = self.choose(places.len());
                let (origin, steps) = places.swap_remove(with);
                Value::within(*mode, origin, steps)
            }
            other => panic!("a payload of the type {other}"),
        }
    }
}

/// The resources in a value, each with the way to it.
fn resources(value: &Value) -> Vec<(Vec<RuntimeStep>, Value)> {
    let parts: Vec<(RuntimeStep, &Value)> = match value {
        Value::Resource { .. } => return vec![(Vec::new(), value.clone())],
        Value::Struct { fields, .. } => {
            let fields = fields.iter().enumerate();
            fields
                .map(|(at, part)| (RuntimeStep::Field(at), part))
                .collect()
        }
        Value::Vector(elements) => {
            let elements = elements.iter().enumerate();
            elements
                .map(|(at, part)| (RuntimeStep::Index(at), part))
                .collect()
        }
        _ => return Vec::new(),
    };
    let mut out = Vec::new();
    for (step, part) in parts {
        for (mut steps, value) in resources(part) {
            steps.insert(0, step.clone());
            out.push((steps, value));
        }
    }
    out
}

impl Host for Chosen {
    fn call(
        &mut self,
        control: &Control,
        arguments: &[Value],
        _: &Config,
    ) -> Result<Answer, String> {
        let count = control.contract.len();
        let with = self.choose(count + usize::from(control.faults));
        let Some(with) = control.contract.get(with) else {
            return Ok(Answer {
                completion: Completion::Fault("m".to_string()),
                writes: Vec::new(),
            });
        };
        let by_value = control.parameters.iter().zip(arguments);
        let by_value = by_value.filter(|(parameter, _)| !matches!(parameter.ty, Type::Ref(..)));
        let mut given: Vec<Value> = by_value
            .flat_map(|(_, argument)| resources(argument))
            .map(|(_, resource)| resource)
            .collect();
        let fields = with.fields.iter();
        let payload = fields.map(|field| self.value(field, &mut given, arguments));
        let payload = payload.collect();
        Ok(Answer::returned(with.name.clone(), payload))
    }

    fn pick_turn(&mut self, ready: usize) -> usize {
        self.choose(ready)
    }

    fn pick_waiting(&mut self, waiting: &[(&Control, &[Value])]) -> usize {
        self.choose(waiting.len())
    }

    fn should_cancel_root(&mut self, _: u64) -> bool {
        self.choose(2) == 1
    }
}

/// What the oracle says of each run of `f` that is stuck, and that some run
/// is not. `code` is what a message shows of the program.
#[track_caller]
pub fn stuck(program: &Program, code: &str) -> BTreeSet<String> {
    let config = Config {
        fuel: 2_000,
        ..Config::default()
    };
    let mut host = Chosen::default();
    let (mut said, mut ended, mut runs) = (BTreeSet::new(), 0, 0);
    loop {
        match oracle::run(program, "f", Vec::new(), &mut host, &config).end {
            End::Stuck(stuck) => {
                assert_eq!(stuck.state, 11, "{}\n{code}", stuck.detail);
                said.insert(stuck.detail);
            }
            End::Done { .. } | End::Faulted(_) | End::Terminated(_) => ended += 1,
            End::OutOfFuel => {}
            other => panic!("{other}\n{code}"),
        }
        runs += 1;
        assert!(runs < 40_000, "more runs than a test has time for\n{code}");
        if !host.next() {
            break;
        }
    }
    assert!(ended > 0 || !said.is_empty(), "no run ends\n{code}");
    said
}
