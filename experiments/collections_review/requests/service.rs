//! Same owners, one held deadline per request and two ends of a
//! single-threaded channel. The worker keeps the receiver throughout.
use std::{cell::Cell, hint::black_box, rc::Rc, time::Instant};

type Reply = (String, Vec<u8>, usize, usize, usize);
type Answer = Rc<Cell<Option<Option<Reply>>>>;
type Totals = (u64, u64);
struct Sender(Answer);

fn pair() -> (Sender, Answer) {
    let a = Rc::new(Cell::new(None));
    (Sender(Rc::clone(&a)), a)
}

impl Sender {
    fn send(self) -> Option<()> {
        if Rc::strong_count(&self.0) != 2 {
            return None;
        }
        self.0.set(Some(Some((String::new(), Vec::new(), 0, 0, 0))));
        Some(())
    }

    fn abandon(self) {
        self.0.set(Some(None));
    }
}

struct Book {
    owner: u64,
    head: usize,
    due: Vec<(i64, u64, usize)>,
    next: u64,
}

struct Entry {
    book: Book,
    // A worker can collect either a waiting sender or a finished
    // request (sent until a deadline, or closed for another reason).
    state: Result<Sender, Result<i64, u8>>,
}

impl Entry {
    fn new(client: usize) -> (Self, Answer) {
        let (sender, answer) = pair();
        let book = Book {
            owner: client as u64 + 1,
            head: client,
            due: vec![(17, 0, client)],
            next: 1,
        };
        (
            Self {
                book,
                state: Ok(sender),
            },
            answer,
        )
    }

    fn parts(self, client: usize) -> Option<(Book, Sender)> {
        let book = self.book;
        (book.owner == client as u64 + 1
            && book.head == client
            && book.due == [(17, 0, client)]
            && book.next == 1)
            .then_some((book, self.state.ok()?))
    }

    fn finish(self, client: usize) -> Option<u64> {
        let (book, sender) = self.parts(client)?;
        sender.send()?;
        Some(book.owner)
    }
}

#[derive(Clone, Copy)]
struct Plan {
    clients: usize,
    active: usize,
    stride: usize,
    mode: u8,
}

impl Plan {
    fn new(n: usize, active: usize, mode: u8) -> Option<Self> {
        if active == 0 || active > n || n > 65536 || n % active != 0 || mode > 2 {
            return None;
        }
        Some(Self {
            clients: n,
            active,
            stride: n / active,
            mode,
        })
    }

    fn index(self, client: usize) -> Option<usize> {
        (client < self.clients && client % self.stride == self.stride - 1)
            .then(|| client / self.stride)
    }
}

trait Table: Default {
    fn append(&mut self, value: Option<Entry>);
    fn remove(&mut self, client: usize) -> Option<Entry>;
    fn put(&mut self, client: usize, value: Entry);
    fn close(self, p: Plan) -> Option<u64>;
}

fn close<T>(slots: Vec<Option<T>>, p: Plan, unpack: impl Fn(T) -> Entry) -> Option<u64> {
    if slots.len() != p.clients {
        return None;
    }
    let mut total = 0;
    for (client, value) in slots.into_iter().enumerate() {
        match (value, p.index(client)) {
            (None, None) => {}
            (Some(item), Some(_)) => total += unpack(item).finish(client)?,
            _ => return None,
        }
    }
    Some(total)
}

#[derive(Default)]
struct Direct(Vec<Option<Entry>>);

impl Table for Direct {
    fn append(&mut self, value: Option<Entry>) {
        self.0.push(value);
    }
    fn remove(&mut self, client: usize) -> Option<Entry> {
        self.0.get_mut(client)?.take()
    }
    fn put(&mut self, client: usize, value: Entry) {
        self.0[client] = Some(value);
    }
    fn close(self, p: Plan) -> Option<u64> {
        close(self.0, p, |e| e)
    }
}

#[derive(Default)]
struct Boxed(Vec<Option<Box<Entry>>>);

impl Table for Boxed {
    fn append(&mut self, value: Option<Entry>) {
        self.0.push(value.map(Box::new));
    }
    fn remove(&mut self, client: usize) -> Option<Entry> {
        Some(*self.0.get_mut(client)?.take()?)
    }
    fn put(&mut self, client: usize, value: Entry) {
        self.0[client] = Some(Box::new(value));
    }
    fn close(self, p: Plan) -> Option<u64> {
        close(self.0, p, |e| *e)
    }
}

#[derive(Default)]
struct Packed {
    positions: Vec<usize>,
    rows: Vec<(usize, Entry)>,
}

impl Table for Packed {
    fn append(&mut self, value: Option<Entry>) {
        if let Some(item) = value {
            self.rows.push((self.positions.len(), item));
            self.positions.push(self.rows.len() - 1);
        } else {
            self.positions.push(usize::MAX);
        }
    }
    fn remove(&mut self, client: usize) -> Option<Entry> {
        let pos = *self.positions.get(client)?;
        let last = self.rows.last()?.0;
        if pos >= self.rows.len() || *self.positions.get(last)? != self.rows.len() - 1 {
            return None;
        }
        let (id, value) = self.rows.swap_remove(pos);
        self.positions[last] = pos;
        (id == client).then_some(value)
    }
    fn put(&mut self, client: usize, value: Entry) {
        self.positions[client] = self.rows.len();
        self.rows.push((client, value));
    }
    fn close(self, p: Plan) -> Option<u64> {
        if self.rows.len() != p.active || self.positions.len() != p.clients {
            return None;
        }
        for (i, &pos) in self.positions.iter().enumerate() {
            let valid = if p.index(i).is_some() {
                pos < p.active
            } else {
                pos == usize::MAX
            };
            if !valid {
                return None;
            }
        }
        let mut total = 0;
        for (pos, (client, value)) in self.rows.into_iter().enumerate() {
            if *self.positions.get(client)? != pos {
                return None;
            }
            total += value.finish(client)?;
        }
        Some(total)
    }
}

struct State<T> {
    table: T,
    answers: Vec<Answer>,
    plan: Plan,
}

impl<T: Table> State<T> {
    fn build(p: Plan) -> Self {
        let mut table = T::default();
        let mut answers = Vec::new();
        for client in 0..p.clients {
            table.append(p.index(client).map(|_| {
                let (entry, answer) = Entry::new(client);
                answers.push(answer);
                entry
            }));
        }
        Self {
            table,
            answers,
            plan: p,
        }
    }

    fn cycle(&mut self, words: &[u32]) -> Option<u64> {
        let mut sum = 0u64;
        for &word in words {
            let client = word as usize;
            let at = self.plan.index(client)?;
            let (book, sender) = self.table.remove(client)?.parts(client)?;
            sum = sum.wrapping_mul(257).wrapping_add(book.owner);
            let answer = self.answers.get_mut(at)?;
            let next = if self.plan.mode == 0 {
                sender
            } else {
                if self.plan.mode == 1 {
                    sender.abandon();
                } else {
                    sender.send()?;
                }
                let (g, f) = pair();
                *answer = f;
                g
            };
            self.table.put(
                client,
                Entry {
                    book,
                    state: Ok(next),
                },
            );
        }
        Some(sum)
    }

    fn close(self, digest: u64) -> Option<Totals> {
        let total = self.table.close(self.plan)?;
        (self.answers.len() == self.plan.active).then_some((digest, total))
    }
}

#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;

#[cfg(allocation_counts)]
fn counts(f: impl Fn() -> Totals) -> (Totals, usize, usize, usize) {
    let (sum, calls, peak, requested) = allocations::measure_requests(&f);
    assert_eq!(
        allocations::measure(f),
        (sum, calls, peak),
        "allocation counts changed"
    );
    (sum, calls, peak, requested)
}

#[cfg(not(allocation_counts))]
fn counts(f: impl Fn() -> Totals) -> (Totals, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn measure<T: Table>(
    n: usize,
    active: usize,
    mode: u8,
    words: &[u32],
    full: bool,
    repetitions: u32,
) {
    let build = || {
        State::<T>::build(
            Plan::new(black_box(n), black_box(active), black_box(mode)).expect("invalid event"),
        )
    };
    let step = |state: &mut State<T>| state.cycle(black_box(words)).expect("invalid event");
    let all = || {
        let mut state = build();
        let digest = step(&mut state);
        state.close(digest).expect("invalid event")
    };
    let (first, calls, peak, requested) = if full {
        counts(all)
    } else {
        let mut state = build();
        #[cfg(allocation_counts)]
        let (digest, calls, peak, requested) = allocations::measure_requests(|| step(&mut state));
        #[cfg(not(allocation_counts))]
        let (digest, calls, peak, requested) = (step(&mut state), 0, 0, 0);
        let value = state.close(digest).expect("invalid event");
        assert_eq!(all(), value);
        (value, calls, peak, requested)
    };
    let mut nanos = 0u128;
    let mut total = (0u64, 0u64);
    for _ in 0..repetitions {
        let value = if full {
            let start = Instant::now();
            let result = all();
            nanos += start.elapsed().as_nanos();
            result
        } else {
            let mut state = build();
            let start = Instant::now();
            let digest = step(&mut state);
            nanos += start.elapsed().as_nanos();
            state.close(digest).expect("invalid event")
        };
        assert_eq!(first, value);
        total.0 = total.0.wrapping_add(value.0);
        total.1 = total.1.wrapping_add(value.1);
    }
    let elapsed = nanos as f64 / f64::from(repetitions);
    println!(
        "{elapsed:.3},{calls},{peak},{requested},0,{},{},{},{}",
        first.0, first.1, total.0, total.1
    );
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 7);
    let n: u32 = args[1].parse().unwrap();
    let active: u32 = args[2].parse().unwrap();
    let mode: u8 = args[3].parse().unwrap();
    let full = match args[4].as_str() {
        "cycle" => false,
        "full" => true,
        _ => panic!("unknown phase"),
    };
    let bytes = std::fs::read(&args[5]).unwrap();
    assert_eq!(bytes.len() % 4, 0);
    let words: Vec<_> = bytes
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .collect();
    let repetitions: u32 = args[6].parse().unwrap();
    assert!(repetitions > 0);
    (match args[0].as_str() {
        "direct" => measure::<Direct>,
        "boxed" => measure::<Boxed>,
        "packed" => measure::<Packed>,
        _ => panic!("unknown layout"),
    })(n as usize, active as usize, mode, &words, full, repetitions);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ends() {
        let (g, a) = pair();
        assert_eq!(a.take(), None);
        g.abandon();
        assert_eq!(a.take(), Some(None));
        let (g, a) = pair();
        assert_eq!(g.send(), Some(()));
        assert_eq!(a.take(), Some(Some((String::new(), vec![], 0, 0, 0))));
        let (g, a) = pair();
        drop(a);
        assert!(g.send().is_none());
    }

    #[test]
    fn first_and_replacement() {
        for mode in 0..3 {
            let mut s = State::<Direct>::build(Plan::new(1, 1, mode).unwrap());
            let (g, spare) = pair();
            g.abandon();
            let original = std::mem::replace(&mut s.answers[0], spare);
            assert_eq!(s.cycle(&[0]), Some(1));
            let (g, spare) = pair();
            g.abandon();
            let replacement = std::mem::replace(&mut s.answers[0], spare);
            assert_eq!(s.close(1), Some((1, 1)));
            let sent = || Some(Some((String::new(), Vec::new(), 0, 0, 0)));
            assert_eq!(original.take(), if mode == 1 { Some(None) } else { sent() });
            assert_eq!(
                replacement.take(),
                if mode == 0 { Some(None) } else { sent() }
            );
        }
    }

    #[test]
    fn membership() {
        for (n, active, mode) in [
            (0, 0, 0),
            (1, 0, 0),
            (3, 2, 0),
            (2, 4, 1),
            (65537, 1, 1),
            (1, 1, 3),
        ] {
            assert!(Plan::new(n, active, mode).is_none());
        }
        let p = Plan::new(65536, 2, 2).unwrap();
        assert_eq!(p.index(0), None);
        assert_eq!(p.index(32767), Some(0));
        assert_eq!(p.index(65535), Some(1));
        assert_eq!(p.index(98303), None);
    }

    fn exercise<T: Table>() {
        for op in 0..3 {
            let p = Plan::new(4, 2, op).unwrap();
            let mut state = State::<T>::build(p);
            let old = Rc::downgrade(&state.answers[0]);
            let other = Rc::downgrade(&state.answers[1]);
            assert_eq!(state.cycle(&[1]), Some(2));
            assert_eq!(old.upgrade().is_some(), op == 0);
            assert!(other.upgrade().is_some());
            let digest = state.cycle(&[1, 3, 1]).unwrap();
            assert_eq!(state.close(digest), Some((133128, 6)));
            assert!(other.upgrade().is_none());
            for bad in [0, 2, 4, 5, u32::MAX] {
                assert_eq!(State::<T>::build(p).cycle(&[3, bad]), None);
            }
            let mut filled = State::<T>::build(Plan::new(8, 8, op).unwrap());
            let digest = filled.cycle(&[3, 7, 5, 0, 1, 4, 6, 2]).unwrap();
            assert_eq!(filled.close(digest), Some((298516463912322340, 36)));
        }
    }

    #[test]
    fn all_tables() {
        exercise::<Direct>();
        exercise::<Boxed>();
        exercise::<Packed>();
    }

    #[test]
    fn mismatched_records() {
        let p = Plan::new(8, 4, 0).unwrap();
        for damage in 0..12 {
            let mut state = State::<Packed>::build(p);
            let row = &mut state.table.rows[0].1;
            match damage {
                0 => row.book.owner = 1,
                1 => row.book.head = 0,
                2 => row.book.due[0].0 = 0,
                3 => row.book.due[0].1 = 1,
                4 => row.book.due[0].2 = 9,
                5 => row.book.next = 2,
                6 => row.state = Err(Ok(17)),
                7 => row.state = Err(Err(1)),
                8 => state.table.positions[7] = 0,
                9 => state.table.positions[0] = 2,
                10 => state.table.positions[1] = 1,
                _ => state.answers.clear(),
            }
            assert_eq!(state.close(0), None);
        }
    }
}
