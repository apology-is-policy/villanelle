//! Runs a program in the oracle in every way: every answer of the host, every
//! order of the turns and of the completions, and a cancellation at every
//! turn (`ways.rs`).

use std::collections::BTreeSet;
use villanelle_v2::oracle::{self, Config, End, Value};
use villanelle_v2::typed::Program;
use villanelle_v2::ways::{Way, Ways};

/// Makes the choices that it is given, and after them the first of each. It
/// writes down how many there were at each.
#[derive(Default)]
struct Chosen {
    choices: Vec<(usize, usize)>,
    made: usize,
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
        while let Some((chosen, count)) = self.choices.pop() {
            if chosen + 1 < count {
                self.choices.push((chosen + 1, count));
                return true;
            }
        }
        false
    }
}

impl Way for &mut Chosen {
    fn choose(&mut self, count: usize) -> usize {
        Chosen::choose(self, count)
    }
}

/// What the oracle says of each run of `f` that is stuck, and that some run
/// is not. `code` is what a message shows of the program.
#[track_caller]
pub fn stuck(program: &Program, code: &str) -> BTreeSet<String> {
    stuck_from(program, "f", &[], code)
}

/// The same of the runs that begin at `entry` with `arguments`.
#[track_caller]
pub fn stuck_from(
    program: &Program,
    entry: &str,
    arguments: &[Value],
    code: &str,
) -> BTreeSet<String> {
    let config = Config {
        fuel: 2_000,
        ..Config::default()
    };
    let mut chosen = Chosen::default();
    let (mut said, mut ended, mut runs) = (BTreeSet::new(), 0, 0);
    loop {
        let mut host = Ways::new(&mut chosen);
        match oracle::run(program, entry, arguments.to_vec(), &mut host, &config).end {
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
        if !chosen.next() {
            break;
        }
    }
    assert!(ended > 0 || !said.is_empty(), "no run ends\n{code}");
    said
}
