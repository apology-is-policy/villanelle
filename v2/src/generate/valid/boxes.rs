//! Recursive variants in generated programs. Their scalar leaves come from
//! the enclosing body. A decision follows one of the boxed children to a leaf.
//! In one program in two of those with floats, the leaves are floats of one
//! precision, drawn from a source of their own.

use super::{
    Alternative, Arm, CallMode, Command, Control, Declaration, Env, Expr, Generator, IntType,
    Range, Selector, Type, Val, name, parameter, stmt,
};
use crate::syntax::{VariantConstructor, VariantDecl};
use crate::typed::FloatType;

#[derive(Clone, Copy)]
pub(super) struct Tree {
    leaf: IntType,
    /// The float that a leaf holds in place of `leaf`.
    float: Option<FloatType>,
    children: usize,
    follow: usize,
}

const TREE: &str = "branching";
const READ: &str = "read_leaf";

impl Tree {
    fn boxed_type() -> Type {
        Type::Box(Box::new(Type::Named(TREE.into())))
    }

    /// The type of what a leaf holds.
    fn scalar(self) -> Type {
        match self.float {
            Some(precision) => Type::Float(precision),
            None => Type::Int(self.leaf),
        }
    }

    fn declarations(self) -> [Declaration; 2] {
        let scalar = self.scalar();
        let boxed = Self::boxed_type();
        let children: Vec<_> = (0..self.children).map(|i| format!("child{i}")).collect();
        let variant = VariantDecl {
            name: TREE.into(),
            public: false,
            is_copy: false,
            constructors: vec![
                VariantConstructor {
                    name: "leaf".into(),
                    fields: vec![parameter("value", &scalar)],
                },
                VariantConstructor {
                    name: "fork".into(),
                    fields: children.iter().map(|n| parameter(n, &boxed)).collect(),
                },
            ],
            line: 1,
        };
        let exit = |value| Command::Exit {
            alternative: "found".into(),
            payload: vec![name(value)],
        };
        let read = Control {
            name: READ.into(),
            public: false,
            external: false,
            is_async: false,
            contingent: true,
            faults: false,
            uses: vec![],
            line: 1,
            parameters: vec![parameter("tree", &boxed)],
            precondition: None,
            contract: vec![Alternative {
                name: "found".into(),
                fields: vec![parameter("value", &scalar)],
                condition: None,
            }],
            body: vec![
                stmt(
                    Selector::Top,
                    Command::Decide {
                        site: "shape".into(),
                        mode: CallMode::Sync,
                        operation: TREE.into(),
                        arguments: vec![name("tree")],
                        arms: vec![
                            Arm {
                                alternative: "leaf".into(),
                                names: vec!["value".into()],
                            },
                            Arm {
                                alternative: "fork".into(),
                                names: children.clone(),
                            },
                        ],
                    },
                ),
                stmt(Selector::Atom("shape".into(), "leaf".into()), exit("value")),
                stmt(
                    Selector::Atom("shape".into(), "fork".into()),
                    Command::Decide {
                        site: "child".into(),
                        mode: CallMode::Sync,
                        operation: READ.into(),
                        arguments: vec![Expr::Move(Box::new(name(&children[self.follow])))],
                        arms: vec![Arm {
                            alternative: "found".into(),
                            names: vec!["result".into()],
                        }],
                    },
                ),
                stmt(
                    Selector::Atom("child".into(), "found".into()),
                    exit("result"),
                ),
            ],
        };
        [Declaration::Variant(variant), Declaration::Control(read)]
    }

    fn value(self, generator: &mut Generator<'_>, env: &Env, depth: usize) -> Expr {
        let (constructor, fields) = if depth == 0 || generator.wide.chance(1, 3) {
            let value = match self.float {
                Some(precision) => generator.gen_float(env, precision, 1),
                None => generator.gen_int(env, self.leaf, 1).0,
            };
            ("leaf", vec![value])
        } else {
            (
                "fork",
                (0..self.children)
                    .map(|_| self.value(generator, env, depth - 1))
                    .collect(),
            )
        };
        Expr::Box(Box::new(Expr::Variant(
            TREE.into(),
            constructor.into(),
            fields,
        )))
    }
}

impl Generator<'_> {
    pub(super) fn declare_tree(&mut self, declarations: &mut Vec<Declaration>) {
        let children = 1 + self.wide.index(3);
        let tree = Tree {
            leaf: *self.wide.pick(&self.palette),
            float: None,
            children,
            follow: self.wide.index(children),
        };
        let mut leaves = crate::rng::Rng::new(crate::rng::mix(&[
            self.rng.clone().word(),
            u64::from_le_bytes(*b"fltleafs"),
        ]));
        let tree = if self.floats && leaves.chance(1, 4) {
            Tree {
                float: Some(if leaves.chance(2, 3) {
                    FloatType::F64
                } else {
                    FloatType::F32
                }),
                ..tree
            }
        } else {
            tree
        };
        declarations.extend(tree.declarations());
        self.tree = Some(tree);
    }

    pub(super) fn boxed_step(&mut self, tree: Tree, selector: &Selector, running: &[usize]) {
        let env = self.running_env(running);
        let depth = 1 + self.wide.index(3);
        let argument = tree.value(self, &env, depth);
        let value = self.fresh("leaf");
        let site = self.fresh("tree");
        self.push(
            selector,
            Command::Decide {
                site: site.clone(),
                mode: CallMode::Sync,
                operation: READ.into(),
                arguments: vec![argument],
                arms: vec![Arm {
                    alternative: "found".into(),
                    names: vec![value.clone()],
                }],
            },
        );
        let ty = tree.scalar();
        let know = match tree.float {
            Some(_) => super::Know::Opaque,
            None => super::Know::Int(Val::value(tree.leaf, Range::ALL)),
        };
        let slot = self.slot(&ty, false, know);
        let outcomes = running
            .iter()
            .map(|&index| {
                let mut env = self.scope().live[index].env.clone();
                env.insert(value.clone(), slot.clone());
                vec![Some(env)]
            })
            .collect();
        self.split(selector, running, &site, &["found"], outcomes);
    }
}
