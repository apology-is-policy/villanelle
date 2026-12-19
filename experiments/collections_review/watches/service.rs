// Compare the cost of withdrawing from every watch after one selection.
// Number clients and tubes from zero. The words below the number of
// tubes are deliveries, the rest name a client to withdraw.
#[derive(Clone, Copy)]
struct Plan {
    clients: usize,
    tubes: usize,
    fan: usize,
    shared: bool,
}

impl Plan {
    fn tube(self, client: usize, rank: usize) -> usize {
        match (self.shared, rank) {
            (false, _) => (client + rank) % self.tubes,
            (true, 0) => 0,
            (true, _) => 1 + (client + rank - 1) % (self.tubes - 1),
        }
    }
}

fn fold(sum: u64, x: usize) -> u64 {
    sum.wrapping_mul(257).wrapping_add(x as u64)
}

fn choose(cursor: &mut usize, len: usize) -> Option<usize> {
    let at = cursor.checked_rem(len)?;
    *cursor = at + 1;
    Some(at)
}

trait Waiting: Default {
    type Watch;
    fn watch(tube: usize) -> Self::Watch;
    fn register(tubes: &mut [Self], client: usize, watches: &mut [Self::Watch]);
    fn depart(tubes: &mut [Self], clients: &mut [Vec<Self::Watch>], word: usize) -> Option<usize>;
    fn observe(&self, index: usize, clients: &[Vec<Self::Watch>], total: u64) -> Option<u64>;
}

struct State<Q: Waiting> {
    tubes: Vec<Q>,
    clients: Vec<Vec<Q::Watch>>,
}

impl<Q: Waiting> State<Q> {
    fn build(p: Plan) -> Option<Self> {
        if p.clients > 8192
            || p.tubes > 512
            || p.clients < p.tubes
            || !(1..=p.tubes.min(8)).contains(&p.fan)
            || (p.shared && p.fan == 1 && p.tubes > 1)
        {
            return None;
        }
        let mut tubes = Vec::new();
        for _ in 0..p.tubes {
            tubes.push(Q::default());
        }
        let mut clients = Vec::new();
        for client in 0..p.clients {
            let mut watches = Vec::new();
            for rank in 0..p.fan {
                watches.push(Q::watch(p.tube(client, rank)));
            }
            Q::register(&mut tubes, client, &mut watches);
            clients.push(watches);
        }
        Some(Self { tubes, clients })
    }

    fn cycle(&mut self, words: &[u32]) -> Option<u64> {
        let mut sum = 0;
        for &word in words {
            let client = Q::depart(&mut self.tubes, &mut self.clients, word as usize)?;
            Q::register(&mut self.tubes, client, &mut self.clients[client]);
            sum = fold(sum, client + 1);
        }
        Some(sum)
    }

    fn finish(self, mut total: u64) -> Option<u64> {
        for (index, tube) in self.tubes.iter().enumerate() {
            total = tube.observe(index, &self.clients, total)?;
        }
        Some(total)
    }
}

trait Positions: Default {
    fn place(&mut self, client: usize, at: usize);
    fn find(&self, client: usize, line: &[usize]) -> Option<usize>;
    fn valid(&self, client: usize, at: usize) -> bool;
}

impl Positions for () {
    fn place(&mut self, _: usize, _: usize) {}
    fn find(&self, client: usize, line: &[usize]) -> Option<usize> {
        line.iter().position(|&id| id == client)
    }
    fn valid(&self, _: usize, _: usize) -> bool {
        true
    }
}

impl Positions for Vec<usize> {
    fn place(&mut self, client: usize, at: usize) {
        while self.len() <= client {
            self.push(usize::MAX);
        }
        self[client] = at;
    }
    fn find(&self, client: usize, line: &[usize]) -> Option<usize> {
        let &at = self.get(client)?;
        (line.get(at) == Some(&client)).then_some(at)
    }
    fn valid(&self, client: usize, at: usize) -> bool {
        self.get(client) == Some(&at)
    }
}

#[derive(Default)]
struct Line<P> {
    line: Vec<usize>,
    cursor: usize,
    places: P,
}

impl<P: Positions> Line<P> {
    fn erase(&mut self, at: usize) -> usize {
        let client = self.line.swap_remove(at);
        self.places.place(client, usize::MAX);
        if let Some(&moved) = self.line.get(at) {
            self.places.place(moved, at);
        }
        client
    }
}

impl<P: Positions> Waiting for Line<P> {
    type Watch = usize;
    fn watch(tube: usize) -> usize {
        tube
    }
    fn register(tubes: &mut [Self], client: usize, watches: &mut [usize]) {
        for &i in watches.iter() {
            let t = &mut tubes[i];
            t.places.place(client, t.line.len());
            t.line.push(client);
        }
    }
    fn depart(tubes: &mut [Self], clients: &mut [Vec<usize>], word: usize) -> Option<usize> {
        let client = if let Some(t) = tubes.get_mut(word) {
            let at = choose(&mut t.cursor, t.line.len())?;
            t.erase(at)
        } else {
            word - tubes.len()
        };
        for &i in clients.get(client)? {
            if i != word {
                let t = &mut tubes[i];
                let at = t.places.find(client, &t.line)?;
                t.erase(at);
            }
        }
        Some(client)
    }
    fn observe(&self, _: usize, _: &[Vec<usize>], total: u64) -> Option<u64> {
        let mut sum = fold(fold(total, self.cursor), self.line.len());
        for (at, &client) in self.line.iter().enumerate() {
            if !self.places.valid(client, at) {
                return None;
            }
            sum = fold(sum, client + 1);
        }
        Some(sum)
    }
}

#[derive(Default)]
struct Linked {
    line: Vec<(usize, usize)>,
    cursor: usize,
}

#[derive(Clone, Copy)]
struct Watch {
    tube: usize,
    at: usize,
}

impl Waiting for Linked {
    type Watch = Watch;
    fn watch(tube: usize) -> Watch {
        Watch {
            tube,
            at: usize::MAX,
        }
    }
    fn register(tubes: &mut [Self], client: usize, watches: &mut [Watch]) {
        for (rank, w) in watches.iter_mut().enumerate() {
            let line = &mut tubes[w.tube].line;
            w.at = line.len();
            line.push((client, rank));
        }
    }
    fn depart(tubes: &mut [Self], clients: &mut [Vec<Watch>], word: usize) -> Option<usize> {
        let client = if let Some(t) = tubes.get_mut(word) {
            let at = choose(&mut t.cursor, t.line.len())?;
            t.line[at].0
        } else {
            word - tubes.len()
        };
        for rank in 0..clients.get(client)?.len() {
            let Watch { tube, at } = clients[client][rank];
            let line = &mut tubes.get_mut(tube)?.line;
            if *line.get(at)? != (client, rank) {
                return None;
            }
            line.swap_remove(at);
            if let Some(&(moved, ordinal)) = line.get(at) {
                let old = clients.get_mut(moved)?.get_mut(ordinal)?;
                if old.tube != tube || old.at != line.len() {
                    return None;
                }
                old.at = at;
            }
            clients[client][rank].at = usize::MAX;
        }
        Some(client)
    }
    fn observe(&self, index: usize, clients: &[Vec<Watch>], total: u64) -> Option<u64> {
        let mut sum = fold(fold(total, self.cursor), self.line.len());
        for (at, &(client, rank)) in self.line.iter().enumerate() {
            let w = clients.get(client)?.get(rank)?;
            if w.tube != index || w.at != at {
                return None;
            }
            sum = fold(sum, client + 1);
        }
        Some(sum)
    }
}

type Scan = Line<()>;
type Direct = Line<Vec<usize>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn play<Q: Waiting>(plan: Plan, words: &[u32]) -> Option<u64> {
        let mut state = State::<Q>::build(plan)?;
        let digest = state.cycle(words)?;
        state.finish(digest)
    }

    #[test]
    fn equal_clients_and_final_orders() {
        let mut count = 0;
        for text in include_str!("line.rails").lines() {
            let Some(case) = text.strip_prefix("//! run play(") else {
                continue;
            };
            let (params, rest) = case.split_once(", [").unwrap();
            let (input, outcome) = rest.split_once("]) => done ").unwrap();
            let mut fields = params.split(", ");
            let plan = Plan {
                clients: fields.next().unwrap().parse().unwrap(),
                tubes: fields.next().unwrap().parse().unwrap(),
                fan: fields.next().unwrap().parse().unwrap(),
                shared: fields.next().unwrap().parse().unwrap(),
            };
            assert!(fields.next().is_none());
            let words: Vec<_> = input
                .split(", ")
                .filter(|s| !s.is_empty())
                .map(|w| w.parse().unwrap())
                .collect();
            let expected = match outcome {
                "invalid {}" => None,
                _ => Some(
                    outcome
                        .strip_prefix("done {")
                        .unwrap()
                        .strip_suffix('}')
                        .unwrap()
                        .parse()
                        .unwrap(),
                ),
            };
            assert_eq!(play::<Scan>(plan, &words), expected, "{text}");
            assert_eq!(play::<Direct>(plan, &words), expected, "{text}");
            assert_eq!(play::<Linked>(plan, &words), expected, "{text}");
            count += 1;
        }
        assert_eq!(count, 68);
    }

    #[test]
    fn while_the_client_is_absent() {
        let plan = Plan {
            clients: 4,
            tubes: 2,
            fan: 2,
            shared: true,
        };
        let mut direct = State::<Direct>::build(plan).unwrap();
        assert_eq!(
            Direct::depart(&mut direct.tubes, &mut direct.clients, 3),
            Some(1)
        );
        for q in &direct.tubes {
            assert_eq!(q.line, [0, 3, 2]);
            assert_eq!(q.places, [0, usize::MAX, 2, 1]);
        }
        direct.tubes[1].places[0] = 2;
        assert_eq!(
            Direct::depart(&mut direct.tubes, &mut direct.clients, 2),
            None
        );

        let mut linked = State::<Linked>::build(plan).unwrap();
        assert_eq!(
            Linked::depart(&mut linked.tubes, &mut linked.clients, 3),
            Some(1)
        );
        for w in &linked.clients[1] {
            assert_eq!(w.at, usize::MAX);
        }
        for w in &linked.clients[3] {
            assert_eq!(w.at, 1);
        }
        for damage in 0..5 {
            let mut state = State::<Linked>::build(plan).unwrap();
            match damage {
                0 => state.tubes[0].line[1].1 = 1,
                1 => state.clients[3][0].at = 1,
                2 => state.clients[3][1].tube = 0,
                3 => state.clients[1][1].at = usize::MAX,
                _ => state.tubes[1].line[3].0 = 4,
            }
            assert_eq!(
                Linked::depart(&mut state.tubes, &mut state.clients, 3),
                None
            );
        }
    }
}

#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{hint::black_box, time::Instant};

#[cfg(allocation_counts)]
fn counts(f: impl Fn() -> u64) -> (u64, usize, usize, usize) {
    let (sum, calls, peak, requested) = allocations::measure_requests(&f);
    assert_eq!(
        allocations::measure(f),
        (sum, calls, peak),
        "allocation counts changed"
    );
    (sum, calls, peak, requested)
}

#[cfg(not(allocation_counts))]
fn counts(f: impl Fn() -> u64) -> (u64, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn measure<Q: Waiting>(p: Plan, words: &[u32], full: bool, repetitions: usize) {
    let build = || State::<Q>::build(black_box(p)).expect("invalid event");
    let step = |q: &mut State<Q>| q.cycle(black_box(words)).expect("invalid event");
    let all = || {
        let mut q = build();
        let digest = step(&mut q);
        q.finish(digest).expect("invalid event")
    };
    let (first, calls, peak, requested) = if full {
        counts(all)
    } else {
        // Count only the cycle. Check the same trace again from a fresh state.
        let mut q = build();
        #[cfg(allocation_counts)]
        let (digest, calls, peak, requested) = allocations::measure_requests(|| step(&mut q));
        #[cfg(not(allocation_counts))]
        let (digest, calls, peak, requested) = (step(&mut q), 0, 0, 0);
        let value = q.finish(digest).expect("invalid event");
        assert_eq!(value, all());
        (value, calls, peak, requested)
    };
    let mut total = 0u64;
    let mut nanos = 0u128;
    for _ in 0..repetitions {
        let value = if full {
            let start = Instant::now();
            let value = all();
            nanos += start.elapsed().as_nanos();
            value
        } else {
            let mut q = build();
            let start = Instant::now();
            let digest = step(&mut q);
            nanos += start.elapsed().as_nanos();
            q.finish(digest).expect("invalid event")
        };
        assert_eq!(first, value);
        total = total.wrapping_add(value);
    }
    let elapsed = nanos as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{requested},0,{first},{total}");
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    assert_eq!(args.len(), 8);
    let p = Plan {
        clients: args[1].parse().unwrap(),
        tubes: args[2].parse().unwrap(),
        fan: args[3].parse().unwrap(),
        shared: match args[4].as_str() {
            "0" => false,
            "1" => true,
            _ => panic!("unknown shape"),
        },
    };
    let full = match args[5].as_str() {
        "cycle" => false,
        "full" => true,
        _ => panic!("unknown phase"),
    };
    let bytes = std::fs::read(&args[6]).unwrap();
    assert_eq!(bytes.len() % 4, 0);
    let words: Vec<_> = bytes
        .chunks_exact(4)
        .map(|w| u32::from_le_bytes(w.try_into().unwrap()))
        .collect();
    let repetitions: u32 = args[7].parse().unwrap();
    assert!(repetitions > 0);
    (match args[0].as_str() {
        "scan" => measure::<Scan>,
        "direct" => measure::<Direct>,
        "linked" => measure::<Linked>,
        _ => panic!("unknown layout"),
    })(p, &words, full, repetitions as usize);
}
