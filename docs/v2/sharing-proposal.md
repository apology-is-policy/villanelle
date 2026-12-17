# Sharing between tasks: a proposal

**State: accepted by the author on 14 December 2026; the cell is
specified, read, run, checked and compiled; the promise is specified,
read and run in the core text and in Rails, checked and compiled, and
a C host runs a program that uses one, and the generator writes promises;
`await first` is specified, read and run in the core text, read and
written in Rails, checked, and compiled, in a task that is not a member
of a set and in a member task, and the generator of slice 5 writes it.** The
author chose the recommendation of each of the three parts: the cell
(section 3.1), the promise and the future (3.2) and `await first` (3.3),
over the alternatives of section 5. The cell is in the [core](core.md)
since 15 December 2026 ([E-Cell], [E-Open], [B6], [L3]), where it is
written `&~open(p)` and differs from section 3.1 in the points that
section 11 of the core lists; the crate reads and runs it
([oracle](oracle.md), section 16.220), checks it (section 16.221),
compiles it (section 16.222) and writes it in generated programs, in one
body at a time (section 16.223). The promise is in the core since the
same day ([E-Promise], [E-Give], [E-Abandon], [E-Take], [E-Rest], [W17]),
and the core text, the oracle and the erased semantics of the crate read
and run it (section 16.227), and Rails reads and writes its forms since
16 December (section 16.228), and the checker has its rules since the
same day (section 16.229), and compiled code has it since the same
day (section 16.230), and a C host runs a program that uses one since
the same day (section 16.231), and the generator of slice 5 writes
promises since the same day (section 16.232). It differs
from section 3.2 in the points
that section 11 of the core lists, three of which the author decided that
day: a run in which every task waits and none for the host ends the
execution `deadlocked`, `take` lists `cancelled`, and the promise has the
kind `must`. `await first` is in the core since 16 December 2026
([E-First], [W18], [TK9]) and in the surface ([U28]); the core text, the
oracle and the erased semantics read and run it since the same day
(section 16.233), and Rails reads and writes it since the same day
(section 16.234), and the checker since 17 December (section 16.235), and compiled code since the same day, in a task that is not a member of a set (section 16.236) and in a member task (section 16.237); it differs from section 3.3 in the points that section 11 of the
core lists, two of which the author decided that day: the form has one
`cancelled` of its own, and `next` of a task set is among its operands.
The generator writes `await first` and mutates it (oracle sections 16.239
and 16.240). It also lends one cell to one or two members and opens it
in the owner (section 16.242).
Of the points of section 8, the names of the promise's forms and of
`await first` remain open. The author kept the names of the cell and
its one exclusive opening on 16 December, and chose no mark on a cell
after a turn that faults on 17 December. The author asked for this
document before the port of `beanstalkd` (plan, phase 5) writes the part
that serves connections.
Every name and spelling below is provisional: they are this document's,
not the author's.

## 1. What the port needs and the language lacks

`beanstalkd` serves every connection from one loop over shared queues. A
`put` on one connection completes a `reserve` that waits on another, a
`reserve` waits for a job, for a time limit or for its client to hang up,
whichever is first, and a reserved job goes back to its queue when its time
to run is over, whatever its client is doing.

A task for each connection is the natural shape in Villanelle, and four
things stop it today:

1. **Tasks share no state they can change.** A member may borrow from the
   owner of its set, but a place lent exclusively to one member is closed
   to the owner and to every other member until the set is drained
   ([TK3]). Many tasks can read one place, or one can write it; never
   two tasks of which one writes.
2. **A task cannot wait for another task.** The waits are `await f`,
   an operation of the host, and `await next` on a set the task owns.
3. **A wait is for one thing.** `await next` takes one set, and an awaited
   operation is one operation.
4. **A set is cancelled whole** ([E-Cancel]).

Without a feature, the port is one task with a table of connections and
the host as the multiplexer, as the original is written. That was the
recommendation when the question was first put, and the author chose to
have a feature designed instead.

## 2. What the semantics already gives

Tasks take turns: "That task runs until it awaits, is done, or faults;
nothing interrupts it in between" ([E-Turn]). The plan already relies on
the tasks of a run sharing one thread, for the finger of a map (phase 5).
So the stretch of a task between two of its awaits is already a critical
section, by nothing but the language's own rule. The proposal builds on
that and adds no lock.

## 3. The proposal

Three additions. The first is the sharing, the second the waiting, and
the third joins several waits. Section 4 shows them together.

### 3.1 A cell: one place for many tasks, opened between awaits

`cell⟨τ⟩` is a type that holds one value of `τ`. A shared borrow of a
cell, `&cell⟨τ⟩`, is an ordinary shared borrow: it is `copy`, a set may
hold it for many members, and the owner keeps using the cell meanwhile, as
[TK3] has it for any shared loan. What is new is one operand: **opening**
the cell gives an exclusive borrow of the value inside, through a shared
borrow of the cell.

```text
~common: cell⟨queue⟩ := cell(queue {[], []})
spawn connection(▾link, &common) into connections        ┄ any number of times

q: &~queue := open(common)                               ┄ in any task that holds &common
```

The rules, in the terms of the core:

- **Opening is a loan on the contents.** `open(c)` at statement `i` makes
  an exclusive loan on the place *inside* `c`, held as any borrow is
  ([L1]). `open` written for a shared borrow gives `&τ`, for reads.
- **An `await` is a write to the contents of every cell.** For [L3],
  each `await` (of a control, of a host operation, of `next`) counts as a
  write to what every cell holds, because another task may write it
  during the wait. The existing conflict rule then says what is wanted and
  nothing more is needed: no borrow that comes from an opening is live
  across an `await`. The checker's message names the borrow, the cell and
  the await.
- **Giving a cell away is a write to its contents too.** Passing `&c`, or
  a name of type `&cell⟨τ⟩`, or a view that holds one, to an operation, a
  `spawn` or a `run` is a write to the contents of every cell of that
  type: the callee may open it. So nothing can open a cell twice at once,
  in one task or two. Two openings of cells of one type are taken to
  overlap unless both are opened from two different names that own their
  cells in the same body.
- **Facts stop at an opening.** The value seen through an opening is a
  fresh value for the fact logic: nothing learned in an earlier opening
  is known in a later one. Within one opening the facts are those of any
  `&~` borrow.
- **Kinds.** `cell⟨τ⟩` has the kind of `τ`, at least `drop`, and is
  fault-releasable where `τ` is. `cell(e)` consumes `e`. Taking the value
  out again consumes the cell, which needs every loan on it to have
  ended: for a cell that a set borrowed, after the set is drained.
- **At run time a cell is the value.** No header, no flag, no count. A
  borrow of a cell is a pointer and opening it is the same pointer.

Why this is sound, in short. A borrow from an opening lives within one
turn of one task ([L3] with the rule for `await`). In that turn no other
task of the run executes ([E-Turn]). The tasks of a run started inside the
turn do execute, but they reach the cell only if they were given a borrow
of it, and giving one while the opening lives is refused. A task is
stopped only where it waits ([E-Stop]), where it holds no opening. So
while an opening lives, every access to the contents goes through it,
which is what an exclusive borrow promises. Nothing moves out through a
borrow ([O3]), so the contents are always a whole value.

What it costs, and what it does not give:

- **The contents change at every `await`**, behind the back of the task.
  This is the hazard that Swift calls actor reentrancy. Here the borrow
  rule makes it visible (nothing borrowed survives the await) and the fact
  rule makes it honest (nothing known survives it).
- **A turn that faults leaves the contents as the fault found them.** They
  are a value of their type, but a change in several steps may be half
  made. The other tasks see it if the owner recovers and goes on. A
  program that cares completes its change before anything that may fault,
  or keeps a boundary around the turn. The author chose no poisoning on 17 December 2026.
- **It ties tasks that share a cell to one thread and to turns.** That is
  the rule today. If tasks of one run are ever to run in parallel, a cell
  needs a lock or the run needs to stay on one thread. Mailboxes
  (section 5.1) do not have this tie.
- **Phase 6.** A resource kept in a cell is used by several tasks, each
  time within one opening. Its trace is still one sequence, but what one
  task knows of its protocol state ends at its next `await`, as every
  other fact does. A resource owned by one task is not affected.

### 3.2 A promise: a wait that another task ends

A task that must wait for another needs something the other can hold. A
borrow cannot be it, since borrows are not kept in data ([W6]). So the
proposal is a pair of owned values, made together:

```text
Δ promise⟨τ⟩(): made {giver, taker}        giver: promise⟨τ⟩, taker: future⟨τ⟩
```

- `promise⟨τ⟩` is the end that gives. Its kind is **`must`**: it is given
  once or abandoned explicitly, so that a task that takes over a waiter
  cannot forget it. It is declared fault-releasable: on a fault or a stop
  it is abandoned.
- `future⟨τ⟩` is the end that waits. Its kind is `drop`. Dropping it means
  the waiter has gone.

```text
Δ give(▾giver, value)      ■ given │ gone {value: τ}        the taker was dropped: the value comes back
abandon(▾giver)            ■ done
Δ await take(&taker)       ■ given {value: τ} │ abandoned
```

A value given before the taker awaits is kept for it, so there is no lost
wake-up. `gone {value}` is the outcome the port needs: a job offered to a
connection that has timed out or hung up returns to the ready queue. `τ`
is a fault-releasable type, since a value in transit can be left by a
stop on either side. A promise or a future lives in a struct, a vector, a
map or a cell as any owned value does. At run time the pair is one
allocated slot with two owners.

### 3.3 `await first`: several waits, the first one wins

The core already says what happens to a wait that is not wanted any
more: "An operation that is withdrawn … has no completion and no event,
and the arguments it was given by value are released" ([E-AwaitHost]).
`await first` is a decision on several awaited operations. All are
started, the first to complete selects the arm, and the others are
withdrawn by that rule.

```text
│ Δ await first
│ ├ take(&taker):          given {job} │ abandoned
│ ├ net.hung_up(&link):    closed
│ └ clock.until(deadline): elapsed
```

Each operation is an `extern async control` that lists `cancelled`, or
`take`. A defined `async control` is not allowed there: ending one in the
middle is a stop ([E-Stop]), which the language keeps for members of a
set. The alternatives of the decision are those of all the operations,
each named with its operation as a site is named today (`take.given`,
`hung_up.closed`). A by-value operand of an operation that may lose has a
fault-releasable type, as [TK4] asks of a cancellable operation.

It can be done without the form. The same wait is expressible today with
a small set: one member for each operation, `await next`, `cancel`, and a
drain of the rest. That is three spawns and five awaits for the wait
above, and a producer with a variant for a parameter. I recommend the
form, but the cell and the promise do not depend on it: the port can
begin with the set and move to the form.

## 4. The example

A queue with waiting takers. `put` hands the job to a waiter if there is
one. `reserve` takes a ready job or waits, at most until `deadline`, and
gives up if the client hangs up. The controls that touch the queue are
ordinary synchronous controls on `&~queue`: nothing in them is new.

```text
struct queue {ready: [u64], waiting: [promise⟨u64⟩]}

control offer(q: &~queue, job: u64) ■ done
│ ↻ hand(job: u64 := job)
│ ║ Δ q.waiting.pop()
│ ║ ├ empty →
│ ║ │ ┆ q.ready.push(job)
│ ║ │ ┆ ■ done
│ ║ └ item {giver}
│ ║ Δ give(▾giver, job)
│ ║ ├ given → ■ done
│ ║ └ gone {value} → ↑ hand(value)          ┄ that waiter left: try the next
╵

control claim(q: &~queue) ■ job {id: u64} │ wait {taker: future⟨u64⟩}
│ Δ q.ready.pop(): item {id} → ■ job {id} │ empty
│ Δ promise⟨u64⟩(): made {giver, taker}
│ q.waiting.push(▾giver)
│ ■ wait {taker}
╵

async control reserve(link: &socket, common: &cell⟨queue⟩, deadline: i64)
    ■ reserved {id: u64} │ timed_out │ hung_up │ stopping
│ Δ claim(open(common))                     ┄ one turn: nothing can come between
│ ├ job {id} → ■ reserved {id}
│ └ wait {taker}
│ Δ await first
│ ├ take(&taker):          given {id} → ■ reserved {id} │ abandoned → ■ stopping
│ ├ net.hung_up(link):     closed → ■ hung_up
│ └ clock.until(deadline): elapsed → ■ timed_out
╵
```

When `reserve` leaves by `timed_out` or `hung_up`, `taker` is dropped
with its scope, and the `give` of a later `offer` selects `gone` and
tries the next waiter. The port removes the dead `giver` at once, by its
connection's number, to keep the count of waiting connections right; the
example leaves it to `offer`.

Writing `Δ await net.receive(link)` between `claim` and the use of a
borrow from `open(common)` is refused: the await is a write to the
contents of `common` while that borrow is live.

## 5. The alternatives

### 5.1 Mailboxes, and no shared state

Keep the rule that no two tasks reach one place. Add channels: a queue
of values with an owned sending end, which can be cloned, and an owned
receiving end. One task owns the queue of jobs and serves requests from
its mailbox; each connection task sends a request with the giver of its
reply and awaits the reply.

```text
variant request
├ put {job: u64, reply: promise⟨answer⟩}
└ reserve {deadline: i64, reply: promise⟨answer⟩}

async control keeper(inbox: receiver⟨request⟩) ■ closed
│ ~q: queue := queue {[], []}
│ ↻ serve
│ ║ Δ await receive(&inbox): item {r} │ closed → ■ closed
│ ║ … decide `r` on `&~q`, give the reply or keep its giver for later …
│ ║ ↑ serve
╵
```

For it: the language keeps one owner for every value at every moment,
nothing depends on turns or on one thread, and what phase 6 says of a
resource holds with no exception. Against it: every command is two
messages and two changes of task where the cell needs none; the program
is written twice, once as the variant of requests and once as the
keeper's decisions on it; the reply still needs a promise or a second
channel, so it adds more than the cell does (channels, their two ends,
what closing means, what happens to values left in a queue); and the
keeper needs its own waits joined (the mailbox and the next deadline),
which is `await first` again or a deadline on `receive`.

### 5.2 Wake-ups by key instead of promises

With the cell, let a task park on a key and another wake that key:
`await parked(&common, key, deadline)` and `wake(&common, key)`, the key
a number such as the connection's. No new owned type and no allocation.
Because a task parks in the turn in which it registered, no wake-up is
lost. Against it: the key is a convention the checker cannot check,
nothing says a waiter was forgotten or has gone, and the value handed
over has to be left in the shared state for the waiter to find. The
promise gives all three as outcomes and obligations.

### 5.3 A wait on a condition

`await when(&common, q ↦ len(q.ready) > 0)`: the conditional critical
region. The shortest to write. The run time evaluates every waiting
condition again after every opening that wrote, so a `put` costs as much
as there are waiters. `beanstalkd` is used with thousands of idle workers
waiting on `reserve`, and that is the case this cost falls on.

### 5.4 No feature

One task, the host as multiplexer (the first question's recommendation),
or a set as the multiplexer with the host splitting sockets and waking
single members. Both are expressible today. The author chose a feature.

### 5.5 Side by side

| | Cell, promise, `await first` | Mailboxes | Cell and keyed wake-ups |
| --- | --- | --- | --- |
| A command that changes the queue | a call on an opening | two messages | a call on an opening |
| Cost at run time | none for the cell; one slot for a wait | a queue operation and two task changes for each command | none for the cell; a table of parked tasks |
| New static rule | an `await` writes every cell | none | the same as the cell |
| What a forgotten waiter is | an error of the checker (`must`) | a queue that nobody reads | not seen |
| A waiter that has gone | the outcome `gone` | the outcome `closed` | not seen |
| Depends on turns and one thread | yes | no | yes |
| New types | 3 | 2 or 3 | 1 |

## 6. Where the ideas come from

- Critical regions and conditions: Hoare, *Towards a theory of parallel
  programming* (1972) and *Monitors* (1974). Section 5.3 is the
  conditional critical region, and its cost is the known one.
- Turns: the event loop of E (Miller, *Robust composition*, 2006) and of
  JavaScript, where a task runs to its next wait alone. Swift's actors
  give the same guarantee between suspension points and name the hazard
  of section 3.1 reentrancy.
- Rust on one thread shares with `RefCell`, checked at run time; holding
  such a borrow across an `.await` is the mistake its linter looks for.
  The cell is that rule made static, which turns and second-class borrows
  allow.
- Promises: the one-shot channels of Rust's async libraries, with the
  sender returning the value when the receiver is gone.
- `await first`: the `select` of CSP and Go, and the choice of events in
  Concurrent ML (Reppy). The known trouble with `select` over arbitrary
  tasks, that a loser is cut off in the middle, is why section 3.3 allows
  only operations that the core already knows how to withdraw.
- Structured concurrency (Smith, *Notes on structured concurrency*, 2018):
  the owner of the set outlives its members, which is why a cell needs no
  reference count.
- Mailboxes: CSP, Erlang's actors.

## 7. What acceptance would change

In the specification: the types and the operand `open` in core section 3;
the dynamic rules for a cell, a promise and `await first` in sections 6.6
and 6.12; kinds in section 4.1; the two lines of [L3] and the fact rule in
section 7; [TK4] for values in transit; a paragraph of the soundness
argument in section 8; the surface forms in the [surface](surface.md);
and the prelude's entries. In the crate, each in the order specification,
oracle, erased semantics, checker, compiled code, generator and mutants,
with tests that accept and reject for every clause:

1. the cell (the checker's rule is the main work; compiled code adds
   nothing);
2. the promise (a slot in the run time, the scheduler's wake-up, what a
   stop does with each end);
3. `await first` (the frame of a task with several operations pending,
   and the C interface of a host that is asked to withdraw).

I estimate one batch of ten checkpoints for the first two and half a
batch for the third. It is an estimate, not a measurement. The port's
parts that do not serve connections (the wire parser, jobs and tubes, the
binlog) do not wait for any of it.

## 8. Points left to the author

- The names: `cell`, `open`, `promise`, `future`, `give`, `take`,
  `abandon`, `await first`, and any glyph for them.
- Whether a cell is opened for reading too (`open` giving `&τ`), or only
  exclusively. (Decided on 16 December 2026: only exclusively for now; the
  names `open` and `contents` kept.)
- Whether `promise⟨τ⟩` is `must`, as proposed, or `drop` with abandoning
  as what a drop does. (Decided on 15 December 2026: `must`.)
- Whether a turn that faults marks the cell. Decided on 17 December
  2026. The cell keeps the last value written and carries no fault mark
  ([E-Cell], core section 11).
