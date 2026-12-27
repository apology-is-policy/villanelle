//! The closed program of a program with callable parameters (section 4.3 of
//! the core, the author's choice of 9 December 2026).
//!
//! A control that takes a callable parameter ([W14]) runs as the closed
//! instances that its operands give: a decision or a capture on `f` whose
//! operands for its callable parameters are `c̄` invokes the instance
//! `f{c̄}`, which calls them directly. No closure is a value.
//!
//! The closed program keeps every control, function and name of the
//! program at its index, so that what refers to one still does, and appends
//! what it makes:
//!
//! - for each lambda ([W15]), already a function of the program whose
//!   parameters after the lambda's own stand for the names it captures, a
//!   view struct of those captures, and one empty view struct for a named
//!   function or control;
//! - an instance `f{c̄}` for each control `f` with callable parameters and
//!   each list `c̄` of what they are given that a run can reach. In it each
//!   callable parameter keeps its place and has the type of the view for
//!   its operand; `x(ē)` calls the function given, with the fields of the
//!   view after `ē` for a lambda; a decision on a parameter of control type
//!   is one on the control given, at the same site; a parameter passed on
//!   passes its view on. At the call the operand becomes the view: a
//!   lambda the constructor of its captures, which lends them as
//!   [E-Operands] says, and a named function or control the empty view.
//!
//! A control with callable parameters is left with its parameters and a
//! body that is `⊥`: nothing invokes it in the closed program, and compiled
//! code emits none ([`Control::takes_callable`]).

use crate::typed::{
    Body, BodyId, Callee, Command, Control, ControlBody, ControlId, Expr, FunctionId, Kind,
    Operation, Parameter, Place, PlaceStep, PolicyEvent, PolicyLine, Program, Selector, Statement,
    StructDef, StructId, Type, VarRef,
};
use std::borrow::Cow;
use std::collections::HashMap;

/// What a callable parameter of an instance stands for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Given {
    Function(FunctionId),
    Lambda(FunctionId),
    Control(ControlId),
}

/// The program in which every control with callable parameters is replaced
/// by its closed instances (section 4.3 of the core); the program itself
/// where none has one.
pub fn closed(program: &Program) -> Cow<'_, Program> {
    closed_with_templates(program).0
}

/// [`closed`], and for each control of the closed program the control of
/// `program` that it is, or that it is an instance of. The two have the same
/// sites and the same statements in the same places.
pub(crate) fn closed_with_templates(program: &Program) -> (Cow<'_, Program>, Vec<ControlId>) {
    let mut templates: Vec<ControlId> = (0..program.controls.len()).collect();
    if !program.controls.iter().any(Control::takes_callable) {
        return (Cow::Borrowed(program), templates);
    }
    let mut closer = Closer::new(program);
    closer.close();
    templates.resize(closer.out.controls.len(), 0);
    for ((template, _), instance) in closer.instances {
        templates[instance] = template;
    }
    (Cow::Owned(closer.out), templates)
}

/// What the callable parameters of the instance being written stand for.
struct Own {
    /// For each parameter of the control, the index of what it is given in
    /// `key`, where it is callable.
    slots: Vec<Option<usize>>,
    key: Vec<Given>,
}

impl Own {
    fn given(&self, parameter: usize) -> Given {
        let slot = self.slots[parameter].expect("a callable parameter");
        self.key[slot]
    }
}

struct Closer<'p> {
    program: &'p Program,
    out: Program,
    /// The view of the captures of each lambda, by its function.
    environments: HashMap<FunctionId, StructId>,
    /// The empty view, for a named function or control.
    empty: StructId,
    instances: HashMap<(ControlId, Vec<Given>), ControlId>,
    /// Instances made and not yet written: the instance, its control and
    /// what its callable parameters stand for.
    pending: Vec<(ControlId, ControlId, Vec<Given>)>,
}

fn view(name: String, fields: Vec<Parameter>) -> StructDef {
    StructDef {
        name,
        public: false,
        is_copy: false,
        is_view: true,
        // Every field is a shared borrow ([W15]).
        kind: Kind::Copy,
        fault_releasable: true,
        holds_obligation: false,
        clonable: false,
        comparable: false,
        fields,
    }
}

impl<'p> Closer<'p> {
    fn new(program: &'p Program) -> Self {
        let mut out = program.clone();
        let mut environments = HashMap::new();
        for (id, function) in program.functions.iter().enumerate() {
            if let Some(own) = function.lambda {
                environments.insert(id, out.structs.len());
                out.structs.push(view(
                    format!("captures⟨{}⟩", function.name),
                    function.parameters[own..].to_vec(),
                ));
            }
        }
        let empty = out.structs.len();
        out.structs.push(view("captures⟨⟩".to_string(), Vec::new()));
        Closer {
            program,
            out,
            environments,
            empty,
            instances: HashMap::new(),
            pending: Vec::new(),
        }
    }

    fn close(&mut self) {
        let program = self.program;
        for (id, control) in program.controls.iter().enumerate() {
            let Some(body) = &control.body else {
                continue;
            };
            if control.takes_callable() {
                self.out.controls[id].body = Some(emptied(control, body));
            } else {
                let mut body = body.clone();
                self.body(&mut body, None);
                self.out.controls[id].body = Some(body);
            }
        }
        while let Some((instance, template, key)) = self.pending.pop() {
            self.write_instance(instance, template, key);
        }
        self.name_instances_in_policies();
    }

    /// A line of a policy for a control with callable parameters is one for
    /// each of its instances ([W19]).
    fn name_instances_in_policies(&mut self) {
        let mut instances: Vec<(ControlId, ControlId)> = self
            .instances
            .iter()
            .map(|((template, _), instance)| (*template, *instance))
            .collect();
        instances.sort_unstable();
        for state in self
            .out
            .policies
            .iter_mut()
            .flat_map(|policy| &mut policy.states)
        {
            for index in 0..state.lines.len() {
                let line = state.lines[index].clone();
                for &(template, instance) in &instances {
                    let event = match line.event {
                        PolicyEvent::Control(id) if id == template => {
                            PolicyEvent::Control(instance)
                        }
                        PolicyEvent::Given(id, parameter) if id == template => {
                            PolicyEvent::Given(instance, parameter)
                        }
                        PolicyEvent::Spawn(id) if id == template => PolicyEvent::Spawn(instance),
                        PolicyEvent::Cancel(id) if id == template => PolicyEvent::Cancel(instance),
                        PolicyEvent::Next(id) if id == template => PolicyEvent::Next(instance),
                        _ => continue,
                    };
                    state.lines.push(PolicyLine {
                        event,
                        ..line.clone()
                    });
                }
            }
        }
    }

    /// The type of the view that stands for `given`.
    fn view_type(&self, given: Given) -> Type {
        let id = match given {
            Given::Lambda(function) => self.environments[&function],
            Given::Function(_) | Given::Control(_) => self.empty,
        };
        Type::Struct(id, self.out.structs[id].name.clone())
    }

    fn given_name(&self, given: Given) -> &str {
        match given {
            Given::Function(id) | Given::Lambda(id) => &self.program.functions[id].name,
            Given::Control(id) => &self.program.controls[id].name,
        }
    }

    /// The instance of `template` whose callable parameters stand for
    /// `key`, made if it is new.
    fn instance(&mut self, template: ControlId, key: Vec<Given>) -> ControlId {
        if let Some(&id) = self.instances.get(&(template, key.clone())) {
            return id;
        }
        let id = self.out.controls.len();
        let program = self.program;
        let source = &program.controls[template];
        let names: Vec<&str> = key.iter().map(|given| self.given_name(*given)).collect();
        let mut instance = source.clone();
        instance.name = format!("{}{{{}}}", source.name, names.join(", "));
        instance.body = None;
        self.out.controls.push(instance);
        self.instances.insert((template, key.clone()), id);
        self.pending.push((id, template, key));
        id
    }

    fn write_instance(&mut self, instance: ControlId, template: ControlId, key: Vec<Given>) {
        let program = self.program;
        let source = &program.controls[template];
        let mut slots = Vec::with_capacity(source.parameters.len());
        let mut next = 0;
        for parameter in &source.parameters {
            if matches!(parameter.ty, Type::Callable(_)) {
                slots.push(Some(next));
                next += 1;
            } else {
                slots.push(None);
            }
        }
        let own = Own { slots, key };
        let mut control = source.clone();
        control.name = self.out.controls[instance].name.clone();
        for (index, parameter) in control.parameters.iter_mut().enumerate() {
            if own.slots[index].is_some() {
                parameter.ty = self.view_type(own.given(index));
            }
        }
        if let Some(precondition) = &mut control.precondition {
            self.expr(precondition, Some(&own));
        }
        for alternative in &mut control.contract {
            if let Some(condition) = &mut alternative.condition {
                self.expr(condition, Some(&own));
            }
        }
        if let Some(body) = &mut control.body {
            // The parameters are the first names of the body.
            for (index, var) in body.vars.iter_mut().enumerate().take(own.slots.len()) {
                if own.slots[index].is_some() {
                    var.ty = self.view_type(own.given(index));
                }
            }
            self.body(body, Some(&own));
        }
        self.out.controls[instance] = control;
    }

    fn body(&mut self, body: &mut ControlBody, own: Option<&Own>) {
        for part in &mut body.bodies {
            if let Some(head) = &mut part.head
                && let Some(invariant) = &mut head.invariant
            {
                self.expr(invariant, own);
            }
            for statement in &mut part.statements {
                self.command(&mut statement.command, own);
            }
        }
    }

    fn command(&mut self, command: &mut Command, own: Option<&Own>) {
        match command {
            Command::Bind { value, .. }
            | Command::Unpack { value, .. }
            | Command::Assign { value, .. }
            | Command::Oblige(value)
            | Command::Test {
                condition: value, ..
            }
            | Command::Fault { message: value, .. } => self.expr(value, own),
            Command::AssignPlace { target, value } => {
                self.place(target, own);
                self.expr(value, own);
            }
            Command::Capture {
                operation,
                arguments,
                ..
            } => {
                self.operation(operation, arguments, own);
            }
            Command::Decide {
                operation,
                op_kind,
                arguments,
                ..
            } => {
                if let Some(control) = self.operation(op_kind, arguments, own) {
                    *operation = control;
                }
            }
            // The operations of `await first` are of the host, `take` and
            // `next` ([W18]), none of which is closed; their operands are
            // written as those of any other operation.
            Command::First { operands, .. } => {
                for operand in operands {
                    self.operation(&mut operand.op_kind, &mut operand.arguments, own);
                }
            }
            Command::Loop {
                initial: values, ..
            }
            | Command::Supervise {
                arguments: values, ..
            }
            | Command::Spawn {
                arguments: values, ..
            }
            | Command::Again {
                arguments: values, ..
            }
            | Command::Leave {
                payload: values, ..
            }
            | Command::Exit {
                payload: values, ..
            } => {
                for value in values {
                    self.expr(value, own);
                }
            }
            Command::Boundary { .. }
            | Command::Cancel { .. }
            | Command::Impossible
            | Command::Terminate(_)
            | Command::Escalate
            | Command::Recover { .. } => {}
        }
    }

    /// Writes the operands of an operation, and names the instance or the
    /// control that it invokes in the closed program; returns the control
    /// where it changed.
    fn operation(
        &mut self,
        operation: &mut Operation,
        arguments: &mut [Expr],
        own: Option<&Own>,
    ) -> Option<ControlId> {
        for argument in arguments.iter_mut() {
            self.expr(argument, own);
        }
        match operation {
            Operation::Parameter { var, .. } => {
                let own = own.expect("a decision on a parameter is in an instance");
                let Given::Control(control) = own.given(*var) else {
                    unreachable!("a parameter of control type is given a control");
                };
                *operation = Operation::Control(control);
                Some(control)
            }
            Operation::Control(callee) if self.program.controls[*callee].takes_callable() => {
                let template = *callee;
                let mut key = Vec::new();
                let program = self.program;
                let parameters = &program.controls[template].parameters;
                for (parameter, argument) in parameters.iter().zip(arguments.iter_mut()) {
                    if !matches!(parameter.ty, Type::Callable(_)) {
                        continue;
                    }
                    let given = match argument {
                        Expr::Lambda(function, _, _) => Given::Lambda(*function),
                        Expr::Callee(Callee::Function(function), _) => Given::Function(*function),
                        Expr::Callee(Callee::Control(control), _) => Given::Control(*control),
                        Expr::Var(VarRef::Local(var), _) => own
                            .expect("a callable parameter is passed on in an instance")
                            .given(*var),
                        other => unreachable!("an operand for a callable parameter: {other:?}"),
                    };
                    let ty = self.view_type(given);
                    *argument = match std::mem::replace(argument, Expr::Boolean(false)) {
                        Expr::Lambda(function, captures, _) => {
                            Expr::Struct(self.environments[&function], captures, ty)
                        }
                        Expr::Var(var, _) => Expr::Var(var, ty),
                        _ => Expr::Struct(self.empty, Vec::new(), ty),
                    };
                    key.push(given);
                }
                let instance = self.instance(template, key);
                *operation = Operation::Control(instance);
                Some(instance)
            }
            _ => None,
        }
    }

    fn place(&mut self, place: &mut Place, own: Option<&Own>) {
        for step in &mut place.steps {
            match step {
                PlaceStep::Index(index, _) => self.expr(index, own),
                PlaceStep::Range(from, to, _) => {
                    self.expr(from, own);
                    self.expr(to, own);
                }
                PlaceStep::Field(..)
                | PlaceStep::Unbox(_)
                | PlaceStep::Bytes
                | PlaceStep::Open(_) => {}
            }
        }
    }

    /// Writes the calls of callable parameters in `expr` as calls of what
    /// they stand for.
    fn expr(&mut self, expr: &mut Expr, own: Option<&Own>) {
        match expr {
            Expr::Boolean(_)
            | Expr::Integer(_, _)
            | Expr::Float(_, _)
            | Expr::String(_)
            | Expr::Var(_, _)
            | Expr::Old(_, _)
            | Expr::EmptyMap(_)
            | Expr::TasksEmpty(_, _)
            | Expr::Count(_)
            | Expr::UsizeMax
            | Expr::Callee(_, _) => {}
            Expr::Move(inner, _)
            | Expr::Field(inner, _, _, _)
            | Expr::Len(inner)
            | Expr::Clone(inner, _)
            | Expr::Trim(inner)
            | Expr::Negate(inner, _)
            | Expr::Convert(inner, _)
            | Expr::FloatNegate(inner, _)
            | Expr::ToFloat(inner, _)
            | Expr::Not(inner)
            | Expr::Box(inner, _)
            | Expr::Unbox(inner, _)
            | Expr::Cell(inner, _)
            | Expr::Contents(inner, _) => self.expr(inner, own),
            Expr::Borrow(_, place, _) => self.place(place, own),
            Expr::Index(left, right, _)
            | Expr::Total(_, _, left, right, _)
            | Expr::FloatArithmetic(_, left, right, _)
            | Expr::Arithmetic(_, left, right, _)
            | Expr::Compare(_, left, right)
            | Expr::And(left, right)
            | Expr::ScalarBoundary(left, right)
            | Expr::Or(left, right) => {
                self.expr(left, own);
                self.expr(right, own);
            }
            Expr::Cond(_, condition, chosen, other, _) => {
                self.expr(condition, own);
                self.expr(chosen, own);
                self.expr(other, own);
            }
            Expr::Struct(_, items, _)
            | Expr::Variant(_, _, items, _)
            | Expr::Vector(items, _)
            | Expr::TextJoin(items)
            | Expr::Call(_, items, _)
            | Expr::Lambda(_, items, _) => {
                for item in items {
                    self.expr(item, own);
                }
            }
            Expr::Apply(var, arguments, ty) => {
                for argument in arguments.iter_mut() {
                    self.expr(argument, own);
                }
                let parameter = match var {
                    VarRef::Local(id) | VarRef::Parameter(id) => *id,
                    VarRef::Field(_) => unreachable!("a payload field of callable type"),
                };
                let given = own
                    .expect("a callable parameter is called in an instance")
                    .given(parameter);
                let mut arguments = std::mem::take(arguments);
                let function = match given {
                    Given::Function(function) => function,
                    Given::Lambda(function) => {
                        let environment = self.environments[&function];
                        let view = Expr::Var(*var, self.view_type(given));
                        for (index, field) in
                            self.out.structs[environment].fields.iter().enumerate()
                        {
                            arguments.push(Expr::Field(
                                Box::new(view.clone()),
                                environment,
                                index,
                                field.ty.clone(),
                            ));
                        }
                        function
                    }
                    Given::Control(_) => unreachable!("a parameter of control type is decided"),
                };
                *expr = Expr::Call(function, arguments, ty.clone());
            }
        }
    }
}

/// The body that a control with callable parameters keeps in the closed
/// program: its parameters, and `⊥`.
fn emptied(control: &Control, body: &ControlBody) -> ControlBody {
    let line = body
        .bodies
        .first()
        .and_then(|root| root.statements.first())
        .map_or(0, |statement| statement.line);
    ControlBody {
        vars: body.vars[..control.parameters.len()].to_vec(),
        sites: Vec::new(),
        bodies: vec![Body {
            statements: vec![Statement {
                selector: Selector::Top,
                command: Command::Impossible,
                line,
            }],
            parent: None::<BodyId>,
            head: None,
        }],
    }
}
