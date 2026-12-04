//! Bounded recursive calls in the synchronous controls of a generated program.

use super::{
    Arm, Binary, CallMode, Command, Generator, Range, Selector, Sig, Statement, Type, bin, int,
    name, stmt,
};

impl Generator<'_> {
    /// Add a decreasing parameter to a generated control. A recursive call
    /// forwards its ordinary arguments and returns the selected alternative
    /// with all its fields. At the base case the original body executes.
    /// The small upper bound keeps differential runs within their step budget.
    pub(super) fn add_recursion(&mut self, sig: &mut Sig, body: &mut Vec<Statement>) {
        let bound = self.wide.range(2, 5);
        let step = self.wide.range(1, 2);
        let ty = *self.wide.pick(&self.palette);
        let depth = self.fresh("depth");
        let test = self.fresh("descend");
        let call = self.fresh("rec");
        let mut args: Vec<_> = sig.params.iter().map(|(arg, _)| name(arg)).collect();
        args.push(bin(Binary::Subtract, name(&depth), int(step)));
        sig.params.push((depth.clone(), Type::Int(ty)));
        sig.pre.push(Range::new(0, bound));
        let mut arms = Vec::new();
        let mut exits = Vec::new();
        for alt in &mut sig.alts {
            alt.params.push(None);
            let names: Vec<_> = alt.fields.iter().map(|_| self.fresh("result")).collect();
            exits.push(stmt(
                Selector::Atom(call.clone(), alt.name.clone()),
                Command::Exit {
                    alternative: alt.name.clone(),
                    payload: names.iter().map(|field| name(field)).collect(),
                },
            ));
            arms.push(Arm {
                alternative: alt.name.clone(),
                names,
            });
        }
        let mut head = vec![
            stmt(
                Selector::Top,
                Command::Test {
                    site: test.clone(),
                    condition: bin(Binary::GreaterEqual, name(&depth), int(step)),
                },
            ),
            stmt(
                Selector::Atom(test, "true".into()),
                Command::Decide {
                    site: call,
                    mode: CallMode::Sync,
                    operation: sig.name.clone(),
                    arguments: args,
                    arms,
                },
            ),
        ];
        head.append(&mut exits);
        head.append(body);
        *body = head;
    }
}
