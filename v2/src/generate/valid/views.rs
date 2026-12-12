//! Construct views from places that are live on the selected histories. A
//! scalar read from a borrow field joins the ordinary generator environment.
//! The view's last mention is that read, so later statements may use its
//! source again. Only programs that actually construct a view declare it.
//! In one program in two of those with floats, the view's fields borrow
//! floats of one precision instead, drawn from a source of their own.

use super::{BorrowMode, Command, Declaration, Expr, Generator, IntType, Rng, Selector, Type};
use super::{name, parameter};
use crate::syntax::StructDecl;
use crate::typed::FloatType;

const VIEW: &str = "read_window";

#[derive(Clone, Copy)]
pub(super) struct View {
    scalar: IntType,
    /// The float that the fields borrow in place of `scalar`.
    float: Option<FloatType>,
    mode: BorrowMode,
    fields: usize,
}

impl View {
    pub(super) fn draw(rng: &mut Rng, palette: &[IntType]) -> Self {
        let scalar = *rng.pick(palette);
        let (mode, fields) = if rng.chance(1, 3) {
            (BorrowMode::Exclusive, 1)
        } else {
            (BorrowMode::Shared, 1 + rng.index(3))
        };
        Self {
            scalar,
            float: None,
            mode,
            fields,
        }
    }

    /// The view with fields that borrow floats of `precision`.
    pub(super) fn of_floats(self, precision: FloatType) -> Self {
        Self {
            float: Some(precision),
            ..self
        }
    }

    /// The type of what each field borrows.
    fn ty(self) -> Type {
        match self.float {
            Some(precision) => Type::Float(precision),
            None => Type::Int(self.scalar),
        }
    }

    pub(super) fn declaration(self) -> Declaration {
        let ty = Type::Ref(self.mode, Box::new(self.ty()));
        Declaration::Struct(StructDecl {
            name: VIEW.into(),
            public: false,
            is_copy: false,
            is_view: true,
            fields: (0..self.fields)
                .map(|i| parameter(&format!("source{i}"), &ty))
                .collect(),
            line: 1,
        })
    }
}

impl Generator<'_> {
    pub(super) fn read_view(&mut self, view: View, selector: &Selector, running: &[usize]) -> bool {
        let ty = view.ty();
        let lendable = |generator: &Self| -> Vec<_> {
            generator
                .lendable_roots(running, view.mode, view.float.is_some())
                .into_iter()
                .filter(|spot| spot.ty == ty)
                .collect()
        };
        let mut places = lendable(self);
        // A float view with no float place to borrow binds one first,
        // writable where the view lends exclusively.
        if places.is_empty()
            && let Some(precision) = view.float
        {
            let env = self.running_env(running);
            let value = self.gen_float(&env, precision, 2);
            let fresh = self.fresh("v");
            let mutable = view.mode == BorrowMode::Exclusive;
            self.push(
                selector,
                Command::Bind {
                    mutable,
                    name: fresh.clone(),
                    ty: Some(ty.clone()),
                    value,
                },
            );
            let slot = self.slot(&ty, mutable, self.types.top(&ty));
            self.bind_name(running, &fresh, &slot);
            places = lendable(self);
        }
        if places.is_empty() {
            return false;
        }
        let fields = (0..view.fields)
            .map(|_| {
                let place = self.view_draws.pick(&places).expr.clone();
                Expr::Borrow(view.mode, Box::new(place))
            })
            .collect();
        let held = self.fresh("window");
        self.push(
            selector,
            Command::Bind {
                mutable: false,
                name: held.clone(),
                ty: Some(Type::Named(VIEW.into())),
                value: Expr::Struct(VIEW.into(), fields),
            },
        );
        let value = self.fresh("sample");
        let field = format!("source{}", self.view_draws.index(view.fields));
        self.push(
            selector,
            Command::Bind {
                mutable: false,
                name: value.clone(),
                ty: Some(ty.clone()),
                value: Expr::Field(Box::new(name(&held)), field),
            },
        );
        let slot = self.slot(&ty, false, self.types.top(&ty));
        self.bind_name(running, &value, &slot);
        self.view_used = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Env, Path, Program, Scope, data_generator};
    use super::*;
    use crate::{check, script};
    use std::collections::BTreeSet;

    #[test]
    fn generated_view_reads_the_selected_source_and_holds_it_until_that_read() {
        let mut shapes = BTreeSet::new();
        let mut observations = BTreeSet::new();
        let mut read_distinct_later_field = false;
        for seed in 1..=64 {
            let mut rng = Rng::new(seed);
            let mut generator = data_generator(&mut rng, true, true, true);
            let view = View::draw(&mut generator.view_draws, &[IntType::U8]);
            generator.scopes.push(Scope {
                sites: vec![],
                live: vec![Path {
                    atoms: vec![],
                    env: Env::new(),
                }],
                statements: vec![],
                looping: None,
                work: None,
                outer_atoms: vec![],
            });
            let ty = Type::Int(IntType::U8);
            for local in ["left", "right"] {
                let slot = generator.slot(&ty, true, generator.types.top(&ty));
                generator.bind_name(&[0], local, &slot);
            }
            assert!(generator.read_view(view, &Selector::Top, &[0]));
            let statements = &generator.scope().statements;
            let [build, read] = statements.as_slice() else {
                panic!("expected a constructor and a read")
            };
            let Command::Bind {
                name: held,
                value: constructor,
                ..
            } = &build.command
            else {
                panic!("expected a view binding")
            };
            let Expr::Struct(_, fields) = constructor else {
                panic!("expected a view")
            };
            let Command::Bind {
                name: result,
                value: projected,
                ..
            } = &read.command
            else {
                panic!("expected a value binding")
            };
            let Expr::Field(_, field) = projected else {
                panic!("expected a projection")
            };
            let index: usize = field.strip_prefix("source").unwrap().parse().unwrap();
            let Expr::Borrow(mode, base) = &fields[index] else {
                panic!("expected a borrow")
            };
            let Expr::Name(source) = base.as_ref() else {
                panic!("expected a local")
            };
            let expected = match source.as_str() {
                "left" => 3,
                "right" => 17,
                other => panic!("unexpected source {other}"),
            };
            read_distinct_later_field |=
                index > 0 && fields[0].to_string() != fields[index].to_string();
            shapes.insert((format!("{mode:?}"), fields.len()));
            observations.insert(expected);
            let schema = Program {
                declarations: vec![view.declaration()],
            }
            .print();
            let sample = format!(
                "{schema}
control sample() ■ {{ got {{ before: u8, after: u8 }} }}
⊤ ▷ ~left: u8 := 3
⊤ ▷ ~right: u8 := 17
⊤ ▷ {held}: {VIEW} := {constructor}
"
            );
            let read = format!("⊤ ▷ {result}: u8 := {projected}");
            let write = format!("⊤ ▷ {source} ← 9");
            let exit = format!("⊤ ▷ ■ got {{{result}, {source}}}");
            let positive = format!(
                "{sample}{read}\n{write}\n{exit}\n//! run sample() => done got {{{expected}, 9}}"
            );
            let program = crate::load(&positive).expect("resolves");
            check::check(&program).unwrap_or_else(|e| panic!("{e}\n{positive}"));
            let run = script::check(&positive);
            assert!(run.failures.is_empty(), "{:?}\n{positive}", run.failures);
            assert_eq!((run.runs, run.compared), (1, 1));

            let negative =
                format!("{sample}{write}\n{read}\n{exit}\n//! run sample() => stuck X4 B1");
            let program = crate::load(&negative).expect("resolves");
            assert_eq!(
                check::check(&program).expect_err("source is lent").clause,
                "L3"
            );
            let run = script::check(&negative);
            assert!(run.failures.is_empty(), "{:?}\n{negative}", run.failures);
            assert_eq!(run.runs, 1);
        }
        assert!(
            read_distinct_later_field,
            "all reads selected the first source"
        );
        assert_eq!(shapes.len(), 4, "{shapes:?}");
        assert_eq!(observations, BTreeSet::from([3, 17]));
    }

    /// A view whose fields borrow floats: the declaration's fields are
    /// borrows of the float, the read gives the source's value, −0.0 and
    /// NaN among them, and a write to the source before the read is refused
    /// by [L3] where the run is stuck at [B1]. Where no float place is
    /// there, the step binds one, writable for an exclusive view.
    #[test]
    fn a_float_view_reads_its_source_and_holds_it_until_that_read() {
        let mut shapes = BTreeSet::new();
        let mut precisions = BTreeSet::new();
        let mut fresh = 0;
        for seed in 1..=64 {
            let mut rng = Rng::new(seed);
            let mut generator = data_generator(&mut rng, true, true, true);
            let precision = if seed % 3 == 0 {
                FloatType::F32
            } else {
                FloatType::F64
            };
            let view = View::draw(&mut generator.view_draws, &[IntType::U8]).of_floats(precision);
            generator.scopes.push(Scope {
                sites: vec![],
                live: vec![Path {
                    atoms: vec![],
                    env: Env::new(),
                }],
                statements: vec![],
                looping: None,
                work: None,
                outer_atoms: vec![],
            });
            let ty = Type::Float(precision);
            let given = seed % 4 != 0;
            if given {
                for local in ["left", "right"] {
                    let slot = generator.slot(&ty, true, generator.types.top(&ty));
                    generator.bind_name(&[0], local, &slot);
                }
            }
            assert!(generator.read_view(view, &Selector::Top, &[0]));
            let statements: Vec<Command> = generator
                .scope()
                .statements
                .iter()
                .map(|statement| statement.command.clone())
                .collect();
            let (made, build, read) = match statements.as_slice() {
                [build, read] if given => (None, build, read),
                [made, build, read] if !given => (Some(made), build, read),
                other => panic!("unexpected statements {other:?}"),
            };
            let Command::Bind {
                name: held,
                value: constructor,
                ..
            } = build
            else {
                panic!("expected a view binding")
            };
            let Expr::Struct(_, fields) = constructor else {
                panic!("expected a view")
            };
            let Command::Bind {
                name: result,
                ty: Some(read_ty),
                value: projected,
                ..
            } = read
            else {
                panic!("expected a typed value binding")
            };
            assert_eq!(*read_ty, ty);
            let Expr::Field(_, field) = projected else {
                panic!("expected a projection")
            };
            let index: usize = field.strip_prefix("source").unwrap().parse().unwrap();
            let Expr::Borrow(mode, base) = &fields[index] else {
                panic!("expected a borrow")
            };
            let Expr::Name(source) = base.as_ref() else {
                panic!("expected a local")
            };
            shapes.insert((format!("{mode:?}"), fields.len()));
            precisions.insert(precision.name());
            let name_ = precision.name();
            let schema = Program {
                declarations: vec![view.declaration()],
            }
            .print();
            let lent = match mode {
                BorrowMode::Shared => format!(": &{name_}"),
                BorrowMode::Exclusive => format!(": &~{name_}"),
            };
            assert_eq!(
                schema.matches(&lent).count(),
                fields.len(),
                "the fields borrow {name_}: {schema}"
            );
            let (locals, expected) = match made {
                None => {
                    let expected = match source.as_str() {
                        "left" => "-0.0",
                        "right" => "NaN",
                        other => panic!("unexpected source {other}"),
                    };
                    (
                        format!("⊤ ▷ ~left : {name_} := -0.0\n⊤ ▷ ~right : {name_} := 0.0 ÷ 0.0\n"),
                        expected.to_string(),
                    )
                }
                Some(Command::Bind {
                    mutable,
                    name: bound,
                    ty: Some(bound_ty),
                    ..
                }) => {
                    fresh += 1;
                    assert_eq!(bound, source);
                    assert_eq!(*bound_ty, ty);
                    assert_eq!(*mutable, *mode == BorrowMode::Exclusive);
                    (
                        format!("⊤ ▷ ~{bound} : {name_} := 2.5\n"),
                        "2.5".to_string(),
                    )
                }
                Some(other) => panic!("expected a float binding, got {other:?}"),
            };
            let sample = format!(
                "{schema}
control sample() ■ {{ got {{ before : {name_}, after : {name_} }} }}
{locals}⊤ ▷ {held} : {VIEW} := {constructor}
"
            );
            let read = format!("⊤ ▷ {result} : {name_} := {projected}");
            let write = format!("⊤ ▷ {source} ← 9.0");
            let exit = format!("⊤ ▷ ■ got {{{result}, {source}}}");
            let positive = format!(
                "{sample}{read}\n{write}\n{exit}\n//! run sample() => done got {{{expected}, 9.0}}"
            );
            let program = crate::load(&positive).expect("resolves");
            check::check(&program).unwrap_or_else(|e| panic!("{e}\n{positive}"));
            let run = script::check(&positive);
            assert!(run.failures.is_empty(), "{:?}\n{positive}", run.failures);
            assert_eq!((run.runs, run.compared), (1, 1));

            let negative =
                format!("{sample}{write}\n{read}\n{exit}\n//! run sample() => stuck X4 B1");
            let program = crate::load(&negative).expect("resolves");
            assert_eq!(
                check::check(&program).expect_err("source is lent").clause,
                "L3"
            );
            let run = script::check(&negative);
            assert!(run.failures.is_empty(), "{:?}\n{negative}", run.failures);
            assert_eq!(run.runs, 1);
        }
        assert_eq!(shapes.len(), 4, "{shapes:?}");
        assert_eq!(precisions.len(), 2, "{precisions:?}");
        assert!(fresh >= 8, "{fresh} fresh sources");
    }
}
