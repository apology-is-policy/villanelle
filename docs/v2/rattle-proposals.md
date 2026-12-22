# What Villanelle can learn from Rattle

20 December 2026. Three short programs from the queue work show where
a caller can lose a proof about a field. A fourth isolates the cost of
checking seven conditional writes. The [plan](../redesign-plan.md)
records the work these examples suggest.

| Subject | Status |
| --- | --- |
| Facts about fields a call or a returned borrow leaves alone | Two proposals for the author, 1A and 1B. Neither spelling is accepted. |
| A second opening of a cell | Keep the fresh logical name required by [I7]. |
| The cost of joining paths (RC58) | Closed on 22 December 2026 ([review](review.md), section 5). Reuse between controls was not needed for it. |
| When to unfold a function and when to reuse a certificate | Checker experiments. Keep the existing meaning of a function. |
| Reporting trusted assumptions and a short guide for coding agents | Phase 7. |
| Checking the certificate kernel in Lean 4 | Part of the staged work under D6. |

## 1. What the comparison covers

In [Rattle](https://github.com/anthropics/rattle/blob/main/rattle/README.md),
the compiler turns contracts into proof obligations about its intermediate
representation, MIR. [AnTT](https://github.com/anthropics/rattle/blob/main/antt/README.md)
checks proofs. The [backend theorem](https://github.com/anthropics/rattle/blob/main/rattle/compiler/backend/refinement/README.md)
relates execution on x86-64 Linux to MIR. Its assumptions matter even for
a program that does no I/O. For example, the theorem permits stack overflow
at any call. The [trust model](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md)
also lists lowering to MIR, foreign contracts and the proof cache.

Villanelle specifies how its [surface](surface.md) elaborates to the
[core](core.md). The [oracle](oracle.md) gives an independent way to run
examples. The [fact logic](facts.md) gives the checker a fixed set of
obligations and a counted search limit. A certificate can establish a
claim about those facts even when the reader gave a program the wrong
meaning. The [review](review.md) records such errors. Testing the reader,
validating certificates and comparing native execution each answer a
different question.

## 2. Which fields keep their facts

These are checker measurements on the 20 December compiler at
`c043d121`. Save each program in a separate `.rails` file and run
`vn2 check FILE`. A number below is the count of certificates validated
with zero failures. A refusal names its clause. These measurements do
not exercise a host implementation.

### 2.1 Lending a whole record (1A)

```text
struct Directory {jobs: [u64], slots: [usize], puts_total: u64}

control count_put(d: &~Directory)
    ■ counted ⇐ d.puts_total = old(d).puts_total +| 1
│ d.puts_total ← d.puts_total +| 1
│ ■ counted
╵

control insert_and_count(d: &~Directory, index: usize)
    ⊢ index < len(d.jobs) ∧ len(d.jobs) = len(d.slots)
    ■ ok {slot: usize}
│ Δ count_put(~d): counted
│ ■ ok {d.slots[index]}
╵
```

The helper promises the new count. It could also shorten `slots`.
The caller loses the bound on `index` and the last line fails by [P5].
Under [I9] a call that can change the whole directory gives the directory
a new logical name.

| Change to the program above | Result |
| --- | --- |
| Add `∧ len(d.slots) = len(old(d).slots)` to the helper's condition | 9 |
| Keep the original condition on the count alone, change the parameter to `p: &~u64`, use `p` and `old(p)` in place of the two counter expressions, and call `count_put(~d.puts_total)` | 10 |

**Proposal 1A.** Let a signature say which fields the body may change.
For example, `modifies d.puts_total` would let the caller keep the old
`jobs` and `slots`. Check the body against the signature, including
exclusive loans, calls and replacement of a parent record. The caller
must be able to rely on the same promise if the implementation changes.

### 2.2 Writing through a returned borrow (1B)

```text
struct Tube {pauses: u64}
struct Server {tubes: [Tube], next_id: u64}
extern control find_tube(s: &~Server, idx: usize)
    ⊢ idx < len(s.tubes)
    ■ found {tube: &~Tube ∈ s} ⇐ s.next_id = old(s).next_id

control pause_and_issue(s: &~Server, idx: usize)
    ⊢ idx < len(s.tubes) ∧ s.next_id < u64.max
    ■ issued {id: u64}
│ Δ find_tube(~s, idx): found {tube}
│ tube.pauses ← tube.pauses +| 1
│ ■ issued {s.next_id + 1}
╵
```

The host promises to leave `next_id` alone. The origin of the returned
borrow is the whole server. On a write through `tube`, [I9] therefore
loses the bound on `next_id`. The addition fails by [P5]. Removing the
assignment to `tube.pauses` gives 7 certificates. Removing the host's
condition as well brings back [P5].

**Proposal 1B.** Let an origin identify a field, for example
`tube: &~Tube ∈ s.tubes`. Check the origin against the place actually
lent on every return. A host would have to meet the same obligation.
A write through this borrow could then change `s.tubes` while keeping
the facts about `s.next_id`. The design must account for reborrows,
views and a later replacement of the parent.

### 2.3 Opening a cell again (1C)

Use the following declarations and **one** of the next three controls
per file. Checking all three together stops at the first refusal.

```text
struct Directory {jobs: [u64], slots: [usize], puts_total: u64}

control bump_field(counter: &~u64) ■ counted
│ counter ← counter +| 1
│ ■ counted
╵

control count_put(d: &~Directory)
    ■ counted ⇐ d.puts_total = old(d).puts_total +| 1
│ d.puts_total ← d.puts_total +| 1
│ ■ counted
╵

control clear_shared(shared: &cell<Directory>) ■ cleared
│ d: &~Directory := ~open(shared)
│ d.slots ← []
│ ■ cleared
╵
```

Lending only the counter gives **23** certificates.

```text
control within_opening_field_loan(shared: &cell<Directory>, index: usize)
    ■ ok {slot: usize} │ absent
│ d: &~Directory := ~open(shared)
│ ? index ≥ len(d.jobs) ∨ len(d.jobs) ≠ len(d.slots) → ■ absent
│ Δ bump_field(~d.puts_total): counted
│ ■ ok {d.slots[index]}
╵
```

Lending the directory loses the bound [P5]. Adding the condition on
the length of `slots` from 1A to `count_put` gives **23** certificates.

```text
control within_opening_whole_loan(shared: &cell<Directory>, index: usize)
    ■ ok {slot: usize} │ absent
│ d: &~Directory := ~open(shared)
│ ? index ≥ len(d.jobs) ∨ len(d.jobs) ≠ len(d.slots) → ■ absent
│ Δ count_put(~d): counted
│ ■ ok {d.slots[index]}
╵
```

Opening a cell again gives its contents a fresh logical name [I7].
The last access fails by [P5]. It still fails if the call to
`clear_shared` is removed. With the call in place, insert
`│ ? index ≥ len(d2.slots) → ■ absent` just before the access for
**27** certificates.

```text
control across_fresh_opening_must_reject(shared: &cell<Directory>, index: usize)
    ■ ok {slot: usize} │ absent
│ d1: &~Directory := ~open(shared)
│ ? index ≥ len(d1.jobs) ∨ len(d1.jobs) ≠ len(d1.slots) → ■ absent
│ Δ clear_shared(shared): cleared
│ d2: &~Directory := ~open(shared)
│ ■ ok {d2.slots[index]}
╵
```

The intervening call shows why reusing the first bound would be wrong.
Both proposals must keep this refusal. A promise about a field while a
borrow is live says nothing about a new opening.

## 3. Seven conditional writes (RC58)

The queue's log reader led to a smaller example that uses no imports.
Save the following as `writes.rails`. Run `vn2 test writes.rails` and
`vn2 check --counts writes.rails` for each version.

```text
control write(x: &~[u8], b1: bool, b2: bool, b3: bool, b4: bool, b5: bool, b6: bool, b7: bool)
    ■ written
    ■ invalid
│ ? len(x) ≠ 2 → ■ invalid
│ ? b1 → x[1] ← 1
│ ? b2 → x[1] ← 2
│ ? b3 → x[1] ← 3
│ ? b4 → x[1] ← 4
│ ? b5 → x[1] ← 5
│ ? b6 → x[1] ← 6
│ ? b7 → x[1] ← 7
│ ■ written
╵

pub control trial(v: [u8], b1: bool, b2: bool, b3: bool, b4: bool, b5: bool, b6: bool, b7: bool)
    ■ result {state: [u8]}
    ■ refused
│ ~s := v
│ Δ write(~s, b1, b2, b3, b4, b5, b6, b7): written │ invalid → ■ refused
│ ■ result {s}
╵

//! run trial([77, 88], false, false, false, false, false, true, true) => done result {[77, 7]}
```

Each assignment leaves the vector length alone. The seventh index
check nevertheless runs out of search steps. In a second file keep
the first length check and replace each of the seven assignments as
shown for the first, retaining its own condition and value.

```text
│ ? b1 →
│ ┆ ? len(x) ≠ 2 → ■ invalid
│ ┆ x[1] ← 1
```

For a third file start with the original and change just the sixth write
to `│ ? b6 → x ← []`. Replace the text after `=>` with
`stuck X7 E-Index`. This time the last access really can fail.

| Version | Result of the check | Queries | Diagram nodes |
| --- | --- | ---: | ---: |
| One length check | [J6] at the seventh write | 22 | 3,196,411 |
| Length checked in each arm too | 42 certificates, zero failures | 45 | 6,010 |
| Sixth arm empties the vector | [P5] at the seventh write | 22 | 423,259 |

The two good runs each agree with the erased semantics. The third gets
stuck in the oracle. The node counts cover **all** queries. The limit
of 2,000,000 steps is per query. [J6] reports an undecided obligation,
whereas [P5] gives a history on which the bound can fail.

*Since 22 December 2026* the three versions take @WRITE, @GUARDED and @EMPTIED
nodes, and the first is accepted. The [review](review.md) has the three
causes (section 5, RC58): a name has its length across a join because the
checker reads it once for all versions that agree, a premise that leaves a
candidate no choice stays out of the diagram, and a model gives written
vectors their values. What follows was the plan before that.

First try proving a length equality at a join with the existing kernel.
Measure the cost of the new proof as well as the index checks it helps.
Keep the resize refusal. Repeat the measurement on the importing queue
program before drawing a conclusion about that program.

Two further experiments follow [AnTT's work on unfolding and caching](https://github.com/anthropics/rattle/blob/main/antt/README.md).

1. Try congruence before opening a large function body. If that is
   insufficient, unfold under [I8]. Compare the accepted and refused
   programs, the certificates and the search counts. Making a function
   opaque to callers by a new rule would require a language decision.
2. Reuse checked declarations between edits. Include all proof
   dependencies, including the bodies actually unfolded, the contracts,
   type definitions, host assumptions, target and versions of the rules.
   Check the certificate against the current obligation before accepting
   a hit. For each dependency, make a change that invalidates a previous
   proof and compare a warm check with a clean check. A caller and its
   callees' signatures alone cannot identify the proof.

## 4. A trust report for phase 7

The [Rattle trust model](https://github.com/anthropics/rattle/blob/main/rattle/docs/THREAT_MODEL.md)
explains why a program should list every foreign axiom it uses.
The [phase 7 plan](../redesign-plan.md) calls for `vnc check --trust`.
For the v2 compiler the proposed command is `vn2 check --trust`.
Give each assumption a stable line and sort the lines so that a review
can show what changed. Include the following.

- Each `extern control`, its qualified name, effects, whether it can
  suspend or be cancelled, precondition, promised outcomes, `⇐`
  conditions and borrowed origins. Flag when [I10] allows the checker
  to assume equal answers on equal inputs. Follow the full purity rule,
  including its exclusions for asynchronous work, resources, cells,
  promises and futures.
- Each `extern resource` and the host's duty to release it on a fault.
- Every exported C entry point and the preconditions, ownership, lifetime
  and aliasing obligations of its caller.
- The target, width of `usize`, arithmetic and floating point assumptions,
  resource limits, what can give `exhausted` or `deadlocked`, and the
  policies and unproved assumptions in force.

A useful test changes a host promise without changing its name or types.
The report must show the difference. A second test changes only the
order of independent declarations and expects identical output.

## 5. Mechanization and examples

Decision D6 schedules a staged proof in Lean 4. Begin by naming one rule
of the [kernel](../../v2/src/kernel.rs) and proving that accepting its
certificate entails the stated claim. Extend the argument to the
[certificate reader](../../v2/src/certificate.rs), diagram operations,
integer arithmetic and the fact axioms. Keep an explicit list of what
remains trusted, including the connection from a source program to
the obligations given to the kernel.

Rattle distributes [guides for agents](https://github.com/anthropics/rattle/tree/main/skills).
A short Villanelle `SKILL.md` should pair small accepted programs with
nearby refusals. Show the formatter, how to read a counterexample,
how to prove a bound and how to justify `⊥`. Include a borrow, a view,
a cell, a promise and a cancelling `await first`. Demonstrate a repair
that preserves the original contract.

## 6. Work to defer

- **Permanent invariants on records.** Two consecutive pushes can leave
  parallel vectors unequal between the calls. A fault after the first
  write leaves that write visible in a cell. Try 1A and 1B before choosing
  where a record invariant would have to hold again.
- **Static levels for waits.** Keep [E-Rest] and `deadlocked`. An outside
  sender can still answer, and one ready operand can settle an
  `await first`. Any later warning about cycles must account for both.
- **Exporting core programs to Lean 4.** A separate proof that a sort
  returns a permutation would be useful. Defer a general exporter until
  after phase 8.

## 7. Decisions when the two proposals are scheduled

1. Should a signature list the fields that a helper may change? The
   recommendation is an explicit frame as in 1A. The alternative is to
   lend only the field or a view and state needed facts in the contract.
2. Should an origin name a field of a parameter? The recommendation is
   to allow a checked field path as in 1B. The alternative is to keep
   the whole root and prove the other bounds again.

Both choices require the author. A change to either rule starts with
the specification, positive and negative examples and the fresh-opening
case from 1C.
