//! The closures of phase 5 in generated programs (`vn2 fuzz --slice 5`):
//! parameters of a callable type ([W14]), the lambdas and the named
//! functions and controls given for them ([W15]), the calls of a function
//! parameter ([I8]) and the decisions on a control parameter ([I10]).
//!
//! They are written in some programs of slice 5 only: `Generator.closures`
//! says which, and every choice of them comes from a random source of its
//! own, `Generator.lambdas`. A program without them draws nothing more from
//! the other sources, so it is the program it was before closures were
//! written, and so are the explanations of its mutants in
//! `tests/audit/slice5.txt`.
//!
//! - A program with closures has one or two **choosers** first, `j0` and
//!   `j1`: defined controls of scalar parameters that decide by tests on
//!   them which of two or three alternatives to give, each with no payload
//!   or one integer. A chooser is pure, has no precondition, no condition
//!   and no `faults`, so it is an operand for a parameter of its type
//!   ([W14]). It is called and entered as any control.
//! - A control that is not async, not an entry, does not fault and is not
//!   contingent has, one time in two, one callable parameter more, the last
//!   of its parameters: a function type `(τ̄) → τ` of integers and Booleans,
//!   in a program with floats, two times in three one with an `f32` or
//!   `f64` among them (`Generator.float_closures`, drawn from a source of
//!   its own, `float_lambdas`), or the control type of a chooser. Its first statement uses it, and so
//!   may later ones (`Step::Apply`), outside contingencies: `v := x(ē)` for
//!   a function parameter, whose value is any of its type (a name bound to
//!   a call has the interval of its type, [I8]), and `Δ x(ē)` for a control
//!   parameter, each of whose alternatives may be taken, its payload any
//!   value of its type ([I10]). Such a control is invoked by decisions only
//!   ([W14]: neither by the host nor by a named boundary, and the generator
//!   captures none of its outcomes), and its signature says nothing of what
//!   the parameter gives, so the facts of a caller do not depend on it.
//! - The operand for a callable parameter is a parameter of the calling
//!   control of the same type, passed on; a function of that type with no
//!   precondition, or a chooser of that type, by name; or, for a function
//!   type, a lambda. A lambda's parameters are fresh names with the
//!   intervals of their types, and its body is an expression of the result
//!   type over them and over the integers and Booleans that the operation
//!   can read (and its floats, where the program has float closures), whose obligations hold for every value of the parameters
//!   and wherever the operation is ([P9]). It reads no name that an operand
//!   before it lends exclusively ([L3]); it is the last operand, so none
//!   after it lends what it captures. Beside an exclusive text operand, it
//!   also reads the length of a second text owner. A previously moved or
//!   exclusively lent owner cannot supply that capture.

use super::data::Ctx;
use super::{
    AltSig, Arm, CallMode, Command, Control, Env, Expr, FieldSig, Generator, Know, Range, Scope,
    Selector, Sig, Type, Val, bin, int, name, stmt, value_range,
};
use super::{End, Path, Tri, tasks::Mode};
use crate::syntax::Binary;
use crate::typed::{BorrowMode, Callable, CallableResult, FloatType};

/// Whether a control of the signature `sig` has a callable parameter.
pub(super) fn takes_callable(sig: &Sig) -> bool {
    sig.params
        .iter()
        .any(|(_, ty)| matches!(ty, Type::Callable(_)))
}

/// Whether a callable type takes or gives a float: among its parameters,
/// its result, or the payload fields of its contract.
fn has_float(callable: &Callable) -> bool {
    let float = |ty: &Type| matches!(ty, Type::Float(_));
    match &callable.result {
        CallableResult::Function(result) => callable.parameters.iter().chain([result]).any(float),
        CallableResult::Control(alternatives) => callable
            .parameters
            .iter()
            .chain(
                alternatives
                    .iter()
                    .flat_map(|(_, fields)| fields.iter().map(|(_, ty)| ty)),
            )
            .any(float),
    }
}

/// The control type `(τ̄) ■ K` of a chooser.
fn type_of(sig: &Sig) -> Callable {
    Callable {
        parameters: sig.params.iter().map(|(_, ty)| ty.clone()).collect(),
        result: CallableResult::Control(
            sig.alts
                .iter()
                .map(|alternative| {
                    (
                        alternative.name.clone(),
                        alternative
                            .fields
                            .iter()
                            .map(|field| (field.name.clone(), field.ty.clone()))
                            .collect(),
                    )
                })
                .collect(),
        ),
    }
}

impl Generator<'_> {
    /// An integer of a type of the palette, or now and then a Boolean.
    fn scalar(&mut self) -> Type {
        if self.lambdas.chance(1, 5) {
            Type::Bool
        } else {
            Type::Int(*self.lambdas.pick(&self.palette))
        }
    }

    /// The chooser `j{index}`: tests on its parameters, each followed by an
    /// exit with one alternative where it holds, and an exit with the last
    /// alternative where none did.
    pub(super) fn chooser(&mut self, index: usize) -> Control {
        self.fresh = 0;
        // In a program with float closures, a parameter or a payload field
        // is now and then a float, drawn from a source of its own, so that
        // every other choice of the chooser is as it was.
        let mut floats = self.float_closures.then(|| {
            crate::rng::Rng::new(crate::rng::mix(&[
                self.lambdas.clone().word(),
                u64::from_le_bytes(*b"fltchoos"),
            ]))
        });
        let mut float = |ty: Type| {
            let Some(draws) = &mut floats else {
                return ty;
            };
            if !draws.chance(1, 3) {
                return ty;
            }
            Type::Float(if draws.chance(2, 3) {
                FloatType::F64
            } else {
                FloatType::F32
            })
        };
        let params: Vec<(String, Type)> = (0..1 + self.lambdas.index(2))
            .map(|position| (format!("p{position}"), self.scalar()))
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(parameter, ty)| (parameter, float(ty)))
            .collect();
        let names = {
            let count = 2 + self.lambdas.index(2);
            self.alternative_names(count)
        };
        let contract: Vec<(String, Vec<(String, Type)>)> = names
            .into_iter()
            .map(|alternative| {
                let fields = if self.lambdas.chance(1, 2) {
                    vec![(
                        "r0".to_string(),
                        Type::Int(*self.lambdas.pick(&self.palette)),
                    )]
                } else {
                    Vec::new()
                };
                (alternative, fields)
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|(alternative, fields)| {
                let fields = fields
                    .into_iter()
                    .map(|(field, ty)| (field, float(ty)))
                    .collect();
                (alternative, fields)
            })
            .collect();
        self.scopes.push(Scope {
            sites: Vec::new(),
            live: vec![Path {
                atoms: Vec::new(),
                env: Env::new(),
            }],
            statements: Vec::new(),
            looping: None,
            work: None,
            outer_atoms: Vec::new(),
        });
        // The parameters are names of the one body, bound once the scope of
        // the body stands.
        let mut env = Env::new();
        for (parameter, ty) in &params {
            env.insert(parameter.clone(), self.slot(ty, false, Know::top(ty)));
        }
        self.scope_mut().live[0].env = env.clone();
        let mut statements = Vec::new();
        let mut rest = env;
        for (which, (alternative, fields)) in contract.iter().enumerate() {
            let (guard, here) = if which + 1 == contract.len() {
                (Selector::Top, rest.clone())
            } else {
                let condition = self.gen_bool(&rest, 2).0;
                let site = self.fresh("t");
                let lib = self.lib();
                let chosen = lib.chosen_by(&condition, true, &rest);
                let mut other = rest.clone();
                if lib.refine(&condition, false, &mut other) {
                    rest = other;
                }
                statements.push(stmt(
                    Selector::Top,
                    Command::Test {
                        site: site.clone(),
                        condition,
                    },
                ));
                (Selector::Atom(site, "true".to_string()), chosen)
            };
            let payload = fields
                .iter()
                .map(|(_, ty)| match ty {
                    Type::Int(int_ty) => self
                        .gen_int_in(&here, *int_ty, value_range(*int_ty))
                        .map_or_else(|| int(0), |(expr, _)| expr),
                    Type::Float(precision) => self.gen_float(&here, *precision, 1),
                    _ => int(0),
                })
                .collect();
            statements.push(stmt(
                guard,
                Command::Exit {
                    alternative: alternative.clone(),
                    payload,
                },
            ));
        }
        self.scopes.pop();
        let pre = params
            .iter()
            .map(|(_, ty)| match ty {
                Type::Int(int_ty) => value_range(*int_ty),
                _ => Range::ALL,
            })
            .collect();
        let alts = contract
            .iter()
            .map(|(alternative, fields)| AltSig {
                name: alternative.clone(),
                fields: fields
                    .iter()
                    .map(|(field, ty)| FieldSig {
                        name: field.clone(),
                        ty: ty.clone(),
                        lo: End::Open,
                        hi: End::Open,
                        origins: Vec::new(),
                    })
                    .collect(),
                params: vec![None; params.len()],
            })
            .collect();
        let sig = Sig {
            name: format!("j{index}"),
            params,
            pre,
            order: None,
            alts,
            uses: Vec::new(),
            faults: false,
            contingent: false,
            mode: Mode::Sync,
        };
        let (parameters, precondition, contract) = self.signature(&sig);
        let control = Control {
            name: sig.name.clone(),
            public: self.lambdas.chance(1, 3),
            external: false,
            is_async: false,
            contingent: false,
            faults: false,
            parameters,
            precondition,
            contract,
            uses: Vec::new(),
            body: statements,
            line: 1,
        };
        self.callables.push(sig.clone());
        self.choosers.push(sig);
        control
    }

    /// The type of a callable parameter: that of one of a control written
    /// before, so that it may be passed on, that of a function with no
    /// precondition, that of a chooser, or a function type of its own.
    fn callable_type(&mut self) -> Callable {
        if self.float_closures {
            // The control type of a chooser with a float, now and then.
            let floating: Vec<Callable> = self
                .choosers
                .iter()
                .map(type_of)
                .filter(has_float)
                .collect();
            if !floating.is_empty() && self.float_lambdas.chance(1, 3) {
                return self.float_lambdas.pick(&floating).clone();
            }
            if self.float_lambdas.chance(2, 3) {
                return self.float_callable();
            }
        }
        let earlier: Vec<Callable> = self
            .callables
            .iter()
            .flat_map(|sig| &sig.params)
            .filter_map(|(_, ty)| match ty {
                Type::Callable(callable) => Some(callable.as_ref().clone()),
                _ => None,
            })
            .collect();
        if !earlier.is_empty() && self.lambdas.chance(1, 2) {
            return self.lambdas.pick(&earlier).clone();
        }
        let free: Vec<usize> = (0..self.functions.len())
            .filter(|&index| self.functions[index].free)
            .collect();
        if !free.is_empty() && self.lambdas.chance(1, 2) {
            let function = &self.functions[*self.lambdas.pick(&free)];
            return Callable {
                parameters: function.params.iter().map(|(_, ty)| ty.clone()).collect(),
                result: CallableResult::Function(function.result.clone()),
            };
        }
        if !self.choosers.is_empty() && self.lambdas.chance(1, 2) {
            let chooser = self.lambdas.pick(&self.choosers).clone();
            return type_of(&chooser);
        }
        let parameters = (0..1 + self.lambdas.index(2))
            .map(|_| self.scalar())
            .collect();
        let result = if self.lambdas.chance(1, 4) {
            Type::Bool
        } else {
            Type::Int(*self.lambdas.pick(&self.palette))
        };
        Callable {
            parameters,
            result: CallableResult::Function(result),
        }
    }

    /// A function type with a float among its parameters or as its result,
    /// drawn from `float_lambdas` alone: the result is a float two times in
    /// three, each parameter one time in two, and where neither is, the
    /// result is.
    fn float_callable(&mut self) -> Callable {
        let draws = &mut self.float_lambdas;
        let float = |draws: &mut crate::rng::Rng| {
            Type::Float(if draws.chance(2, 3) {
                FloatType::F64
            } else {
                FloatType::F32
            })
        };
        let mut parameters = Vec::new();
        for _ in 0..1 + draws.index(2) {
            parameters.push(if draws.chance(1, 2) {
                float(draws)
            } else {
                Type::Int(*draws.pick(&self.palette))
            });
        }
        let any = parameters.iter().any(|ty| matches!(ty, Type::Float(_)));
        let result = if !any || draws.chance(2, 3) {
            float(draws)
        } else {
            Type::Int(*draws.pick(&self.palette))
        };
        Callable {
            parameters,
            result: CallableResult::Function(result),
        }
    }

    /// Two times in three, a callable parameter after the others of a
    /// control that may have one, with no precondition.
    pub(super) fn callable_parameter(
        &mut self,
        params: &mut Vec<(String, Type)>,
        pre: &mut Vec<Range>,
    ) {
        if !self.lambdas.chance(2, 3) {
            return;
        }
        let callable = self.callable_type();
        let parameter = format!("p{}", params.len());
        params.push((
            parameter.clone(),
            Type::Callable(Box::new(callable.clone())),
        ));
        pre.push(Range::ALL);
        self.applicable.push((parameter, callable));
    }

    /// A use of a callable parameter of the control being written on the
    /// histories `running`: a call of a function parameter bound to a name,
    /// or a decision on a control parameter.
    pub(super) fn apply_step(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let (callee, callable) = self.lambdas.pick(&self.applicable).clone();
        let env = self.running_env(running);
        let mut arguments = Vec::new();
        for ty in &callable.parameters {
            arguments.push(match ty {
                Type::Int(int_ty) => {
                    let Some((argument, _)) = self.gen_int_in(&env, *int_ty, value_range(*int_ty))
                    else {
                        return false;
                    };
                    argument
                }
                Type::Float(ty) => self.gen_float(&env, *ty, 1),
                _ => self.gen_bool(&env, 1).0,
            });
        }
        match &callable.result {
            CallableResult::Function(result) => {
                let bound = self.fresh("v");
                let value = Expr::Call(callee, arguments);
                let typed = self.lambdas.chance(1, 2);
                self.push(
                    selector,
                    Command::Bind {
                        mutable: false,
                        name: bound.clone(),
                        ty: typed.then(|| result.clone()),
                        value: value.clone(),
                    },
                );
                // [I8]: a name bound to a call has the interval of its type,
                // and nothing more is known of it.
                let know = match result {
                    Type::Int(int_ty) => Know::Int(Val::value(*int_ty, Range::ALL)),
                    Type::Float(_) => Know::Opaque,
                    _ => Know::Bool(Tri::Unknown),
                };
                let slot = self.slot(result, false, know);
                self.bind_name(running, &bound, &slot);
                // [N4]: the bind is a fact, and so is a second call on the
                // same arguments ([I8]: the call is a symbol).
                if matches!(result, Type::Int(_)) && self.lambdas.chance(1, 4) {
                    self.push(
                        selector,
                        Command::Oblige(bin(Binary::Equal, name(&bound), value)),
                    );
                }
            }
            CallableResult::Control(alternatives) => {
                let site = self.fresh("d");
                let arms: Vec<Arm> = alternatives
                    .iter()
                    .map(|(alternative, fields)| Arm {
                        alternative: alternative.clone(),
                        names: fields.iter().map(|_| self.fresh("v")).collect(),
                    })
                    .collect();
                self.push(
                    selector,
                    Command::Decide {
                        site: site.clone(),
                        mode: CallMode::Sync,
                        operation: callee,
                        arguments,
                        arms: arms.clone(),
                    },
                );
                // [I10]: nothing is known of which alternative a control
                // parameter gives, nor of its payload but its type.
                let outcomes = running
                    .iter()
                    .map(|&index| {
                        let here = self.scope().live[index].env.clone();
                        alternatives
                            .iter()
                            .zip(&arms)
                            .map(|((_, fields), arm)| {
                                let mut env = here.clone();
                                for ((_, ty), bound) in fields.iter().zip(&arm.names) {
                                    env.insert(bound.clone(), self.slot(ty, false, Know::top(ty)));
                                }
                                Some(env)
                            })
                            .collect()
                    })
                    .collect();
                let names: Vec<&str> = alternatives
                    .iter()
                    .map(|(alternative, _)| alternative.as_str())
                    .collect();
                self.split(selector, running, &site, &names, outcomes);
            }
        }
        true
    }

    /// A control written last, with no callable parameter, so that the
    /// controls with one before it have a caller more.
    pub(super) fn caller(&mut self, index: usize) -> Control {
        self.calling = true;
        let control = self.control(index);
        self.calling = false;
        control
    }

    /// The controls with a callable parameter that a decision here may
    /// invoke.
    pub(super) fn invocable(&self) -> Vec<Sig> {
        if !self.closures {
            return Vec::new();
        }
        self.callees().into_iter().filter(takes_callable).collect()
    }

    /// A decision on a control with a callable parameter.
    pub(super) fn invoke(&mut self, selector: &Selector, running: &[usize]) -> bool {
        let callees = self.invocable();
        if callees.is_empty() {
            return false;
        }
        let callee = self.lambdas.pick(&callees).clone();
        self.call_op(selector, running, &callee, CallMode::Sync, false)
    }

    /// The operand for a parameter of the callable type `callable`, or
    /// `None` where none can be given.
    pub(super) fn callable_operand(&mut self, ctx: &mut Ctx, callable: &Callable) -> Option<Expr> {
        let passed: Vec<String> = self
            .applicable
            .iter()
            .filter(|(_, ty)| ty == callable)
            .map(|(parameter, _)| parameter.clone())
            .collect();
        if !passed.is_empty() && self.lambdas.chance(1, 2) {
            return Some(name(self.lambdas.pick(&passed)));
        }
        match &callable.result {
            CallableResult::Function(result) => {
                let named: Vec<String> = self
                    .functions
                    .iter()
                    .filter(|function| {
                        function.free
                            && function.result == *result
                            && function
                                .params
                                .iter()
                                .map(|(_, ty)| ty)
                                .eq(&callable.parameters)
                    })
                    .map(|function| function.name.clone())
                    .collect();
                if !named.is_empty() && self.lambdas.chance(1, 2) {
                    return Some(name(self.lambdas.pick(&named)));
                }
                Some(self.lambda(ctx, &callable.parameters, result))
            }
            CallableResult::Control(_) => {
                let named: Vec<String> = self
                    .choosers
                    .iter()
                    .filter(|chooser| type_of(chooser) == *callable)
                    .map(|chooser| chooser.name.clone())
                    .collect();
                let from = if named.is_empty() { passed } else { named };
                (!from.is_empty()).then(|| name(self.lambdas.pick(&from)))
            }
        }
    }

    /// `ȳ ↦ e`: a lambda of the parameter types `parameters` and the result
    /// type `result`. Scalar captures and the text used for a length test
    /// are available for the whole call.
    fn lambda(&mut self, ctx: &mut Ctx, parameters: &[Type], result: &Type) -> Expr {
        let mut env: Env = ctx
            .env
            .iter()
            .filter(|(captured, slot)| {
                (matches!(slot.ty, Type::Int(_) | Type::Bool)
                    || self.float_closures && matches!(slot.ty, Type::Float(_)))
                    && !slot.gone
                    && slot.lent != Some(BorrowMode::Exclusive)
                    && !ctx.exclusive.contains(*captured)
            })
            .map(|(captured, slot)| {
                let mut slot = slot.clone();
                slot.definition = None;
                (captured.clone(), slot)
            })
            .collect();
        // One lambda in four captures nothing.
        if self.lambdas.chance(1, 4) {
            env.clear();
        }
        let names: Vec<String> = parameters
            .iter()
            .map(|ty| {
                let parameter = self.fresh("y");
                env.insert(parameter.clone(), self.slot(ty, false, Know::top(ty)));
                parameter
            })
            .collect();
        let mut body = self.gen_expr(&env, result, 2).0;
        let fallback = match result {
            Type::Int(_) => Some(int(0)),
            Type::Bool => Some(Expr::Boolean(false)),
            _ => None,
        };
        if let Some(other) = fallback
            && let Some(text) = self.text_capture_beside_loan(ctx)
        {
            let empty = bin(Binary::Equal, Expr::Len(Box::new(text)), int(0));
            body = Expr::Cond(
                crate::typed::Choice::Branch,
                Box::new(empty),
                Box::new(body),
                Box::new(other),
            );
        }
        Expr::Lambda(names, Box::new(body))
    }
}
