//! Construct views from places that are live on the selected histories. A
//! scalar read from a borrow field joins the ordinary generator environment.
//! The view's last mention is that read, so later statements may use its
//! source again. Only programs that actually construct a view declare it.

use super::{BorrowMode, Command, Declaration, Expr, Generator, IntType, Rng, Selector, Type};
use super::{name, parameter};
use crate::syntax::StructDecl;

const VIEW: &str = "read_window";

#[derive(Clone, Copy)]
pub(super) struct View {
    scalar: IntType,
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
            mode,
            fields,
        }
    }

    pub(super) fn declaration(self) -> Declaration {
        let ty = Type::Ref(self.mode, Box::new(Type::Int(self.scalar)));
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
        let ty = Type::Int(view.scalar);
        let places: Vec<_> = self
            .lendable(running, view.mode)
            .into_iter()
            .filter(|spot| spot.ty == ty)
            .collect();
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
}
