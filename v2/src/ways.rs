//! A host that is told which way to go. Each time that an execution can go on
//! in several ways, it asks a [`Way`]: for the alternative with which an
//! operation completes, for the fault of one that may, for the turns, and for
//! what becomes of the resources that it is given.
//!
//! What it is given by value it closes or gives back, and it can make a new
//! resource wherever it gives one ([E-Resource]). It lends each place that the
//! contract allows. A test takes every way in turn (`tests/every_run`), and
//! the campaign of policies draws them (`fuzz/links.rs`).

use crate::host::{Answer, Completion, Host};
use crate::int::Int;
use crate::oracle::{Config, RuntimeStep, Value};
use crate::typed::{Control, Parameter, ResourceId, Type};

/// Which way to go.
pub trait Way {
    /// One of `count` ways, by its number.
    fn choose(&mut self, count: usize) -> usize;

    /// Whether the root of the run is cancelled before its next turn.
    fn cancels(&mut self) -> bool {
        self.choose(2) == 1
    }
}

/// The host of one run.
pub struct Ways<W> {
    way: W,
    /// How many resources it has made.
    resources: u64,
}

impl<W: Way> Ways<W> {
    pub fn new(way: W) -> Self {
        Self { way, resources: 0 }
    }

    fn new_one(&mut self, ty: ResourceId, name: &str) -> Value {
        self.resources += 1;
        let (name, id) = (name.to_string(), self.resources);
        Value::Resource { ty, name, id }
    }

    /// A value of a payload field. `given` are the resources that the
    /// operation was given by value and that are not in the payload yet.
    fn value(&mut self, field: &Parameter, given: &mut Vec<Value>, arguments: &[Value]) -> Value {
        match &field.ty {
            Type::Int(_) => Value::Int(Int::from_u64(0)),
            Type::Resource(ty, name) => {
                let with = self.way.choose(given.len() + 1);
                if with > 0 {
                    return given.remove(with - 1);
                }
                self.new_one(*ty, name)
            }
            Type::Vector(to) => {
                let count = self.way.choose(given.len() + 1);
                let mut elements: Vec<Value> = given.drain(..count).collect();
                if let Type::Resource(ty, name) = &**to
                    && self.way.choose(2) == 1
                {
                    elements.push(self.new_one(*ty, name));
                }
                Value::Vector(elements)
            }
            Type::Ref(mode, _) => {
                let mut places = Vec::new();
                for &origin in &field.origins {
                    let found = resources(&arguments[origin]);
                    places.extend(found.into_iter().map(|(steps, _)| (origin, steps)));
                }
                let with = self.way.choose(places.len());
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

impl<W: Way> Host for Ways<W> {
    fn call(
        &mut self,
        control: &Control,
        arguments: &[Value],
        _: &Config,
    ) -> Result<Answer, String> {
        let count = control.contract.len();
        let with = self.way.choose(count + usize::from(control.faults));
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
        self.way.choose(ready)
    }

    fn pick_waiting(&mut self, waiting: &[(&Control, &[Value])]) -> usize {
        self.way.choose(waiting.len())
    }

    fn should_cancel_root(&mut self, _: u64) -> bool {
        self.way.cancels()
    }
}
