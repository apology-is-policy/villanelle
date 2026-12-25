//! The heap of the library keeps the least item first and the place of every item whose slot has one.
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use villanelle_v2::rng::Rng;
use villanelle_v2::{check, codegen, load_surface_file_with_templates, script, surface};

const SOURCE: &str = include_str!("library_support/heap.rails");
const FILE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/library_support/heap.rails"
);

/// The place of a slot whose item is in no heap: `usize.max` in the module.
const NOWHERE: usize = usize::MAX;

/// The ways through the module that the runs of the first test must take.
const WAYS: [&str; 21] = [
    "rose",
    "rose to the first place",
    "met an equal parent",
    "sank",
    "sank to a leaf",
    "chose the right child",
    "met equal children",
    "met an equal child",
    "had one child",
    "left a slot with no place",
    "removed the last",
    "rose after a removal",
    "sank after a removal",
    "stayed after a removal",
    "removed by its slot",
    "asked for a slot past the places",
    "asked for a slot in no heap",
    "found a place past the end of this heap",
    "found another item at the place",
    "took from an empty heap",
    "moved to the other heap",
];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Job {
    pri: u32,
    id: u64,
    slot: usize,
}

#[derive(Clone, Copy, Debug)]
struct Step {
    kind: u8,
    second: bool,
    pri: u32,
    at: usize,
}

/// The module's algorithm written again, with the same comparisons in the
/// same order, so that the order of a heap and every place are foretold
/// exactly. It moves an item by exchanges, where the module holds the item
/// and writes it into the place that was left. What it gives is held against `members` and
/// `audit` below, which know nothing of it.
struct Model {
    ids: bool,
    places: Vec<usize>,
    ways: BTreeMap<&'static str, usize>,
}

impl Model {
    fn took(&mut self, way: &'static str) {
        assert!(WAYS.contains(&way), "{way}");
        *self.ways.entry(way).or_default() += 1;
    }

    fn compare(&self, left: &Job, right: &Job) -> Ordering {
        let by_priority = left.pri.cmp(&right.pri);
        if self.ids {
            by_priority.then(left.id.cmp(&right.id))
        } else {
            by_priority
        }
    }

    fn note(&mut self, heap: &[Job], index: usize) {
        match self.places.get_mut(heap[index].slot) {
            Some(place) => *place = index,
            None => self.took("left a slot with no place"),
        }
    }

    /// True where the item at `start` moved.
    fn rise(&mut self, heap: &mut [Job], start: usize) -> bool {
        let mut k = start;
        while k > 0 {
            let parent = (k - 1) / 2;
            match self.compare(&heap[k], &heap[parent]) {
                Ordering::Less => {}
                Ordering::Equal => {
                    self.took("met an equal parent");
                    break;
                }
                Ordering::Greater => break,
            }
            heap.swap(k, parent);
            self.note(heap, k);
            self.took("rose");
            k = parent;
        }
        if k == 0 && start > 0 {
            self.took("rose to the first place");
        }
        self.note(heap, k);
        k != start
    }

    /// True where the item at `start` moved.
    fn sink(&mut self, heap: &mut [Job], start: usize) -> bool {
        let mut k = start;
        loop {
            let left = k + k + 1;
            if left >= heap.len() {
                if k != start {
                    self.took("sank to a leaf");
                }
                break;
            }
            let right = left + 1;
            let mut child = left;
            if right < heap.len() {
                match self.compare(&heap[right], &heap[left]) {
                    Ordering::Less => {
                        child = right;
                        self.took("chose the right child");
                    }
                    Ordering::Equal => self.took("met equal children"),
                    Ordering::Greater => {}
                }
            } else {
                self.took("had one child");
            }
            match self.compare(&heap[child], &heap[k]) {
                Ordering::Less => {}
                Ordering::Equal => {
                    self.took("met an equal child");
                    break;
                }
                Ordering::Greater => break,
            }
            heap.swap(k, child);
            self.note(heap, k);
            self.took("sank");
            k = child;
        }
        self.note(heap, k);
        k != start
    }

    fn insert(&mut self, heap: &mut Vec<Job>, value: Job) {
        heap.push(value);
        let last = heap.len() - 1;
        self.rise(heap, last);
    }

    fn remove_at(&mut self, heap: &mut Vec<Job>, index: usize) -> Job {
        let value = heap.swap_remove(index);
        if let Some(place) = self.places.get_mut(value.slot) {
            *place = NOWHERE;
        }
        if index == heap.len() {
            self.took("removed the last");
            return value;
        }
        let rose = self.rise(heap, index);
        let sank = self.sink(heap, index);
        self.took(match (rose, sank) {
            // The parent that came down was not after the item removed, so
            // it is not after the children of that item.
            (true, true) => panic!("an item sank where another had risen"),
            (true, false) => "rose after a removal",
            (false, true) => "sank after a removal",
            (false, false) => "stayed after a removal",
        });
        value
    }

    fn remove(&mut self, heap: &mut Vec<Job>, slot: usize) -> Option<Job> {
        let Some(&index) = self.places.get(slot) else {
            self.took("asked for a slot past the places");
            return None;
        };
        if index >= heap.len() {
            self.took(if index == NOWHERE {
                "asked for a slot in no heap"
            } else {
                "found a place past the end of this heap"
            });
            return None;
        }
        if heap[index].slot != slot {
            self.took("found another item at the place");
            return None;
        }
        self.took("removed by its slot");
        Some(self.remove_at(heap, index))
    }

    fn pop_least(&mut self, heap: &mut Vec<Job>) -> Option<Job> {
        if heap.is_empty() {
            self.took("took from an empty heap");
            return None;
        }
        Some(self.remove_at(heap, 0))
    }
}

/// Two heaps that share their places, as `play` of the support file keeps
/// them, and beside them what each heap holds as a set ordered by priority
/// and id, which is kept with no heap.
struct Play {
    model: Model,
    heaps: [Vec<Job>; 2],
    members: [BTreeSet<(u32, u64)>; 2],
    inserted: BTreeMap<usize, u32>,
    taken: Vec<u64>,
}

impl Play {
    fn new(tracked: usize, ids: bool) -> Play {
        Play {
            model: Model {
                ids,
                places: vec![NOWHERE; tracked],
                ways: BTreeMap::new(),
            },
            heaps: [Vec::new(), Vec::new()],
            members: [BTreeSet::new(), BTreeSet::new()],
            inserted: BTreeMap::new(),
            taken: Vec::new(),
        }
    }

    /// The job taken is one of the least priority, and of the least id
    /// among them where the rule reads the ids.
    fn least(&self, heap: usize, got: Option<Job>) {
        match (got, self.members[heap].first()) {
            (None, None) => {}
            (Some(job), Some(&(pri, id))) => {
                assert_eq!(job.pri, pri);
                assert!(!self.model.ids || job.id == id);
                assert!(self.members[heap].contains(&(job.pri, job.id)));
            }
            (got, least) => panic!("took {got:?} where the least is {least:?}"),
        }
    }

    fn step(&mut self, step: Step, i: usize) {
        let (here, there) = if step.second { (1, 0) } else { (0, 1) };
        let got = match step.kind {
            0 => {
                let job = Job {
                    pri: step.pri,
                    id: i as u64,
                    slot: i,
                };
                self.model.insert(&mut self.heaps[here], job);
                assert!(self.members[here].insert((job.pri, job.id)));
                self.inserted.insert(i, job.pri);
                self.audit();
                return;
            }
            1 => {
                let got = self.model.pop_least(&mut self.heaps[here]);
                self.least(here, got);
                got
            }
            2 => {
                let got = self.model.remove(&mut self.heaps[here], step.at);
                // The job whose slot it is, where its slot has a place and
                // this heap holds it.
                let held = self.inserted.get(&step.at).is_some_and(|&pri| {
                    step.at < self.model.places.len()
                        && self.members[here].contains(&(pri, step.at as u64))
                });
                assert_eq!(got.map(|job| job.slot), held.then_some(step.at));
                got
            }
            3 => (step.at < self.heaps[here].len())
                .then(|| self.model.remove_at(&mut self.heaps[here], step.at)),
            _ => {
                let got = self.model.pop_least(&mut self.heaps[here]);
                self.least(here, got);
                if let Some(job) = got {
                    self.model.insert(&mut self.heaps[there], job);
                    assert!(self.members[there].insert((job.pri, job.id)));
                    self.model.took("moved to the other heap");
                }
                got
            }
        };
        if let Some(job) = got {
            assert!(self.members[here].remove(&(job.pri, job.id)));
        }
        self.taken.push(got.map_or(u64::MAX, |job| job.id));
        self.audit();
    }

    /// Each heap holds its members and no other job, no job is before its
    /// parent, and the places are those of the jobs whose slot has one.
    fn audit(&self) {
        let mut placed = 0;
        for (heap, members) in self.heaps.iter().zip(&self.members) {
            let mut held: Vec<_> = heap.iter().map(|job| (job.pri, job.id)).collect();
            held.sort_unstable();
            assert!(held.iter().eq(members), "{held:?} and {members:?}");
            for (index, job) in heap.iter().enumerate() {
                if index > 0 {
                    let parent = &heap[(index - 1) / 2];
                    assert_ne!(self.model.compare(job, parent), Ordering::Less);
                }
                if let Some(&place) = self.model.places.get(job.slot) {
                    assert_eq!(place, index);
                    placed += 1;
                }
            }
        }
        let kept = self.model.places.iter().filter(|&&place| place != NOWHERE);
        assert_eq!(kept.count(), placed);
    }

    fn end(&self, steps: usize) -> String {
        let list = |items: &mut dyn Iterator<Item = String>| items.collect::<Vec<_>>().join(", ");
        let ids = |heap: &Vec<Job>| list(&mut heap.iter().map(|job| job.id.to_string()));
        let kept = self.model.places.iter().map(|&place| {
            if place == NOWHERE {
                steps.to_string()
            } else {
                place.to_string()
            }
        });
        format!(
            "done played {{[{}], [{}], [{}], [{}]}}",
            list(&mut self.taken.iter().map(u64::to_string)),
            ids(&self.heaps[0]),
            ids(&self.heaps[1]),
            list(&mut { kept })
        )
    }
}

fn call(steps: &[Step], tracked: usize, ids: bool) -> String {
    let steps: Vec<_> = steps
        .iter()
        .map(|s| format!("step {{{}, {}, {}, {}}}", s.kind, s.second, s.pri, s.at))
        .collect();
    format!("play([{}], {tracked}, {ids})", steps.join(", "))
}

/// Steps drawn with the model beside them, so that a removal can aim at an
/// index within a heap and at the slot of a job inserted before.
fn drawn(rng: &mut Rng, count: usize, span: u64, inserts: u64, tracked: usize) -> Vec<Step> {
    let mut play = Play::new(tracked, true);
    let mut steps = Vec::new();
    for i in 0..count {
        let second = rng.chance(1, 3);
        let kind = match rng.below(20) {
            drawn if drawn < inserts => 0,
            drawn => 1 + ((drawn - inserts) % 4) as u8,
        };
        let at = match kind {
            2 if rng.chance(1, 8) => count + rng.index(3),
            2 => rng.index(i + 1),
            3 => rng.index(play.heaps[usize::from(second)].len() + 2),
            _ => 0,
        };
        let step = Step {
            kind,
            second,
            pri: rng.below(span) as u32,
            at,
        };
        play.step(step, i);
        steps.push(step);
    }
    steps
}

/// The runs of the first test: the calls of `play` with the end that the
/// model foretells for each, and how often they took each way.
fn runs() -> (Vec<(String, String)>, BTreeMap<&'static str, usize>) {
    let mut runs = Vec::new();
    let mut ways = BTreeMap::new();
    let mut rng = Rng::new(0x6865_6170);
    for seed in 0..6 {
        for span in [1, 3, 1000] {
            for inserts in [8, 13] {
                for share in [0, 1, 2] {
                    let count = 12 + rng.index(37);
                    let tracked = count * share / 2;
                    let steps = drawn(&mut rng.fork(), count, span, inserts, tracked);
                    let ids = (seed + share) % 2 == 0;
                    let mut play = Play::new(tracked, ids);
                    for (i, &step) in steps.iter().enumerate() {
                        play.step(step, i);
                    }
                    for (way, times) in &play.model.ways {
                        *ways.entry(*way).or_default() += times;
                    }
                    runs.push((call(&steps, tracked, ids), play.end(count)));
                }
            }
        }
    }
    (runs, ways)
}

fn elaborate(source: &str) -> surface::Elaborated {
    surface::elaborate_with_files(FILE, &mut |path| {
        if path == FILE {
            Ok(source.to_owned())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
    .unwrap()
}

#[test]
fn two_heaps_that_share_their_places_keep_the_order_and_every_place() {
    let (runs, ways) = runs();
    for way in WAYS {
        assert!(ways.get(way).is_some_and(|&times| times > 0), "{way}");
    }
    let mut cases = String::new();
    for (call, end) in &runs {
        writeln!(cases, "//! run {call} => {end}").unwrap();
    }
    let report = script::check_surface_entry(FILE, &format!("{SOURCE}\n{cases}"));
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(runs.len(), 108);
    assert_eq!((report.runs, report.compared), (111, 111));
    let (typed, template) = load_surface_file_with_templates(FILE).unwrap();
    for program in [&typed, &template.unwrap()] {
        check::check(program).unwrap().revalidate().unwrap();
    }
    let core = surface::elaborate_file(FILE)
        .unwrap()
        .closed_program()
        .unwrap()
        .print();
    let (_, native) = script::native_runs(&format!("{core}\n{cases}")).unwrap();
    for bits in [32, 64] {
        for opt in [0, 2] {
            let actual = codegen::run_native_batch(&typed, &native, bits, opt).unwrap();
            assert_eq!(actual.len(), runs.len());
            for ((end, trace), (call, want)) in actual.iter().zip(&runs) {
                assert_eq!(&end.to_string(), want, "usize {bits} -O{opt}: {call}");
                assert!(trace.is_empty());
            }
        }
    }
}

/// The support file with one line taken out, and without its own runs
/// and the directive that asks for the checker.
fn without(line: &str) -> String {
    let (program, _) = SOURCE.split_once("//! check\n").unwrap();
    let wrong = program.replace(line, "");
    assert_ne!(wrong, program);
    wrong
}

/// The run gets stuck in `control` as `stuck` says, and the checker
/// rejects that control by `clause`.
fn stuck_and_rejected(wrong: &str, run: &str, stuck: &str, control: &str, clause: &str) {
    let source = format!("{wrong}\n//! run {run} => stuck {stuck}\n");
    let report = script::check_surface_entry(FILE, &source);
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!(report.runs, 1);
    assert!(
        report.stuck_in.contains_key(control),
        "{:?}",
        report.stuck_in
    );
    let error = check::check(&elaborate(wrong).resolve().unwrap()).unwrap_err();
    assert_eq!((error.control.as_str(), error.clause), (control, clause));
}

#[test]
fn remove_at_asks_for_an_index_within_the_heap() {
    let wrong = without("│ ┆ ? s.at ≥ len(queue) → ■ took {u64.max}\n");
    let insert = "step {0, false, 5, 0}";
    let within = format!("play([{insert}, step {{3, false, 0, 0}}], 1, true)");
    let report = script::check_surface_entry(
        FILE,
        &format!("{wrong}\n//! run {within} => done played {{[0], [], [], [2]}}\n"),
    );
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert_eq!((report.runs, report.compared), (1, 1));
    let past = format!("play([{insert}, step {{3, false, 0, 1}}], 1, true)");
    stuck_and_rejected(&wrong, &past, "X7 E-Call", "act", "P3");
}

#[test]
fn a_caller_knows_the_lengths_only_from_what_the_module_ensures() {
    // The whole file, with `lengths` as it is written, is checked and run
    // in the first test. With one insertion less the index that
    // `remove_at` is given may be past the end.
    let wrong = without("│ Δ heap.insert(~queue, ~places, rule, job {a, 2, 2}): inserted\n");
    stuck_and_rejected(&wrong, "lengths(4, 2, 0)", "X7 E-Call", "lengths", "P3");

    // With one removal less two jobs may be left at the end, where the
    // slot asked for is in no heap.
    let wrong = without("│ Δ heap.remove_at(~queue, ~places, rule, 1): removed {second}\n");
    stuck_and_rejected(
        &wrong,
        "lengths(4, 2, 5)",
        "X6 E-Impossible",
        "lengths",
        "P6",
    );

    // With no insertion the heap is empty where a job is taken.
    let mut wrong = without("│ Δ heap.insert(~queue, ~places, rule, job {a, 0, 0}): inserted\n");
    for line in [
        "│ Δ heap.insert(~queue, ~places, rule, job {b, 1, 1}): inserted\n",
        "│ Δ heap.insert(~queue, ~places, rule, job {a, 2, 2}): inserted\n",
        "│ Δ heap.remove_at(~queue, ~places, rule, 1): removed {second}\n",
    ] {
        assert!(wrong.contains(line));
        wrong = wrong.replace(line, "");
    }
    stuck_and_rejected(
        &wrong,
        "lengths(4, 2, 0)",
        "X6 E-Impossible",
        "lengths",
        "P6",
    );
}

/// The heap holds the item that moves in a name while the others make way
/// for it, so an item is `copy`: a struct that is not is refused where the
/// rule names it as its item, before anything is checked.
#[test]
fn an_item_is_copy() {
    let wrong = SOURCE.replace("\ncopy struct job {", "\nstruct job {");
    assert_ne!(wrong, SOURCE);
    let error = surface::elaborate_with_files(FILE, &mut |path| {
        if path == FILE {
            Ok(wrong.clone())
        } else {
            std::fs::read_to_string(path).map_err(|error| error.to_string())
        }
    })
    .unwrap_err();
    let line = 1 + SOURCE[..SOURCE.find("type item := job").unwrap()]
        .matches('\n')
        .count();
    assert_eq!(
        (error.line as usize, error.clause),
        (line, "U29"),
        "{error}"
    );
}
