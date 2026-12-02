// The Rust baseline of the coroutine specimens (the author's choice of
// 2 December 2026): sets.rails, host_fault.rails, cancellation.rails,
// fault.rails and nested-fault.rails as `async fn`s on a minimal single-threaded executor, with host operations
// that are futures answered by a script. It times REPETITIONS runs of one
// schedule, each a call through a function pointer hidden by `black_box`, as
// the C hosts time the compiled roots, and hashes each event as it happens,
// as they and measure.py hash it.
//
// The executor keeps the tasks that are ready in a FIFO queue. A host
// operation starts when its future is first polled and is pending until the
// executor finds no task ready: then the script chooses which pending
// operation completes (by its index in the order the operations started),
// answers it and wakes its task, as [E-Turn] of the core says. A task set
// owns its members: when it is dropped, the members still running are
// dropped with it, and a dropped future of a pending operation withdraws it,
// with no event. `cancel` marks each member and withdraws its pending
// operation if that operation is cancellable, which then answers
// `Cancelled`; a marked task that starts a cancellable operation gets
// `Cancelled` without the host being asked. A member of a set made by
// `Set::faulting` may fault: it leaves its set, and its fault wakes the
// owner, which takes it at the await where it waits (`unless_fault`), as
// [E-MemberFault] of the core delivers it. Spawned futures are 'static, so
// a reader gets the number of its handle where the Rails reader borrows the
// handle; the owner keeps the handle and closes it after the readers are
// delivered. The host's strings and bytes are static, as the C hosts give
// them, so nothing allocates them.
//
// Usage: coroutines SPECIMEN SCHEDULE REPETITIONS
#[cfg(allocation_counts)]
#[path = "../../ordered_maps/src/allocations.rs"]
mod allocations;
use std::{
    cell::RefCell,
    collections::VecDeque,
    future::Future,
    hint::black_box,
    pin::{pin, Pin},
    rc::Rc,
    task::{Context, Poll, RawWaker, RawWakerVTable, Waker},
    time::Instant,
};

// ---------------------------------------------------------------- executor

type Task = Pin<Box<dyn Future<Output = ()>>>;

/// Task 0 is the root of a run, polled where `block_on` keeps it; the
/// members of sets are 1 and up.
#[derive(Default)]
struct Executor {
    tasks: Vec<Option<Task>>,
    cancelled: Vec<bool>,
    queued: Vec<bool>,
    ready: VecDeque<usize>,
    current: usize,
}

thread_local! {
    static EXECUTOR: RefCell<Executor> = RefCell::new(Executor::default());
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn wake_task(id: usize) {
    EXECUTOR.with(|e| {
        let mut e = e.borrow_mut();
        if !e.queued[id] {
            e.queued[id] = true;
            e.ready.push_back(id);
        }
    });
}

const VTABLE: RawWakerVTable = RawWakerVTable::new(
    |data| RawWaker::new(data, &VTABLE),
    |data| wake_task(data as usize),
    |data| wake_task(data as usize),
    |_| {},
);

fn waker(id: usize) -> Waker {
    // SAFETY: the data is a task number, and the functions of VTABLE only
    // read it as one.
    unsafe { Waker::from_raw(RawWaker::new(id as *const (), &VTABLE)) }
}

fn current_task() -> usize {
    EXECUTOR.with(|e| e.borrow().current)
}

fn new_task(task: Task) -> usize {
    EXECUTOR.with(|e| {
        let mut e = e.borrow_mut();
        let id = e.tasks.len();
        e.tasks.push(Some(task));
        e.cancelled.push(false);
        e.queued.push(true);
        e.ready.push_back(id);
        id
    })
}

/// Runs `root` as task 0 until it is done.
fn block_on<T>(root: impl Future<Output = T>) -> T {
    EXECUTOR.with(|e| {
        let mut e = e.borrow_mut();
        e.tasks.clear();
        e.cancelled.clear();
        e.queued.clear();
        e.ready.clear();
        e.tasks.push(None);
        e.cancelled.push(false);
        e.queued.push(true);
        e.ready.push_back(0);
    });
    let mut root = pin!(root);
    let root_waker = waker(0);
    loop {
        let next = EXECUTOR.with(|e| {
            let mut e = e.borrow_mut();
            let id = e.ready.pop_front()?;
            e.queued[id] = false;
            e.current = id;
            Some((id, if id == 0 { None } else { e.tasks[id].take() }))
        });
        match next {
            Some((0, _)) => {
                if let Poll::Ready(value) =
                    root.as_mut().poll(&mut Context::from_waker(&root_waker))
                {
                    assert!(EXECUTOR.with(|e| e.borrow().tasks.iter().all(Option::is_none)));
                    return value;
                }
            }
            Some((id, Some(mut task))) => {
                let task_waker = waker(id);
                if task
                    .as_mut()
                    .poll(&mut Context::from_waker(&task_waker))
                    .is_pending()
                {
                    EXECUTOR.with(|e| e.borrow_mut().tasks[id] = Some(task));
                }
            }
            // A task woken after its set dropped it.
            Some((_, None)) => {}
            None => HOST.with(|h| h.borrow_mut().complete()),
        }
    }
}

// --------------------------------------------------------------- task sets

struct SetState<T, F> {
    members: Vec<usize>,
    done: VecDeque<T>,
    owner: Option<Waker>,
    /// `Faults` in a set whose members may fault, and nothing otherwise.
    faults: F,
}

/// The fault of a member that the owner has not taken yet, and the owner.
struct Faults {
    message: Option<&'static str>,
    owner: usize,
}

/// A task set: `next` gives the result of the member done first, or `None`
/// when no member is left.
struct Set<T, F = ()>(Rc<RefCell<SetState<T, F>>>);

impl<T: 'static> Set<T> {
    fn new() -> Self {
        Set(Rc::new(RefCell::new(SetState {
            members: Vec::new(),
            done: VecDeque::new(),
            owner: None,
            faults: (),
        })))
    }
}

impl<T: 'static> Set<T, Faults> {
    /// A set whose members may fault, owned by the task that makes it.
    fn faulting() -> Self {
        Set(Rc::new(RefCell::new(SetState {
            members: Vec::new(),
            done: VecDeque::new(),
            owner: None,
            faults: Faults {
                message: None,
                owner: current_task(),
            },
        })))
    }

    fn spawn_faulting(&self, member: impl Future<Output = Result<T, &'static str>> + 'static) {
        let state = Rc::clone(&self.0);
        let id = new_task(Box::pin(async move {
            let value = member.await;
            let mut state = state.borrow_mut();
            let id = current_task();
            state.members.retain(|&m| m != id);
            match value {
                Ok(value) => {
                    state.done.push_back(value);
                    if let Some(owner) = state.owner.take() {
                        owner.wake();
                    }
                }
                Err(message) => {
                    state.faults.message = Some(message);
                    wake_task(state.faults.owner);
                }
            }
        }));
        self.0.borrow_mut().members.push(id);
    }

    /// What `future` gives, unless a member of this set faults first: then
    /// the fault.
    async fn unless_fault<U>(&self, future: impl Future<Output = U>) -> Result<U, &'static str> {
        let mut future = pin!(future);
        std::future::poll_fn(|cx| {
            if let Some(message) = self.0.borrow_mut().faults.message.take() {
                return Poll::Ready(Err(message));
            }
            future.as_mut().poll(cx).map(Ok)
        })
        .await
    }
}

impl<T: 'static, F: 'static> Set<T, F> {
    fn spawn(&self, member: impl Future<Output = T> + 'static) {
        let state = Rc::clone(&self.0);
        let id = new_task(Box::pin(async move {
            let value = member.await;
            let mut state = state.borrow_mut();
            let id = current_task();
            state.members.retain(|&m| m != id);
            state.done.push_back(value);
            if let Some(owner) = state.owner.take() {
                owner.wake();
            }
        }));
        self.0.borrow_mut().members.push(id);
    }

    fn next(&self) -> impl Future<Output = Option<T>> + '_ {
        std::future::poll_fn(move |cx| {
            let mut state = self.0.borrow_mut();
            if let Some(value) = state.done.pop_front() {
                Poll::Ready(Some(value))
            } else if state.members.is_empty() {
                Poll::Ready(None)
            } else {
                state.owner = Some(cx.waker().clone());
                Poll::Pending
            }
        })
    }

    fn cancel(&self) {
        let count = self.0.borrow().members.len();
        for i in 0..count {
            let id = self.0.borrow().members[i];
            EXECUTOR.with(|e| e.borrow_mut().cancelled[id] = true);
            HOST.with(|h| h.borrow_mut().cancel(id));
        }
    }
}

impl<T, F> Drop for Set<T, F> {
    fn drop(&mut self) {
        let members = std::mem::take(&mut self.0.borrow_mut().members);
        for id in members {
            let task = EXECUTOR.with(|e| e.borrow_mut().tasks[id].take());
            drop(task);
        }
    }
}

// -------------------------------------------------------------------- host

#[derive(Clone, Copy)]
enum Op {
    Tick(&'static str),
    Pause,
    Receive(u32),
}

#[derive(Clone, Copy)]
enum Answer {
    Ticked(&'static str),
    Fault(&'static str),
    Data(&'static [u8]),
    Closed,
    Failed(u32),
    Cancelled,
    Resumed,
}

struct Pending {
    id: usize,
    task: usize,
    op: Op,
    cancellable: bool,
    waker: Waker,
}

#[derive(Default)]
struct Host {
    specimen: usize,
    script: Option<&'static Script>,
    pending: Vec<Pending>,
    answers: Vec<Option<Answer>>,
    waits: usize,
    opens: usize,
    receives: usize,
    closes: usize,
    decodes: usize,
    ticks: usize,
    digest: u64,
    events: u64,
    open_handles: u32,
}

const OFFSET: u64 = 14695981039346656037;
const PRIME: u64 = 1099511628211;

fn text_word(data: &[u8]) -> u64 {
    match data {
        [] => 0,
        [first, .., last] => {
            ((data.len() as u64) << 16) | (u64::from(*first) << 8) | u64::from(*last)
        }
        [only] => (1 << 16) | (u64::from(*only) << 8) | u64::from(*only),
    }
}

impl Host {
    fn event(&mut self, code: u64, words: &[u64]) {
        self.events += 1;
        self.digest = (self.digest ^ code).wrapping_mul(PRIME);
        for &w in words {
            self.digest = (self.digest ^ w).wrapping_mul(PRIME);
        }
    }

    fn start(&mut self, task: usize, op: Op, cancellable: bool, waker: Waker) -> usize {
        let id = self.answers.len();
        self.answers.push(None);
        self.pending.push(Pending {
            id,
            task,
            op,
            cancellable,
            waker,
        });
        id
    }

    fn withdraw(&mut self, id: usize) {
        self.pending.retain(|p| p.id != id);
    }

    fn cancel(&mut self, task: usize) {
        if let Some(i) = self
            .pending
            .iter()
            .position(|p| p.task == task && p.cancellable)
        {
            let p = self.pending.remove(i);
            self.answers[p.id] = Some(Answer::Cancelled);
            p.waker.wake();
        }
    }

    /// Completes the pending operation that the script chooses.
    fn complete(&mut self) {
        let script = self.script.expect("a script");
        assert!(
            self.waits < script.waiting.len(),
            "a choice the schedule does not make"
        );
        let index = script.waiting[self.waits];
        self.waits += 1;
        let p = self.pending.remove(index);
        let answer = match p.op {
            Op::Tick(label) => {
                let result = script.ticks[self.ticks];
                self.ticks += 1;
                let code = if self.specimen == SETS { 1 } else { 2 };
                self.event(
                    code,
                    &[text_word(label.as_bytes()), text_word(result.as_bytes())],
                );
                Answer::Ticked(result)
            }
            Op::Pause if self.specimen == HOST_FAULT => {
                let message = "sibling failed";
                self.event(3, &[text_word(message.as_bytes())]);
                Answer::Fault(message)
            }
            Op::Pause => {
                self.event(3, &[]);
                Answer::Resumed
            }
            Op::Receive(handle) => {
                let answer = script.receive[self.receives];
                self.receives += 1;
                let h = u64::from(handle);
                match answer {
                    Answer::Data(bytes) => self.event(4, &[h, text_word(bytes)]),
                    Answer::Closed => self.event(5, &[h]),
                    Answer::Failed(error) => self.event(6, &[h, u64::from(error)]),
                    _ => unreachable!(),
                }
                answer
            }
        };
        self.answers[p.id] = Some(answer);
        p.waker.wake();
    }
}

/// A host operation: started when first polled, withdrawn when dropped
/// before it completes.
struct HostCall {
    op: Op,
    cancellable: bool,
    id: Option<usize>,
}

impl Future for HostCall {
    type Output = Answer;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Answer> {
        match self.id {
            None => {
                let task = current_task();
                if self.cancellable && EXECUTOR.with(|e| e.borrow().cancelled[task]) {
                    return Poll::Ready(Answer::Cancelled);
                }
                let (op, cancellable) = (self.op, self.cancellable);
                let id = HOST.with(|h| {
                    h.borrow_mut()
                        .start(task, op, cancellable, cx.waker().clone())
                });
                self.id = Some(id);
                Poll::Pending
            }
            Some(id) => match HOST.with(|h| h.borrow_mut().answers[id].take()) {
                Some(answer) => {
                    self.id = None;
                    Poll::Ready(answer)
                }
                None => Poll::Pending,
            },
        }
    }
}

impl Drop for HostCall {
    fn drop(&mut self) {
        if let Some(id) = self.id {
            HOST.with(|h| h.borrow_mut().withdraw(id));
        }
    }
}

fn emit(text: &str) {
    let code = [2, 1, 9, 1, 1][HOST.with(|h| h.borrow().specimen)];
    HOST.with(|h| h.borrow_mut().event(code, &[text_word(text.as_bytes())]));
}

// --------------------------------------------------------------- specimens

const SETS: usize = 0;
const HOST_FAULT: usize = 1;
const CANCELLATION: usize = 2;
const FAULT: usize = 3;
const NESTED_FAULT: usize = 4;

#[derive(Clone, Copy)]
enum OpenAnswer {
    Opened(u32),
    NotFound,
    Denied,
}

/// A schedule: the host's answers, in the order they are asked for, and its
/// choices of the operation that completes.
struct Script {
    waiting: &'static [usize],
    ticks: &'static [&'static str],
    open: &'static [OpenAnswer],
    receive: &'static [Answer],
    close: &'static [Option<u32>],
    decode: &'static [Option<&'static str>],
}

const NONE: Script = Script {
    waiting: &[],
    ticks: &[],
    open: &[],
    receive: &[],
    close: &[],
    decode: &[],
};

static SETS_SCRIPTS: [Script; 3] = [
    Script {
        waiting: &[0],
        ticks: &["a!"],
        ..NONE
    },
    Script {
        waiting: &[1],
        ticks: &["b!"],
        ..NONE
    },
    Script {
        waiting: &[2],
        ticks: &["c!"],
        ..NONE
    },
];

static HOST_FAULT_SCRIPTS: [Script; 2] = [
    Script {
        waiting: &[0],
        ..NONE
    },
    Script {
        waiting: &[1, 0],
        ticks: &["one!"],
        ..NONE
    },
];

// The directives of fault.rails, which are those of nested-fault.rails.
static FAULT_SCRIPTS: [Script; 2] = [
    Script {
        waiting: &[0, 0],
        ticks: &["one!"],
        ..NONE
    },
    Script {
        waiting: &[1],
        ..NONE
    },
];

const BOTH: &[OpenAnswer] = &[OpenAnswer::Opened(1), OpenAnswer::Opened(2)];
const HI: Answer = Answer::Data(b"hi");

// The directives of cancellation.rails, in order. `close` gives the error of
// a close that fails, `decode` the text of bytes that decode.
static CANCELLATION_SCRIPTS: [Script; 11] = [
    Script {
        waiting: &[0],
        open: BOTH,
        receive: &[HI],
        close: &[None, None],
        decode: &[Some("hi")],
        ..NONE
    },
    Script {
        waiting: &[1, 0],
        open: BOTH,
        receive: &[Answer::Data(b"b"), HI],
        close: &[None, None],
        decode: &[Some("hi")],
        ..NONE
    },
    Script {
        waiting: &[0, 0],
        open: BOTH,
        receive: &[Answer::Closed, Answer::Data(b"b")],
        close: &[None, None],
        decode: &[Some("b")],
        ..NONE
    },
    Script {
        waiting: &[0, 0],
        open: BOTH,
        receive: &[Answer::Failed(5), Answer::Closed],
        close: &[None, None],
        ..NONE
    },
    Script {
        waiting: &[0],
        open: BOTH,
        receive: &[Answer::Data(b"\xff")],
        close: &[None, None],
        decode: &[None],
        ..NONE
    },
    Script {
        waiting: &[0],
        open: BOTH,
        receive: &[HI],
        close: &[Some(9), None],
        ..NONE
    },
    Script {
        waiting: &[0],
        open: BOTH,
        receive: &[HI],
        close: &[None, Some(9)],
        ..NONE
    },
    Script {
        waiting: &[0],
        open: BOTH,
        receive: &[HI],
        close: &[Some(8), Some(9)],
        ..NONE
    },
    Script {
        open: &[OpenAnswer::Opened(1), OpenAnswer::NotFound],
        close: &[None],
        ..NONE
    },
    Script {
        open: &[OpenAnswer::Opened(1), OpenAnswer::Denied],
        close: &[Some(7)],
        ..NONE
    },
    Script {
        open: &[OpenAnswer::Denied],
        ..NONE
    },
];

// sets.rails

enum Worker {
    Done(&'static str),
    Stopped,
}

async fn worker(label: &'static str) -> Worker {
    let tick = HostCall {
        op: Op::Tick(label),
        cancellable: true,
        id: None,
    };
    match tick.await {
        Answer::Ticked(result) => Worker::Done(result),
        Answer::Cancelled => Worker::Stopped,
        _ => unreachable!(),
    }
}

async fn gather() -> i32 {
    let members = Set::new();
    members.spawn(worker("a"));
    members.spawn(worker("b"));
    members.spawn(worker("c"));
    let mut first = true;
    while let Some(member) = members.next().await {
        match member {
            Worker::Done(label) => emit(label),
            Worker::Stopped => emit("stopped"),
        }
        if first {
            members.cancel();
            first = false;
        }
    }
    0
}

fn run_gather() -> i32 {
    block_on(gather())
}

// host_fault.rails

async fn step(label: &'static str) {
    let tick = HostCall {
        op: Op::Tick(label),
        cancellable: false,
        id: None,
    };
    match tick.await {
        Answer::Ticked(result) => emit(result),
        _ => unreachable!(),
    }
}

async fn startup() -> Result<i32, &'static str> {
    let steps = Set::new();
    steps.spawn(step("one"));
    emit("failing");
    let pause = HostCall {
        op: Op::Pause,
        cancellable: false,
        id: None,
    };
    if let Answer::Fault(message) = pause.await {
        return Err(message);
    }
    while steps.next().await.is_some() {}
    Ok(0)
}

fn run_startup() -> i32 {
    match block_on(startup()) {
        Ok(tag) => tag,
        Err(message) => {
            assert_eq!(message, "sibling failed");
            -1
        }
    }
}

// fault.rails and nested-fault.rails

async fn failing() -> Result<(), &'static str> {
    emit("failing");
    let pause = HostCall {
        op: Op::Pause,
        cancellable: false,
        id: None,
    };
    match pause.await {
        Answer::Resumed => Err("sibling failed"),
        _ => unreachable!(),
    }
}

/// The `failing` of nested-fault.rails, which awaits the `failing` above
/// (`failure_body` there).
async fn forwarding() -> Result<(), &'static str> {
    failing().await
}

async fn startup_faulting<F>(member: fn() -> F) -> Result<i32, &'static str>
where
    F: Future<Output = Result<(), &'static str>> + 'static,
{
    let steps = Set::new();
    let failures = Set::faulting();
    steps.spawn(step("one"));
    failures.spawn_faulting(member());
    while failures.unless_fault(steps.next()).await?.is_some() {}
    while failures.unless_fault(failures.next()).await?.is_some() {}
    Ok(0)
}

fn faulted(end: Result<i32, &'static str>) -> i32 {
    match end {
        Ok(tag) => tag,
        Err(message) => {
            assert_eq!(message, "sibling failed");
            -1
        }
    }
}

fn run_fault() -> i32 {
    faulted(block_on(startup_faulting(failing)))
}

fn run_nested_fault() -> i32 {
    faulted(block_on(startup_faulting(forwarding)))
}

// cancellation.rails

/// An open handle: a resource that `close` consumes.
struct Handle(u32);

fn open(name: &str) -> Option<Handle> {
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        let answer = h.script.expect("a script").open[h.opens];
        h.opens += 1;
        let name = text_word(name.as_bytes());
        match answer {
            OpenAnswer::Opened(n) => {
                h.event(1, &[name, u64::from(n)]);
                h.open_handles |= 1 << n;
                Some(Handle(n))
            }
            OpenAnswer::NotFound => {
                h.event(2, &[name]);
                None
            }
            OpenAnswer::Denied => {
                h.event(3, &[name]);
                None
            }
        }
    })
}

/// Whether the handle closed; the error of a close that failed otherwise.
fn close(handle: Handle) -> Result<(), u32> {
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        let answer = h.script.expect("a script").close[h.closes];
        h.closes += 1;
        assert!(h.open_handles & (1 << handle.0) != 0);
        h.open_handles &= !(1 << handle.0);
        match answer {
            None => {
                h.event(7, &[u64::from(handle.0)]);
                Ok(())
            }
            Some(error) => {
                h.event(8, &[u64::from(handle.0), u64::from(error)]);
                Err(error)
            }
        }
    })
}

fn decode_utf8(data: &'static [u8]) -> Option<&'static str> {
    let _ = data;
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        let answer = h.script.expect("a script").decode[h.decodes];
        h.decodes += 1;
        answer
    })
}

enum Reader {
    Chunk(&'static [u8]),
    Ended,
    Stopped,
}

async fn reader(input: u32) -> Reader {
    let receive = HostCall {
        op: Op::Receive(input),
        cancellable: true,
        id: None,
    };
    match receive.await {
        Answer::Data(bytes) => Reader::Chunk(bytes),
        Answer::Closed | Answer::Failed(_) => Reader::Ended,
        Answer::Cancelled => Reader::Stopped,
        _ => unreachable!(),
    }
}

async fn first_answer(primary: u32, backup: u32) -> Option<&'static [u8]> {
    let first = Set::new();
    let second = Set::new();
    first.spawn(reader(primary));
    second.spawn(reader(backup));
    match first.next().await {
        Some(Reader::Chunk(data)) => {
            second.cancel();
            match second.next().await {
                Some(Reader::Chunk(_)) => {
                    emit("The backup answered before its cancellation was observed.")
                }
                Some(Reader::Stopped) => emit("The backup stopped."),
                Some(Reader::Ended) => {}
                None => unreachable!(),
            }
            return Some(data);
        }
        Some(Reader::Ended | Reader::Stopped) => {}
        None => unreachable!(),
    }
    match second.next().await {
        Some(Reader::Chunk(data)) => Some(data),
        Some(_) => None,
        None => unreachable!(),
    }
}

enum Fetch {
    Fetched(&'static [u8]),
    Unanswered,
    CleanupFailed,
}

async fn fetch(primary: Handle, backup: Handle) -> Fetch {
    let answer = first_answer(primary.0, backup.0).await;
    if close(primary).is_err() {
        let _ = close(backup);
        return Fetch::CleanupFailed;
    }
    if close(backup).is_err() {
        return Fetch::CleanupFailed;
    }
    match answer {
        Some(data) => Fetch::Fetched(data),
        None => Fetch::Unanswered,
    }
}

const FAILURE: &str = "Closing a handle failed.";

/// 0 answered, 1 unanswered, 2 unavailable, 3 cleanup_failed.
fn run_main() -> i32 {
    let Some(primary) = open("primary.txt") else {
        return 2;
    };
    let Some(backup) = open("backup.txt") else {
        if close(primary).is_ok() {
            return 2;
        }
        emit(FAILURE);
        return 3;
    };
    match block_on(fetch(primary, backup)) {
        Fetch::Fetched(data) => match decode_utf8(data) {
            Some(text) => {
                emit(text);
                0
            }
            None => 1,
        },
        Fetch::Unanswered => 1,
        Fetch::CleanupFailed => {
            emit(FAILURE);
            3
        }
    }
}

// ------------------------------------------------------------------ timing

fn run_once(root: fn() -> i32) -> (i32, u64, u64) {
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        h.digest = OFFSET;
        h.events = 0;
        h.waits = 0;
        h.opens = 0;
        h.receives = 0;
        h.closes = 0;
        h.decodes = 0;
        h.ticks = 0;
        h.answers.clear();
    });
    let tag = root();
    HOST.with(|h| {
        let h = h.borrow();
        let s = h.script.expect("a script");
        assert!(
            h.waits == s.waiting.len()
                && h.opens == s.open.len()
                && h.receives == s.receive.len()
                && h.closes == s.close.len()
                && h.decodes == s.decode.len()
                && h.ticks == s.ticks.len()
                && h.pending.is_empty()
                && h.open_handles == 0,
            "the schedule was not followed"
        );
        (tag, h.events, h.digest)
    })
}

#[cfg(allocation_counts)]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    allocations::measure_requests(f)
}

#[cfg(not(allocation_counts))]
fn counted<T>(f: impl FnOnce() -> T) -> (T, usize, usize, usize) {
    (f(), 0, 0, 0)
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (specimen, scripts, root): (usize, &'static [Script], fn() -> i32) = match args[0].as_str()
    {
        "sets" => (SETS, &SETS_SCRIPTS, run_gather),
        "host_fault" => (HOST_FAULT, &HOST_FAULT_SCRIPTS, run_startup),
        "cancellation" => (CANCELLATION, &CANCELLATION_SCRIPTS, run_main),
        "fault" => (FAULT, &FAULT_SCRIPTS, run_fault),
        "nested_fault" => (NESTED_FAULT, &FAULT_SCRIPTS, run_nested_fault),
        _ => panic!("SPECIMEN is sets, host_fault, cancellation, fault or nested_fault"),
    };
    let schedule: usize = args[1].parse().unwrap();
    let repetitions: u64 = args[2].parse().unwrap();
    assert!(repetitions > 0);
    HOST.with(|h| {
        let mut h = h.borrow_mut();
        h.specimen = specimen;
        h.script = Some(&scripts[schedule]);
    });
    let root: fn() -> i32 = black_box(root);
    // A run first, so that the counted run finds the tables of the executor
    // and the host grown, as every later run does.
    run_once(root);
    let ((tag, events, digest), calls, peak, bytes) = counted(|| run_once(root));

    let mut sum = 0u64;
    let start = Instant::now();
    for _ in 0..repetitions {
        let (again, _, d) = run_once(black_box(root));
        assert_eq!(again, tag);
        sum = sum.wrapping_add(d);
    }
    let elapsed = start.elapsed().as_nanos() as f64 / repetitions as f64;
    println!("{elapsed:.3},{calls},{peak},{bytes},{tag},{events},{digest},{sum}");
}
