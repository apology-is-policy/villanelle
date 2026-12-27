# What a program may do, and in which order: a proposal for phase 6

**State: accepted by the author on 25 December 2026, with the recommendation of each question of section 10.** Written on
24 December. Step 1 of section 9, the rules, is written since 25 December, and section 11 says where. Step 2 is built since the same day
and step 3 since the day after ([review](review.md), sections 11.20 and 11.21). Step 4 has its rules, its check and its first policy in a program since
26 December (section 11.22), and the one for the settings server since the day after ([policies](policies.md), policy 2). The programs quoted are in the repository. What is said of them was read by hand and not checked by a tool.
Sections 1 to 10 are as they were accepted.

Ground: the [plan](../redesign-plan.md), phase 6; [what phase 6 can know](analysis.md); the [core](core.md), section 6.11.

## 1. The question

The checker proves today that every outcome is handled, that every resource is finished, and that no index is out of
range. It says nothing of order. Nobody is told when a change makes the server accept a client before it has read its log.
The change type-checks, its signature stays the same, and every outcome is still handled.

Phase 6 adds one kind of statement: *no run of this control does that, in that order*. The plan lists five uses: policies,
protocols of resources, contracts of behavior, explanations, and the equivalence of two bodies. This proposal gives the
first four one form and one analysis, and puts the fifth last.

## 2. The form: a policy is drawn

A policy is a small machine with named states. It is drawn as the decisions of Rails are: a state has a line for each
operation that matters in it, with the alternatives of that operation and where each leads. `⊥` marks what must not happen.

```text
┄ The server accepts nobody before it has read its log.
policy recovers_first
│ starting
│ ├ admission.start: ready → open │ failed
│ └ queue_accept → ⊥
│ open
╵

require start_configured satisfies recovers_first
```

The rules:

1. The first state is where a run begins. An operation that a state does not name leaves the state as it is.
2. An operation that a state names has all its alternatives there, as a decision has ([C2]). An alternative without an
   arrow stays. When an operation gets a new alternative, each policy that names it is refused until it says where that leads.
3. `op → ⊥` needs no alternatives, since it forbids each of them, a new one too.
4. `uses file.write → ⊥` stands for every operation whose signature has that effect.
5. `■ → ⊥` in a state says that the control may not end there. `■ a → ⊥` says so of one alternative.

A run of a machine is in one state at a time, so a refusal can name it: "`queue_accept` can happen in the state `starting`
of `recovers_first`", followed by the shortest history that gets there.

**The other way to write it** is a regular expression over events, which the plan names. The policy above would be
`(¬(admission.start.ready │ queue_accept))* ; (ε │ admission.start.ready ; any*)`. It says the same, and it is hard to read
as soon as something is forbidden *until* something else. It has no names for the message, and a new alternative of an
operation falls silently under `¬` or `any`.

## 3. Policies for one resource

The order that matters often belongs to one thing: this connection, this file. A policy can therefore have a subject:

```text
┄ A connection that has failed is not read or written again.
policy quiet_after_failure(c: queue_connection)
│ up
│ ├ queue_read(c):  received │ disconnected → down │ failed → down │ cancelled
│ └ queue_write(c): wrote │ disconnected → down │ failed → down │ cancelled
│ down
│ ├ queue_read(c)  → ⊥
│ └ queue_write(c) → ⊥
╵

extern resource queue_connection keeps quiet_after_failure on fault release
```

It speaks only of operations that are given `c`, and each connection has a state of its own. Written at the resource
(`keeps`), it is in force wherever a connection is used, and no control has to ask for it. This is the protocol of the plan.
An operation that changes the state has to be given the resource exclusively or by value. `queue_read` and `queue_write`
take it shared today, so that part of their signatures would change.

**What works without it.** A type for each state can be written today: `begin` takes an `idle` and gives an `active`, and
only an `active` can be committed. That is the better way where the states are few and every operation may consume the
value. It is clumsy where an operation is repeated in a loop, or where the state depends on the alternative of a read.

## 4. What is an event

The [core](core.md) observes completions of host operations, `emit`, and the release of a resource by a fault. In
`recovers_first`, `admission.start` is no host operation. It is a control of the program. With host operations alone the policy
would have to say what recovery consists of (`queue_segment.read`, …, and that none comes after), and it would say it wrongly
for an empty log.

So the proposal is that a policy may name the completion of any control, the program's own too. A contract of behavior
(section 7) uses host operations and `emit` alone, since a refactoring that only moves code must not change it.

## 5. What it means

A policy is state that only the checker and the oracle see. In the oracle a run carries the state of each policy that is
in force, and an event that leads to `⊥` makes the run *stuck*, as an arm `→ ⊥` that is taken does. Compiled code has
no trace of it.

This has one great advantage: everything that tests the checker today tests this too. An accepted program is never stuck, a
refused one is run to see whether it can be, the generator writes policies, and the mutants change them.

## 6. How it is checked

**One body.** The checker already knows, for each statement, the set of histories in which it is reached, as a diagram (BDD).
With a policy it keeps one such set for each state. An operation moves the histories of each of its alternatives to the
state where that alternative leads. A loop repeats this until nothing is new, at most once for each state. No path is
listed, so 48 independent decisions are no more than 48 small steps. v1 listed them and stopped at 14.

**Impossible histories.** Before a violation is reported, the fact logic is asked whether the history can happen, as it is
for `→ ⊥` today. What it cannot exclude is reported, and [analysis.md](analysis.md) lists what that is.

**Calls.** A control is summed up in triples: the state before, the alternative it ends with, the state after. There are
finitely many, so recursion ends too. The checker works them out; nobody writes them.

**Tasks.** The turn passes only at an `await`. So the checker works out what one turn of any task can do to the state, and
takes at each `await` that any number of such turns happened. No interleaving is listed. The price is exactness: a task that
relies on another having acted first is refused, unless the order is in the program.

**A stored resource.** A connection in a vector or in a cell has the state in which it was put there. The checker does not
know which one that was. It takes every state in which the program stores a resource of that type, and the program can
decide on the state again with the next operation. The other choice is that a policy names the one state in which its
resource may be stored, which is stricter and needs a word more.

**The certificate** is the set of histories for each state at each statement. The kernel checks that every step stays
within it, which needs no search.

## 7. Contracts of behavior, and explanations

`vn2 contract FILE` writes, for each public control, its signature and the smallest machine that has its events, in the form
of section 2. The file is committed beside the program. `vn2 contract --check FILE` compares: a new order of events that
the old machine does not have is an error in CI, with the shortest example, until the file is written again. The review of a
change then shows the change of behavior as a change of text. A recursive control can have no such machine
([analysis.md](analysis.md), section 4). For it the command gives a larger one, and says so.

`vn2 explain FILE LINE` answers "how do I get here?" with the histories in order, shortest first, from the same sets.

## 8. What it will not prove

A third property of the port was the first one that I wanted: *a log file is removed only after the copies of its jobs are
on the disk* (`log_sync.rails`, `log_retire.rails`). It cannot be proved this way. Whether copies wait for a sync is a
value there (`copies: none │ waiting │ doubtful`), and it lies in a cell that other tasks open between two turns. The control
`confirm` answers `confirmed` without a sync where the value is `none`. That this happens only when nothing waits is a
statement about data and order together: *while `copies = none`, the policy is in the state `clean`*.

The language has no invariant of a cell, for this or for any other fact (`two_openings` in [analysis.md](analysis.md)). I propose
to leave it out of phase 6, to record how often it is missing, and to bring it as a proposal of its own if it is often.

So of the three properties, two can be proved by this analysis as far as I can tell by hand, and one cannot:

| Property of the port | Read by hand |
| --- | --- |
| `recovers_first` | Holds, by the order of the calls in `run_configured` alone |
| `quiet_after_failure` | Holds in `leases.rails`, where both operations end the control after a failure. How the client goes on afterwards I have read only in part |
| Files are removed after a sync | Holds by the value in the cell; needs an invariant that the language does not have |

## 9. Order of work

1. **On paper**: the rules in the surface, the core and the fact logic; three policies for the settings server and three for
   the port, by hand. The exit of phase 6 asks for three that are real.
2. Policies on controls without tasks: reader, oracle, checker, kernel, generator. Then the stress control with 48 decisions.
3. Tasks, and the settings server from end to end.
4. Policies with a subject.
5. The contract of behavior and its check in CI, with a change that a comparison of signatures misses.
6. Explanations.
7. The equivalence of two bodies. The exit of phase 6 does not ask for it, and the formatter and the expansion are certified
   without it.

Proposals 1A (`modifies d.puts_total`) and 1B (`tube: &~Tube ∈ s.tubes`) of the [comparison](rattle-proposals.md) let more
facts live through a call, so that fewer impossible histories are reported. I would decide them after step 3, when the number of
false reports in two real programs is known.

## 10. The questions, and the answers

The author took the recommendation each time, on 25 December 2026.

| # | Question | Recommendation, and the answer | The other way |
| --- | --- | --- | --- |
| 1 | How is a policy written? | Drawn, as in section 2 | A regular expression |
| 2 | What may it name? | The program's own controls too | Host operations and `emit` alone |
| 3 | What is the protocol of a resource? | A policy with a subject, kept at the resource | A type for each state, which can be written today, and nothing new |
| 4 | In which state does a stored resource come back? | In any in which the program stores one | In the one that the policy names for it |
| 5 | When does the equivalence of bodies come? | Last, after the exit | Within the exit |

The names `policy`, `require … satisfies` and `keeps` are provisional.

## 11. The rules, 25 December 2026

Step 1 is on paper: the form in the [surface](surface.md) ([Y13], [U30] to [U32]), the meaning and the check in the
[core](core.md) ([W19] to [W21], sections 6.13 and 7.9), the certificate in the [fact logic](facts.md) ([V6]), and
[seven policies by hand](policies.md). Writing them settled what the sections above leave open:

- **What a policy sees** (section 4) is what happens under the control that it is required of, by the rule that effects have.
  Two requests that are served side by side do not disturb each other's policy.
- **`op → ⊥`** (section 2) forbids that the operation begins, and that one which is under way ends in this state.
- **A line gives `fault`** where the operation can fault, beside its alternatives (section 2, rule 2).
- **A line of its own stands before `uses`** (section 2, rule 4), so a state can forbid an effect but for one operation.
- **A loop** repeats until nothing is new (section 6). That is at most once for each state only where the histories around the loop do
  not matter. Where they do, it can be more often.
- **Cancellation** is a step like any other alternative, although the trace has no event for it.
- `quiet_after_failure` was read through (section 8). It holds.

**Step 5 is on paper since 27 December 2026**: the contract file in the surface ([Y14], [U33], [U34]), its machine in the
core as a **behavior** ([W22], section 6.13, [PL8]), and what it says and leaves out in the [analysis](analysis.md),
section 7. Two things differ from section 7 above, and one is added:

- **A contract also has `spawn`, `cancel` and `next`**, beside the operations of the host and `emit`. With those alone a server
  that spawns the task that accepts clients before it has read its log would have the contracts of one that does it after.
  Code can still be moved without a change of the contract.
- **A contract is of one thread**, and each control that is spawned has its own.
- **A program that does less** than its contract is accepted with a note.
