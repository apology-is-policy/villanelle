# Review of the v2 implementation of 21 and 22 November 2026

Status: **open**, 23 November 2026. This is the record of what the v2 crate
is verified to do and what it is not. It governs the status statements of the
[index](README.md), of [`oracle.md`](oracle.md) and of the repository's
`README.md`: where one of them says more than this document, this document is
right.

[Index of the v2 design](README.md) · [Oracle and crate](oracle.md) ·
[Core calculus](core.md) · [Fact logic](facts.md) · [Surface](surface.md) ·
[Plan](../redesign-plan.md)

## 1. What was reviewed, and how

The implementation of 21 and 22 November is commits `eb4a6b6` to `17423c9`:
13 commits and 54,802 added lines in two days. It took the crate from the
oracle of slice 1 to an erased interpreter, a generator, mutations, the Rails
reader and formatter, a checker with fact logic and kernel, call expansion and
an LLVM backend for slices 1 to 3, and an oracle for slice 4. Its documents
called slices 1 to 3 complete through phases 2, 3 and 4.

The review was made on 23 November at the author's request. Four reviewers
worked independently, one each on the checker, the backend and expansion, the
oracle and erased interpreter of slices 2 to 4, and the Rails reader. Each was
asked to break its part with small programs and to keep every program. Two
further probes ran the generator and its mutants through the oracle and the
checker, and ran the checker over every control of the conformance suite that
has a stuck run. At least one finding of each reviewer was reproduced by hand;
those are marked **(reproduced)**.

The 561 probe programs are kept outside the repository. A finding is closed
when it is fixed and a test for it is in `v2/tests/`; section 9 records that.
Line numbers refer to `17423c9`.

## 2. Verdict

The code is real and much of it works. It is not verified to the standard
that the plan and the checkpoint rule set, and no slice meets its exit:

- What looked like fuzzing is one fixed program (section 4).
- The checker accepts programs of slices 2 and 3 that are stuck in the
  oracle, and its kernel does not check what the fact logic requires of it
  (section 5).
- The oracle is wrong for fault boundaries, and the erased interpreter
  repeats its structure (section 6).
- The backend emits a double free for checked programs (section 7).
- The reader reads 1 of the 17 corpus files, and the formatter deletes
  comments (section 8).

The code stays. It is requalified slice by slice (section 10).

## 3. What each slice still owes

The plan builds phases 2 to 4 as vertical slices, and a slice passes
specification, oracle, checker, backend and differential fuzzing before the
next begins. The exits are those of the [plan](../redesign-plan.md), phases 2
to 4. The checkpoint rule asks for a test that accepts and a test that rejects
for every clause implemented.

| Requirement | 1. Scalars and decisions | 2. Data | 3. Borrows | 4. Tasks |
| --- | --- | --- | --- | --- |
| Oracle: accepting and rejecting test for each clause | Met: 41 files, 126 runs, 12 rules, 15 stuck states, 9 refusals | Met since 24 November: 100 files, 358 runs, 20 rules, 18 stuck labels, 15 clauses of refusal. The bulk operations that the author added on 2 December 2026 have a rule file of their own since that day (`op_bulk.core`, 31 runs, each alternative of each and a stuck run for each condition a program could get wrong; `checked_bulk.core`, 26 runs that compiled code runs too), and `take` one more file that compiled code runs (`checked_take.core`, 29 runs, each path from a tail, RB15). Requalified since 23 November: the fault-boundary rules (RO1, RO3, RO4), pure operations (RO8), the operands and contracts of the built-in operations (RO9, RO10), and on 24 November the rules of the data: a file for each rule with the runs that apply it and the runs that are stuck by it, the order of release under a fault (RO12), and 38 refusals of the reader. Since 1 December an outcome type that names a control may stand in a declaration and before the control (RO13), and since 3 December equality on structs and variants has a rule file of its own ([E-Compare], `e_equality.core`, 21 runs, held against the checker; `checked_equality.core`, 16 runs that compiled code runs too) | Met since 24 November: 25 files, 216 runs, 13 rules, 3 stuck labels, refusals by [C1]. A file for each rule of the borrows ([B1] to [B5], the operands that lend, views, and the loans of the checker), with the runs that apply it and the runs that are stuck by it; a run stuck by a dead borrow says what ended it, and the test holds the cause of each of the 67 (an assignment, a read, a borrow made, a move, a change of shape, the end of a scope, a write of the host). The reader asks for `&p` where a borrow type is expected (RO14); a formula reads through a live borrow only (RO15); a function makes no borrow of its argument (RO16); passing a borrow is no access (RO17); a host writes behind an argument lent exclusively, and the write ends the borrows made through it (RO11). Since 24 November compiled code runs such hosts as the oracle does (RO6, RO11) | Met since 24 November: 11 files, 95 runs (72 compared with the erased semantics), 11 rules, 10 stuck labels, and 23 refusals of [W10] to [W12] and [TK1]. A file for each rule of the tasks ([E-Run] to [E-Stop], and [E-Exhaust]) with the runs that apply it and the runs stuck by it, and each stuck run is stuck in the control and the state the test lists. The rules answer RT1 to RT4 since that day, and the oracle holds RT1 to RT3: a run of an extern control is a run whose root waits for the operation and can be withdrawn, the operation that an owner awaits is withdrawn when the fault of a member reaches it, and a step that would pass the capacity ends the execution `exhausted`. The host of the instrumented profile cancels the root of the innermost run only |
| Checker: accepting and rejecting test for each clause | Met | Met since 1 December 2026. The findings of the review in this slice are closed since 23 November (RC2 to RC8, RC20, RC21, RC23, RC24), with tests that run each program in the oracle as well; since 24 November the checker is held against the oracle on the rule files of the data, control by control: of their 124 controls it refuses the 62 in which a run is stuck and accepts 59, and the other three are refused by a clause that goes by the type of a name or by the allowance of a caller where no run is stuck; with `op_bulk.core` since 2 December 2026, 134 controls, 67 refused and 64 accepted. The instances of [A3] to [A6] are held against real values since 24 November: every instance that the search makes for terms over values of the oracle is true, a wrong value makes the instance of its axiom false, and each axiom is a statement of a program that the checker proves beside one that a run finds false and the checker refuses (49 controls: 21 refused, 23 proved, and five that are true and not proved). RC26 is closed since 1 December by the author's decision: [J1] and [J3] of the fact logic say that a decision gives the constructor, so three of the five are outside the logic, as the other two are by [A3] (the elements of a vector literal) and by the text library (what `len` counts in a string). Since 14 December 2026 the length of a string literal is of [A3], with its scalar boundaries at numerals (the author's choice, oracle section 16.213): of 52 controls 23 are refused, 25 proved, and four are true and not proved, the three of RC26 and the elements of a vector literal. The shapes that the generator writes since 24 November (a boundary in the work of another, `recover ↑ ℓ` of a loop further out) have six programs that are stuck and rejected and six controls that are accepted and compiled | Met since 1 December. Each clause of the borrows and of the loans has a program that is stuck and refused beside one that runs to its end and is accepted, in the rule files of the borrows and the clause tests of the loans below; [RM7], which takes two elements of one vector as one place, refuses where no run is stuck, as it is meant to. Since 1 December the 34 worked examples of the reference model (sections 4 to 10 of `references.md`) and the programs of the tests of [I7], [I9] and [O3] beside them run in the oracle too (`references_shared_and_exclusive_examples_4_to_6`, `references_loops_and_views_examples_7_to_10`, `borrow_and_view_facts_i7_and_i9` in `v2/tests/checker_slice3.rs`; before, they were checked by verdict alone). That is 43 programs and 57 runs. The 15 accepted programs run to their end, and 25 of the 28 rejected ones are stuck in a run. Three are refused where every run ends: example 5.9 by [RM7], which takes two elements of one vector as one place, and two programs after a call that lends a view, by [I9], which leaves the name it writes with no fact. Two programs got what shows their stuck state: a caller of `wrong_origin` that writes `y` while it holds the payload, as the `∈ a` of the contract allows, and a read through the exclusive field of a view whose shared field ended it. Since 24 November a loop renames every place its body lends exclusively, so a borrow bound in the body no longer leaves the facts of the name it writes in place (RC1: six programs stuck and refused, three accepted), and the checker is held against the rule files of the borrows, control by control: of their 84 controls it refuses the 39 in which a run is stuck, each by the clause that excludes the stuck state (a loan for a dead borrow, [O2] for a moved name, [P5] for an index), and accepts 35. Four are refused where no run is stuck, by rules that go by places ([RM7]: elements overlap; [L2]: a use of a view uses each of its borrows) or because a write through a field of a view leaves its root with no fact ([I7], [I9]); in three pairs a run is stuck in a control that keeps its contract, by what a caller or a callee did, and the checker refuses that one. Found and closed on the way: RC27 (an assignment through a moved borrow name was accepted). Since 24 November the loans have a test for each clause (`v2/tests/slice3/l_loans.core`, 65 controls): 28 rows of [L1] to [L5], each a control in which a run is stuck and the checker refuses the control that broke the rule, by [L3] or [L4], beside one that runs to its end and is accepted; a test with two rules of the loans taken out fails on six rows. Found and closed there: RC28 (a function in an operand hid a read of a name that the statement lends; accepted and stuck) and RC29 (`■ ok {len(&v)}` was refused), and [L5] of the core says what the checker does, that a use of a view uses each field in its own mode. Since 24 November the checker accepts every generated program with borrows of the campaigns below; found and closed there: RC30 (a name bound within the loop that `recover ↑ ℓ` restarts was live after it, and a valid program was refused). It rejects every mutant of them that a run finds stuck (the row of mutations below). RC33 closed on 25 November. An ordinary call updates both exclusively lent fields of one record and preserves its untouched fields (section 5). RC36 closed on 1 December (found by the mutants of slice 4): what a contingency that restarts a loop keeps alive is live throughout the work of its boundary, and three stuck programs are refused beside three that end and are accepted (section 5). RC37 closed the same day (found by the campaigns of seeds 1 to 10,000): a restart of a loop keeps alive only the names that outlive it, so four generated programs that it refused are accepted, and four stuck programs beside them are refused (section 5) | Met for the task clauses. The checker and oracle are held against all 160 controls in the 11 task rule files. Eighteen controls are refused where a run gets stuck and 134 are accepted. In four further pairs a run gets stuck in one control and the checker refuses the control that broke its contract. The clause tests in `v2/tests/checker_slice4.rs` exercise preconditions at spawn, await and run, set ownership ([O2], [O5]), stopping permissions ([TK4]), member faults ([F1]), effects ([F3]), coverage of `empty` ([C2]) and task-set loans ([TK3], [L3]). The first checker checkpoint caught 18 deliberate mutations and the TK3 tests caught six more. RC31 closed on 25 November. RC32 closed on 1 December: the author chose to drop [TK4]'s condition on the payload of an awaited extern control, and an oracle run refuted the premise of that choice (a member stopped by a root cancellation holds the payload, and the run is stuck); the condition stays, held by `a_stopped_member_can_hold_the_payload_of_its_awaited_extern_control_rc32`. Ordinary calls use the same cumulative field updates as spawns (RC33) |
| Generator reaches every construct of the slice (phase 2 exit) | Met since 23 November (section 9, RG1) | Met since 23 November for the constructs, and since 2 December 2026 for the bulk operations of that day (RG15): `generate::valid_data` (`vn2 fuzz --slice 2`) writes the data of the slice and the operations on it, resources with the obligations they bring, captured outcomes, faults, and lexical and named boundaries, valid by construction as slice 1 is, and reaches all 59 constructs that `generate::DATA_CONSTRUCTS` lists, beside the 61 of slice 1. Since 24 November it writes the three shapes that were missing. Of the first 300 programs, 105 have a boundary in the work of another, 63 a `recover ↑ ℓ` and 19 one of a loop further out than the body the boundary stands in; 148 have an operation with a parameter of an outcome type and 130 one with such a payload field (RG7) | Met since 24 November for the constructs: `generate::valid_borrows` (`vn2 fuzz --slice 3`) is the generator of slice 2 with the borrows, valid by construction: for each name on each history it keeps the loans the name holds, a statement does not use what a live loan lends against its mode, and a borrow ends where the generator stops mentioning every name that holds it ([L2]). It writes borrows of names, fields and elements, borrows through borrow names, copies and moves of them, writes through them, borrow names and borrows of them as operands, controls with borrowed parameters, and extern controls whose payloads borrow places within their arguments; the seeded hosts write behind the arguments lent exclusively and lend every kind of place. Since 30 November a defined control gives a borrow of a place behind a borrowed parameter now and then, `&τ ∈ p`, or `&~τ ∈ p` where `p` is exclusive ([L4]), and a caller's payload name holds what the argument lends (RG10): of 900 programs, 182 have such a control (22 with an exclusive borrow) and 17 decide on one. It reaches all 23 constructs that `generate::BORROW_CONSTRUCTS` lists, beside those of slices 1 and 2, and the hosts lend every kind of place, in 300 programs (`generated_programs_with_borrows_run_to_an_end_and_reach_the_borrow_constructs`, `v2/tests/harness.rs`; the checker accepts 31 of them in `the_checker_accepts_generated_programs_with_borrows`). Over 900 programs the hosts lent 8,662 whole arguments, 709 fields, 43 fields of variants, 738 elements, 23 values and 38 keys of maps (8,691, 758, 42, 731, 23 and 38 before RG10 was closed). Found on the way: RG8 (a defect of the generator of slice 2), RC30 and RG10 | Met since 1 December for the constructs (partly since 30 November): on 1 December the forms of the tasks in the grammar of section 3 of the core and the rules of section 6.12 were read against `generate::TASK_CONSTRUCTS` and the rules that the harness test asks the runs to apply. Every form is written, the capture of an `await` or a `run` since RG14 closed the one gap, and the runs apply every rule. `generate::valid_tasks` (`vn2 fuzz --slice 4`) is the generator of slice 3 with the tasks, valid by construction. It writes async controls, defined and extern (half of the extern ones cancellable), awaited in the bodies of async controls and run from the others; an async signature takes and gives no obligation, and before every `await` the body ends what [TK4] forbids there. In the bodies of async controls it writes task sets: a set is bound where an `await` could stand, gets members by `spawn` (in a loop too, one an iteration), is awaited by `await next` with the count of each history ([TK6]: an alternative that the count excludes is `⊥`, and so is `empty` where the set has a member), counted and cancelled, and drained before the end of its scope by a loop of `await next` or by as many decisions as it has members ([TK2]). No set is available at a boundary, and a set whose producer says `faults` is bound only where the fault leaves the control ([TK5]). The seeded host cancels the root of a run in one run of four. Since 30 November a defined async control borrows a parameter of data now and then, `&τ` or `&~τ`, drawn from a source of randomness of its own: of seeds 1 to 900, the 576 programs in which none does are unchanged, text for text. A set holds the loans of the borrowed operands of its spawns until it is drained ([TK3]): the places stay lent while the set is available, whether or not a statement names it; the lender outlives the set; and a spawn into a set of the body around a loop lends shared, at the start of the loop body, and the later iterations and the statements after the loop see the loan held. Of the 900 programs, 324 have such a control, 60 spawn one (22 with an exclusive borrow), 52 await one and 101 run one (104 before RG12) (58, 23, 54 and 104 before RG10 was closed). Seed 591 spawned one in a loop until RG14 changed its program. Since 30 November such a control may give a borrow of a place behind a borrowed parameter in a payload too, as a control does (RG10), and a payload name of `await next` of borrow type holds every loan of the set ([TK3]): 153 of the 900 programs have a defined async control that gives a borrow, 30 spawn one, 31 have an `await next` on a set of one, 23 await one and 43 run one (44 before RG12). Since 1 December the work of a named boundary runs an async control now and then, which [W10] allows (RG12): 44 of the 900 programs have such a `run`, and the others are unchanged, text for text. Since 1 December an `await` or a `run` whose outcome may be held is captured now and then, `x := capture await f(ō)` or `x := capture run f(ō)`, and a decision takes the outcome later (RG14): 116 of the 900 programs capture an `await` and 80 a `run`, and the other 712 are unchanged, text for text. It reaches the 43 constructs that `generate::TASK_CONSTRUCTS` lists, beside those of slices 1 to 3, in 400 programs, whose runs apply every rule of section 6.12 of the core, [E-Run], [E-Turn], [E-Await], [E-AwaitHost], [E-Spawn], [E-Next], [E-Cancel], [E-Done], [E-MemberFault], [E-Stop] and [E-Exhaust] (the test asks for [E-Done] since 1 December) (`generated_programs_with_tasks_run_to_an_end_and_reach_the_task_constructs`, `v2/tests/harness.rs`), and the checker accepts the programs of the seeds in `the_checker_accepts_generated_programs_with_tasks`, seeds 1 to 31, 34, 50, 53, 102, 427 and 1647, each of which holds a way of being wrong, checked (again on 30 November, with the loans of sets, and again with the members that give borrows) by breaking the generator on purpose. The checker refuses:
- seed 34 without the discharge before an `await` ([TK4]);
- seed 25 with a payload of an extern async control that holds an obligation ([TK4]);
- seeds 14, 15, 25 and 26 with a set available at a boundary ([TK5]); with that break the generator itself stops on seed 63;
- seed 102 with the count of a set of a body around a loop taken as known in the loop ([P6]);
- seed 1647 with the count of a set that a loop spawned into taken after the loop as it was before ([O2]);
- without the fix of RG9, no program of seeds 1 to 2,000 since RG10 (seed 1236 was refused by [L3] before RG10 changed it); `a_loop_body_respects_a_borrow_bound_on_some_histories_rg9` (`v2/tests/harness.rs`) has the shape, stuck in a run and refused by [L3];
- seed 50 with a set that does not hold what its members borrow, or whose loans from a spawn in a loop are lost after the loop ([L3]; its runs are stuck by [B1]);
- seed 635 with a spawn that lends into a set of the body around a loop anywhere in the loop ([L3]; its runs are stuck, by a borrow whose place ended with the iteration); seed 427 was refused too until RG14 changed its program.

With an alternative of `await next` excluded on a set of one member, runs of seeds 5 and 28 are stuck. Over 900 programs, no program needs the limit on what a spawn in a loop lends, or the shared mode of such a spawn. The checker refuses what they prevent: `the_end_of_an_iteration_cannot_destroy_a_task_sets_lender_tk3` (`v2/tests/checker_slice4.rs`) and a second exclusive spawn in `mutations_of_the_loans_of_a_set_are_stuck_and_rejected`. Over 900 programs (since 30 November, with members that give borrows) the checker gives no answer on five. Seeds 75, 148, 161 and 848 are refused at the limit of [J6] or take more than ten seconds, as the load of the machine goes, all on the count facts of sets (RC34); seed 376 does one or the other by the splits of the theory check (RC35). Found on the way: RG9 to RG14. Runs whose observation depends on the order of the turns are written, for one where a member calls a host with an effect while its owner waits. `differential::depends_on_order` replays each run in the erased semantics with the oracle's answers and the first ready task at every turn, and again with the first waiting operation each time no task is ready, and `vn2 fuzz` counts the runs that then end otherwise or give another trace: over the 900 programs, 309 runs depend on the ready task of a turn and 1,364 on the waiting operation. The harness test of the 400 programs asks for at least 100 and 300 (they give 177 and 643 since RG14, with the runs that have a capacity; 211 and 709 before), and fails with either replay left as recorded. Since 30 November `vn2 fuzz --slice 4` gives each entry one run more with a capacity of a length or a count of a set, from none to two, drawn from a source of randomness of its own so that the other runs are those of before ([E-Exhaust], RT3): over the 900 programs, 2,796 of the 35,537 such runs end `exhausted`, in both semantics alike, and over the 400 programs of the harness test 1,275 of 15,769 (960 by a `spawn`, 191 by a `push` and 124 by an `insert`; 1,251 of 15,589 since RG14); the test asks for at least 500, and fails without the runs with a capacity or with the erased semantics blind to it. Compiled code has no capacity, so these runs are not compiled. Since 30 November `--native` gives the compiled program the host's choices (the row of compiled code below) |
| Oracle against erased semantics | 62 runs of the suite and 11,728 runs of 300 generated programs. Since 1 December, 400,492 runs of the 10,000 programs of seeds 1 to 10,000 give the same observation | The erased interpreter is a transcription of the oracle (RO7). Since 23 November it releases under a fault as the oracle does where one task runs (RO5; the part with tasks is open for slice 4), also after a boundary or a loop that did not run (RB12). 36,348 runs of 900 generated programs with data, resources, captured outcomes, faults and boundaries give the same observation; 3,732 of them end in a fault that leaves the entry and 1,338 with `terminate n`. Since 1 December, 398,798 runs of the programs of seeds 1 to 10,000 give the same observation | As slice 2. Since 24 November 36,396 runs of 900 generated programs with borrows, with hosts that lend from their arguments and write behind them, give the same observation; 3,590 of them end in a fault and 1,076 with `terminate n`. Since 30 November, with defined controls that give borrows (RG10), 36,456 runs of the 900 programs give the same observation; 3,518 end in a fault and 1,124 with `terminate n`. Since 1 December, 400,084 runs of the programs of seeds 1 to 10,000 give the same observation | Since 24 November the erased semantics releases as the oracle does where a task is stopped, or the fault of a member arrives, while the task is ready (RO5); the 72 compared runs of the 11 rule files give the same observation. The six defined-root runs and six runs covering defined awaits added on 25 November also agree. Since 30 November 70,590 runs of the 900 generated programs with async controls, task sets and the loans of sets of seeds 1 to 900 (`vn2 fuzz --slice 4 --seed 1 --count 900 --seconds 10`) give the same observation. Their seeded hosts choose the turns and the operation that completes, and cancel the root of the run in 6,059 of them; 7,327 runs end in a fault and 1,021 with `terminate n` (70,194 runs before the loans of sets were written). Since 30 November, with members and callees that give borrows (RG10), 71,074 runs of the 900 programs give the same observation; the hosts cancel the root of the run in 6,017 of them, 6,983 end in a fault and 944 with `terminate n`. In 309 of them the observation depends on the ready task that the host chose at a turn, and in 1,364 on the waiting operation it chose (`differential::depends_on_order`): the erased run follows the host's choices there. Since 30 November each entry has one run more with a capacity of a length or a count of a set, from none to two ([E-Exhaust]): 106,611 runs in all give the same observation, 35,537 with a capacity, of which 2,796 end `exhausted` in both semantics, by a `spawn`, a `push` or an `insert`. Since 1 December, with RG11 and RG12, the 900 programs give 106,791 runs with the same observation (2,812 exhausted; 106,293 and 2,698 since RG14), and seeds 1 to 10,000 give 1,166,343 (1,166,307 before RG13 was closed; 1,166,127 since RG14); 3,506 of these depend on the ready task of a turn and 17,527 on the waiting operation |
| Mutations rejected at the rate the author sets (phase 3 exit) | Seven kinds on generated programs since 23 November, and with those of slice 2 nine that apply since 24 November. Every mutant for which a stuck run was found is rejected: 769 of 6,851 mutants of 25 programs (761 of 5,403 with the seven kinds), and 72 in the suite. The checker accepts 4,951 for which none was found. Met since 2 December 2026, at the rate the author set: every mutant with a stuck run is rejected, and the audit explains 100 accepted mutants drawn at random, 95 equivalent and 5 valid, with no gap of the checker (drawn again with RG15; `v2/tests/audit/slice1.txt`; section 3, after the table) | Twelve kinds since 24 November: the seven of slice 1, in the bodies of boundaries too, and a statement removed, two statements in each other's place, a clone consumed, `faults` removed and `on fault release` removed. Every mutant for which a stuck run was found is rejected: 1,460 of 13,176 mutants of 40 generated programs; `resolve` refuses 1,675, and the checker accepts 9,413 for which none was found (21 of the mutants are of the kinds of slice 3, since 24 November: a payload of `get` borrowed after a later statement; none is stuck), and gives an answer in ten seconds on every one (since 24 November, when the programs began to bind a value that an operand lends to a name first, RO14; before, 1,454 of 13,073). A program written for the five kinds has a stuck mutant of each, in the states X1, X2, X5 and X8. Met since 2 December 2026, at the rate the author set: every mutant with a stuck run is rejected, and the audit explains 100 accepted mutants drawn at random, 98 equivalent and 2 valid, with no gap of the checker (drawn again with RG15; `v2/tests/audit/slice2.txt`; section 3, after the table) | Sixteen kinds since 24 November: the twelve of slice 2 and four for the borrows, each aimed at a borrow that a run uses after it ended: a borrow made in the other mode, with the type of the name it is bound to; a borrow of the same place in the other mode, or an access of its root, before a statement that mentions the name that holds it; and a borrow of a name of borrow type after a later statement. Every mutant for which a stuck run was found is rejected: 1,261 of 11,088 mutants of 40 generated programs; `resolve` refuses 1,408, and the checker accepts 7,948 for which none was found, and gives an answer in ten seconds on every one. The four kinds make 508 of them and only 20 with a stuck run: the generated programs give them few conflicts, since most of their borrows are of names that nothing writes or moves afterwards (19 of the 83 borrows bound to names are mentioned after the statement that binds them). A program written for the four kinds has a stuck mutant of each in the controls where the kind meets a conflict and in no other, in the states X4 and X2 (`mutations_of_borrows_are_stuck_and_rejected`). Since 30 November, with the controls that give borrows (RG10, which changed 13 of the 40 programs), 11,301 mutants: `resolve` refuses 1,423, the checker rejects 1,783 (1,280 of them with a stuck run) and accepts 8,095 for which none was found; the four kinds of the borrows make 512 of them, 18 with a stuck run, each rejected. Open: generated programs whose borrows meet conflicts. Met since 2 December 2026, at the rate the author set: every mutant with a stuck run is rejected, and the audit explains 100 accepted mutants drawn at random, 92 equivalent and 8 valid, with no gap of the checker (drawn again with RG15; `v2/tests/audit/slice3.txt`; section 3, after the table) | Nineteen kinds since 30 November: the sixteen of slice 3 and three for the tasks, each aimed at a rule of the tasks that a run can find broken: a `spawn` written twice ([TK2], [TK6]), a loop that drains a set removed ([TK2]), and the statements from an `await` to the end of their body put in a lexical boundary whose contingency is `⊥` ([TK5], [F1]); the statement that ends a resource swapped with the `await` after it ([TK4]) is a swap of two statements already. None of the three applies to a program of slices 1 to 3, whose mutants are as they were, mutant for mutant. Over 40 generated programs with tasks (`vn2 fuzz --slice 4 --seed 1 --count 40 --mutants --seconds 10`, measured again on 30 November with the members that give borrows, RG10, which changed 14 of the programs), 18,107 mutants: `resolve` refuses 2,493, the checker rejects 3,216 (2,222 of them with a stuck run) and accepts 12,392 for which none was found. Since 1 December, with a `run` in the work of a named boundary (RG12, which changes seeds 11 and 18 of the 40), 18,000 mutants: 2,474 refused, 3,192 rejected (2,240 with a stuck run), 12,329 accepted with none found, and the same four of seed 18 accepted and stuck (RC36); one of seed 39 takes more than ten seconds. Since 1 December, with the captures of RG14 (which change seeds 2, 6, 10, 12 and 37 of the 40) and RC36 closed, 17,878 mutants: 2,427 refused, 3,229 rejected (2,259 with a stuck run), 12,221 accepted with none found, and none accepted and stuck; the program of seed 18 is as it was, and its four are rejected (its 469 mutants: 55 rejected, 47 with a stuck run, where the checker before the fix rejected 51, 43); one of seed 39 still takes more than ten seconds. Until RC36 was closed **four were stuck and accepted**, all `ExtendBorrow` mutants of seed 18: a defect of the loans of slices 2 and 3 that the mutants of slice 3 did not meet (RC36). On two more, of seed 39, the checker gave no answer in ten seconds; checked alone, it refuses each by the limit of [J6], after 18 and 79 seconds of processor time (the control of seed 18 and the program of seed 39 are as they were before the loans of sets). The three kinds make 150 of the mutants, 20 of them with a stuck run, each rejected: a second `spawn` 29 (two stuck), a drain removed 20 (12 stuck), an `await` in a boundary 101 (six stuck). A borrow in the other mode and an access of the root before a statement that mentions a holder make 68 mutants each, 7 of each with a stuck run, each rejected. Before the loans of sets the campaign gave 18,027 mutants, 2,341 of them stuck and rejected, and with the loans but before RG10 17,972, 2,209; the same four were stuck and accepted each time. A program written for them has a stuck mutant of each kind in the controls listed and in no other (X6 where a second member takes an alternative that the count excluded or a member's fault reaches `⊥`, X5 where a set leaves its scope with members), a swap that leaves a lock held where a member is stopped (X8), and the checker rejects every stuck mutant of it (`mutations_of_tasks_are_stuck_and_rejected`, `v2/tests/harness.rs`). Each kind broken, and the checker without its checks of [TK5] or of [TK4], fails that test. Since 30 November a task set into which `&p` or `&~p` was spawned is a holder of that borrow for the kinds of slice 3 ([TK3]): a borrow of `p` in the other mode, or an access of its root, before a statement that mentions the set. A program written for it has three mutants of each of the two kinds: the two before the first `await next` are stuck in the member (X4 [B1]), and the one after the member has left is refused by [L3] alone. A second exclusive spawn of the same place is stuck too, and the checker rejects every stuck mutant (`mutations_of_the_loans_of_a_set_are_stuck_and_rejected`); without its set holder at a spawn it accepts some. Met since 2 December 2026, at the rate the author set: every mutant with a stuck run is rejected, and the audit explains 100 accepted mutants drawn at random, 89 equivalent and 11 valid, with no gap of the checker (drawn again with RG15; `v2/tests/audit/slice4.txt`; section 3, after the table) |
| No generated checked program is stuck over a long campaign (phase 3 exit) | The checker accepts all of 300 generated programs, none of which is stuck in 11,728 runs, and 5,403 mutants of 25 of them gave none that was accepted and stuck. Since 1 December, seeds 1 to 10,000 (`vn2 fuzz --seed 1 --count 10000 --seconds 10`, five minutes): none of the 400,492 runs is stuck and none differs from the erased semantics; the checker accepts 9,992 programs and gives no answer on eight, five at the limit of [J6] and three after ten seconds. Since RC35 and RC38 were closed (3 December), the same campaign: none of the 400,492 runs is stuck and none differs; the checker accepts 9,995 programs and gives no answer on five: seed 326 after ten seconds and seed 4668 at the limit of [J6], neither answered before, and seeds 2929, 4677 and 9950 at the limit of [J6], which the search before RC35 accepted (RC39, subsequently closed). Six of the eight without an answer before are accepted (seeds 940, 2133, 2694, 3938, 5499 and 9819). The author accepted 10,000 programs as the long campaign of the phase 3 exit on 2 December 2026: met. | The checker accepts all of 900 generated programs with data, resources, captured outcomes, faults and boundaries, none of which is stuck in 36,348 runs (896 before RC22 was closed, with no answer in ten seconds on the other four). 13,176 mutants of 40 of them gave none that was accepted and stuck. Since 1 December, seeds 1 to 10,000 (`--slice 2`): none of the 398,798 runs is stuck and none differs, 44,910 of them end in a fault and 13,559 with `terminate n`; the checker accepts 9,993 programs and gives no answer on seven, four at the limit of [J6] and three after ten seconds. Since RC35 and RC38 were closed (3 December; the bulk operations of RG15 change 479 of the programs): none of the 398,432 runs is stuck and none differs, 44,816 end in a fault and 13,570 with `terminate n`; the checker accepts 9,997 programs and gives no answer on three, seeds 3450 and 4180 after ten seconds and seed 3790 at the limit of [J6], none of them answered before. The author accepted 10,000 programs as the long campaign of the phase 3 exit on 2 December 2026: met. | Since 24 November the checker accepts all of 900 generated programs with borrows, none of which is stuck in 36,396 runs (two of them were refused before RC30 was closed); since 30 November, with defined controls that give borrows, all 900 again, none stuck in 36,456 runs. 11,088 mutants of 40 of them, of sixteen kinds, gave none that was accepted and stuck, and since 30 November 11,301 mutants of the 40 with controls that give borrows gave none either. Since 1 December, seeds 1 to 10,000 (`--slice 3`): none of the 400,084 runs is stuck and none differs, 41,044 of them end in a fault and 10,263 with `terminate n`; the checker accepts 9,994 programs, gives no answer on three (two at the limit of [J6], one after ten seconds) and refuses three by [L3] (RC37). Since RC37 was closed (1 December), the same campaign, under a load average of 25 to 30 from other work: none of the 400,084 runs is stuck and none differs; the checker accepts 9,996 programs, the three of RC37 among them, and gives no answer on four: seed 7371 at the limit of [J6], and seeds 727, 1747 and 3440 after ten seconds (727 is accepted when checked alone, and 1747 reached the limit of [J6] before). Since RC35 and RC38 were closed (3 December; RG15 changes 636 of the programs): none of the 400,184 runs is stuck and none differs, 40,987 end in a fault and 10,267 with `terminate n`; the checker accepts 9,999 programs and gives no answer on seed 3440 after ten seconds, as before. The author accepted 10,000 programs as the long campaign of the phase 3 exit on 2 December 2026: met. | Since 30 November the checker accepts 894 of the 900 generated programs with tasks and the loans of sets of seeds 1 to 900 (`vn2 fuzz --slice 4 --seed 1 --count 900 --seconds 10`), none of which is stuck in 70,590 runs. On the other six it gives no answer: seeds 75, 148, 848 and 161 reach the limit of [J6] (RC34), and seeds 477 and 721 are accepted when checked alone, away from the load of the machine. Since 30 November, with members and callees that give borrows, it accepts 895, none of which is stuck in 71,074 runs; on the other five it gives no answer: seeds 75, 148, 161 and 848 meet RC34 as before, and seed 376 meets RC35, the limit of [J6] by the splits of the theory check (all of its 100 runs end in the oracle). With the runs that have a capacity, none of the 895 is stuck in 106,611 runs, 2,796 of which end `exhausted`. Since 1 December, with the captures of RG14, it accepts 896 (the program of seed 75 is another one), none of which is stuck in 106,293 runs, 2,698 of which end `exhausted`; it gives no answer on seeds 148, 161 and 848 (RC34) and 376 (RC35). Since 30 November, 18,107 mutants of the first 40 of them, of nineteen kinds, gave four that are accepted and stuck, all of seed 18 (RC36: the loans of slices 2 and 3 where a contingency restarts a loop); since 1 December, 18,000 mutants with RG12 gave the same four, and since RC36 was closed (1 December) the 17,878 mutants with RG14 give none. Since 1 December, seeds 1 to 10,000 (`--slice 4`, nine minutes, after RG11 and RG12 were closed): none of the 1,166,343 runs is stuck and none differs from the erased semantics; 113,082 end in a fault, 14,243 with `terminate n`, and 32,772 of the 388,781 runs with a capacity end `exhausted`. The checker accepts 9,973 programs, gives no answer on 26 (23 at the limit of [J6], among them the four of RC34, and three after ten seconds, among them seed 376 of RC35) and refuses one by [L3] (seed 7326, RC37). Before RG13 was closed the program of seed 4088 was another, refused by [L3], and the counts were 1,166,307 runs, 113,118 faults, 32,783 of 388,769 runs `exhausted` and 9,972 programs accepted. With the captures of RG14 (1 December): none of the 1,166,127 runs is stuck and none differs; 113,470 end in a fault, 13,484 with `terminate n`, and 32,920 of the 388,709 runs with a capacity end `exhausted`; the checker accepts 9,974 programs, gives no answer on 25 (22 at the limit of [J6], three after ten seconds) and refuses one by [L3] (seed 7326, RC37). Since RC37 was closed (1 December), under a load average of 25 to 30 from other work: none of the 1,166,127 runs is stuck and none differs; the checker accepts 9,958 programs, seed 7326 among them, and gives no answer on 42, 14 at the limit of [J6] and 28 after ten seconds. Of the 28, 17 were accepted by the campaign before, and each is accepted when checked alone, with the counts of the search of the checker before the change, query for query and node for node. Eight reached the limit of [J6] before, and three timed out before too. So 9,975 programs are accepted, one more than before. Before RG11 was closed `resolve` refused three of the programs. Since an instance of [A7] has one row for its case (3 December, RC35 in part), seeds 1 to 900 are all accepted, none stuck in 106,710 runs. Since RC35 was closed (3 December), seeds 1 to 10,000 again (with the bulk operations of RG15, which change 896 of the programs): none of the 1,166,628 runs is stuck and none differs; 113,921 end in a fault, 13,606 with `terminate n`, and 32,187 of the 388,876 runs with a capacity end `exhausted`; the checker accepts 9,999 programs and refuses seed 9890 at the limit of [J6], which the search before accepted (RC38). Since RC38 was closed the same day, the checker accepts all 10,000, with the same runs, none stuck and none different, in 4 minutes 47 seconds, and the search writes 29 million entries where it wrote 62 million. The author accepted 10,000 programs as the long campaign of the phase 3 exit on 2 December 2026: met |
| Compiled code agrees with the oracle on generated programs (phase 4 exit) | Since 23 November: 300 generated programs at both widths of `usize`, at `-O0` and `-O2`, 23,456 runs with no difference (`vn2 fuzz --native`); six of them with their expansions in the suite. No longer campaign yet | Since 23 November: 300 generated programs with data, resources, captured outcomes, faults and boundaries at both widths of `usize`, at `-O0` and `-O2`, 23,432 runs with no difference; the runs that end in a fault (1,249 of the 11,716 runs in the oracle) and with `terminate n` (325) are compared as the others are. The files of the suite that the checker accepts whole run in compiled code too: five with 68 runs (RB1 to RB3, RB10, RB12, RO12), and seven with 123 runs since 2 December 2026, with `checked_bulk.core` (the bulk operations) and `checked_take.core` (each path of `take` from a tail, RB15). Since RB11 the harness counts the allocations of every compiled run, in this slice and the others, and a run that leaves one live is a difference: the 23,432 runs make 26,768 allocations and release each. No longer campaign yet | Since 24 November: 300 generated programs with borrows at both widths of `usize`, at `-O0` and `-O2`, 25,736 runs with no difference (`vn2 fuzz --slice 3 --native`), making 29,692 allocations and releasing each; their hosts lent places within the arguments of every kind, among them 12 fields of variants, 26 keys and 11 values of maps, steps that no file of the suite reaches. Since 30 November, with the controls that give borrows (RG10), 300 programs give 25,696 compiled runs with no difference, making 29,752 allocations and releasing each. No longer campaign yet. Since 24 November the hosts that lend from their arguments and write behind them run in compiled code: 28 runs of three files of the suite, of the controls that the checker accepts, at both widths and at `-O0` and `-O2`, with the end, the trace and the allocations of the oracle (RO6, RO11, RB13) | Since 3 December 2026 the backend compiles every construct of the slice that the checker accepts (RB9 closed): every core file of `v2/tests/slice4` that the checker accepts whole (61 files, 382 runs) and every run of seeds 1 to 300 in the oracle end as the oracle's in compiled code, and a refusal of any request for storage of 130 runs of eight checked files ends the run `exhausted` with the beginning of its trace (RB17). No longer campaign yet. How it got there: six defined-root runs and six more runs covering defined awaits agree with both interpreters at both widths of `usize`, at `-O0` and `-O2`. A stateful C host sees each turn before the awaited body starts. Seven more runs cover one task set with top-level spawns of nonsuspending members and a host choice among ready tasks. Six runs cover defined awaits in members with ready siblings, including repeated loop suspension. Four runs cover owner awaits, and a C host reproduces both schedules of `runs_parent`. Six runs cover nested awaits in the owner, with a child selected at each of three depths across the schedules. Five runs cover nested member awaits, overlapping activations and recursion. A C host observes the owner receiving a sibling’s result before the suspended leaf resumes. Six runs cover repeated spawns, including a loop that keeps several owned payloads outstanding and one that reuses a delivered frame. Six runs cover several sets in one owner. A C host checks task eligibility before and after consuming a set. Four runs cover borrowed spawn inputs, including disjoint owner fields held across an await. Five runs cover shared, exclusive and view results after delivery, including frame reuse. Seven runs cover awaited callees that own sets. A C host observes the outer and inner members compete for a turn. Seven runs cover child sets owned by spawned members, including recursive spawns and wakeups in spawn order. Five runs cover task sets in callees awaited by members, including simultaneous waits in the same control and children held across recursive awaits. Nine runs cover a single pending host operation in a defined root. A linked C host checks completion and turn order across two sequential awaits. Eleven runs cover direct host operations. Two outer tasks retain their turn order across inner runs. Six runs cover a root awaiting the host alongside ready members, directly and through a defined callee. The C host checks request start, member turns, completion and root resumption. Nine runs cover host waits inside spawned members and their callees, including simultaneous waits. The C host chooses between two instances of the same operation. All seven turn-fixture directives and four runs with three pending operations replay in native code. Nine more runs cover a cancellable host await in a defined root running alone, including release before issue and withdrawal of a pending request. Nine directives cover direct cancellable runs and a control used by both run and await. A linked host checks when the caller continues with a sibling ready. Nine runs cover a cancellable host await in the root with a child ready or waiting, including through an awaited callee. Six checked runs of the host-await rule file also execute natively. Nine more runs cover root cancellation of a spawned member’s host await. The linked host observes the ready counts and bound requests. The two grandchild runs from the cancellation rule file also agree. Six runs cover explicit set cancellation. A C host observes withdrawal in spawn order before the owner continues and checks that an unrelated request remains pending. All five cancellation rule runs and the Rails lease example agree with both interpreters in compiled code. Seven direct host-run cases cover return, fault, recovery and cancellation in 28 native comparisons. A linked host exercises the fault-message ownership and caller cleanup. On a host fault, the native backend releases undelivered results in sibling spawn order. A child can be stopped at a host await reached directly or through defined callees, including recursive calls. Stop withdraws a pending request and unwinds the child's live activations, innermost first. A stopped lexical boundary releases its work locals and then its captures. Within each boundary the captures are released in the order written. The ready choice determines whether the child executes its cancelled arm before the owner unwinds (RB9). A linked host checks the root’s ready turn comes between completion and unwinding. Generated programs with tasks (added by Claude on 30 November): `vn2 fuzz --slice 4 --native` gives the compiled program the turns, the waiting operations and the turn of the root's cancellation that the seeded host chose in the oracle's run. Over seeds 1 to 300 (`vn2 fuzz --slice 4 --seed 1 --count 300 --native --seconds 10`, measured again on 30 November with the members that give borrows, RG10) the checker accepts 297 programs (seeds 75, 148 and 161 reach the limit of [J6], RC34). Of those, 263 compile, and their 40,164 runs, at both widths of `usize` and at `-O0` and `-O2`, end as the oracle's with its trace, making 54,616 allocations and releasing each; the host cancelled the root in 1,745 of the 23,550 runs in the oracle. The other 34 programs, 136 compilations, give a diagnostic of the backend that a construct is not supported yet, in every one of the four targets: an explicit fault, `terminate` or `supervise` in the owner of a set (22 programs), a producer that says `faults` (7), and a call that may fault or terminate in the owner of a set (5). No run differs and no compilation timed out. Before the loans of sets the same command gave 40,236 compiled runs of 264 programs, 34 with a diagnostic, and with the loans but before RG10 40,292 runs of 265 programs, 32 with a diagnostic. The replay can fail: over seeds 1 to 60, runs of two programs differ without the waiting operations and runs of 26 without the turn of the cancellation, and `compiled_runs_of_a_generated_program_with_tasks_replay_the_hosts_choices` (`v2/tests/harness.rs`, seed 31: 208 compiled runs, 642 allocations) fails without either. Without the ready task of each turn no compiled run differed over those 60 programs, but the conclusion drawn from it, that no generated run had an observation that depends on the order of the turns, was wrong: in the erased semantics, with the first ready task at every turn, runs of seeds 2 and 43 ended otherwise (measured again on 30 November on a build of `f38501e`). The compiled runs of seed 2 ended as the oracle's with the ready tasks or without them, and seed 43 got a diagnostic of the backend. Since the generator writes the loans of sets (30 November), seed 31 is another program: 192 compiled runs and 402 allocations, and without the waiting operations 13 of a batch of 48 runs answer, without the cancellation 5. Its runs depend on the ready task of a turn too: six compiled runs, where a member calls a host with an effect while its owner waits, give another trace without the ready tasks, and the test pins those six and the 20 that depend on the waiting operation. Over seeds 1 to 300, 40 of the 40,164 compiled runs are of runs whose observation depends on the ready task of a turn, and 486 of runs that depend on the waiting operation (`differential::depends_on_order`; `fuzz::Report.native_turn_dependent`, `native_waiting_dependent`). Since 1 December, with a `run` in the work of a named boundary (RG12, which changes 20 of the 300 programs), the same command gives 40,164 compiled runs of 263 programs that end as the oracle's, making 54,622 allocations and releasing each; 34 programs get a diagnostic of the backend (22, 7 and 5 of the three kinds), none differs, and 40 and 486 of the compiled runs depend on the ready task and the waiting operation. Since 1 December, with the captures of `await` and `run` (RG14, which change 62 of the 300 programs; seed 31 is not among them), the checker accepts 298 programs (seed 75, which reached the limit of [J6], is another program now; seeds 148 and 161 still reach it, RC34). Of those, 265 compile, and their 40,100 compiled runs end as the oracle's with its trace, making 56,290 allocations and releasing each; the host cancelled the root in 2,489 of the 34,713 runs in the oracle. The other 33 programs, 132 compilations, get a diagnostic of the backend in every one of the four targets (20, 8 and 5 of the three kinds above); no run differs and no compilation timed out, and 40 and 502 of the compiled runs depend on the ready task and the waiting operation. Since 2 December, with the bulk operations (RG15), 266 programs compiled and their 40,432 compiled runs ended as the oracle's (34 programs, 136 compilations, got a diagnostic). With the stop of the ready members of an owner that unwinds in its own turn (RB9), 280 compile, seed 43 among them, and their 42,808 compiled runs end as the oracle's, making 61,332 allocations and releasing each; 44 and 558 of them depend on the ready task and the waiting operation. The other 20 programs, 80 compilations, get a diagnostic: a producer that says `faults` (15), and a member that cannot be stopped yet while its owner may unwind (5). No run differs. With the delivery of a member's fault ([E-MemberFault], RB9), the 15 compile too, and the 45,416 compiled runs end as the oracle's, making 67,214 allocations and releasing each; 56 and 728 of them depend on the ready task and the waiting operation. With the stop of a member that owns a set (RB9), 3 of the other 5 compile, and the 46,040 compiled runs end as the oracle's, making 67,912 allocations and releasing each; 56 and 730 of them depend on the ready task and the waiting operation. With a member's fault delivered in a member task (RB9), seed 216 compiles too, and the 46,248 compiled runs end as the oracle's, making 68,886 allocations and releasing each; 80 and 810 of them depend on the ready task and the waiting operation. With host faults in members (RB9), seed 26 compiles too: every program of seeds 1 to 300 compiles, and the 46,536 compiled runs end as the oracle's, making 69,908 allocations and releasing each; 122 and 848 of them depend on the ready task and the waiting operation. No run differs. Since 3 December the runs with a capacity are compiled too ([E-Exhaust], RB9): the 69,804 compiled runs, every run of the oracle at both widths and at `-O0` and `-O2`, end as the oracle's, 1,658 of them `exhausted`, making 98,558 allocations and releasing each but those of the exhausted runs, which the harness takes back; 166 and 1,038 of them depend on the ready task and the waiting operation. |
| Every kernel under `experiments/` within 1.2× of optimized Rust (phase 4 exit) | None measured (RB6) | None measured | Met on Linux since 23 December 2026 (RB38, `experiments/phase_four`), and on an Apple M2 in all of 177 cases since 24 December, when the cause of the slow scan of a large map was removed (RB39). The 36 cases of the maps were timed after that, the 20 of the tasks earlier that day, and the others on 22 December. Eight of the nine measured since 2 December 2026, and `reference_layout` has no kernel of its own. `ordered_bounds`: the queries `lower_bound`, `upper_bound` and `first_equal` on a borrowed vector of u32, written in Rails in the shape of Rust's `partition_point`, are within 1.2× of optimized Rust in time on all 75 cases (worst 1.128, geometric means 0.92 to 0.94), with no allocation and no peak extra memory in either program; the search of the corpus library, which chooses both ends of its range, takes up to 5.7 times as long on random needles. `first_match`: `find` and `find_valid` on a borrowed vector of u32 are within 1.2× on all 16 cases (worst 1.038, geometric mean 0.973), with no allocation in either program; the compiled module needed the declarations of RB14 added. `owned_fold`: within 1.2× on all 10 cases since 3 December 2026 (worst 1.010), with no allocation; the fold that ends at its first reading took 1.250 times Rust's time (1.47 against 1.18 ns). The gap was the layout of the loop and not the interface, as was written before 3 December 2026: behind one C driver and one interface, Rust's fold took 1.036 times its own time, the compiled kernel 1.243, the same fold in C 1.244, and the compiled kernel with LLVM's loop rotation held off 1.031 (`layout.py`); since the backend computes the operands of an `↑` at the entry of the loop's body, so that the latch exits, and gives a borrowed vector `dereferenceable`, it takes 1.010 (section 7, RB6; oracle section 16.34). `partition`: a consuming partition of u32 values makes the same allocations as Rust's wherever both do the same work (20 and 32,736 requested bytes for 4,096 values); consumed by `take`, as the corpus library does, it took 24 to 92 times Rust's time on 4,096 values while each `take` moved the rest of the vector, and since the O(1) `take` of 2 December (RB15) it is within 1.2× on all seven inputs (worst 1.126); read by index, it is within 1.2× wherever it partitions every value and takes 1.57 and 14.3 times as long on a stop, where it copies the rest one element at a time; with `split_off` taking the rest it is within 1.2× but on a stop at the first value (4.88). `stable_ordering`: a natural merge sort of records written in Rails takes 0.71 to 1.00 times the time of the same algorithm written in Rust on all nine inputs, and against `sort_by_key` is within 1.2× on four (empty, one record, sorted, equal keys) and takes 1.29 to 4.04 times as long on the others, a gap of the algorithm (Rust's driftsort merges branchlessly from both ends and partitions few distinct keys). `sequence_storage`: a rotation by `split_off` and `append` is within 1.2× of Rust's `split_off` and `extend` on every input (0.95 to 1.06, 2 allocations as Rust); by `take`, as the corpus library does (which the author chose on 2 December 2026 to keep, the kernel meeting the exit by `split_off` and `append`), it took 126 times Rust's time on 4,096 values (RB15), 2.18 times with the O(1) `take`, and takes 1.25 to 1.77 times since a tail grows in its own storage and the capacity that `take` leaves is one select (oracle sections 16.20 and 16.21): 1.23 and 1.25 times the same algorithm written in Rust at 4,096 and 65,536 values and 1.01 at 128, and the rest is the algorithm's, which copies the prefix one value at a time; by index 1.90 to 3.67 times. `ordered_maps`: the built-in map, a sorted array searched by bisection, is within 1.2× of the same representation in Rust on every workload since the drain uses `pop_first` (the drain of 8 keys took 3.17 times as long by a clone of each key, and takes 0.74), and against `BTreeMap` takes 4.06 times as long to insert 4,096 keys, by the shifts of the array, and 0.31 times to drain them since `pop_first` is O(1) (it was 23.9 times); `reference_layout` is a study of v1's runtime value on three of the kernels above. `coroutines`: its five specimens, written in Rails, take 0.22 to 0.92 times the time of Rust `async fn`s on a minimal single-threaded executor (the author's choice of 2 December 2026) on all 20 schedules, with one allocation of 32 or 48 bytes for a run that spawns where Rust makes 3 to 8, since the module keeps each member's frame in its owner's frame (two, 152 bytes, where a member awaits a defined control); the two whose members fault compile since 2 December 2026 (RB9); the bulk operations that the author added to the core the same day (`split_off`, `append`, `pop_first`) and the O(1) `take` (RB15) are in the crate since that day, and the three kernels they concern are measured with them (RB6; `experiments/*/README.md`, `experiments/*/results/v2/`). On 3 December 2026 the author chose that a kernel meets the exit when its compiled code is within 1.2× of the same algorithm and representation written in Rust (plan, phase 4): by that, all eight meet it since 3 December 2026 (`sequence_storage` by `split_off` and `append`, the author's choice of 2 December; `owned_fold` since its loop's latch exits, RB6); the gap of the compiler that stays recorded is the rotation of the corpus library in `sequence_storage`, 1.24 to 1.33 times the same algorithm in Rust. The gaps of `stable_ordering` to `sort_by_key` and of the insertions of `ordered_maps` to `BTreeMap` stay recorded as gaps of the algorithm and the representation, for the rewrite of the library in phase 5 | |

The rate of rejected mutations, which the plan leaves to the author, was set
on 2 December 2026: every mutant for which a run of the oracle is stuck is
rejected, without exception, on the standing campaigns (`vn2 fuzz --seed 1
--count 25 --mutants` for slice 1, and `--slice N --seed 1 --count 40
--mutants --seconds 10` for slices 2 to 4) and on the programs written for
each kind; and 100 accepted mutants of each slice, drawn at random from its
campaign, are each explained as still valid, as equivalent to the program,
or as a gap of the checker, which becomes a finding. The first part is met
in every slice. The audit was made on 2 December 2026, and made again the
same day, when the generator came to write the bulk operations (RG15).
`vn2 audit --slice N` (`v2/src/audit.rs`) goes through the mutants of the
campaign of the slice in a random order and keeps those that `resolve`
reads and the checker accepts, so that the kept ones are uniform over the
accepted. Since the second draw the order is that of a key of each mutant,
drawn from the seed, the mutant's index and the text of its program, so
that a change to the generator changes only the part of the sample whose
programs it changes; the first draw moved every draw with any change. It
runs each kept mutant in the oracle beside
the program on the same entries and hosts, with four times the entries,
four times the hosts and ten times the fuel of the campaign (16 to 2,304
runs each), and counts the runs whose observation differs from the
program's. The four slice samples from 2 December and the phase 5 sample
from 4 December contain 500 accepted mutants. None had a stuck run in
the draw. Each has an explanation in `v2/tests/audit/slice1.txt` through
`slice5.txt`.

| Slice | Draws | Refused by `resolve` | Rejected | Equivalent | Valid | Gap |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 137 | 15 | 22 | 95 | 5 | 0 |
| 2 | 128 | 11 | 17 | 98 | 2 | 0 |
| 3 | 153 | 25 | 28 | 92 | 8 | 0 |
| 4 | 143 | 19 | 24 | 89 | 11 | 0 |
| 5 | 140 | 22 | 18 | 93 | 7 | 0 |

The phase 5 sample was drawn on 4 December 2026 with
`vn2 audit --slice 5 --seeds 40 --count 100 --draw 1`.
It was drawn again on 7 December, when one program of slice 5 in four
gained the conversions and the total operators (oracle section 16.42): the
30 mutants drawn from the ten changed programs among seeds 1 to 40 are
explained anew, all equivalent, and two entries of unchanged programs fell
past the end of the draw, one of them valid. It was drawn again on 8
December, when some programs of slice 5 gained floats (oracle section
16.43): the 19 mutants drawn from the five changed programs among seeds 1
to 40 left the draw, all equivalent; nine others of four of those
programs and ten of unchanged programs, which the longer walk of the draw
now reaches, came in, and they are explained, 17 equivalent and two
valid. It was drawn again on 9 December, when one program of slice 5
in two gained changes to a copy of a map (RG17): the 17 mutants drawn from
the five changed programs among seeds 1 to 40 and one of an unchanged
program, which fell past the end of the draw, left it; 18 mutants of the
changed programs came in and are explained, 17 equivalent and one valid.
It was drawn again on 9 December, when one program of slice 5 in four
gained conditional expressions (oracle section 16.50): the 30 mutants drawn
from nine changed programs among seeds 1 to 40 and 14 of unchanged
programs, which fell past the end of the draw (137 draws where there had
been 161), left it; 44 mutants of nine changed programs came in and are
explained, 42 equivalent and two valid. One line that a helper wrote gave a
test a request for storage; a test makes no value, and the line says so.
It was drawn again on 9 December, when one program of slice 5 in four
gained closures (oracle section 16.58): the 34 mutants drawn from changed
programs among seeds 1 to 40 left it, and 34 came in, 29 of eight changed
programs (2, 3, 6, 13, 14, 29, 37, 38) and five of unchanged programs
that the draw now reaches (145 draws where there had been 137); they are
explained, 33 equivalent and one valid. It was drawn again on 10
December, with the two mutation kinds of closures (oracle section 16.59),
which come after every other kind, so that each earlier mutant keeps its
place and its key: the same 145 draws and the same 100 mutants, none of
the new kinds among them.
The 10 December draw of 100 accepted mutants ran beside their originals on 174,080 pairs of
entries and hosts. There were 1,094 different observations and no stuck
run. Four mutants yielded a different observation in the draw. Two
others changed an entry or exit contract. Each of the 100 has its
own explanation in `v2/tests/audit/slice5.txt`.
The 11 December draw for generated slices (oracle section 16.68) retained
86 explanations. The other fourteen cover ten new draws from changed
programs (seeds 1, 3 and 18) and four entries from unchanged programs.
Of 176,624 paired observations, 1,281 differed. The sample contains 93
ordinarily equivalent mutants and seven valid changes. None was stuck.
After views were drawn (section 16.71), the 100 explanations covered 92
unchanged pairs and eight new ones. Of 173,216 compared observations
1,611 differed; the classification remains 93 ordinarily equivalent and
seven valid.
After generated interpolation (section 16.158), 80 source pairs remained
identical. The other twenty have independent explanations, nineteen ordinarily
equivalent and one valid. At the original limits 146 draws yielded the 100
retained pairs. The 174,400 ordinary comparisons included 1,504 different
observations and no stuck execution. The class totals remain 93 and seven.
Twenty-six entries have a separate storage annotation. Seed 29, mutant 203
changes a returned result on 80 of 1,936 executions. In seed 14, mutant 285
the original can exhaust its frame allowance before reaching its host call.
The 15 December draw, after the generator began writing byte views and
bytes read as text (oracle section 16.217), kept 78 explanations. Six of
the first forty programs changed (seeds 1, 6, 12, 16, 27 and 38), and the
other 22 explanations are of their mutants: twenty ordinarily equivalent
and two valid. At the same limits 150 draws gave the 100 pairs; resolution
refused 31 and the checker rejected 19. Of 179,072 compared observations
1,762 differed and no execution was stuck. The class totals are 92
ordinarily equivalent and eight valid. Seven of the 22 change a statement
that no run reaches: five follow the `invalid` of bytes that are
well-formed, and two an exit that a callee declares and never takes. The
fact logic has no term for well-formed bytes, so the checker cannot exclude
`invalid` there and checks the changed statement; in one of them (seed 1,
mutant 288, a removed fault) the two texts would end differently if a run
could reach it.
The second draw of 15 December, after the generator began writing cells
(oracle section 16.223), kept 72 explanations. Ten of the first forty
programs changed (seeds 15, 16, 18, 19, 21, 30, 32, 33, 39 and 40), and
the other 28 explanations are of mutants of nine of them: 25 ordinarily
equivalent and three valid. At the same limits 153 draws gave the 100
pairs; resolution refused 32 and the checker rejected 21. Of 219,296
compared observations 2,722 differed and no execution was stuck. The
class totals are 90 ordinarily equivalent and ten valid. Three of the 28
change a statement that no run reaches: one stands in a boundary that no
control supervises, and two in a loop that starts on an exit that the
callee never takes. A first draw of that day, of a draft whose four
declared controls gave nothing back, held a mutant that removed the push
of `append_shared` and differed on none of its 3,072 runs: a run shows
its end and its events, and nothing of what it leaves behind a borrow.
The controls now give back what they wrote, and that draw was made
again. The blind spot itself was closed the same day (RG21, section 4):
the audit compares what the runs of a mutant leave, and the draw, run
again with it, is the same mutant by mutant.

On 4 December the author chose to record ordinary equivalence and
distinguishing storage refusals separately. The ordinary class compares
admitted entries and outcomes, traces and final results with storage
available at the changed steps. A separate [E-Exhaust] sentence describes
a host refusal that can distinguish the executions. In mutant 336 of the
program that seed 27 gave until 15 December 2026, both versions return
`high {}`. (The seed gives another program since the generator writes byte
views, and the mutant left the sample; the suite keeps the old program as
`v2/tests/audit/unused_vector.core`.) The original constructs a vector
of length one and the mutant a vector of length two. A host with room for
only one element can distinguish them. The suite checks the returned
outcome and both lengths. In the length probes it states the invariant
that the one-pass loop keeps its initial counter. The opposite length
assertion fails in each program
(`the_audit_separates_an_unused_vector_from_its_storage_request`).
The sample of 15 December marks eighteen storage differences inferred from
the core, fifteen of them on ordinarily equivalent mutants, which the same
test counts. The four earlier samples retain the classifications recorded
for those draws.

On 4 December 2026 the standing campaign of the phase 5 forms
(`vn2 fuzz --slice 5 --seed 1 --count 40 --seconds 10 --mutants`) tried
16,455 mutants. Resolution refused 2,474 and the checker rejected 2,881,
including all 1,956 for which the oracle found a stuck run. It accepted
11,100 with no observed stuck run. All 40 original programs checked, with
5,496 oracle runs. The 900-seed construct coverage is given below.
On 7 December, with conversions and the total operators in one program in
four (oracle section 16.42), the same command tried 15,380 mutants:
resolution refused 2,325 and the checker rejected 2,716, including all
1,829 with a stuck run, and accepted 10,339 with no stuck run; all 40
programs checked, with 5,466 oracle runs.
On 8 December, with floats in half of those programs (oracle section
16.43), it tried 14,846 mutants: resolution refused 2,245 and the checker
rejected 2,718, including all 1,844 with a stuck run, and accepted 9,882
with no stuck run; all 40 programs checked, with 5,526 oracle runs. On 9
December, with changes to a copy of a map in half of the programs (RG17),
it tried 14,831 mutants: resolution refused 2,275 and the checker rejected
2,673, including all 1,795 with a stuck run, and accepted 9,882 with no
stuck run; all 40 programs checked, with 5,460 oracle runs. On 9
December, with conditional expressions in one program in four (oracle
section 16.50), it tried 16,801 mutants: resolution refused 2,403 and the
checker rejected 2,671, including all 1,879 with a stuck run, and accepted
11,726 with no stuck run; all 40 programs checked, with 5,538 oracle runs.
On 9 December, with closures in one program in four (oracle section
16.58), it tried 18,145 mutants: resolution refused 2,586 and the checker
rejected 2,872, including all 1,962 with a stuck run, and accepted 12,687
with no stuck run; all 40 programs checked, with 5,976 oracle runs. On 10
December, with the mutation kinds of closures (oracle section 16.59), the
full gate tried 18,170 mutants: resolution refused 2,586 and the checker
rejected 2,885, including all 1,965 with a stuck run, and accepted 12,698
with no stuck run; the 25 more are `LambdaParameter` mutants of seeds 13,
37 and 38 (14 rejected, 4 of them with a stuck run, and 11 accepted).
In each but the campaign of 9 December, one mutant of seed 4 was not
decided in 10 seconds (on 9 December its unchanged program's mutants were
all decided in them, under a lighter load): an obligation over
products of remainders, a saturating sum and a conversion, with no float.
Alone the checker refuses it at the limit of [J6] after 16.7 seconds
(100,763 splits), and the oracle finds it stuck, so the verdict is right.
Its cost is left open: RC35 (closed on 3 December) made another mutant over
products of remainders fast, and this one still reaches the limit.
The longer run (`vn2 fuzz --slice 5 --seed 1 --count 10000 --seconds 10`)
reached every listed construct. All 1,469,844 oracle and erased runs agreed
and none was stuck. Before RC41 the checker accepted 9,994 programs. After
the repair it accepted 9,995. That campaign exited 1 for the five
search findings in RC42 (section 5).

The 4 December gate compared all fourteen standing reports for slices 1
to 4 with the gate at `1a618b2`. All fourteen commands exited zero. The
600 printed slice 1 programs were byte-identical. In the other thirteen
reports every line except the search counters matched, including the
construct coverage, checker verdict counts, native comparisons and mutation counts.
The four native runs used `vn2 fuzz --slice N --seed 1 --count 300 --native`;
slices 2 to 4 also used `--seconds 10`. The mutation commands are given
above. The last two columns count theory checks on the mutation campaigns.

| Slice | Native runs agreeing with the oracle | Mutants tried | Mutants with a stuck run, all rejected | Theory checks at `1a618b2` | Theory checks after RC40 and RC41 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 | 23,456 | 6,851 | 769 | 1,024,748 | 1,023,693 |
| 2 | 23,512 | 13,207 | 1,444 | 1,643,914 | 1,643,943 |
| 3 | 25,656 | 11,424 | 1,274 | 1,118,480 | 1,122,510 |
| 4 | 69,804 | 18,082 | 2,259 | 2,003,309 | 1,980,007 |

The loan checker now restricts the histories it carries across a loop and
ends the current activation at a selected control exit (section 5). This
changes the formulas sent to the search. For example,
`vn2 fuzz --slice 1 --seed 1 --count 300` made 33,906 theory checks,
down from 34,129. Restoring only `v2/src/check.rs` from published
`7844fe9` reproduced the published scalar report byte for byte.
The same control build also reproduced every counter on two mutation
samples where the repairs cost extra work. With `--count 1 --mutants
--seconds 10`, slice 2 seed 33 went from 62,468 to 63,890 theory checks
and slice 3 seed 13 from 44,639 to 44,642. On both seeds the counts for each mutation kind and the oracle findings
matched the published reports.

After the RC39, RC42 and RC43 repairs on 4 December, all fourteen
standing slice 1 to 4 commands exited zero against the `3b17bbe` baseline.
Six reports were byte-identical. The other eight differed only in search
counts. The 142,428 native comparisons agreed and the checker rejected
all 5,746 mutants observed to get stuck. The separate phase 5 mutation
campaign reproduced the outcomes above, including all 1,956 stuck mutants
rejected.

The longer campaigns ran `vn2 fuzz --slice N --seed 1 --count 10000
--seconds 10` on the same release build. Each reached every listed construct.
All 3,835,580 executions agreed with the erased interpreter.

| Slice or phase | Accepted programs out of 10,000 | Oracle runs | Command exit |
| --- | ---: | ---: | ---: |
| Slice 1 | 10,000 | 400,492 | 0 |
| Slice 2 | 9,999 | 398,432 | 1 |
| Slice 3 | 10,000 | 400,184 | 0 |
| Slice 4 | 10,000 | 1,166,628 | 0 |
| Phase 5 | 10,000 | 1,469,844 | 0 |

Slice 2 seed 4180 again exceeded ten seconds. The 3 December campaign
already lists it in this section. Both the published checker and the
checker at `021ebfc` timed out on `vn2 fuzz --slice 2 --seed 4180
--count 1 --seconds 10`. Without the wall-clock deadline, `vn2 check
--counts` validated 392 certificates in 32.05 and 33.51 seconds,
respectively. The final checker validated the same 392 certificates in
49.87 seconds. All three built 18,285,451 diagram nodes and made zero
integer splits. The remaining timeout is in the construction of Boolean
histories. Seed 2584, which also timed out in the first run of this batch,
checked in the second run after the RC43 repair. The extended set of
twenty commands therefore exited 1.

After RC44 on 4 December, all twenty commands exited zero on the same
release build. The fourteen standing campaigns reproduced the observations
at `3b17bbe`, including all 142,428 native comparisons and all 5,746
rejections of mutants with a stuck run. The separate phase 5 mutation run
again rejected all 1,956 mutants observed to get stuck. In the five long
campaigns above every slice or phase accepted 10,000 programs and reached
all listed constructs. The number of runs in each row stayed the same.
Slice 2 seed 4180 now checks within the ten-second deadline.

The full gate of 8 December 2026 ran the same twenty commands on a
release build of `a7cfe3e`, after the phase 5 Numbers, and compared each
report with Astra's at `c22cece`. Seventeen were byte-identical: the 600
printed programs of slice 1, the checked campaigns of slices 1 to 4, the
four native campaigns, the four mutant campaigns and the long campaigns of
slices 2 to 4. The other three:

- **Slice 1, seeds 1 to 10,000:** 9,999 accepted. Seed 326 passed ten
  seconds. Its text and its search are those of `c22cece` (352 queries,
  891 theory checks, 10,751,350 nodes of diagrams with either build), and
  alone it takes 6.1 seconds of the processor and 914 MB. It took 123
  seconds of the clock while the machine's swap held 18 of its 19.4 GB, so
  its cost is the memory of its diagrams, not a change of the checker.
- **Phase 5, seeds 1 to 10,000:** the programs that the numbers changed
  (oracle sections 16.42 and 16.43) found RO22 (section 6), 104 differences
  of the erased semantics in seeds 6892, 8067 and 8504. With the repair all
  1,472,901 runs agree, every construct is reached, and 9,998 programs are
  accepted. Seed 4087 passed ten seconds and is accepted alone in 1.0
  second. Seed 3085, a program of the numbers without a float, passed ten
  seconds in the second run and not the first. Alone it is accepted after
  13.0 seconds of the processor, with 2,007,877 nodes of diagrams and 908
  MB. At `c22cece` the seed was another program, checked in 0.01 seconds.
  Its cost is left open.
- **The phase 5 mutants:** byte-identical to the campaign of `a7cfe3e`
  (above), with its one mutant of seed 4 not decided in ten seconds.

The short gate ran 396 Rust tests and 1,624 conformance runs on 293
files, including 1,291 comparisons with erased semantics. Of the nineteen
surface files in the certificate gate, seventeen produced byte-identical
text. The history variable order changed the texts of `show_file.rails`
and `show_file_resource.rails`. The current and previous kernels each
validated the other build's 727 certificates with `vn2 validate`.

The first draw had 143, 136, 145 and 143 draws, and 93 / 7, 95 / 5, 95 / 5
and 83 / 17 equivalent and valid mutants, and no gap either.

An ordinarily equivalent mutant preserves the observations of every ordinary
run. For example, the changed value is unread, two expressions such as
`7 ÷ 9` and `8 ÷ 9` have the same value, or the removed guard holds whenever
execution reaches it. Swapped independent statements and changes in a named
boundary that nothing supervises can also preserve every observation.
A valid mutant observes something else on some run
and is stuck on none: a payload, an argument in the trace or a status
changes within what the contracts ask, a loop that never ends runs out of
fuel (which is not stuck: the checker proves no termination), a
precondition or an exit condition that is stronger or weaker changes which
entries or outcome values a run admits, or a spawn fewer changes when a run
is `exhausted`. The difference of a valid mutant shows on runs of the audit
(its count of runs that differ), or, for a precondition or an exit
condition, on an entry or an outcome value that one admits and the other
does not, which the agents ran by hand for three of the six.
The first four samples were explained by agents of Claude, each against the
program and the mutant, with runs of the oracle where a run decides; Claude
read them and, in the first draw, classed as valid the five that change
which inputs a control admits, which the agents had called equivalent. The
brief of the second draw states that rule; eight agents explained the 395
mutants that are not the same as one of the first draw (5 are, and keep
their explanations), and Claude read their reports and checked the rules
of the core that explanations rest on: a function in a formula is its body
and its precondition is not asked ([E-Formula]), a call of an extern
control without an effect is no event ([E-Extern]), and a named boundary
that nothing supervises never runs. The draw follows the proportions of the
kinds among the accepted mutants: in the second draw 58 to 70 of each 100
shift a literal, 6 and 7 extend a borrow (slices 3 and 4), and 3 of slice 4
wrap an `await` in a boundary (`ContainAwait`); no mutant of the other two
kinds of the tasks was drawn, so their rejection rests on the first part and
on the programs written for each kind. Found in passing in the first draw: a
swap of two equal statements makes a mutant equal to its program (slice 3,
seed 16, mutant 236; slice 4, seed 12, mutant 135), which counts as
accepted. `a_hundred_accepted_mutants_of_each_slice_are_explained_one_by_one`
(`v2/tests/audit.rs`) holds each line to the mutant it names, so a change to
the generator or the mutations asks for the audit to be made again, and
`the_explained_mutants_are_those_the_audit_draws` draws the first three of
slice 1 again and finds them explained and accepted; three mutants of the
audit and the mutations each fail them. Since the second draw
`each_explained_mutant_is_among_those_its_draw_tried` asks that each
explained mutant be among the first mutants of its draw's order, as many as
the head of its file says the draw tried, which needs no checker; it fails
on the files of the first draw.

Three exits concern the whole language. The oracle runs the whole paper
corpus (phase 2) since 3 December 2026: all 17 files read (RS1: since
1 December the settings application, which the checker accepts whole, the
retry client, and the eight library files of generic controls and traits,
whose instances run; since 3 December 2026 the parser, with `box⟨τ⟩`, and
the interpreter, with the checked arithmetic of the prelude), and every
program runs. The checker accepts the parser and the interpreter whole, and
they run 23 and 21 runs in the oracle as in the erased semantics
(`the_parser_and_the_interpreter_read_check_and_run_rs1`,
`v2/tests/corpus.rs`): each rule of the grammar, the precedence and grouping
of the operators, `trailing` and each alternative of `syntax_error` with the
position it names; each operator of the interpreter, checked arithmetic at
the limits of `i64`, a name bound, shadowed and given back, and a name that
no `let` binds. The generator part of that exit holds for slices 1 to 4; the
phase 5 generator now draws type limits, checked arithmetic, and equality
on strings, structs and variants. Seeds 1 to 900 give 104,250 agreeing
oracle and erased runs. The checker accepts 899 programs, including seed
687 since RC40 was repaired. Seed 39 reaches the two-million-step limit
of [J6] deciding history feasibility, also on the checker preceding RC40.
Its source is `v2/tests/open/phase5_seed39.core`. On 4 December the
generator began drawing bounded recursive calls (oracle section 16.28).
All 900 programs of the new seeds 1 to 900 check, and their 109,950
oracle runs agree with the erased semantics. The first 20 programs give
4,752 native runs with the same observations. The generator now also builds
recursive variants whose children are boxed. It chooses the integer type
of the leaves, the arity, the child to follow and the shape and leaf
expressions of each constructed tree. A control consumes the tree and
returns a leaf to its caller. The short test
`generated_boxed_trees_return_the_selected_leaf` distinguishes the
chosen child at two successive levels. The campaign over the new seeds
1 to 900 checks all programs, reaches all listed constructs and gives
131,268 agreeing oracle and erased runs. After RB20 was repaired the
first 300 seeds produced 87,456 matching native runs, including 1,630
exhausted runs. Together with the corpus runs this meets the phase 2
exit for the four slices and the phase 5 forms used by the paper corpus
on 4 December 2026. The wider language features remain in phase 5. The rewritten library checks
with no filler arm (phase 3) since 2 December 2026. Each of its eight files
checks, each generic declaration once against its bounds (`vn2 check` gives
1,951 validated certificates for the eight). Each of its three arms `→ ⊥` and
each proof line is needed: five mutants that take out or weaken what one of
them rests on (the test of two lengths in `merge`, the precondition and the
invariant of `split_prefix`, the invariant of the binary search, the
precondition of `get`) are each refused, in the control and by the clause the
test names (`the_rewritten_library_checks_and_each_impossible_arm_rests_on_a_proof_phase_3`,
`v2/tests/corpus.rs`; with one mutant left as written the test fails). That
no other arm is filler is judged by reading, as section 3.3 of the corpus
judges it: the library has no arm for an alternative that cannot occur but
these three. Compiled code agrees with the oracle on the part of the corpus
that reads (phase 4) since 2 December 2026: the settings application and the
retry client compile, and at both widths of
`usize` and at `-O0` and `-O2` they end each of their runs as the oracle and
the erased semantics end it, with the same events and every allocation
released. These are 9 runs of the application's entries and 12 of the
client, whose host cancels the root at its first turn in one run and at its
third in another
(`the_settings_application_runs_natively_as_the_oracle_does_phase_4`,
`the_retry_client_runs_natively_as_the_oracle_does_phase_4`,
`v2/tests/corpus.rs`). The test of the client fails with the runs given to
compiled code in another order, or with the cancellation left out of compiled
code or of the interpreters. The eight library files compile since the same
day: the instances that the six files of `v2/tests/generics/` make of them
end each of those files' 29 runs as the oracle and the erased semantics end
them, at both widths and both levels
(`the_library_runs_natively_as_the_oracle_does_phase_4`, `v2/tests/corpus.rs`).
Before, `codegen.rs` wrote the names of instances (`f⟨τ̄⟩`, `t⟨τ⟩.m`) into
symbols as they are, which neither LLVM nor C takes; a name enters a symbol
as an identifier of C now (oracle.md 16.19). The parser and the
interpreter compile since 3 December 2026 (boxes and checked arithmetic,
oracle.md 16.31, 16.32), and at both widths and both levels they end each of
their 44 runs as the oracle and the erased semantics end them, with every
box of a tree, every string of a name and the map of the interpreter's scope
released (`the_parser_and_the_interpreter_run_natively_as_the_oracle_does_phase_4`,
`v2/tests/corpus.rs`; oracle.md 16.33). So compiled code agrees with the
oracle on every program of the corpus.

On 11 December 2026 the second gate after the iterator checkpoint ran twenty
campaigns, all with exit zero. The first 10,000 valid programs of each slice
checked, including the two RC46 inputs. Slice 5 ran 1,600,245 comparisons
and checked 2,768 source walks against their explicit loops. The forty-seed
mutant report counted 2,690 checker refusals. Its total includes a mutant
if the checker returns [J6] before the wall-clock deadline. On a separate
replay of the archived seed-4 modulus change the checker still exhausted
its arithmetic allowance. That case needs a substantive diagnostic and the
harness needs to distinguish an undecided check from a semantic refusal.
The oracle is stuck at [X7] on `g1(0, 13)`. See oracle section 16.86.

On 11 December the third gate after the iterator checkpoint repeated all
twenty campaigns. Each command exited zero and each report's output was
byte-identical to the corrected gate after RC50. The saved mutation
harness now separates [J6] from a semantic refusal (RG18). The public
sorting control preserves the input owners, their stable order and the
comparator call sequence through the private guarded merge. Its shorter-run
kernel met the 1.2× Rust target on all 128 measured inputs. The complete
sort met it on 53 of 108 timing cases. Phase 5 still owes the remaining
timing cases, the collection library rewrite and the phase 8 application.
See oracle sections 16.91–16.96 and the [twenty campaign runs](https://github.com/apology-is-policy/villanelle/actions/runs/48758749221).

The public collection library now contains the eight modules of the
paper corpus. Their new owning and borrowing paths are exercised at both
target widths and optimization levels: stable ordering and consuming
merge, ordered and linear search, splitting and joining batches,
membership, reduction, bounded traversal and partition. Each has
independently predicted successful runs and failure cases. The native
swap control also exercises a pre-bound exclusive borrow and a fresh one.
The ordinary Intel 4,096-row adjacent-swap case still takes 1.227×
same-algorithm Rust (oracle sections 16.97–16.105). The full-sort speed
exit and the 5,000–10,000-line application remain open.

The next twenty-campaign gate, at the fortieth checkpoint after the
iterator work, produced byte-identical output to the third gate.
Each of the twenty commands exited zero and left no saved finding.
The original six library clients now also run against the eight public
standard modules. Their 29 independent expectations hold through both
interpreters and all 116 compiled executions (oracle section 16.107).
[Fourth full gate](https://github.com/apology-is-policy/villanelle/actions/runs/48762483941)

The two native regressions that reopened this exit on 11 December have
dated closures in section 7. RB25 has the 25-scalar trim matrix. RB26 has
96 oracle/erased outcomes and 384 native outcomes over 24 layouts, plus
a public C caller. The twenty campaigns at checkpoint 50 and again on
the RB26 correction produced byte-identical reports to checkpoint 40.
These campaigns had also missed the original counterexamples.
[Checkpoint 50 campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48766430145)
and [campaigns with the correction](https://github.com/apology-is-policy/villanelle/actions/runs/48776583390).

The public checked swap preserves its returned miss where that outcome is
observable. Forwarding a miss to its immediate proved successor improves
the full sort on the measured Neoverse N2 workloads (108 of 108 within
1.2× matched Rust in each of two placements). The slowest measured x86
case still took 1.566×. The full-sort speed exit remains open (oracle
section 16.120). The author selected the Rails ownership contract at the
C boundary. The separate-comparator case and two refused Rails cases
are held in `v2/tests/native_borrow_contract.rs` (oracle section 16.126).

The ported settings CLI now runs against real files and strict JSON,
reports actual typed events and reads the process statuses of its two
annotated entries from the source. Its HTTP list and lookup handlers
return the maintained byte-level responses in process. The production server and its two-client exit subsequently landed in
sections 16.155 and 16.156. The 5,000–10,000-line Phase 8 application
exit remains open. See also oracle sections 16.118–16.125.

The settings service now also runs against the public retry policy over
real loopback connections (oracle section 16.169). The success wire
assertion uses pretty JSON, as specified by the frozen settings writer
in `library/host/json_string_map.rs`. Its first draft incorrectly
expected compact JSON. This fixture exercises retries, storage and
concurrency; the application size exit remains open.

The full gate at checkpoint 60 repeated all twenty campaigns. Each
exited zero with no retained witness. Their reports were byte-identical
to checkpoint 50. The 10,000-seed campaigns exercise each slice on
its normal generator path.
[All campaign jobs and reports](https://github.com/apology-is-policy/villanelle/actions/runs/48778781737).

On 11 December the seventh ten-checkpoint gate after the iterator checkpoint
repeated all twenty campaigns. Each command exited zero, with no witness
and byte-identical output to the sixth gate. The settings application now
dispatches its four endpoints against a real file. Separate transport tests
exercise an IPv4 loopback listener, request decoding, response bytes and
connection completion on Linux and macOS. Application dispatch through a
live connection, task-set admission, signal-driven shutdown and the full
settings server entry still require their own evidence (oracle sections
16.130–16.136). [Campaign run](https://github.com/apology-is-policy/villanelle/actions/runs/48816377231)

The maintained settings exchange now has a single-connection executable
fixture. Eight real TCP clients checked complete responses, including HEAD,
and shared a file across process launches for update, lookup and removal.
A rejected host header preserved the original file bytes. Five scripted
exchanges separately check disconnect, read failure, send failure, shutdown
and an uncertain replacement. Section 16.140 of the oracle document gives
the command. Concurrency and the complete server launch still have
separate exits.

Corpus O14 closed on 11 December 2026 for the production settings service.
The first client withheld its final header bytes. A second client received
its complete response in 0.489–0.599 ms in three ordinary runs and
0.800–0.887 ms in three sanitized runs. The application uses an async
named request boundary with a synchronous contingency. The tests check
both replies, the single release of each connection and the listener, and
first- and second-signal behavior. The earlier nested-run control held
the ready client for 1.15 seconds. The production and control commands
are in oracle sections 16.144 and 16.156.

The checkpoint-80 and checkpoint-81 full runs each reproduced the twenty
previous campaign reports byte for byte with zero findings. The
post-publication checkpoint-81 job recorded 727 Rust tests, 2,324
conformance runs, 1,939 erased comparisons and 3,439 replayed certificates.
[Checkpoint 80 campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48823957054),
[checkpoint 81 campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48825628138)
and [post-push workflow](https://github.com/apology-is-policy/villanelle/actions/runs/48828915631).

RB27 closed on 11 December 2026. A stopped native member withdraws a
pending host operation. If the operation has already completed it releases
the returned resource or the superseded fault text. Section 7 names the
source, C and leak tests that distinguish the cases.

At the hundredth checkpoint after the iterator work the 20 campaign
commands exited zero and left no finding. Sixteen reports were
byte-identical to checkpoint 90. The 10,000-seed slice-five campaign
retained all 1,600,245 core executions and checked 3,188 generated
Rails walks, up from 2,768. The 420 new walks reached 9,250 scalar
steps in the lowered program and 15,402 in the byte-by-byte reference.
Generating interpolation also changed resource demands: 64,542 of
533,415 storage-limited executions exhausted, previously 36,325.
The forty-seed mutation campaign drew six more literal changes; all six
were accepted without a stuck run. It recorded 2,690 checker refusals.
The slice-three and slice-four native programs retained their outcomes
and checking counts. Their allocation totals rose from 32,202 to 32,506
and 107,252 to 108,342 respectively. Tracing all 1,200 native batches of
each slice attributes the increases to owned clones of shared text: 304
extra allocations requesting 1,076 bytes in slice three, and 1,090
requesting 3,846 bytes in slice four. All other allocations matched batch
by batch. The C ownership repair first incurred the cost. The next
checkpoint, which added ranges, made no further change to these counts.
A research-only address-and-extent test for known immortal literals
removed all the extra allocations while retaining the necessary heap
copies. Its linear search over the module’s literals is unqualified for
production. [Allocation attribution](https://github.com/apology-is-policy/villanelle/actions/runs/48843861831)
and [literal recognition experiment](https://github.com/apology-is-policy/villanelle/actions/runs/48843874941). [Complete campaigns and outputs](https://github.com/apology-is-policy/villanelle/actions/runs/48838039216).

A separate private prototype lets the linker discard unused literals
individually. The one-literal consumer retained seven literal bytes on
GNU ld, LLD and Apple ld. It recovered the earlier allocation counts
in 95,460 native runs. Copying a prefix still cost more on all three.
The ordinary compiler at this checkpoint keeps the owned copy. The
336 paired timing medians, executable sizes and archive replay are in
[the native clone study](../../experiments/collections_review/text_clone_study/README.md)
and oracle section 16.180.

At checkpoint 110 all twenty campaign commands exited zero and left no
finding. Each report was byte-identical to checkpoint 100, including the
3,188 generated walks and the traced slice-three and slice-four allocation
totals. The live settings retry policy, paper parser-to-interpreter
consumer, standalone floating-point C caller and exhaustive scalar
decoder also ran in their focused tests (oracle sections 16.169–16.176).
[Complete campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48846372959).

At checkpoint 120 (Claude, 12 December) all twenty campaign commands exited
zero with no finding, and their eighteen reports of slices 1 to 4 were
byte-identical to checkpoint 110.
[Complete campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/48859891290).

Checkpoint 130 (Claude, 12 December) closes a batch of float breadth in the
generator of slice 5 (oracle sections 16.187–16.194) and RC52. Each
checkpoint ran the twenty campaigns before it was committed. The last run is
on the code of the final checkpoint. All twenty commands exited zero with no
finding, and the eighteen reports of slices 1 to 4 are byte-identical to
checkpoint 120. The 10,000-seed campaign of slice 5 accepted all 10,000
programs (1,598,970 runs; 1,599,591 at checkpoint 120). The mutant campaign
of its first forty programs grew from 17,296 to 17,844 mutants: 12,463 were
accepted with no stuck run, and 1,876 of the rejected ones have a stuck run.
The growth comes from seeds 12, 23 and 26, whose structs gained float fields
in the fourth checkpoint, and the audit of slice 5 was redrawn there.
[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49043928517).
Known gaps, found while writing the batch and not closed by it:

- a parameter of a control type (a chooser) still takes only integers and
  Booleans, so no generated decision on a control parameter passes a float.
  Closed on 13 December (oracle section 16.195; seed 1879 in both
  phase-five harness tests);
- floats in generated text interpolation were not examined. Corrected on
  13 December: this was not a generator gap. Interpolation takes only a
  string or an integer, and the core refuses other operand types
  (`$text_join`, core section on Rails interpolated strings).
  `interpolation_reads_one_complete_string_or_integer_expression` in
  `v2/tests/rails_interpolation.rs` refuses `"{1.5}"`. Admitting floats
  would be a language decision, and none has been asked for.

No survey of every generator form was made, so others may remain. On
13 December part of one was made (oracle section 16.196): async controls,
host async controls, spawns and named boundaries already carry floats, and
`await-float`, `spawn-float` and `supervise-float` now hold that in the
breadth harness and the checker test. The same day loops and recursive
calls were found to carry floats as well, held by `loop-float` and
`recursive-float` (oracle section 16.197). A fault message is a string by
[E-Fault]. Captured outcomes carry floats too, held by `capture-float`
(oracle section 16.199), and a resource is a handle of the host with no
fields. That finishes the survey.

Checkpoint 140 (Claude, 13 December) closes RS14 (its interior effect
comma), finishes the float survey that checkpoint 130 left open (oracle
sections 16.195 to 16.197 and 16.199), and closes RB30 (oracle section
16.198): a native recursion past the stack now ends `exhausted`, by the
author's choice of that day, at no cost measured at `-O2`. Each checkpoint
that changed code ran the twenty campaigns before it was committed. The
fifth and sixth changed no emitted code and ran the strict workflow alone.
The last run is on the code of the ninth checkpoint; the tenth changes only
this document and the records. All twenty commands exited zero with no
finding. The eighteen reports of slices 1 to 4 are byte-identical to
checkpoint 130, including where compiled code now checks the stack. The
10,000-seed campaign of slice 5 accepted all 10,000 programs (1,600,128
runs; 1,598,970 at checkpoint 130). The first checkpoint's float choosers
changed 4,800 of the first 200,000 programs, none among the first forty.
The mutant campaign of the first forty programs is unchanged except for
the list of constructs it does not reach, which names the five new
coverage constructs it lacks.
[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49100990829).
Known gaps, found while writing the batch and not closed by it:

- the cost of the stack check was measured on an Apple M2 alone; x86-64
  and Linux run the tests in the strict workflow but time nothing, and
  async recursion keeps a thread-local check that was not timed;
- the reserve below the limit of the stack is a fixed share, an eighth
  between 64 KiB and half, not computed from the frames of the chains it
  covers;
- two questions found on the way need the author: a bound on an
  associated type (RS1 owes it; v2 has no kind bounds on type parameters),
  and the conditional move that matches the standard library's binary
  search on x86 (oracle section 16.81), which needs a hint or a rule for
  `? c → a │ b`. The author answered the second on 13 December with the
  select `‽ c → a │ b` (core, [E-Select]); see below.

Checkpoint 150 (Claude, from 13 December) builds the select. Its first
checkpoint gives the core form (oracle section 16.200): grammar, [E-Select],
[C1], [P7], [E-Formula] and [I14], the oracle, the erased interpreter, the
checker and compiled code, with `select … !unpredictable`. The second gives
the Rails form and the word `!?` (oracle section 16.201). The third has the
ordered search choose its base by a select, which a cross compilation for
x86-64 turns into `cmov` where it had a jump (oracle section 16.202). The
fourth times it on one hosted x86-64 runner (oracle section 16.203): with
random needles the kernel at `u32` takes 0.82 to 1.02 times Rust's
`partition_point`, where it took 1.7 to 6.2 times with a jump, and with one
needle repeated it gives up the jump's advantage, as Rust does. The fifth
has the generator of slice 5 write selects (oracle section 16.204). The
sixth times the generic library on owning rows of oracle section 16.81 on a
hosted x86-64 runner (oracle section 16.205), and finds no change: LLVM's
InstCombine distributes the select over the phi of the comparator's
decision and drops the mark, so the loop keeps its jump and the library
stays at 2.2 to 3.7 times Rust's `partition_point` with random needles on
4,096 rows (RB31). The seventh finds, in hand-edited IR, a shape of the
condition that keeps the mark (oracle section 16.206), and the eighth makes
compiled code use it, which closes RB31: the generic library takes 0.97 to
1.03 times Rust's `partition_point` on a hosted x86-64 runner (oracle
section 16.207).
The ninth points oracle section 16.81 at the sections that closed its gap.

Each checkpoint that changed code ran the twenty campaigns before it was
committed; the fourth, sixth, seventh and ninth changed no code of the crate
and ran the strict workflow alone. The last run is on the code of the
eighth checkpoint; the ninth and tenth change only documents and records.
All twenty commands exited zero with no finding. Against checkpoint 140,
the eighteen reports of slices 1 to 4 are byte-identical. The two of slice 5
changed with the fifth checkpoint, as derived there: the 10,000-seed
campaign accepted all 10,000 programs (1,599,312 runs; 1,600,128 at
checkpoint 140), and the mutant campaign of the first forty programs found
nothing and lists `float-select` among the constructs it does not reach.
The first, second, third, fifth and eighth checkpoints' campaigns were
compared with the one before each, and only the fifth changed a report.
[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49287631724).
Known gaps, found while writing the batch and not closed by it:

- the select's times on x86-64 come from GitHub-hosted runners, one of each
  model named in oracle sections 16.203, 16.205 and 16.207, and the
  owning-row probe ran with one comparator; AMD processors were not timed
  with the probe after RB31, and arm64 chose with `csel` before the select;
- reading a condition through the tag covers a name of `bool` bound in each
  arm of one decision to a literal or a parameter, in a control without a
  task frame; a select whose condition is another phi, such as a name
  assigned in a loop, may still lose its mark, and nothing measures that;
- the select's mark is a hint: no test asks for a `cmov` in the code that
  clang makes, only for the mark in the IR; the assembly of oracle sections
  16.203 and 16.207 is the evidence that it is honoured.

Checkpoint 160 (Claude, 14 December) gives the library's sort the insertion
that the author chose that day, and the fact logic the length and the
boundaries of a string literal. Its first checkpoint records the author's
choices of 13 and 14 December in the plan. The second builds the checked
block move `slide` (oracle section 16.208): core section 6.6, the prelude,
[U12], the oracle, the erased interpreter, the checker and compiled code.
The third has `insert_at` of `v2/library/ordering.rails` scan and then move
one block (oracle section 16.209). The fourth closes RB32, found while the
test of the fifth was written: the C header defined a struct before a
variant or an outcome that it holds by value, and C refused it (oracle
section 16.210). The fifth gives a parameter that borrows a struct its
`align` and `dereferenceable` (oracle section 16.211), with which LLVM
reads the comparator's direction once before the scan and not in every
round of it. The sixth times the published library, the block move and the
borrowed struct in one process against the same Powersort in Rust, on six
hosted machines (oracle section 16.212). The seventh makes the byte length
of a string literal, and whether a numeral is a scalar boundary of one,
instances of [A3] that the kernel computes again (oracle section 16.213),
and closes RC53, found with it. The eighth closes RC54, which the campaigns
of the seventh found: a literal has the instance of its length where a
text is measured, and not in every query (oracle section 16.214). The
ninth brings the roadmap rows of `CLAUDE.md` and of the README up to date
and is this paragraph.

Fifty-one mutants each fail a test: 21 of the block move, 6 of the
library's text, the old order of the header, 4 of the attribute, 11 of the
literal's facts and 8 of when a literal has its length. Four of them
passed every test as first written, and each then got its test: an oracle
whose `slide` does not access the vector through its borrow, a checker
whose miss names the first index as the one outside, and two kernels that
answer the predicate for a text that is no literal or a position that is
no numeral. The second of these, made in `swap`, had passed the tests of
`swap` as published; `a_swap_miss_does_not_say_which_index_is_outside`
holds it now. Two published expectations changed.
`a_borrowed_parameter_is_aligned_and_dereferenceable_for_the_call_rb6`
asked for `ptr %p6` where a control borrows a struct, which recorded that
section 16.34 gave a struct no attribute and was no requirement of the
language. It asks for `ptr align 4 dereferenceable(8) %p6` now, and
`a_borrowed_struct_is_dereferenceable_for_its_size_in_c_and_in_llvm` holds
the size and the alignment against C and against LLVM. And three tests of
`v2/tests/kernel.rs` asked for the instance of a literal's length in
queries that they built without the measure of a text, which the checker
writes beside the predicate. Since the eighth checkpoint they write the
measure, and assert what they asserted.

The timing (oracle section 16.212,
`experiments/collections_review/powersort_native/block_move`) has 108
workloads on two machines of each of three kinds of hosted runner, in two
link orders: 1,296 ratios for each pair of implementations. The library
with both changes takes more than 1.2 times the same algorithm in Rust in
10 of them, and 1.252 times at worst. The published library was over in 58
against Rust with its insertion, and the block move alone in 289. Over all
ratios the library takes 0.808 of the published library's time (geometric
mean). The first run of the study showed one workload slower than the
published library on every machine. That was an error of the harness: the
merge's workspace of 512 KiB came from fresh pages in some rounds and from
kept pages in others, differently for each implementation, and the page
faults were inside the timed region. The driver counts them now, and the
ratios are taken with an allocator that keeps its pages.

Each checkpoint that changed the crate ran the strict workflow on a branch
of its own before it was built on. The second, third, fifth, seventh and
eighth ran the twenty campaigns as well. The fourth changes only the C
header, which no campaign reads. The sixth touches no path of the crate,
and the ninth and tenth change only documents and records, so the last run
is on the code of the eighth checkpoint. In every run all twenty commands
exited zero with no finding. The reports of the second, third and fifth
were byte-identical to checkpoint 150. Those of the seventh were not, in
fifteen of twenty, where the eighteen of slices 1 to 4 had been expected to
stay: the search built 9 to 21% more nodes of diagrams for as many
queries, and twelve mutants that had been refused were accepted (RC54,
section 5). Each of the twelve was read. Each rests on the length of a
literal and none has a stuck run (oracle section 16.214). Against
checkpoint 150, the last run stands so:

- the five reports of slice 1 are byte-identical;
- the three 10,000-seed campaigns of slices 2 to 4 and that of slice 5
  accepted all 10,000 programs, with the runs they had (1,599,312 in
  slice 5);
- the mutant campaigns of slices 3, 4 and 5 count the twelve mutants:
  1,775 rejected where 1,779 were, 3,255 where 3,257 were, and 2,842 where
  2,848 were, with the same 1,274, 2,258 and 1,925 of them refused with a
  stuck run. No other line of a report differs but the line of the search;
- in the fifteen reports of slices 2 to 5 the search adds 0.6 to 8.0% more
  premises, writes 0.3 to 6.1% more rows and builds 0.1 to 4.2% more nodes
  of diagrams than at checkpoint 150. Against the seventh checkpoint the
  fifteen differ in that line alone.

[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49385553284),
[those of the seventh checkpoint](https://github.com/apology-is-policy/villanelle/actions/runs/49372985385).
Known gaps, found while writing the batch and not closed by it:

- the exit of phase 5 for the sort is not met. Random ranks at 4,096 rows
  take 1.205 and 1.208 times the same algorithm in Rust ascending on one
  AMD EPYC 9V74 and 1.217 and 1.221 descending on the other, in the two
  link orders of each. The other six ratios over 1.2 are over in one link
  order and at 0.79 to 1.20 in the other. What is left is in the sizes
  that merge, and its cause was not looked for. (The cause was found on
  22 December 2026: RB36 in section 7. RB37 there has the Intel processors);
- with Clang 15, inputs of equal ranks take up to 1.71 times the time they
  took before the borrowed struct was marked, on 12 of 18 such workloads
  of the Intel Xeon 6973P-C (still 0.78 of Rust's time). The code of the
  loop that finds a run was not read, so the cause is not known. On the
  same machine the block move alone is no faster than the exchanges on
  the patterns that insert (1.030);
- every time is from a GitHub-hosted runner. Apple silicon was not timed
  (the clock of macOS steps by a microsecond), nor another type of row or
  comparator, nor an AMD processor other than the EPYC 9V74;
- the earlier studies of this sort
  (`experiments/collections_review/powersort_native/insertion_workloads`)
  used the allocator as it comes, so their ratios at 32,768 rows may carry
  the error of the page faults. They were not repeated;
- the generator writes no `slide`, as it writes no `swap`, so no campaign
  reaches either, and the fact logic says nothing of where the elements
  are after a move. (The generator writes both since 22 December 2026:
  oracle section 16.637);
- a mutant of the checker passed the published tests of `swap`. The tests
  of the other built-in operations were not searched for the like;
- a borrow of a variant or of an outcome carried no `dereferenceable` (it does since
  22 December 2026: oracle section 16.638);
- a literal answers the predicate at numerals alone. A position that is no
  numeral has no answer from a literal, and the scalars of a literal are
  no terms (oracle section 16.213);
- what the search still adds over checkpoint 150 is in controls that
  measure a text: there every literal of the control has its length, and
  [S5] pairs it with the lengths of vectors and maps, which it can never
  equal. The length of a vector literal and of `∅` is an instance of every
  query as before. Neither was measured apart. The slice 3 mutant
  campaign has the most left, 8.0% more premises;
- the checker's time was not measured, only its counts. The durations of
  the hosted jobs say nothing: the 10,000-seed campaign of slice 1, whose
  work did not change, took 208, 202 and 249 seconds in the campaigns of
  the fifth, seventh and eighth checkpoints;
- in the README, only the phase rows and the cell of slice 4 for compiled
  code were brought up to date. The other cells of its table of slices
  were not held against the table of this section, and the list of states
  in `docs/v2/README.md` was not brought up to date either;
- the table of section 9 had no rows for RB28 and RB29, which section 7
  closes. They were added in the eighth checkpoint, from the text of
  section 7.

Checkpoint 170 (Claude, 14 and 15 December) begins the work for the
application of phase 8, which the author chose on 14 December: a port of
the work queue `beanstalkd`. The port itself is not begun. The batch
builds what the author chose for it once the original was read. Its first
checkpoint records the choice of the application in the plan. The second
records the choices for the port, with the proposal for sharing between
tasks (`docs/v2/sharing-proposal.md`, accepted that day) and the study of
the queues of a tube (`experiments/collections_review/job_queue`). The
third builds the bytes of a text as a view, `&bytes(p)` of the type
`&[u8]` (oracle section 16.215): the core, the fact logic, Rails, the
oracle, the erased semantics, the checker and compiled code. The fourth
builds the operation `as_text` through the same seven, which reads a
shared borrow of a vector of `u8` as text where its bytes are well-formed
UTF-8 (oracle section 16.216). The fifth records its timing against
Rust's `from_utf8` on hosted machines (`experiments/bytes_as_text`). The
sixth has the generator of slice 5 write both views in one program in
four, with two mutation kinds aimed at the loan of a name that reads a
place the other way (oracle section 16.217). The seventh writes the
validator of `as_text` again and closes the gap that the fifth had found
on an Arm Neoverse-N2 (oracle section 16.218). The eighth adds a generic
binary heap with places to the library, `v2/library/heap.rails` (oracle
section 16.219). The ninth specifies the cell of the proposal in the
core, the fact logic and the surface, and reads and runs it in the oracle
and the erased semantics (oracle section 16.220); it closes RO23, found
with it. The tenth gives the checker its rules for a cell (oracle section
16.221) and closes RC55 and RS26, found while they were written. This
paragraph follows it in a commit of documents.

404 breaks of the code were written in the batch, each one change at one
place, and run against the tests of their checkpoint: 30 of the byte
view, 61 of `as_text`, 39 of the generator and 18 of the two mutation
kinds, 66 of the validator, 65 of the heap, 76 of the forms of a cell and
49 of the checker's rules for one. 395 fail a test. Nine pass every test,
each with the reason why no program can show it: one of the byte view,
seven of the forms of a cell and one of the rules (oracle sections
16.215, 16.220 and 16.221). Breaks that passed every test as first
written showed tests that were missing, and each has its test now: three
unit tests of the generator, which let it write a literal's length by
scalars, a fresh vector of ill-formed rows alone and an exclusive borrow
name as an operand; one of the mutation kinds, whose borrow was bound on
every history; five rows of the validator's table, a byte of `00` to `3F`
in each place that a mask tests; `pop_least` of the heap with nothing
ensured of the places; ten of the forms of a cell (oracle section
16.220); and three of the rules, the sort of a cell, the move that
`cell(e)` and `contents(e)` make without the mark, and the contents of a
cell outside a loop. Seven breaks of the validator are caught only by the
C caller that puts the bytes at the end of a page.

Three findings were made and closed in the batch: RO23 (section 6), RC55
(section 5) and RS26 (section 8). The last two are corrections of the
specification, [L3] (a) and [W16] of the core, which the oracle showed
before the rules were published. Two errors of the ninth checkpoint were
found by the tenth, when the checker first read its files (oracle section
16.221): the Rails file `v2/tests/cells/cells.rails` had two generic
controls that the checker refuses in their abstract instances, and seven
controls of the clause file added to the contents of a cell with `+`,
which [P5] refuses where nothing is known of them. The runs of both
files were as the oracle says in either state, and the ninth checkpoint
claimed no check of them.

Each checkpoint that changed the crate ran the strict workflow on a branch
of its own, and its runs were read before the next was committed on it:
the third, fourth, sixth, seventh, eighth, ninth and tenth. The strict
run of the tenth has 878 tests, where checkpoint 160 had 820, with the
380 files, 2,465 runs and 3,678 certificates of the workflow's lists,
which hold no file of this batch: the files of the byte views, of
`as_text` and of the cell are run by their tests. The sixth, seventh,
ninth and tenth ran the twenty campaigns as well. The third and fourth
did not, since no generated program held either view before the sixth,
whose campaigns are the first on their code. The eighth changed no file
under `v2/src`. In every run all twenty commands exited zero with no
finding. Against checkpoint 160 the last run stands so:

- the eighteen reports of slices 1 to 4 are byte-identical, in each of
  the four runs;
- the two of slice 5 differ since the sixth checkpoint, as the change to
  its generator says, and are byte-identical in the three runs since.
  The 10,000 programs are accepted, with 1,598,118 runs where they had
  1,599,312, and no listed construct is left unreached; the search asks
  3,117,262 queries where it asked 3,108,917 and builds 298,117,928
  nodes of diagrams where it built 307,199,004. The mutant campaign has
  18,479 mutants where it had 18,071: 2,978 are rejected where 2,842
  were, 2,012 of them with a stuck run where 1,925 were, and none with a
  stuck run is accepted. The two new kinds made 22 of them: 7 are
  refused at reading and 15 rejected, 12 of those with a stuck run;
- no report differs between the ninth checkpoint and the tenth. No
  generated program holds a cell, and what the checker asks of a program
  without one did not change.

[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49507798033),
[those of the sixth checkpoint](https://github.com/apology-is-policy/villanelle/actions/runs/49446259037).

Known gaps, found while writing the batch and not closed by it:

- the port is not begun, and of the sharing that the author chose for it
  only the cell is specified. The promise, the future and `await first`
  are neither specified nor built;
- a cell is not compiled: compiled code refuses, by name, every
  declaration that uses one. The generator writes no cell, so no campaign
  reaches the forms or the rules, which rest on the clause file and the
  tests of oracle sections 16.220 and 16.221 alone (added the same day,
  after the batch: compiled code has cells since the first checkpoint of
  the next batch, oracle section 16.222, and the generator writes them
  since its second, section 16.223);
- the rules for a cell refuse programs whose runs end (oracle section
  16.221, "what the rules ask beyond what a run needs"). Nothing is known
  of the contents at an opening. [L3] (b) and (c) go by the type of the
  cell, and (b) counts the operands of a built-in operation too. [L4]
  keeps every borrow from an opening in its control. An instance of a
  generic control at a type that holds a cell can be refused where the
  generic declaration is accepted (core, [L3] (b)). No program was found
  in which the second clause of (c) alone excludes a stuck run;
- the names `bytes`, `as_text`, `cell`, `open` and `contents`, the Rails
  spelling `~open(c)`, and whether a cell is opened shared too are not
  confirmed by the author, and neither is the interface of the heap (the
  author confirmed the interface of the heap on 15 December 2026, after
  this paragraph was written);
- the library's heap takes 1.07 to 1.64 times the time of the study's heap
  for one `copy` type in five cases of six, which generic code cannot
  match without a bound on its type parameter (RS1). It was timed on one
  machine, an Apple M2 under other load, and on no hosted runner;
- the library's map against `BTreeMap` in the two cases of the study where
  it is slower: 1.242 and 1.426 on 15 December, 1.284 and 1.451 the day
  before (`experiments/collections_review/job_queue`);
- `as_text` on an AMD EPYC 9V45 with Clang 15 takes 1.08 to 1.20 times
  the time of `from_utf8` for text of scalars of four bytes, and the
  adopted validator was not timed on an Arm Neoverse-V3
  (`experiments/bytes_as_text`). The fact logic knows nothing of a byte
  and excludes neither alternative of `as_text`;
- no hosted campaign compiles the programs of slice 5. The 121 of its
  first 900 programs that the sixth checkpoint changed were compiled and
  run against the oracle on an Apple M2 alone (oracle section 16.217);
- the gaps of checkpoint 160 stand as its paragraph has them. None was
  worked on in this batch.

Checkpoint 180 (Claude, 15 and 16 December) continues the sharing between
tasks that the author chose for the port of `beanstalkd`. The port is not
begun. The first checkpoint gives compiled code the cell (oracle section
16.222: a cell is the value it holds and an opening is its address) and
closes RO24, found with it. The second has the generator of slice 5 write
cells in one program in four, in one body at a time, with two mutation
kinds aimed at an opening (oracle section 16.223); it closes RG20, found
with it, and found RG21: no run showed what a control leaves behind a
borrowed argument, so the harness and the audits were blind to a write
that nothing gives back. The third, fourth and fifth close RG21 in three
steps: the two interpreters record what a run leaves and are compared on
it, and a directive states it (oracle section 16.224, with core sections
6.11 and 8); the native harness says it for a compiled run, which is held
to it (section 16.225; RB33 found and closed with it); and the audits
count a run of a mutant as differing where it leaves another value there
than the program's run (section 16.226). The sixth specifies the promise
and its future in the core, the fact logic and the surface, with the
author's three answers of 15 December (core, section 11, RP1 to RP3): a
run at rest ends the execution `deadlocked`, `take` lists `cancelled`,
and the promise has the kind `must`. The seventh reads and runs the
promise in the core text, the oracle and the erased semantics (oracle
section 16.227) and closes RO25, found with it. The eighth reads and
writes it in Rails (section 16.228). The ninth gives the checker its
rules for a promise and lists the four operations in the prelude (section
16.229). This paragraph follows it in a commit of documents.

**The promise is not done, and `await first` is not begun.** The batch
was planned with compiled code for the promise and with `await first` in
it. Rails for the promise took a checkpoint of its own, and both are left
to the next batch: compiled code refuses, by name, every program that
uses a promise (`codegen::promises_not_compiled`, a stand-in), and
`await first` is neither specified nor built.

Breaks of the code were written at each checkpoint that changed the
crate, each one change at one place, and run against the tests of their
checkpoint: 32 of cells in compiled code, 51 of the generator and its two
mutation kinds, 28 of what the interpreters record, 31 of the native
harness, 15 of the audits, and those of the promise in rounds, as tests
were added and breaks written again: 118, 13, 9 and 2 of the reading and
the two semantics, 86, 84, 9 and 2 of Rails, and 38 of the checker's
rules with nine of the text of the prelude. Nine pass every test and
stay, each with the reason why no program can show it: two of the two
semantics, four of Rails and three of the rules (oracle sections 16.227
to 16.229). One more passed, of the backend's types for a cell, and
showed an arm that no program reaches: it is removed, as are two lines
of the native harness and three conditions of the Rails reader that
breaks showed to be without effect. Every other break fails a test in
the last round of its checkpoint. Breaks that passed every test as first
written showed tests that were missing, and each has its test now: two
tests of the generator of
cells, a run of the conformance file of what a run leaves, the module
test of the audits, four tests of the reading of the promise (a callee
that is lent a future, a program whose only use of a promise is the
operation, a payload that promises a type of the kind `must`, a control
with a promise given for a parameter of control type), and nineteen of
Rails, two of them for the cell's [W16]. No break of the checker's
rules showed a missing test.

Five findings were made in the batch and closed in it: RO24 and RO25
(section 6), RG20 and RG21 (section 4) and RB33 (section 7). RG21 was a
blindness of the harness, not an error in a program: no run showed what
a control leaves behind a borrowed argument, so the two interpreters, the
compiled runs and the audits were compared on less than an execution
shows. Section 6.11 of the core counts it in the observation since this
batch, and section 8 says what an argument of a borrow type is. The
draws of the audits of slices 3 to 5, run again with it, are the same
mutant by mutant. The core was corrected in two more places for the
crate: [E-Take] (the task reads the future where it awaits too) and [C1]
(a float at any depth of the key type of a map, RO25). Section 4.3 of
the surface gained four statements that the reader of Rails asked for
(oracle sections 16.228 and 16.229).

**Errors of the seventh and eighth checkpoints were found by the
ninth**, when the checker first read their files (oracle section
16.229). The clause file of the promise had a stuck run that it did not
state, of a boundary that ended its work with a member in its set where
the host cancels the root and gives the owner the turn first; seven of
its controls bound a name twice, two left a promise on arms that no run
takes, and three sums could overflow. The Rails file had `⊥` on 33 arms
of `give` and `take` that nothing proves impossible, and two generic
controls that held a value of their parameter type across an `await`.
The two checkpoints had said that only the care of the writer kept those
files within the rules, and claimed no check of them; the runs that they
stated end as stated.

Each checkpoint that changed the crate ran the strict workflow on a
branch of its own, and its runs were read before the next was committed
on it: all but the sixth, which is documents, and this one. The strict
run of the ninth has 943 tests, where checkpoint 170 had 878, with 381
files, 2,482 runs and 3,678 certificates of the workflow's lists: one
file and 17 runs more, the conformance file of what a run leaves; the
files of the cell and of the promise are run by their tests. The first,
second, third, fourth, seventh, eighth and ninth ran the twenty campaigns
as well. The fifth did not, since it changed no code of a campaign. In
every run all twenty commands exited zero with no finding. Against
checkpoint 170 the last run stands so:

- the ten reports of slices 1 and 2 are byte-identical, in each of the
  seven runs;
- the eight of slices 3 and 4 gained lines at the fourth checkpoint and
  changed in nothing else: each says how many runs end with a borrow
  among the arguments of their entry and how many of them leave another
  value behind one (168,587 and 10,553 of the 10,000 programs of slice
  3, 401,354 and 28,282 of slice 4), and the two campaigns that compile
  say how many compiled runs were held to it (9,984 and 23,756);
- the two of slice 5 differ since the second checkpoint, as the change
  to its generator says. The 10,000 programs are accepted, with
  1,953,966 runs where they had 1,598,118, and no listed construct is
  left unreached; 623,005 runs are lent a place and 259,398 leave
  another value behind it; the search asks 3,242,650 queries where it
  asked 3,117,262 and builds 292,185,774 nodes of diagrams where it
  built 298,117,928. The mutant campaign has 19,122 mutants where it had
  18,479: 3,246 are rejected where 2,978 were, 2,245 of them with a
  stuck run where 2,012 were, and none with a stuck run is accepted. The
  two kinds aimed at an opening made 113 of them, all rejected, 111 with
  a stuck run. One line of the first changed at the third checkpoint,
  where the comparison of two orders of the turns began to count what a
  run leaves: 14,377 runs end otherwise with the first waiting
  operation, where 14,370 did;
- no report differs between the fourth checkpoint and the ninth. No
  generated program holds a promise, and what the checker asks of a
  program without one did not change.

[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49701324763),
[those of the second checkpoint](https://github.com/apology-is-policy/villanelle/actions/runs/49589636641),
[those of the fourth](https://github.com/apology-is-policy/villanelle/actions/runs/49620852018).

Known gaps, found while writing the batch and not closed by it:

- the port is not begun. Of the sharing that the author chose for it,
  the promise is not compiled and `await first` is neither specified
  nor built; both were planned for this batch;
- no generated program holds a promise, and no generated task shares a
  cell: no campaign reaches the rules of a promise, or a cell that two
  tasks open. They rest on the clause files and the tests of oracle
  sections 16.221 and 16.227 to 16.229 alone;
- the checker proves nothing of [E-Rest]: a program whose run ends
  `deadlocked` is accepted;
- the rules for a promise refuse programs whose runs end (oracle section
  16.229, "what the rules ask beyond what a run needs"): every arm of
  `give` and of `take` is written out, since nothing is known of what
  either selects; arithmetic on what `take` gives or `gone` gives back
  needs a test or an operator that cannot be stuck; a shared borrow of a
  future is ended by a `take` on its place; and generic code holds no
  value of a parameter type where it awaits (RS1). The contract of
  `give` has no condition, so the checker does not know that `gone`
  gives back what was given, which every run holds;
- Rails is stricter than the core in one point and narrower in another:
  generic code makes no promise of an instance of a generic struct that
  does not use its parameter (oracle section 16.228; it does since
  24 December 2026, section 16.664), and `capture
  promise()` and `forward promise()` are refused, since nothing in them
  writes the type of what is promised (section 16.229). A promise that
  stands directly in a box is taken out by no form;
- the names of the forms of the promise (`promise`, `future`, `give`,
  `abandon`, `take`) and of `deadlocked` are the specification's and are
  not confirmed by the author, nor are those that the paragraph of
  checkpoint 170 lists for the cell, the Rails spelling `~open(c)` and
  whether a cell is opened shared too;
- no hosted campaign compiles the programs of slice 5. Its first 300
  programs, those with cells among them, were compiled and run against
  the oracle on an Apple M2 alone: 114,816 compiled runs end as the
  oracle's, and 35,684 of them were held to what the oracle's run leaves
  behind its borrowed arguments (oracle sections 16.223 and 16.225);
- the gaps of checkpoints 160 and 170 stand as their paragraphs have
  them, but for the cell, which is compiled and generated since the
  first two checkpoints of this batch, and the interface of the heap,
  which the author confirmed on 15 December.

**The batch was pushed with a crate of the repository that did not
build** (16 December 2026, found by the run that follows a push and
corrected the same day). The bridge crate of the web workbench
(`editors/web/wasm`) matches on the ends of an oracle run, and the
seventh checkpoint gave the oracle the end `deadlocked`. The `v2`
workflow, which each checkpoint ran on a branch of its own, does not
build that crate, and the workflow of the workbench runs on `main`
alone: nothing compiled the bridge crate between the seventh checkpoint
and the push, and [the run after the
push](https://github.com/apology-is-policy/villanelle/actions/runs/49706597559)
failed at its lint with a match that is not exhaustive. No hosted or
local check of the `v2` crate was wrong; the claim that the batch was
validated did not cover this crate, and the paragraph above did not say
so. The correction gives a run at rest its own kind in the answer of the
stepper and the directive that expects it (`=> deadlocked`), with a test
that steps a task at rest and the same task cancelled
(`interactive_stepper_reports_a_run_at_rest_as_deadlocked`), which fails
with either arm changed. Since then the local gate of a checkpoint lints
and tests the bridge crate, and the workflow of the workbench is run on
the branch of a correction or a batch before it is pushed to `main`.

Checkpoint 190 (Claude, 16 and 17 December) finishes the promise and
builds `await first`, the last part of the sharing that the author chose
for the port of `beanstalkd`. The port is not begun. The first
checkpoint compiles the promise and its future (oracle section 16.230: a
promise and a future are each the address of their link; a task waits
for a link as a root or a member; a run at rest ends `deadlocked` in the
native harness and stops the process in a program) and closes RB34,
found with it. The second gives a program with a promise its C
interface, which no link crosses ([W17]; section 16.231): no stand-in of
the promise is left. The third has the generator of slice 5 write
promises in one program in four, with members that give, take and relay
and runs that come to rest, and two mutation kinds aimed at a promise
and at `take` (section 16.232); it closes RG22 and RB35, found with it,
and RC56, which its first hosted campaign found. The fourth specifies
`await first` in the core and the surface ([W18], [E-First], [TK9],
[U28]) with the author's answers of 16 December (core, section 11, RF1
and RF2): the form has one `cancelled` of its own, `next` of a set is
among its operands, and the cell keeps its names and one exclusive
opening. The fifth reads and runs the form in the core text, the oracle
and the erased semantics (section 16.233) and closes RO26, found with
it. The sixth reads and writes it in Rails (section 16.234). The seventh
gives the checker its rules (section 16.235). The eighth compiles it in
a task that is not a member of a set (section 16.236), and the ninth in
a member task (section 16.237): a member parks at the form with a record
that its header names, and the scheduler asks at the start of each turn,
after the root, as the oracle's step does. No stand-in of the form is
left. The tenth writes a test that was missing, which a break showed
while the ninth was written: the stop of a member at a single await
writes back what the host wrote behind a view, and no test held it
(section 16.238). This paragraph is in the same commit.

**`await first` is not done.** The generator writes no form, so no
campaign reaches one in the checker or in compiled code. The form rests
on its clause files and their tests: the clause file of section 16.233,
the Rails file of section 16.234, the rule files of section 16.235, and
the files of sections 16.236 and 16.237 (`roots.core`, `links.core`,
`next.core`, `alone.core`, `members.core`, `member_links.core`) with
the C host of a view.

Breaks of the code were written at each checkpoint that changed the
crate, each one change at one place, and run against the tests of their
checkpoint, in rounds as tests were added and breaks written again: 87
of compiled code for the promise, 10 of its C interface, 38 of the
generator and its two kinds with 6 of RC56's repair, 64 of the reading
and the two semantics of the form, 52 of Rails, 37 of the checker's
rules, 75 of compiled code in tasks that are not members and 58 in
member tasks. Twenty-one pass every test and stay, each with the reason
why no run or no test can show it: five of the promise in compiled code
(section 16.230), five of the two semantics (16.233), four of the rules
(16.235), six of compiled code in tasks that are not members (16.236)
and one in member tasks (16.237). Code that breaks showed to be without
effect is removed: a condition of the generator, a type in a key of
RC56's repair and a condition of the Rails reader; two arms of the
semantics are made unreachable (section 16.233); and five breaks of
compiled code in tasks that are not members were of code that is gone
or was restored (section 16.236). Every other break fails
a test in the last round of its checkpoint. Breaks that passed every
test as first written showed tests that were missing, and each has its
test now. One of compiled code in member tasks passed every run by
luck: a header left naming the record of a form after a member's fault
was read, at the next offer of the host, from a slot that the code
after the form had reused, as a form with no operation. A run in which
the member's set is cancelled while it waits for a set of its own fails
with it now.

Five findings were made in the batch and closed in it: RB34 and RB35
(section 7), RG22 (section 4), RC56 (section 5) and RO26 (section 6).
RB35 (compiled code refused a member declared before the leaf member
that it spawns), RC56 (the checker named a conditional anew each time it
was written and reached the limit of [J6] on an obligation that repeated
nested calls) and RO26 (the erased semantics released nothing that the
statement after a completed await would take, where the fault of a
member reached its owner in the work of a named boundary) are older than
the promise and the form. The test of section 16.238 is of code older
than the batch too.

Each checkpoint that changed the crate ran the strict workflow and the
workflow of the web workbench on a branch of its own, and its runs were
read before the next was committed on it, but the fourth, which is
documents; the tenth ran them on the commit that is pushed. The strict
run of the ninth has
1,008 tests, where checkpoint 180 had 943, with 383 files, 2,490 runs
and 3,678 certificates of the workflow's lists. Every checkpoint but the
fourth and the tenth, which changes no code of a campaign, ran the
twenty campaigns as well; the third ran them twice, since
the first run found RC56. In every other run all twenty commands exited
zero with no finding. Against checkpoint 180 the last run stands so:

- the eighteen reports of slices 1 to 4 are byte-identical, in each run;
- the two of slice 5 differ since the third checkpoint, as the change to
  its generator says, and in nothing since. The 10,000 programs are
  accepted, with 1,955,442 runs where they had 1,953,966, 2,930 of which
  come to rest and end `deadlocked`, and no listed construct is left
  unreached; the search asks 3,319,826 queries where it asked 3,242,650
  and builds 289,710,219 nodes of diagrams where it built 292,185,774.
  The mutant campaign has 20,065 mutants where it had 19,122: 3,588 are
  rejected where 3,246 were, 2,264 of them with a stuck run where 2,245
  were, and none with a stuck run is accepted. The two kinds aimed at a
  promise made 85 of them, all rejected, 13 with a stuck run. Two
  constructs that the forty programs of the mutant campaign reached are
  not reached since the third checkpoint (a captured `run` and a vector
  of `f64`), since two of its seeds write promises now;
- no generated program holds `await first`.

[Campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/49979162060),
[those of the third checkpoint](https://github.com/apology-is-policy/villanelle/actions/runs/49792903560),
[its first run](https://github.com/apology-is-policy/villanelle/actions/runs/49784024968).

Known gaps, found while writing the batch and not closed by it:

- the port is not begun, and no generated task shares a cell;
- the generator writes no `await first` (above);
- the checker proves nothing of [E-Rest], and its rules for `await
  first` refuse some programs whose runs end: four controls of the
  clause file of section 16.233 state what only a run knows, and an
  operand complete as the form is entered is not known to win ([TK9],
  section 16.235);
- the names of the forms of the promise and of `deadlocked` are the
  specification's and are not confirmed by the author;
- no hosted campaign compiles the programs of slice 5;
- the gaps of checkpoints 160, 170 and 180 stand as their paragraphs
  have them, but for the promise, which is compiled and generated since
  the first three checkpoints of this batch, and `await first`, which is
  specified and built in every part but the generator.

Checkpoint 200 (17 December) extends the slice 5 campaigns and starts
the [queue port](../../v2/applications/beanstalkd/README.md). The first
checkpoint takes up the previous agent's draft. It generates `await
first` and closes RO27. An operation of the host that completes with
`cancelled` selects the form's own cancellation arm. A member that
returns `cancelled` still selects its `next` arm. The second checkpoint
adds three mutation kinds (oracle sections 16.239 and 16.240).
The third checks a cell surviving a fault. Its last completed write
stands, as the author chose (section 16.241). The fourth lends one
cell to generated tasks (section 16.242).

The [fourth checkpoint's campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/50091186790)
had no finding. The eighteen reports for slices 1 to 4 were identical
to the [second checkpoint's](https://github.com/apology-is-policy/villanelle/actions/runs/50080888872)
and to checkpoint 190's. In slice 5 the first forty programs have
20,744 mutants as before. The only change in the report is the
addition of `spawn-borrowed-cell` to the list of constructs not reached.
The four focused seeds of section 16.242 exercise that case.

Of 10,000 programs all were accepted. The 481 changed seeds account
for the increase from 1,981,026 runs to 1,999,230, including 5,206
that end at rest where there were 5,077. To repeat the count, for
seeds 1 through 10,000 compare `fuzz::program_in(seed, 5).print()`
before and after the fourth checkpoint. For the seeds whose text differs,
sum `runs` and `deadlocked` from
`fuzz::campaign_without_checker(seed, 1, &options)` with slice 5 and
other options at their defaults. The two sums were 152,496 and 270
before, 170,700 and 399 after. The run counts used the first
checkpoint for the earlier generator. The next two checkpoints did
not change the programs or how they run.

The fifth through ninth checkpoints read the wire protocol in Rails
(oracle sections 16.243 to 16.247). The tenth checks the lifetime of
the loans a caller receives (section 16.248). The author confirmed
the names in core section 11. There are still gaps.

- No server runs yet. Jobs, tubes, the log, host operations and
  connections remain, as do the upstream tests and measurements.
  The [queue port](../../v2/applications/beanstalkd/README.md) records
  differences in malformed commands and recovery.
- No hosted campaign compiles slice 5. Native runs on selected seeds
  are narrower evidence. The generator's promise payloads are integers.
- The checker still proves nothing of [E-Rest]. The refusals of
  [TK9] described under checkpoint 190 remain. The earlier gaps stand
  except where a later entry records the change and its test.

**Live job storage** (17 December 2026). The author chose reusable
slots with a map from ID to slot. The [comparison of three layouts](../../experiments/collections_review/job_directory/README.md)
uses records with four owned bytes and immediate replacement in the
vacated slot. The 12 scripts in `directory.rails` and the checksums
on every timing run cover this experiment. The study measures no
free list, scheduling, persistence or server throughput.

**Allocation accounting** (found 17 December 2026). The job
directory driver copied a counter from the queue study that
looked up the old pointer after a successful `realloc`. Its
lifetime has ended even when the new address is the same. The
ordered map, partition, sequence storage, stable ordering and
coroutine drivers used that counter too. Only the counted builds redirect
allocation calls. The timing builds call the allocator directly.

The correction looks up the slot before resizing. On success
it removes the old size by index without reading the expired
pointer, then records the new allocation. On failure it leaves
the live block in place. From the repository root run
`python3 -B experiments/check_realloc.py`. The probe erases
the old key on success and checks growth, shrinkage, failed
growth, live and peak bytes and release. The original job
directory driver aborted on the first successful growth.
All eleven corrected counters passed the probe. (Two drivers were added
later; the probe lists thirteen on 21 December.)

To compare allocation counts, run the study's `measure.py` with
the release `vn2` from `ea46414f`, an empty output directory and
`--trials 2`. Compare the three Villanelle allocation columns
of `summary.csv` by case. Only the counted calls were repeated
for this check. Calls, peak bytes and requested bytes were unchanged
in all 24 job directory cases and all 18 job queue cases (the
`apple-m2-library` set). The partition, sequence storage and
stable ordering studies reproduced all 21, 16 and 18 rows. The
five coroutine specimens reproduced their 20 rows. All 32 cases
of the integer map driver gave their expected results. No historical
comparison was made for that driver.

The string map study now has 40 cases. Its original 16 rows
at `246be266` predate the change of representation. Four differ
today, for both Rust baselines at 4,096 keys. Insertion gives
4,290 requests, 338,734 peak bytes and 342,750 requested bytes
instead of 4,107, 270,336 and 401,280. Draining gives 27, 0
and 918 instead of three zeros. With the same current compiler
the original and corrected drivers gave identical counts in
all 40 cases. The old table remains a historical measurement.

The in-memory directory follows the study (oracle section 16.249).
`jobs_own_their_data_and_reusing_a_slot_invalidates_the_old_ticket`
in `v2/tests/beanstalkd_jobs.rs` checks the ID and slot together.
It supplies creation times and tube numbers directly. The same suite
checks the port's two heap orders and removal by ticket with a shared
position vector (oracle section 16.250). The single tube operations
check the directory on placement and promotion. The test
`delayed_jobs_become_ready_at_the_deadline_and_only_ready_jobs_are_urgent`
supplies each clock reading (oracle section 16.251).
`queued_jobs_leave_the_heap_before_their_slots_can_be_reused` covers
insertion and deletion across two tubes with a common pool (oracle
section 16.252). Callers supply the tube.
`reservations_follow_the_ticket_and_only_the_owner_can_touch_them`
checks reservation and touch on individual jobs (oracle section
16.253). `a_reservation_expires_after_its_deadline_or_ends_on_disconnect`
checks timeout and disconnect for one supplied ticket (oracle section
16.254). `only_the_owner_can_release_or_delete_a_reserved_job` covers
release and deletion (oracle section 16.255).
`a_delayed_kick_can_choose_a_ticket_or_the_earliest_deadline` covers
individual kicks from the delayed queue (oracle section 16.256).

The eighteen tests that `v2/tests/beanstalkd_jobs.rs` had then exercise 201
cases. (The file has 97 on 21 December.)
`two_puts_leave_owned_jobs_when_the_reader_drops_its_input`
joins the reader to the pool in a test client (oracle section 16.257).
It handles only two puts and a local reservation.
`a_pause_delays_waiters_but_still_allows_an_explicit_reservation`
checks one tube with a supplied clock (oracle section 16.259).
The first gate stopped at the two overflow cases in that fixture.
The script parser accepts `done overflow` as an end with no values.
The client harness compares the entire printed end, which includes
the empty payload. The cases now spell `done overflow {}` as in
the existing deadline fixture. Both still require overflow and the
harness still checks every character.
Choosing among tubes, tracking a client's reservations, waiting
clients and the log remain open. For the serving loop and the first
upstream tests see sections 16.295 to 16.301 of the oracle.

The [burial order study](../../experiments/collections_review/buried_queue/README.md)
compares two forms of links with a ring in isolation. Its
`probe.py` checks 126 scripts and eight deliberate changes.
The author chose two links per directory slot on 17 December 2026.
The study covers neither the surrounding job records nor clients.
`buried_jobs_rejoin_at_the_back_and_a_stale_ticket_cannot_unlink_a_replacement`
checks the list against a real directory with a supplied link
vector (oracle section 16.260). The pool owns the links and each
tube owns a list. `the_pool_unlinks_a_buried_job_before_releasing_its_slot`
checks deletion and reservation by ticket after inserting jobs
directly into the list (oracle section 16.261).
`the_owner_can_bury_a_job_and_bury_it_again_after_an_explicit_claim`
checks owner, priority and reentry into the list (oracle section
16.262). `kick_by_ticket_can_pass_the_oldest_buried_job` covers
individual kicks from the burial list and both queues by ticket
(oracle section 16.263).
`a_batch_of_kicks_keeps_its_original_source_between_reservations`
checks precedence and the bound of a batch with a test client
that reserves each job immediately (oracle section 16.264).
`a_peek_owns_the_bytes_even_after_deletion_and_reuse` checks the
four peek operations through the in-memory pool (oracle section
16.265).
`pipelined_commands_select_a_job_by_the_queue_named_in_the_peek` runs
a subset of commands from one buffer up to a peek or refusal. This
tests a single tube with a fixed clock (oracle section 16.266).
`the_safety_margin_wins_even_when_a_late_tick_crosses_both_limits`
checks the timer for one waiting client (oracle section 16.267).
The caller still supplies the earliest deadline and readiness.

The [deadline study](../../experiments/collections_review/reservations/README.md)
compares the upstream cache, a cache that survives a touch of
another job and an indexed heap. Two runs of 54 cases gave the
same winners. Repeated touches of the earliest job favored the
heap. The selective cache took less time on random touches at
depths 8, 64 and 1,024. The study measures a fixed set of held
jobs, without sockets or storage (oracle section 16.268).

`status_replies_preserve_counts_ids_and_the_line_ending` in
`v2/tests/beanstalkd_wire.rs` checks the single-line replies and
the names in `USING` (oracle section 16.269). It does not send them.

`the_size_of_a_reply_counts_body_bytes_without_the_last_delimiter`
in the same file checks the headers and bodies separately before
the sender adds the last delimiter (oracle section 16.270).

`a_short_write_leaves_exactly_the_unsent_parts_of_the_reply`
checks progress across all three parts of a reply (oracle section
16.271). It supplies byte counts directly.

`the_sender_retries_only_the_unsent_bytes_and_closes_once` in
`v2/tests/beanstalkd_transport.rs` checks the trace against scripted
write counts and cancellation. The first turn-two script expected
a write before close. The run closed before the first write.
The corrected grid checks turns one through six (oracle section
16.272). These are host replies in a test. No socket is involved.

The first draft of the comparison at both widths replayed the
answers without the schedule. All six cancellation cases then
asked for a write after the last scheduled write. The comparison
now supplies turns, waiting choices and the cancellation turn to
the oracle. It checks the ends and traces across widths as well
as against native execution. The original expectations stand.

`a_refill_preserves_the_unread_suffix_and_obeys_the_limit` checks the
read budget and the bytes still pending in a connection. Comparing
only the suffix missed a change that kept consumed bytes. The test
also checks the vector length and the start offset (oracle section
16.273).

`recovery_skips_an_entire_line_or_body_and_leaves_the_next_command`
checks recovery on a scripted connection, including a count past
the 32-bit limit (oracle section 16.274).

`the_reader_lends_one_request_or_consumes_one_rejected_frame`
covers the 25 command outcomes of `frames.read` with scripted reads.
It checks both the fields and the remaining bytes (oracle section
16.275). A real socket and command execution are separate steps.
One close failure in the draft used the script shorthand
`done failed`. The comparison checks the full printed result,
`done failed {}`. The case now spells out that empty payload,
as in the earlier pause fixture. It still requires a failed close.

`pipelined_puts_and_peeks_send_every_byte_before_the_next_reply`
joins the reader, pool and writer on one scripted connection (oracle
section 16.276). The test client handles put, four peeks, quit and
protocol errors. An unsupported valid command stops it. Multiple
clients, real socket traffic and the upstream comparison remain open.

`the_connection_closes_once_on_return_unwind_or_refusal` checks the
queue host's resource entry points on local stream sockets (oracle
section 16.277). The fixture calls the release entry directly. It
does not exercise the compiler's fault path.

`withdrawing_a_read_leaves_the_next_byte_for_a_later_request` checks
the queue host's read callbacks, including a withdrawal after bytes
arrive. The host reports a lost readiness indication as a failed
read (oracle section 16.278).

`the_socket_writes_a_prefix_of_the_three_views_only_on_completion`
checks short writes and a closed peer. The zero-byte case sets an
unrelated value of `errno` because the previous disconnect could mask
an omitted zero check (oracle section 16.279).

`the_host_selects_a_ready_socket_without_using_the_other_stream`
checks selection among already ready descriptors (oracle section
16.280). This host gives precedence to the first ready entry.
It makes no fairness guarantee across clients.

`the_compiled_client_exchanges_binary_jobs_and_errors_with_a_real_peer`
links the test client of section 16.276 to the C host and exchanges
bytes over a local socket pair (oracle section 16.281). There is no
listener in this test. The clock, tube and command limits still apply.

`the_listener_binds_only_loopback_and_releases_a_failed_setup` checks
TCP connections on 127.0.0.1. The first flag query, immediate accept
and subsequent rebind each failed during development (oracle section
16.282). The test now waits for an incoming peer and checks a real
accept. The listener uses the upstream reuse option. The scripted
test also checks the port received by the caller.

`the_listener_keeps_a_ready_peer_when_a_wait_is_withdrawn` checks
an accept from a compiled task. A withdrawn or cancelled wait leaves
the waiting peer available. A successful accept transfers the new
connection. Scripts check reentry and cancellation at three turns
(oracle section 16.283).

`the_shared_queue_retains_a_reply_while_another_task_reuses_the_slot`
checks puts, peeks, removal of an unreserved job and single promotions
through one cell (oracle section 16.284). No cell opening crosses a wait.

`client.talk` now uses the shared tube. The tests of sections 16.276
and 16.281 include three exchanges with deletion (oracle section
16.285). The caller still supplies a fixed clock reading for the
connection. Only unreserved jobs can be deleted through this control.

`the_producer_can_finish_while_a_peer_is_idle_or_has_not_connected`
checks independent service on two TCP connections sharing a tube
(oracle section 16.286). The fixture admits at most two connections.
The command set, four-byte job limit and fixed clock remain those
of the test client. A general server, reservations across connections,
multiple tubes, persistence and the upstream comparison remain open.

`the_clock_keeps_the_epoch_and_rejects_an_unrepresentable_time`
checks the host conversion, including a real sample (oracle section
16.287). With second zero, a missing check for a negative fraction
went undetected. A second case supplies one second and minus one
microsecond. `the_live_clock_observes_each_sample_and_the_fixed_clock_skips_the_host`
checks the two sources. Recovery of a stored timestamp remains open.

`the_shared_queue_kicks_a_single_id_or_a_bounded_batch_from_one_source`
checks kicks through the cell, with ready, delayed, buried and held
jobs in one tube (oracle section 16.288). No worker is waiting for a job.

The two tests of section 16.285 now cover kicks on a connection
(oracle section 16.289). The client can kick delayed jobs. A
buried job still needs a test setup outside the connection.

`connections.rails` now tests a tick with multiple promotions and
a pause (oracle section 16.290). The test supplies the reading. No
task waits for the returned deadline yet.

The client in section 16.291 reads a clock at complete commands
that depend on time. The socket test adds two exchanges with real
samples. The exact deadline cases use a scripted clock. A tube
cannot yet wake an idle service on its own.

`an_accept_retry_keeps_the_deadline_and_a_timer_cannot_report_early`
checks a listener and a timer with scripted replies (oracle section
16.292). This is a test of the Rails control. The timer still needs
the native host.

`the_queue_timer_rechecks_the_clock_and_withdraws_without_completing`
checks native selection with a controlled clock (oracle section
16.293). With both allocations refused, the first run failed
`vn2_pick_waiting(nil, 2) == 1`. The host selected a socket ahead
of the timer that had already failed. The fallback now looks for
a failed registration before choosing the first request. The test
keeps both refusals together and also covers each separately.
This does not measure elapsed time on a real poll.

`the_idle_listener_runs_due_jobs_and_retains_the_accept_loop` checks
an idle admission. `the_listener_waits_for_a_real_deadline_and_leaves_a_peer_in_the_backlog`
checks poll, timeout, cancellation and three loopback accepts (oracle
section 16.294). No active member can insert an earlier deadline in
this control.

`the_listener_reaps_workers_while_accepting_and_drains_them_on_exit`
exercises a continuous or finite service with scripted peers (oracle
section 16.295). The first cancellation probe assumed every scripted
accept would run before close. On turn five the close came first.
The test supplies only events that complete. With active members,
deadlines still depend on commands. A waiting worker and an
autonomous expiry of reservations remain open.

`the_service_collects_completed_clients_and_closes_all_peers_on_admission_failure`
runs the one-tube service loop with TCP peers (oracle section 16.296).
The test host supplies the listener and counts descriptor closes.
It admits at most four clients in a run. This is still a fixture.
The standalone server and upstream tests follow below.

`the_queue_server_reports_its_bound_port_and_always_closes_the_listener`
tests the Rails entry against a scripted host (oracle section
16.297). The executable and process shutdown are separate steps.

The socket host can cancel an operation that is ready to complete
(oracle 16.298). The first test build used a 64-bit write count
at both widths and failed with incompatible pointer types at 32.
Using the header's slice length type fixes the fixture. The next test covers shutdown
during a poll.

The socket host now polls the signal pipe with the pending
operations (oracle 16.299). The first attempt to repeat the
fixture ran the final deliberate break, which sets the hour
timeout to zero. It failed the delay check again. After rebuilding
the restored source, all fifty repetitions succeeded. The fixture
checks readiness without a blocking system call. The process test below also
exercises the idle server.

The port can now run as a separate process (oracle 16.300).
The process test covers idle shutdown and a client with an
unfinished request. The first auxiliary build passed C include
flags to a separate IR compilation and Clang rejected the unused
arguments. The repeat used those flags only for C.

On 18 December 2026 both servers passed the 22 selected functions
of upstream `testserv.c` (oracle 16.301). The first build failed
on Clang's constant folding of a variable length array in the
original tests. GCC's default deployment target failed at assembly.
With an explicit target, building every unit with GCC failed on
a string truncation warning in the original `tube.c`. The measured
run uses GCC for the test translation unit and Clang elsewhere,
with upstream's warnings as errors throughout. A changed insertion
reply failed eleven cases. Only malformed requests exercise
`touch`, `bury` and `release` here. A full reference run, including
the job log, is still open.

The same three-client test passed on both servers (oracle
16.302), with one peer partway through a verb. A separate probe
with a complete header found a difference on 18 December 2026.
For `put 0 0 1 1\r\nx!!put 1 0 1 1\r\ny\r\nquit\r\n`, both reply
`EXPECTED_CRLF` first. The original then says `INSERTED 2` and
the port says `INSERTED 1`. The original assigns the ID on
accepting the header, before the body is available (`prot.c`,
`make_job`). The port waits until the whole request succeeds.
This can also change the order of IDs across producers. The fix
and its tests are recorded below at 16.306.

The directory can now issue an ID at a header, finish its body
or discard the pending slot (oracle 16.303). The pending state
is another alternative of an existing directory row. It needs no
second collection. The test rejects a repeated completion, a late
discard, a stale ID on a reused slot and a corrupt free list. The connection at this
checkpoint still assigned the ID late.

The shared queue separates header acceptance from enqueue
(oracle 16.304). The first intake fixture gave only one pattern
for the two fields of a successful peek. It was rejected with
[U8]. Binding both fields fixes the fixture. The wire reader at this
checkpoint still combined the two events.

The incremental frame reader now separates header and body
(oracle 16.305). The first test used the reserved word `outcome`
for a variant [G4b]. The first service run compared only 125 of
126 cases. At cancellation turn 22 the host was asked to close
instead of write. Awaiting a body already in the window had
added a scheduling point. The synchronous buffered check keeps
the write on that turn. A count binder first conflicted with an
existing binder [W4]. With distinct names all earlier traces
stand, including the same turn 22 cancellation. Issuing a ticket
at the header follows below.

The difference in ID assignment found at 16.302 is closed on
18 December 2026 by
`the_client_spends_one_id_per_valid_header_and_returns_abandoned_slots`,
`the_two_connection_tasks_share_jobs_across_pending_reads_and_writes`
and the three-client exchange in `beanstalkd_server` (oracle
16.306). The original two-command probe now gives
`EXPECTED_CRLF` and `INSERTED 2` on both servers. The earlier
executable failed the new three-client exchange. The port still
lacks reservations across connections, multiple named tubes in
the service, persistence and a full comparison with upstream.

The [tube name comparison](../../experiments/collections_review/tube_names/README.md)
of 18 December (oracle 16.307) covers name lookup and index construction.
The choice is recorded in section 16.424. Updates during client
traffic, tube lifetime and multi-tube command handling remain open.

The list writer (18 December, oracle 16.308) has 22 cases in
`beanstalkd_wire`. It accepts a sequence supplied by the caller. Choosing
the names of live tubes and a connection's watch list remains separate.

The single-tube server implements the three list commands (18 December,
oracle 16.309). The test in `beanstalkd_transport` varies the name in
the shared cell. No connection has an independent selection yet.

The one-tube path handles `ignore` and repeated `use` and `watch`
(18 December, oracle 16.310). The connection still stops on a valid
`use` or `watch` that would introduce another tube.

The single-tube client handles `pause-tube` (18 December, oracle
16.311). The clock, reply and final timer are held by
`the_three_tube_queries_preserve_bytes_and_wait_for_the_whole_reply`.
The server still has no waiting reservation clients to wake.

Reading job metadata without the body (18 December, oracle 16.312)
uses the current lease, heap or list. The lookup is by ID within the
supplied tube. Time conversion, printing and the command remain open.

The clock calculation for job reports (18 December, oracle 16.313)
covers signed differences beyond the range of an `i64` in nanoseconds.
It leaves time sampling and output to the client and writer.

The job document writer (18 December, oracle 16.314) has 44 cases in
`beanstalkd_jobs`. The current queue holds no files. The file number
must come from the job when the persistent log is implemented.

The single-tube server implements `stats-job` for live jobs (18 December,
oracle 16.315). The port gives `NOT_FOUND` for an upload still in progress.
Upstream [indexes a header](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/job.c#L113-L138)
before receiving the body. The
[protocol](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/doc/protocol.txt#L440-L465)
gives four live states and no report for an incoming body. The test
`seeded` in `reports.rails` holds the port's visibility rule.
Equivalence during an unfinished upload is open.

The [26 original cases](../../v2/applications/beanstalkd/README.md#running-upstream-tests)
and the separate three-client exchange passed on both servers on
18 December (oracle 16.316). The earlier port failed the four new cases
and the longer exchange. Multiple live tubes, reservations on a
connection, server and tube statistics, the log and the full comparison
remain open. Neither a phase exit nor an application performance result
follows from these cases.

The tube counts puts and deletes on success (18 December, oracle
16.317). The test `charge_completed_puts_and_successful_deletions_to_their_own_tube`
covers deletion by a reservation owner in the pool. The connection
does not yet accept reservations. The tube report remains ahead.

A report can count a tube's live jobs between operations (18 December,
oracle 16.318). The test `the_jobs_in_one_tube_partition_into_queues_and_reservations`
covers two tubes in one pool. This is a read of the pool. The
connection still lacks the command.

The socket can now be admitted to the default tube (18 December,
oracle 16.319). `a_connection_counts_once_and_releases_the_socket_on_every_exit`
exercises this separately from the service. There are no waiting
clients in the live server yet.

The live service registers an accepted peer before starting its
worker (18 December, oracle 16.320). The test
`the_listener_reaps_workers_while_accepting_and_drains_them_on_exit`
observes both counts after cancellation, refusal and ordinary close.
The connection still needs a way to ask for its tube's statistics.

The tube snapshot uses the time of the queue tick (18 December,
oracle 16.321). The waiting counts supplied by the test are fixture
data. The connection does not yet wait for a reservation.

The tube statistics writer has a byte comparison in
`the_tube_document_keeps_the_order_and_length_of_all_fields`
(18 December, oracle 16.322). It takes a snapshot from its caller.
The request and reply still need to be joined.

The single-tube client accepts `stats-tube` (18 December, oracle
16.323). In the first trace for a rejected trailer the script
answered a write when the client read the clock. Section 16.306
dates a job at its valid header even if the body fails. The script
now supplies that reading. The expected error and the report of
zero jobs are unchanged. `a_tube_query_reads_one_snapshot_and_sends_the_whole_document`
holds this case. Concurrent observations remain to be tested.

Concurrent tube queries have eight cases in the service fixture
(18 December, oracle 16.324). The first script for a split put
expected all 230 bytes of input space at the refill. Its 14-byte
header is still in the window until the body arrives (section
16.306). The corrected call has room for 216. The bytes returned
on the connection and the job counts are unchanged.

The original delay test ran against both servers (18 December,
oracle 16.325). The comparison now has 27 cases. The original
`stats_tube` test starts with `use tubea` and still needs support
for several live tubes. Server statistics and the wider comparison
remain open.

The extended three-client TCP exchange passed against both servers
on 18 December (oracle 16.326). It checks the entire tube document,
including the current use and watch counts after disconnection. It
does not exercise more than one live tube, an outstanding reservation,
server-wide statistics or recovery from the log. The full application
comparison remains open.

The original accepts the server counter probe in
`tests/activity.rs` (18 December, oracle 16.327). The port closes
on the first `stats` and reports one error for the two connections.
The test records a target. Server-wide reports are open.

Section 16.328 adds independent connection and role counts. The
71 activity cases include a peer with both roles, refused arrivals
and inconsistent departures. The server still lacks these counts.

In section 16.329 the session counts the socket and the default
tube together. The first visitors fixture exhausted the 2,000,000
steps in `seed` (J6). Each mutually exclusive setup now returns
after its assignment. The checker validated 6,976 certificates with
the same limit. The client does not yet set a role from a request.

Section 16.330 sets the producer role after a valid in-limit header.
The 20 client scripts check both sides of the close and the host
trace. Workers and the server's command totals are still absent.

Section 16.331 gives 46 comparisons for the 22 command totals.
The frame reader does not yet update them.

Section 16.332 distinguishes a put size with trailing bytes.
The first version bound `_` three times on the same path (O1).
Separate names for the three fields fixed the error. The readers
still answer a malformed oversized header before draining the body.
Upstream also counts a pause with a well-formed duration and a
name that fails the leading hyphen or length rule.

Section 16.333 fixes both readers' error priority on an oversized
put with a suffix. The buffered and async tests failed 26 and 18
times before the change. The async test generator first wrote a CR
into a script (Y1). Writing the final fragment as bytes fixed the
fixture. The case now catches reading commands from a rejected body.

Section 16.334 covers a pause with an invalid first byte or
length and a valid duration. The 35 new and 520 existing cases
agreed. This does not change the stricter verb and separator rules
of the port. The reader still needs to update the server counts.

Section 16.335 updates the server's command totals at the header.
All 24 update sites have a failing substitution. A recognized
command can still be unsupported. In particular these counts do
not mean that a worker can reserve a job over the network.

Section 16.336 keeps the number of expirations after a job leaves
the directory. All 24 timeout cases agreed in the two interpreters.
The current port has the counters for a server report. Preparing
the snapshot, reading the host data and sending the reply remain
open.

Section 16.337 reads the server counters in one cell opening.
Its 34 cases cover a pending upload and a report that survives
changes to the queue. Host data and the server reply remain open.

Section 16.338 covers the conversion of elapsed time and both
CPU time fields. The 192 cases exercise the arithmetic separately
from the operating system.

Section 16.339 covers the encoding of the instance ID and host
fields. A first mutation script stopped after 15 changes when it
looked for redundant parentheses. The corrected script exercised
all 20 changes. The 194 cases use fixture data.

Section 16.340 declares the process read and checks a sample
against 14 scripted host replies. The first fixture used a
qualified struct pattern, which the reader rejected (G8). The
fixture now observes all ten fields through the returned value.
The native implementation remains open.

Section 16.341 tests the native process adapter with controlled
and real observations. Its first build lacked the declaration of
`getentropy`. Including the system random header fixed the build.
The standalone server has yet to initialize or call the adapter.

Section 16.342 fixes the order of the 22 command lines in 28 cases.
The initial fixture had a continuation without a rail (Y3), then
a separate brace line (G8). Formatting the constructor from a
single line gave a readable and accepted continuation. The server
document still needs the other fields.

Section 16.343 gives 11 comparisons for the server document.
The fixture takes the version from the V2 package. These cases
exercise the writer with supplied values. A client cannot request
the document yet.

Section 16.344 connects the server document to the loopback
executable. The 15 scripts include partial writes and failed host
samples. Both servers now pass the two-client activity trial from
section 16.327. It checks selected counts in a single tube.
Reservation commands and the job log remain open.

Section 16.345 runs the activity comparison in the process test.
The child PID, the 51 keys in order and the fixed identity fields
are checked alongside the counts. Live values are not copied
into the test. The standalone client can check the format and
stability of the PID but cannot identify its server process.

Section 16.346 brings the nine rejection cases of sections
16.332 to 16.334 into the two-client test. The 22 pairs of reports,
three-client trial and 27 upstream tests passed on each executable.
The observer checks the response after an oversized body in the
same write. These trials still use one tube and no waiting workers.

Section 16.347 records a missing signal handler. SIGUSR1 stops
the current server. Upstream refuses even an upload already in
progress once the valid body ends. A bad trailer takes precedence.
The comparison uses the real upstream executable since its test
harness starts an in-process server with different signal handlers.

Section 16.348 checks the two answers to the process read and
the number of times it runs. The native handler and the points
where the queue reads the flag remain open.

Section 16.349 checks the drain adapter with the shutdown handlers.
The first test build redefined the system macro `sigemptyset`.
The fixture now removes that definition locally after saving the
real operation in a helper. The standalone server still needs to
install this adapter.

Section 16.350 checks both drain states in the full document.
Trying to interpolate the flag gave C1, `interpolation reads an
integer or a string, found bool`. The writer now selects text.
The current caller still supplies false until it can read the
native flag.

Section 16.351 reads the drain flag when serving a report. A
normal process starts with this flag clear. The server does not
install the new handler until it can also refuse complete puts.

Section 16.352 checks the refusal and the return of a slot.
The first edit of the earlier traces added the process read only
before an insertion reply. Four scripts failed at `queue_close`.
Three reach publication and then overflow the due time. One is
cancelled after publication. Adding the missing read at those four
calls left all 267 expected outcomes intact. A real SIGUSR1 still
needs to be connected in the executable.

Section 16.353 closes the missing SIGUSR1 handler of section
16.347 on 18 December. The exchange in
`the_queue_process_checks_options_and_stops_with_an_unfinished_request`
waits for the initial two producers, the mode change and the
three closes. Faults during installation and restoration at the
process entry point still need direct tests.

Section 16.354 exercises the process entry paths left open in
16.353. A failed drain installation still restores the stop
handlers. Failure to restore the drain handler does not suppress
an attempt to restore the stop handlers or its diagnostic.

Section 16.355 adds `put_in_drain` to the selection at upstream
revision `25085c5f`. It brings the count to 28 original cases on
each server. Only this case needs an extra setup connection to
the port. The trial of section 16.353 exercises a different point,
a signal after a job is already arriving.

Section 16.356 adds ten service cases with a draining process,
including cancellation before and after the refusal. A visible
job behind the expected refusal now fails this test as well
as the client test of section 16.352. The 28 upstream tests,
the signal trial and these scripts do not cover waiters or the log.

Section 16.357 records the native layout of version 7 of the
job log. The check is against the pinned upstream declaration.
The present server is still in memory. Encoding, recovery, log
rotation and synchronization remain open.

Section 16.358 checks both directions of the two unsigned log
fields. It uses independent expected bytes in each direction.
Signed times and framing remain open.

Section 16.359 covers signed time fields, including the minimum
that cannot itself be negated. These tests are for the representation
of a field. Which negative values a job permits is a separate
question for recovery.

Section 16.360 checks the fixed part of a log entry against
offsets from 16.357. A size of two covers an empty payload.
The field writer does not yet write the tube name or job body.

Section 16.361 checks the fixed fields independently of the
writer. The reader accepts arbitrary padding. A zero ID ends the
records even if the remaining fields would fail validation. An
incomplete prefix is distinct from this marker.

Section 16.362 recognizes version 7 and returns the number of
any other version to the caller. Recognizing the number 5 does
not supply a reader for version 5. A short update has no tube
name and will need an earlier job during recovery.

Section 16.363 checks update bytes and the two outputs of the
full header writer. Nothing here writes a file or confirms that
a write survived a restart.

Section 16.364 checks reading one log entry. The first contract
of the fixed-field helper gave only an upper bound on the next
offset. The checker refused the progress condition on an update
(P4, count zero). The helper now also establishes that a successful
read consumed at least the 80 fixed bytes.

Section 16.365 joins both sides of the log codec in a C driver.
The first oversized input also ended in a partial record. Accepting
4,097 bytes still failed on that partial record, so the test missed
the change. An extra zero after a whole end marker now isolates the
size check. The server still has no file host or recovery path.

Section 16.366 checks the compiled version 7 codec on a file written
by upstream. Upstream performs both restarts. Replay in Rails, writing
from the running port, rotation and durability remain open.

Section 16.367 measures upstream before replay in Rails. An order
based on the last burial would return job 2 first after restart.
The pinned server returns job 1 and reports two burials for each
of the two jobs. The test also distinguishes stored updates from
changes made only in memory.

Section 16.368 converts durations for the port. The codec can
represent durations that include a fraction of a second.
The job directory uses whole seconds. Replay refuses to round
fractional seconds or truncate an oversized value.

Section 16.369 reuses the ordinary slot allocator at startup. The
ID comes from a full record. A directory with producers receiving
bodies is outside this startup operation. A later full record for
a still live ID will need to update the existing job.

Section 16.370 restores fields and selects a destination without
enqueuing the job. A recorded reservation loses its owner at
restart. A delayed job must still be checked against the clock
when the complete log has been read.

Section 16.371 retains the original position of each job across
a repeated full record and checks that its stored length agrees
with the first one. This is the one-tube path. No other tube is
folded into it.

Section 16.372 handles single short records. Skipping an update
without an earlier full job leaves the next ID unchanged. Removing
a live job cannot make its ID available to the next producer.

Section 16.373 records an upstream discrepancy between put and
replay at the job size limit. Both missing payloads were present
in the log and recoverable at a larger limit. The Rails reader
keeps both at the original limit. This deliberate difference
preserves the advertised payload size. It also rejects a full
record for a different tube in the current one-tube path.

Section 16.374 places one job. Treating a missing ticket at list
insertion as a success survived the first 24 comparisons. Changing
only the tube or the list number stopped earlier. The extra case
sets both numbers to the same wrong value, so the list must reject
the job's tube.

The first run for 16.375 failed five of 13 scripts. For instance
`install(16, 0, 0)` gave `done broken {}` instead of a head of
14 and four live jobs. Counting only this process's puts and
deletes made a tube with recovered jobs appear inconsistent.
The tube now keeps a separate initial count. The comparison
also covers a deletion before the first new put.

Sections 16.367 to 16.376 cover replay in memory for version 7,
including a second segment without the first. The comparison
reads actual files through a test host, then passes their bytes
to Rails. The executable still has no log directory, writer or
recovery at startup. File numbers on the wire, version 5, rotation,
compaction, durability and production timings remain open.

Section 16.377 measures version 5 upstream. The first comparison
missed a change at byte 172, the high byte of a deadline. Checking
the lower bound let an arbitrarily distant deadline through. The
test now checks both bounds. This is a separate default-tube
experiment. The original multi-tube upstream test is still open.

Section 16.378 checks the four fields' common time conversion
against a wider unsigned product. An unrepresentable result stops
the reader before multiplication. The measured files say nothing
about how upstream would treat overflow.

Section 16.379 shares the fixed fields with version 7. The
older layout ends after the state. The padding bytes in the
middle of a record can still hold arbitrary values.

The initial native comparison for 16.380 overlapped deliberate
changes in the same file. It saw `done invalid {}` for the
zero-length update and for a one-byte name. After restoration
the same two tests passed without changing expectations. The
eight-byte length applies to logs from the measured 64-bit ABI,
including when they are read with 32-bit V2 indices.

Section 16.381 checks a single version 5 frame and retains the
version 7 comparisons. Segment selection still needs the file
header to select the same layout for every record in a file.

On 18 December 2026 section 16.382 supersedes the version 5
refusal in 16.373. The old expectation of `unsupported {5}`
described a version 7-only reader. Version 5 is readable in
upstream (16.377) and now has its own decoder. A four-byte
header alone consumes four bytes with no jobs. The unknown
version comparison now includes 6 instead, and the new test
checks 5 alone and with complete and incomplete records.
A file header still fixes the layout until the end of that file.

The initial pair at 41,000 in 16.383 omitted the eleventh
numeric field in the expected result. The fixture returns a
burial count of zero when the buried list is empty. Adding
the missing zero retained all other comparisons. The pairs
are constructed inputs, including the reverse version order.

Section 16.384 compares version 5 and 7 files from consecutive
writers against upstream recovery and both widths in Rails.
The fixtures still supply bytes in order. The server itself
does not yet open, lock, discover or write log files.

Section 16.385 measures the upstream job file field. The number
identifies the most recent full record. A short update can be
in a later file. The file holding the full record is independent
of both the current writer and the oldest file still present.

In 16.386 the caller supplies the file number for each segment.
A new job starts with zero. The test covers the short update and
migration measured in 16.385. Reporting that number on the wire,
opening the directory and actually migrating jobs remain open.
The version 5 comparison applies to the measured ABI only.

Section 16.387 prints a file number from the recovered job
through a fixture that calls the job report writer. The running
in-memory server continues to report zero.

The original `cttest_binlog_v5` failed against upstream on
18 December 2026 (16.388). Its substring assertion requires
`tube: test` after restart. The server at `25085c5f` writes
`tube: "test"`. The first launch had also missed the original
100 ms connection window with `Connection refused` and no
writer marker. Three measured trials with the marker each
gave `1 failures; 0 errors.` The driver preserves both the
assertion and the timeout. No upstream pass is credited.

Section 16.389 compares the complete replies with the current
server after recovery. The original upstream test still fails
as in 16.388. The new test gives Rails a single tube name and
a single file. It does not exercise tube switching or a socket
in the port.

Section 16.390 samples the five log fields with the rest of the
queue. The tests supply measured states directly. The server
still needs to populate them from real log operations.

Section 16.391 prints the five file fields from a saved sample.
The 42 cases include the earlier 22. Nonzero log samples are
injected in the test. The running port still has no disk writer.

Section 16.392 checks the directory lock against the pinned server
in both orders. This is a startup component. No listener in the
port yet opens a log.

Section 16.393 distinguishes a file number used to pick the next
writer from a name that upstream opens. This is measured in the
original server only. A gap between files 2 and 10 tests replay
in numeric order.

Section 16.394 checks the spelling used for replay separately
from a writer hint. The port refuses negative file indices and
values beyond the positive signed range. It still needs to read
the directory.

Section 16.395 checks the reader against a scripted host at both
index widths. There is no native directory scan in this step.

Section 16.396 runs a real directory scan through the compiled
reader. It does not order or open the segments. The listener
still starts with an empty in-memory queue and writes no log.

Section 16.397 compares three replay orders on the same input.
Scanning the range tried 8,065 names for 64 files spaced 128 apart.
Sorting a vector tried 64. On 4,096 shuffled consecutive numbers
with the headers in memory, the vector path took 3.56 times the
time of Rust with stable sort. Section 16.424 records the choice.
Neither run measures complete recovery.

Section 16.398 checks a single segment against a limit supplied by
the reader. Files left by an older writer can be larger than the
new writer's configured size. The host here is scripted.

Section 16.399 checks the native read of one numbered file within
a locked directory. It assumes exclusive management of that directory.
It reads the file into memory before decoding.

Section 16.400 joins a scripted read to the decoder. Recovery
of the next file and the handling of an incomplete last record
remain with the caller.

Section 16.401 exercises the compiled decoder and the locked file
reader together on files made by two versions of the server. These
are single-file loads. The listener still starts without recovery.

Section 16.402 measures preallocation, rotation and truncation in
the pinned server. The configured limit and the physical length
can differ. The measurements cover consecutive puts to one tube.
The port does not yet allocate or rotate files.

Section 16.403 checks the writer interface against a scripted host.
The limit on new files leaves room for physical rounding. The
reader's limit has not changed.

Section 16.404 checks the compiled creation and retirement of an
individual log file. A second failure during cleanup can leave
an incomplete file. The writer has only written the header so far.

Section 16.405 scripts the bytes passed to the writer. It includes
updates without a trailer and a full record with an empty body.
The append host has not been exercised on a file yet.

Section 16.406 checks the bytes after close and fault release on
a reported write error. Neither protects an append when the process
dies before cleanup. Failure of truncation can also leave a partial
record. The listener still does not write or recover a log.

Section 16.407 checks a restart in the other direction. The
pinned server reads two files from the port's generated interface.
The fixture supplies the records and the point of rotation. The
listener does neither yet.

**Found 18 December 2026. A partial burial can remove a job.**
Section 16.408 finds 44 prefixes of the unguarded write for which
the reader applies a deletion. A reported error followed by close
does not exercise this path. The file is already full of zeroes and
the process can exit before it closes.

**Closed for the new writer on process exit, 18 December 2026.**
Section 16.409 and the tests
`an_interrupted_burial_keeps_the_job_until_the_first_byte_is_replaced`
and `the_log_writer_keeps_the_prefix_after_a_torn_append` cover the
first-byte guard. This cannot identify an old unguarded partial
update that already looks like a deletion. Power loss, reordering
by storage and the listener's policy for an invalid tail remain
outside the measurement.

Section 16.410 measures completed appends to a preallocated file.
The process-exit check costs one extra byte and one system call.
Six allocations per header remain. These figures exclude file sync
and the server.

Section 16.411 checks replacement and rejection with caller-owned
header storage. Neither the file writer nor the server reuses that
storage yet. Time and allocation savings are unmeasured.

Section 16.412 scripts the reuse of a header with a second
writer even when the first reports an error. Reusing the header
does not authorize another write to a failed file.

Section 16.413 measures allocations across three records and
checks the compiled clear. The timings of 16.410 predate the change
to the header builder. They cannot establish its effect.

Section 16.414 checks the amounts for insertion, migration, update,
deletion and recovery. A charge alone says nothing about space in
a particular file. The file version and any physical block rounding
are separate from these amounts.

Section 16.415 checks the accounting of one log file and shares
its limits with the file writer. The caller must still connect
spending to a successful write and handle reservations across
file boundaries.

Section 16.416 checks a transfer between two distinct files and
the number of bytes left over after deducting a request. Selecting
the direction, opening new files and rotating the writer remain.
The TCP server still uses no log.

Section 16.417 checks one alignment step between distinct files.
It assumes a reservation at least as large as the next request.
Selecting a new current file when that is false is separate.

Section 16.418 rules out a single advance per reservation.
The pinned server skips an entire future file on a run of five
ordinary puts. Use the loop in `balance` as the reference for
the port, despite its one-iteration comment.

Section 16.419 records the original writer's open files at each
reservation and write. The closed files and the effect of compaction
are outside this trace. The port has yet to reproduce it.

Section 16.420 checks a decision for a single pair of files.
The four steps of the unequal case use separately supplied inputs.
There is no assertion yet that the port connects them correctly.

Section 16.421 refuses a record that cannot fit a fresh file.
In the original, `needfree` assumes the new file is large enough
without comparing the charge to its capacity. This is a local
refusal in the port. No client command uses the writer yet.

Section 16.422 connects the steps in a test history. Charging
only the bytes to write could keep that model adding files.
The initial tail check and `funding(601, 252, 361, 445)` now reject
that state. The first native check also reported `done unsupported {}`
where the fixture omitted the empty payload. The script reader
allows the shorter spelling. The fixture now gives the entire
string required by the native harness. The model checks final
counts and has no writer handles, allocation failures or rollback.

Section 16.423 compares the full trace from section 16.419. This
covers reservation and successful spending for the measured
operations, including an advance when a deletion is written.
The history retains closed files. No live file directory, disk
allocations, maintenance or compaction are part of the model.

The author chose the arrangements in sections 16.268, 16.307
and 16.397 on 18 December. Section 16.424 checks the numeric
order without reading the directory. The running server still
has a single tube and no reservation commands.

Section 16.425 gives the two runs with a retained header. The
gap to Rust remains in each guarded case. There is no measurement
of sustained throughput with a client, rotation, compaction or
sync.

Section 16.426 reads all the names on a scripted directory
stream. The whole scan still needs comparison on a real directory
and the server does not yet read these files at startup.

Section 16.427 checks the catalog on real directory streams,
including a change between scans. File contents are outside that
check. Concurrent changes during a single scan are not measured.

Section 16.428 adds a strict reader. The pinned server warns
and can continue after a file error. The strict reader reports
the first one and returns no queue. This leaves inspection of a
good prefix to the single-segment path. It has not been connected
to the executable. During drafting the reader displaced the
separate recovery of a malformed client command. Restored that
module and its fixture unchanged on 18 December and named the
log module `log_recovery`. The joint check includes
`recovery_skips_an_entire_line_or_body_and_leaves_the_next_command`.

Section 16.429 joins the scan, replay and queue installation
with scripted replies from the host. It still assumes one tube.
It neither creates a writer nor admits clients.

Section 16.430 joins the real directory and segment hosts to
the compiled reader. Each inspection reconstructs a fresh pool.
The test reads job details and counts. Serving that state and
creating the next writer are still separate.

Section 16.431 starts the reservation index selected in section
16.424. It checks heap membership by slot. Job identity, owner
checks, disconnect order and service integration remain separate.

Section 16.432 changes one entry without allocating another
claim number. The job still needs to be touched together with
its index. No timing is inferred from these cases.

Section 16.433 factors the two slot links out of the tube
operations. The checks are local. They cannot establish that an
arbitrary slot belongs to a given large ring. Connection operations
still need to establish membership by owner and job identity.

Section 16.434 checks the first connection operation. Without
the lease check in `store.detach`, a generic delete mistook
the reservation position and links for inconsistent tube data.
`held.rails` case `protect` reproduces the failure and checks
the reservation after both a kick and a delete. The correction
is confined to the port. The service still has no per-connection
reservation ledger.

The first version of the refusal fixture accumulated all damage
branches in one control. Its check was stopped after 19 seconds
with resident memory above 1 GiB. Returning after the selected
change kept all 17 cases and validated 4,724 certificates.

Section 16.435 returns the ticket and deadline that each
operation should use. It leaves the job held and the indexes
unchanged. Expiration and disconnect still need to move the
selected reservation back to its own tube.

Section 16.436 joins the deadline adjustment to a job's lease.
The ledger now handles claims, the two queries and touches.
Deletion, burial, release, timeouts and returning held jobs on
disconnect still need to update the same ledger. The service
does not yet use this component.

Section 16.437 removes a job from both orders and the directory.
The caller still supplies a specific tube and connection.
This operation has no logging or wire response.

Section 16.438 moves a job from one connection to one buried
list. It checks the destination links that it uses. It does
not traverse or attempt to repair a damaged ring.

Section 16.439 checks release in memory. A single predicate now
guards the urgent count for release, wake, a kick from burial
and insertion into the ready queue. The original also attempts
a log reservation for a positive delay. The port has yet to
join those operations.

Section 16.440 returns a supplied ticket. A caller that wants to
return every due reservation still has to select the next job,
find its tube and repeat. No server task yet runs that loop.

Section 16.441 exercises the selection and requeue loop on two
tubes. Its first check refused a second use of the event after
the selection call [O2]. The port now declares this variant of
a timestamp or disconnect marker `copy`. The server still needs
to run the loop when a connection closes or a timer fires.

Section 16.442 selects a job from one specified tube after a
pause check. Selecting a waiting connection and a tube from
among several candidates remains separate.

Section 16.443 derives both timers from the connection ledger.
The caller supplies whether any watched tube has a ready job.
The socket service still needs a way to deliver a job to a
waiting connection and to withdraw the wait on cancellation.

Section 16.444 measures the original over TCP. The first six
deliveries reproduce the order in `testms.c`. The two further
rounds distinguish restarting at the first position and shifting
a suffix on another tube's delivery. The port still has no
waiting set.

The linear withdrawal study in §16.445 uses one registration per
waiting client. It exercises no sockets or promises. Timing and the
storage choice remain open.

Section 16.446 adds a direct position table to the study. Its
space cost depends on the highest slot used on each tube,
including visits by clients no longer waiting. The comparison
still needs a sparse index and native measurements.

Section 16.447 adds the sparse map to the waiting client study.
The three layouts agree on the cases given so far. The native
comparison and any change to the server remain open.

Section 16.448 checks the three Rust versions on the same
inputs as the Rails programs. This covers the event results,
the final waiting line and cursor. It gives no timing claim.

Section 16.449 checks input decoding, results and the allocation
fields across all four binaries before timing. Reading the
event file takes place outside both counts and times.

Section 16.450 checks the waiting workloads, including the
sparse case with eight clients among 65,536 slots. A take
does not repeat the search on its own tube after removal.
That search always misses in the original server.

Section 16.451 measures a single waiting line. It leaves out
task wakeup, socket I/O and withdrawal from multiple tubes.
The next question is whether a position stored with the watch
avoids the cost of a sparse table per tube. No choice yet.

The original server in §16.452 accepts explicit claims while
the tube is paused. The test checks the body, server counts,
tube counts and job reports. Connecting the port's ledger to
these requests remains open.

Section 16.453 gives the pending reservation reply its own
payload. The copy takes place even when a client would finish
before the deadline. The cost on a live connection remains to
measure.

Section 16.454 prepares an explicit reservation reply against
a pool, one tube and a ledger. The live client still needs its
ledger, worker accounting and timer.

Section 16.455 prepares the ordinary reservation reply after
selecting the tube and the client. A waiting set and the handoff
to the selected task are still needed.

Section 16.456 checks the promise and the owned reply within
a single task. The live server still needs waiter registration,
withdrawal, delivery between tasks and cancellation on shutdown.

The multi-tube study in §16.457 starts with the watch assignment
and event stream. No waiter representation selected.

Section 16.458 supplies the search baseline for a fixed set
of watches. Clients return immediately after each departure.
A live server can also gain or lose clients between jobs.

Section 16.459 checks the direct table across multiple tubes.
Each tube retains space up to its own highest client number.
A position on the watch is still to compare.

Section 16.460 checks a position on each watch. The three
versions agree on the multi-tube traces so far. The cost of the
extra ordinal and of following these links remains to measure.

Section 16.461 separates initial registration and observation
from steady work for each version. Native timing is pending.

Section 16.462 checks Rust counterparts for all three waiting
layouts. No server timing follows from these checks.

Section 16.463 checks the native drivers and the accounting
interval. The fixed traces here rejoin immediately after a
withdrawal and fit in the original capacity.

Section 16.464 checks withdrawals across overlapping watches.
The distribution of jobs over tubes affects the cost of a
scan even when no client cancels.

Section 16.465 tests the waiting report reader on artificial
reports. Measurements still need a quiet machine.

Section 16.466 checks the transfer of a reserved reply between
tasks, including reusing the slot while the reply is in transit.
The socket service still has to connect waits and reservations.

Section 16.467 gives each admitted peer a distinct number for
reservation ownership. The 32-bit count in stats retains its
previous meaning.

Section 16.468 gives a peer its reservation ledger and returns
its jobs before closing the connection. Socket clients cannot
yet claim jobs. Deadline handling during I/O is still ahead.

Section 16.469 checks explicit claims through the shared queue.
This changes which peers count as workers on successful claims.
The socket command still needs wiring.

Section 16.470 routes deletion through the peer's ledger for a
held job. The existing command still allows every peer to delete
a free job.

Section 16.471 checks touch, burial and release through the
shared queue. They still need a client command and deadlines
during socket operations.

Section 16.472 tests the receive loop and expiry with host
scripts. The connection still calls the earlier receive loop.
Sending and a blocked real socket remain to check.

Section 16.473 checks a send through expiry using scripted
completions. A slow socket and the connection's ordinary
exchange still need this test.

Section 16.474 carries reservation timers through recovery
from an overlong line or a rejected body. The missing host
links found in this step are covered by the exchange and
peers cases of beanstalkd_socket. Ordinary frames and
replies still need the same treatment.

Correction on 19 December 2026 (section 16.474). The draft
also left six callers of the tube command fixture without
`clock.sleep`. All four importing files failed [F3].
The tests for draining, reports, server_reports and
tube_reports check those declarations and the original
68 traces on the recovery path.

Section 16.475 returns expired jobs during ordinary frame
reads. The first attempt added a cancellation point and
failed six service cases. The direct host read preserves the
earlier count. The outgoing connection still needs the timer.

Section 16.476 checks the connection through a partial reply
and close. The fixture still sets up the reservations. The
server needs reservation commands and tests with a real
blocked peer.

Section 16.477 connects `reserve-job` to the protocol.
The evidence here uses a scripted host. Ordinary reserve,
changes to the reservation and a comparison using two
real workers remain open.

Section 16.478 tests `touch`, `bury` and `release` in the
exchange. The timer can interrupt a send. Commands that read
queue heads or statistics still advance only the tube clock
at their own sample.

18 December 2026, section 16.479. Timed commands could
observe an expired job as held after another command on
the same read. Fixed in `client.current`. The test
`the_client_reserves_a_job_by_id_across_a_pause` checks
both sides of the deadline for queue heads, reports, both
kicks, pausing and each stage of put. A different worker's
ledger is still serviced by its own timer.

Section 16.480 tests six explicit claims over three real
connections. The upstream comparison and `beanstalkd_server`
use the same requests, bodies, job counters and tube totals.
The pause lasts longer than the exchange. This does not yet
test expiry on a blocked socket.

Section 16.481 brings the selection in `tests/upstream.sh`
to 34 original tests on both executables. The separate
three-client test is outside that count. The original
`reserve_job_ttr_deadline_soon` also asks for a timed
reservation. The exchange still lacks that command.

Section 16.482 adds two real reads to `beanstalkd_server`.
A reservation expires while the peer is silent and while it
is still sending a job body. The second peer resumes at the
next byte. A blocked write remains to be tested over TCP.

Section 16.483 checks a slow reader, expiry, deletion
and a replacement in `beanstalkd_server` and against upstream.
The client checks the entire binary reply. A separate
observation is needed to show that bytes were still in
the port's hands at expiry.

Section 16.484 makes the partial write deterministic in
`the_sender_reoffers_the_same_suffix_after_timeout_and_deletion`.
Exactly 8,388,591 body bytes are still in the port when the
timer wins. This measures a controlled stop. The amount
buffered by an unmodified host in 16.483 is unknown.

Section 16.485 compares three ways of withdrawing from
several waiting lists. Positions on watches keep space
proportional to membership. The author chose this arrangement
on 18 December 2026. These timings cover registration, delivery
and withdrawal in the study. Connecting the lists to waiting
tasks in the port is open.

Section 16.486 tests two promises in a shared cell with
`a_task_draws_the_selected_sender_from_a_shared_cell`. The
fixture chooses an index before starting the task. Selection
among waiting clients, transfer of their reservation ledgers
and cancellation in the server remain open.

Section 16.487 accounts for the worker and the waiting
count in the single tube. The caller has to establish
which worker is waiting before decrementing the count.
It does not yet put a promise on a waiting list.

Section 16.488 moves an individual ledger. The owner
number is the caller's evidence of which ledger to return.
The shape check covers the head, length and next serial.
It does not walk the heap or the links in the job directory.
A waiting list still needs to retain each ledger through
delivery and cancellation.

Section 16.489 registers and withdraws a single request.
The test withdraws it before waiting on the receiver.
Delivery to a registered waiter, selection between waiters
and the worker's socket wait are still separate work.

Section 16.490 covers the turn after a waiter is selected.
The caller must retain the returned ledger until its owner
can take it back. The test drives one request directly.
The server still lacks the waiting list and the race with a
socket close or timer.

Section 16.491 records a failing comparison. The port
does not yet accept ordinary reserve commands. The
pinned server distinguishes a half close during a wait
from ordinary pipelined data. The port must withdraw the
wait without consuming later commands or closing the
reply side. Rerun the same client on both servers when
ordinary reservations reach the wire.

Section 16.492 covers the read filter on Darwin. A
live watch costs an extra descriptor there. The branch
using `POLLRDHUP` was not exercised locally. The
fixture checks the host interface. The server still
needs to choose among a reply, a timer and a half close.

Section 16.493 tests the wait with a receiver kept by
the worker. A host completion can win before another
task sends. Resolving the state of the request and its
ledger after that race remains to be tested with
concurrent workers.

Section 16.494 checks the two host operations competing
with a link at the socket. The giver in the fixture runs
in the worker. A giver in a second task and recovery of
the same parked ledger remain to be checked together.

Section 16.495 tests the two states of one entry.
The second worker contributes to the count but has
no entry of its own in the fixture. The port still
needs to choose an entry for each ready job and let
the worker find its own entry after the wait.

Section 16.496 tests a single shared request. On
cancellation the task can still receive a job before
another suspension ends. Always collect the ledger
before releasing the worker. The queue executable still
lacks ordinary reservations, selection among waiters
and delivery when a delayed job becomes ready. The
half-close comparison in 16.491 is still open.

Section 16.497 reads the next time. The listener
still needs to wake when an active peer moves a
deadline earlier. Otherwise a waiting client may
have no further socket event to wake it.

[The wake line](../../v2/applications/beanstalkd/clock_wake.rails)
can signal one earlier deadline between arms. The second
pass through each cycle checks reuse after delivery, loss
of the listener or withdrawal (oracle §16.498). It still
needs to observe the shared tube while serving clients.

[The service alarm](../../v2/applications/beanstalkd/service_alarm.rails)
rechecks the actual queue when it arms. A helper task
can insert, delete or change the pause while the listener
holds the previous future (oracle §16.499). The connection
and listener loops still need to use the line.

Section 16.500 checks that a connection signals an
earlier deadline before it tries to write. The listener
owns the wake line for the lifetime of the task pool.
It still needs to arm the line during its wait.

Section 16.501 exercises registration on three tubes,
including all six watch orders and both an invalid and a
busy second watch. It covers the lists alone. Removal must
repair a moved entry through its own watch.

Section 16.502 checks named withdrawal and registration
again with five clients, three tubes and eleven damaged
arrangements. A move repairs the affected client's watch.
Delivery still needs to advance the source cursor.

Section 16.503 reproduces all three observed rounds
of §16.444 through the waiting lists. A stale delivery
or a broken link cannot advance a cursor. The service
must still connect these lists to live requests.

Section 16.504 makes an earlier deadline visible to an
active listener, even while the worker is blocked writing.
Seventy-two traces failed against the previous loop. A
finite service still stops checking the tube when the last
admission uses its budget.

Section 16.505 keeps the clock running through the final
joins. The scripts miss an unnecessary timer on a quiet
connection. Check host registration and withdrawal directly.

Section 16.506 catches the extra timer missed in
§16.505. Between two puts and the next command the
linked service promotes both jobs. The clock is controlled.
The live service has yet to select a waiting client on
those promotions.

Section 16.507 starts the request storage comparison.
The sample carries a real sender. A qualified constructor
`post.request {book, ▾g}` works. Unpacking with
`post.request {book, g} := ▾item` stops at the brace
with [G8]. Section 7 of the surface lists qualified
construction and the unpacking grammar takes a single
name. For now the defining module exposes `post.parts`.
No change to the surface is assumed.

Section 16.508 places a full waiting entry in every
occupied client slot. The request comparison still needs
the alternatives and the timed runs.

Section 16.509 checks boxed waiting requests against the same
examples as the direct layout. Space and allocation counts
still need measurement.

Section 16.510 checks the packed waiting requests and the
positions after a move. All three studies use the same
examples. None changes how the server holds a request.

Section 16.511 joins the three request storage studies.
An allocation check is still needed to distinguish a
substitution of one valid layout for another.

Section 16.512 checks the Rust comparison, including the
first receiver after replacing its sender. The timing scope
excludes scheduling, socket work and moving real jobs.

Section 16.513 distinguishes all three request tables in a
64-bit native build by measuring allocations. No elapsed
time comparison follows from this short trace.

Section 16.514 checks the native request builds on the same
inputs as the interpreters and checks the report reader.
This includes the operations alone, where a zero increase
in peak is possible.

Section 16.515 checks movement counts, command files and
expected answers across the 72 workloads of the request
comparison. Native timing remains separate.

Section 16.516 reconciles the two native measurements of the
request tables. The direct and boxed tables still have gaps
against Rust. The measurements concern a synthetic deadline
and sender turnover. The server does not yet admit an
ordinary reserve.

Section 16.517 records the author's choice of a packed request
table. In the round with 1,024 waiting among 4,096 clients and
unchanged senders, Rust direct took 33.3 µs in both runs for the
moves against 45.2 and 45.4 µs for Villanelle packed (as measured
again in `4aecdfd7`; the first measurement gave 30.8 and 29.2 against
41.0 and 40.8). Retained
capacity after a burst and the live worker path remain unmeasured.

On 18 December 2026 the author allowed qualified unpacking
of a public struct ([U22], section 16.518). The former [G8]
refusal in section 16.507 was in the statement parser. The
four `qualified_unpacking_` tests in `v2/tests/modules.rs`
cover the imported struct, visibility, field count and movement
of a promise. This requires no new core rule.

Section 16.519 removes the public workaround for moving a sender
out of a request. The earlier certificate count includes that
helper. The revised study checks the two exact counts separately.
Successful native comparison of the storage loops gives no evidence
yet about the throughput of workers on sockets.

Section 16.520 adds the client directory for ordinary reserve.
The combined departure and readmission fixture reached [J6]
at the two million step limit. Separate controls for the two
operations check the same cases within the limit. The directory
is still separate from live admission.

Section 16.521 implements the packed table selected in 16.517.
The fixture consumes every entry it created, including after a
refused store or a damaged position. These checks cover storage.
They do not yet bind a row to the worker's watch positions or
observe the reply at a socket.

Section 16.522 joins registration to the watched lines and
the packed request table. The first 111 examples missed a
constant owner in the lookup. The later-owner cases in
`joining_all_watches_and_registering_a_request_is_one_turn`
caught it on 18 December 2026. This fixture withdraws explicitly.
The worker still needs to collect a request after a race with
a sender.

Section 16.523 checks the worker's removal of a row and its
remaining memberships. The first combined fixture was stopped
after 59 seconds of checking without a result. Factoring setup
and observation into separate controls kept all 109 cases. The
fixture constructs the finished entries directly. The sender
still has to advance the right cursor when it delivers a job.

Section 16.524 checks offers to a selected client through two
live reply links. The caller still selects the client and removes
the watches. The fixture takes the first client explicitly and
does not measure dispatch order.

Section 16.525 checks one choice from the waiting line of the
default tube. The tests cover broken links before the send and
a receiver that has already gone away. Running until no more jobs
can be assigned and driving this path from the server remain.

Section 16.526 checks repeated assignment on the default tube.
A failed attempt can leave the same job for another worker.
The tests drive dispatch directly. The running server still
lacks ordinary reservations and the live waiter tests remain
open.

Section 16.527 compares the first two rounds of §16.444 with
direct calls to dispatch, including the owner check on deletion.
The executable still lacks ordinary reservations. The comparison
over TCP against the port and the third round with two tubes
remain open.

Section 16.528 checks cleanup after workers have finished.
It reports any leftover request, even when cleanup recovers
every job. A damaged heap position can prevent recovery of a
claim. The service has yet to own and close this cell.

Section 16.529 checks admission, reuse, and departure with
outstanding claims. These controls sit between a connection
and the waiting table. Passing the ticket through the socket
service remains.

Section 16.530 checks a worker starting a wait, including
restoration of its ledger on refusal. The cases deliberately
leave successful requests for shutdown. Collecting the ledger
on the worker's return is a separate step.

Section 16.531 checks retrieval through the shared table on
withdrawal and after dispatch. The fixture takes the reply after
retrieving the ledger. The worker must also recover its ledger
when a socket, a timer or cancellation ends a wait.

Section 16.532 joins ordinary reservations with the socket
and timer wait. It checks one worker on a scripted connection.
A producer running as a different task and use by the command
loop remain separate checks.

Section 16.533 exercises a worker and a producer with separate
turns through the shared waiting table. The producer calls the
put and assignment controls directly. There is still no command
loop or TCP comparison in this test.

18 December 2026. A socket now keeps its seat from admission
through departure. See oracle 16.534 and
`the_peer_keeps_its_admission_ticket_until_the_socket_closes`.
The service owns the table across the worker pool. The command
loop still refuses ordinary reservations.

18 December 2026. A remaining wait after the last worker
counts as one service issue, even on cancellation or admission
failure. Oracle 16.535 and
`the_service_counts_a_leftover_wait_alongside_worker_failures`
exercise this with synthetic counters. The test does not show
that a valid request can leak.

18 December 2026. Oracle 16.536 records a failing comparison
with `wake_order.rs` on the port. The first ordinary reservation
leaves zero waiting. The original assigns each unpaused job
before making the next one ready during a kick or a disconnect.
Draining only after both insertions would reverse three pairs.
The 34 earlier original cases passed on both servers.

18 December 2026. A tick with waiting workers now has a
separate path that can offer each job before the next
promotion. See oracle 16.537 and
`a_waiter_can_take_each_promoted_job_before_the_next_one_wakes`.
The running service still uses the idle path.

18 December 2026. A kick can now offer a job between moves
from its selected queue. See oracle 16.538 and
`a_kick_offers_each_job_without_switching_from_buried_to_delayed`.
This path still needs connecting to the command loop.

18 December 2026. A worker can take a job before its former
owner returns another one. See oracle 16.539 and
`each_returned_job_reaches_a_waiter_in_claim_or_deadline_order`.
The socket and timer paths have yet to use this dispatch.

18 December 2026. A departure can now deliver held jobs with
one clock reading and report a failure to resume waiting workers.
Oracle 16.540 and `disconnect_reads_one_clock_only_for_a_possible_delivery`
exercise this path. The service has yet to react to that failure.

18 December 2026. A failed transfer on disconnect now stops
the socket service and cancels other workers. See oracle
16.541 and `a_stalled_transfer_stops_admission_and_closes_every_client`.
That fixture injects a waiting count. Actual ordinary waits
still need connecting to the command loop.

18 December 2026. A socket timer can now deliver a delayed
job and an expired reservation to two waiting clients.
Oracle 16.542 and
`expiry_hands_off_jobs_between_partial_writes_and_during_reads`
check the reply still in flight. The fixture registers the
workers directly. The ordinary commands remain to be wired.

On 18 December the producer, the client reading the clock and the
active listener can offer work to waiting clients (oracle 16.543,
`commands_offer_each_new_job_before_acknowledging_the_writer`).
The test places the workers in the line directly. The ordinary
reserve commands still end the connection.

The old `reserve` tests in exchange, peers and service used that
command to stand for an unsupported request. That was a temporary
limit of the server (16.543). Applying it now would skip the
required wait and discard pipelined input. The first run with
the new handler failed exactly one of 40 exchanges, one of 16
pairs and one of 66 service scripts, calling `queue_hangup` twice
and `queue_now` once where the scripts expected `queue_close`.
On 18 December those scripts and the two host tests use
`use other` for the same refusal and keep their original result
checks. See 16.544 for the original command and its trailing put.

The single-tube server handles ordinary and timed reserve on
18 December (oracle 16.544, `pipelined_puts_and_peeks_send_every_byte_before_the_next_reply`
and `the_compiled_client_exchanges_binary_jobs_and_errors_with_a_real_peer`).
Single-client evidence includes the connection after a half
close. The timing and order of replies to concurrent clients
still need comparison.

The initial link checks for that change missed the timed
listener. It imports the service and now needs the hangup
host as well. Closed 19 December 2026 by linking that source
in `the_listener_waits_for_a_real_deadline_and_leaves_a_peer_in_the_backlog`
(oracle 16.544). The earlier draft fails at link time with
all three hangup operations unresolved.

The listener now has 164 two-connection scripts with full reply
traces, command counts, remaining jobs and shutdown checks
(18 December, 16.545, `the_listener_offers_due_jobs_while_the_producer_is_still_writing`).
The host can return either alarm at a tie. Comparing live waiting
clients with the original server is a separate step.

The live comparisons left open in 16.491 and 16.536 now agree on
the default tube (18 December, 16.546,
`the_queue_process_checks_options_and_stops_with_an_unfinished_request`
and `tests/upstream.sh` with each client). Several watched
tubes, live log writes, startup replay and the rest of the
upstream suite remain open.

On 18 December the selection in `tests/upstream.sh` now passes
43 original bodies twice on each server (16.547). All nine
new cases failed against the port from 16.536. The maximum
size rejection, named tubes, Unix sockets and the log tests
remain outside that count.

The original `job_size_max_plus_1` now runs on both servers
(18 December, 16.548 and
`the_reader_lends_one_request_or_consumes_one_rejected_frame`).
Of the 63 `cttest_` definitions in the pinned `testserv.c`,
44 are in the comparison. Eight named-tube cases, two Unix
socket cases and nine log cases are outside it.

On 18 December `tests/tube_lifetime.rs` fixes the lifetime
and listing order expected by the pinned server (16.549).
The single-tube port fails this comparison at `use alpha`.
Keep the failure until the two lists and the job references
are live on the wire.

**18 December 2026, tube storage and [U21].** The three candidates
have the same 79 outcomes so far (oracle 16.550). In the first
fixture a direct import of `../../applications/beanstalkd/schedule.rails`
alongside the one through the experiment worked from the repository
root. From `v2`, the native test stopped before compilation with
`borrowed place has type schedule__tube, and schedule__tube_2 is expected [C1]`.
The second path went up to the parent directory and back through
`v2`. The two names of one file were read as distinct modules.
The fixture calls the pause operation through the candidate now.
The disk reader still needs a regression for the two imports.

**18 December 2026, [U21] disk aliases fixed.** Oracle 16.551
records the [C1] refusal from the two paths and the missed cycle to
a saved copy of the entry. The regressions are
`disk_imports_can_return_through_the_parent_directory_u21`,
`disk_cycles_are_reported_before_rereading_the_entry_u21`,
`virtual_imports_have_no_disk_working_directory_u21` and
`the_virtual_entry_keeps_its_spelling_and_has_one_read_u21`.
The original tube client again uses both paths and exercises a
cross-module loan in the native suite.

**18 December 2026, recycling a tube.** The three candidates
have tests for the gap between removal and insertion (oracle
16.552). These tests take the slot and the new listing position
as inputs. They do not measure lookup or choose a layout.

**18 December 2026, lookup during removal.** The tube study
covers the transition into and out of indexing (oracle 16.553).
The first native comparison stopped on the spelling of a vector.
The test generator used compact JSON `[1,0]`. The harness
compares the printed value literally, which puts a space after
each comma. The fixtures now use that spacing. All numbers,
names and dispositions stayed the same.

**18 December 2026, tube workload.** The script for timing lookup,
pauses and replacement runs on all three candidates (oracle 16.554).
It covers holes left after a burst and observes every survivor
after the timed commands. The cases contain no jobs or sockets.

**18 December 2026, native tube measurements.** The Villanelle
driver has checked examples and separate allocation probes
(oracle 16.555). Its counts include the spare capacity of the
free list. The timing comparison with Rust is still to come.

**18 December 2026, comparison before timing.** The Rust and
Villanelle drivers for tube records agree on the scripts and
meet the separate allocation predictions (oracle 16.556).
The timing runs and the choice of where to keep each record
remain open.

The tube layout measurements cover name lookup, pause and replacement
on empty queues (oracle 16.557). Both trials agreed on all 636
allocation profiles. They do not measure scheduling or socket service.

The tube study counts typed stores before optimisation and explicit
bulk operations separately (oracle 16.558). All layouts request the
same bulk operations. The store counts include compiler temporaries
and do not give traffic at the memory bus.

The tube directory study found additional comparisons in the
ordered index at 1,024 tubes, with 92,667 calls against 41,987
in Rust (oracle 16.559). The comparison counts agree on all the
unindexed inputs. The measured difference does not isolate a cause
of the timing difference.

The [tube record measurements](../../experiments/collections_review/tube_names/records.md)
cover both timing windows and memory after a burst (oracle 16.560).
The parallel vectors still take about 12% longer than Rust for commands
on geometric average. The next comparison is search within an index
node at fixed split points. There is no server performance result here.

The watch list now handles removal in the order used by upstream
`ms_remove` (oracle 16.561). The draft fixture initially put setup,
damage and observation in one control. I stopped its checker run
after 26 seconds with over 1 GB resident and split those steps.
The resulting 101 cases check the list operation. A client command
still needs the named directory and tube reference counts.

A retiring seat can give its watches to the disconnect handler
(oracle 16.562). The server still drops that vector without visiting
the entries, since every peer currently watches only the default
tube. The named service must return reservations before releasing
the watches in order, then release the tube used for puts.

An unfinished copy can keep a tube listed after the last job is
deleted (oracle 16.563). The reference client sees this for a peek
and for a reservation that expired during the write. A test of users,
watchers and job counts alone would reclaim the name too early.
The named service must release the copy after writing or closing
the connection. The port stops before this check at `use transient`.

The tube lifetime predicate now accounts for unfinished copies
(oracle 16.564). Its caller supplies the copy count. Charging each
job reply, releasing it on write or close and testing that sequence
on the named server remain open.

The tube now counts the replies it supplies, one receipt per
writer (oracle 16.565). The tests cover repeated release against
the same receipt while another writer still holds a copy.
The connection still needs to carry the receipt through a write.

The single-tube client carries a receipt from the handoff of
a job reply to the end of the write or close (oracle 16.566).
That covers the period after expiry while a reservation is
still being written. The multi-tube client must charge the tube
that supplied the job. The two-server case in 16.563 remains open.

The author chose parallel vectors for tube labels and states on
19 December (oracle 16.567). The measurement applies to the
directory workload. Only the default tube is connected to the
running service so far.

The production tube directory has checked name, number and slot
lookups (oracle 16.568). Its test seeds the gap and index directly.
The server still keeps only its default tube.

The tube directory accepts whole protocol names and switches to
indexed lookup on the 160th name (oracle 16.569). The long prefixes
in the test are seeded. The insertion and subsequent lookups run
through the application. Removal and connection use remain open.

Tube removal and reuse now check the listing and the retained
index (oracle 16.570). The test covers a missing key for the
moving name as well as the removed one. The connection's list
of waiting tubes still needs to follow slot reuse.

Creating a tube now pairs the slot with a waiting line. The 100
cases in oracle 16.571 test reuse and growth with seeded cursors.
The connection commands have yet to use this pairing.

The tube selected for puts can now change in the directory.
Oracle 16.572 tests the resulting listing order and user counts.
This is the operation used by the port in isolation. The running
server has yet to select a named tube for a connection.

Adding a watch now checks both the client's ticket and the
per-tube count (oracle 16.573). These are directory tests. The
running connection still watches only the default.

A client can now ignore a name in the tube directory (oracle
16.574). The original test setup exceeded the checker's search
limit. The revised setup checks the same 104 scripts. The
connection still needs to release all references on departure.

The tube directory reproduces both orders after the disconnect
in 16.549 (oracle 16.575). The test covers detaching a client
and releasing its names. The named commands are still absent
from the socket path.

The three listing replies can be built from the tube directory
(oracle 16.576). The server still has a single scheduling state.
Connecting the directory to the shared queue, dispatch, timers,
reports and the socket path remains open.

The test fixture in oracle 16.577 gives the single-tube cases
access to the pool and the default tube together. It still
reads the existing single field. The shared queue has yet to
move to the directory.

Seven job clients now read the default through the test helper
(oracle 16.578). The queue still stores a single tube. Other
fixtures still use the field directly.

The connection probes in section 16.579 now inspect the
default through a borrowed view. Their traces are unchanged.
The omitted clock declarations in the draft of 16.474 were
corrected at that step.

Four asynchronous fixtures read the default through
the shared test helper (section 16.580). The shape of
the production queue remains unchanged.

The six fixtures in section 16.581 inspect and disturb a
posted request through the test helpers. They still check
the counters, job order and outcomes after refusal.

The fixtures in section 16.582 use the test helpers to set
and inspect damaged counters, including the refusal paths
in the transfer and departure tests.

Six more fixtures use the default helpers (section 16.583).
A setup failure is distinct from a refused request. The
tube snapshot fixture still changes the stored name.

The connection and service tests check the final default
through a view (section 16.584). A failed observation after
admission must still close the peer and the wait table.

The report and reply fixtures in section 16.585 now use the
same default access as the client fixtures. The report
probes still use the clock effect from section 16.474.

The paired waiter and hall fixtures now borrow the default
(section 16.586). Only the helper itself and its direct test
still reach the queue's tube field in the fixtures. Service
code still uses the single tube.

A lookup, a listing and a pause refuse a default tube whose number or
name is damaged (oracle section 16.592). The server still holds one tube.

The tube directory finds the tube of an upload or a job by its ticket and
keeps a tube for an outstanding reply (oracle section 16.593). The server
does not use it yet.

The alarm of the service and the admission of a connection refuse a damaged
default tube before they change anything (oracle section 16.594).

The shared queue of the server holds the tube directory (oracle section
16.595). Its connections still use the first slot, the tube `default`.

Uploads, reports, peeks and single kicks find the tube of their job (oracle
section 16.596). No command selects a tube other than `default` yet.

Deletions, returns, claims by number and changes to a reservation act on the
tube of their job (oracle section 16.597). A connection that ends returns its
jobs, then drops its watches and the tube it uses, and a kick with a bound
acts on the selected tube (oracle section 16.598). The server's report counts
the jobs, tubes and connections over all tubes (oracle section 16.599).
A connection waits with one request on all the tubes that it watches (oracle
sections 16.600 to 16.602), and every command takes named tubes (oracle section
16.603). The queue keeps the next job, delay and pause of every tube, in three
heaps from the third tube on (oracle section 16.604), and a fixture compares
them with a new scan after each operation (oracle section 16.605). The
dispatcher, the clock and the alarm of the listener read them, so jobs go out
from every tube (oracle section 16.606). The log is not in the server yet.

The shared text work replaces one former [C1] refusal in
`v2/tests/slices.rs`. It used an immutable range of a string to
represent an unsliceable value. Since the author approved `&string`
for a text range, the positive grid in `library_text_ranges.rs` tests
that operation and a Boolean is the unsliceable source in the refusal.
The test also refuses an exclusive text slice. Both scalar endpoint
obligations have distinct stuck controls and each fails if its proof
is removed.

### The gates of batches 210 to 540

Recorded on 21 December 2026 (RD5). Each row is one batch at the commit that
it published. The strict run (tests, lints, conformance, certificates) and
the workbench build ran on that commit after the push. The campaigns ran
before it, on a branch whose one further commit replaces the workflow file.
The 34 rows were read from GitHub and not copied from notes: every run
succeeded, the number of tests is the sum over the log of the strict run,
and no log has a failed or an ignored test.

Each campaign run leaves twenty reports. They were downloaded and compared
byte by byte with those of the batch before. Batch 210 has the reports of
batch 200. In batch 220 fifteen differ, each only in the line `the search:`
and in the digest of the file that holds it (RC57, section 5). From batch
220 to batch 540 all twenty are the same in every batch. In that range the
sources of the crate changed only in the Rails reader (qualified unpacking
and the identity of a module).

The campaigns of batch 210 ran on `76f1d78a`. The one commit after it,
`5130ed25`, changed drivers under `experiments/` and this document.

| Batch | Commit | Tests | Strict | Workbench | Campaigns |
| ---: | --- | ---: | --- | --- | --- |
| 210 | `5130ed25` | 1037 | [50171926356](https://github.com/apology-is-policy/villanelle/actions/runs/50171926356) | [50171926003](https://github.com/apology-is-policy/villanelle/actions/runs/50171926003) | [50162215237](https://github.com/apology-is-policy/villanelle/actions/runs/50162215237) |
| 220 | `38e9899a` | 1046 | [50205853847](https://github.com/apology-is-policy/villanelle/actions/runs/50205853847) | [50205853752](https://github.com/apology-is-policy/villanelle/actions/runs/50205853752) | [50202822428](https://github.com/apology-is-policy/villanelle/actions/runs/50202822428) |
| 230 | `00495432` | 1055 | [50230355282](https://github.com/apology-is-policy/villanelle/actions/runs/50230355282) | [50230355329](https://github.com/apology-is-policy/villanelle/actions/runs/50230355329) | [50227490050](https://github.com/apology-is-policy/villanelle/actions/runs/50227490050) |
| 240 | `ad43856e` | 1067 | [50243126020](https://github.com/apology-is-policy/villanelle/actions/runs/50243126020) | [50243125911](https://github.com/apology-is-policy/villanelle/actions/runs/50243125911) | [50239432626](https://github.com/apology-is-policy/villanelle/actions/runs/50239432626) |
| 250 | `3d1e4dcb` | 1076 | [50258758227](https://github.com/apology-is-policy/villanelle/actions/runs/50258758227) | [50258758180](https://github.com/apology-is-policy/villanelle/actions/runs/50258758180) | [50253589135](https://github.com/apology-is-policy/villanelle/actions/runs/50253589135) |
| 260 | `c09014d8` | 1083 | [50273175130](https://github.com/apology-is-policy/villanelle/actions/runs/50273175130) | [50273175016](https://github.com/apology-is-policy/villanelle/actions/runs/50273175016) | [50268853024](https://github.com/apology-is-policy/villanelle/actions/runs/50268853024) |
| 270 | `2e725ef9` | 1089 | [50290444246](https://github.com/apology-is-policy/villanelle/actions/runs/50290444246) | [50290444443](https://github.com/apology-is-policy/villanelle/actions/runs/50290444443) | [50284794660](https://github.com/apology-is-policy/villanelle/actions/runs/50284794660) |
| 280 | `d1c008b3` | 1094 | [50305593941](https://github.com/apology-is-policy/villanelle/actions/runs/50305593941) | [50305594033](https://github.com/apology-is-policy/villanelle/actions/runs/50305594033) | [50302035904](https://github.com/apology-is-policy/villanelle/actions/runs/50302035904) |
| 290 | `7f70cb01` | 1101 | [50326808271](https://github.com/apology-is-policy/villanelle/actions/runs/50326808271) | [50326808201](https://github.com/apology-is-policy/villanelle/actions/runs/50326808201) | [50320423669](https://github.com/apology-is-policy/villanelle/actions/runs/50320423669) |
| 300 | `273b31a5` | 1109 | [50344854129](https://github.com/apology-is-policy/villanelle/actions/runs/50344854129) | [50344854202](https://github.com/apology-is-policy/villanelle/actions/runs/50344854202) | [50337876089](https://github.com/apology-is-policy/villanelle/actions/runs/50337876089) |
| 310 | `727c8dbc` | 1113 | [50462011433](https://github.com/apology-is-policy/villanelle/actions/runs/50462011433) | [50462011477](https://github.com/apology-is-policy/villanelle/actions/runs/50462011477) | [50354134950](https://github.com/apology-is-policy/villanelle/actions/runs/50354134950) |
| 320 | `2e8a6845` | 1121 | [50467922825](https://github.com/apology-is-policy/villanelle/actions/runs/50467922825) | [50467922839](https://github.com/apology-is-policy/villanelle/actions/runs/50467922839) | [50464514984](https://github.com/apology-is-policy/villanelle/actions/runs/50464514984) |
| 330 | `35c8bbc4` | 1129 | [50472604953](https://github.com/apology-is-policy/villanelle/actions/runs/50472604953) | [50472604993](https://github.com/apology-is-policy/villanelle/actions/runs/50472604993) | [50470089429](https://github.com/apology-is-policy/villanelle/actions/runs/50470089429) |
| 340 | `8504f791` | 1136 | [50484137107](https://github.com/apology-is-policy/villanelle/actions/runs/50484137107) | [50484137130](https://github.com/apology-is-policy/villanelle/actions/runs/50484137130) | [50479680183](https://github.com/apology-is-policy/villanelle/actions/runs/50479680183) |
| 350 | `eaba6169` | 1142 | [50491565051](https://github.com/apology-is-policy/villanelle/actions/runs/50491565051) | [50491564862](https://github.com/apology-is-policy/villanelle/actions/runs/50491564862) | [50488339969](https://github.com/apology-is-policy/villanelle/actions/runs/50488339969) |
| 360 | `f5390914` | 1149 | [50501512904](https://github.com/apology-is-policy/villanelle/actions/runs/50501512904) | [50501512892](https://github.com/apology-is-policy/villanelle/actions/runs/50501512892) | [50497021988](https://github.com/apology-is-policy/villanelle/actions/runs/50497021988) |
| 370 | `9f005433` | 1155 | [50510277429](https://github.com/apology-is-policy/villanelle/actions/runs/50510277429) | [50510277405](https://github.com/apology-is-policy/villanelle/actions/runs/50510277405) | [50506517534](https://github.com/apology-is-policy/villanelle/actions/runs/50506517534) |
| 380 | `648975ae` | 1161 | [50520129243](https://github.com/apology-is-policy/villanelle/actions/runs/50520129243) | [50520129189](https://github.com/apology-is-policy/villanelle/actions/runs/50520129189) | [50515562089](https://github.com/apology-is-policy/villanelle/actions/runs/50515562089) |
| 390 | `32176f0e` | 1170 | [50528432889](https://github.com/apology-is-policy/villanelle/actions/runs/50528432889) | [50528432925](https://github.com/apology-is-policy/villanelle/actions/runs/50528432925) | [50525208771](https://github.com/apology-is-policy/villanelle/actions/runs/50525208771) |
| 400 | `aa8c557d` | 1177 | [50538050466](https://github.com/apology-is-policy/villanelle/actions/runs/50538050466) | [50538050397](https://github.com/apology-is-policy/villanelle/actions/runs/50538050397) | [50534380548](https://github.com/apology-is-policy/villanelle/actions/runs/50534380548) |
| 410 | `6c0876f5` | 1181 | [50548243045](https://github.com/apology-is-policy/villanelle/actions/runs/50548243045) | [50548243002](https://github.com/apology-is-policy/villanelle/actions/runs/50548243002) | [50543471016](https://github.com/apology-is-policy/villanelle/actions/runs/50543471016) |
| 420 | `e9094cce` | 1182 | [50557196019](https://github.com/apology-is-policy/villanelle/actions/runs/50557196019) | [50557196062](https://github.com/apology-is-policy/villanelle/actions/runs/50557196062) | [50552767625](https://github.com/apology-is-policy/villanelle/actions/runs/50552767625) |
| 430 | `17952178` | 1190 | [50566901476](https://github.com/apology-is-policy/villanelle/actions/runs/50566901476) | [50566901631](https://github.com/apology-is-policy/villanelle/actions/runs/50566901631) | [50563915203](https://github.com/apology-is-policy/villanelle/actions/runs/50563915203) |
| 440 | `fe3d25a6` | 1193 | [50577522186](https://github.com/apology-is-policy/villanelle/actions/runs/50577522186) | [50577522171](https://github.com/apology-is-policy/villanelle/actions/runs/50577522171) | [50573896194](https://github.com/apology-is-policy/villanelle/actions/runs/50573896194) |
| 450 | `c043d121` | 1203 | [50587188475](https://github.com/apology-is-policy/villanelle/actions/runs/50587188475) | [50587188506](https://github.com/apology-is-policy/villanelle/actions/runs/50587188506) | [50583372985](https://github.com/apology-is-policy/villanelle/actions/runs/50583372985) |
| 460 | `e15362e5` | 1212 | [50597346300](https://github.com/apology-is-policy/villanelle/actions/runs/50597346300) | [50597346254](https://github.com/apology-is-policy/villanelle/actions/runs/50597346254) | [50593465319](https://github.com/apology-is-policy/villanelle/actions/runs/50593465319) |
| 470 | `08bb3485` | 1212 | [50608203575](https://github.com/apology-is-policy/villanelle/actions/runs/50608203575) | [50608203560](https://github.com/apology-is-policy/villanelle/actions/runs/50608203560) | [50604530083](https://github.com/apology-is-policy/villanelle/actions/runs/50604530083) |
| 480 | `3b6ea73b` | 1223 | [50625901518](https://github.com/apology-is-policy/villanelle/actions/runs/50625901518) | [50625901251](https://github.com/apology-is-policy/villanelle/actions/runs/50625901251) | [50620068337](https://github.com/apology-is-policy/villanelle/actions/runs/50620068337) |
| 490 | `14d2dcc5` | 1232 | [50642131166](https://github.com/apology-is-policy/villanelle/actions/runs/50642131166) | [50642131185](https://github.com/apology-is-policy/villanelle/actions/runs/50642131185) | [50636163894](https://github.com/apology-is-policy/villanelle/actions/runs/50636163894) |
| 500 | `95608ce2` | 1240 | [50670041859](https://github.com/apology-is-policy/villanelle/actions/runs/50670041859) | [50670041661](https://github.com/apology-is-policy/villanelle/actions/runs/50670041661) | [50665027930](https://github.com/apology-is-policy/villanelle/actions/runs/50665027930) |
| 510 | `1d995d66` | 1248 | [50690762815](https://github.com/apology-is-policy/villanelle/actions/runs/50690762815) | [50690762924](https://github.com/apology-is-policy/villanelle/actions/runs/50690762924) | [50685561639](https://github.com/apology-is-policy/villanelle/actions/runs/50685561639) |
| 520 | `b3d60e6e` | 1253 | [50710290761](https://github.com/apology-is-policy/villanelle/actions/runs/50710290761) | [50710290785](https://github.com/apology-is-policy/villanelle/actions/runs/50710290785) | [50704825534](https://github.com/apology-is-policy/villanelle/actions/runs/50704825534) |
| 530 | `d6db7c11` | 1262 | [50748926101](https://github.com/apology-is-policy/villanelle/actions/runs/50748926101) | [50748926038](https://github.com/apology-is-policy/villanelle/actions/runs/50748926038) | [50725126415](https://github.com/apology-is-policy/villanelle/actions/runs/50725126415) |
| 540 | `610591e7` | 1263 | [50797560731](https://github.com/apology-is-policy/villanelle/actions/runs/50797560731) | [50797560722](https://github.com/apology-is-policy/villanelle/actions/runs/50797560722) | [50785693492](https://github.com/apology-is-policy/villanelle/actions/runs/50785693492) |

## 4. The generator and what rests on it

**RG1. `generate::valid` is one fixed program** (`v2/src/generate.rs:452`).
It is 53 lines long for every seed. The seed picks the integer types, two
comparison operators and a few subexpressions masked with `mod 8`. It holds
dead statements such as `t0.true ∧ t0.false ▷ ⊥`, which are there to reach a
construct. `sample_runs` treats it specially by name (`generate.rs:1144`).
**(reproduced: seeds 1 to 10, 50 and 100 print 53 lines each; 200 seeds give
identical counts of mutants.)**

Everything built on it has one program shape: "reaches all 61 constructs",
"generated valid programs pass the checker", "every stuck mutant is rejected"
(8 seeds) and "generated programs agree natively".

**RG2.** `generate::free` is random and shallow: 10 to 20 lines, mostly stuck
in the first statements.

**RG3.** The generator, the differential fuzzing and the mutations cover
slice 1 only. Since 23 November the generator writes the data of slice 2 as
well, with resources and captured outcomes (`generate::valid_data`,
`v2/src/generate/valid/data.rs`), and faults and boundaries
(`v2/src/generate/valid/faults.rs`), and since 24 November the shapes that
section 3 had listed as not written. The mutations have five kinds for
slice 2 since 24 November (section 3).

**RG4.** Found on 23 November by `vn2 fuzz --slice 2`: writing the program
of one seed did not end. The arguments of a call of a function were written
with a budget of depth of their own, so calls nested in the arguments of
calls without a bound, and with several integer parameters the nesting grows
faster than it ends. The defect is in the expressions of slice 1; no seed of
the campaigns before had met it.

**RG5.** Found the same day, a defect of the first programs with data: an
integer operand of a decision, an initial value of a loop parameter and an
argument of `↑` were written over the names as they were before the
statement, so one could read a field of a name that an operand before it had
consumed ([O0]). One program of 300 was stuck by `X2`, and the checker
refused it.

**RG6.** Found the same day, a defect of the harness: `generate::entry_runs`
numbered the resources that it gives an entry from 1, as `host::Seeded`
numbers the ones that a host opens. A host then gave a handle a second
time, which the oracle reports as a host that does not keep [E-Host].

**RG7.** Found on 23 November, closed on 24 November.
`generate::entry_runs` and `host::Seeded` drew a value of an outcome type
without regard to the conditions of the operation it is an outcome of,
which the checker may assume of it ([I12], RC23). So the generator gave no
operation a parameter or a payload field of an outcome type, and a captured
outcome stayed in the body that captured it. `host::draw_outcome` now draws
arguments that satisfy the precondition of the operation and then, as a
host answers a call, an alternative and a payload of which the condition
holds for them. A host and an entry give no other value of the type, and
the native harness writes one as a capture lays it out. The generator gives
controls, extern controls and named boundaries parameters and payload
fields of the outcome types of operations declared before them. The
finding was a question for the specification: nothing said what a value of
an outcome type is that comes into an execution from outside, and Theorem 1
was false without it; [E-Host] and section 8 of the core say it now.
`a_drawn_value_of_an_outcome_type_is_one_that_its_operation_gives_i12`
(`v2/tests/harness.rs`) has a program that the checker accepts and that is
stuck by `X7` on a value that the operation could not have given, as an
argument of the entry and in the answer of a host; 60 drawn entries and the
answers of 200 hosts hold none. The oracle does not test what a host gives
here: it would have to find the arguments.

**RG8.** Found on 24 November by the generator of slice 3 (seed 204), a
defect of the generator of slice 2, and closed. Where the payload of a `□`
cannot say the type of an operand (a literal of data, an integer expression
with no anchor, a bare borrow name), the generator binds the operand to a
name in a statement before the leave. That statement runs before the
operands that stay in the payload, so `□ more {x7.m1, vt0.low {x7}}` became
`v18 : vt0 := vt0.low {x7}` and `□ more {x7.m1, v18}`, which reads `x7`
after it moved (`X2`); the checker refused it by [O2]. An operand before a
bound one that mentions a name the bound one moves is bound first now, in
their order ([O0]). No program of slices 1 and 2 changes (600 seeds of
each, text for text).

**RG9.** Found on 30 November by the generator of slice 4 (seed 1236), a
defect of the generator of slice 3, and closed. The body of a loop and the
work of a boundary start from the names that hold on every history that
runs them. A borrow bound on some of those histories only, or no longer
mentioned on some ([L2]), was not among those names, and its loans went
with it, so the body could read or move what the borrow lends on the other
histories, where it is used after the body. In the program of seed 1236,
`r12 : &~bool := &~v7` stands under `¬t11.true`, an inner loop reads `v7`
in the work of a boundary, and `r12` is written through after that loop;
the checker refused it by [L3], and no run took that branch. Such a body
now starts with what those loans lend lent, as a statement before it sees
it (`Generator::body_env`). No program of slices 1 to 3 changes (600 seeds
of each, text for text).

**RG10.** Found on 30 November while the second part of [TK3] was
written into the generator of slice 4, and closed: the generator of slice
3 wrote no defined control that gives a borrow in a payload, `&τ ∈ p`.
Only extern controls lent from their arguments, so no generated program
applied [L4] at an exit, or [L1] to the payload name of a decision on a
defined control, and no member of a task set gave a borrow to the owner
([TK3]). A defined control now gives a borrow of a place behind a borrowed
parameter now and then (`Generator::lend_from_control`): the value behind
`p` or a field within it, written at an exit as `p` itself, copied where it
is shared and moved where it is exclusive, or as a borrow made through it
(`Generator::derived_borrow`). It is last in its alternative, and never in
the alternative that holds no obligation or in `cancelled`. A payload name
of `await next` of borrow type holds every loan of the set. The choices
are drawn from a source of randomness of their own, so that a program in
which no control gives a borrow is the program it was: slices 1 and 2 are
unchanged (600 seeds of each, text for text), and so are the programs
without such a control, 479 of the first 600 of slice 3 and 597 of the
first 900 of slice 4. `generate::BORROW_CONSTRUCTS` has
`control-lends`, `control-lends-exclusive` and
`control-payload-borrow-name`, and `generate::TASK_CONSTRUCTS` has
`next-gives-borrow`, `await-gives-borrow` and `run-gives-borrow`; the
tests of 300 and 400 seeds in `v2/tests/harness.rs` ask for them. The first
run of slice 4 found a defect of the change itself, a borrow in
`cancelled` ([W12]), which `resolve` refused in 57 of 900 programs.

**RG11.** Found on 1 December by the campaign of seeds 1 to 10,000 of
slice 4, and closed: the generator assigned a task set that `empty` had
consumed, `u ← ▾w` with `w` another set of the same producer, where [W11]
says that a set is never assigned or moved. The step that assigns a whole
name (`assign_data`) takes a name that holds an obligation where its value
has moved on every history ([O4]), and a consumed set was such a name.
`resolve` refused the programs of seeds 7174, 7252 and 7542. Sets are left
out of the names it assigns; none of the first 900 programs of slice 4
changes, and the three programs resolve and are accepted
(`the_generator_never_assigns_a_task_set_rg11`, `v2/tests/harness.rs`,
fails without the change).

**RG12.** Found on 1 December, and closed: the generator wrote no `run` in
the work of a named boundary, which [W10] allows (the bodies of a named
boundary are not async, whatever control supervises them). The step was
offered there and refused. One such `run` in eight is written now, as a
source of randomness of its own says (`Generator.named`), so that a
program without one is the program it was: slices 1 to 3 are unchanged
(600 seeds of each, text for text), and 44 of the first 900 programs of
slice 4 change, each of which has such a `run`. `generate::TASK_CONSTRUCTS`
has `run-in-named-boundary`, and the test of 400 seeds asks for it.

**RG13.** Found on 1 December by the campaign of seeds 1 to 10,000 of
slice 4 (seed 4088 of RC37), and closed: the payload of an exit read a
borrow into a value that holds an obligation (`v9 : &u16 ∈ p1`, given by
`e1(0, &v1, 35)`), and [O5] has the body take that value apart just
before the exit (`Δ vt0(v1)`), a write while the loan was live ([L3]).
While it writes a statement that ends the histories or may fault, the
generator leaves out the names that hold an obligation, since what [O5]
or [F2] asks is discharged just before the statement by consuming them;
it did not leave out the names that hold a loan on one. Now it does
(`Generator::hide_obligation_holders`), for every such statement: the
payload of an exit or a leave, the arguments of `↑`, of an operation that
may fault and of a supervise whose boundary passes a fault on, and the
message of a fault. Of seeds 1 to 10,000 of slices 3 and 4, only the
program of seed 4088 of slice 4 changes, at the payload of an exit, and
the checker accepts it (slices 1 and 2 are unchanged, 600 seeds of each,
text for text). `the_checker_accepts_generated_programs_with_tasks`
(`v2/tests/harness.rs`) has seed 4088, and fails without the change (its
program changed with RG14, and still does). A
discharge itself consumes a name without ending the loans on it. In those
20,000 programs a discharge consumes a lent name five times, each time
just before an exit, after which the holder is not mentioned. A change
that ended the loans there changed no program, so it was not kept: a
discharge before a loop, an `await` or a statement that may fault, with a
holder mentioned after it, would be a defect of the same kind.

**RG14.** Found on 1 December by reading the grammar of the core against
`generate::TASK_CONSTRUCTS`, and closed: the generator captured the
outcome of a plain call only. The operation of `capture` may be `await f`
or `run f` (section 3; [W11] leaves out only `await next`), and the suite
runs both in files that the checker accepts and that compiled code runs.
Now an `await` or a `run` of a control whose outcome may be held (no
payload holds a borrow, [T6], and no parameter is `&~`) is captured in one
of sixteen places where it is written, as a source of randomness of its
own says (`Generator.captures`), and a decision on `outcome` takes it
later, as for a plain call; the signature of a captured async control is
looked up among the async ones too (`Generator::captured_signature`;
without it the generator went round without end discharging the
outcome). Slices 1 to 3 are unchanged (600 seeds of each, text for text);
188 of the first 900 programs of slice 4 change, each of which has such a
capture: 116 capture an `await` and 80 a `run`. `TASK_CONSTRUCTS` has
`capture-await` and `capture-run`, and the test of 400 seeds asks for
them. Seeds 1 to 900: none of the 106,293 runs is stuck or differs from
the erased semantics, and the checker accepts 896. Of the seeds that tests
and this review name for what they hold, the programs of seeds 2, 6, 10,
12, 63, 75, 427, 591, 635, 4088, 7174 and 7542 change. Checked again by
breaking the generator: seed 4088 holds RG13, seed 7252 RG11 (7174 and
7542 no longer do), seed 63 stops the generator without [TK5], and seed
635 holds the loans of a spawn in a loop where 427 no longer does, so the
checker test has 635 in place of 427. Seed 31, whose compiled runs a test
counts, is unchanged.

**RG15. Closed on 2 December 2026.** Found on 2 December 2026, when the crate came to provide
the bulk operations `split_off`, `append` and `pop_first` (section 6.6 of
the core, the author's choice of the same day; oracle section 16.16): the
generator of slice 2 draws `push`, `pop`, `take` and the operations on maps
but none of the three, so no generated program, mutant or compiled campaign
holds them. They are held by the rule file `op_bulk.core`, the checked file
`checked_bulk.core` and the prelude test. Writing them into the generator
changes the programs of slices 2 to 4, and with them the explained mutants
of `tests/audit/` and the reference files of the full gate.
Closed the same day. One time in two `append` takes the place of a `push`,
`split_off` that of a `pop` and `pop_first` that of an operation on a map
that may be written, by a draw from a source of randomness of its own
(`Generator.bulk`), with what the conditions of the prelude say of the
lengths and `⊥` on an alternative that they exclude
(`append_op`, `split_off_op`, `pop_first_op` in
`v2/src/generate/valid/data.rs`). A program that writes none is the program
it was, text for text: of seeds 1 to 10,000, 479 programs of slice 2 change,
636 of slice 3 and 896 of slice 4, each with one of the three, and the 600
programs of slice 1 compared are unchanged. `generate::DATA_CONSTRUCTS` has
`split-off`, `append` and `pop-first` (59), so the harness tests of slices
2 to 4, which ask for every construct, hold the finding: of their first 300
programs, 3, 2 and 5 split a vector, 7, 7 and 11 append one and 7, 14 and
20 take the first entry of a map, in slices 2, 3 and 4. Over seeds 1 to 900
no run is stuck and none differs from the erased semantics; the checker
accepts 900, 900 and 899 programs (seed 376 of slice 4 is RC35, as before).
The 1,818 changed programs beyond seed 900 are each accepted with no stuck
run, so seeds 1 to 10,000 of every slice still have none. Natively, seeds 1
to 300 give 23,512, 25,656 and 40,432 compiled runs that end as the
oracle's, with no difference; the 136 findings of slice 4 are refusals of
the backend (a fault, a termination or a supervision in the owner of a set,
or a member that faults), in 34 programs, of the kinds of the 132 in 33
programs before. The mutants of the 10 changed programs among seeds 1 to 40
are 4,836: each of the 513 with a stuck run is rejected. The program of
seed 50 of slice 4, which the checker test of the tasks holds for [TK3],
changed, and still holds it: with either of the two defects of the
generator that it stands for, the checker refuses it by [L3] and 27 of its
runs are stuck by [B1]. The audit was drawn again for every slice (section
3).

The review's own run over 200 seeds, 9,800 mutants and 200 free programs at
both `usize` widths found no program that the checker accepts and the oracle
leaves stuck. On one shape that shows little. All 52 controls of
`v2/tests/slice1` to `slice3` that have a stuck run are rejected by the
checker.

**RG16. Closed on 4 December 2026.** When asked for a box, the differential
harness supplied integer zero. This gave a value to a recursive type with
no finite inhabitant and prevented a comparison for a boxed variant.
Entry arguments and host replies now draw the type inside each box
([E-Box]). The sampler bounds repeated boxed types across the branches
of one draw, including draws inside an outcome. A draw can return no
value. In `v2/tests/boxed_host.rs`,
`boxed_entries_and_extern_results_contain_finite_values_of_the_declared_type`
runs entries with host-supplied and harness-supplied trees in both
interpreters, checking their constructors to the final leaf.
`a_box_cycle_without_a_leaf_supplies_no_entry` checks the refusal for a
recursive variant and a declared outcome. Both tests fail on the old host.

**RG17. Open since 8 December 2026, closed on 9 December (found by
Claude).** No generated run made a map of more than four entries, so no
campaign built the counted B+tree of the native harness (oracle section
16.45): the seeded hosts drew maps of at most two entries, and a generated
program adds few keys. The native campaigns of slices 2 to 5 (seeds 1 to
300 each) gave their reports byte for byte as before the trees, the counts
of allocations included. First part, 9 December: one map in three that a
seeded host or an entry draws has from 3 to 24 entries more, drawn from a
source of its own taken from a copy of theirs, so that every other value
of a run is as it was; and the harness gives such a map as a tree where
its number of entries is odd and as a sorted array longer than a leaf
where it is even, as a C host gives one. The native campaigns of seeds 1
to 300 give 604, 790, 2,136 and 2,092 compiled runs of slices 2 to 5 a map
past a leaf, 264, 342, 1,010 and 836 of them a tree, and every compiled
run ends as the oracle's (oracle section 16.45 has the table). Held by
`a_map_draws_its_larger_part_from_a_source_of_its_own_rg17` and
`compiled_runs_of_a_generated_program_with_tasks_replay_the_hosts_choices`
(`tests/harness.rs`, which count the long maps and the trees) and by the
fifteen runs of given maps in `checked_map_tree.core`; six breaks of the
repair (no tree given, the host's storage asked, its storage never the
program's again, trees of an even count, the larger part drawn from the
host's source, no larger maps) each fail one of them. Second part, the same
day: generated runs seldom changed a tree, and none removed from one. A
build that ends a run where it reaches an operation of the tree, run on
the 39 programs of slice 2 among seeds 1 to 300 whose runs are given a
map past a leaf, found seeks by position in 7 of them and lookups in 4,
and no insert into a tree, no array that an insert makes a tree, no
remove, rebalance, `pop_first` or clone of a tree (in slices 3 to 5,
seeds 1 to 100, 73 such programs: inserts into a tree in 2, a
`pop_first` of one in 1, a clone in 1, no remove nor rebalance): the
generator wrote the operations that change a map only on a map that a
program binds to a name of its own, and those are small. So a count not
kept by an insert, a share of leaves that does nothing and a finger kept
after a remove, each of which a test of `checked_map_tree.core` sees,
gave the native campaign of slice 2 no finding. Now one program of slice
5 in two (`Generator.changes`, from a source of its own taken from a copy
of the generator's, so that the programs of slices 1 to 4 and the other
programs of slice 5 are as they were: 600 seeds of each slice compared
text for text) binds a copy of a map, one that the run may have been
given where there is one, and changes it one to four times, an insert
first, then inserts, removals of keys that `entry_at` found, `pop_first`
and seeks (`generate/valid/changes.rs`); where an extern control with an
effect takes a map of its type, the copy is given to it, whose event
then shows it. And the harness checks the shape of a tree where it
releases one, as where it prints one, so that a tree that a change left
of another shape ends the run though nothing shows it (oracle section
16.45). Of seeds 1 to 600 of slice 5, 68 programs change; all are
accepted, and their compiled runs end as the oracle's; 28 of them have
runs given a map past a leaf (672 compiled runs, 272 of them a tree). The
build that ends a run at an operation finds, in those 28, inserts into a
tree in 7, arrays that an insert makes trees in 4, removals from a tree
in 4, rebalances in 4, a `pop_first` of a tree in 2 and clones of a tree
in 7. Run on their compiled runs, the count not kept gives 12 findings in
4 programs and the share that does nothing 2 in 1 (seed 426, where only
the check of the shape at the release sees it). The finger kept after a
remove gives none in them: it misleads only a seek of a position in its
leaf after a removal before that leaf, and only where the run shows what
the seek found. A check written for it (the least key removed between two
seeks of one position, the histories on which the keys differ marked by
an event or ended) caught it in none of these programs, and with it the
68 programs needed 34,227,181 nodes of diagrams, so it was left out; that
defect is seen by `checked_map_tree.core` alone. The changes multiply the nodes of the
checker's diagrams in the 68 programs by 2.6 (1,553,969 to 4,117,502;
seed 414 the most, 265,410 to 761,238). Held by
`generated_runs_change_copies_of_maps_that_are_trees_rg17` (seeds 426 and
869, natively; the count not kept and the share that does nothing each
fail it), the construct `remove-found-key` of the slice 5 tests in
`tests/harness.rs`, and the two runs of `unseen` in
`checked_map_tree.core`, which show only a length. Breaks of the repair
each fail one of them: no program that changes a map, and the key that
`entry_at` found passed to `remove` as the borrow itself, fail the three
tests of slice 5 in `tests/harness.rs`; a share that does nothing fails the
test of `checked_map_tree.core` with the check at the release and without
it, and gives seed 426 two findings with it and none without. Since
15 December 2026 the test reads seed 1009 where it read seed 426, whose
program gained cells in the place of its copy of a map (oracle section
16.223). Of the first 3,000 programs 133 remove a found key from a copy
of a map, and seed 1009 is the one whose runs see the share that does
nothing: 2 findings with it, and 4 with the count not kept, each a tree
that the check of the shape refuses at the release. Both breaks fail
the test as before. Since 17 December 2026 the test reads seed 3930
where it read seed 1009, whose program gained an episode of `await
first` before its copy (oracle section 16.239), which it changes under a
condition since: neither break gave its campaign a finding any more,
though the tests of compiled maps (oracle sections 16.45 and 16.46)
still failed with each. Of the first 10,000 programs, 388 remove a key
from a copy of a map, and the campaigns of three of them see both breaks
(3930, 4127 and 4343); seed 3930, the one of the three that has no cell,
promise or form, gives 2 findings with each, a tree that the check of
the shape refuses. Both breaks fail the test again.

**RG18. An undecided mutation could count as a checker rejection.** Found on
11 December 2026 while replaying the arithmetic example of RC50. The same
old checker produced a timeout finding on a slower run and a counted [J6]
on a faster run. The harness counted the latter among semantic rejections
and, when the oracle was stuck, among rejected stuck mutants. Thus a change
of wall time could make an unanswered question disappear from the findings.

The harness now recognizes the structured [J6] clause on receipt. A limit
has its own count, produces a finding containing the original mutant and
the diagnostic, and retains the concrete stuck input when one was observed.
The replay header names its slice, seed, fuel, timeout and mutation flags.
It cannot satisfy an expected semantic refusal site. In an audit draw, a
counted limit records the seed, mutant index and source.

With a sixty-second deadline on slice 5 seed 4, both solvers tried 257
mutants and accepted 154. The old solver gave 71 semantic rejections and a
limit finding, and the corrected solver gave 72 semantic rejections and no
findings. Their stuck-rejection counts were 64 and 65. The new finding
retains a real 32-bit run of `g1(-32768,-2147483638)` stuck at [X7].
Held by `a_counted_limit_retains_the_mutant_and_its_stuck_run_without_a_rejection`
in `v2/src/fuzz.rs`. Closed on 11 December 2026 (oracle section 16.90).

**RG19. The audit counted an internal checker failure as a rejection.**
Found and closed on 11 December 2026. A caught panic, a failed checked
model [M1] or a compiler-generated certificate refused by the kernel [V1]
could increase the audit's semantic rejection count. Injecting each at
seed 4, mutation 174, reproduced an incorrect successful CLI exit. The
corrected CLI returns status 1 and retains the original source and the
diagnostic beside it. Later valid draws keep their original place.
Held by `internal_errors_do_not_count_as_rejections_or_displace_the_accepted_sample`
and the [old/current CLI comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48761228009).
The normal draw still gives a genuine semantic rejection (oracle section
16.106).

**RG20. The harness gave a run the number 0 for every cell.** Found and
closed on 15 December 2026, with the first generated programs that
declare a control with a cell among its parameters (oracle section
16.223). `host::ValueDraw::value` draws the arguments of an entry and the
answers of a host by their types. It had no arm for `cell⟨τ⟩`, and its
last arm gave the integer 0 for every type without one. So a cell of a
vector was given 0, which is no vector, and each such run was no
execution, which the campaign reports; a cell of a number held 0 in every
run, which is a value of its type and was never drawn. A build with the
arm as it was gives each of the ten programs with cells among seeds 1 to
40 of slice 5 (15, 16, 18, 19, 21, 30, 32, 33, 39 and 40) 36 findings,
all of the kind `host` and all of the control `append_shared`, whose
parameter is a `&cell⟨[τ]⟩`: `append_shared(0, 6)` ends `not-an-execution:
(0, 6) are not arguments of append_shared`. Seed 17, which has no cell,
has none. A cell is now drawn as a value of what it holds ([E-Cell]), and
the match names every type that the last arm is for, so that a type
added to the core does not fall into it unseen. Held by
`a_run_is_given_cells_that_hold_values_of_their_types_rg20`
(`v2/tests/generated_cells.rs`): 24 runs of a control that takes a
`&cell⟨[u32]⟩` and a `cell⟨u32⟩` are given vectors, some with elements,
and numbers other than 0. An arm that gives a cell the number 0 fails
it. The ten programs have no finding now, and the 225 programs with
cells among the first 900 have none in 68,466 runs.

**RG21. A run showed nothing of what it leaves behind a borrowed
argument.** Found on 15 December 2026 by the audit of slice 5, while the
generator was taught to write cells (oracle section 16.223), and closed
the same day in the three steps below. What two
runs are compared by is the end and the events of each
(`differential::differ`, and the same for a compiled run). The place that
the harness makes for a borrowed argument of an entry is released after
the run and never read. So two controls that differ only in what they
write through an exclusive borrow parameter, or through the opening of a
cell that they are lent, are the same control to every run that enters
them:

```
control writes(a : &~u32, n : u32)
    ⊢ a < 1000 ∧ n < 1000
    ■ { ok {} }
    ⊤ ▷ a ← a + n
    ⊤ ▷ ■ ok {}

control writes_nothing(a : &~u32, n : u32)
    ⊢ a < 1000 ∧ n < 1000
    ■ { ok {} }
    ⊤ ▷ ■ ok {}

//! run writes(3, 4) => done ok {}
//! run writes_nothing(3, 4) => done ok {}
```

`vn2 test` on that file prints `1 files, 2 runs, 2 of them compared with
the erased semantics, 0 failures`, and a directive has no way to say what
`a` holds after its run. Three things rest on an observation, and each
has the blind spot. The differential harness: the oracle and the erased
semantics, or the oracle and compiled code, may write different values
behind a borrowed argument of an entry and agree on every run, unless
another control of the program calls that one, reads the place afterwards
and shows it. The mutants: one that changes only such a write has no
stuck run and no differing run, so the campaign counts it accepted with
none found. The audit: it classes such a mutant by its runs, and finds it
equivalent.

It was found so. The first draft of the four controls that a program
with cells declares gave back nothing, and the audit drew the mutant of
seed 21 that removes the push of `append_shared`: it differed on none of
its 3,072 runs. (That draw was replaced by the one in the repository, and
its file was not kept; the two controls above can be run again.) The four
controls now give back what they wrote, the contents after the write or
the length after the push, so that their own runs show it. That repairs
those four and nothing else.

Not looked at: which generated controls of slices 3 to 5 write through an
exclusive borrow parameter and show nothing of the write, how many of the
runs of the campaigns enter such a control, and whether any of the 300
explained mutants of slices 3 to 5 (`v2/tests/audit/`) is called
equivalent for this reason alone. To close it, the observation of a run
holds what stands behind each borrowed argument of the entry when the
run ends, in the oracle, in the erased semantics, in the directives of
the test files and in the native harness, and the audits are drawn again
with it.

First step, the same day (oracle section 16.224). The core says what an
argument of a borrow type is, a borrow of a place of its own, and counts
what stands in those places among the observation of an execution that
ends `done` or `faulted` (sections 6.11 and 8). The oracle and the
erased semantics record it (`Run.left`), `differential::differ` compares
it, and a directive states it with `leaves (v̄)`; a directive without the
clause states that each place is left as it was given. The two controls
above are told apart: `run writes(3, 4) => done ok {}` fails with `leaves
(7), expected (3)`. Of the 2,465 runs that the conformance suite had, 86
have a borrow among the arguments of their entry and none leaves a place
changed: every write through a borrow was shown by a control around it.
Thirteen directives of five other tests ran a control that writes behind
its argument and said nothing of it, five reference examples of the
borrows among them, and each has its clause now. Of the runs of the
first forty generated programs that end `done` or `faulted` with such a
borrow, 55 of 792 in slice 3 and 1,050 of 2,525 in slice 5 leave a place
changed, and the two semantics agree on each. Held by
`v2/tests/left_behind.rs`, `v2/tests/slice3/e_left_behind.core` and the
module test of `differential.rs`; each of 28 breaks fails one of them.

Second step, the same day (oracle section 16.225). The native harness
writes `LEFT n (v̄)` after the end of a run that ends `done` or
`faulted`, what stands in each place that the run was lent, and a
compiled run is held to a list (`NativeRunSpec::leaves`): that of its
directive, or that of the oracle's run, which the campaigns and the
helpers of the backend tests give it. A compiled run that leaves another
list ends `undefined`, so every comparison of its end with the oracle's
holds it. Of the two controls above, the compiled run of `writes(3, 4)`
under the directive without `leaves` ends `undefined: the run ended as
`done ok {}` and leaves (7) behind its borrowed arguments, where (3) is
to be left`. The step found RB33 (section 7): the harness freed nothing
of what stands behind the borrows of a view argument. Held by
`v2/tests/left_behind_native.rs`. Left for the third step: the audits
compared a mutant with its program by the end and the events
(`audit.rs`), and the 300 explained mutants of slices 3 to 5 had not
been drawn again.

Third step, the same day (oracle section 16.226), which closes the
finding. The audit counts a run of a mutant as differing from the
program's also where it ends `done` or `faulted` and leaves another list
behind its borrowed arguments (`audit::sample_with`). For each kept
mutant it counts the runs that are lent a place, those of them that
leave another list than the program's run, and those of the latter that
have the program's end and events (`Sampled.lent`, `leave_otherwise`,
`leave_alone`); the line of a mutant names the last, and `vn2 audit`
prints the sums after the line of the draw. In the module test, each
accepted mutant of a write that its control gives back nothing of (`a ←
a + 2`, then `■ ok {7}`) has runs that differ from the program's in what
they leave alone, after a fault as at `done`: before this step it had
none that differ. The draws of the five slices were run again. Those of
slices 1 and 2 are the same bytes, and in those of slices 3 to 5 every
mutant has the runs and the differing runs it had. Of the 80,352 runs of
the 100 mutants of slice 3, 37,648 end `done` or `faulted` with a borrow
among the arguments of their entry, and none leaves another list than
the program's run; of the 112,384 of slice 4, 43,008 and none; of the
219,296 of slice 5, 78,336 and 192, each of which ends otherwise or has
other events as well. So none of the 300 explained mutants is called
equivalent because the audit could not see what its runs leave, no
explanation changed, and the heads of the three files give the counts.
Held by the module test of `audit.rs`
(`a_mutant_that_changes_only_what_a_run_leaves_differs_from_its_program`)
and by `the_audit_says_what_the_runs_of_its_mutants_leave` and
`the_command_prints_what_the_runs_of_its_mutants_leave` in
`v2/tests/audit.rs`; each of 15 breaks fails one of them, one of them
since the module test holds the line of the sums for every draw it
makes.

Of what the finding recorded as not looked at, the third question is
answered so. The other two (which generated controls write behind a
borrowed parameter and show nothing of the write, and how many runs
enter one) were not counted, and are no longer questions of what the
evidence missed: since the first two steps the campaigns compare the
places of every run between the two semantics, and with compiled code
where a campaign compiles, and the hosted campaigns of the second step
had no finding (in the wide campaign of slice 5, 623,005 runs end `done`
or `faulted` with a borrow among the arguments of their entry and
259,398 of them leave a place changed). **Not done:** what the generated
runs leave was compared between the semantics, with compiled code and
between a mutant and its program, and looked at by nobody for whether it
is what the program should leave.

**RG22. The mutants of a campaign were made of a tree that was not the
program it read.** Found and closed on 16 December 2026, while the
generator was taught to write promises (oracle section 16.232). A
campaign prints the tree that the generator wrote, reads the text back,
asks that it print the same, and resolves, runs and checks what it read
(`fuzz::one_of`); but it makes the mutants of the generator's tree
(`mutate(&tree)`) and resolves each as a tree. Nothing asked that the
generator's tree be the tree that its text reads back to. The first
draft of the generator wrote `await next(u)` as an `await` of an
operation named `next` with the set as its operand, which prints as the
reader's form does (`CallMode::AwaitNext`, with the set as its
operation). The text resolved and was checked and run; the tree did not
resolve (`next` is not a control, [C1]), and neither did any mutant of
it. So every mutant of such a program was counted as refused by
`resolve`, with no finding: all 334 of seed 3 of slice 5. A tree that
resolved to another program than its text would have been worse: its
mutants, accepted or rejected, would have been mutants of a program
that no run and no check had seen. The campaign now asks that the
generated tree have the shape of the tree that its text reads back to,
which is the same tree but for the line of each declaration and
statement, which the reader counts and the generator does not
(`fuzz::shape`), and a tree that has another is a finding of the kind
`reader`. Held by
`a_generated_tree_that_is_not_the_tree_its_text_reads_back_to_is_a_finding_rg22`
(`v2/src/fuzz.rs`): a program written by hand whose first `next` is
rewritten so prints as it did, does not resolve, has every mutant
refused, and its campaign has that finding and no run, where the
program as written has runs and no finding; and a generated program and
its reading differ in their lines alone. The 50,000 programs of seeds 1
to 10,000 of the five slices, the seeds of every campaign, each have the
shape of their reading. The audits make their mutants of the generated
tree as well, run a program and its mutant as their trees resolve, and
check the text of the mutant; the programs of their seeds are among those
50,000.

**RG23. No run of a generated program had a fault of the host.** *Closed 26 December
2026.* Found on 25 December 2026 in a sample of refused policies: `e1 ▸ fault → ⊥`
was never broken where `e1` is an operation of the host that `faults`. The generator
declares such operations in a fifth to a third of the programs of slices 2 to 5, and the
host that draws the answers (`host::Seeded`) completed every call. So no campaign had
compared the oracle with the erased semantics or with compiled code on such a fault, nor
held the checker to one. Tests by hand do (`checked_host_fault_run.core` and
`checked_host_fault_await.core` in `v2/tests/slice4`, `v2/tests/backend_slice4.rs`), and `fault`
statements are generated. `Seeded::faulting` faults at one call in four of such an operation, and the
campaign of policies uses it (`a_fault_of_the_host_breaks_a_policy`,
`v2/tests/generated_policies.rs`). Since 26 December every host of a generated program does
(`fuzz::host_of`): in the campaigns, for their mutants, in compiled code and in the audits. The
twenty campaigns have 36,531 runs of the oracle with such a fault, 1,092 compiled ones, and no finding
(oracle, section 16.676). `an_operation_of_the_host_faults_in_the_campaigns_rg23` and
`an_operation_of_the_host_faults_in_the_compiled_runs_rg23` (`v2/tests/harness.rs`) hold it.

## 5. Checker (`check.rs`, `facts.rs`, `kernel.rs`, `bdd.rs`)

Each program below is accepted by `vn2 check` and stuck in the oracle.

**RC1. Loop entry does not rename an outer name that is written through a
borrow or view bound inside the loop body** (`check.rs:1706-1764`,
`2754-2770`, `4162-4172`). **(reproduced)** The checker reports 9 validated
certificates for this program, and the oracle is stuck with
`X7 E-Arith: 255 + 1 = 256 is not a value of u8`:

```text
control c() ■ { r {v : u8} }
⊤ ▷ ~x : u8 := 0
⊤ ▷ s : ↻ l() {
    ⊤ ▷ p : &~u8 := &~x
    ⊤ ▷ p ← p + 1
    ⊤ ▷ ↑ l()
}
```

The same defect gives an index out of bounds and a failed precondition of a
call.

Closed on 24 November. At the entry of a loop the checker renamed what the
body assigns, the operands of its calls that lend exclusively, and the
roots of the loans recorded by then; a borrow bound in the body has no loan
recorded when the loop is entered, so the name it writes kept its facts on
every turn. [I9] reads what a body changes off its text: the places it
lends exclusively, wherever the borrow stands. `collect_modified_vars`
(`check.rs`) now takes them from binds, assignments, the arguments of `↑`,
of a nested loop, of a supervised boundary and of a spawn, and the payloads
of `□` and `■`. The contingency of a lexical boundary had no such defect:
what it takes into its care is the value at the entry of the boundary.

**RC2. `capture` of a built-in that changes a shape leaves the facts about
its `&~` operand in place** (`check.rs:3639-3647`). **(reproduced)** Accepted
with 9 validated certificates; stuck with
`X7 E-Index: index 1 is out of bounds for length 1`:

```text
control c() ■ { r {n : u32} }
⊤ ▷ ~v : [u32] := [10, 20]
⊤ ▷ o := capture pop(&~v)
⊤ ▷ d : Δ outcome(▾o) ▸ item {x} │ empty {}
⊤ ▷ ■ r {v[1]}
```

**RC3.** The facts of a capture ([I12]) survive a new assignment to the
outcome variable (`check.rs:3671`, `3882-3892`).

**RC4. The contingency of a lexical boundary is checked against ownership as
it was at the entry of the boundary** (`check.rs:4444-4458`). A value that
B₁ moved before its fault is used in the contingency: `X2 E-Var`
**(reproduced)**; with a resource, `X5 E-Scope`.

**RC5.** A `must` value that `contingency [c]` captures is not checked on the
normal completion of B₁ (`check.rs:4403-4414`). Whether the checker or the
oracle is wrong is open.

**RC6.** A call that can fault inside the contingency of a named boundary is
accepted (`check.rs:5023`, `4707-4717`): `X8 E-Unwind`. Whether the checker
or the oracle is wrong is open.

**RC7.** A move mark in a read position, `len(▾v)`, moves in the oracle and
is a read in the checker (`check.rs:2267-2273`). `resolve` should probably
refuse the form.

**RC8.** The [A9] interval of a field of a nested constructor
(`check.rs:383-396`). Contrived.

Where the code departs from the [fact logic](facts.md):

**RC9. The kernel does not check that an instance is an instance ([V2]).**
It compares the clause label with a list of ten strings
(`kernel.rs:142-150`). A certificate whose query is true and whose one
instance is `[A1] := FALSE` validates. All reasoning about congruence,
constructors, updates and products reaches the kernel this way. The steps of
a lemma are checked properly.

**RC10.** The kernel is not independent and is not told the goal ([V1]). It
imports `Row`, `div_floor`, `complement` and `combine` from `facts` and
recomputes on a copy of the search's own diagram (`kernel.rs:11`, `159`).

**RC11. Not every entailment is validated.** `is_feasible`
(`check.rs:2000-2013`) trusts a `Proved` that no kernel saw, and it decides
whether errors of [O3], [O3a], [O4], [F3] and [F5] are reported.
**(reproduced)** In this program the decision on `read` has no `uses io` to
stand on; it is accepted because its history is infeasible, and no
certificate for that is listed:

```text
extern control read(port : u32) ■ { value {v : u32} │ closed } uses io
control c(a : u8) ■ { r }
⊤ ▷ t : ? a > 255
t.true ▷ d : Δ read(1) ▸ value {v} │ closed
⊤ ▷ ■ r
```

**RC12. The procedure is not exact on integers, and it gives up by
panicking.** It is Fourier–Motzkin elimination with rounding by the greatest
common divisor, without a split, without an Omega step and without a bound.
`Decision` has only `Proved` and `Refuted`. **(reproduced)** The precondition
below has rational solutions and no integer one, so `⊥` is unreachable; the
checker panics at `facts.rs:1775`. Decision Q7 allows a proof to be given up
only as a counted limit.

```text
control c(x : i32, y : i32) ⊢ 11 * x + 13 * y ≥ 27 ∧ 11 * x + 13 * y ≤ 45 ∧ 7 * x - 9 * y ≥ -10 ∧ 7 * x - 9 * y ≤ 4 ■ { r }
⊤ ▷ ⊥
```

**RC13.** The text of a certificate ([V5]) is counts only. A second checker
cannot read it.

**RC14.** The terminators that [F5] allows in a contingency are not enforced.

**RC15.** Tampering with a certificate is tested on lemma steps only. No test
compares the checker with the oracle for slices 2 and 3. (Closed: section 9.)

**RC16.** The checker did not finish on the expansion of one generated
program in 63 seconds of processor time. `check_body_inner` is one function
of 1,582 lines. (Both are closed: section 9.)

**RC17. The type of an element that only a frame instance speaks of was
guessed.** Found on 23 November, while the kernel's matcher was written. For
an update `t[i ↦ e]` and an index `j`, the instance of [A6] speaks of `t[j]`.
The search gave that term the element type of another vector on which `j` is
an index, when the sorts of the two vectors were equal or when one of them was
not known to the solver, and with the type its range. An element of a vector
of `u32` could so be given the range of `u8`. No wrong acceptance was
reproduced.

Closed in two steps. Since 23 November neither the search nor the kernel
gives a range to a term that the checker did not write. That left the
element without the range that [A1] gives it, and the record said that a
proof could be lost. None can: the term stands only as a side of the
equalities that instances of [A6] and [S5] conclude, so a model says of it
only which other elements it equals, and an element that the program
mentions has its range (section 8 of the [fact logic](facts.md)). On 24
November the same examination found one term for a literal at every type:
`[]` of `[u8]` and `[]` of `[label]` were one term, as were `∅` at two
types and `[1, 0]` beside `[true, false]`, so that a value of one type was
the same number as a value of another. The names of two such values have
their sorts and the search pairs elements of one sort only, and no wrong
acceptance was reproduced. A literal term has its type now, and every term
one sort.

**RC18.** Found on 23 November by the comparison of the kernel with the
search. For two constructor terms of one struct that differ in the number of
arguments, the search concluded from the equality of the arguments they share
that the terms are equal. A program that resolves has no such terms.

**RC19. A check was not the same from run to run.** Found on 23 November,
when the work of the search was first measured by counts. The checker kept
the names that a loop changes, and other sets of names, in hash tables, and
numbered the terms of a body in the order in which a table gave them. The
certificate text of one program then differed between two runs of one
binary, against [J6], which names the order of a hash table. No answer was
seen to differ. The count of steps of a query differed, and with it whether
a query near the limit reaches it.

Held up under attack: the arithmetic of slice 1 at the bounds of every type
and at both `usize` widths, loops and invariants, mutable names in branches
and effects; in slice 2, leaks at `↑`, `□` and `■`, overwriting a `must`
value, [F1] and [F2]; in slice 3, the loan rules, where 25 programs that are
stuck with X4 were all rejected.

**RC20.** Found on 23 November while the fault boundaries of the oracle
were requalified: the checker refuses by [F3] a named boundary that
supervises another whose body has an effect. A boundary declares no effects;
those of both bodies count toward the control that supervises.

**RC21.** Found on 23 November by the first programs of the generator of
slice 2. The checker gave the statements of a contingency every history of
the boundary. So it refused `⊥` in the contingency of work that cannot
fault, which no execution runs (`falls_off` of
`v2/tests/slice2/lexical_boundaries.core` is such a control; the suite ran
that file in the oracle only), and it knew in a contingency nothing of the
histories on which the work faults.

**RC22.** Found on 23 November by `vn2 fuzz --slice 2`: one of the first 300
programs (80 lines, no run of it stuck) got no answer from the checker in
two minutes. The generators of the days after gave four more: one that got
no answer either and whose check held 800 megabytes after five seconds, one
with faults and boundaries, one with a boundary in the work of another (65
lines, accepted after a minute in 275 theory checks with no tableau
exchanged), and one that the checker accepted after 27 seconds in which 136
theory checks wrote 81,786,060 entries of tableaus. With the generator of
24 November four of 900 programs got no answer in ten seconds. The five
programs are in `v2/tests/kernels/`.

Closed on 24 November. There were two defects, and a bound was missing.

The first was in the models of the search. `Solver::decide` conjoins a
premise or an instance where the model of a candidate fails it. The model
had the number zero for every constructor term that the candidate did not
speak of, and the theory check gave one number to all the terms of a sort
without arithmetic that no row kept apart. Two constructor terms with
different arguments were then one value in the model. That fails the
instance of [A4] which says that equal terms have equal arguments, and the
search conjoined it for every two such terms. Each brings the disequality
of two numbers, which the diagram holds as a choice of their order, and
the lemmas refute the orders one at a time. On the smallest program the
formula of one question passed 540,000 nodes, and the check held 1.3
gigabytes after twelve seconds. A model now gives a content one number
(`v2/src/facts/completion.rs`; section 7 of the
[fact logic](facts.md) says what a model of the crate is). The four
programs are checked in 115 to 327 theory checks, and the diagrams of all
their questions together hold 26,819 to 52,049 nodes.

The second was in the theory check. One candidate of
`kernels/exchanges.core` has no model, and the splits went on with it for
26,213 tableaus before the Omega test refuted it in seven splinters. The
test is now asked as soon as a search without a turn has found nothing,
and the splits take turns after it. A search for a model is made after
every round of rounded sums as well: a round has several times the rows of
the round before (7,298 rows from 25 on one candidate of the data kernel),
and a model that the first search missed is found with the rows of one
round. The program takes 8,845,759 entries.

The bound: nothing limited a diagram. A node that the diagram of a
question grows by is now a step of [J6], and the nodes are a count that
`vn2 check --counts` prints.

**RC23.** Found on 23 November by probes for the generator of captured
outcomes. [I12] of the fact logic gives a decision on a captured outcome the
conditions of the captured operation, over fresh names for the arguments
where the capture is not visible. The checker added the conditions only
where it had seen the capture. Of an outcome that arrived as a parameter of
a control or of a loop, or as the payload of a loop, it knew nothing, and
refused programs that are valid. It accepted nothing false by this.

**RC24.** Found on 24 November by `vn2 fuzz --slice 2` (seed 781 of the
programs with boundaries in the work of boundaries), and closed. A name
with a single binder that is bound to a constant expression is a constant
expression ([I3]), and a product with a constant is a linear term. The
checker lost that of a name which a boundary takes into its care: in the
contingency it knew the value of the name and did not hold the name for a
constant, so `v mod 3 * (v mod 5) = v` with `v` bound to 1 was not decided
and `⊥` on its false side was refused. The care list binds nothing, and
[I3] of the fact logic says so now. The checker refused a valid program by
this and accepted nothing false.

**RC25.** Found on 24 November, and closed. A counterexample printed a
number for every name in scope, also for a name of a struct, a string, a
vector or another data type, which has none: the number is the one the
model of the search gives the term, zero before RC22 was closed and a
number above 2⁹⁵ since. The report leaves such a name out now and gives
its length where the model has one, as `len(v) = 1` ([M2], [M7]).

**RC26. The checker knows the constructor of a variant value only from a
decision, and no struct without fields.** Found on 24 November, when the
axioms of the data were written as statements of a program and held against
the oracle (`v2/tests/slice2/facts_data.core`). [A5] says that `t is c`
holds for exactly one constructor `c` of the type of `t`, and that then
`t = V.c {ū}` for some `ū`. [A4] says `t = S {t.x₁, …, t.xₙ}`, which for a
struct without fields is `t = S {}`. [J1] has both in the base logic, so
both are entailed of every value. The crate has the first only as the fact
that a decision adds on each of its alternatives ([I11]), and the second
only as an instance for two values whose fields the checker wrote, of which
a struct without fields has none. Three statements that every run finds
true are refused:

```text
copy struct unit {}
copy variant one {only}
copy variant color {red │ green │ blue}

control one_value(u : unit, w : unit)
    ■ { ok {} }
    ⊤ ▷ ⊢ u = w
    ⊤ ▷ ■ ok {}

control one_constructor(t : one, u : one)
    ■ { ok {} }
    ⊤ ▷ ⊢ t = u
    ⊤ ▷ ■ ok {}

control one_of_its_constructors(c : color)
    ■ { ok {} }
    ⊤ ▷ ⊢ c = color.red ∨ c = color.green ∨ c = color.blue
    ⊤ ▷ ■ ok {}
```

The crate proves less than [J1] entails, which [J5] does not allow; it
accepts nothing wrong. After a decision on `c` each of the three is
proved. Open, and a choice: the crate gets an instance for every term of a
variant type, with a term for each field of each constructor, and writes
the fields of every struct value, at a cost in terms for every program
with data; or [J1] and [J3] say that the logic knows the constructor of a
value from a decision, which section 11 of the fact logic lists among the
ways to state a missing fact.

**RC27.** Found on 24 November by the checker against the rule files of
the borrows, and closed. An assignment through a name of exclusive borrow
type that a bind or an operation had moved was accepted with validated
certificates; the oracle is stuck with `X2 E-Var` (`old_name_is_moved` in
`v2/tests/slice3/b4_moves_and_scopes.core`):

```text
control c() ■ { ok {v : u32} }
⊤ ▷ ~x : u32 := 1
⊤ ▷ r : &~u32 := &~x
⊤ ▷ q : &~u32 := r
⊤ ▷ r ← 4
⊤ ▷ ■ ok {x}
```

A read of `r` was refused by [O2]; the assignment through it wrote the
place without asking whether the name was there. [E-Assign] reads a name
of borrow type through which it writes as [E-Var] does, and
`check_assign` asks [O2] of it now, as `check_assign_place` does of a
root.

**RC28.** Found on 24 November by the clause tests of the loans, and
closed. The checker evaluated the arguments of a function applied in an
operand with an empty set of the borrows the statement holds for its
command, so a read of a name that an earlier operand lends exclusively was
accepted with validated certificates; the oracle is stuck with `X4 B1` when
the callee writes through the borrow that the read ended:

```text
control two(a : &~u32, b : u32) ■ { done {} }
⊤ ▷ a ← b
⊤ ▷ ■ done {}
function id(v : u32) : u32 := v
control c() ■ { ok {v : u32} }
⊤ ▷ ~x : u32 := 1
⊤ ▷ r : &~u32 := &~x
⊤ ▷ d : Δ two(r, id(x)) ▸ done {}
⊤ ▷ ■ ok {x}
```

`two(r, x)` was refused by [L3]; `id(x)` hid the read. The arguments of the
function are checked with the borrows of the statement now, and the borrows
they make themselves are dropped after the function (`eval_loan_expr`,
`Expr::Call`).

**RC29.** Found with RC28, and closed. A borrow made in the operand of
`len` was held by the statement until its command, so the end of the scope
at an exit or a leave was a write while it was live, and `■ ok {len(&v)}`
was refused by [L3] although every run ends. `len` uses the borrow where it
is applied and its value carries none; `eval_loan_expr` drops the borrows
of the operand of `len`, `clone`, `trim`, `-` and `¬` after it. [L2] of the
core says so now.

**RC30.** Found on 24 November by the generator of slice 3 (two programs
of 900), and closed. At `recover ↑ ℓ` the checker took as live after the
restart every name that the body of the restarted loop did not bind itself,
so a name bound in a body within it, the work of a boundary around the one
that recovers, was live too. Where that name held a borrow from the payload
of a decision, the end of the scope of the value it borrows was a write
while the borrow was in use, and the program was refused by [L3], although
every run ends:

```text
extern control e0(p0 : &[u32]) ■ { high {r1 : &u32 ∈ p0} }
control nested() ■ { stop {} }
⊤ ▷ s3 : ↻ l4(~i5 : u16 := 0) {
    ⊤ ▷ t7 : ? i5 < 3
    t7.true ▷ i5 ← i5 + 1
    t7.true ▷ b28 : boundary {
        ⊤ ▷ h1 : [u32] := [1, 2]
        ⊤ ▷ d9 : Δ e0(&h1) ▸ high {v15}
        ⊤ ▷ b21 : boundary {
            ⊤ ▷ v16 : u32 := v15
            ⊤ ▷ fault "bad input"
        } contingency (m22 : string) {
            ⊤ ▷ recover ↑ l4
        }
        b21.done ▷ ⊥
        ⊤ ▷ □ stop {}
    } contingency (m29 : string) {
        ⊤ ▷ ⊥
    }
    t7.true ∧ b28.done ▷ ⊥
    t7.false ▷ □ stop {}
} ▸ stop {}
⊤ ▷ ■ stop {}
```

With the fault in the work of `b28` itself the program was accepted. The
next iteration binds every name of a body within the loop anew ([L2a]), as
the checker already said at the head of the loop; `compute_body_liveness`
asks `var_in_body_tree` of the restarted body now. A borrow that goes on
into the next iteration through a parameter of the loop does outlive the
scope of what it borrows, and is still refused.

**RC31.** Closed on 25 November. The checker used to refuse every spawn
that could lend to a member. It now attaches the borrow to the set on the
histories where the spawn runs. Ending the lender's scope or writing to it
while the set still holds the borrow is refused by [L3]. A shared or
exclusive loan may survive a loop iteration, including a spawn in an
earlier iteration of an inner loop. A borrow returned by `await next` can
outlive the set. The accepting and rejecting histories are exercised in
`v2/tests/checker_slice4.rs`. On the task rule files `shared_pool` and
`excl_pool` are accepted, and `race_write` is refused at the write. Section
18.3 of the oracle document gives the measurements and the arithmetic
correction to the positive fixture.

**RC32.** Found on 25 November with the checker of slice 4. It is for the
author and does not block. [TK4] asks that the payload of an `extern async
control` that a task awaits be fault-releasable, so that a task stopped
before it runs again can release it. The host completes an operation only
when no task of the run is ready ([E-Turn]). The task whose operation it
completed is then the only ready task, and it takes the next turn. That
turn ends at the task's next `await`, where [TK4] asks about every name in
scope; or at the task's end, where the payload of a producer is asked
about; or at a fault, where [F2] asks. A cancellation can make several
tasks ready at once, but only with `cancelled`, which has no payload
([W12]). So in a checked program no schedule stops a task that holds such a
payload. `awaits_fetch` in
`the_payload_of_an_awaited_extern_control_is_fault_releasable_tk4`
(`v2/tests/checker_slice4.rs`) is refused, and each of its runs ends.
Dropping the condition from [TK4] would make no checked program stuck; the
checker keeps it as the rules state it. The same reasoning took the
condition off a `run` of an extern control, since no task receives that
payload (core section 12, 25 November).
Closed on 1 December 2026 with the condition kept. The reasoning missed the
cancellation of the root: after the host completes a member's operation,
it may cancel the root's cancellable wait on the turn where the member is
ready, and the root may take that turn and fault, which stops the member
while it holds the payload. The oracle finds such a run stuck (X8 E-Stop),
and the checker without the condition accepts the program. The author had
chosen to drop the condition on the ground stated above, which was shown
false before the rule changed.

**RC33.** Found on 25 November while checking the field updates of a
spawn. An ordinary call takes a view constructed from exclusive borrows
of two fields of one record. Its callee sets the fields to 8 and 9.
Before the repair each update in the caller started from the same entry
record, so the second one restored the old logical value of the first field. With
initial fields 1 and 2, the checker proved the obligation that the first
field still equalled 1. The oracle reaches `X7 E-Oblige` there.

Before the repair `vn2 check` accepted this program with nine certificates.
Its run directive is checked by `vn2 test`.

```text
struct triple {a : u32, b : u32, c : u32}
view struct slots {one : &~u32, two : &~u32}

control update(s : slots) ■ { done {} }
    ⊤ ▷ s.one ← 8
    ⊤ ▷ s.two ← 9
    ⊤ ▷ ■ done {}

control start() ■ { ok {} }
    ⊤ ▷ ~t : triple := triple {1, 2, 3}
    ⊤ ▷ d : Δ update(slots {&~t.a, &~t.b}) ▸ done {}
    d.done ▷ ⊢ t.a = 1
    d.done ▷ ■ ok {}

//! run start() => stuck X7 E-Oblige
```

The same run gets stuck if `update` takes two separate `&~u32` parameters
and the caller passes `&~t.a` and `&~t.b` directly. Before the repair the
checker accepted that version with eleven certificates.

Closed on 25 November. Each exclusive operand now updates the root left
by the preceding operand. Both examples are refused at the assertion by
[P1]. Section 16.5 of the oracle document records the accepting and
rejecting tests, including named borrows and a captured call.

**RC34.** Found on 30 November by the generator of slice 4, and closed on
1 December. The count facts of a task set ([TK6]) made the diagram of
premises grow about tenfold with each `await next`. A control that spawns N − 1 members and
awaits the next member N times, with every alternative that the count
excludes written `⊥`, takes 7,190 nodes of diagrams for two decisions,
155,074 for three, 1,009,647 for four and 5,288,939 for five, over 40, 81,
171 and 401 theory checks with almost no splits; payloads change nothing.
With six, one question reaches the limit of [J6].
`v2/tests/open/rc34_count_diagram.core` was that control with six
decisions (the test below writes it now): its run ends `done` in the
oracle, and `vn2 check` answered "the compiler's
limit of 2000000 steps was reached before this was decided … [J6]". Seeds
75, 148 and 848 of `vn2 fuzz --slice 4` meet it the same way, with six to
eight `await next` in one control. Since the loans of sets were written,
seed 161 does too: four `await next` on two sets in the body of a loop,
refused at the limit within ten seconds, while all of its 72 runs end in
the oracle. As with RC22, the growth is in the diagram, not in the theory
check.
Two causes, both in how the search met the facts, not in what they say.
The set had a new name on each alternative of the producer, joined at the
next statement, and since every history atom comes before every theory
atom in the diagram, the premises made a part of the diagram for each
combination of the alternatives of the decisions before; the set now has
one name on all of them (`check_decide`). And the completion gave every
name of a sort without arithmetic that no row speaks of the number zero, so
that `count` of every two versions of a set with different counts failed an
instance of [S5], and the search added them all; such a name now has a
number of its own, and a task set has the sort that [S3] of facts.md gives
it (`SortTag::Tasks`; the crate gave it none). Test:
`the_count_facts_of_a_set_keep_the_diagram_small_rc34`
(`v2/tests/checker_slice4.rs`), six and twelve decisions, the second in
64,493 nodes and 645 premises; without one name for the alternatives six
take 1,574,873 nodes, and without the numbering or the sort twelve take
2,852,412 nodes and 4,517 premises. Seeds 148, 161 and 848, and seeds 1437,
3834, 6049, 6524, 6858, 7081 and 9237 of the campaign of 10,000, are
accepted. Note on facts.md section 7 and its change entry 16; oracle.md
section 16.8.

**RC35.** Found on 30 November by the generator of slice 4, and closed on 3 December 2026. An
operand of an `await` built of nested calls of a function with `mod`
(`f1(a0, a1, a2) := a1 mod 6 + a2 mod 2 * (4294967295 mod 9) mod 4`) takes
the search to 4,545 splits and 1.3 million nodes of diagrams, and the
question whether the sum may overflow `usize` reaches the limit of [J6].
`v2/tests/open/rc35_nested_calls.core` is the program (seed 408 of the
generator before RG9 was closed); its run ends `done` in the oracle. It is
arithmetic of slice 1 in a program of slice 4, not a construct of the
tasks, and seeds 1 to 900 of slices 1 to 3 never met it. Of the same kind
and not a finding: seed 1727 of `vn2 fuzz --slice 4` is accepted after 103
seconds of processor time (13,526 splits, three Omega tests with 770
splinters, 17.1 million entries written). Since members and callees give
borrows (RG10), seed 376 meets it too: an operand of `await q0` in `g2`
nests 11 calls of `f0(a0, a1, a2) := a0 mod 5 * (a0 mod 3 * (4 mod 6) mod
5)` eight deep, and the question of the ownership of a name after a later loop
reaches the limit of [J6] after 400,856 splits and 1.95 million exchanges,
with 364,566 nodes of diagrams. With the operand replaced by `0` the
control is accepted in 0.2 seconds with 12 splits; all 100 runs of the
program end in the oracle.
What it is (1 December, measured on the reproducer): the question that
reaches the limit is decided by one candidate of 139 rows, which has a
model. The rows are the bands of [A7] for 25 quotients of five names (`p1`,
two lengths, `x7` and a field) by different constants, nested, and the
planes of [A9] for four products. Given the five names every quotient is
fixed, but the rational relaxation lets each lie anywhere in its band, and
the splits take 985,381 steps to find an integer point; the rest of the
steps of the question run out after it. A repair that rounds the values of
the tableau and computes every quotient, remainder and product from its
operands fails 13 of the rows (a length rounded below its bound, and two
quotients whose order a row fixes), so it was not kept. What would decide
it is a search that splits on the names that the quotients are of and
computes the rest: a change to the theory check, left open. RC34 changed
nothing here: seed 376 still reaches the limit, after 252,576 splits.
Closed in part on 3 December 2026: seed 376 is accepted, the reproducer is
not. The instance of [A7] had a row for each case, `0 ≤ t` and `t ≤ 0`,
where one row decides which band holds (at `t = 0` both give `q = 0`). Where
several quotients divide one name (`p1 ÷ 12`, `p1 ÷ 6`, `p1 ÷ 4` and more)
and the instances of other names lie between them in the order of the
diagram, the diagram kept the rows of every such name open and doubled at
each `t ≤ 0` row: one model of the question of `g2` failed the instances
of 25 quotients, their conjunction took the diagram from 9,673 nodes to
125,165, and every lemma after it made 63,000 to 153,000 nodes. The
candidates had both rows of every dividend too, and that is what the splits
of seed 376 were lost in. [A7] tells the cases apart by `0 ≤ t` and its
complement now, in the checker and in the kernel (facts.md change entry
18). Seed 376 is accepted with 80 splits and no Omega test (252,576 splits
before); `the_quotients_of_one_name_keep_the_diagram_small_rc35`
(`v2/tests/checker.rs`) holds it on a program of eight names each taken
modulo 2 to 5 and added up, 1.6 million nodes before and 133,000 now, and
fails with the old instance in the checker, in the kernel or in both. The
reproducer still reaches the limit of [J6]: its diagram stays small (32,100
nodes in the last question, about two million before), and one candidate
of 189 rows, the overflow question at `g0:39`, is decided neither by the
Omega test in 20 million steps nor by splits with up to 32 turns in 20
million more (1,615,797 splits; measured on the rows alone, scratch
driver). Two changes to the theory check were tried and not kept. A
search with turns before the Omega test found the models of two other
hard candidates of the reproducer, of 139 and 169 rows, in 13,405 and
44,840 steps, where the Omega test had spent half of the steps without an
answer, but it does not decide the third, and seed 376 needs none of it.
Splitting the names that quotients divide before the quotients, and
computing the quotients from them, does not apply as described above: the
facts of the candidate define `x7` and the two lengths as sums of
quotients, so the equalities of the first part remove those names before
the search, and the quotients are its variables. The test
`a_condition_on_remainders_and_products_is_decided`
(`v2/tests/checker.rs`) asked for exactly one Omega test: the candidate
that needed it had both rows of a dividend, and does not arise now; the
splits decide every candidate of that program (11,197 splits, 503 theory
checks, 535 before), and the test bounds the splits in its place.
`rows_that_keep_the_splits_are_decided_by_the_omega_test` holds the Omega
test as before. The full gate at this change gave every file of the one
before byte for byte, but for the search lines and two files of slice 4:
seeds 1 to 900 are all accepted (899 before, seed 376), and of the 18,082
mutants of its first 40 seeds, 12,380 are accepted with no stuck run as
before, while three mutants of seed 39 (`ShiftLiteral` in `c0`) that were
rejected with a stuck run time out at ten seconds, and the one that timed
out before is rejected. Alone, with 60 seconds, two of the three are
decided, and the third (`7` to `6`, expression 41) is not: the checker
rejects it by [P1] with a counterexample after 9.5 minutes, 126,550 splits
and 46 million entries written, where it took seconds before. That was a
cost of this change, and the next one removed it.
Closed on 3 December 2026. The rows of a candidate named quotients and
products whose instances the search had not added, since it added an
instance only when a model failed it. Nothing bounded such a term, and the
theory check looked among unbounded rows for an integer point that the
instance would have bounded or excluded at once. The costliest candidate of
the slow mutant had the planes of [A9] for `(x7.m1 mod 9) * (x7.m1 mod 8)`
without the bands of [A7] for the two quotients, and the Omega test spent
938,000 steps on it before the splits found its model. The search now
conjoins the instance of every term that the rows of a candidate mention
before it checks them: the range of a name, the band of a quotient, the
planes of a product (facts.md section 7, change entry 19). An instance is
true, so no answer changes, only the candidates. The reproducer is accepted
with no split (229 theory checks, 507 certificates validated; it is
`v2/tests/kernels/nested_quotients.core` now, and `v2/tests/open/` is
gone), and the mutant is rejected by [P1] with a counterexample after 83
theory checks and 13,446 splits (`v2/tests/kernels/products_of_remainders.core`,
with a run that is stuck at the obligation). The tests are
`the_nested_quotients_of_rc35_are_decided` and
`a_product_of_remainders_is_bounded_before_it_is_checked_rc35`
(`v2/tests/checker.rs`); the second asks for the answer within 200,000
steps of a question, a tenth of what [J6] allows. Without the change both
fail; with the instances of quotients and products alone, or of ranges
alone, the first fails, and so do both where the instances are added and
the candidate is checked anyway; where they are marked as added and not
conjoined, all three tests of RC35 fail (five breaks, in the scratchpad of
the session). The instances of quotients and products alone made the
reproducer slower (it reached the limit after 22 seconds), so the ranges
are part of the repair. On the mutants of slice 1 every verdict is as
before, with 27% fewer theory checks, 21% fewer premises, 18% fewer nodes
of diagrams, 49% fewer tableaus and 19% more candidates, and no Omega test
(three before). The kernel of RC22 (`v2/tests/kernels/exchanges.core`) had
the candidate that the Omega test refuted after the splits had written 81
million entries, and the test that reads it asked for an Omega test. That
candidate does not arise now: the program is decided in 72 theory checks,
704 splits and 42,434 entries (8.8 million before), with no Omega test. The
expectation of an Omega test no longer applies, so the test is
`rows_that_kept_the_splits_are_decided_rc22` now, with tighter bounds on
theory checks and entries in its place; the Omega test stays held by
`a_condition_without_a_bound_is_decided_by_the_omega_test`, which validates
its proof in the kernel, and by the unit tests of `v2/src/lia/omega.rs`.
The full gate at this change gave every program file of the one before
byte for byte (the 600 programs of slice 1; seeds 1 to 900 of slices 2
to 4 all accepted with no stuck run; the native campaigns of the four
slices as before), and every verdict but four. The three mutants of seed
39 of slice 4 that timed out at ten seconds are rejected with a stuck run,
so the mutants of slice 4 give no finding (three before). One
`ShiftLiteral` mutant of seed 21 of slice 2 (`9` to `8` in `c2`), which the
checker refused at the limit of [J6] on a question of overflow, is
accepted with 476 certificates, and no tried run of it is stuck. In
every campaign the theory checks are 24 to 28% fewer, the entries written
9 to 81% fewer (as many on the mutants of slice 4, where the three that
timed out are decided now), the candidates 19 to 31% more, and no Omega
test is asked. The certificates of the surface files are other proofs,
and all 630 validate.

**RC38.** Found and closed on 3 December 2026, by the campaign of seeds 1
to 10,000 of slice 4 that followed the close of RC35. With the instances
of the terms of a candidate added before its rows are checked, the checker
accepted 9,999 of the 10,000 programs, where it had accepted 9,975, and on
the other, seed 9890, it reached the limit of [J6] on the question whether
the last exit of `g0` is reached. The search before RC35 was closed
accepted that program in 0.3 seconds. Refusing a program that is not stuck
is no defect of soundness, but the change had made the search worse there.
One candidate of 40 rows took the steps. Its terms are an `i16` name,
quotients of it and of sums of its remainders, taken by nested calls of a
function, and a product of two remainders; its last row asks the outer
call of the function to give 0, which happens only where the inner
argument is -1, and another row makes that argument at least 0. Among the
rows was the band of a quotient of a quotient, which the contradiction
does not need and which no model of the search before had failed. Without
its two rows the theory check refutes the candidate in 20,018 steps. With
them, the Omega test chose, as it was written to, the removal with the
fewest splinters however many rows it added: the rows grew from 25 to 82,
149 and 1,826, with 81,086 splinters, until its half of the steps was
gone, and the splits spent the other half. The test now chooses a removal
without splinters first, then the one whose sums add the fewest rows to
those they replace, then the one with the fewest splinters (`chosen` in
`v2/src/lia/omega.rs`), and it refutes the 40 rows in 105,223 steps. Two
other repairs decided the program and were rejected, since each gave back
much of what RC35 had won: adding first only the instances of the terms
that two rows mention (`remainders_and_products.core` wrote 635,000
entries where it writes 17,000), and checking a candidate as the diagram
gives it, with an eighth of the steps, before its instances are added
(`nested_quotients.core` wrote 96 million entries where it writes 54,000).
No program of `v2/tests/kernels/` reaches the Omega test, and each is
checked with the counts it had. The program is
`v2/tests/kernels/nested_functions.core`, accepted with 192 certificates
in 231 theory checks and 45,998 splits. Tests:
`the_nested_functions_of_rc38_are_decided` (`v2/tests/checker.rs`) and
`the_rows_that_a_removal_adds_are_weighed_before_its_splinters_rc38`
(`v2/src/lia/omega.rs`), whose 40 rows the Omega test alone refutes within
300,000 steps and the whole theory check within 200,000. Both fail with
the choice before, and with the splinters weighed before the rows. The
full gate at this change gave every file of the one before byte for byte,
the counts of the search included (the campaigns, the mutants of the four
slices, the native campaigns and the certificates), and seeds 1 to 10,000
of slice 4 are all accepted (section 3).

**RC39.** Found on 3 December 2026 by the campaigns of seeds 1 to 10,000
of slices 1 to 3 after RC38 was closed. Closed on 4 December. Three valid programs of
slice 1 that the search accepted before the work on RC35 reach the limit
of [J6]: seed 2929 since an instance of [A7] has one row for its case
(`e1440a4`; `02fe251` accepts it with 7,097 splits), and seeds 4677 and
9950 since the instances of the terms of a candidate are added first
(`abfa676`; `e1440a4` accepts them with 82 and 12,444 splits). On seed
4677 one question refutes about 150 candidates one by one; each carries
the atoms of the instances added first, the lemmas that exclude them grow
the diagram by up to 115,000 nodes each, and it passes 2,000,000 nodes, the
limit of the question. The two changes of RC35 answer far more programs
than they lose: over the four slices, 9 of the 40,000 programs are not
accepted, none of them stuck, where the campaigns of 1 December left 48
(44 without an answer, and four refused by [L3] before RC37 was closed),
and six of the eight of slice 1 without an answer then are accepted now. Neither soundness nor the phase 3
exit is touched (a refusal is no stuck run), but the search was made worse
on these three, and the full gate, which checks seeds 1 to 300 of slice 1,
did not see it. The programs are `v2/tests/kernels/rc39_seed2929.core`,
`rc39_seed4677.core` and `rc39_seed9950.core`.
Six repairs were measured on 3 December and none is kept. Each was run
with `vn2 check --counts` on the three programs, on the kernels of
`v2/tests/kernels/` and on seed 9690 of slice 1. The first, third and
fourth were also run on the campaign of seeds 1 to 10,000 of slice 1,
where the search accepts 9,995 programs and writes 53 million entries.
1. Adding first only the instances that have no cases (ranges, the planes
   of a product). The three programs are accepted, but the campaign wrote
   200 million entries, and seed 9690, which the search accepts now,
   reached the limit.
2. Adding the band of a quotient first only where the candidate's rows
   give the sign of its dividend. Seeds 4677 and 9950 are accepted; seed
   2929 is not, since its diagram passes the limit.
   `nested_quotients.core` took 7,890 splits where it takes none.
3. With (2), making each lemma of eight literals or more smaller: a
   literal is dropped while the others are still refuted, within twice the
   steps of the first refutation. The three programs are accepted, with 27%
   more entries over the campaign; seed 9690 is not.
4. With (3), adding the other instances of a candidate whose rows are not
   decided in 1,000 steps. The campaign accepts 9,997 programs (seeds 326,
   4668 and 9690 reach the limit) and writes 4% fewer entries, but makes
   50% more splits and 24% more nodes, and seed 9690 is lost. With 200
   steps, seed 2929 is lost again.
5. The two rows of [A7] from before `e1440a4`. Seeds 2929 and 4677 are
   accepted; seed 9950 and `nested_quotients.core` reach the limit.
6. Conjoining the premises that a model fails with one another before the
   diagram. Nothing changes.

Each repair loses a program that the search accepts now, or gives back
much of what RC35 won. Wherever one fails, the diagram passes 2,000,000
nodes while each candidate's rows are refuted in a few hundred steps. What
is conjoined, and in which order, decides the size of the diagram, and
none of these changes controls that. The next attempt should start there:
the order of the variables of the diagram, or lemmas that exclude more
than one candidate.

On 4 December all three programs checked with the premise search described
under RC42. Their original texts and scripted returns are in
`v2/tests/kernels/rc39_seed*.core`. The test
`the_three_quotient_programs_of_rc39_have_answers` runs each return in the
oracle, checks the program and revalidates its certificates. Replacing the
return by `⊥` is stuck at X6 and the checker rejects it at [P6] in all
three programs.

**RC40.** The phase 5 generator draft exposed a false refusal by [L3] on
3 December 2026 (seed 687). One alternative ran a loop that read a vector
and could restart from a contingency. Only the alternative that skipped
the loop used the exclusive borrow of its element afterwards. The loop
considered a later use feasible even on the bypass. The loan checker now
intersects each use after the loop with the history of the loop statement
before it computes what can stay live across iterations ([L2], [L2a]).

The regression in `v2/tests/checker_slice3.rs`,
`a_restart_keeps_the_history_that_entered_its_loop_rc40`, exercises both
alternatives in the oracle. The previous checker refused a write on the
path that bypassed the later use. Moving the use onto the path of the
write gives a stuck run (X4 B1) and a refusal by [L3]. A restart of an
outer loop can take a different alternative on its next iteration. The
test also retains the refusal when that next iteration uses the borrow.
The checker validates 321 certificates on the original generated program.

**RC41.** Found and repaired on 4 December 2026. In phase 5 seed 8564
the work of a boundary could fault and restart its loop, leave the loop,
or let the control return. The checker reported a write to `p0` at the
return because a later iteration could read a borrow of it. A selected
return has no later iteration. The checker retains the uses of the exit
operands, the loans in the payload and the loans held by live task sets.
`a_control_exit_ends_the_loop_without_a_later_use_rc41`
(`v2/tests/checker_slice3.rs`, with `v2/tests/kernels/rc41_exit_loan.core`)
runs the return, the local leave and the retry in the oracle. Writing
the lender immediately before the read is stuck at X4 B1 and is rejected
by [L3]. The published checker and the checker before this repair both
refused the original program. After the repair it has 282 validated
certificates (`vn2 check --counts`).

**RC42.** Found and closed on 4 December 2026. Five generated phase 5 programs did
not receive an acceptance within the standing budget. On seed 2326 the
checker reaches the two-million-step [J6] limit deciding history feasibility
in `c1`. On seed 9622 it reaches the same limit deciding whether task set
`u18` has been consumed in `g2`. Seeds 3618, 6258 and 9760 exceeded the
ten-second wall-clock budget. Run `vn2 fuzz --slice 5 --seed N --count 1
--seconds 10 --out DIR` with the named seed to draw its source. The two
[J6] refusals also occur with the checker from `7844fe9` on those sources,
and its other three checks exceeded twelve seconds apiece. The 10,000-seed
campaign found no stuck run on any of the five.

The three timeouts had two causes. Seed 3618 reached [J6] after 22.87
seconds, spending 1,661,135 integer splits across its check. The Omega test
was never entered. With 4,096 steps set aside for each preliminary split
search, an expensive branch gives the exact procedure a turn. A subset of
22 rows from the original query is refuted within 10,000 steps and the
kernel validates the proof. Removing the lower bound on term 18 yields an
integer model. Both cases are in
`an_expensive_preferred_branch_leaves_steps_for_an_exact_test_rc42`.

Seeds 6258 and 9760 were still checking after a minute. A stack sample on
each showed decision-diagram conjunction during loan liveness. The two
original [J6] refusals also spent their budget growing diagrams. A single
conjunction now stops when it spends its last step. When the eager diagram
grows to its share, the search starts again with the remaining steps and
adds one failed premise at a time (facts, section 7).
`a_large_history_is_decided_in_both_directions_rc42` checks a reduction of
seed 2326. Both host replies return normally, and replacing the return by
`⊥` is stuck at X6 and rejected by [P6]. Running
`vn2 fuzz --slice 5 --seed N --count 1 --seconds 10` on the five original
seeds accepted all five with 900 agreeing oracle and erased runs. The suite
holds them in `the_five_phase_five_search_findings_are_decided_rc42`. Since
7 December the generator writes other programs for seeds 3618 and 9622
(oracle section 16.42), so the five programs are kept as text in
`v2/tests/kernels/rc42_seed*.core`, and the test tries each with the
entries and hosts that its seed draws (`fuzz::one_of`), as it tried them
before: the same run counts and the same verdicts. The test bounds each
check by 120 seconds of the clock in a debug build, so it depends on the
load of the machine: on 10 December 2026, while a model checker of another
project held three processors (a load of about 22), the debug check of
seed 9760 took 120 seconds of the clock for 38 of the processor, with the
counts of the search of `bf76ee5`, and the test failed in the short gate
and alone; at a load of 10 it passed in 77 seconds. It failed so again in
the short gate of RB23 and alone, at a load of 18 to 25, while the check of
seed 9760 did the same work in the builds before and after RB23 (686
queries, 1,382 theory checks, 4,115,483 nodes of diagrams, 2.6 seconds of
the processor in a release build). Since the same day the test bounds each
check by the counts of its search, which do not depend on the load: at most
twice the theory checks and the nodes of diagrams of 10 December 2026; the
clock, 1,800 seconds, only guards against a check that does not end.

**RC43.** Found and closed on 4 December 2026. The first long slice 2 campaign with the RC42 search changes
timed out on seed 2584. The published checker checked the stored program
in 0.07 seconds and validated 343 certificates. The draft at `021ebfc`
took 11.46 seconds for the same check. The command
`vn2 fuzz --slice 2 --seed 2584 --count 1 --seconds 10` exited 1 on the
draft. Its early Omega test could spend half the question budget on rows
that the next round of rounded sums refutes cheaply.

The early Omega test now spends at most 4,096 steps. On a 24-row reduction
of the query, the refutation spent 32,111 of 60,000 steps before the
change and 8,261 afterward. The kernel checks the proof. Dropping the row
that requires term 1 to be at least four times term 4 admits a model,
checked against all the remaining rows. Both cases are in
`an_early_omega_test_leaves_steps_for_the_next_round_rc43`. On the
original seed, `vn2 check --certificates` took 11.55 seconds before the
ceiling and 0.07 seconds after it. The two texts were byte-identical
to each other and to the published checker's output.

**RC44.** Found in the 3 December slice 2 campaign. Seed 4180 exceeded
the ten-second checker deadline. On 4 December a release build grouped
the variables of a site guarded by a single history atom with those of
its parent. On the retained input, `vn2 check --counts` validated all
392 certificates in 1.44 seconds and built 3,306,118 diagram nodes.
The previous build took 49.87 seconds and built 18,285,451 nodes. Both
asked 535 questions and made zero integer splits. Eight decisions
followed by their guarded decisions reproduce the growth on a
small program. The oracle scripts take all eight follow-ups or skip them
all. The old ordering builds 107,229 nodes and the grouped one 23,964.
An effectful host can give different replies on each call. In this version
the old diagram used 6,250 nodes and the grouped one 798, with zero
theory checks. The mixed host script takes exactly four follow-ups.
The checker reports a failed obligation in declaration order ([M2]).
The full generated seed is exercised in
`the_slice_two_history_timeout_replays_both_interpreters_rc44`.

**RC36.** Found on 30 November by the mutants of slice 4, and closed on
1 December: the checker accepted a program that is stuck. `vn2 fuzz --slice 4 --seed 18
--count 1 --mutants` gives four `ExtendBorrow` mutants of `g0` that borrow
`r5` again after a loop, and a run of each is stuck (X4 B1). Reduced, it is
of slices 2 and 3 alone: a name borrows `v` before a loop and is used after
it, and in the body a boundary writes `v` and faults, and its contingency
restarts the loop (`recover ↑ l`). The write ends the borrow ([B2]), and
[L3] refuses it, since the borrow is used after it on the histories that go
through the contingency and round the loop; the checker accepts the
control. With the write in the work of a boundary in a loop that does not
fault, or in a loop alone, it refuses the write by [L3].
The reproducer was the control, with the run that is stuck. The campaigns
of slice 3 (40 programs, 11,088 mutants) did not meet it. The work of a
boundary had from the liveness of the checker what is live after the
boundary where the work ends without a fault, and what the contingency
itself mentions, but not what a `recover ↑ ℓ` of the contingency leads to.
Since 1 December what is live at the start of the contingency is live
throughout the work, a fault or an `escalate` in the contingency goes on
where a fault of the body around it goes, and a loop body keeps alive what
its faults lead to (oracle section 16.6). [L2] needed no change.
`what_a_contingency_that_restarts_a_loop_uses_is_live_in_the_work_rc36`
(`v2/tests/checker_slice3.rs`) holds it with three stuck programs refused
by [L3], each beside one that runs to its end and is accepted. The three
stuck programs are a contingency that restarts the loop, one that escalates
to a contingency that does, and a fault from a loop in the work. The test
fails without the fix, and each of its three parts taken out alone lets a
stuck program through. Over seeds 1 to 900 of slices 2, 3 and 4 the checker
gives the verdicts it gave before on every program.

**RC37.** Found on 1 December by the campaigns of seeds 1 to 10,000, and
closed the same day: the checker refused by [L3] four programs that the
generator writes as valid and that are not stuck, seeds 3879, 7458 and 9156 of slice 3 and
seed 7326 of slice 4 (`vn2 fuzz --slice 3 --seed 7458 --count 1` and so
on). A fifth, seed 4088 of slice 4, was a defect of the generator (RG13,
closed). The four have one shape. A loop stands in the body of a loop `ℓ`,
and in it `↑ ℓ`, or `recover ↑ ℓ` from the contingency of a boundary,
ends the iteration of the inner loop together with a scope of the body of
`ℓ` in which a borrow and the value it borrows are bound; the body of the
inner loop mentions the borrow. The checker takes the borrow as used after
the statement by [L2a], since it outlives an iteration of the inner loop,
and the end of the scope of the value as a write while it is live. But the
statement ends the scope of the borrow too: nothing uses it after, and the
next iteration of `ℓ` binds both anew. RC30 was this refusal with no loop
between the `recover` and `ℓ`. Two are reduced, each with a run that goes
through the refused statement and ends `done` in the oracle and in the
erased semantics: seed 7458, with `recover ↑ ℓ`, and seed 3879, with `↑ ℓ`
on the history that the refusal names. Seeds 9156 and 7326 have the shape
of seed 7458, by reading: the borrow is bound in the body of `ℓ`, or in the
work of a boundary there, and mentioned in the inner loop, from whose
boundary the contingency restarts `ℓ`. [L2a] as written could be read to
count those mentions. Since 1 December the liveness of the loans keeps a
name live across the restarts of a loop only where it outlives them: it is
bound outside the body of that loop, or it is a parameter of the loop
(oracle section 16.7). [L2a] says so (change entry of the core).
`a_restart_of_a_loop_ends_the_borrows_bound_in_its_body_rc37`
(`v2/tests/checker_slice3.rs`) holds it with four programs that run to their
end and are accepted. Two are the reductions of seeds 3879 and 7458, which
were in `v2/tests/open`, and two are the shape at its smallest. Four stuck
programs are refused by [L3]: borrows that do outlive the restart, and a
parameter of `ℓ` that keeps a borrow a write ended. It fails without the
change, and the last stuck program is accepted without the exception for a
parameter. The four seeds are accepted now. No mutant of slices 2 to 4 is
accepted and stuck: 13,176, 11,301 and 17,878 mutants of 40 programs each,
with the verdicts of the gate of RC36.

**RC45. A fresh tick budget inherits the preceding check's sampling
position.** Found on 5 December 2026 while integrating the web workbench
at `4baa3bf`. In `counts.rs`, `set_tick_limit(Some(1))` clears
`TOTAL_TICKS`. The next `keep_time` poll consumes that unit. The separate
`TICKS` counter determines when `count` polls and carries across the reset.

The native probe ran the following function on two fresh threads, each
with its own counters. The crate was built with `cargo build --locked
--offline --lib` in `v2/`.

```rust
fn remaining(prior: u32) -> u32 {
    use std::cell::Cell;
    use std::panic::{catch_unwind, AssertUnwindSafe};
    use villanelle_v2::counts::{count, set_tick_limit, OutOfTime};

    for _ in 0..prior {
        count(|_| ());
    }
    set_tick_limit(Some(1));
    let calls = Cell::new(0);
    let stopped = catch_unwind(AssertUnwindSafe(|| {
        for _ in 0..=4096 {
            calls.set(calls.get() + 1);
            count(|_| ());
        }
    }));
    set_tick_limit(None);
    assert!(stopped.is_err_and(|e| e.is::<OutOfTime>()));
    calls.get()
}
```

`remaining(0)` allowed 4,096 calls up to and including the timeout.
`remaining(4095)` reached the timeout on its first call. The same
per-request budget could therefore account for different amounts of counted
work after different request histories.

Closed on 5 December 2026: `set_tick_limit` resets `TICKS` to `0` alongside
`TOTAL_TICKS`, so every fresh budget starts from a clean 4,096-call sampling
phase regardless of preceding work on the same thread. Held by
`a_fresh_tick_budget_does_not_inherit_the_sampling_phase_rc45` in
`v2/tests/checker.rs` (which fails without the reset at `prior = 1`:
`4,095 != 4,096`, and verifies same-thread repeatability on a checked
program after `0` and `4,095` prior counted operations) and by the WASM
repeatability check in `editors/web/src/test/rails_and_wasm.test.ts`.

**RC46. Two valid programs of slice 5 reach the limit of [J6].** Found on 9
December 2026 by the full gate (`vn2 fuzz --slice 5 --seed 1 --count 10000
--seconds 10`), closed on 11 December 2026. The checker refuses seed 3338 at `w0` ("whether a
history is feasible") and seed 4762 at `g2` ("proof obligation may not
hold"): each reaches the two million steps of [J6]. No run of either is
stuck, so the refusal is a cost of the search, not a wrong verdict. Seed
3338 changes a copy of a map (RG17): its program has had that text since
`9592842`, whose campaigns tried seeds 1 to 900 only, and the checker of
`17b436b` refuses it too. Seed 4762 has had 21 conditional expressions since
the generator began writing them on 9 December (oracle section 16.50); the
checker of `17b436b` accepts the program it had before. The two seeds that
timed out in the full gate of 8 December (3085 and 4087) changed with the
conditionals and are accepted in 0.03 seconds. The full gate of 10
December, with closures in one program in four, refuses the same two
seeds in the same places. At the iterator checkpoint `48438e9`, the
checker accepted 9,998 of 10,000. The saved programs for both refusals
were byte-identical to their previous inputs (oracle section 16.66).
The full comparison on 11 December after adding the source walks again
retained both inputs. All 2,278 generated Rails pairs checked in the
10,000-seed campaign (oracle section 16.76).
The traces isolated growth in the history decision diagrams. After the first
search exhausts its share, the retry selects a satisfying path with the
fewest true history outcomes, then the fewest tested variables. Both searches
share the original allowance. The three-way comparison read the same 54,985
per-seed source digests across twenty campaigns. Only these two valid-program
verdicts changed. The separately timed mutation at seed 4 remained open.
The map and conditional regressions in `v2/tests/checker.rs` run both
accepted and stuck variants. Oracle section 16.85 records the archived
kernels, independently validated certificates and memory cost.

**RC47. Lending a view checked no access behind its borrows.** Found on 10
December 2026 by the tests of the origin `∈ it.*`, closed the same day. A
borrow made through the exclusive borrow of a view, `a := &t.values[0]`,
goes through the view and so is refused nowhere; lending the view
exclusively, `zero(~t)`, writes what that borrow lends, and the checker of
`4e1fc7d` accepted a use of `a` after it while the run was stuck (`X4 B1`).
[L5] says that lending a view uses each of its borrows in that borrow's
own mode, as passing it does. The first form of `4e1fc7d` made those
accesses; a break that left them out failed no test, and the reason given
for dropping them (oracle section 16.63) overlooked borrows made through
the view itself. The arm of `Expr::Borrow` in `eval_loan_expr` makes them
again, for a view a name owns and for the view behind an `&~V`. Held by
`through` and `inner` in `v2/tests/iterators/stuck/items.rails`
(`the_checker_refuses_an_item_exactly_where_a_run_is_stuck_l3_l4`), each
accepted and stuck without the change.

**RC49. An item held a loan on a separate exclusive field of a view.**
Found and closed on 11 December 2026. A view holds both a shared source
and separate exclusive scratch storage. After a control returns an item
from the source with origin `∈ it.*`, a write to scratch can precede a
read of the item. On `48438e9` the checker refused this write under [L3].
The same refusal occurred for a `push` to a separate vector. The oracle
returned 17 and 31 respectively and agreed with the erased semantics.

The checker records how each holder acquired a loan at a constructor.
An item retains the loans of its shared fields including an exclusive
ancestor reached by a shared reborrow. The tests in
`v2/tests/mixed_origins.rs` run four originals and four mutations.
The originals keep a scalar or vector element alive across a write to the
separate root, borrow through a nested view, or use a control to repackage
a loan. Moving each write to the item's source gives [L3] and `X4 B1`.
An opaque ordinary return or a loop summary with no field information
can still hold extra loans (oracle section 16.69).

**RC48. A vector literal or a box held a view.** Found on 10 December 2026
while probing the abstract view of the trait `iterator`, closed the same
day; older than the iterator work, since views and boxes entered the
crate. [W6] keeps borrows and views out of `[τ]` and `box⟨τ⟩`, and the typer
applied it to written types only: `a := [c]` and `a := box(c)`, for a view
`c` that borrows a vector, were accepted where the type was left to the
literal, and neither held the view's loan, so `w.push(7)` while `a` was used
was accepted and the run was stuck (`X4 B1`). A build of `4e1fc7d` accepts
both programs and the oracle is stuck on both. `Typer::holds_no_borrow`
(`resolve.rs`) refuses a vector literal and `box(…)` whose element type
holds a borrow or a view. Held by `a_vector_literal_or_a_box_holds_no_view_w6_rc48`
and the case `listed` of `ABSTRACT_VIEWS` (`v2/tests/iterators.rs`); a
break of either check fails them. The program is refused before it runs,
so the test cannot run it; the stuck runs are those of the `4e1fc7d` build.

**RC50. The shifted modulus of slice-5 seed 4 consumed the integer
search allowance.** The forty-seed campaign reported a timeout on this
mutation before the iterator checkpoint. In a separate replay on 11
December 2026 a single 83-row feasibility question spent the remaining
1,863,152 steps. When the wall clock allowed it, the checker returned
[J6]. Changing the second modulus from six to seven makes an actual
difference at `g1(0,13)`, where the assertion is stuck at [X7].
The unshifted reduction returns `miss {-1,4.0}` and validates 78
certificates.

The first integer search keeps its usual term order. After rounded sums
are added and on the final search with turns, the tableau splits on the
last fractional atomic term. These paths share the original allowance.
The [kernel comparison](https://github.com/apology-is-policy/villanelle/actions/runs/48756294439)
returned [P1] on both the full and reduced mutant in 0.31 seconds. The
previous compiler reached [J6] in 11.87 and 11.90 seconds respectively.
Both solvers retained the other 24 answers and could each validate the
other's 6,389 written certificates. The test
`the_shifted_modulus_of_seed_four_gets_an_arithmetic_answer` requires a
semantic refusal on the concrete stuck input and accepts the original.
Closed on 11 December 2026. Oracle section 16.89 records the limits of
the arithmetic model and the corresponding search counts.

**RC51. Capturing a swap lost the unchanged vector on a miss.** Found and
closed on 11 December 2026. A direct decision reused the original vector
term, while a capture introduced a fresh one. On deciding a captured
`out_of_bounds` the checker knew that at least one index was outside the
vector but could no longer prove its length or either original element.
The test `a_captured_swap_miss_preserves_the_vector_at_capture` in
`v2/tests/checker_slice2.rs` checks both ways to miss on a two-element
vector and an ordinary success. A miss now relates the pre- and post-state
terms of that specific capture. If another swap moves the owners afterwards,
deciding the earlier outcome cannot recover the old order. The checker
refuses that assertion at [P1] and the oracle gets stuck at [X7].

**RC52. The pairwise instances cost a quadratic walk on every pass.** Found
and closed on 12 December 2026. With the generator of float-valued maps,
the 10,000-seed campaign of slice 5 recorded a timeout at seed 1861: the
checker took 15.75 seconds on it locally, with 274 queries. Sampling put
the time in `Solver::instantiate_all`, which walked every pair of terms on
each pass of its fixpoint and on each call, and skipped the pairs already
made by looking them up in a hashed set of all pairs. Terms are only
appended, so the pairs made are exactly those below a count of terms; the
walk now starts at that count and makes the same pairs in the same order.
Seed 1861 checks in 0.83 seconds with the same search counts. The
certificate text of the 37 Rails files of the gate (3,563 certificates,
with counts) and of seed 1861, and the reports of 300 programs of slices 2
and 4, are byte-identical before and after. The test
`each_pair_of_terms_is_walked_once_across_calls` in `facts.rs` counts the
pairs walked; keeping every pair on a later call walks 42 where 21 are new.

**RC53. The checker answered the predicate of a string literal outside the
logic.** Found and closed on 14 December 2026. Since the text ranges of
11 December, `scalar_boundary` of `check.rs` replaced
`is_scalar_boundary` of a string literal at a numeral by `true` or `false`
while it built the formula. The fact logic said then that it knew nothing
of a string literal but that two are different ([A3]), so the answer had
no axiom, and the certificate held no term of it: the kernel validated a
query in which the answer was already a constant. The answers were the
right ones, and no program that gets stuck was accepted by them; the
length of a literal was not known, so no range of a literal with an end
inside it could be proved either way. Found while the author's choice of
14 December was built: [A3] gives the length and the answer now, both are
instances that the kernel computes from the literal ([J3]), and the
constant is gone (oracle section 16.213). Held by
`at_a_numeral_the_boundaries_of_a_string_literal_are_known_a3`
(`v2/tests/string_literal_facts.rs`), which asks that the certificate hold
the term of the predicate; with the constant put back it fails.

**RC54. Every string literal of every query had the instance of its
length.** Found and closed on 14 December 2026, by the comparison of the
campaigns on the code of oracle section 16.213 with those before it. All
twenty exited zero with no finding, and fifteen reports differed, where
the eighteen of slices 1 to 4 had been expected to stay as they were: a
string literal is in the programs of every slice but the first. The
search made the instance of [A3] for each literal among the terms, as [J3]
then said, with a term for its length that [S5] pairs with every other
length. For as many queries the checker made 5 to 9% more candidates,
wrote 11 to 16% more rows, added 19 to 28% more premises and built 9 to
21% more nodes of diagrams, and most literals are messages and keys that
nothing measures. A literal now waits for its instance until a term is
the length of something that may be a text ([J3], facts change 36; oracle
section 16.214): on the first 300 programs of slice 2 the nodes of
diagrams are 1.6% over what they were before section 16.213, where they
were 13.5% over. The same comparison found twelve mutants, in four
programs, that were refused and are accepted: each rests on the length of
a literal, none has a stuck run, and each was read (oracle section
16.214). They are accepted with the literal waiting too: the verdict and
the first line of the diagnostic of each of the 47,577 mutants of the
first forty seeds of slices 3, 4 and 5 are the same with it as without.
Held by `a_literal_has_its_length_once_the_length_of_a_text_is_asked_rc54`
(`v2/tests/string_literal_facts.rs`), which fails with the instance made
for every literal.

**RC55. An opening held across the supervision of an `async boundary` was
accepted.** Found and closed on 15 December 2026, in the checker's rules
for a cell before they were published (oracle section 16.221). [L3] (a) of
the core counted every `await` as a write to the contents of every cell,
and the loan pass asked it at an `await`. The body of an `async boundary`
waits in the task that supervises it ([E-Supervise]), so a member of a set
can take the turn there and open the cell while the supervising control
holds an opening of it: the control was accepted, and the oracle finds its
run stuck (X4, [B1]) where the opening is used after the supervision. The
gap was the specification's. (a) names the supervision of an `async
boundary` since (core section 12 and its list of changes, facts change
40), and the loan pass asks it at `Command::Supervise` of a boundary that
is `async`. A boundary that is not `async` is supervised with an opening
held, and so is an `async` one where the opening is not used after it.
Held by
`the_supervision_of_an_async_boundary_writes_the_contents_of_every_cell_l3`
(`v2/tests/cell_rules.rs`), which fails with the question left out at the
supervision, and with it asked at every supervision.

**RC56. A conditional was a fresh name each time it was written, and an
obligation that repeated a bind of nested calls reached the limit of
[J6].** Found on 16 December 2026 by the campaign of slice 5 that
validated the generator of promises (`vn2 fuzz --slice 5 --seed 1
--count 10000 --seconds 10`, oracle section 16.232): seed 4955, the one
program of the 10,000 not accepted. Its program changed with the
generator, and the control that reached the limit holds no promise:
`v18 := p1(f0(v1 > -32766, -2 * f0(v17 = v17, v2)) > v2, -4)` and then
`⊢ v18 = …` with the same operand, where `f0` takes remainders, a
wrapping product and a conditional. The checker of the checkpoint
before reaches the limit on the reduction too, four lines without a
callable (`v2/tests/kernels/rc56_nested_conditionals.core`): the gap is
older than the promise. A function is unfolded where it is called, and
the term of a conditional that is not a formula ([I14]) was a fresh name
at each translation, while a quotient or a product is one name for its
operands. So the bind and the obligation had two names for each
conditional of `f0`, a quotient and a product of their own above each,
and the two sides were equal only through the arithmetic of those
terms: more than two million nodes of diagrams. With the inner call
bound to a name first, the whole control was checked in 6,967. The facts of
[I14] make the name a function of the condition and the branches, so
the solver now names such a conditional once
(`Solver::conditional`; fact logic [I14] and change 42): the reduction
is checked in 1,782 nodes, and the program of seed 4955 in 37,892. Two
names of one
conditional were equal in every model, so nothing is assumed that was
not. Over the first 300 programs of slices 2 to 4, which write no
conditional expression, the reports are the same bytes as before; over
those of slice 5 the same but for the line of the search, with the same
queries, 7,682,844 nodes of diagrams where there were 7,818,432, and no
other count larger but the candidates decided by an earlier lemma (6,047
to 6,110). A name for each formula used as a value ([I13]), tried with
it, halved the nodes of the reduction with a callable and is not needed:
it was not kept. Held by `a_conditional_written_twice_is_one_name_rc56`
(the reduction runs in the oracle and is accepted in at most 20,000
nodes, and the obligation negated is stuck and refused by [P1] with a
counterexample) and `conditionals_that_differ_are_two_names_rc56`
(an obligation that equates conditionals that differ in the condition
or in a branch is stuck and refused) in `v2/tests/checker.rs`. Six
breaks (`m_cp3_rc56.txt` and its log, of the batch): the name made
anew each time, the condition or either branch left out of the key, and
the definition of the second branch left out each fail a test. The
sixth left the type out of the key, which held it then, and passed every
test: what a name has of its type is a sort, `Int` for every integer type
and the sort of the branches for any other, so the type adds nothing,
and it is not in the key since.

**RC57. Collecting mentions for a restart of the root exhausted
[J6].** Found 17 December 2026 while trying two links per slot for
buried jobs. At `dc6d8b23` the checker reaches two million steps
deciding whether a history is feasible on the final line of
`dense_change` in `v2/tests/kernels/rc57_slot_links.core`. The two
interpreters agree on all four runs. Moving just the append into a
second control avoids the limit.

`LoanChecker::collect_body_mentions` asked which borrowed names each
body could mention on a feasible path. The result is read for a loop
body, a contingency and the loop targeted by a recovery. None can
be the root of the control. The checker returns the root's map after
visiting every child, before making those extra queries at the root.
Ordinary liveness and the loan checks still visit the root. The bound
and the decision procedure are unchanged. See oracle section 16.258
for the test and its failing variant.

The [early campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/50171977265)
on the checker change at `4fa8a0e3` had no findings in 20 reports.
Compare stdout and stderr with the same options in the
[previous campaigns](https://github.com/apology-is-policy/villanelle/actions/runs/50162215237).
Five reports were byte-identical. In each of the other fifteen, only
the line beginning `the search:` changed. Summing the differences
on those lines gives 171,419 fewer queries and 327,551 fewer theory
checks. Program, run and acceptance counts did not change.

**RC58. Joining the paths of conditional writes exhausted [J6].** *Closed.*
Found in December 2026 with the log reader of the queue and written down
then only in [`rattle-proposals.md`](rattle-proposals.md), section 3, which
has the source. The control `write` there tests the length of a borrowed
vector once and then writes `x[1]` under seven conditions, one after
another. No write changes the length, and the run given ends `done` in both
semantics. The checker refused the seventh write at [J6]: 22 queries,
3,196,411 nodes of diagrams, 768 MB resident (`vn2 check --counts` at
`610591e7`). The checker was sound here and not complete, as in RC35, RC43
and RC56.

The port met the same limit at least five times. Each time the program's
runs ended, the checker reached the limit or was stopped by hand, and the
fixture was split into smaller controls until it checked:

| Oracle section | What was checked in one control | What happened |
| --- | --- | --- |
| 16.329 | the setups of the visitors, exclusive of each other | [J6], 2,000,000 steps |
| 16.434 | every damage of the refusal fixture | stopped after 19 s, over 1 GiB |
| 16.520 | departure and readmission | [J6], 2,000,000 steps |
| 16.523 | setup, removal and observation of a row | stopped after 59 s without a result |
| 16.561 | setup, damage and observation of a watch list | stopped after 26 s, over 1 GB |

Closed on 22 December 2026. The limit had three causes, one behind the other:

1. *A join made a new value of the whole name.* After `? b → x[1] ← 1` the
   checker had a new name for all of `x`, equal to one of two others by the
   history. That its length is the length of both had to be proved again in
   every question, for each of the 2ⁿ histories of n writes. A formula is
   read now for the names that are current ([I1], fact logic section 8,
   entry 45): a component on which every version agrees is one term, and
   where they differ the component has a definition of its own
   (`v2/src/reads.rs`).
2. *Every failed premise joined the diagram.* A definition of a component is
   `history ⇒ equation`. On the history of a candidate it leaves no choice,
   and still all of them came together in one diagram, which had every
   combination of their histories. Such a premise gives rows to the theory
   check now, and joins the diagram only where a refutation rests on it (fact
   logic section 7, entry 46; `v2/src/facts/search.rs`).
3. *The models said what no program can do.* Two structs of the same fields
   had two numbers, and all vectors made by writes had one. Each model
   failed the instances that say otherwise, and those leave a choice, so
   they had to join the diagram. A model has these values right from the
   start now (`v2/src/facts/completion.rs`).

`write` takes 2,491 nodes now. With a sixth arm that empties the vector it is
refused by [P5], as its stuck run asks, with 1,889. Forty such writes check, and
so do ten conditional writes to a count and to a vector of the same struct. The
seventeen tests of `v2/tests/reads.rs` hold it. Each program there runs in both
semantics and is decided within 200,000 nodes, and every reading of one that is
accepted is proved by the solver and the kernel from the definitions of the
names; the last five prove the readings of the library, of the suites and of
generated programs in the same way. Unit tests of `facts/search.rs` and
`facts/completion.rs` hold the other two parts. Every program of the repository
(1,098 files, 757 accepted) has the verdict that it had, with as many
certificates, and the search makes 668 million nodes for them where it made
3,236 million. Three programs of the port cost more than before, the dearest 3.8
million where it was 0.9. The twenty campaigns give every verdict and every count of a
program that they gave before (section 11.12).

Left beside it on that day: ten conditional additions to two counts that are added to
each other afterwards still reached the limit. That is RC64, closed on 24 December. The
five fixtures that were split are not joined again. RC60 had the same limit with another cause.

**RC59. A counterexample gives values to names that have none.** *Closed.* Found on
22 December 2026 with the repair of RC58, and older than it. A refusal of
`200 ÷ z` on the history `[t.false, d.no]` said `k = 0, v = 0`, where `k` is bound
on `t.true` alone and `v` by the arm `ok`. The verdicts were right. Only what the
report said of the run was not: the model has some number for every name. A name is
listed since the same day only where the history binds it. A name declared in the
work of a boundary or in a loop's body was listed after its scope too, and the
checker gave it another term at each join that followed. It has none now (fact logic
[M2], change 45; `a_counterexample_shows_the_names_that_have_a_value_rc59`).

**RC60. A fixture with every call written out reaches [J6].** *Closed 24
December 2026.* Found on 22 December 2026 while RC58 was repaired, and older
than it. The fixture `v2/tests/beanstalkd/wait_room.rails` checks. `vn2 expand`
writes every call of it out in its place, and the checker refused that program
at [J6], although it means the same: after 62 million nodes and with 8.3 GB of
memory. It was refused, and nothing false was accepted.

The question at which it stopped was whether a history can happen. A program
that is written out asks that at most of its statements, and the answer is a
model. On its way to one the search joined every premise that leaves a choice
and that some model had failed: for every two reads of a vector, that equal
positions have equal elements. Hundreds of them made one diagram of all their
cases. The search takes such a choice from the model now, begins near an earlier
model, keeps the models that it found, and excludes no more than what a
refutation rests on while it looks for one (section 7 of the fact logic, change
50; oracle section 16.663). The fixture is accepted with 1,486,117 nodes and
about 1 GB. The 1,137 programs of the repository have the verdicts that they
had, for 54 % fewer nodes. Held by `v2/tests/written_out.rs`, by ten unit tests
of the search, and by a step of the workflow that checks the whole fixture.

**RC61. A built-in operation was not pure to the checker.** Found and closed on
22 December 2026, when the statements on phase 6 were written (oracle section
16.639). [I10] of the fact logic calls an operation pure when it has no effect and
no resource, cell or link is among what it takes and gives, and says that equal
operands give the same alternative and the same payload. The checker applied that
to defined controls and to control parameters and to no built-in operation. A
program that decided `i64(x)`, `total_order(x, y)`, `get(m, k)` or `checked_mul(x,
y)` twice had to dispose an alternative that cannot happen the second time. It
refused programs that the rules accept, and accepted none that they refuse. The
operation at the types of its operands has the two symbols of [I10] now. Held by
`v2/tests/pure_operations.rs`: eight operations decided twice are accepted, on
other operands they are refused and stuck, and so is `checked_mul` at `u16` after
the same numbers overflowed at `u8`.

**RC62. The contracts of checked arithmetic said nothing of `overflow`.** Found and
closed on 22 December 2026 with RC61 (oracle section 16.640). The prelude gave
`value` for a sum and a difference, and nothing for `overflow`, for a product or
for a quotient. A program that added two numbers of at most 100 had to dispose
`overflow`, and an analysis of its histories had to follow that arm. The contracts
were written on 2 December, and the limits of a type can be written in a program
since 3 December. They state both alternatives now, at each integer type. Held by
`v2/tests/checked_conditions.rs` at nine types, and by the test that proves each
contract of the prelude (`v2/tests/corpus.rs`).

**RC63. A chain of exchanges and block moves exhausted [J6].** Found and closed on
22 December 2026 (oracle section 16.647), and older than the campaign that found it.
Generated programs have `swap` and `slide` since that day, and the checker did not
decide eight of the 10,000 programs of slice 5: three reached the limit of [J6] and
five the campaign's ten seconds. Each has 17 to 36 moves. The checker was sound and
not complete, as in RC58. A move that hits gave the vector a new name, and that its
length is the old one was known on the history of the hit alone, so each further
move doubled the work. With twelve exchanges on one vector the published checker made
1,574,351 nodes of diagrams, and 10,720 now. The repair of RC61 had added to it: it
gave the two moves symbols that say nothing beyond their contracts. All eight programs
are accepted. Held by `a_chain_of_moves_keeps_the_length_of_a_vector_rc63`
(`v2/tests/reads.rs`), which has chains of up to 24 moves within 200,000 nodes and
refuses one from which an element was taken, and by
`a_move_in_a_copy_of_a_vector_answers_as_the_first_did_rc63`
(`v2/tests/pure_operations.rs`).

**RC64. Twelve conditional additions to one count exhausted [J6].** Found and closed on
24 December 2026 (oracle section 16.662), and as old as the checker's search. The repair of RC58
left a case of it behind, two counts that are added to each other, with its cause not
measured. One count is enough: a control that adds one to it under each of twelve conditions was refused, and two
counts with five conditions each. The checker was sound and not complete. The sum of each combination of the
conditions was a case of its own, since nothing said what all of them have in common. The checker says now
between which sums such a number lies. Ten additions took 1,816,984 nodes and take 4,584.
To refuse such a program the search needed a second repair: it refuted a candidate through the whole chain of
subtractions, and takes the nearest refutation now. Conditional pushes to a vector had the same limit. The kernel
validates each bound before anything rests on it: in the first draft it did not, and one planted error made the
checker accept a wrong program. Held by the twelve tests of
`v2/tests/bounds.rs`, which refuse each program where it starts one too high.

**RC65. The kernel did not validate the certificate of a policy that holds.** Found and closed on
26 December 2026 (oracle section 16.680). The kernel walks a body as the search does, and leaves out histories that cannot
happen. It knew a proof of that only by the very formula that was refuted, and in two cases it came to another formula than
the search. (a) After the supervision of a boundary in which nothing is a step of the policy, the search left such histories out
and the kernel kept them. The checker then refused a policy that holds, with [V1]. Both cases came with the rule for tasks of the same
day, which wrote the search anew: before it neither left anything out at such a boundary. No published version had them.
(b) At an `await`, the check of the body can have proved that a task set is there. The kernel left the other histories out where it
knew that proof, which is when a certificate is validated again and not when it is made. So a program was accepted and the text of its
certificate was refused. Neither let a wrong policy through. Histories that lie within refuted ones are excluded now, and
the kernel leaves out at a boundary what the search does. Case (b) was found by the campaign of policies (slice 5, seed 86), and (a) while
its cause was read. Held by `v6_a_silent_boundary_leaves_what_can_happen` (`v2/tests/policy_rules.rs`) and
`v6_what_the_body_has_proved_takes_nothing_from_a_policy` (`v2/tests/policy_tasks.rs`).

## 6. Oracle and erased interpreter, slices 2 to 4

Each probe states what the core requires as a run directive. 21 of 56 fail.

**RO1. A lexical boundary inside the body of a named boundary is skipped**
(`oracle.rs:2722-2738`, `2796-2812`; `erased.rs:1757-1773` does the same).
**(reproduced)** By [E-Contingency] the fault below reaches the inner
contingency first. The trace is `[emit("outer") -> done {}]`:

```text
boundary worker(tag : string) retains tag {
    1  ⊤ ▷ lp : ↻ retry(n : u32 := 0) {
           1  ⊤ ▷ b : boundary {
                  1  ⊤ ▷ z : ? n = 0
                  2  z.true ▷ fault "inner"
              } contingency (m : string) {
                  1  ⊤ ▷ e : Δ emit(&m) ▸ done {}
                  2  ⊤ ▷ escalate
              }
           2  ⊤ ▷ □ done {}
         } ▸ done {}
    2  ⊤ ▷ terminate
} contingency (m : string) {
    1  ⊤ ▷ e2 : Δ emit(&tag) ▸ done {}
    2  ⊤ ▷ terminate
}

control run_it()
    ■ { done {} }
    uses console.write
    1  ⊤ ▷ supervise worker("outer")
    2  ⊤ ▷ ■ done {}

//! run run_it() => done done trace [emit("inner") -> done; emit("outer") -> done]
```

**RO2. [E-Exit] evaluates the condition of an `&~` parameter on its value at
entry when the borrow was passed on** (`oracle.rs:4136-4148`). A true
condition is stuck and a false one passes. **(reproduced)** The checker has
both right.

**RO3. A lexical contingency may end in ways that [E-Contingency] forbids,
and `terminate` has meanings the core does not give it.** A contingency may
exit or continue a loop. A run ends `done terminated` while its caller holds
an open resource. `terminate` in a loop inside B₂ panics at `oracle.rs:1484`
**(reproduced)**.

**RO4.** `recover ↑ ℓ` restarts from a snapshot taken at the entry of the
iteration and not at the entry of the boundary (`oracle.rs:2935-2937`,
`4361-4384`).

**RO5. The erased semantics releases wrongly under faults.**
(`erased.rs:636-644`, `659-667`, `1685-1708`) A value moved in a loop is
released twice. Under another schedule, a release is missed on the
repository's own `tests/slice4/tasks_faults_and_cancel.core`, and the two
traces differ **(reproduced)**.

The first of the two is closed on 23 November, when generated programs began
to fault and showed it in two of 900. The layout of a body took nothing from
the bodies inside it: after a loop or a boundary, a name of the body around
was as it had been before, and a fault in the work of a boundary released
the names around the boundary as they were at the boundary statement. Now
the work of a boundary leaves a name as it is at its end ([E-Boundary]); a
loop leaves it as the `□` that ended the loop left it, for which the erased
interpreter keeps one bit for each such `□`, and only where some `□` leaves
the name otherwise than the loop found it ([O6](b) makes the answers of one
alternative agree, so for a checked program the bit says no more than the
atom of the alternative); and a fault releases by the formulas of the
statement that faulted ([F5]). For the names around its boundary a
contingency first remembered that statement; since the backend was brought
to the same layout (RB1, later that day) the layout keeps a bit for each
statement of the work that may fault and leaves some such name otherwise
than the boundary found it, and the formulas of the contingency are written
over these bits. The interpreter and compiled code evaluate the same
formulas (`erased::layout`), and [R3] and [R4] of the core say what they
keep of a history.
The second, the release that is missed under another schedule of tasks, is
open for slice 4.

**RO6.** No host can answer an extern control whose payload is borrowed.
Every such call ends in `violation`.
Closed for the two semantics on 23 November (section 9). Compiled code was
owed: the native driver answered a borrow with a value in a cell of its
own, which is no place within an argument, and the one test of it gave
such values and compared compiled code with the erased semantics alone,
which takes them. Closed on 24 November: in the stub of a host, a borrow
in a payload is the address of the place that the host names, along its
steps through the fields of a view, the borrow a view holds, struct and
variant fields, vector elements and map values; the cell is gone, and a
value where a borrow belongs stops the driver, as the oracle stops the run.
No test reaches a variant field or a map key in compiled code yet: a
directive has no step for either. The generator of the slice is to.

**RO7. The erased interpreter is a parallel transcription of the oracle.**
34% of its substantial lines are in `oracle.rs` word for word; for unwinding
and the scheduler it is 61%. An error of structure appears in both and
compares as `Same`, as RO1 does.

**RO8.** An extern control that returns a resource inside a struct is treated
as pure (`typed.rs:431-455`).

**RO9.** The built-in `insert` does not have the contract of the
[reference model](references.md) (`resolve.rs:1891-1905`); the document's
example 6.3 is refused. `take`, `entry_at`, `trim`, `done terminated`,
`X5 E-Resource`, `X2 E-Field` and `X2 E-Supervise` are choices of the code
with no entry in section 12 of the [core](core.md).

**RO10.** The written borrow mode of the collection operand of a built-in is
ignored (`resolve.rs:1691-1702`).

**RO11.** Found on 23 November with RO6. A host cannot write through an `&~`
argument: it is given values, and [E-Extern] gives the host relation no part
of the store. [W7] reads an `&~` parameter at completion in the contract of
an extern control as well, so a condition such as `x = old(x) + 1` on one
has no faithful host. The checker forgets what such an argument refers to
after the call, which is sound either way. The rule and the host interface
are owed with slice 3; the core names the question in its section 12.
Closed on 24 November: the host relation gives, beside the payload, the
value that the host leaves behind each argument lent exclusively, and
[E-Extern] writes it there as a write access through the tag of the
argument, before the borrows of the payload are made (the event holds the
arguments as they were at the call); the condition reads the argument after the write and `old` of it before.
Nothing is written behind an argument of kind `must`. [E-Host] makes a
value of the wrong type, a value behind an argument that was not lent
exclusively, and a change to a value of kind `must` violations. In a
directive the write is `~x <- v` after the answer, with `x` the parameter.
The native driver wrote nothing behind an argument, as it made no
reborrow of one (RO6), and the runs whose host writes were left out of
compiled code. Since 24 November the stub of a host prints the event with
the arguments as they were, writes what the host leaves behind each
argument (the new value is made before the old one is released, so the two
never share an address), and then makes the borrows of the payload.

**RO12.** Found on 24 November by the clause tests of the data rules, and
closed. Under a fault the oracle released the names of a scope in the
reverse of the order in which the run had bound them, and the erased
semantics and compiled code in the reverse of the order in which the text
first binds them. The two orders differ where a name has a binder on each
of two histories, or where two alternatives of a decision name their
payloads in different orders, and a release is an event of the trace:

```text
⊤       ▷ t : ? first
t.true  ▷ o1 : Δ open_conn() ▸ opened {a}
⊤       ▷ o2 : Δ open_conn() ▸ opened {b}
t.false ▷ o3 : Δ open_conn() ▸ opened {a}
⊤       ▷ fault "either"
```

With `first` false the oracle released `a` and then `b`, the erased
semantics `b` and then `a`. The core did not say which. [E-Unwind] gives
the order of the text now, which needs no record of a run ([R4]), and the
oracle follows it. No generated program had shown the difference: the
generator binds a name once.

**RO13.** Found on 24 November, open. The core text names the contract of
an outcome type by a declared outcome or by a control, `outcome⟨f⟩`, and a
capture of `f` has that type. The reader resolves the fields of struct and
variant declarations before the contracts of controls, and the signature of
a control before those of the controls after it. So `outcome⟨f⟩` is refused
as undeclared ([C1]) in a field of a declared type, and in the signature of
a control that stands before `f` in the text; for a control whose payload
holds a borrow the same message stands where [T6] is the clause. A struct
or a variant can therefore not hold a captured outcome, though a vector, a
map, a parameter and a payload can. Nothing wrong is accepted. The surface
has no way to write the type, so no Rails program meets it.
Closed on 1 December 2026: `resolve` registers the outcome type of every
control before it resolves any field, parameter or payload, and refuses
`outcome⟨f⟩` by [T6] where a payload of `f` holds a borrow or a view. The
check for a type that contains itself now follows outcome types too. That
found one more defect: a declared outcome whose payload holds that outcome
was accepted. [T1] of the core now says what the check refuses. The Rails reader reads `outcome<f>` as a type, a form
that the grammar of the surface does not list (RS13).

**RO14.** Seen on 24 November, open for slice 3. The reader of the core
text takes any expression of type `τ` as the argument for an `&τ` parameter
of a function or a control and reads it where it is, a constructor among
them. [C1] and [W5a] of the core ask for `&p` or a place, and [U11] of the
surface binds such an expression to a hidden name first. The oracle
document describes what the reader does. Either the core says so or the
reader asks for the place.

Closed on 24 November. The reader asks for the place. Where a borrow type
is expected (a parameter of an operation, a payload field, a loop
parameter, a field of a view, a bind with a written borrow type) an operand
is `&p` or `&~p` in the mode of that type, or a name or a field of a view of
that very type; [C1] of the core says so. A name of exclusive borrow type is
no operand for a shared borrow: `&r` lends what is behind it again. The
argument of a function for a borrow parameter is a place, written without
`&` ([W5a]). Nine files of the suite and the generator of slice 2 gave a
literal key or text for an `&` parameter of `get`, `remove` or `emit`, or a
constructor to an extern control; they bind it to a name first now, as the
surface does. The programs of slice 1 are unchanged.

**RO15.** Found on 24 November by the clause tests of the borrow rules, and
closed. A formula makes no access ([E-Formula]), so [B1] did not apply to
it, and the core did not say what a formula is worth that reads through a
dead borrow. The oracle read the place as it stood: `⊢ s = 2` after
`x ← 2` held, and where the place was gone (an element popped) the run was
stuck by `X7 E-Index`. [E-Formula] says now that a formula reads through a
borrow only while its tag is alive, and the row X4 of section 6.10 names
it. A formula is a mention for [L2], so the checker excludes the state.

**RO16.** Found on 24 November with RO15, and closed. A place given for a
borrow parameter of a function made a shared borrow in the oracle, where
[W5a] and [E-Fn] say that it is read where it is and that no borrow is
made. No verdict of the suite differed, since a shared borrow is made by a
read; the borrow lived on, and a later write named it as the cause of a
death. The oracle reads the place now, a read access, and makes no tag.

**RO17.** Found on 24 November with RO15, and closed. Passing a borrow on
is no access (section 6.3), and the oracle read every argument through its
borrow at a call to keep its value at entry, and every borrowed parameter
and payload field at an exit for the condition. A call that passed a dead
borrow was stuck where nothing read it. Now a value at entry or at
completion is read where a formula of the signature mentions it, by
[E-Formula].

**RO18.** Found on 24 November with RC27, and closed. RO14 left one path
of the reader as it was: the operands of a decision or a capture for a
parameter of type `&~τ` (`Resolver::arguments`) took any place as `&~p`,
so `set(x)` lent `x` exclusively unwritten, and refused `set(▾s)` for a
name `s` of that type, which moves there. [C1] asks for `&~p` or a name of
the type, which may carry the move mark; a name of shared borrow type is
read where a borrow is expected, and a mark on it is refused, as RC7 has
it for a read.

**RO19.** Found on 3 December 2026 with recursion (phase 5), and closed. A
run of the oracle took time quadratic in its depth: every access scanned
every borrow tag the run had ever made, and every death swept every tag made
after the one that died. A recursion 16,000 activations deep took 1.4 s in a
release build, four times as long at each doubling, so one of 200,000 would
have taken minutes. No answer was wrong. Two places overlap only under one
root, so `TagTable` keeps the tags of each root and the children of each
tag, and an access looks at the tags of its own root: 40,000 activations
take 0.13 s, and 200,000 take 4 s in a debug build.

**RO20.** Found on 3 December 2026 with checked arithmetic, and closed. A
built-in operation captured at two types gave both captures the outcome type
of the first: `resolve` named the outcome type of a captured operation by the
operation, and looked the name up before it compared the contract. A program
that captures `pop` of a `[u32]` and of a `[string]` was refused by [C1],
since the second payload had the type `u32`; [C4] gives each capture the type
of its own contract `K`. The outcome type of a contract is the one with that
contract now, and a second one for an operation is named with its payload
types (`checked_mul⟨usize⟩`), so that compiled code gives each its own
symbols. Nothing was accepted wrongly: the run of the refused program ends.

The suites:

| Slice | Files | Runs | Stuck labels reached | What the test asserts |
| --- | ---: | ---: | --- | --- |
| 1 | 41 | 126 | 15 | 12 rules, 15 stuck states, 9 refusals |
| 2 | 13 | 33 | 10 | 9 rules, 10 labels, 6 refusals. Since 24 November: 100 files, 358 runs, 20 rules, 18 labels, 15 clauses of refusal |
| 3 | 2 | 22 | 1 | at least 20 runs, at least 12 compared. Since 23 November: 5 files, 55 runs, and the seeded host on the controls of one file. Since 24 November: 25 files, 216 runs, 13 rules, 3 labels, 1 clause of refusal, and the cause of each of 67 dead borrows; 28 runs of three files in compiled code too (RO6, RO11) |
| 4 | 2 | 16 | 5 | 10 rules; no stuck state |

Held up: the ownership rules of slice 2 (23 runs), the tags [B1] to [B5]
(16 runs and the examples of the reference model), the scheduler,
cancellation and `await next`. 338,985 variants of schedules gave no panic
and no difference other than RO5.

**RO21.** Found and repaired on 4 December 2026. A run directive could
read an outcome literal using another control's alternative of the same
name. An admissible entry was reported as `not-an-execution`, and a valid
scripted host answer as a contract violation. The reader uses the declared
type of entry arguments and host payloads. It also uses the contract to
read the expected result and both sides of trace events, as the native
reader does. The four runs of `v2/tests/slice2/scripted_outcome_types.core`
agree with the erased semantics.
`scripted_outcomes_are_read_in_the_declared_type_ro21` rejects an alternative
belonging to the other control and a trace with the wrong argument.

The first native suite run failed two assertions after RO21. The checked
file inventory omitted the new file and the string-release test expected
every checked file to contain a string release. The four new runs carry
only outcome tags and `u8` payloads. The native tests now require all 12
files and 239 runs to agree with the oracle at both optimization levels.
The new file allocates nothing at either level. Removing string releases
from the compiled programs still exposes 50 runs with live allocations
among the 478 runs at `-O0` and `-O2` (`cargo test --test backend_slice2`,
13 passed, 0 failed).

**RO22.** Found by the full gate of 8 December 2026 and closed the same
day. The erased semantics computed a saturating product `a *| b` wrongly
where both operands are words of 64 bits whose product passes 2^127: the
exact product was formed in `i128`, which a release build wraps, so that
`u64.max *| u64.max` gave 0 where [E-Arith] gives `u64.max` (`Arith::total`
in `v2/src/erased.rs`, written with the total operators on 7 December). The
oracle computes the number exactly and compiled code asks
`llvm.umul.with.overflow`, so both were right. Seeds 6892, 8067 and 8504 of
`vn2 fuzz --slice 5 --seed 1 --count 10000` gave 104 differences, each a
`u64` or `usize` result of 0 against the greatest value; the campaigns of
seeds 1 to 900 had written no such product. The product is now formed with
`checked_mul`, and one that passes `i128` takes the bound on the side of
its sign. Tests: the control `product` of `tests/slice1/e-arith-total.core`
(five runs, a `usize` at both widths among them) and of
`tests/slice1/checked_total.core` (four runs, compiled too: the native test
of the total operators has 27 runs and asks for
`@llvm.umul.with.overflow.i64`); each fails with the old `erased.rs`. With
the repair the 1,472,901 runs of the same campaign agree.

**RO23.** Found on 15 December 2026, while the forms of a cell were held to
the same rule, and closed the same day. `resolve` read a call of a generic
function named `bytes` as the byte view of 14 December (oracle section
16.215): `Typer::is_byte_view` asked whether a function of the name is
declared among the functions with no type parameter, and a generic one is
kept apart until it is given its types. So `bytes(xs)`, a call of the
declared `function bytes<t>(x: &[t]): usize`, was refused with "the bytes
of a text stand only in a byte view `&bytes(p)`", against the core, which
reads the view "only where no function `bytes` is declared". No program
was accepted that should not be: a call was refused. The test asks the
generic instances too. Test: `a_generic_function_named_bytes_is_called`
(`v2/tests/byte_views.rs`), which runs two calls at two types and asks
that `&bytes(s)` beside the function is no view; it fails with the old
test of the name.

**RO24.** Found on 15 December 2026 with the first run that was given a
cell, while compiled code was given cells (oracle section 16.222), and
closed the same day. The oracle refused every value of a type that holds
a cell as an argument of a run, with "are not arguments of":
`Config::fits` and `Config::fits_in_program` looked through a box for
the type whose values a value is, and not through a cell, against
[E-Cell] of the core, by which the values of `cell⟨τ⟩` are those of `τ`.
The reader of the directives of a file had the same gap and an older
one, of 3 December, for a box: it took the type of a float, of the
elements of a vector, of the entries of a map and of a captured outcome
from the parameter only where neither a box nor a cell stood around it,
so `1.5` was "no value of `box⟨f32⟩`", and an outcome was looked up by
the name of its alternative alone. No run was wrong: runs were refused,
and no file of the suite gave a run a boxed float. Both look through
boxes and cells in any order now (`Type::held`, `script::written_as`).
Test: `a_run_is_given_a_cell_and_a_box_as_the_values_they_hold_ro24`
(`v2/tests/cells_native.rs`): a float, a vector, a struct and a map
behind cells and boxes, a key that is no `u8` refused, a captured
outcome of the second of two outcome types with one alternative name,
and `fits` asked directly; ten breaks, of the two checks, of the four
readings and two of each helper, each fail it.

**RO25.** Found on 15 December 2026 by a break of the reading of the
promise that no test caught (oracle section 16.227), and closed the same
day. The reader accepted a map whose key type holds a float, against
[C1], or a cell, against [W16], where the key reaches it through an
outcome type. `Globals::holds_float` looked in the fields of structs and
variants and never in the payloads of an outcome: `outcome⟨f⟩ ⇀ u32` was
a type where a payload of `f` is an `f64`, in a body, a parameter, a field
and a payload, since floats were added on 7 December, and the oracle and
the erased semantics ran a map of captured outcomes ordered by the floats
in them. For a cell the question looked in the payloads, and was asked of
the payloads of the outcomes once, where each was read: a key that holds
a cell through an outcome read after the map was accepted, since
15 December. A promise or a future in such a key was refused, by the
question that the break took away. Programs were accepted that the core
refuses; no program of the suite or of a campaign has an outcome type as
a key, and the checker and compiled code were not asked what they do with
one. `holds_float` looks in the payloads, and the pass over the outcomes
asks the three questions of every key once all payloads are read, as the
passes over the structs and the variants do; [C1] of the core says that
the float is one at any depth of the key type. Tests:
`no_key_of_a_map_holds_a_float_a_cell_or_a_link_through_an_outcome_ro25`
and `a_map_keyed_by_an_outcome_orders_its_payloads_and_none_is_a_float`
(`v2/tests/map_keys.rs`): eleven programs refused with their line, key
type and clause, each accepted with one change, and a map keyed by
captured outcomes of integers run in both semantics. Four breaks, of the
payloads in `holds_float` and of the question of a float and of a cell in
the pass over the outcomes and of a float in the pass over the structs,
each fail the first test.

**RO26.** Found on 16 December 2026 by a run written to make a break of
`await first` fail (oracle section 16.233), and closed the same day.
Where the fault of a member reached its owner while the owner was ready,
its await completed and the turn not yet had, and the owner's activation
was the work of a named boundary, the erased semantics ended the work by
the formulas of availability after the statement at which the owner
stood, as if that statement had begun: a resource that the statement
would take was not released. The oracle released it, and so does
compiled code, at both widths and at `-O0` and `-O2`. The frames of a
lexical boundary were ended by the formulas before the statement, as
RO5 made them on 24 November; `Machine::enter_named_contingency` of the
erased semantics, which ends the last frame of the work of a named
boundary, took the point of the fault and not whether the work stood
before it, and takes both now. The flaw is older than `await first`: an
await of an operation of the host shows it. No campaign found it: a run
needs the host to complete the owner's await while a member waits, the
member to have the turn before its owner, and the statement after the
await to take a resource. Tests:
`a_member_fault_at_a_ready_owner_in_a_named_boundary_releases_before_the_statement_ro26`
(`v2/tests/backend_slice4.rs`, with the rule file
`v2/tests/slice4/checked_owner_ready_fault.core`, which the checker
accepts): two runs compared in the three semantics, the first of which
fails without the repair; and `member_fails_after_first` of the clause
file of `await first`, where the owner's form completed at a site of the
host.

**RO27.** Found on 17 December 2026 by the first campaign of the
generated `await first` (oracle section 16.239), and closed the same
day. The host may complete a cancellable operation with any alternative
of its contract, `cancelled` among them ([E-Extern]), as a single await
of it lists, and the operand of `await first` does not list the
`cancelled` of its operation, which is the form's ([W18], the author's
answer RF1). [E-First] selected the site of the operation that the host
completed, which had no arm for it: the oracle and the erased semantics
were stuck there, compiled code reached an `unreachable`, and the
checker accepted the programs, since the text gave the run no step.
`vn2 fuzz --slice 5 --seed 1 --count 300` had 21 such runs in four
programs (seeds 105, 181, 186 and 212). Core [W12] and [E-First] say now
that a completion with `cancelled` selects the form's own `cancelled`, as
a single await of the operation selects its `cancelled`, and section 11
of the core says why; the form's `cancelled` is no fact ([TK9]), so the
checker accepts what it accepted. The oracle and the erased semantics
select the form's site (`oracle::first_site`), and compiled code branches
to it from the completion (`codegen/first.rs`). No clause file had a run
in which the host gave `cancelled` to an operand: the hand-written runs
cancelled the root. Tests: three runs of `two_of_the_host` and `partial`
in `v2/tests/first/e_first.core` (the host completes `recv` or `timer`
with `cancelled`; a form that lists no `cancelled` is stuck there), in
the two semantics and, for those that end, in compiled code
(`the_runs_of_the_clause_file_agree`, `v2/tests/first_native.rs`); and
`a_host_that_completes_an_operation_of_a_form_with_cancelled_selects_the_forms_ro27`
(`v2/tests/generated_firsts.rs`), the campaigns of the four programs.

The first gate on 17 December failed two tests in `first_rules.rs`.
`members_own_cancelled` left `pool` unconsumed on `x.cancelled` [O5].
Taking the only member brings the count to zero [TK6]. The owner must
still take `empty` [TK2]. The example now does so after either wait
returns the member and rules out a second member. The old tally of 35
controls and 24 accepted predates both `quits` and
`members_own_cancelled`. Both are accepted, so
`the_clause_file_is_refused_exactly_where_a_run_is_stuck` now requires
37 and 26, with the same refusals.

**Campaigns of the generated form** (17 December 2026, oracle sections
16.239 and 16.240). The twenty campaigns on the code of `3798340e`
gave no finding. The eighteen reports of slices 1 to 4 were identical
to those of batch 190. In `vn2 fuzz --slice 5 --seed 1 --count 10000
--seconds 10` all 10,000 programs were accepted. The runs went from
1,955,442 to 1,981,026, those at rest from 2,930 to 5,077. To account for
the change, select the seeds whose `fuzz::program_in(seed, 5).print()`
contains `await first`. Run `fuzz::campaign_without_checker(seed, 1,
&options)` with slice 5 and the other defaults at both revisions.
Those 694 seeds gave 130,068 runs at `712e50a6` and 155,652 at
`3798340e`, with 129 and 2,276 at rest. For the campaign with
`--count 40 --mutants`, the eight such seeds gave 1,434 and 1,650
runs. Summing `mutate::mutate` lengths on those eight gives 4,637 and
5,293 mutants, accounting for the change from 20,065 to 20,721.

Three mutation kinds now target the form [TK9]. The first forty
programs do not reach a read of a set after its `empty`. Seed 142 in
`generated_operands_reach_all_three_failures` does. For generated tasks
sharing a cell see the next paragraph.

**The queue port** (17 December 2026). The author confirmed the
spellings of the promise and future forms, `await first` and
`deadlocked` (core section 11). The port has the first stage of reading
a command. `command_window_preserves_a_split_delimiter_and_the_next_frame`
in `v2/tests/beanstalkd_wire.rs` checks how much of a read it consumes.
For malformed input the port seeks the first CR LF even after a stray
CR and preserves a possible CR at a window boundary. Upstream
`scan_line_end` tests just the first CR and discards a full window
without keeping the last byte. The field readers check decimal limits
and borrow a tube name from the input (oracle section 16.244).
The 25 command alternatives have tests for valid and malformed fields
(oracle section 16.245). Whole-verb matching can differ from upstream
prefix tests on malformed input. Binary job bodies are framed by size
(oracle section 16.246). The reader joins these stages for
one request in a pipeline (section 16.247). The port at that checkpoint had no queue,
log or server. For the first upstream run see section 16.301.

**Generated cell sharing and the coverage counts** (17 December 2026).
In the first 900 programs the extra tasks change what the generator
writes after lending a cell. Seed 752 loses the episode of `await first`
that made a promise. It had no promise declarations. The test of
`await first` first failed with 66 episodes instead of 67. It now looks
at 1,000 seeds and requires 74 programs with episodes. Seeds 924, 928
and 932 are among the eight additional examples. Of the 225 programs
with promise declarations, seed 309 loses its only `promise` and seeds
633 and 839 gain one or more. The old count of 133 is therefore 134.
The first forty programs are unchanged. Their campaigns with mutants
give no evidence of cell sharing.

**The promise in the two semantics, and two stand-ins** (15 December 2026,
oracle section 16.227). The core text, the oracle and the erased
semantics read and run the promise and its future, Rails reads and
writes its forms since 16 December (the next paragraph), and the checker
has its rules since the same day (the paragraph after it); compiled code
does not have them. `codegen::promises_not_compiled` is a stand-in: it
refuses, by name, every program in which a declaration uses a promise or
a future, and the test
`compiled_code_refuses_a_program_with_a_promise_by_name`
(`v2/tests/promises.rs`) holds that it lets none through. Since
16 December compiled code has the promise, and the stand-in that was
left, that of the C header, is gone since the same day too (section 7,
after RB34); the test is
`the_c_header_of_a_program_with_a_promise_leaves_out_what_holds_a_link`
since. The checker
had a stand-in of the same kind, `check::PROMISES_NOT_CHECKED`, from
15 to 16 December. Nothing that would rest on the one that is left is
verified: no program with a promise is compiled, and the generator
writes none. What this step held is the two
semantics against each other and against the rules counted by hand: 69
runs of a clause file, 60 compared, with the links that each run leaves,
71 programs refused where they are read, and breaks in four rounds (118,
13, 9 and 2), after which two pass every test, both explained. The links
that a run leaves showed that the erased semantics ended no frame at
`terminate n`, which is repaired, and that four programs of the first
clause file broke [O6]: erased code has no behavior for such a program,
and until the checker has the rules of a promise only the writer keeps a
clause program within them. The step was planned with
Rails in it; Rails for the promise followed as the next checkpoint
(below), the checker's rules with the entries of the prelude are the one
after it, and compiled code for the promise and `await first` are left to
the batch after this one.

**Rails for the promise** (16 December 2026, oracle section 16.228). The
reader of Rails has the two types, `Δ promise()` with the type of what is
promised from a written type, `give(▾g, e)`, `abandon(▾g)` and `await
take(~f)` with its method form `await f.take()`, in a decision, in `■ Δ`,
in `capture` and in `forward`, and it refuses a trait for a type that
holds an end of a link ([W17]). At this step the two stand-ins stood,
for a Rails program as for one in the core text, and nothing with a
promise was checked; the checker's rules followed (the next paragraph),
and they found errors in the Rails file of this step. What is held is the
reader against the two semantics (`v2/tests/promises_rails.rs`, eight
tests): a Rails file of 18 runs, all compared, with the rules of each run
counted by hand; 49 programs refused where they are read and 17 read
beside them; every `take` of the file in the method form giving the core
of the call form; and the forms across two files. The surface gained
three statements that the code asked for: which operation an awaited
method form finds, that `capture`, `forward` and `■ Δ` take `take`, and
that generic code makes no promise of a type that names one of its type
parameters. The last **is stricter than the core**: the instance of a
generic struct that does not use its parameter has the kind `copy`, and
the reader refuses a promise of it in generic code, because the core
operation keeps its type in its name and the resource that stands for a
type parameter is not written in one. Generic code still holds and
passes an end of such a link. Breaks in four rounds (86, 84, 9 and 2):
of the first 86, three showed a condition that no program reaches, each
removed, and nineteen a test that was missing, each written, two of them
for the cell ([W16] in a trait for the key of a map and for a field of a
generic struct, which the cell's tests lacked); four pass every test and
stay, each explained in the section. The first draft failed `cargo
clippy` (`large_enum_variant`): the awaited method form is a boxed
variant of the call now, and no lint is silenced.

**The checker's rules for the promise, and one stand-in left**
(16 December 2026, oracle section 16.229). The checker no longer refuses
a program with a promise by name. A promise is an obligation that a
fault or a stop releases, a future is `drop`, `await take` is an `await`
for [TK4], [TK5] and [L3] (a) and a write to the future, and the fact
logic knows nothing of a link: not what `give` selects, not what `take`
gives, not what `gone` gives back ([TK8], [S3], [I10]). **The checker
proves nothing of [E-Rest]**: a program whose run ends `deadlocked` is
accepted, and a test holds that it is. **Compiled code still refuses by
its stand-in**, so no program with a promise is compiled, and the
generator writes none: no campaign reaches these rules, which rest on
the clause file and on `v2/tests/promise_rules.rs` (13 tests). The
checker is held against the oracle there control by control: of the 74
controls of the clause file, seven with a stuck run are refused by a
clause that excludes the stuck state, 65 with none are accepted, and one
run is stuck in a member that is accepted while its owner, which broke
the rule, is refused; the file without those eight is checked whole,
with its expansion.

The rules found errors in the two checkpoints before, which nothing but
the care of the writer had kept within them. The clause file had **a
stuck run that it did not state**: a boundary that awaited `take` with a
member in its set ended its work with the member there where the host
cancels the root and gives the owner the turn first (X5). The checker
refused the boundary, the oracle was asked for the run and found it
stuck; the boundary waits for its member now, and the file has the run.
Seven controls bound a payload name twice ([O1]), two left a promise on
arms that no run takes ([O5]), three sums could overflow ([P5]), and one
control was refused by [O5] where the file meant [L3]. In the Rails file
23 decisions had `⊥` on arms that nothing proves impossible ([P6]), and
two generic controls held a value of their parameter type across an
`await` ([TK4], [T1a]). Each is repaired, and oracle section 16.229 has
the list. The runs that the two files had before end as they did.

The rules ask more than the runs need in four ways, each pinned by a
test: every arm of `give` and of `take` is written out; arithmetic on
what `take` gives or `gone` gives back needs a test or an operator that
cannot be stuck; a shared borrow of a future is ended by a `take` on its
place; and generic code holds no value of a parameter type where it
awaits, which is the open question of a bound on the kind of a type
parameter (RS1). The prelude lists the four operations, and its test
proves each entry in the checker (23 entries, 51 runs). Of 38 breaks of
the code, 35 fail a test and three pass every test, each explained in
the section (two questions that are never asked of the three operations,
and an arm that no program reaches); nine breaks of the text of the
prelude each fail its test, one of them the condition that `gone` gives
back what was given, which every run holds and the checker cannot prove.
The first 300 programs of each of slices 2 to 5, none with a promise,
are checked as before, the line of the search included. Rails refuses
`capture promise()` and `forward promise()`, which nothing said: the
surface says so now, and two programs hold the refusals.

**`await first` in the two semantics, and two stand-ins** (16 December
2026, oracle section 16.233). The core text, the oracle and the erased
semantics read and run `await first`; Rails does not read the form of
[U28], and the checker and compiled code do not have it.
`check::FIRST_NOT_CHECKED` and `codegen::first_not_compiled` are
stand-ins: each refuses, by name and line, every program with the form,
the first in `check::check` before any declaration is read, the second
in `emit_llvm`, the native harness and `vn2 emit-c`; the tests
`the_checker_refuses_every_program_with_await_first_by_name` and
`compiled_code_refuses_every_program_with_await_first_by_name`
(`v2/tests/first.rs`) hold that they let none through. Nothing that
would rest on them is verified: no program with the form is checked or
compiled, the generator writes none, and no claim of the core about it
([TK9], and what [C2], [K3], [K4] and [L3] say of its sites) is held by a
test. A run is offered the operations of the host of a form in written
order, and no native host picks among them. What this step held is the
two semantics against each other and against the rule counted by hand:
46 runs of a clause file, 39 compared, the seven others stuck where the
file says; 25 programs refused where they are read; and 64 breaks, of
which 15 passed every test at first. Eight of those showed a run that
was missing, each written, and one of the new runs found RO26 in the
erased semantics (above), older than the form; two were of a collector
of the expansion that no program reaches, which says so now
(`unreachable!`); five pass every test and stay, each explained in the
oracle's section (a question that only the checker asks, a method that
nothing calls, two guards that hold by construction, and a move that
nothing observes). The code asked two questions of the specification,
which core [W18] and [E-First] answer, with an entry in core section 12:
a producer's `cancelled` stays on `next`, and the operations that lose
are withdrawn in written order after the completion of the one that won.

**`await first` in Rails** (16 December 2026, oracle section 16.234).
Rails reads and writes the form of [U28], in the plain form too, and
gives the core the form that the two semantics run; 18 runs of a Rails
file agree with the erased semantics, and 42 programs are refused where
they are read. The two stand-ins above stand, and refuse the Rails file
by name (`the_checker_and_compiled_code_refuse_the_rails_file_by_name`):
no program with the form is checked or compiled, and the generator
writes none. The decision of Rails is lowered in two steps now, the arms
read against the contract and what they do after it, which a decision
takes in the same order as before and each operand of the form takes
too; the 981 tests of the crate pass on the change. The core refuses an
operand that is an imported defined control by the core's name for it
(`lib__serve`), not by the name that the file wrote. The code found the
example of [U28] drawn against [Y7] and [U28] silent or wrong on five
points (oracle section 16.234), which the surface says now, with an entry
in its list of changes.

**The checker's rules for `await first`** (17 December 2026, oracle
section 16.235). The checker has [TK9], and what [C2], [K3] and [K4] say
of the sites of the form; the stand-in `check::FIRST_NOT_CHECKED` is
gone, and so is the test that held it. One stand-in of the form is left,
`codegen::first_not_compiled`: no program with the form is compiled, and
the generator writes none, so no campaign reaches the form and no
compiled run is compared with the oracle's. The checker is held against
the oracle on the clause file of the form control by control (5 controls
refused where a run is stuck, by the clause that excludes the state, a
member stuck through a borrow that its owner ended with the owner
refused, 24 accepted) and on a program of its own for each rule, each run
beside its verdict. It refuses four controls of the clause file whose
runs all end: each states what only a run knows, which alternative a
member exits with, or that an operand complete where the form is entered
wins; core [TK9] says that this is no fact of the checker. It found three
controls of the Rails file of section 16.234 that a run never reached and
that the checker rightly refuses (a promise left to the end of a control
on an alternative of `give`, two sums that nothing bounded, and a `u32`
doubled), which the stand-in had hidden; they are repaired, and no run
of the file changes. Of 37 breaks of the new code, 28 failed a test at
once; five showed a test that was missing, written, and four pass every
test and stay, each explained in the oracle's section (a question asked
twice, the order of the variables of the diagrams, and two walks whose
entries for the form change no verdict). The 997 tests of the crate pass
on the change. What the checker does not know of the form, which
operand wins where one is complete at entry, core [TK9] says now, with
an entry in its list of changes.

## 7. Backend and expansion (`codegen.rs`, `expand.rs`)

**RB1. A change of ownership inside a nested body is invisible to the
cleanup of the enclosing scope** (`erased.rs:636-667`, `codegen.rs:311`,
`3858-3865`, `4354-4426`). Checked programs that both interpreters run to
`done` crash natively at `-O0` and `-O2`: a value moved inside a loop is
freed again when the scope ends **(reproduced; the process ends in a trap)**.
Expansion produces the pattern by itself.

Closed on 23 November. The backend ended the scopes around a statement by
the formulas of the statement that holds the loop or the boundary, which do
not see what the body inside did. It takes the layout of the erased
semantics now (`erased::layout`, see RO5): the formulas of a statement cover
the names of every body around it, and a terminator or a fault ends each
scope by the formulas of its own statement. A `□` and a statement of the
work of a boundary set a bit where a formula asks which of them ended the
loop or faulted. Before, 10 of the 12 runs of
`v2/tests/slice2/erased_nested_ownership.core` and 9 of the 24 of
`checked_faults_and_boundaries.core` differed in compiled code, by a trap,
a wrong end or a release event too many.

**RB2.** `recover ↑ ℓ` restarts with the parameters of the entry
(`codegen.rs:4251-4276`, `4530-4551`). Closed on 23 November with RO4, when
the copies of the parameters went; the controls `retries` and `collects` of
`checked_faults_and_boundaries.core` hold it in compiled code since RB1.

**RB3.** `escalate` with a fault message on the heap frees the message and
passes it on (`codegen.rs:3866-3873`, `4457-4478`). Closed on 23 November.
The message of a fault has one owner. A contingency holds it in a slot of
its own for `escalate`, and that slot ends with the contingency where the
fault does not go on with it (`recover`, `terminate`, a new fault). The name
that the contingency gives the message reads that slot where no statement
consumes the name, and owns a copy otherwise. `fault x` consumes `x`, which
the layout did not count: the message was freed with the scope and passed
on. The controls `passes_on`, `keeps_message`, `faults_again`,
`retries_with_text` and `supervises` hold it, with messages that own memory.

**RB4.** Narrow integers reach C host functions without `signext` or
`zeroext` (`codegen.rs:477-485`). An `i8` of -1 arrives as 255.
Closed on 22 December 2026. This finding and RB5 had no row in section 9, and
so stood open for a month without being missed. The convention of C on Apple
silicon has the caller widen a value narrower than 32 bits, and Clang and GCC
rely on the same on x86-64; LLVM widens only where the call or the declaration
says so. A host compiled at `-O2` read the whole register: 200 +% 100, a `u8`,
arrived as 300, and -3, an `i8`, as 253. At `-O0` the host reads the low byte
again and nothing shows. The one test whose host in C takes such a value gives it
a `bool`, which is 0 or 1 in any width, and the scripted host of the native
harness is LLVM IR, where the width is that of the type. The declaration and the
call carry the attribute now (`codegen::widened_for_c`). An awaited operation
takes its arguments in a frame and was right. Of the applications the queue
server gives its host one `bool` and one port number this way, neither of them
the result of a wrapping operation.

**RB5.** The C wrapper reads slots that were never written, for `bool`
payloads of alternatives not taken (`codegen.rs:5576-5616`).
Closed on 22 December 2026. It also wrote them: a C caller found a byte changed
behind the place of a payload whose alternative was not taken, and could not
give a null place for it, as it can for a payload of any other type. The
wrapper writes a `bool` only where its alternative is taken.

**RB6. The performance figures are not the measurement the plan asks for.**
The ratios reproduce (0.99, 1.01 and 1.02). They belong to three synthetic
kernels written inside the tests, which are dominated by remainders by
constants. The exit of phase 4 is every kernel under `experiments/`, for
time, allocations and peak memory; none is measured. No test measures
allocations. The test of slice 1 prints its ratio and asserts nothing about
it. Maps are sorted arrays: inserting 20,000 keys in descending order takes
55 ms against 0.52 ms for Rust's `BTreeMap`, and this was recorded nowhere.
Since 23 November the paired tests of slices 2 and 3 go on measuring, up to
40 rounds, until the best times are within their bound of 1.20: on a machine
with a load average of 40 to 60, five rounds gave ratios of 1.49, 1.14 and
0.98 for the same two binaries. The bound and the kernels are as they were.
Since 2 December 2026 the kernels under `experiments/` are measured one by
one, each written in Rails for the v2 crate (`experiments/*/v2/`), compiled by
`vn2 emit-llvm`, called through its C interface (`vn2 emit-c`) by a C driver
that counts the module's allocations, and timed against the Rust baseline of
the experiment, both through a function pointer that the compiler cannot see
through, with every result checked by an independent computation. The first is
`ordered_bounds` (`experiments/ordered_bounds/README.md`, section "Villanelle
v2"): written in the shape of Rust's `partition_point`, its three queries are
within 1.2× in time on all 75 cases, with no allocation and no peak extra
memory on either side; the shape of the corpus library's search is up to 5.7
times as slow on random needles, by a mispredicted branch in each step, which
the same compiler turns into a select in the other shape. A random sequence of
needles is part of each kernel's cases now, since one needle repeated lets the
branch predictor learn the search. The second is `first_match`: `find` and
`find_valid` are within 1.2× on all 16 cases (worst 1.038), with no allocation
on either side; its module is the one that found RB14, and the harness, which
every kernel shares (`experiments/v2_measure.py`), adds the missing
declarations of the aggregate types and records that it did. The third is
`owned_fold`: nine of its ten cases are within 1.2×, and the fold that ends
at its first reading is not (1.250, 0.29 ns, stable over the trials). Called
through the C interface of the compiled kernel by a second loop of `fold.rs`,
the same Rust fold takes 1.36 ns where it takes 1.18 through its own, and
this was taken on 2 December 2026 for the cost of the interface (0.18 ns of
the gap). That was wrong. On 3 December 2026 one C driver, `driver.c`, called
four callees behind the one interface (`experiments/owned_fold/v2/layout.py`,
results in `layout.csv` beside the others): Rust's fold took 1.302 ns there,
1.036 times its 1.257 in its own loop, the compiled kernel 1.562 (1.243), the
same fold written in C 1.564 (1.244), and the compiled kernel with LLVM's
loop rotation held off 1.296 (1.031). A result returned by value and a slice
passed in registers, each tried by hand around the compiled control, changed
nothing. The gap is the layout of the loop: LLVM rotates the loop that `vn2
emit-llvm` writes, since its latch, the block of `↑` that computes `position
+ 1`, does not exit; the length test moves to the bottom, and the end
`reached` at the first reading is a taken branch. Rust's iterator loop exits
at its latch, LLVM leaves it unrotated, and `reached` falls through. Clang
does to the loop in C what it does to ours. The long cases stay within 1.03
either way. Closed on 3 December 2026 by a latch that exits (oracle section
16.34): the backend computes an operand of `↑ ℓ` that does arithmetic on
parameters of ℓ that are not `~` at the entry of ℓ's body, where LLVM does
not sink it back into the block of the `↑` (computed just before the test's
branch, it did), and a parameter that borrows a scalar, a string, a vector or
a map carries `align` and `dereferenceable`, without which `find_valid` of
`first_match` lost up to 6% to a load left in its unrotated loop. The fold
takes 1.243 ns, 1.010 times Rust (`layout.py`: 1.035, where the fold in C
takes 1.286), and all ten cases are within 1.2× (worst 1.010). Every kernel
was measured against the build before, four rounds each: within 0.91 to 1.04
but for a partition that stops at its first value (21.7 to 23.7 ns, 0.075
times Rust) and `lower_bound` and `upper_bound` of `ordered_bounds` at 4,096
values (1.04 to 1.09), whose loop is the same instruction for instruction at
another address, and within 0.98 to 1.02 when both builds align every block
to 64 bytes (`experiments/owned_fold/README.md`,
`experiments/owned_fold/results/v2/latch-pairs.csv`). The fourth is `partition`, the first
that allocates; since it, the timed binaries of both languages call the
allocator directly and separate binaries count. Where the compiled module and
Rust do the same work they make the same requests. Consumed by `take`, as the
corpus library consumes its source, the partition of 4,096 values took 24 to
92 times Rust's time, because each `take` moved the rest of the vector to the
front of its buffer (RB15). Since the O(1) `take` of 2 December it is within
1.2× on all seven inputs (worst 1.129), and returns the rest after a stop at
the first value without touching it (0.068). Read by index it is within 1.2×
wherever it partitions every value, and after a stop it copies the rest one
`push` at a time (1.57× and 12.6× under a load of 9.6; 1.46× and 7.85× under
8.5). With `split_off` taking the rest it is within 1.2× but on a stop at the
first value (4.50×), where `split_off` copies 4,095 values that Rust leaves in
place. The fifth is
`stable_ordering`, whose library sort is generic and consumes its runs by
`take`; a natural merge sort of records at one type takes 0.71 to 1.00 times
the time of the same algorithm written in Rust on all nine inputs, so the
compiler is at parity there, and against `sort_by_key` it is within 1.2× on
the empty, single, sorted and equal inputs and takes 1.29 to 4.04 times as
long on the mixed, reversed and random ones: driftsort's merges are
branchless and bidirectional, this sort's branch once for each record, and a
merge by selects was faster on random keys and slower on the others. The
sixth is `sequence_storage`, a rotation by a split and a join. With
`split_off` and `append` it is within 1.2× on every input (0.95 to 1.06),
with Rust's 2 allocations and requested bytes. By `take`, as the corpus
library does, it took 126 times Rust's time on 4,096 values (RB15, twice), and
2.18 times with the O(1) `take`. Against the same algorithm written in Rust
it took 2.32 times as long, so most of that was the compiler's: a tail that
needed room was copied into a new buffer, and the capacity that `take` leaves
was two selects in each step. With both repaired (oracle sections 16.20 and
16.21) it takes 1.25 times Rust's time at 4,096 values and 1.77 at 128, and
1.23, 1.25 and 1.01 times the same algorithm in Rust at 4,096, 65,536 and
128 values (1.25 and 1.33 on 3 December, after RB18, where the vn2 of the
measurement gave 1.22 and 1.27 in the same pairs); the rest is the algorithm's, which copies the prefix and joins
one `push` at a time. The author chose on 2 December 2026 that the kernel
meets the exit by the rotation with `split_off` and `append`, and that the
corpus library keeps its rotation (plan, phase 4); the library's shape stays
measured beside it, and its gap to the same algorithm in Rust is recorded
below as the compiler's. By index it takes 2.05 times at 4,096 values and 3.67
at 128, for the same reason (the time at 4,096 values moves by 30% with the
place of its code alone). The seventh is
`ordered_maps`: the language's map is a sorted array of entries searched by
bisection, and against the same layout in Rust it is within 1.2× on every
workload (lookups 0.77 to 0.79 times as long). The drain of 8 keys took 3.17
times as long while it cloned and searched each first key, and takes 0.74
times with `pop_first`. Against `BTreeMap` the representation decides for
insert: inserting 4,096 keys takes 4.06 times as long, by the shifts of the
array, while a scan takes 0.30 times as long. The drain of 4,096 keys took
23.9 times as long by the same shifts, and takes 0.31 times since the map
that `pop_first` leaves is the rest of its buffer (oracle section 16.18). Of the two directories left,
`reference_layout` has no kernel of its own: it measures a layout of v1's
runtime value (136 bytes, a generic value that the v2 crate does not have)
on the sort, the rotation and the search of `stable_ordering`,
`sequence_storage` and `first_match`, which are measured above. `coroutines`
compared two lowerings of async controls written by hand in LLVM IR with a
runtime in C, and had no Rust baseline; the author chose on 2 December 2026
that its four specimens be written as Rust `async fn`s on a minimal
single-threaded executor with scripted host futures, with the same trace of
events on both sides. The eighth is that: the specimens are written in
Rails, each schedule of the host is a directive whose trace the oracle
gives, and both binaries hash each event and are checked against that trace
on every run. All five take 0.22 to 0.92 times the time of the Rust
baseline on all 20 schedules (measured again at `290a15b` under a load of
6.7 to 8.0: `sets` 0.52 to 0.56, a fault reaching the owner of a set 0.26
and 0.29, the cancellation of one of two receives 0.45 to 0.51, 0.82 to
0.92 where no task is spawned, a member that faults 0.22 and 0.26, and one
that faults in a control it awaits 0.30 and 0.33), with one allocation for
a run that spawns, the array of host handles of `vn2_pick_waiting`, where
Rust makes 3 to 8: the module keeps a member's frame in its owner's frame,
at a stack slot for each spawn site, and the executor boxes every spawned
future. Where a member awaits a defined control, the module allocates that
activation as well (120 bytes, a second allocation), and Rust keeps the
awaited future inside the member's. The two specimens whose members fault
ran in the oracle and the checker only until the native backend delivered
a member's fault the same day (RB9); the Rust baseline delivers it as
[E-MemberFault] does, to the owner at the await where it waits. The author
chose the same day to add the bulk operations `split_off`, `append` and
`pop_first` to the core (section 6.6, with their contracts in the prelude)
and to make `take` O(1) (RB15); the crate provides both since the same day
(oracle sections 16.16 and 16.17), and the three kernels they concern are
measured with them above. RB6 stays open until the gaps of `stable_ordering`
(the algorithm) and `ordered_maps` against `BTreeMap` for insert (the
representation) are closed; `owned_fold`'s, the layout of its loop, closed on
3 December 2026.
The shape of
the corpus library in `sequence_storage`, 1.23 to 1.25 times the same
algorithm in Rust (1.25 to 1.33 since RB18), is a gap of the compiler that stays recorded here, though
the kernel meets the exit by `split_off` and `append` (the author's choice of
2 December 2026).

**RB7.** The tests do run native code (113 compilations, 352 runs) and
compare outcomes and traces. Every string they supply is static, so a drop
does nothing; 32 of the 59 modules never allocate.

**RB8.** Expansion: the prefix `_exp{N}_` is not checked against the names in
use, so a checked program can have an expansion that [O1] refuses; a
recursive control is returned unexpanded as a success; a callee with an exit
inside a boundary is skipped without a word.
Closed on 2 December 2026, with a fourth defect found by its tests. Each was
reproduced first, on checked programs that run to their end:
- A parameter of the caller called `_exp0_x` was bound a second time by the
  expansion: the checker refused the expansion by [O1] and its run was stuck
  (`X3 E-Bind`). The names that an expansion makes now begin with a stem that
  begins no word of the program (`_exp`, with `_` added until none does), and
  the names a call adds (temporaries, the snapshots of `old`, the names of a
  lifted exit) follow the number with a letter, where a renamed name follows
  it with `_`. Before, a local of the callee called `old_len_v` met the
  snapshot of `len(old(v))`.
- A recursive control was not returned unexpanded: its body was put in place
  once more in every round, as many rounds as the program has controls, and
  doubled each time. With one control the expansion had 23 lines, with seven
  1,553, and with nine `vn2 expand` gave no answer in a minute. A decision on
  a control that reaches itself through decisions is kept now, and the others
  are expanded.
- A decision on a control with an exit inside a boundary is still kept, as
  is one that would put `run` into an `async` control; `expand::expansion`
  now names each decision it keeps with its reason, and `vn2 expand` writes
  them as comments at the top of its output.
- Found by the tests: a callee that passes its `&~` parameter on by moving it
  (`push(v, x)` in the core), and whose condition reads the parameter, was
  expanded into an obligation that reads the moved name, refused by [O2].
  The operand is a reborrow in the body put in place now (`&~v`, the form
  the Rails reader writes), which no run tells apart from the move.

Tests: `v2/tests/expansion.rs`, four, each program checked and run in the
oracle before and after its expansion. Five breaks of the fix (a fixed stem,
recursive controls expanded, the boundary reason dropped, no reborrow, the
old names of the snapshots) each fail one of them.

**RB9. Closed on 3 December 2026.** On 23 November `emit-llvm` panicked on the task suite.
On 25 November the first native [E-Run] checkpoint covers a defined root
with no suspension, task set or external async operation. Six runs in
`v2/tests/slice4/checked_run.core` exercise a decision and a capture with an
owned vector on either alternative, fault propagation with two ordered
resource releases, and a nested run with three ordered host events.
`cargo test --test backend_slice4` compares all six with both interpreters
at 32- and 64-bit `usize` and at `-O0` and `-O2`. Each six-run batch
makes four allocations and releases all four.

The second checkpoint on 25 November covers [E-Await] of a defined control
when the same task is the only one ready. The six runs of
`v2/tests/slice4/checked_await.core` include a captured outcome, a fault
with an owned vector, a write through an exclusive borrow, and two nested
awaits. Each six-run batch makes two allocations and releases both.
`the_host_picks_the_turn_before_the_awaited_body_starts` links the emitted
module and C header to a host that returns the number of turns so far.
Across four samples it observes 0, 1, 2, 2. Skipping the awaits gives one
sample at 0. The oracle and erased interpreter agree on the full sequence
of samples and turn choices at both widths. The earlier diagnostic for
defined await has been replaced by these execution tests.

The third checkpoint on 25 November schedules multiple ready tasks in one
set. Each top-level spawn site binds a stack activation. The producer takes
and returns owned or copy values and finishes in one turn. A done member
retains its tag and payload until delivery. In
`v2/tests/slice4/checked_spawn.core`, `turns [1]` reverses the two pairs of
emits. Another schedule lets both members finish before the owner takes its
vector. Two further schedules select among three children and append a
fourth after a delivery. The seven runs give 28 compiled comparisons at
both widths and optimization levels. The six allocated vectors per batch
are all released. Forcing every host choice to zero gives a different trace
at 32-bit `usize`, `-O0`, in
`spawned_members_run_on_the_chosen_turn_and_keep_their_payloads`.
The same Rust suite checks diagnostics on oracle-backed examples.

The fourth checkpoint on 25 November lets a member give up its turn at
a defined await. The awaited callee must finish in one turn. The member
keeps its bound operands, result destinations and place in spawn order.
In `v2/tests/slice4/checked_member_await.core`, one host schedule lets the
second member finish and the owner receive its vector before the first
member resumes. Other runs exercise a write through a borrow of a member
local, a captured outcome, a loop that suspends twice at the same site,
and the same producer invoked as a root. The six runs give 24 compiled
comparisons across both widths of `usize` and at `-O0` and `-O2`. Each batch
makes seven allocations, all released. The separately linked C host in
`the_host_sees_a_suspended_member_in_spawn_order_until_it_finishes` observes
the same eight ready counts as both interpreters. Resuming the yielding
member immediately changed the trace and the ready counts at 32-bit
`usize`, `-O0`, and both tests failed. The earlier refusal of a
producer that awaits a defined callee is covered by these execution tests.
Diagnostics still cover an awaited callee that suspends again or owns a set.

The fifth checkpoint on 25 November replaces the blanket refusal of an
await in the owner with execution tests. The defined callee must finish
in one turn without a fault or termination. In
`a_defined_owner_await_preserves_completions_until_next` two children can
finish before the owner resumes. Its captured vector and both child results
survive that schedule, and `count` includes both completions until delivery.
The four runs give 16 native comparisons with the two interpreters at both
widths and optimization levels, with eight allocations per batch, all released.
`the_host_chooses_between_an_awaiting_owner_and_its_child` links a C host to
`runs_parent` in `e_await.core`. Choosing the child first reverses the emits.
Resuming the owner immediately made both tests fail at 32-bit `usize`, `-O0`.
The C host saw one ready task at the first offer where both interpreters saw two.

The sixth checkpoint, on 26 November, replaces the diagnostic for an owner
whose awaited callee suspends again. In `checked_nested_owner_await.core`
the owner awaits `middle`, which awaits `layer`, which awaits `leaf`.
The schedules select the child before any one of those three callees starts,
or when the owner starts draining the set. Six runs give 24 compiled comparisons with both interpreters, with five allocations per
batch and none live at exit. The fixture also invokes `middle` as a root.
In `a_nested_run_freezes_the_outer_set_until_the_next_owner_await` the
separately linked C host records the ready count and samples on each turn.
Dropping the inherited set offered only one task at both inner awaits and
returned 4 where the oracle returned 5. Both new tests failed at 32-bit
`usize`, `-O0`. Diagnostics cover an extern await or a second set reached
through an intermediate callee.

The seventh checkpoint, on 26 November, replaces the refusal of a member
whose defined callee suspends again. The old diagnostic test now checks a
second set reached through an intermediate callee, which remains outside
this checkpoint. In `checked_nested_member_await.core` a member awaits
`middle`, which captures an await of `layer`, which awaits `leaf`.
The five runs give 20 compiled comparisons with both interpreters, with
19 allocations per batch and none live at any exit. They include two
members in the same callee and a recursive member whose three suspended
callers use the same await site. In
`the_owner_receives_a_sibling_while_a_nested_member_is_suspended`, the C
host sees the sibling finish on turn 4, the owner receive it on turn 5
and the leaf write through the borrowed local on turn 6. Immediately
resuming a yielding callee returned 4 in place of 6 and failed both the
fixture and C-host tests at 32-bit `usize`, `-O0`.

The eighth checkpoint, on 26 November, replaces the refusal of a spawn
inside a loop. A repeated site takes a frame from the set's spare slot
or allocates one. Each outstanding member keeps its own frame. Top-level
sites still bind stack frames. The former rejection test now checks that
a loop spawn with a borrowed argument receives the existing diagnostic.

The six runs of `checked_repeated_spawn.core` give 24 native comparisons
with both interpreters. The batch allocates 20 vectors and nine heap
frames, with none live at any exit. Ignoring the host choice delivered
`[90]` first where the oracle received `[2]`. Disabling frame reuse
raised the batch count from 29 to 32. The count guard checks the emitted
width's maximum before appending. In
`repeated_spawn_stops_before_count_would_exceed_the_target_limit` the
test lowers that maximum and gives the trap a distinct exit code. With the
guard removed, four members were delivered under a limit of three. The
CLI now emits `e_exhaust.core`; reporting `exhausted` as a native end and
honoring script capacities are still open.

The ninth checkpoint, on 26 November, extends the ready queue across the
sets of one owner. Each member records its originating set. At `await next`
the requested set alone determines whether the owner can take a turn, and
each completion waits in its own set. The former multiple-set rejection
now checks the unsupported borrowed producer input in a second set.

The six runs of `checked_multiple_sets.core` give 24 native comparisons
with both interpreters, with 12 allocations per batch and none live at
any exit. They cover interleaved producers with different payload layouts
and two sets with the same producer, one recreated inside a loop.
`multiple_sets_offer_all_ready_members_in_spawn_order` links a C host that
checks both the ready counts and the turn sampled by each producer. In
one schedule two packets finish before the stamp. The owner waiting for
the stamp receives the value 4. Reversing the ready order delivered
`[33]` first where the default schedule returns `[11]`. Hiding peers
when the requested set is empty offered one task in place of three.
Dropping the inherited scheduler at a nested await offered one in place
of two. Each change failed both new tests at 32-bit `usize`, `-O0`.

The tenth checkpoint, on 26 November, admits borrowed inputs to a task
producer. Its frame already stores the resolved argument, including the
address of a place or the borrowed fields of a view. The previous input
refusals became execution tests. At this checkpoint the emitter still diagnosed a borrowed
result, including from a member in a second set or a loop.

The four runs of `checked_borrowed_spawn.core` give 16 native comparisons
with both interpreters. Checking the fixture validates 100 certificates. The native batches
each allocate two loop frames and leave zero allocations live at each exit.
In `pair`, two members lend disjoint fields onward at an await. In the
second schedule the owner receives the second member first and reads 31
and 42 from its two destination fields after draining the set. Substituting
a private copy for the exclusive input left 1 and 2 there even though
both member results reported the expected writes. Substituting zero for
the shared lender also changed the member results. Both mutations failed
`borrowed_spawn_inputs_keep_the_owner_places_across_turns` at 32-bit
`usize`, `-O0`. The paired checker and oracle test for [TK3] is named
in section 18.13 of the oracle document.

The eleventh checkpoint, on 26 November, admits borrowed task results.
At delivery the selected arm loads the returned reference or view into its
own payload slot. The former diagnostics for borrowed results in a loop
and a second set are now covered by execution. At that checkpoint a producer that created a
set of its own still had a diagnostic.

Checking `checked_borrowed_result.core` validates 91 certificates. Its five
runs give 20 comparisons of native execution with both interpreters. Each
batch allocates one member frame, with none live at any exit. Selecting the
first argument as the shared origin at delivery made both schedules return
17 twice. Bypassing the spare frame raised the allocation count from one
to two. Each mutation failed
`borrowed_results_keep_their_origins_after_delivery_and_frame_reuse`
at 32-bit `usize`, `-O0`. Omitting the transfer of exclusive loans to the
payload let the checker accept an owner read that gets stuck in the oracle.
The paired [TK3] test in section 18.14 of the oracle document caught it.

The twelfth checkpoint, on 26 November, shares the ready queue across
owners on the root task's await chain. An awaited owner can spawn and
consume its own sets. A separate run starts with its own queue. The former
refusals for owners reached by a direct or indirect await now have execution
coverage. Cancelling a set in an awaited owner still has a diagnostic.

Checking `checked_awaited_set.core` validates 89 certificates. Its seven
runs give 28 native comparisons with both interpreters, 12 allocations per
batch and zero live at each exit. Two linked C schedules at both widths
and both optimization levels match every offer and sample. At the inner
`await next`, selecting the outer packet first delays the inner packet
until turn 5. Selecting the inner packet first delivers its turn 4 result.

Giving each owner a fresh queue hid the outer member and reduced an offer
from three tasks to two. Offering only the root at a defined await reduced
the same offer to one. Both changes failed both `awaited_set_owners`
regressions at 32-bit `usize`, `-O0`.

The thirteenth checkpoint, on 26 November, admits nonfaulting spawned
members that own sets. A member waiting for a child stays in spawn order
and is omitted from the host's choices until its requested set can deliver.
Even an empty set or an already completed child passes the turn. The former
refusal for a member that drained an empty set and returned a borrow is
covered by execution. A cancellation inside that member still has a diagnostic.

Checking `checked_member_set.core` validates 134 certificates. Seven runs
give 28 native comparisons with both interpreters, with 22 allocations per
batch and none live at any exit. Two schedules with a separate C host match
every offer and sample at both widths and both optimization levels. See
section 18.16 of the oracle document for the cases and commands.

Moving a woken parent to the tail let packet 4 take turn 7 before its
parent. Both `member_owned_sets` tests failed. Omitting the yield on an
already deliverable set kept the default result but removed three turn
offers. Forcing all nested children onto the heap raised allocations from
22 to 28. The C host and allocation checks respectively caught these changes
at 32-bit `usize`, `-O0`. Native scheduler throughput remains unmeasured.

The fourteenth checkpoint, on 26 November, covers sets created in a defined
callee awaited by a spawned member. `checked_nested_member_set.core`
validates 91 certificates. Its five runs give 20 native comparisons with both
interpreters across both widths of `usize`, at `-O0` and `-O2`. Each batch
makes 19 allocations, with none live at any exit. A separate C host checks
both orders of child completion while two workers are blocked in the same
callee. The former direct and indirect refusals for an awaited callee that
drains an empty set now run in both interpreters and compiled code. A
cancellation in the indirectly awaited callee still has a diagnostic.
Section 18.17 of the oracle document gives the commands.

Running the set-owning callee with a private scheduler moved the first
child's sample from turn 5 to turn 3 and delivered the wrong vector first
in the second schedule. Both `nested_member_sets` tests failed. Adding
a turn at return delayed the caller's sample from turn 7 to turn 8 and
failed the C host test. Keeping completed callee frames allocated left
two live at the first exit and failed the native comparison.

The fifteenth checkpoint, on 26 November, admits a noncancellable, nonfaulting
host await in a defined root running alone. Both a decision and a capture
receive the selected alternative and its payload. The earlier refusal for a
captured unit result now runs in compiled code. Cancellable and faulting
host awaits, a direct run of an extern, and host awaits in members and set
owners had checked examples for which both native emitters returned
diagnostics at that checkpoint.

`checked_host_wait.core` validates 47 certificates. Nine runs give 36 native
comparisons with both interpreters, with two vector allocations per batch and
none live at any exit. A separately linked C host checks the pending request,
completion and next ready turn at both widths and both optimization levels.
Section 18.18 of the oracle document gives the commands and the host ABI.

Moving the ready turn before completion kept the result of 37 and failed the
C host test. Taking the low bit of the returned boolean byte changed that
result to 1. Losing a bound boolean input changed the first request from
`fetch(4, true)` to `fetch(4, false)` and failed both `root_host_wait` tests.

The sixteenth checkpoint, on 26 November, admits a direct `run` of a
noncancellable, nonfaulting extern async control. The external operation is
the root. Its completion returns the tag and payload to the caller on the
same turn. An outer task set with two ready members retains its first choice
across two such runs. The former unit-result refusal now executes, and both
emitters diagnose cancellable and faulting direct runs.

`checked_host_run.core` validates 60 certificates. Eleven checked runs give
44 native comparisons with both interpreters at both widths and optimization
levels. Each batch allocates two vectors, with none live at any exit.
`direct_host_runs_return_the_selected_payload_to_the_caller` also checks that
a direct-run-only module needs only the waiting picker.
`direct_host_runs_finish_before_the_outer_tasks_are_offered` links a C host
at all four settings and compares its entire transcript with both interpreters.
Section 18.19 of the oracle document gives the commands.

Inserting a ready turn at direct completion consumed the first scripted choice
and changed which outer member finished first. Both tests failed. Taking only
the low bit of the C boolean byte changed the caller's result from 37 to 1
and failed the linked C test.

The seventeenth checkpoint, on 27 November, admits a noncancellable,
nonfaulting host await in a root that owns a task set, directly and through
an awaited callee. The pending request stays bound while the host chooses
ready members. Only when none are ready can the host complete the request
and give the root its next turn. A child can wake a blocked parent during
this wait. Completed results stay counted until the owner takes them.

`checked_owner_host_wait.core` validates 79 certificates. Six runs give 24
native comparisons with both interpreters, with zero heap allocations at
both widths and optimization levels. The linked C host checks request start
before the first member turn, four member turns before completion, and the
root's next turn at all four settings. The two earlier refusals for a
unit-result host await in the owner and in its callee now execute. At that checkpoint both
emitters diagnosed cancellable or faulting owner waits and host waits
reached from a spawned member. Section 18.20 of the oracle document gives
the commands.

Delaying request start until after the member turns failed the C test.
Completing the request before offering the members failed both tests.
Discarding the owner's scheduler in its awaited callee left `ping(55)`
unexecuted when the script expected it, failing the native comparison.

The eighteenth checkpoint, on 27 November, admits a noncancellable,
nonfaulting host await in a spawned member and its awaited callees. The
member retains its request and program position across suspension. A host
completion makes only its issuer ready. A subsequent member exit puts the
result in its set. The two earlier refusals for a member await, directly
and through a callee shared with the owner, now run in both interpreters
and compiled code. Cancellable and faulting member awaits have checked
examples that both native emitters diagnose.

`checked_member_host_wait.core` validates 87 certificates. Nine runs give
36 native comparisons with both interpreters at both widths and optimization
levels. Seven allocations per batch cover two owned vectors, one suspended
callee and four offers with simultaneous waits. None are live at any exit.
Two linked C tests run at all four settings. One checks both starts and
resumptions across sequential operations. The other starts member 22 before
11, checks that the host sees 11 then 22, and selects 22 first. Section
18.21 of the oracle document gives the commands.

Resuming the chosen member without a ready turn failed both C tests.
Ignoring the host's index failed the scripted and two-member C comparisons.
Selecting the first scripted candidate regardless of the next answer failed
the owner/member overlap. Leaking the temporary arrays left one allocation
live on the first two-member exit and failed the native comparison.

At the eighteenth checkpoint, `e_turn.core` emitted LLVM that compiled at
both widths. Its `waiting [1, 0]` directive still lacked native replay.

The nineteenth checkpoint, on 27 November, adds waiting choices to the
native harness. All seven `e_turn.core` directives and all four runs of
`checked_waiting_choices.core` agree with both interpreters on the trace
and outcome at both widths and at `-O0` and `-O2` (44 comparisons). The
two batches make four and eight allocations respectively, with none live
at any successful exit. The fixtures validate 66 and 42 certificates.

A linked C host checks all four offers, including a root and two members
waiting together, and completes the handle selected by index 5 modulo 3.
A separate negative case chooses a stamp with only a read answer available.
Both interpreters and the native harness report host failure after the
same three events. Ignoring the waiting index, skipping a singleton,
carrying an unused index into the next run and always selecting the first
operation after exhaustion each failed a test. Section 18.22 of the oracle
document gives the commands.

The twentieth checkpoint, on 27 November, admits a cancellable, nonfaulting
host await in a defined root running alone. An already cancelled root
releases the owned operands, takes the `cancelled` alternative and gives
up its turn. If the request has started, a cancellation withdraws it before
releasing the operands. A host can also complete with `cancelled` itself.
That completion consumes the operands and produces an event.

The nine directives of `checked_root_cancel.core` validate 56 certificates.
At both widths and at `-O0` and `-O2`, the six runs of its single-root
portion and the nine runs of the whole file give 60 native comparisons
with both interpreters. Their batches allocate six and nine vectors,
respectively, with none live at any exit. The linked C host checks six
executions at each setting. It observes request identity, release order,
resumption, inherited cancellation, and the caller's flag and turn count
after a nested run or reentry from C. The previous refusal of a captured
cancellable await now executes. The tests and commands are in section 18.23
of the oracle document.

The C protocol test failed when an already cancelled request started, a
withdrawal callback was skipped, a ready turn disappeared, or an inner
run left its flag set in its caller. Completing a withdrawn request and
omitting the lease release each failed all three tests. Skipping the
cancellation query on a member's pending-host turn failed the mixed
module comparison.

The twenty-first checkpoint, on 27 November, admits a direct run of a
nonfaulting cancellable extern. The caller continues in its current turn
after an inherited cancellation, a withdrawal or a normal host completion.
In `checked_cancel_run.core`, one withdrawn request releases its lease and
leaves its borrowed cell at 7. The host can also return `cancelled` and
write 13 to the cell. A linked C host cancels the first of two direct runs
with a one-shot request. The caller starts the second, receives 47, and
records that value before its ready sibling gets a turn.

The fixture validates 55 certificates. Its five direct-only runs and its
full nine-run module agree with both interpreters at both widths and at
`-O0` and `-O2` (56 native comparisons). The batches allocate seven and
fourteen vectors respectively, with none live at exit. Four C executions
at each setting check the callback order and the end and trace, including
an ordinary await of the same extern. The former refusal of a direct
cancellable run now executes. Section 18.24 of the oracle document gives
the commands. The LLVM emitted for `e_run.core` compiles at both widths.
Its deliberately stuck controls remain checker and oracle tests. The
checked fixture supplies the native execution evidence.

Starting an inherited-cancelled request, skipping the withdrawal callback,
polling again on return, and leaving the inner cancellation flag set in the
caller each failed the linked C test. Offering a ready turn after direct
completion failed that test and the direct-only build. Omitting the lease
release failed all three tests.

The twenty-second checkpoint, on 27 November, admits a cancellable,
nonfaulting host await in a root that owns a set, including through an
awaited callee. Nine runs of `checked_owner_cancel.core` cover inherited
cancellation, withdrawal before the first member turn, withdrawal with
both owner and member waiting, and cancellation after host completion.
The linked C host checks that withdrawal and release precede the ready
choice. Either the owner or the child can take that turn. A noncancellable
member request keeps its handle and completes once. The exclusive cell
holds 7 after withdrawal, 9 on a successful host write, and 13 when the
host writes and selects the `cancelled` alternative itself.

The checker validates 55 certificates for the fixture. The checked prefix of
`e_await_host.core` supplies six further runs. At both `usize` widths and
at `-O0` and `-O2`, these give 60 native comparisons with both interpreters.
The nine-run batch makes eleven allocations (nine vectors and two lists
of waiting handles and frames), the six-run batch makes zero, and every
run releases its allocations. Nine linked C cases at each setting check
the callbacks and compare the full trace and result with both interpreters.
Section 18.25 of the oracle document gives the commands.

Disabling withdrawal, offering the owner alone, or skipping the lease
release failed all three tests. Losing the scheduler in an awaited callee
failed the fixture comparison and the C test. Passing the wrong root
handle, omitting the withdrawal callback, or polling twice on withdrawal
each failed the C test.

The twenty-third checkpoint, on 28 November, admits a cancellable,
nonfaulting host await in a spawned member under root cancellation. The
nine directives in `checked_member_cancel.core` exercise cancellation
before issue, withdrawal of several pending requests and cancellation
after one has completed. Two members start the same operation in reverse
spawn order. The older member’s lease is released first, then the younger
one’s. The host can resume the younger member first. Other cases cover
simultaneous root and member withdrawal, a noncancellable root or sibling
and a request bound inside a member’s awaited callee.

The fixture validates 86 certificates. Its nine runs and the two
`runs_family` directives of `e_cancel.core` give 44 native comparisons
with both interpreters at both widths and at `-O0` and `-O2`. The fixture
batch allocates fourteen vectors, three waiting lists and one callee
activation. The family batch makes zero allocations. Each run ends with
zero live allocations. Nine cases at each setting also link the public
C interface and compare the full trace and end with both interpreters.
Section 18.26 of the oracle document gives the commands.

Seven deliberate faults failed the linked C test. Three of them were
visible only there in the focused suite: issuing a request after inherited
cancellation, omitting the host withdrawal callback, and offering a
request address in place of the bound host handle. Waking only the first
member, adding a ready choice on inherited cancellation, skipping the
withdrawals on a root’s post-completion turn, or omitting lease release
also failed the native fixture comparison.

The twenty-fourth checkpoint, on 28 November, admits explicit `cancel pool`.
Six runs in `checked_set_cancel.core` cover a root and a spawned owner
issuing the command. Two sets have the same producer. Requests start in
reverse spawn order, and the two targeted leases are withdrawn and released
in spawn order before the owner calls `mark(9)`. A second cancel leaves
both releases at one. The sibling completes with its host write, or a
subsequent root cancellation withdraws its still-pending request. A member
that has finished retains its result. A descendant already waiting and a
child spawned by a cancelled parent both take the cancelled alternative.
The parent carries cancellation through a synchronous bridge into a fresh run.

The fixture validates 99 certificates. Its six runs, all five directives of
`e_cancel.core` (including spawning into the same set after cancellation),
and the Rails `run_cancel_demo` give 48 native comparisons with both
interpreters at the two widths and optimization levels. The three batches
allocate five, one and one waiting lists respectively. Each run ends with
zero live allocations. Three cases at each setting also link the public C
interface. Section 18.27 of the oracle document gives the commands.

Eight deliberate changes failed the focused tests. The linked host detected
an extra turn at `cancel` and a missing withdrawal callback. Withdrawing a
sibling, losing its pending callback, missing an existing or later descendant,
clearing an earlier cancellation, or leaking the member flag to its caller
each failed a native comparison.

The twenty-fifth checkpoint, on 28 November, admits a direct `run` of an
extern declared `faults`. The author chose fault propagation under
[E-Extern]. The host owns its by-value arguments, its exclusive writes
remain visible, and an effectful call records its arguments at issue and
the fault message before the caller unwinds. A capture binds no outcome
on this path.

The five cases in `checked_host_fault_run.core` validate 38 certificates.
In the recovery case the host takes the vector and the second lease,
writes 12 and reports `"lost"`. The trace then records release of the
caller's first lease before the contingency receives the message.
The remaining cases cover a normal payload, an escaping fault with
quotes in the message, withdrawal, and a host returning `cancelled`.
A noncancellable direct run also returns or faults. These seven cases agree
with both interpreters in 28 native comparisons across the two widths at
`-O0` and `-O2`. The five-case batch makes five counted allocations and
the two-case batch makes zero. Each run ends with zero live allocations.
The linked C host exercises all five cases at each setting, including a
heap-owned fault message and an untouched normal result slot.

`host_fault_rules.core` validates 29 certificates. Thirteen runs cover
synchronous calls, awaits, a member fault, rejection of invalid host
completions (including equal inputs and different exclusive writes on
repeated pure faults), and an absent host answer. Five compare with the erased
semantics. The checker accepts an escaping fault with permission and
refuses its unchecked counterpart under [F1]. The oracle reports
`X8 E-Unwind` on that counterpart. Six deliberate changes each failed a
test: omitting the fault event, dropping the exclusive write, returning
the wrong native tag, leaking a transferred input, ignoring fault
permission, and unwinding an awaited call before its ready turn.
Section 18.28 of the oracle document gives the commands.

The twenty-sixth checkpoint, on 28 November, admits a faulting host await in
a defined root that runs alone. The native backend already routed the host
completion tag through the ready choice. Removing the general refusal lets
the selected root enter the existing unwinder. Checks on awaits in task-set
owners and spawned members still diagnosed those paths at this checkpoint.

`checked_host_fault_await.core` validates 38 certificates. Its seven runs
exercise normal completion, a caught and an escaping fault, withdrawal,
a host returning `cancelled` and cancellation both before issue and after
fault completion. In the last timing case the host writes 12 and reports
`"lost"`. On the ready turn the C host can still see the new value and the
callee’s open lease. The selected root then releases the lease and recovers
at the boundary in the awaiting caller. A noncancellable operation returns
or faults both in a module without sets and in one with an unrelated set.
Across the two widths at `-O0` and `-O2` these cases give 44 counted native
comparisons with both interpreters and 44 executions with linked C hosts.
The seven-run batch allocates seven vectors, the noncancellable runs allocate
nothing, and every counted run finishes with zero live allocations.
Section 18.29 of the oracle document gives the commands.

Five deliberate changes failed the new tests. They returned a fault
before the ready choice, replaced it with a later cancellation, skipped
the cancellation poll before resumption, leaked the withdrawn vector,
or omitted the ready choice after a noncancellable completion.

The width setting selects the integer representation of `usize`. The LLVM module
still has no target triple or data layout, and these runs use the native
host ABI.

On 28 November, `a_faulting_owner_releases_completed_payloads` qualified a
direct host fault in a root that owns sets of non-suspending producers whose
results carry no obligations. The host selects a completion only once all
ready children finish. The root releases each undelivered result according to
its alternative. The three runs in `checked_owner_fault.core` validate 17
certificates and compare with both interpreters at both widths and optimization
levels. Six vectors are allocated per batch. Skipping the selected vector
field's release leaves two live allocations in the two-payload fault case.
A child that can still be waiting for the host remains outside this path.

The following checkpoint extends that case to children that yield at a
defined await or wait on their own task sets. It follows both edges when
checking whether a child can still be parked at host completion.
`nested_members_finish_before_the_owners_host_fault` checks a root, a
wrapper, an awaited owner and a leaf. The leaf records its effect before
the host answers. With a host await in that same leaf, the program still
runs in both interpreters and native emission diagnoses the pending-child
case. The positive fixture validates 28 certificates. Its two runs allocate
two vectors and two nested activations in total. Each leaf frame lives inside
its owner's activation, as the emitted member layout shows.

A lexical boundary may own a set in its work. When the host faults there,
`a_boundary_retries_after_releasing_its_own_set` checks that the contingency
sees the fault message and `recover` enters the loop with the preceding
attempt's frame and vector released. The success and retry scripts in
`checked_owner_fault_boundary.core` validate 19 certificates. They allocate
three heap member frames and three vectors across three attempts. Failing to
free the spare frame on the fault path leaves an allocation live after retry.
Explicit faults, termination and supervision in owners still have diagnostics.

A host fault can reach the owner through a chain of defined awaits.
`an_awaited_host_fault_unwinds_through_the_set_owner` follows two awaits
with two live heap-frame children. The host writes the borrowed cell on
both paths. A normal return delivers the result and closes the owner's
lease. A fault releases the lease after both child effects. The two scripts
in `checked_owner_fault_relay.core` validate 34 certificates. They allocate
four frames and four vectors in total. A third checked script faults early
in the same callee, before the host is reached. Neither child runs in the
interpreters and the backend rejects the program.

The fifth checkpoint qualifies partial delivery and the host callback order.
`a_host_fault_after_delivery_releases_only_the_remaining_set_state` exercises
a set with one undelivered result and a set with only its spare frame left.
Both runs keep the delivered vectors in the owner. The three scripts allocate
six frames and six vectors and finish with zero live allocations.
`a_linked_host_observes_the_ready_owner_before_unwind` checks the owner
lease and the written cell at the ready callback. Skipping that callback
only on the fault path makes the C host fail in `vn2_release_lease`.

Together the five fixtures validate 128 certificates and compare twelve
runs with both interpreters, including 48 counted native comparisons and
eight executions with a linked C host. Section 18.30 of the oracle document
gives the commands. At that checkpoint RB9 still owed parked children, undelivered results
carrying obligations, faults from members, capacity and generated task comparisons. This checkpoint raised the order in which [E-Stop] releases resources
of different siblings. Both interpreters
release completed siblings in spawn order even when they finished in reverse.

At the fifth checkpoint the full gate passed 251 Rust tests. The earlier
slices produced 72,624 native runs and 31,115 mutants. All eleven reference
files matched byte for byte. Across the two integer widths, the task fixture
sweep compiled 76 modules and diagnosed the other twelve.

On 28 November the author chose spawn order for sibling stops in [E-Stop].
`checked_stop_order.core` makes the younger task finish first. On normal
delivery the owner closes its lease first. On an escaping host fault the
older lease is released first. Both interpreters check the two traces.
`stopping_siblings_follows_spawn_order_after_reverse_completion` also
requires the opposite fault trace to fail. Native support for this case
is qualified in the following checkpoints.

The native set now tracks spawn order alongside its completion queue for
producers with obligations in their results. Taking a result removes it
from both orders in constant time. On a host fault the set visits its
remaining results oldest first. `native_stop_releases_completed_leases_in_spawn_order`
compares normal delivery and fault cleanup with both interpreters at both
widths and optimization levels, with zero allocations in this fixture.
Using the completion queue during stop reverses the two release events.

`a_reused_frame_rejoins_the_end_of_the_spawn_order` exercises a set with
three heap frames. The middle child finishes first and its delivered frame
is reused for a fourth spawn. The replacement finishes ahead of both older
siblings. The normal trace closes leases 2, 4, 3, 1. On a fault the owner
has already closed lease 2 and the set releases 3, 1, 4.
`checked_stop_reuse.core` validates 40 certificates. The two runs allocate
six frames in total. Preserving the old position of the reused frame would
release lease 4 before an older sibling.

A fault can now stop a child parked in a direct host await whose contract
has no `cancelled` alternative. The emitter gives that operation a withdrawal
callback where a faulting owner can stop its member. The owner detaches
that set's parked frames from the scheduler, visits the members in spawn
order, withdraws each pending request, releases its by-value inputs and
unwinds the member's live scopes. The stop resumes no source statements.
The supported producer may have loops and multiple direct noncancellable
host awaits. Nested awaits, nested sets and lexical boundaries in the
parked producer still require further work.

`an_owner_host_fault_withdraws_a_parked_member_and_stops_its_activation`
compares three scripts in `checked_stop_parked.core`. In the mixed-state
case the first child is parked. Its request owns lease 2 and a vector, its
activation owns lease 1, and the already finished sibling holds lease 3.
The fault releases 2, 1, 3. Selecting the child's host completion first
transfers its inputs to the host and the fault releases 1, 3. A normal
return drains both results. The fixture validates 36 certificates, allocates
six times across the three runs and ends with no live allocations. A
cancellable variation runs in both interpreters and native emission
diagnoses it.

The fifth checkpoint checks the lifetime of a parked request at the C
boundary. The host observes selection of the faulted owner with the bound
lease and vector still live. Withdrawal relinquishes the request before
the first release. Normal completion consumes its inputs exactly once.
Removing the withdrawal call and dropping the release of a live member
local each make the linked test fail.

`stopping_an_inner_set_preserves_the_outer_parked_request` keeps a caller's
child parked while an inner owner stops its own child and recovers. Only
the caller's request subsequently completes. The normal run completes both.
`a_parked_stop_uses_the_live_scopes_at_the_selected_wait` stops a member at
either of two waits in a loop. Its inner and outer leases unwind in order
at both sites. The later stop also releases the moved request input first.

The five fixtures validate 154 certificates. Their eleven runs give 44
counted native comparisons, each ending with zero live allocations, and
the linked C host runs twelve cases across the two widths at both optimization
levels. Section 18.31 of the oracle document gives the commands. RB9 remains
open for cancellable or nested waits in stopped members, fault delivery
from members, capacity and generated task comparisons.

At the end of this batch, 258 Rust tests passed. The full earlier-slice
campaigns reproduced 72,624 native runs and 31,115 mutants across eleven
byte-identical reference files. The task fixture sweep compiled 86 LLVM
modules at the two widths and reported backend diagnostics for the other
twelve.

On 29 November,
`a_withdrawn_child_runs_its_cancelled_arm_only_if_selected_before_stop` checks the
ready turn after the host returns an owner fault. Root cancellation on that turn
withdraws the child's request and releases its transferred lease. If the host
chooses the child next, its cancelled arm calls `mark` before the owner unwinds.
If the owner runs first, the child never calls `mark`. Replacing the child choice
with the owner choice rejects the marked trace. The five directives in
`checked_stop_cancel.core` run in both interpreters and the checker validates 36
certificates. Native support for this timing is still draft at this checkpoint.

The native backend now stops a member at a direct cancellable host await.
Detaching an unfinished member clears its originating set and decrements the
scheduler count for its current state. Its resume point identifies the live
activation. A still-pending request is withdrawn and its inputs are released. If
cancellation already did that work, only the activation unwinds. Completed members
retain their result tag and originating set.
`native_stop_releases_a_cancellable_request_or_its_woken_activation` compares all
five scripts at both widths and optimization levels, with ten allocations per
batch and zero live at each exit. Classifying a newly ready member as a completed
result loses its retained lease in the owner-first script.

A cancelled child that wins the ready turn can reach another host await before the
owner unwinds. In
`a_woken_member_can_reach_a_second_wait_before_its_owner_stops_it` the second
await inherits cancellation. It releases lease 3 before issuing a request. If the
owner runs next, the child unwinds its loop-local lease 2 and outer lease 1. If
the child runs again, it closes lease 2 and returns lease 1. Stopping at the first
resume point or releasing the second request's inputs again changes the trace. The
four scripts in `checked_stop_cancel_reentry.core` validate 26 certificates and
allocate five times across each native batch.

`recovering_an_inner_owner_detaches_only_its_ready_and_parked_members` exercises
two sets with the same producer on one scheduler. At fault delivery, cancellation
wakes the caller's child and one inner child. A second inner child remains parked
in a noncancellable operation. The selected inner owner stops both of its children
and recovers. The next ready offer contains only the caller's child, which runs
its continuation once. Charging the woken inner child against the waiting count
leaves a spurious second ready choice. The fixture also covers recovery without
cancellation and normal delivery of all three results. Its three runs validate 30
certificates and allocate eleven times per native batch.

The linked C host observes the request identity and its live inputs when it
receives a withdrawal. Following cancellation at fault delivery, its next ready
offer contains the owner and the child. If the child runs first, the host observes
the child's mark and then a single ready owner. Withdrawing the woken child again
and interpreting its resume point as a result tag each fail a host assertion.
Across the three cancellable-stop fixtures, the checker validates 92 certificates.
Twelve scripts give 48 counted native comparisons at both widths and both
optimization levels, each ending with zero live allocations. The linked C host
also replays five of those scripts at each of the four settings. The task fixture
sweep compiles 92 LLVM modules and checks 12 outstanding diagnostics. Section
18.32 of the oracle document gives the commands. RB9 remains open for stopping a
nested await, member fault delivery, capacity and generated task comparisons.

The fifth gate passed 263 Rust tests, including all three native fixture
comparisons and the linked host. The full earlier-slice campaigns reproduced
72,624 native runs and 31,115 mutants. All eleven reference files were
byte-identical. The task suite ran 322 directives, including 291 comparisons
with the erased semantics, with zero failures.

The nested-stop witness of 29 November follows a child which keeps lease 1
in its caller and lease 2 in the awaited callee's loop. A fault at the first
host wait releases 2 then 1. At the second wait the host also holds lease 3.
That request is withdrawn first, followed by releases 3, 2 and 1. Normal
return closes the local and delivers the caller's result. The three scripts
in `checked_stop_nested.core` validate 27 certificates and agree in both
interpreters. Reversing the two activations' releases rejects both fault
traces. Native support for this case is draft at this checkpoint.

Native stop now follows the member's saved chain of defined awaits to a
parked nonfaulting host operation. Each caller releases its borrowed-operand
temporaries and live scopes after its callee has unwound, and frees the
callee's activation. The three nested-stop runs agree at both widths and
optimization levels. Each batch allocates three activations and four joint
host offers. Omitting the activation free leaves a live allocation on the
fault path. Child sets and lexical boundaries on this chain still fall
outside this case.

A child woken by cancellation can bind its next callee and yield before
the callee starts. On this stop path the native backend releases the
callee's bound parameters in reverse declaration order, followed by the
caller's live values. Borrowed inputs stay with their owner. This applies
to a callee with an allocated activation and to one that runs to completion
on its first turn. The four schedules in `checked_stop_nested_bound.core`
validate 45 certificates. Choosing the callee first calls `mark` with the
borrowed vector. Choosing the owner first stops the callee before that
call. Releasing parameters in declaration order would swap leases 3 and 2
in both pre-entry traces. Each native batch makes ten allocations.

The recursive witness `checked_stop_nested_recursion.core` uses the same
control as the spawned member and as its own awaited callee. At depth two,
each invocation has a different lease and vector. On a fault at the leaf,
the trace releases leases 1, 2 and 3. If the host completes the leaf first,
all three invocations finish with their own vectors and the later fault
releases no result resource. A direct stop at depth zero covers the member
frame alone. The four scripts validate 21 certificates and each native batch
makes twenty allocations. Removing the two generated stop-path frees leaves
two live allocations on the recursive fault. In the preceding checkpoint,
deliberately reversing bound-parameter cleanup changed both pre-entry traces.

The linked C host in `the_linked_host_withdraws_the_request_in_the_suspended_callee`
receives the same request object, lease and vector throughout its lifetime.
The defined await adds a turn before issue. At the post-fault ready choice,
cancellation has already withdrawn the leaf's request and released its input.
Selecting the child calls its mark. Selecting the owner releases the caller's
retained lease before the completed sibling's payload. Omitting that caller
release fails the linked host's ordering assertion.

The four nested-stop fixtures validate 133 certificates. Their sixteen
schedules give 64 counted native comparisons across both widths and
optimization levels, with zero live allocations at every exit. The linked
host exercises five of the schedules at all four settings. The task fixture
sweep compiles 100 LLVM modules and checks twelve outstanding diagnostics.
Section 18.33 of the oracle document gives the commands. RB9 remains open
for child sets and lexical boundaries in stopped members, member fault
delivery, capacity and generated task comparisons.

The fifth gate passed 268 Rust tests. The task suite ran 338 directives,
including 307 comparisons with the erased semantics, with zero failures.
The full earlier-slice campaigns reproduced 72,624 native runs and 31,115
mutants. All eleven reference files were byte-identical.

The lexical boundary witness of 29 November distinguishes an external stop
from the child's own fault. In `checked_stop_boundary.core` the parked
request holds lease 3, the protected work holds lease 2, its boundary has
lease 4 in its care, and the member holds lease 1. The owner fault releases
3, 2, 4 and 1 without a contingency event. Completing the host request lets
the child raise its own fault, report its message, retire the captured
lease in the contingency, and recover. Reversing the work-local and captured
lease releases rejects the external-stop trace. All three directives agree
in both interpreters and validate 36 certificates. Native emission at the
start of this checkpoint diagnoses the faulting host await in the owner.

Native stop now releases the values in a lexical boundary's care after
unwinding the locals of its work. The three scripts agree at both widths
and optimization levels, with six allocations per batch. Omitting release
of the capture loses lease 4 on external stop. On local fault the capture
passes to the contingency, which retires it once. Native qualification at
this checkpoint covers a boundary with at most one capture whose type may
hold a completion obligation. The core specifies when boundary captures
are released but leaves the relative order of two captured resources
implicit. The two-resource variation runs in both interpreters and still
receives the native diagnostic pending that choice.

In `checked_stop_boundary_layers.core` the inner boundary holds lease 5,
and the outer boundary holds lease 4 plus a vector. A stop releases the
request's lease 3, the innermost work's lease 2, then 5, 4 and 1. When the
child instead raises its own fault, the inner contingency retires 5 and
escalates. The outer contingency receives the message, retires 4 and
recovers. Flattening the captures into the outer scope would change the
stop trace. Omitting the captured vector's cleanup would leave a live
allocation. The three runs validate 46 certificates and each native batch
allocates nine times.

`checked_stop_boundary_wake.core` puts the cancellable host wait in a
defined callee of the protected work. Both ready choices start with the
owner's host fault and withdrawal of the child's request. If the owner runs
first, stop crosses the callee, releases the work local and captured lease,
and bypasses the contingency. If the child runs first, its own subsequent
fault hands the capture to the contingency, which reports and retires it
before the owner unwinds. Running the contingency in the owner-first case
would add two host events to that trace. All five scripts agree at both
widths and optimization levels, validate 40 certificates and allocate
fifteen times per native batch.

The linked C host checks that the request, protected local, captured lease
and member input are all live at withdrawal. On owner stop it observes
release of the local before release of the capture. On local recovery the
contingency receives the original message and retires the capture. The host
also checks the ready count after cancellation. It rejects two changed
modules, one omitting the capture release and one releasing it before the
work local. A third change in the counted harness leaves the outer captured
vector live after a nested stop.

The three boundary-stop fixtures validate 122 certificates. Their eleven
schedules give 44 counted native comparisons with zero live allocations
at every exit. The linked host repeats five schedules at both widths and
optimization levels. The task fixture sweep compiles 106 LLVM modules and
checks twelve diagnostics. Section 18.34 of the oracle document gives the
commands. At this checkpoint RB9 still owed the order among multiple resource
captures at one boundary, stops that reach a child's own task sets, member fault delivery,
capacity and generated task comparisons.

The fifth gate passed 274 Rust tests. The task suite ran 349 directives,
including 318 comparisons with the erased semantics, with zero failures.
The full earlier-slice campaigns reproduced 72,624 native runs and 31,115
mutants. All eleven reference files were byte-identical.

On 30 November the author chose written capture order for [E-Stop]. The
five schedules in `checked_stop_capture_order.core` bind two leases in one
order and capture them in the other. A stop releases the protected local
and then the leases in capture order. Local recovery retires them in the
order of the contingency's statements. Reversing only the capture list
changes precisely the two owner-stop traces. Both interpreters give the
specified traces for either list. The fixture validates 46 certificates.

The native backend now accepts both capture orders. The saved contingency
slots already follow the written list. Removing the guard against a second
resource gives the two orders and five schedules 40 counted native
comparisons at both widths and optimization levels. Every exit has zero
live allocations. Before the change the backend refused the checked example
at the owner's faulting `fetch`.

A captured record is released field by field before the next capture.
In `checked_stop_capture_pair.core` the fields hold leases 6 and 5, and
the next capture holds lease 4. The stop trace releases 6, 5, 4. Local
recovery unpacks the record and retires 4, 5, 6. The fixture validates
56 certificates. Three scripts agree in both interpreters and in twelve
counted native runs. Changing the stop trace to 6, 4, 5 or 5, 6, 4 makes
the script fail.

A stop visits just the boundaries the member has entered. In
`checked_stop_capture_layers.core` the owner can stop the member before
the inner boundary exists. The outer list then releases leases 4 and 6.
After inner entry its list releases 7 and 5 before the outer list releases
4 and 6. A fault from inside the child can instead escalate to the outer
contingency. The four schedules validate 55 certificates and give sixteen
counted native comparisons. Swapping either pair or visiting the outer
boundary first makes the stop trace fail.

The linked C host exercises both written capture orders at both widths
and optimization levels. It checks all five schedules for each order,
giving 40 linked runs. With a pending request it observes withdrawal
before local and capture releases. After cancellation it can select the
owner to stop the child or the child to enter its contingency. A changed
module that reverses the two release calls fails on the identity of the
first handle. Omitting the second call leaves a live lease when the
member input releases.

The three new fixtures validate 157 certificates and have twelve scripts.
Including both orders of the two-lease fixture gives 68 counted native
comparisons with zero live allocations at every exit. Of 124 CLI emissions
at the two widths, 112 compile and the other twelve give their expected
diagnostics. Section 18.35 of the oracle document gives the commands.
RB9 remains open for stops through child-owned task sets, faults delivered
by a member, capacity and generated native task comparisons.

The fifth gate passed 278 Rust tests. The task suite ran 361 directives
with zero failures, including 330 comparisons with the erased semantics.

On 2 December 2026 (Claude, holding Astra's claims on codegen with the
author's leave) the native backend began to stop the ready members of an
owner that unwinds in its own turn ([E-Stop]). That covers a `fault`,
`escalate` or `supervise` in the owner, a call that faults, and such a
statement in a defined control that the owner awaits. Before that the
backend refused all of them, the reason in 25 of the 34 programs of
seeds 1 to 300 that it refused at `0eec87c`. A member stopped before its first turn releases
the inputs of its spawn, the last first. A member stopped where it gave
up its turn at a defined await unwinds as at a host await.
`checked_owner_unwinds.core` has 12 runs, compared natively with their
allocations. The "early" variant of `an_awaited_host_fault_unwinds_through_
the_set_owner` asserted a refusal before. Now it is a native comparison,
because the backend can compile it; the test asserts more than it did.
Six breaks each fail one of the two tests. The backend still refuses
the owner while a member that it cannot stop is ready: one that owns a
set, or that awaits a host operation that may fault. It also refuses a
producer that says `faults` ([E-MemberFault]). Oracle section 18.36 gives
the commands. Over seeds 1 to 300 of slice 4 the backend now refuses 20
programs in 80 compilations, where it refused 34 in 136. The 42,808
compiled runs end as the oracle's (40,432 before), making 61,332
allocations and releasing each. Of the 20 programs, 15 have a producer
that says `faults`, and 5 a member that cannot be stopped yet. RB9
remains open for those, for stops through child-owned task sets, and for
capacity.

On the same day (Claude, with the same leave) the native backend began to
deliver the fault of a member ([E-MemberFault]), the last kind of those 15
programs. The member leaves its set, and its message waits in the
scheduler; no loop gives another turn before the owner takes it. After
each wait of a root task the activation that holds the set takes the
fault at its await, after what the wait still holds is given back: the
bound inputs of a callee that has not begun, a host request withdrawn
with its inputs (RT2), or a result that the host gave and the owner has
not bound. Any activation above the owner is stopped and returns -4 to its
caller. A member that waits inside a defined control that may fault can be
stopped now. `checked_member_faults.core` has 21 runs, compared natively
with their 17 allocations; the test asserts the refusal of an owner that
runs in a member and of a member that faults while it owns a set. The
diagnostics test asserted the refusal of a producer that says `faults`;
it compares that program natively now, because the backend compiles it.
Seventeen breaks each fail the test. Oracle section 18.37 gives the commands.
Over seeds 1 to 300 of slice 4 the backend now refuses 5 programs in 20
compilations, each with a member that it cannot stop yet; the 45,416
compiled runs end as the oracle's (42,808 before), making 67,214
allocations and releasing each. `fault.rails` and `nested-fault.rails` of
`experiments/coroutines/v2/` compile, and take 0.22 to 0.33 times the time
of their Rust baseline (RB6). RB9
remains open for those 5 programs, for a member's fault delivered in a
member task, for stops through child-owned task sets, and for capacity.

The same day (Claude, with the same leave) the native backend began to
stop a member that owns a set. Stopping it ends its scopes, and the release
of its set stops the members left in it in spawn order ([E-Stop],
[E-Unwind]): a grandchild is stopped, its host request withdrawn and what
it holds released, before the rest of its parent's scope and before the
next sibling. `register_member` registers the members of the sets that a
member and the controls it awaits own, however deep; a member blocked at
`await next` of its own set has a stop continuation there; and
`vn2_detach_members` takes such a member out of neither count, where it
took it out of the ready count. `checked_stop_owned_sets.core` has 15 runs,
compared natively with their 12 allocations. Three programs that the tests
asserted to be refused compile, and the tests compare them natively: a
member owning a set stopped before its first turn, a member that owns a
set and faults, and the chain of `checked_owner_fault_nested.core` with a
host wait at its bottom, with a run in which the owner's fault withdraws
it. Five breaks each fail the test. Oracle section 18.38 gives the
commands. Over seeds 1 to 300 of slice 4 the backend now refuses 2
programs in 8 compilations; the 46,040 compiled runs end as the oracle's
(45,416 before), making 67,912 allocations and releasing each. RB9 remains
open for those 2 programs (a member that awaits a host operation that may
fault, and a member's fault whose owner runs in a member) and for
capacity.

The same day (Claude, with the same leave) the native backend began to
deliver the fault of a member to an owner that runs in a member task
([E-MemberFault]). A set made in a member task records that task, and
when its member faults the scheduler gives the task the turn at once, as
no task may take one before the fault is delivered: a task blocked at
`await next` is made ready, and one parked at a host operation is
unparked with no completion (tag -5). Each wait of a member task asks
for the fault where it resumes: the activation that holds the set takes
it, after the wait gives back what it holds (the bound inputs of a callee
that has not begun, the host request withdrawn with its inputs (RT2), or
a result that the host gave and the task has not bound), and an
activation above it stops and returns -4 to its caller, which asks in
turn; an activation that has not begun stops at once. A fault that leaves
the member task goes to the owner of its set in the same way.
`checked_member_owner_faults.core` has 16 runs, compared natively with
their 11 allocations, and the program that the member-fault test asserted
to be refused (an owner in a member that takes the fault in a boundary)
is compared natively now, with its 1 allocation. Ten breaks each fail
the tests. Oracle section 18.39 gives the commands. Over seeds 1 to 300
of slice 4 the backend now refuses 1 program in 4 compilations; seed 216
compiles, and the 46,248 compiled runs end as the oracle's (46,040
before), making 68,886 allocations and releasing each. RB9 remains open
for seed 26 (a member that awaits a host operation that may fault) and
for capacity.

The same day (Claude, with the same leave) the native backend began to
compile a member that awaits a host operation that may fault, directly or
through a defined control. The fault that the host gives unwinds the
member from its await as a faulting callee does, and a fault that leaves
the member goes to the owner of its set ([E-MemberFault]); nothing of
this was missing but the two refusals. Such a member can be stopped now:
its operation is withdrawn and what it was given released.
`checked_member_host_faults.core` has 8 runs, compared natively with
their 1 allocation, and the program that the diagnostics test asserted to
be refused (a member awaiting a `read` that may fault) is compared
natively now, with a run in which the host faults. Three breaks each fail
the tests. Oracle section 18.40 gives the commands. Over seeds 1 to 300
of slice 4 every program compiles; the 46,536 compiled runs end as the
oracle's (46,248 before), making 69,908 allocations and releasing each.
RB9 remains open for capacity.

On 3 December (Claude, with the same leave) the native harness became the
instrumented profile of [E-Exhaust]: a run's capacity, which the script
gives, bounds what `push`, `insert` of a key that is not there, `append`
(by the sum of the two lengths) and `spawn` make, and a step past it ends
the run `exhausted` before it changes anything. Nothing is released and
nothing of the run is counted live, and the next run of the batch starts
afresh. Compiled code outside the harness asks nothing. `script::native_runs`
and `vn2 fuzz --native` keep the runs that have a capacity, and those that
end `exhausted`, which they left out before.
`checked_exhaust.core` has 26 runs, compared natively with their 39
allocations, beside a program with a map that it never inserts into;
twelve breaks each fail the test. Oracle section 18.41 gives
the commands. Over seeds 1 to 300 of slice 4 every run of the oracle is compiled now,
the 11,634 with a capacity among them: the 69,804 compiled runs end as
the oracle's (46,536 before), 1,658 of them `exhausted`, making 98,558
allocations and releasing each but those of the exhausted runs. What the
review named for RB9 is done. RB9 stays open because `codegen/tasks.rs`
still has five refusals that no test and no program of seeds 1 to 300
reaches. Two of them, an owner that may unwind or take a member's fault
while a member that it cannot stop is ready, look unreachable, since
`StopTargets::new` registers every producer of such an owner; a producer
that terminates cannot be one, since `terminate n` is in an entry control
only, which is not async. The other two, a faulting host await and a
faulting call in an owner whose members cannot be released at a host wait,
are reached by a checked program: an owner whose member waits for the
host, and which awaits a control that does not fault because a boundary in
it takes the fault of the host operation it awaits. `check_owner_awaits`
follows the awaits into callees that cannot pass a fault on, so it refuses
a fault that never reaches the owner.

Closed the same day (Claude, with the same leave). A fault that a host
gives reaches the owner only through awaited controls that declare
`faults` ([F1]), and only when no task is ready; an owner that awaits such
a control has every member that waits for the host registered by
`StopTargets::new`, and the others are blocked or done. So
`check_owner_awaits` and `members_can_stop_at_host` are gone, and the
owners of `checked_owner_caught_faults.core` (an awaited control that takes
the host's fault in a boundary, and one that takes it from a control that
passes it on) compile: its 6 runs are compared natively with their 6
allocations, the host's choice between two waiting operations. The other
three refusals are assertions of what the backend already ensures: every
member of an owner that may unwind in its turn, or that a member's fault
may reach, is registered, and no producer terminates. No construct of
slices 1 to 4 that the checker accepts is refused by the backend now.
`checked_core_programs_of_slice_four_run_natively_as_the_oracle_does`
(`v2/tests/backend_slice4.rs`) holds it as the test of slice 2 does: every
core file of `v2/tests/slice4` that the checker accepts whole, 60 files
with 376 runs, runs in compiled code to the end and the trace of the
oracle, and the 8 files that it does not accept are named. Breaks: with
`tasks.rs` as it was before, both tests fail on the refusal; with the
members of an owner that unwinds registered only where they wait for the
host, or those of a fault unit not registered, an assertion fails in the
tests of owner unwinding and member faults. Oracle section 18.42 gives
the commands. Seeds 1 to 300 of slice 4 in the full gate of this
checkpoint give the 69,804 compiled runs of the campaign above, number for
number, and no assertion fails.
The earlier-slice campaigns reproduced 72,624 native runs and 31,115
mutants. All eleven outputs were byte-identical to the previous full gate.

**RB10.** Found on 23 November by the first generated programs of slice 2 in
compiled code, and closed. The functions emitted for a variant or an outcome
(equality, order, clone, destruction) defined one local name once for each
constructor with components, so a type with two such constructors did not
compile; and the destruction of a captured outcome without components
indexed into a number. No program of the suite had either type: 2 of the
first 30 generated programs had the first, and 5 of 300 the second.
`vn2 fuzz --slice 2 --native` holds both.

**RB11.** Found on 23 November on reading the code, and closed. What a
boundary has in its care was destroyed only where the work fell off its end:
where the work ended by `■`, `□` or `↑`, it leaked ([E-Boundary]). It ends
with the scope of the work now. No test could observe a leak, so the native
harness counts allocations since 23 November: in the module it compiles,
every call of `malloc`, `realloc` and `free` goes through a function that
keeps the number of live allocations; the harness frees what it kept itself
(what a host was given by value, the places it lent to the entry control and
those its hosts lent); and a run that ends with a number other than zero
ends `undefined`, which no run of the oracle does. With the repair of this
finding taken out, run 10 of `cares` in `checked_faults_and_boundaries.core`
ends with one allocation live at `-O0` and at `-O2`.
`a_run_of_compiled_code_that_leaves_an_allocation_live_is_seen` takes the
release of a string out of the compiled text of the checked files and
requires that the count sees it: 40 of 116 runs. So [R4] is tested on every
run of compiled code. How much that tests is the number of allocations,
which `vn2 fuzz --native` prints: the 23,432 runs of 300 programs of slice 2
make 26,768, the programs of slice 1 none (they have no data), and the
checked files of the suite 78 (`erased_nested_ownership.core` none). The
first campaign with the count found RB12; the suites of slices 1 to 3 had
nothing live. Limits: the count is one number for a run, so a leak and a
second release in one run would cancel; it is the harness that counts, so a
program linked to a C host is not counted; and a value on the heap that a
host is given was rare in the generated programs of 23 November (one of the
first 60 of slice 2).

**RB12.** Found on 23 November by the allocation count of RB11, in the
program of seed 107 of slice 2, and closed. The layout that the erased
semantics and compiled code share (RB1) gave a name of the bodies around a
boundary the state in which the work left it on every history after the
boundary, also on those on which the boundary did not run; and after a loop
it asked only which `□` had ended the loop, so on a history on which the
loop did not run, a name that was moved before the loop counted as there. A
name that counts as moved is not destroyed, and one that counts as there is
destroyed again. `checked_skipped_bodies.core` has five controls for it.
Before the repair 5 of its 10 runs differed in compiled code, at both
levels: an allocation left live, which only the count sees; a connection
not released under a fault; one released twice; and two runs that the
allocator ended for a second free. The two with a connection differed in
the erased semantics too. No run of the 900 generated programs had shown
it there, where it needs a fault after the body that did not run. After a
boundary a name is now as the work left it where the site has its
alternative, and as it was before otherwise; after a loop, as the `□` left
it that ended the loop, and as it was before where none did ([R4] of the
core says so since).

**RB13.** Found on 24 November with the native driver of RO6 and RO11, and
closed. A call of an extern control passed an argument `&bool` or `&~bool`
as the address of a byte in a temporary that held a copy of the value. A
host that wrote behind it wrote the copy, which nobody read again, and a
borrow that it lent from it pointed at the temporary, so a write through
that borrow was lost too. The call passes the place itself now, as for
every other type behind a borrow: a `bool` is a byte that holds 0 or 1.
`flips` and `flips_through_a_slot` of `checked_host_places.core` hold it.

**RB14. Closed on 2 December 2026.** Found on 2 December 2026 by the measurement of the kernel
`first_match` (RB6). `vn2 emit-llvm` writes no declaration of `%vn2.vec`,
`%vn2.string` and `%vn2.map` for a program whose only payload is a borrow,
and then uses `%vn2.vec` in a `getelementptr`, so clang refuses the module
("base element of getelementptr must be sized"). `emit_type_decls` in
`codegen.rs` declares the three only where the program has a struct, a
variant, an outcome declaration, a boundary, a map or a registered layout,
and a vector or a string that is read only through a parameter sets none of
them. The native harness of the tests declares them in every module, so no
test met it. The reproduction is `v2/tests/open/rb14_borrowed_payload_only.rails`
(`head(values: &[u32]) ■ found {value: &u32 ∈ values} │ missing`); with
`found {value: u32}` the module is valid. Until it is fixed, the measurement
harness of the kernels adds the three declarations to a module that uses a
type it does not declare, and says so in its results; the code is unchanged
by it.
Closed the same day: `emit_llvm` declares the three wherever the text of
the module names one, whatever the registry holds. Test:
`a_module_whose_only_payload_is_a_borrow_declares_its_types_rb14`
(`v2/tests/backend_slice3.rs`), which compiles the module of the
reproduction with a C host that calls it, at both widths, `-O0` and `-O2`;
with the old condition it fails as clang did. The reproduction left
`v2/tests/open/`. The harness of the kernels no longer has declarations to
add, and its results say so (`aggregate_types_added_rb14` false).

**RB15. Closed on 2 December 2026.** Found on 2 December 2026 by the measurement of the kernel
`partition` (RB6). `take(values)` gives its tail in the buffer of its
operand, and moves the remaining elements to the front of it first (the
`memmove` of `BuiltinOp::Take` in `codegen.rs`), so a loop that consumes n
values by `take`, as `docs/v2/corpus/library/partition.txt` does, moves
n(n − 1)/2 of them: 8,386,560 u32 for 4,096 values, and 78 times Rust's
time, whose `IntoIter` advances a cursor (`experiments/partition/README.md`,
section "Villanelle v2"). It is v1's cost of `vector_take` again (the same
README, above). The tail cannot simply start one element later in the same
buffer, since `free` needs the start of the allocation: the vector needs the
offset of its data somewhere (a field, or the capacity counted from the
start of the allocation), or `take` another lowering. Nothing in the suite
measures it; the measurement of `partition` is the reproduction.
Closed on 2 December 2026 (oracle section 16.17): the tail of `take` is the
rest of the same buffer, its `data` one element on, and the top bit of its
capacity marks it a tail, with the elements between its storage and `data`
counted in the other bits. A tail has no room of its own, so `push` and
`append` move it into a buffer of its own first (since the same day, to the
front of its own storage, with no allocation: oracle section 16.20). `@vn2_vec_release` frees
the storage of any vector, a tail's included. The C interface gives a host
`VN2_VEC_TAIL` and `vn2_vec_storage`. Tests:
`v2/tests/slice2/checked_take.core` (29 runs, each path from a tail,
compiled as the oracle runs them, with the allocations live after each run
counted) and
`a_host_frees_the_tails_that_compiled_code_gives_it_by_their_storage_rb15`.
In the latter a C host sees the tails, frees them by their storage, and
checks every request of the module with guard bytes and a table of live
blocks. Fourteen breaks each fail one of them. Measured (RB6): the
partition of 4,096 values consumed by `take` took 77 times Rust's time and
takes 1.13 times, within 1.2× on all seven inputs; the rotation of the
library by `take` took 126 times and took 2.18 times, and takes 1.25 times
since a tail grows in its own storage and a static vector is copied on its
first `take`, so that the capacity `take` leaves is one select (oracle
sections 16.20 and 16.21), 1.23 times the same algorithm in Rust. A first lowering released the storage when the
last element was taken, with a test of its own in each step, and was
rejected (1.267 on the complete partition; `experiments/partition/README.md`).
A limit is left: on a 32-bit
target a vector of elements of size zero reaches the bit after 2^30
pushes, and compiled code reports no exhaustion.
The same day `pop_first` got the same lowering for maps, whose drain from
the front moved n(n − 1)/2 entries (oracle section 16.18; tests
`v2/tests/slice2/checked_pop_first.core` and the maps of the host test above;
seven breaks): the drain of 4,096 keys took 23.9 times `BTreeMap`'s time and
takes 0.30 times (RB6).

**RB16. The C interface is not C for some names. Closed on 2 December 2026.**
Found on 2 December 2026 while the names of instances were given symbol
names (oracle section 16.19). `emit_c_header` writes the names of
parameters and of fields as they are, and a name of the core that is a word
of C is no name there: `control pick(default : u32) ■ { value {v : u32} }`
gives a header that clang refuses ("'default' is a keyword"). The tag
constants are `VN2_<CONTROL>_<ALTERNATIVE>` in capitals, so a control `a_b`
with an alternative `c` and a control `a` with an alternative `b_c` give one
constant `VN2_A_B_C`, and clang refuses the second definition where its
index differs ("macro redefined"); controls `f` and `F` meet so too. The
module itself is valid; only a C host that includes the header fails. A
repair is a rule for these names as `codegen::symbol_name` is for declarations
(a suffix after a word of C; a separator that no name holds between the two
parts of a constant), and a refusal where two would still meet.
Closed on 2 December 2026 (oracle section 16.22): `codegen::c_name` writes a
word of C and a name in capitals with `_` after them and a name that begins
with `_` after `vn2`, for the fields of a struct and the parameters of an
entry, and `codegen::check_c_names`, which `vn2 emit-c` asks, refuses a
program in which two fields of a struct, two parameters or result slots of
an entry, or two tag constants (or one and a macro of the header) would
meet. No separator was found that no name can hold, since names hold `_`,
so the constants are refused where they meet. Test:
`a_field_or_parameter_that_is_no_name_of_c_is_renamed_and_two_alike_are_refused_rb16`
(`v2/tests/backend.rs`), which a C host's run, `vn2 emit-c` and six refused
programs hold; ten breaks each fail it.

**RB17. Compiled code does not end an execution `exhausted` where the host
refuses storage. Closed on 3 December 2026.** Found on 3 December 2026 while the harness got capacities (RB9,
oracle section 18.41). [E-Exhaust] ends an execution `exhausted` where a
step would make a length or a count greater than `usize.max`, and the host
may refuse storage. Outside the harness, compiled code asked neither for
`push`, `insert` and `append`: `@vn2_vec_grow`, the grow path of
`@vn2_map_insert_<mid>`, `@vn2_vec_own` and the other helpers used what
`malloc` and `realloc` gave without asking whether it was null, and nothing
asks whether a length would pass `usize.max`, which elements that take room
cannot reach before the storage runs out, but a vector of a struct without
fields can, at 32 bits after 2^32 pushes. The task runtime asked both
(`@vn2_spawn` against `usize.max`, the frames and lists of the scheduler
against null) and trapped, which ends the process.

The refusal was closed on 3 December 2026 (oracle section 18.43). Each of
the sixteen kinds of request for storage that compiled code makes asks
whether it was given it (`codegen::emit_storage_check`: a null pointer for a size that is
not zero) and calls `@vn2_exhaust`, which traps in a program and goes back
to `@main` in the harness, as the traps of the task runtime do now. The
harness refuses the request of a run that `NativeRunSpec.refusal` numbers,
and never the storage of the host's own values. Tests:
`a_refusal_of_storage_ends_a_run_exhausted_in_compiled_code_rb17`
(`v2/tests/backend_slice4.rs`: each request of each of the 130 runs of
eight files refused in turn, at 64 bits and `-O0` and at 32 bits and
`-O2`; 92 refusals end a run, each `exhausted` with the beginning of its
trace) and `a_program_that_is_refused_storage_traps_rb17`
(`v2/tests/backend_slice2.rs`: a C host refuses each request of a program
in turn, and it traps); each of twenty-one breaks fails one of them.

A capacity could pass `isize.max`, whose bit marks a tail
(`codegen::vector_tail_bit`). At 32 bits a vector or a map of 2^30 elements
that grew doubled its capacity into that bit (`shl`), and was taken for a
tail from then on, whose storage is freed at the wrong address; a vector of
bytes reaches it with 1 GiB, which a 32-bit target can give. At 64 bits the
size in bytes of the doubled capacity wrapped to 0, and `realloc` freed the
buffer. Closed on 3 December 2026 too (oracle section 18.44):
`codegen::emit_grown_capacity` grows a capacity to twice what it was, or to
what is needed, but never past `isize.max`, and ends the execution
`exhausted` where more is needed or the size in bytes would wrap, at the
host's choice, as Rust's `Vec` stops at `isize::MAX` bytes; `@vn2_vec_grow`,
`@vn2_map_insert_<mid>` and `append` grow through it, on their slow paths.
Test: `a_capacity_never_passes_isize_max_rb17` (`v2/tests/backend_slice2.rs`,
the C host `v2/tests/capacity_host.c` gives vectors and maps longer than
the storage it has); eight breaks each fail it, among them the old
formula at each of the five places.

Since 9 December 2026 a map grows as an array only within one leaf of 64
entries (oracle section 16.47), so the doubling of a map's capacity cannot
come near the bit. The three map cases of the test give maps of
`isize.max / 2` and `isize.max` entries at 32 bits, as before, but their
insert makes each a tree, whose first request, the level of its leaves
(2^25 and 2^26 - 1 children of 16 bytes), the host's allocator refuses: it
refuses above 256 MiB now instead of 1 GiB, so that it refuses that request
before any leaf is made (the vector cases ask for 8 GiB or wrap, and are as
before). The old expectations, a doubling to `isize.max` entries, were those
of an array that grows past a leaf, which no map does now; the guard of
`emit_grown_capacity` stays on the array's path within a leaf.

**RB18. The checks of RB17 made the loops that push slower. Found and
closed on 3 December 2026.** Found while a candidate for the gap of
`sequence_storage` was measured (RB6): the shape of the corpus library took
1.37 times the same algorithm in Rust at 4,096 values where the table said
1.23. Paired in three rounds with the vn2 of `246be26`, the last measured,
the vn2 of `abfa676` took 13% longer on the rotation by `take` of 4,096
values, 17% on 65,536, and 16% and 41% by index on 4,096 and 65,536; the
bulk shape and the partition and ordered maps were as before. The loops
were the same IR. `@vn2_vec_grow`, which a `push` calls on a full vector,
had grown by the checks of RB17 (`emit_grown_capacity`,
`emit_storage_check`), and inlined into each `push` it made the loop of the
range copy too large to be inlined into its caller. Marked out of line
alone, it took the address of the vector, which then lived in memory: each
`push` loaded the capacity and stored the length (4.3% left by `take`). A
`push` now calls `@vn2_vec_grown(data, len, cap, stride)`, cold and out of
line, which returns the new data and capacity, and the vector stays in
registers (oracle section 16.25). In the same pairs: 3.5% longer than with
`246be26` by `take` on 4,096 values and 5% on 65,536, 3% shorter by index on
4,096 and 4% longer on 65,536, while the loop of the join has ten
instructions where it had twelve; what is left is not explained (the place
of the code is suspected and not shown). The partition is faster than
before in every shape that pushes (7% by index on a complete partition of
4,096 values). Test:
`a_loop_that_pushes_keeps_its_vector_in_registers_and_grows_out_of_line_rb6`
(`v2/tests/backend_slice2.rs`: the function that holds a loop that takes and
pushes, optimized at `-O2` at both widths, has no slot in memory, asks for no
storage itself and calls the helper); three breaks fail it: the old call by
address, the helper out of line by address, and the helper by value
inlined. The measurements are in
`experiments/sequence_storage/results/v2/grow-out-of-line.csv` and
`experiments/partition/results/v2/grow-out-of-line.csv`. RB17 was pushed
without measuring the kernels again; a change to a helper of compiled code
is measured on the kernels it reaches before it is pushed.

**RB19. A struct that no name holds was left live when a field of it was
read. Found and closed on 3 December 2026.** Found while boxes came into
compiled code (oracle section 16.31): `named {trim(" a "), k}.at` read the
field of the temporary and never destroyed the rest of it, so the string
that `trim` made stayed live, where [E-Temp] destroys a temporary once its
reader is done. The checker refuses a move of a field that is not `copy`
out of a temporary ([O3]), so what is read is a copy, and the whole
temporary is destroyed after it (`rooted_in_name` in `codegen.rs` tells a
temporary from a component of a name). A box that no name holds is a
temporary too, and its storage is given back once its value is read. Test:
`temporaries` in `v2/tests/slice2/checked_box.core`, in
`checked_core_programs_of_slice_two_run_natively_as_the_oracle_does` and
`boxes_run_in_compiled_code_as_the_oracle_runs_them_e_box`
(`v2/tests/backend_slice2.rs`); without the repair the run ends with
allocations live. The native campaigns, which count every allocation,
never met it: their programs read no field of a temporary with a part to
destroy.

Held up: every construct of slices 1 to 3 lowers to typed IR with no
fallback to an interpreter; no `nsw`, `nuw`, `exact` or `inbounds` is
emitted; signedness and both widths agree; outside RB1, ownership is free of
leaks under an allocation tracker (the reviewer's then; the harness counts
since RB11, and found RB12).

**RB20. Signed remainder at the minimum integer.** On 4 December 2026
phase 5 seed 125 was accepted by the checker and both interpreters agreed,
but native runs at `-O2` returned no observation at either width of
`usize`. The control computes `i16.min mod -1`. Its remainder is zero
under [E-Arith]. LLVM's signed remainder instruction requires that the
quotient be representable. The lowering now uses divisor one for divisor
minus one, after evaluating both operands. Every other divisor is kept.
The focused regression `signed_remainder_handles_the_smallest_dividend_rb20`
(`v2/tests/backend.rs`) takes thirteen runs covering four signed widths,
ordinary remainders of both signs, and the constant expression at issue.

**RB23. Compiled code refused a slice (stand-in).** Opened and closed on 10
December 2026. A slice `&p[e₁..e₂]` ([E-Slice]) came into the core, the
oracle, the erased semantics and the checker with `codegen::refuse_slices`,
which refused a program that makes one in `emit_llvm`, in the native harness
and in `check_c_names`: compiled code passed a shared borrow of a vector as
a pointer to the vector, and a slice is no vector in memory. The author
chose on 10 December 2026 that compiled code passes a shared borrow of a
vector as its data and its length (plan, phase 5), and it does now: `&[τ]`
is `%vn2.slice = { ptr, usize }` in the module, two words that a control,
a function, a view, a payload, a loop parameter and the frame of a task
hold and pass, made from the vector at a place (from the elements of its
range for a slice), and read where code reads a vector at an address
through a header in the frame of the activation (`IrEmitter::slice_header`,
which LLVM takes apart). A C host gives and takes `struct vn2_slice` at its
address, as any aggregate. The stand-in is gone; its test is
`compiled_code_runs_a_slice_as_its_data_and_length_rb23` (the clause file,
`checked_slices.core` and `slices.rails`, both widths, -O0 and -O2, with the
oracle's events) and `a_c_host_gives_and_takes_slices_as_their_data_and_length_rb23`
(`v2/tests/slices.rs`). Two tests pinned the old representation and were
changed with it: the parameters of `a_borrowed_parameter_is_aligned_and_dereferenceable_for_the_call_rb6`
(`v2/tests/backend.rs`) and the layout of a view with a slice field in
`slice_three_phase_4_ir_and_c_abi_erasure` (`v2/tests/backend_slice3.rs`).
Measured against a build of `a41aeb1` (the rule of RB18): paired rounds of
the six kernels that take a slice ran at a load of 12 to 34 and decide
nothing (the ratios to the same Rust moved from 0.2 to 3.4 between rounds,
for both builds); the machine code decides it in part. clang at `-O3` gives
the modules of `first_match`, `ordered_bounds` and `owned_fold` the same
instructions as before, immediates included, since their C entries load the
data and the length from the same offsets. The controls that pass a slice
within a module lose instructions: `stable_ordering` 889 to 815 (`merge` 173
to 139, `copy_range` 63 to 50), `sequence_storage` 794 to 792; `lookup_all`
of both `ordered_maps` programs differs only in its registers, and their
other functions by 41 fewer and 4 more instructions. A paired timing of
those four kernels on a quiet machine is owed.

**RB22. Expansion took a decision on a callable parameter for a call.**
Found and closed on 9 December 2026, with the Rails reader of callable
parameters (since `e9bc698`). Theorem 4's expansion (`expand.rs`) looks a
decision's operation up by name, and a callable parameter hides the control
of its name in its control's body ([W14]): `vn2 expand` of
`v2/tests/closures/callable.rails`, where the parameter `look` of
`look_twice` has the name of a control `look` with another contract,
panicked ("a caller arm"), and where that control reaches itself, a callee
that decides on it would have been put in place in `look_twice`, where the
parameter takes the decision. A control's body now puts in place neither a
control that one of its callable parameters hides nor one whose body
decides on such a name, which is kept with the reason `Reason::Hidden`.
`expansion_puts_in_place_no_control_that_a_callable_parameter_hides_w14`
(`v2/tests/closures.rs`) expands such a program, names what is kept and
why, runs the expansion as the program, and expands `callable.rails`;
three mutants each fail it (the hidden names taken from the table without
the recursive controls, nothing hidden, a callee that decides on a hidden
name put in place).

**RB21. Printed expansion depended on hash iteration.** On 5 December
2026, 32 invocations of `vn2 expand` on the same trait program at
`a9d1e4d` produced two texts. An expansion round shared a fresh-name
counter between controls and visited them in hash order. The pass now
visits defined controls in declaration order. The test
`fresh_names_follow_declaration_order_rb21` expands two callers, checks
the names assigned to each, and runs both before and after expansion.

**RB24. Native indexed swap evaluated an explicit exclusive place too early.**
Found and closed on 11 December 2026. A call to
`swap(&~values[len([k,k,k])], len([k]), len([k,k]))` selects its inner
vector with a three-element temporary. [E-Operands] evaluates the two
value indices first. The old emitter requested three bytes first at
32 bits and `-O0`. The repaired emitter requests one, two, then three
bytes and frees all temporaries. The native host checks that sequence
on success and on a miss, at both target widths and `-O0` and `-O2`.
The oracle and erased interpreter agree on both resulting vectors. Held by
`swap_retains_the_original_storage_and_owned_fields_without_allocator_calls`
in `v2/tests/collection_swap_native.rs`.

**RB25. Native trim accepts a settings key with surrounding Unicode whitespace.**
Found on 11 December 2026. The maintained v1 host and both v2 interpreters
trim U+00A0 before `key`. The native emitter recognized only four ASCII
bytes and returned the original string. Consequently a settings-style key
check accepted the input at 32 bits and `-O0`. The original run is in the
[public string audit](https://github.com/apology-is-policy/villanelle/actions/runs/48765269137).
Closed 11 December 2026. `existing_settings_trim_rejects_surrounding_unicode_whitespace`
in `v2/tests/string_trim.rs` exercises all 25 whitespace scalars and nearby
nonmembers, including interior characters, through both interpreters and
340 native executions. See oracle section 16.112.

**RB26. A proved unreachable statement could erase an earlier live exit.**
Found on 11 December 2026. A control decides `s : Δ choose(x)`, exits
`right` on `s.b`, then has `s.b ▷ ⊥` before the `s.a` exit. With false
and true inputs the oracle and erased interpreter return `right` and
`left` respectively. The checker validates five certificates. The native
emitter treated the later unreachable statement as though it proved the
decision could never take `b`. On false, native code trapped at `-O0`
and returned the tag of `left` at `-O2`. The true input still gave
`left`. Closed 11 December 2026. The emitter retains the original
successors and evaluates the guard at the unreachable statement's own
position. `v2/tests/impossible_successors.rs` holds the original control
and public checked swap. `v2/tests/native_exit_histories.rs` varies the
arm order, the early exit and an intervening test. Removing the covering
exit produces X6 in the oracle and P6 in the checker. See oracle section
16.117 and the [short gate](https://github.com/apology-is-policy/villanelle/actions/runs/48776547340).

**RB27. Stopping a task after its host result has committed.** Found on
11 December 2026. A child gives lease 1 to a host. The host finishes and
returns lease 2. A fault in the owner then stops the child before it resumes.
Both interpreters record the completed host call followed by one release of
lease 2. The native C driver observed withdrawal of the completed operation
and release of lease 1. The source and C driver exercise this case on an
ordinary async control.

Closed on 11 December 2026. The scheduler records a pending request before
starting it. A stopped task checks whether the host has since committed.
The pending case withdraws and releases its input, and the completed case
releases the selected result. When a host fault is superseded, it drops
the owned diagnostic. `v2/tests/host_stop_committed.rs` runs the cases
for both cancellation classes and both target word widths at -O0 and -O2.
Its independent C consumer checks callback counts and resource identity.
On Linux it also checks ownership of the allocated fault text under
LeakSanitizer. Oracle section 16.147 gives the command.

**RB28.** Found on 11 December 2026 in the ordinary native vector
element projection. A checked control takes a shared byte vector and
returns its element at a valid `usize` position. With a 32-bit language
word on a 64-bit target the generated pointer index is signed at the
point where LLVM widens it. The C caller compared the returned pointer
to the address of the original element. At 2,147,483,652 the observed
offset was −2,147,483,644 at both optimization levels. With a 64-bit
language word both builds returned the requested address. A separate
test covers a whole range selected from the same vector.

RB28 closed on 11 December 2026 for ordinary vector element projection.
`backend_unsigned_indices.rs` holds the returned address, selected byte,
function operand and checked out-of-bounds case against an actual C owner
at both target widths and two optimization levels. See oracle section
16.163 and the [native regression run](https://github.com/apology-is-policy/villanelle/actions/runs/48835447181).

**RB29.** Found and closed on 11 December 2026. At 32-bit language word
width, the native trim and interpolation routines used a signed pointer
index for unsigned positions. Inspection of the emitted LLVM and an
address-only comparison exhibited the discrepancy at 2,147,483,664.
`trim_and_assemble_text_across_the_upper_half_of_usize32` in
`v2/tests/backend_large_text.rs` checks the repaired source and output
addresses with real UTF-8 data, two word widths and two optimization
levels. A separate run used the stock allocator and memory copy. See
oracle section 16.167.

**RB30.** Found and closed on 13 December 2026. [E-Fn], [E-Call] and
[E-Exhaust] say that a call whose frame the host cannot store ends the run
`exhausted` before the callee starts. In compiled code without the
instrumented profile, no frame is requested, so nothing checks it. A
recursion deeper than the operating system's stack ends the process on
`SIGSEGV`. Every other native refusal ends on the trap of `@vn2_exhaust`
(RB17). The program, checked and run by `vn2 test` (6 certificates, one
run), is:

```
control down(n : u64) ■ { counted {value : u64} }
    ⊤ ▷ t : ? n = 0
    t.true ▷ ■ counted {7}
    ⊤ ▷ c : Δ down(n - 1) ▸ counted {v}
    ⊤ ▷ ■ counted {v}
```

A C host calls `vn2_call_down(n, &v)`. The module comes from
`vn2 emit-llvm` and `vn2 emit-c`, built with `clang -O0` or `-O2` on an
Apple M2 (arm64 macOS, Apple clang 21.0.0, 8,176 KB stack). Measured
outputs:
- n = 1,000 and n = 100,000 print `tag 0 value 7` at both levels.
- n = 10,000,000 and n = 1,000,000,000 exit with status 139 (`SIGSEGV`).
- Bisection puts the last depth that completes near 130,211 at `-O0` and
  173,717 at `-O2`, about 64 and 48 bytes a frame.

The oracle, which stores every frame, gives `done counted {7}` at any depth
its fuel allows. Not measured: x86-64 and Linux, a thread with a smaller
stack, and whether a frame large enough to step over the guard page can
exist (stack-clash protection is not requested). Ending the run
`exhausted` natively needs a check before a call, or a guard-page fault
taken as `exhausted`. On 13 December 2026 the author chose a check, made
only on a call within a cycle of the call graph, recursion included.
Each `vn2_call_*` entry records a stack limit for its thread: the
thread's stack bounds less a reserve for the deepest chain without a
cycle. A call past the limit ends the run on `@vn2_exhaust`, as RB17's
refusals do. The cost of the check is to be measured. Code without a
cycle is unchanged.

The first part is in the crate since the same day, and is not yet used by
the backend. `codegen::units_in_cycles` finds the functions, defined
controls and named boundaries that reach themselves through a call, a
decision, a capture, `run`, `await`, `spawn`, a supervision or a function
or control given as a value. Its edges come from every expression, so it
may over-approximate and never under-approximates.
`the_units_on_a_cycle_are_those_that_reach_themselves_rb30`
(`v2/tests/native_stack.rs`, fixture `cycles.core`: 7 runs, 62
certificates) closes a cycle with each kind of edge. It also requires that
an entry into a cycle, and a control or function that a cycle calls, are
on none. Five mutants fail it: dropping the `spawn`, supervision, capture
or `await` edge, or taking every reached unit for one on a cycle.

The check is in compiled code since the same day (oracle section 16.198),
so the `SIGSEGV` above is gone: past the limit the program ends on the
trap of `@vn2_exhaust`, status 133 on the same machine. The cost was
measured as the author's choice asks. A synchronous control on a cycle
takes the limit as an argument, so at `-O2` the check costs nothing
measurable on a linear or a tree recursion, which also match Rust's time
(oracle section 16.198, `experiments/stack_check`). At `-O0` it costs 11%
to 14%. RB30 closed on 13 December 2026, held by the three tests of
`v2/tests/native_stack.rs`. Not measured: x86-64 and Linux, where the
strict workflow runs the tests but times nothing.

**RB31.** Found and closed on 13 December 2026. The select of [E-Select] is
compiled as `select` marked `!unpredictable`, which keeps x86's conversion
of a `cmov` to a jump away. Where the select's condition is the value of a
decision, as `advance` in `bound` of `v2/library/ordered_search.rails` is,
LLVM's InstCombine distributes the select over the phi of the decision's
arms and makes a select without the mark, and SimplifyCFG makes the
decision a jump again. On a hosted x86-64 runner the generic library on
owning rows compiles to the same instructions with the select as without
it, and stays at 2.2 to 3.7 times Rust's `partition_point` with random
needles on 4,096 rows (oracle section 16.205). A select whose condition is
a comparison keeps its mark (oracle sections 16.202 and 16.203). The mark is
a hint and the language promises nothing more, so no program is wrong; the
cost is the one of oracle section 16.81. In hand-edited IR, computing the
condition by selects on the decided tag keeps the mark and gives a `cmov`
(oracle section 16.206). Compiled code does that now for a name of `bool`
bound in each arm of one decision to a literal or a parameter (oracle
section 16.207): on a hosted x86-64 runner the generic library takes 0.97
to 1.03 times Rust's `partition_point` in all 18 cases of the probe. Held
by `selects_run_in_compiled_code_as_in_the_oracle_e_select`
(`v2/tests/backend.rs`), which asks that the IR read the tag and runs
`step` of `checked_select.core`, whose arms are out of the contract's
order. Not measured: other comparators, AMD for this probe.

**RB32.** Found and closed on 14 December 2026. The C header
(`emit_c_header`) defined the structs, each after the structs it holds,
and the variants and the outcomes after all of them. A struct that holds a
variant with a payload, or an outcome, by value then named a type that C
had not yet seen whole, and a C compiler refused the header (`field has
incomplete type`). No compiled program was wrong: the module was the same,
and a host that could not include the header could not be built. No test
gave a C host such a struct; those of the suite hold scalars, strings,
vectors, maps, boxes and other structs. It was found when a test of a
borrowed struct, written the same day, put a variant in one. In C a
variant and an outcome are a tag and words, whatever they hold, so the
header defines them first now (oracle section 16.210). Held by
`a_struct_that_holds_a_variant_or_an_outcome_has_a_header_that_c_accepts_rb32`
(`v2/tests/c_header_order.rs`), whose host makes each struct and reads
what the module wrote into one, at both widths and levels under `-Wall
-Werror`; with the old order it fails. The entry type of a map, which
holds its key and value by value, is defined after every struct, and the
same host uses one whose value is a struct.

**RB33.** Found and closed on 15 December 2026, in the native harness
and not in a compiled program. For a view among the arguments of an
entry, `main` makes a slot for what each borrow of the view refers to
(`emit_harness_value_into`), and it freed none of them when the run had
ended, where it freed the place of a parameter of borrow type. A run
that was given a view of a vector that is not empty, or that pushed
through a borrow of its view, ended with an allocation live, and the
driver gives such a run the end `undefined` ([R4]): the harness would
have reported a defect of compiled code that was its own. No run of the
suite or of a campaign had ended so, since none gave an entry such a
view; it was found when the harness was taught to say what stands in
those slots (RG21, oracle section 16.225). `main` records each slot and
frees it with the places of the parameters. Held by
`the_places_of_a_view_argument_are_said_and_freed`
(`v2/tests/left_behind_native.rs`): four controls that push through a
borrow of a view given by value, borrowed, within a view and beside
another, at both widths and levels; without the freeing each ends
`undefined`.

**RB34.** Found and closed on 16 December 2026, while compiled code was
given the promise (oracle section 16.230); older than the promise, and
reached by no program of the suite or of a campaign before. A component
read out of a value that no name holds, through two components or more
(`[named {s, 4}][0].at`, `shelf {…}.items[1].at`, `[[…]][1][2]`), or a
component that is no `copy` read where it stands by `len`, `clone` or
`=` (`len([named {s, 4}][0].name)`), destroyed the value twice or read
it after it was freed. Compiled code took the inner component out as a
value and destroyed the temporary that held it (`Expr::Index` read its
vector by `emit_read_operand` and released it), and the outer reader
then treated that component as a temporary of its own and destroyed it
again: a text in the element was freed twice, and the link of a future
was freed and then read, which is how the clause file of the promise
showed it (`gone_with_a_read_element`). The erased semantics destroys
the value once, when the reader of the component is done ([E-Temp],
`erased::eval_read`). A read operand is now a place, or a component of a
temporary together with the temporary that owns it
(`ReadOperand::OwnedTemp` has the address of the component and that of
its owner), and `emit_read_operand` walks fields, elements and boxes out
of a temporary to it; the temporary is destroyed once and whole. Text
interpolation had a walk of its own for the same reason and uses this
one. Held by `v2/tests/slice2/checked_temporary_paths.core` (six
controls that the checker accepts, run in compiled code at both levels
by `checked_core_programs_of_slice_two_run_natively_as_the_oracle_does`
and counted by `a_run_of_compiled_code_that_leaves_an_allocation_live_is_seen`):
before the change each of its six runs ended the native binary by a
signal. Six breaks of the walk each fail those tests.

**RB35.** Found and closed on 16 December 2026, when compiled code ran
the generated programs with promises (oracle section 16.232); older than
the promise, and reached by no program of the suite or of a campaign
before. A member that owns a set, spawns a member of it once, and waits,
holds the frame of that member inline where the member spawns none
(`tasks::spawn`, `alloc_temp`), so the type of its frame names the type
of the other's. Each member's type was written just before its own code,
in the order of the controls' declarations; where the owner is declared
first, clang reads an instruction of its code that asks for the size of
its frame before the type of the inline frame is defined, and refuses
the module (`base element of getelementptr must be sized`). Every
compiled batch of such a program was a finding of the native harness,
whatever its entries: four in each of nine of the 225 programs with
promises among the first 900 of slice 5, at both widths and levels. In
each, a member spawns a control of the generator, which is declared
after every other declaration. Why no campaign compiled a program of
that shape before was not looked into. Each member
is now emitted after the members of its own sets
(`tasks::children_first`). Held by
`a_member_that_spawns_a_member_declared_after_it_compiles_rb35`
(`v2/tests/backend_slice4.rs`): a member declared before the leaf member
it spawns, whose type comes first now, run in compiled code at both
widths and levels as in the oracle; it failed in clang before the
change. The nine programs have no finding now.

**RB36.** Found and closed on 22 December 2026 while the open gap of the
stable sort was looked at (oracle section 16.212); as old as the guarded
merge. A comparison borrows the comparator, and the loop of the merge moves an
element after it. The merge marked the comparator `noalias readonly` only where
its type is a `copy struct`, so for any other type LLVM had to load it again
after each move, and branched on the direction for every element. Rust's merge
of the same algorithm has a loop for each direction. The mark is right for
every kind: the runs are lent exclusively for the call, and a type that holds a
cell implements no trait ([W16]). Held by `a_merge_reads_its_rule_once_rb36`
(`v2/tests/library_stable_sort.rs`), which fails for the two kinds that are not
`copy` without the change. On six hosted machines the sort was over 1.2 times
the same algorithm in Rust in 7 of 1,296 ratios before it, all random ranks at
4,096 rows on two EPYC 9V74, and is in none with it, the worst being 1.196
(`experiments/collections_review/powersort_native/merge_rule`). None of the six
is an Intel processor; those were timed later the same day (RB37).

**RB37.** Found and closed on 22 December 2026, when the sort was timed on Intel
processors after RB36. The time of a small loop depends on where the linker puts
it. The scan of an insertion is 17 bytes long, and on a Xeon 8573C it took 25 to
36 % longer where it lay across two 64-byte lines. Two copies of one module in one
program were over 1.2 times Rust in 16 and in none of 108 workloads. Compiled code
said nothing of the place of a loop, so a change to another part of a program could
move the time of the sort by that much. Every loop of a module for x86-64 asks LLVM
for a multiple of 32 bytes now (`llvm.loop.align` on the branches that close it,
`v2/src/codegen/loops.rs`), the loops that the backend writes itself included.
Held by `every_loop_of_a_module_asks_for_its_alignment_rb37`, which finds the loops
by a search of its own, by
`the_machine_code_of_a_small_loop_starts_at_a_multiple_of_32_rb37` and
`a_module_asks_for_the_place_of_its_loops_on_x86_64_alone_rb37`
(`v2/tests/loop_alignment_native.rs`) and by a unit test of the pass. At the
slowest of four places on eight x86-64 machines the sort goes from 0.945 to 0.897
of Rust's time, and 4 of 864 ratios are over 1.2 where 12 were. A multiple of 64
gives the same times and a larger object (17 % against 6 %). Those times are of
Clang's flag; Clang 18 gives the same with the nodes, and Clang 15 does not read
them, so with it the wish has no effect without `-falign-loops=32`. On two
Neoverse-N2 three kernels of phase 4 take 1 to 4 % longer with it and gain nothing at
the slowest place, where two EPYC 9V74 gain 5 to 18 %, so a module for Arm does not
ask. `vn2 emit-llvm` asks by default where it runs on x86-64, so its output depends on the
machine unless `--align-loops` is given. What stays open is in the report (`experiments/collections_review/powersort_native/placement`): three
workloads at 1.20 to 1.21 on one EPYC 7763 and one at 1.271 on another, and why
the same crossing costs 10 to 19 % on one Xeon 8573C and 25 to 36 % on another.

**RB38. Kernels of phase 4 over 1.2 times Rust on Linux.** *Closed 23 December 2026.*
Found on 22 December 2026, when the kernels were timed on Linux for the
first time. The exit of phase 4 had been measured on one Apple M2. On x86-64 cases of
`first_match`, `partition`, `stable_ordering` and the library's rotation were over 1.2
times the same algorithm in Rust, up to 1.41.
[`experiments/phase_four`](../../experiments/phase_four/README.md) has the figures and
the tools. What was found:

- *The measurement.* The harness linked with `-flto`, whose last passes give some loops
  an index that an ordinary compilation does not. It links with `-flto=thin` now. The
  results of the drivers were touched for the first time inside the timer. And two
  baselines did other work than the kernel, for which `partition` and `ordered_maps`
  have one of the same representation now.
- *The branches of `take`.* A loop that consumes a vector chose the capacity of the rest
  by a select and tested for a static vector at each step. `take` asks first whether the
  vector is a tail now, and its branches have weights (oracle section 16.644; held by
  `the_path_of_take_for_a_tail_is_marked_as_the_common_one_rb38`). The complete
  partition went from 1.31 to 1.12 on the processor where it was slowest, the rotation
  from 1.24 to 0.99 there.

- *A walk to the end of a run.* LLVM gave the walk a running value for every address
  that is computed from its end, 15 instructions a round where Rust has 9. The sort of
  reversed records took 1.23 to 1.27 times Rust's time on an EPYC 9V45. The place where a
  walk stops is given without its count now (oracle section 16.649; held by
  `only_a_scan_gives_the_place_where_it_stopped_without_its_count_rb38`). The case takes
  1.01 to 1.03 there.

- *The order of two texts* (23 December). A lookup in a map of 512 texts took 1.20 to 1.21
  times Rust's time on every EPYC 9V45, and up to 1.20 on the EPYC 9V74 and the Xeon 8573C.
  Two branches in each comparison kept the address of the key out of the registers. The
  comparison has one path now (oracle section 16.657; held by
  `the_order_of_two_texts_is_found_on_one_path_rb38`). At four places of the code the case
  takes 1.03 to 1.04 on seven EPYC 9V45, where it took 1.16 to 1.17 just before, and at most
  1.06 on the 26 other machines. On Arm machines some lookups got slower, up to 1.22 times on
  the Neoverse-N2, and stay under Rust's time.

Before that last repair seven kernels were timed on 24 hosted machines and the sort on 26,
of eight processors, and 12 of 4,266 ratios were over 1.2. With it the two kernels whose
code had changed since were timed again, on 13 machines of six processors, five of them EPYC
9V45 (`51208287689`). None of the 728 ratios is over 1.2. The highest is 1.05, and the lookup
in 512 texts takes 1.00 to 1.04 on the EPYC 9V45.

The other ratios over 1.2 were walks over sorted records, whose mean at four places of the
code is 0.94 to 1.11, calls of one to three nanoseconds, and one search on one of three
machines. At four places on seven EPYC 9V45 that search takes 0.95 to 1.03 and those in an
empty vector 1.01 to 1.09.

**RB39. The scan of a large map has two speeds on an Apple M2.** *Closed 24 December 2026.* Found on
22 December 2026, when the kernels were timed on the M2 again for the first time since
`take` changed. 176 of the 177 cases are within 1.2 times Rust. The scan of a map of
32,768 `u32` keys takes 6.2 times as long, and 6.4 times with the compiler of batch 610.
On the 24 Linux machines it takes 0.60 to 0.91.
[`experiments/phase_four`](../../experiments/phase_four/README.md) has the figures.

- *What happens.* A process scans at 1.5 or at 13 to 15 ns an entry and keeps its speed.
  The same program has both. Which one a process gets depends on the addresses that the
  heap gives it.
- *It is older than its finding.* The trees were timed on 9 December with the same two
  speeds. The slow trials were put down to the efficiency cores of the processor, where
  the scan is slow too, but none was shown to have run there
  (`experiments/ordered_maps/README.md`, corrected).
- *What was known of the cause at first.* The loop read the header of the map again for every
  entry. With `noalias readonly` written by hand on the borrowed map none of 48 processes
  was slow, against 21 of 48, and the fast ones gained 16 %. With 16,384 entries 2 of 48
  were slow either way, so what the processor does is not explained.
- *Repaired in part, 23 December 2026* (oracle, section 16.656). The compiler writes the two
  words on a shared borrow that is passed by its address, unless a cell occurs in the type,
  since a shared borrow of a cell can be written through (oracle, section 16.222). On the
  M2 the scan of 32,768 keys took 0.60 of Rust's time as the exit measures it, and all 36
  cases of the map were within 1.2 that day. Held by
  `a_borrow_of_a_cell_is_an_address_that_may_be_written_through`.
- *Why it is open.* The slow speed is rarer, and it is not gone. In 45 settings 13 of 540
  processes were slow before and 1 of 540 is now. Where the old code was slow in half of the
  processes the new one is in none, but with 65,536 entries it was slow in 5 of 120 where the old
  one was not. What the processor does is not explained.
- *Not repaired for the exit, 24 December 2026.* The same instructions were timed again after a
  new start of the machine. All seven processes of the case were slow, 6.03 times Rust's
  time. The other 35 cases of the map are at 1.02 or less. So the slow speed is rare in most settings and usual in
  some, and that day the exit's own was one of these.
- *The cause, found and removed on 24 December 2026* (oracle, section 16.661). `entry_at` reads two words of the
  map's root for every entry. They stood 8 bytes into it, and an Arm processor reads both with one
  instruction. With the root 16 bytes before the end of a page that read crosses the page, and an entry took
  42 to 45 cycles for 4 to 5. The heap decides where the root stands, which is why
  a process kept its speed and the settings mattered. Of 2,048 positions of the root in a page exactly one was slow, for
  three sizes and with and without `noalias readonly` (`experiments/phase_four/roots.py`). The two words come first in
  a node now, and an allocator gives multiples of 16. In two settings where 36 and 16 of 40 processes were slow with the two older
  compilers none of 40 is. Held by `a_walk_reads_no_pair_of_words_that_could_cross_a_page_rb39`, which fails with the
  old order. The exit's own measurement of the maps on the M2, repeated the same day, has all 36 cases within 1.003 times
  Rust's time. The scan of 32,768 `u32` keys takes 0.605 of it, and each of its seven processes 1.22 to 1.46 ns an entry.

**Promises in compiled code, and the header's stand-in** (16 December
2026, oracle section 16.230). Compiled code has the link of a promise,
the four forms, the waits of a root and of a member (in a callee too),
and the end of a run at rest; `codegen::promises_not_compiled` is gone.
The runs of the clause file and of the Rails file that end, and those of
two files written for compiled code (`v2/tests/promises/alone.core`, 26
runs of a program with no task set; `callees.core`, 80 runs of tasks
that wait for a link in a callee, are stopped there, take a member's
fault there, and are woken by the cancellation of a set or of the root,
with the last turn at which a request to cancel still finds the task
waiting and the first at which it is too late both stated), end in
compiled code as in the oracle and the erased semantics, at both widths
and both levels (`v2/tests/promises_native.rs`). **The C header of a
program that uses a promise is not written:** `vn2 emit-c` refuses it by
a stand-in, `codegen::promises_have_no_header`, which names the first
declaration that uses one, so no C host runs such a program and what a
program's own code does at rest (it stops the process, [R7]) is
compiled and not run. The two tests that held the old stand-in hold this
one now; their old expectation, that the code of such a program is
refused, was right for a backend without links and is wrong since. The
generator writes no promise, so no campaign reaches links.
Breaks: 81 of the links, each made alone; 76 fail a test, and the five
that pass every test change nothing that a run shows (oracle section
16.230 explains each). The header's stand-in is gone since the same day
(the next paragraph).

**The C interface of a program with a promise** (16 December 2026,
oracle section 16.231). `vn2 emit-c` writes the header of a program that
uses a promise, and `codegen::promises_have_no_header` is gone: no
stand-in of the promise is left. No link crosses the C interface, as
[W17] of the core says: a control whose signature holds an end of a link
starts no execution, so it has no entry, in the header or in the code,
and a struct, a variant or an outcome type that holds one is in no
signature of the header, which leaves it out
(`codegen::in_the_c_interface`). A C host of such a program is asked
for the turns and for the cancellation of its root, as for any program
with tasks, and a run at rest stops its process ([R7]).
`v2/tests/promises_c_host.rs` runs the nine directives of
`v2/tests/promises/c_host.core` with a C driver and holds what it prints
to the oracle, at both widths and both levels; each of the two runs at
rest ends the process by a signal after the events before the rest. The
tests that held the header's stand-in held an expectation that was right
while the header had no rule for a link, and is wrong since; they hold
what the header leaves out now. The scan that named the first use of a
promise for the stand-ins served nothing else and is gone. The generator
writes no promise, so no campaign reaches links, and `await first` is
neither specified nor built. Ten breaks of
the code, each made alone, all fail a test.

**`await first` in compiled code, in a task that is not a member** (17
December 2026, oracle section 16.236). Compiled code has the form in the
root of a run and in the defined controls and async boundaries that it
awaits or supervises: the task asks at the start of each turn whether it
is cancelled or an operand is complete, as the oracle's step does, and
the host is offered its operations in written order before those of the
members that wait for it (`@vn2_select_host` takes several operations of
a root now). The stand-in `codegen::first_not_compiled` is narrowed: it
refuses a program with a form in a member task (a member, or a defined
control or boundary that one awaits or supervises at any depth), and no
other. Nothing that rests on it is verified: no form in a member task is
compiled, and the generator writes no form, so no campaign reaches one.
The runs of the clause file of section 16.233 without its members that
wait at the form (33, and 24 of it without any set), of the Rails file
of section 16.234 (18) and of four files written for this step, which
the checker accepts whole (`roots.core` 23, `links.core` 6, `next.core`
4, `alone.core` 5), and 3 more of the clause file, end in compiled code
as in the oracle and the erased semantics, at both widths and both
levels (`v2/tests/first_native.rs`). A C host holds what no native run
shows: the order in which the host starts the operations, that it starts
none where the root was cancelled or an operand is complete as the form
is entered, that the place an operation that won gives into a view is
the task's, and the turns that it is told of. Of 75 breaks of the new
code, 48 failed a test at once; 16 showed a test that was missing,
written; five were of code that is gone (a copy of the end of the
statement on the fault path, a question that a task alone cannot need,
and two walks of members' bodies, restored until members have the form);
six pass every test and stay, each explained in the oracle's section (a
release that the native harness cannot show, slots that nothing reads,
two readers that a checked program gives no temporary, a slot of the
same size, and a fault that no wait finds pending). The 1,005 tests of
the crate pass on the change.

**`await first` in compiled code, in a member task** (17 December 2026,
oracle section 16.237). Compiled code has the form in every task: a
member at the form parks with a record in its frame that its header
names, and the scheduler asks at the start of each turn, after the root,
whether such a member is cancelled or has an operand complete, as the
oracle's step does; the host is offered its operations in spawn order
among the members and in written order within each, and withdraws them
where the member or the root is cancelled, where one completes, where
the member is stopped and where a member's fault reaches it there. A
member at the form is never the waiter of a link or a set: the scheduler
polls, so that the host withdraws at the start of the turn and not in
the turn of the task that gives or is done. The stand-in
`codegen::first_not_compiled` is gone, and compiled code refuses no
program with the form. The generator writes no form, so no campaign
reaches one: `await first` is not done. The 39 runs of the clause file of
section 16.233 that end, the 27 of `members.core` and the 8 of
`member_links.core`, two files written for this step that the checker
accepts whole, end in compiled code as in the oracle and the erased
semantics, at both widths and both levels, and clang accepts the code
and the header of the three in the C interface
(`v2/tests/first_native.rs`). A C host shows what no native run can: a
member stopped where it is ready, the operation that won complete,
writes back what the host wrote behind a view, into a place of the
entry's caller. Of 58 breaks of the new code, 43 failed a test at once
and 2, which did not build, fail one written again; 12 showed a test
that was missing, written; one passes every test and stays, explained in
the oracle's section (a count that spares the scheduler a scan). The
1,005 tests of the crate pass on the change.

**A member stopped at a single await writes its view back** (17
December 2026, oracle section 16.238). A break made while the form was
compiled in member tasks showed that no test held the write-back of a
view where a member is stopped at a single await of an operation of the
host: without it every test of the crate passed. The code is unchanged
and older than the batch. A C host (`v2/tests/host_stop_view.rs`) runs a
member lent the place of the entry's caller and stopped by its owner's
fault, where the host completed its operation and wrote behind the view,
and where it waits; the place that the run leaves to the host holds what
the host wrote, and what the task had. The break fails the test.

## 8. Rails reader and formatter (`surface.rs`)

**RS27 to RS67. The reader gives some names the wrong meaning. Open in part.** Astra
found these 41 faults on 20 and 21 December 2026 while writing drafts, which
hold repairs for most of them. This document did not have them; they were
recorded here on 22 December. Five were run again that day with the published
compiler, and all five give a wrong answer that the checker accepts:
RS28, RS36, RS40, RS42 and RS58 ([programs](review-names/README.md)). The
interpreters and the checker read the same core text, so they agree on the
wrong reading, and no comparison between them can show it. The other 36 are
stated as Astra recorded them. On the same day the tests that come with the
repairs were run on the published source: 122 of 124 fail there, among them at
least one for each of the 38 faults that have a repair.
Three of the 41 had no repair then, since each asked the author a question about
the language (answered on 22 December 2026, below): whether `x := u32(n)` calls the file's own control `u32` (RS59),
whether a capture may write its type (RS63), and what type a capture has where
an outcome and a control of one name have different contracts (RS64).

- *Another declaration is used than the text names, or a type is taken from
  the wrong place:* RS28 (a library reads a constructor and not the field of
  its parameter), RS29 (a library sees declarations of the file that imports
  it), RS33 (an associated name takes a type of the caller), RS35 (a call of a
  callable parameter reaches a generic control of that name), RS36 (a decision
  on a variant calls a control of its name), RS38 (a bare type takes the
  caller's outcome), RS40 (the entry file replaces a built-in inside a
  library), RS41 (a function `trim` takes the method `s.trim()`), RS42 (an
  assignment calls a built-in and not the control of that name), RS48 (`len`,
  `clone` and `count` called bare are the built-ins though the file has its
  own), RS51 (a decision in a library calls the entry file's function), RS54
  (a built-in is used and not the host control), RS58 (two bounds at one type:
  the method of the wrong one), RS59 (a built-in and a control that gives a
  whole value), RS61 (a forwarded field gets another origin), RS64 (a capture
  takes the type of the first outcome with the same fields).
- *A program is accepted that the rules refuse:* RS30, RS31, RS32, RS37, RS39,
  RS44, RS45, RS46, and RS47 (`old`, `box` and `tasks` as names of callables).
- *A valid program is refused:* RS27, RS43, RS52, RS53, RS55, RS57, RS60, RS62,
  RS65, RS66, RS67.
- *The formatter or the printed core changes or breaks a program:* RS34, RS49,
  RS50, RS56, RS63.

RS27, RS28 and RS29 were closed on 22 December 2026 (oracle 16.607). A
constructor without braces is a value, a name in scope hides it in every file,
and a file sees only its own declarations, what it imports and the host's.

RS30 was closed on 22 December 2026 (oracle 16.608): what a type in a trait
holds is found by following its arguments to the fields that store them. The
same checkpoint does most of RS31. A captured control that lends its result
([T6]) is still accepted in a trait.

RS31 and RS32 were closed on 22 December 2026 (oracle 16.609). Two generic
declarations of one kind and name are refused, and one of each kind can be used
side by side. A trait refuses a capture of a control that lends its result.

RS33, RS34 and RS35 were closed on 22 December 2026 (oracle 16.610).
Associated types are resolved among themselves, without cycles and within
v1's limits, and `type x := x` gives the file's own type `x`. A local value, a task set and a callable parameter keep their
meaning beside a generic declaration of the same name.

RS36 and RS37 were closed on 22 December 2026 (oracle 16.611), as the author
decided on 20 December: a variant and a control may share a name, and the
built-in types keep theirs. [`rs36.rails`](review-names/rs36.rails) gives 7.

RS38, RS40, RS41 and RS43 were closed on 22 December 2026 (oracle 16.612), the
first three as the author decided on 20 December. A captured type is written
`outcome<signal>`, and a function or control takes the place of a built-in
expression in its own file only. [`rs40.rails`](review-names/rs40.rails)
gives 7.

RS39, RS42 and RS44 to RS47 were closed on 22 December 2026 (oracle 16.613).
RS42 and RS47 are decisions of the author of 20 December: an assignment calls
the control that a bind would call, and `old`, `box` and `tasks` name no
callable. [`rs42.rails`](review-names/rs42.rails) gives 99.

RS48 to RS54 were closed on 22 December 2026 (oracle 16.614). By the author's
choice of 20 December the method form is the built-in one and a bare call the
file's own. The other six are corrections: a decision on a `bool` finds its
function in its own file, and neither brackets nor the formatter change what a
call means.

RS55 to RS58 were closed on 22 December 2026 (oracle 16.615). The bound that a
method belongs to is chosen in the generic declaration, so two parameters at
one type keep their own. [`rs58.rails`](review-names/rs58.rails) gives 22.

RS60 to RS62 and RS65 to RS67 were closed on 22 December 2026 (oracle 16.616).
They are corrections: inferred contracts and inferred instances have the types
and origins that written ones have. RS59, RS63 and RS64 were closed on
22 December 2026, when the author had decided them (oracle 16.642): a control of the
file comes before every built-in expression of its name in a bind, a capture may
write its type, and an outcome and a control of one name have one contract. The old
expectations of four tests in `v2/tests/modules.rs` were wrong by these answers, and
were changed with the reason in place: `a_trait_cannot_capture_a_control_that_lends_a_result_rs31`,
`an_inferred_result_is_checked_once_the_contract_is_known_rs30`,
`the_control_and_its_matching_outcome_keep_one_spelling_rs29` and
`the_formatter_keeps_a_call_that_a_bound_or_a_control_names_u20`.

**RS68. A trait accepts a control with a callable parameter.** *Closed.* Found on
22 December 2026 while breaking the repairs above line by line. [W14] of the core
gives such a parameter to a defined control alone. The reader accepted
`control keep(with: &self, f: (u32) → u32)` in a trait, and refused the program
only where a bound used that trait. It is refused at the trait since the same day
(`a_control_of_a_trait_takes_no_callable_rs68`).

**RS69. Messages show names that the reader chose.** *Closed.* A type of an
import was called `lib2__pack` in a message and not `unit.pack`, as before the
repairs, and since them a callable parameter with the name of a built-in
operation was shown as `trim_parameter`. Closed on 22 December 2026: a message of
the reader, the checker or a run writes a declaration as the file that it is
about would, `m`, `a.m` through its import `a`, or `s.m` with the stem `s` of a
file that it does not import. The text of a string literal is left alone. Three
tests of `v2/tests/messages.rs` hold it, whose names end in `rs69`.

**RS70. An error in an imported file is reported with the entry file's name.**
*Closed.* Found on 22 December 2026 with RS69. What the reader refused named its
file, and what the resolver found did not: line 4 of `lib/unit.rails` was called
line 4 of the entry. The resolver's message says `in` and the file now
(`an_error_of_an_imported_file_names_the_file_with_its_line_rs70`). Breaking the
lines that note the declaration showed the same day that the errors of a
declaration of the host still named no file, since such a declaration keeps its name
in the core. They do now, and `an_error_in_any_kind_of_declaration_names_its_file_rs70`
has a program for each kind of declaration and each pass that can refuse one.
An implementation is of its own file, also where its trait is of another
(`a_message_about_an_implementation_is_about_its_own_file_rs70`).

**RS71. A directive cannot write some types as its file does.** *Closed.* Found
on 22 December 2026 with RS69. A value of an imported type had to be written by
the core's name, `parser__expr.literal {3}`, and `signal.on {3}` was refused where
a control of the file is called `signal` too, since the core renames the type. The
reader of directives takes the names that a message prints (oracle section 6), and
the core's names as well, since a compiled run prints them
(`a_directive_writes_a_type_as_its_file_does_rs71`).

**RS72. `vn2 check` drops the warnings.** *Closed.* Found on 22 December 2026
while the cost of a check was measured. Section 8 of the surface promises a
warning for an arm that cannot happen ([U16]), an unused route ([U17]) and a `¬`
of one path ([U5]). The checker and the reader made them, and only the workbench
showed them. It also showed those of [U16] in instances of generic controls, where
Q5 of the core wants silence, and gave a warning twice in a program with a generic
declaration. The command prints each once on standard error now, and an
instance gives none of [U16]. Three tests of `v2/tests/warnings.rs` hold it, whose
names end in `rs72`. The library and the suites had no such arm. The port of
`beanstalkd` had ten, which are marked `→ ⊥` since, and
`the_whole_server_checks_and_has_no_arm_that_cannot_run`
(`v2/tests/beanstalkd_server.rs`) holds that its server has none.

**RS73. Messages about a generic declaration of an import leave out the import.**
*Closed.* Found on 24 December 2026 with the messages of [U29]. A use of `unit.ask`
whose type parameter no argument gives was called a use of `ask`, and so were a call
with too few arguments and a type without an implementation of the bound. [U21] asks
for `unit.ask`. The reader looked the bare name up itself, from the time before RS69,
and it was too late then to put the import back. It leaves that to the same place as
every other message now. One older test asked for the bare name, against [U21]; it asks
for `unit.len` where `len` is of an import. Held by
`a_message_about_a_use_of_a_generic_declaration_names_it_as_its_file_would_rs73`
(`v2/tests/messages.rs`).

**RS74. The printed core of a program with the name `top` does not read.** *Closed.*
Found on 25 December 2026, when the check of the port was to be measured with a policy in
its printed core. The core text form has the words `top` for `⊤` and `retains` for the
parameters that a boundary keeps, and its reader took them for words everywhere. Rails
allows both as names, so `vn2 print` gave a text that no command reads. The other words
of the two readers are the same. Held by
`every_name_of_rails_reads_back_from_the_printed_core_rs74` (`v2/tests/conformance.rs`);
oracle section 16.673.

**RS1. 1 of the 17 corpus files reads** **(reproduced)**, and that one prints
its interpolated text literally. The reader has no `import`, no qualified
names, no generics or type arguments, no traits and no `implement`
(`surface.rs:3265-3294`, `1694-1733`). None of the 11 Rails test files is a
corpus program. With the modules flattened by hand and the generics written
out, every body of the library, the application and the parser reads.

**RS2.** The renaming of inner names ([U9]) is incomplete, and valid programs
are refused (`surface.rs:7956-8036`).

**RS3.** Text interpolation is read as literal text without a word, and the
formatter removes the escape `\{`. The second part is closed on 2 December
2026: the formatter writes a string literal as its author wrote it (RS14).

The interpolation part closed on 11 December 2026. The literal-brace
expectations in the retry, server announcement and route cases described
the former reader limitation. The corpus specifies the substituted values.
The tests now require the original programs to produce the real URL,
decimal status and attempt count, and the host's uncertain-write reason.
`rails_interpolation.rs` checks the same expressions after formatting
and re-reading printed core, and refuses a missing or ill-typed operand.
The decision-layout fixture escapes literal braces and tests its original
emitted text.

**RS4. The formatter deletes comments**: 17 of 24 in one file
**(reproduced)**. With `--write` this loses source text. [G10] says comments
are kept.

**RS5.** `pub` on a function is dropped by the reader and removed by the
formatter.

**RS6.** The method form is refused when the module has a control with the
name of the built-in ([U12]).

**RS7.** `forward` and `■ ▾x` into a contract that is one outcome name are
refused ([G2], [U14]).

**RS8.** `forward` accepts neither a call in method form nor a built-in.

**RS9.** The layout stage matches prefixes of the raw text. `exits delta
f(x)` with vertical arms, and `;` or braces inside a string, break it.

**RS10.** Deep nesting overflows the stack: 460 parentheses, or 190 blocks.
Closed on 2 December 2026 by the limits of [G13] of the surface and a stack
of the reader's own (section 9).

**RS11.** Hidden names are ordinary identifiers; `_v0` can be read and can
collide. `■ auto` gives `u32` to a payload it cannot type.

**RS12.** The corpus and the specification disagree in places the reader
showed: `)` in column 1 against [Y1] (7 files), `run` and `next` used as
names against [G7b], and `prelude.txt` and `host.txt` are not Rails.
`resolve.rs:3582-3590` refuses a payload field with the name of a parameter
and cites [W7], which does not say so.

**RS13.** Found on 1 December 2026 with RO13, and closed the same day. The reader takes
`outcome<f>` as a type and the formatter writes it, but the grammar of the
surface (section 4 of the [surface](surface.md)) has no such form, and no
program of the suite or the corpus uses it. Either the grammar lists it,
as it lists `tasks<f>`, or the reader refuses it. The author chose on 1
December 2026 that the grammar lists it. A decision on a parameter of that
type read it as a Boolean test, because the elaborator looked the name up
among declared outcomes only; it looks among the contracts of controls
too now.

On 11 December 2026 the original interpreter became the sixteenth of
seventeen paper files that format byte for byte. The five short labelled
decisions and their width boundary are held by `v2/tests/surface.rs`
(oracle section 16.174). In the remaining parser the formatter removes
a space between the precondition of `is_mark` and its result colon.

**RS14.** Found on 1 December 2026, in part closed the same day. Section 3
of the [surface](surface.md) has the formatter wrap at 100 columns, and it
did not: a control or a function went on one line, however long (113
columns for `bounded` in `library/traversal.txt`). Declaration heads and
functions are wrapped since then, a control's signature keeps its
author's line breaks, and so do an outcome declaration and the head of a
named boundary; statements, a function's expression and a struct's fields
are wrapped at their lists, and an arm whose statement does not fit has
it in its block. Since 4 December a long expression can break before
a binary operator. A variant constructor or outcome payload too wide for
a marked line uses the colon form and continues its fields under the
head. Its status and the comment before the next alternative stay in
place. Wide adapter arms keep their junctions, payloads and intervening
comments. In a rail statement or function expression, the formatter keeps
breaks between corresponding list items. On 5 December the same rule was extended to simple plain statements
sharing their first or last line with a neighbor. Section 9 records the
regression and width matrix.

On 5 December, `g9_trailing_comment_follows_the_last_statement_on_its_line` holds the trailing comment on the second of two bindings. The former line map put it on the first.

On 5 December, `g9_braced_test_keeps_the_predicates_split_call` holds a split predicate call before a braced consequence and rejects the missing test arrow.

On 5 December, `g9_inline_test_keeps_the_consequences_argument_break` holds a split exit argument in the inline form. A missing arrow is rejected.

On 5 December, `g9_decision_operand_keeps_its_own_argument_break` checks the same operand before horizontal and marked arms, running both outcomes of each.

On 5 December, `g9_decision_arms_keep_their_own_argument_breaks` checks an exit payload in a braced decision before and after the arms are drawn vertically. Both outcomes run in each form.

On 5 December, `g6_an_extracted_loop_invariant_keeps_its_argument_break` holds the same invariant in plain and rail spelling. Its program checks and runs, and the missing loop brace is refused. The comment-position sweep caught a draft that printed a leading comment twice. The invariant retains its position among the comments and blank lines of its loop.

On 5 December, `y5_plain_labels_expand_only_for_breaks_that_survive_printing` distinguishes a split call from grouping around a single value. Both decision outcomes run for both layouts.

On 5 December, `u10_for_each_collection_indices_keep_surface_string_spelling` checks two valid vector places. The core printer lost escaped braces from one index and left the function spelling of `trim` in the other.

The 5 December matrix `g9_identical_assignments_keep_their_own_break_across_shared_line_boundaries` checks 24 layouts. Three identical assignments are adjacent in a control, a test or a loop. A semicolon or a line break separates each pair. The middle call breaks before its first or second argument. Each form checks its output, elaboration, in-memory entry, second format, source and printed execution, and a malformed assignment.

All ten new formatter regressions fail against the formatter of
`997e772` when the test target is rebuilt from that revision. In the
24-case matrix the published compiler produced the intended layout in
six cases. All 24 already elaborated and ran correctly.

The 5 December starting case for this batch was a long `uses` list. Give an external control the
four effects `station.sensor_north_reading_channel`,
`station.sensor_south_reading_channel`, `station.sensor_east_reading_channel`
and `station.sensor_west_reading_channel`. A control that forwards to it
can declare the same effects. Running `vn2 format` on those declarations
at `a9d1e4d` placed each four-effect list on a 157-column line, including indentation.
The program checks and the forwarded `ok` outcome runs in both interpreters.

`rs14_explicit_control_wraps_its_effect_list` holds the width and idempotence of both declarations, their equal elaborations, a forwarded run, and the refusal of an incomplete qualified name.

`rs14_inferred_contract_wraps_its_effect_list` exercises the inferred contract and its explicit external callee. It checks the resulting program and refuses an incomplete effect name.

`rs14_written_effect_breaks_and_comments_stay_with_their_names` puts a comment between two effects and also breaks after the keyword. Both versions must be stable and run.

The checkpoint's first gate caught an inferred contract whose second formatting moved the effect clause beside the contract. The inferred printer now respects the line where its effect keyword begins.

`rs14_boundary_wraps_retained_names` checks the wrapped declaration, invokes the boundary and rejects a qualified-name separator in place of a retained name.

`rs14_retained_names_keep_their_break_and_comment` checks the position of a comment and the following name while running the supervised boundary.

`rs14_control_preconditions_wrap_at_boolean_operators` checks both an explicit and an inferred contract, stable formatting and their runs.

`rs14_function_preconditions_wrap_with_the_result_type` checks the wrapped guard, the following return type, and an executed call to the function.

Checkpoint 7's corpus gate found a 115-column precondition in the canonical slice-three fixture `views_and_loops.rails`. Its expectation conflicted with the 100-column rule. Breaking before the last comparison keeps the printed core identical and all four oracle and erased runs agree in both layouts. The corpus test still requires byte-for-byte canonical Rails.

Wrapping the fixture also moves 87 certificate question locations down one source line. Every other line of the certificate report is identical. Both the preceding published compiler and this checkpoint emit byte-identical reports on each of the two corpus revisions (727 certificates validated).

`rs14_outcome_conditions_wrap_with_and_without_fields` holds the condition after a payload and on a fieldless outcome, and checks their executed exits.

`rs14_inferred_contract_keeps_written_clause_breaks` checks the four-line head through parsing, formatting, checking and execution.

The 5 December signature matrix `rs14_signature_width_boundary_in_top_level_and_nested_declarations` checks explicit and inferred controls, a trait with its implementation, and a named boundary at three physical widths. Six of twelve layouts met the expected width and grouping on `a9d1e4d`. Each source and its formatted form executes and their expansions are compared byte for byte.

The 5 December test `y12_reader_accepts_a_continued_message_parameter` executes a fault through the handler, checks its emitted message, and rejects a short indent and a second parameter.

`y12_formatter_wraps_an_overwide_contingency` formats the 105-column reproducer, rereads it, and runs its fault handler in each layout.

`y12_formatter_keeps_a_written_message_break` checks breaks before the parameter, before the close, and in both places.

`y12_a_separate_braced_handler_reads_its_continued_head` checks the header indentation and executes a fault through a braced handler whose body uses a two-space indent.

`y12_a_separate_braced_handler_keeps_its_own_argument_break` keeps the split call and its trailing comment after an adjacent binding, executes the fault message and rejects a missing argument.

`y12_an_attached_braced_handler_continues_after_the_work_body` draws the same handler for attached and separate braced bodies and preserves the split call in both.

`y12_trailing_comment_follows_an_overwide_handler_header` holds the final comment on an automatically wrapped header and individual comments on the three authored lines.

The RS16 reproducer declares an integer message and emits the delivered string on the preceding published compiler.

`y12_a_boundary_keeps_the_parameter_break_with_an_inline_close` covers breaks before the first and the second parameter, and runs the supervised fault in both layouts.

`y12_handler_width_boundaries_in_rails_and_plain_forms` checks eighteen layouts at 99, 100 and 101 columns. On `bfb124d` six matched. Each matrix program tests normal completion and the emitted fault message before and after formatting, and rejects a second message parameter.

`decl_an_overwide_resource_wraps_its_release_clause` checks the 113-column reproducer, including the resource release in its fault trace and rejection of an unknown cleanup operation.

`decl_a_long_resource_name_begins_a_continuation` checks a plain resource and one released during fault unwinding.

`decl_resource_names_and_cleanup_words_keep_authored_breaks` checks both an intact continued clause and a clause split by its author.

The 5 December host-visibility reproducer and its test are recorded under RS17.

`decl_trait_names_wrap_at_the_file_width` checks public and unexported heads and an authored break while running all ten trait-dispatch examples.

`decl_implementation_headers_wrap_the_trait_and_target` executes both dispatch targets after wrapping and preserves a comment between parts of a short authored signature.

`decl_associated_types_wrap_inside_implementation_rails` checks the same long associated name with two concrete types and executes the ten dispatch examples.

`decl_import_aliases_and_paths_wrap_separately` reads the entry and library from buffers, compares their closed core before and after formatting, and executes the imported control.

`decl_import_breaks_keep_the_comments_of_the_path_and_alias` checks individual trailing comments and a short continued clause using the editor buffer loader.

`decl_five_declaration_forms_at_the_width_boundary` checks thirty layouts at 99, 100 and 101 columns, including an entry backed by an imported module. The CLI comparison executes each original and formatted file, with 408 oracle/erased comparisons.

`generic_layout_struct_header` checks both elaborations and the four scripted runs of the long-parameter `pair`, and rejects a built-in type as a parameter.

`generic_layout_written_parameter_breaks` exercises first and subsequent parameter breaks, a comment before the first parameter and duplicate-name rejection.

`generic_layout_variant_header` covers marked constructors and a wide constructor with a continued payload, with each choice executed and an invalid parameter refused.

`generic_layout_function_header` checks width and an authored break while keeping the result and function body, and rejects a built-in type parameter.

`generic_layout_control_header` checks generic control instantiations with explicit and inferred contracts, and rejects a built-in parameter.

`generic_layout_long_trait_bound` checks a generic control with two dispatching receivers, including all ten fixture runs, and rejects an empty bound.

`generic_layout_written_trait_bounds` checks two receiver bounds and the comment belonging to the second, executes the dispatch fixture and refuses a missing trait name.

`generic_layout_written_generic_delimiters` checks a continued comma and closing angle in executable input, comment placement and malformed type parameters.

`generic_layout_written_open_angle` covers a struct and a function, their executions, a comment before the opening angle and an empty parameter list.

`generic_layout_width_boundaries` covers 42 inputs at 99, 100 and 101 columns, across one- and two-parameter structs, marked and colon variants, functions and controls with explicit or inferred outcomes. It checks both elaborations, stability, execution and a rejected built-in parameter. Two 101-column field lines remain open in RS14.

`field_layout_struct_fields_at_101_columns` holds both wide fields, including the comma and the case where a deeper indent exceeds 100. Both forms elaborate and execute the four `pair` scripts; a missing colon is refused.

`field_layout_control_payload_width` checks explicit result fields at file and trait rail depth, both semantic paths and a missing field colon.

`field_layout_borrow_origins` keeps two distinct borrowed-result origins through elaboration and the six slice-three scripts and refuses an origin clause without a name.

`field_layout_contingency_type` exercises normal termination, the fault handler and release, and rejects a message type other than `string`.

`field_layout_written_function_parameters` preserves the second input line, executes the function and rejects a missing input colon.

`field_layout_written_control_parameters` checks both contract forms, a scripted call and a missing parameter colon.

`field_layout_written_parameter_types` checks the four declaration forms, normal and faulting executions and a missing input type.

`field_layout_parameter_comments` checks an inline and two standalone comments in function and control parameter lists, including dispatch through a trait rail, with missing-type rejections.

`field_layout_written_struct_fields` preserves leading, trailing, type and closing comments, checks an ordinary and a copy struct, and rejects malformed fields.

`field_layout_width_boundaries` checks 42 authored and flat forms in nine declaration contexts. It requires exact layouts, stable printing, identical elaborations, 186 original/formatted script executions and malformed-type rejection. At that checkpoint a short variant constructor still lost an authored type break (RS14).

`alternative_layout_variant_field_type` preserves the written type break in the generic choice constructor, checks both elaborations and all three runs, and rejects a missing type.

`alternative_layout_constructor_comments` checks trailing and intervening comments in colon and marked forms against all three generic choice runs. It rejects a numeric constructor and a missing final marker.

`alternative_layout_outcome_field_type` checks the formatted named outcome, its status and script result, and rejects a missing type.

`alternative_layout_outcome_status` exercises a break on either side of the arrow and on both sides. A name in place of its number must produce G4.

`alternative_layout_contract_field_type` checks the recursive tally contract, its comment, the three runs, and rejection of an absent result type.

`alternative_layout_contract_postcondition` checks both arrow boundaries, the result-field reference, three executions, and rejection of a malformed condition.

`alternative_layout_result_origin_marker` checks an origin continuation with and without a continued type, six script runs in each spelling, and malformed origin names.

`alternative_layout_result_origin_names` checks the first and later origins separately and together, with comments, six scripts, and an invalid origin.

`alternative_layout_payload_opening_brace` checks the variant, named-outcome and control-result readers and rejects malformed payloads in all three.

`alternative_layout_payload_width_boundary` exercises flat and authored alternatives in the first and last positions of variants and named outcomes, in explicit results, and inside trait and implementation rails at widths 99, 100 and 101. Across 36 spellings it runs 180 original and formatted scenarios. Each case checks executable equivalence and rejects a malformed type. From the v2 crate, `cargo test --test surface alternative_layout_` ran all ten regressions. Replaying them on `e5d049b` failed all ten. The previous CLI produced 24 of the 36 expected layouts. The release CLI and the built workbench WASM formatter produced all 36 byte for byte, and both executed the same 180 scripts with erased comparisons. All twenty release campaign reports were byte-identical to the preceding full gate.

`punctuation_layout_alternative_field_colon` checks the generic choice, a named outcome and a borrowed result, including a type after a standalone colon and malformed types in all three grammars.

`punctuation_layout_struct_field_colon` checks two continued fields in the generic pair, including a type after a standalone colon, four fixture runs and a rejected missing type.

`punctuation_layout_input_colon` covers all four kinds of input list, comments, executable normal and fault paths, and an invalid type at each position.

`punctuation_layout_bound_colon` checks two separately bound type parameters, dispatches all ten trait fixture runs, and rejects an absent bound.

`punctuation_layout_struct_brace` checks an empty struct and a generic pair, the comment after the declaration head, their scripts and malformed fields.

`punctuation_layout_parameter_open` covers generic heads and the two boundary signatures, including attached and separate braced handlers, executes the fixtures, and rejects an incorrect opening delimiter.

`punctuation_layout_declaration_colon` checks compact and multiline alternative lists, both fixture executions, and rejection of numeric alternative names.

`punctuation_layout_function_result` checks a generic function on vector inputs of two element types, comments on either side of the colon, and an invalid result type.

`punctuation_layout_function_body` checks breaks before and after the binding operator as well as both at once, executes the generic function, and rejects an invalid body.

`punctuation_layout_width_boundaries` checks written and automatic layouts in nine declaration contexts at three widths. Each spelling checks identical elaboration, stable formatting, execution with the oracle, and rejection of an invalid type. From the v2 crate, `cargo test --test surface punctuation_layout_` ran all ten regressions. All ten failed when replayed on `22bc075`. The baseline CLI produced 27 of 54 expected layouts. The release CLI and the built workbench WASM bridge produced all 54 byte for byte and executed 264 original and formatted scenarios with erased comparisons in each environment. All twenty release campaign reports were byte-identical to the previous gate.

`head_layout_struct_name` holds the generic pair and a public copy struct, executes the original and printed programs, and rejects a number in place of each struct name.

`head_layout_variant_name` checks generic colon-form and marked copy variants, their executions, and numeric-name rejection in both forms.

`head_layout_outcome_name` checks both declaration forms, status-annotated payloads in an executed control and refusal of a numeric outcome name.

`head_layout_function_name` checks both visibility and name breaks in a generic function, calls it on two element types, and rejects an invalid name.

`head_layout_control_name` covers nested method calls, an asynchronous host operation and a contingent control, with oracle execution and an invalid name for each.

`head_layout_boundary_name` covers ordinary and faulting boundary runs, attached and separate braced handlers, and invalid boundary names.

`head_layout_trait_visibility` checks both placements of the trait name, ten dispatch runs and refusal of a numeric name.

`head_layout_resource_keyword` keeps two inline comments and a continued release clause, runs normal and fault cleanup, and rejects an invalid name and file visibility.

`head_layout_delimiter_width` distinguishes an emitted colon from a marked outcome, covers a wrapped control opener, and checks execution and rejection for both declarations.

`head_layout_width_boundaries` checks written and automatic layouts in nine declaration contexts. Each spelling checks its physical head width, stable formatting, identical elaboration, scripted execution and refusal of a numeric name. From the v2 crate, `cargo test --test surface head_layout_` ran all ten regressions. All ten failed when replayed on `9a9e372`. The baseline CLI produced 15 of 54 expected layouts. The release CLI and the built workbench WASM bridge produced all 54 byte for byte and executed 432 original and formatted scenarios with erased comparisons in each environment. All twenty release campaign reports were byte-identical to the previous gate.

`contract_layout_control_predicate` keeps the marker comment in explicit and inferred contracts, executes both spellings and rejects a missing predicate.

`contract_layout_function_marker` preserves the parameter comment, executes the function through a caller and refuses a malformed predicate.

`contract_layout_function_predicate` exercises both flat and continued parameters, a continued result and binding, and refusal of a malformed predicate.

`contract_layout_inferred_name` executes a control with a continued inferred contract and refuses a numeric result name.

`contract_layout_explicit_name` checks two outcomes separated by a bar, a continued payload with a postcondition, execution, and refusal of a numeric name.

`contract_layout_group_name` checks an executed alternative supplied by a continued group and refuses a numeric group name.

`contract_layout_outcome_width` covers a 101-column marker and name, with and without fields, and checks execution and rejection.

`contract_layout_predicate_width` checks explicit and inferred contracts at the width boundary and executes each against both interpreters.

`contract_layout_group_width` exercises a 101-column grouped outcome and refusal of a malformed group reference.

`contract_layout_width_boundaries` checks written and automatic continuations in seven contexts, including executed trait implementations. Each case checks its physical width, comment position, stable formatting, elaboration, script runs and rejection. From the v2 crate, `cargo test --test surface contract_layout_` ran all ten regressions. All ten failed when replayed on `8094897`. The previous CLI produced 14 of 42 expected layouts. The release CLI and the built workbench WASM bridge produced all 42 byte for byte and executed 408 original and formatted scenarios with erased comparisons in each environment. All twenty release campaign reports were byte-identical to the previous full gate.

`qualified_layout_effects` checks both sides of a dot, a multi-component name, two effects, explicit and inferred contracts, execution, and refusal of a numeric member.

`qualified_layout_clause_comments` checks both keyword comments after a width-induced expansion in explicit and inferred contracts, executes both and rejects a malformed effect.

`qualified_layout_named_outcome` formats the imported entry from a two-file snapshot, checks stable elaboration and execution of four observations, and rejects an unknown exported member.

`qualified_layout_outcome_group` checks both placements of the dot and the group marker, executes the imported group, and refuses a missing member.

`qualified_layout_implementation_trait` keeps comments on either side of the dot, executes dispatched methods and refuses an unknown imported trait.

`qualified_layout_generic_bound` executes a generic control bounded by the imported trait and refuses an unknown bound.

`qualified_layout_implementation_target` executes the implementation for the imported type and rejects an unknown target.

`qualified_layout_associated_type` checks the implementation rail, executes generic dispatch through its associated type, and refuses an unknown imported type.

`qualified_layout_bound_delimiter` holds a 100-column final member line and the closing angle in an executed imported bound, and refuses an unknown trait.

`qualified_layout_width_boundaries` checks seven declaration contexts with flat spelling and breaks on either side of the dot. It checks column bounds, comments, stable formatting, elaboration, scripted execution and refusal of a bad member. From the v2 crate, `cargo test --test modules --test surface qualified_layout_` ran all ten regressions. All ten failed when replayed on `b706082`. The previous CLI produced 21 of 63 expected layouts. The release CLI and the built workbench WASM bridge produced all 63 byte for byte and executed 504 original and formatted scenarios with erased comparisons in each environment. All twenty release campaign reports were byte-identical to the previous full gate.

`wrap_comment_control_close` covers explicit and inferred contracts, a following fault clause, execution and refusal of a malformed parameter type.

`wrap_comment_contract_end` checks both result forms, execution, and refusal of malformed contracts.

`wrap_comment_signature_tail` checks the final qualified effect in explicit and inferred controls, execution, and rejection of an invalid effect member.

`wrap_comment_function_signature` checks all three positions in an executed function and refuses a malformed body.

`wrap_comment_function_body` checks the final expression after parameter expansion, executes the function via a caller, and rejects a missing expression.

`wrap_comment_boundary_header` covers captures on the same and following lines, runs normal and fault cleanup, and refuses a numeric capture.

`wrap_comment_contingency_close` checks a continued name or type, normal and fault runs, and refusal of a malformed message parameter.

`wrap_comment_field_list_close` checks an executed struct, a variant payload and an outcome status, their closing comments and clause-specific refusals.

`wrap_comment_predicate_end` checks a continued conjunction before explicit and inferred results, executes both programs, and refuses a malformed predicate.

`wrap_comment_width_boundaries` checks nine declaration contexts at all three widths and both input layouts. It checks comment placement, idempotence, elaboration, execution, and rejection of an invalid name. From the v2 crate, `cargo test --test surface wrap_comment_` ran all ten regressions. All ten failed when replayed on `402d6f4`. At flat code widths of 99, 100 and 101 columns before the comment, nine declaration contexts were checked with flat and already continued input. The previous CLI produced 25 of 54 expected layouts. The release CLI and the built workbench WASM bridge produced all 54 byte for byte and executed 156 original and formatted scenarios with erased comparisons in each environment. All twenty release campaign reports were byte-identical to the previous full gate.

The comment-position sweep caught a failed draft that moved an intermediate
function argument comment again on the second format. Only a comment after
the final token moves to follow a wrapped statement.

RS14 closed on 13 December 2026 with its last part. A comment after an
interior comma of `uses` went to the line of `■` when the width moved
`uses` to a continuation and the next effect began a written line.
`qualified_layout_interior_effect_comma` (`v2/tests/surface.rs`) checks
both `■ ok` and `■ auto`. It checks the printed layout, a stable second
format, equal elaborations, one scripted run of each version and a [G8]
refusal. It fails when `FormatLines::carry_trailing` is a no-op.

**RS21.** Found and closed on 9 December 2026, with generic controls that
take callable parameters. A decision on a value of a generic variant
type, `Δ c` on `c: &choice<u16>` in a control that is not generic, was
taken for a Boolean decision and refused ("a Boolean alternative has no
payload", [U8]), though [U24] makes `choice<u16>` a type like any other.
The same decision in a generic control, on `c: &choice<item>`, was
elaborated (`tests/generics/choices.rails`), and so was a decision in an
instance. The cause: the instances that the written types of the
declarations name were made and declared to the elaborator only in the
rounds of `make_instances`, after the bodies of those declarations had been
elaborated, so a body did not see `choice⟨u16⟩` as a variant; a value of
such a type that holds an obligation was not seen to hold one either, which
left the `S<τ̄>` case of RS19 unreached. Now `elaborate_decls` makes and
declares them (`declare_pending`, shared with `make_instances`) before it
elaborates any body, and elaborates them with the others.
`tests/generics/instances_in_bodies.rails` (5 runs, 130 certificates, in
`generic_declarations_run_as_their_instances_u24`): controls that are not
generic decide on a `choice<u16>` through a borrow and by value and read the
fields of a `pair<u32>`, and one gives a `choice<ticket>` to a generic
control with the mark that its type asks for. Four mutants each fail it: no instance declared
before the bodies, the instances so declared left out of the program, those
instances held to the marks again, and `S<τ̄>` taken for no type parameter
(the case of RS19 that was not reached before).
A template takes such a value apart by `Δ ▾c`: unmarked, the decision
lends it, and its abstract instance refuses a payload moved out of the loan
([O3]), as every instance at a resource does.

**RS23. A named leave could not export a walk's item under its own name.**
Found and closed on 11 December 2026. At `48438e9`, writing `□ above {x}`
in the iterator walk of `first_above` was refused with “`x` is bound in two
nested bodies [W4]”. Giving the inner and outer names distinct spellings
checked and produced the expected traces. Ordinary loops already renamed
these two binders under [U9]. Walks now use that same renaming, including
the parameters and invariant of a positional walk. The braced reader also
refused a constructor in a walk header at its first field separator [G8].
`walks_bind_their_named_outputs_and_read_constructed_iterators_u9_u10` in
`v2/tests/iterators.rs` exercises both surface spellings and retains the
[W4] refusal for shadowing and the [C1] refusal for a conditional of view
type. Four runs of `walk_expressions.rails` agree with the erased and
native evaluations at both native size settings (oracle section 16.67).

**RS26. A control of a trait could be lent a cell.** Found and closed on
15 December 2026, with the checker's rules for a cell (oracle section
16.221). [W16] kept cells out of the types that implement a capability and
out of its associated types, since generic code takes a control of a
capability for a function of what it is given, and said nothing of the
signature of such a control: one with a parameter of the type
`&cell<u32>` could open the cell. The crate refused such a trait only
where a generic declaration was bound by it, and then in the words of
[W16] for an extern control and a host, since the abstract instance holds
the controls of a bound as signatures; a trait that no declaration was
bound by was read with the control. [W16] keeps a cell out of the
signature of a control of a capability since (core section 12 and its list
of changes, surface section 4.3), and the reader refuses the trait where
it is declared (`surface::elaborate`): for a parameter, for a payload
field, and for a payload field of an outcome that the control names.
Held by `no_trait_is_implemented_for_a_type_that_holds_a_cell_w16`
(`v2/tests/cells.rs`), which fails with any of the three left out.

**RS25. An owning walk could lose the associated type of an outcome binder.**
Found and closed on 11 December 2026. A generic control returned a vector
of its implementation's item type. Walking that returned vector directly
was refused with [C1], because the reader treated `rule.item` as a
declaration name. An explicitly typed temporary holding the same vector
checked. The reader now substitutes members when the call selects the
implementation. The positive string and resource cases, and the [O2]/[X2]
double transfer, are in `v2/tests/generic_associated_payloads.rs`.

**RS24. A conditional or slice inside a constructor was read as decision arms.**
Found and closed on 11 December 2026. A walk over
`cursor {values, ? skip → 1 │ 0}` chooses the initial scalar position.
The Rails reader refused it at [Y4] and the braced reader at [G8]. A
range inside a vector subscript was also mistaken for an arm at the outer
brace. The reader now tracks braces, brackets and parentheses while
identifying the arms and recognizes the start of a conditional field.
`walks_bind_their_named_outputs_and_read_constructed_iterators_u9_u10` in
`v2/tests/iterators.rs` reaches both scalar choices in both spellings and
keeps conditional statements inside genuine decision arms. A guarded slice
checks, an unchecked out-of-bounds slice is rejected by [P5] and ends
`X7 E-Slice` in the oracle (oracle section 16.70).

**RS22.** Found and closed on 10 December 2026, with the trait `iterator`.
[U12] lends the receiver of the method form as the control declares, and
the elaborator did so for built-in operations only: a call of the control
of a trait passed its receiver as written, so a receiver `&~self`, the one
that `next` has, was refused by [U11] ("an `&~` borrow argument must be
marked with `~`"), and generic code could not call `it.next()`. `trait_call`
lends the receiver exclusively where the control's receiver is `&~self`.
Held by every `it.next()` of `v2/tests/iterators/trait.rails`
(`the_trait_of_the_prelude_is_implemented_by_views_and_walked_by_generic_code_u24_u25`),
which a break that passes the receiver as written fails.

**RS20.** Found and closed on 9 December 2026, with generic controls that
take callable parameters. The instance of a generic declaration did not
replace a type parameter inside `box<…>`, nor close a written `S<τ̄>`
inside one, as it did inside a vector, a map and a borrow
(`surface/generics.rs`, `substitute` and `close_type`), and inference did
not look into a box (`unify`). `struct holder<t> {inner: box<t>}` was
refused at every use ("`t` is not a declared type"), as was a recursive
generic variant with `box<chain<t>>`. `tests/generics/boxes.rails` (2 runs,
in `generic_declarations_run_as_their_instances_u24`) builds `holder {box(x)}`,
whose type only the box gives, and walks a `chain<u32>` of three links;
mutants without the box arm of `substitute`, of `close_type` or of `unify`
each fail it.

**RS19.** Found on 9 December 2026, with generic controls that take
callable parameters; closed the same day in two steps. The second: a
payload binder of a generic callee had the template's type in the caller,
so a value of an instance type that holds an obligation, `b: boxed<t>`
given back at a resource, could not be passed on with the mark
(`unwrap(▾b)` was refused), a variant given back could not be decided on,
and a binder could not write the instance's type. Now the contract of a
call of a generic control has the payload types of the instance that the
types of the arguments give (`Elaborator::contract_at`,
`generics::Instances::instance_types`, in `defined_signature`, which every
call with binders asks): each type whose type parameters the arguments all
give is the type they stand for, closed to the instance it names, which is
made and declared there and elaborated into the program with the others;
one that a lambda alone gives, or that names an associated type, stays as
the template writes it. `tests/generics/binders.rails` (5 runs, 166
certificates): a boxed ticket given back and given on with the mark, a
variant given back and decided by `Δ ▾c`, a binder written `{b: boxed<u32>}`,
a bind `c := offer(x)`, and a generic control that calls two others, used at
a resource. Eight mutants each fail
the suite: the template's contract at every call, types substituted and not
closed, closed and not substituted, instances named and not declared, those
made in the bodies or in the instances left out of the program, an
associated type substituted, and a type with a parameter that no argument
gives closed. The first step: a slot whose type names a type parameter
of the declaration called takes the mark that the value given asks for
(`Elaborator::slot_holds_obligation`, `names_type_parameter`); the hidden
name of an expression that is not a place, given for such an `&τ`, has the
expression's own type; and an instance at types the program writes is not
held to the marks again, since its abstract instance holds its text to them
(`Elaborator.unmarked`, `generics::is_abstract`). Surface [U11] says so.
`tests/generics/resources.rails` (3 runs: `pass<t>` used at a resource with
the mark, at `u32` without, and `count_of([5, 6, 7])` for `source:
&[item]`) and `reject_u11_unmarked_instance_argument.rails` and
`reject_u11_marked_parameter_value.rails` hold it. What was found: [U11] says that a value of a type parameter
moves unmarked in generic code, and that the call that instantiates it
carries the mark. The crate does the opposite at both ends. In the
instance at a type that holds an obligation, the template's unmarked move
is refused ("moving a value whose type holds an obligation requires the
move mark"), while the abstract instance refuses the mark; and at the call,
`pass(▾x)` for `x: ticket` and a parameter `x: t` is refused ("`▾` is only
written when moving a value whose type holds an obligation"), since the
elaborator asks the template's parameter type, while `pass(x)` is
accepted. So no generic control that moves a value of a parameter type can
be used at a resource: the probe `control pass<t>(x: t) ■ done {value: t}
│ ■ done {x}` with `extern resource ticket` and a caller of `pass` is
refused whichever way it is marked. The same cause, the elaborator reading
a generic callee's parameter types as the template writes them, refuses an
expression that is not a place given for a borrowed parameter of a type
parameter: [U11] binds it to a hidden name first, and the name was given
the template's type, so `first_of([5, 6])` for `source: &[item]` is refused
("`item` is not a declared type"), as is `search.first([], even)`.

**RS18.** Found and closed on 9 December 2026, with the Rails reader of
callable parameters. A bind `x := ω(ā)` decides the control `ω` ([U6],
since 9 December), but the reader of modules renamed the name of a call in
an expression only as a function's: in a file that another imports, the
bind kept the name as written, which named the entry file's control of that
name where there was one. The probe: `util.rails` has a control `inner`
that gives `x` and a `pub` control `outer` that binds `v := inner(x)`;
the entry file has its own `inner`, which gives `x + 1`, and a run of its
`main(4)`, `util.outer(x) + inner(x)`, ended `result {10}` where the
program as written gives `result {9}`. A bind of `util.outer(x)` itself
was refused by [U22] ("`util.outer` is a control, where a function is
expected"). The reader renames the name of a call in an expression as a
function's or a control's now, and the elaborator tells them apart as
before. `a_bind_of_an_operation_decides_the_control_of_its_own_file_rs18`
(`v2/tests/modules.rs`) runs the probe (checked, `result {9}`) and reads the
core program's decisions on `util__inner` and `util__outer`;
`callable_parameters_in_rails_read_check_and_run_as_the_core_u27`
(`v2/tests/closures.rs`) holds it with `tests/closures/modules.rails`,
whose imported file binds its own control though the entry file has one of
that name. A mutant that renames the call as a function only fails both.

**RS17.** On 5 December 2026 `pub extern resource` and `pub extern control`
both checked on `90152aa` (15 certificates for each variant of
`tests/slice2_surface/boundaries_and_faults.rails`). The formatter erased
the first visibility marker and retained the second. Both host declarations
are program-wide under [U23], and neither admits a visibility marker in
the published grammar. `decl_host_declarations_reject_file_visibility`
holds the reader and the formatter to that grammar and runs the valid
host program, including its release on fault.

**RS16.** On 5 December 2026 the surface reader accepted a fault message
declared as `u32`. On `bfb124d`, `vn2 check` validated four certificates
for the program in `y12_the_fault_message_type_is_string_in_each_surface_form`
with that annotation; its run emitted the string `"caught"`. The boundary
in the core carries the message name and binds it as `string` under
[E-Supervise]. The surface reader now checks the declared type before
elaboration in all three Rails and braced forms.

**RS15.** Found and closed on 4 December 2026. The format command could
elaborate one entry and print another. The test command could read a
directive from a program returning 0, run a later revision returning 42,
and report zero failures for an expectation of 42. Both commands now
use the entry text they read, with imports resolved against its path.
The script API for a separate corpus driver still reads the program
from its file. The first repair broke three corpus tests that exercise
that API. Its replacement kept their nine settings runs, twelve retry
runs and both parser and interpreter scripts. A caller that supplies the
entry and imports in memory can use `surface::format_with_files`.
The tests in section 9 distinguish the on-disk and supplied entries.

Held up: layout [Y1] to [Y10] with errors that name their clause (60
malformed inputs), the word form, paths and masks [U1] to [U5], the
elaboration of statements ([U6] to [U8], [U10], [U11], [U13]) on the
specification's worked example, and a formatter that is idempotent on 400
programs.

## 9. Records, and the state of each finding

**RD1.** The status statements called phases 2 to 4 complete for slices 1 to
3. They were corrected on 23 November with this document.

**RD2.** The second review of the task rules, which the author named as owed
at acceptance, was made by the implementation itself in the commit that
implemented tasks, and left no written review. Its changes to [W11],
[E-AwaitHost], [TK6] and [I10] read as correct and stay. An independent
review is still owed.

**RD3.** Section 12 of the core has no entry for any choice made while
implementing slices 2 to 4 (RO9). Sections 3, 4 and 7 of `oracle.md` describe
slice 1 only.

A finding is closed here with the date and the test that holds it.

| Finding | State |
| --- | --- |
| RD1 | Closed 23 November 2026 by the corrected status statements |
| RD2 | Closed 23 November 2026: the independent second review of the task rules is [task-review.md](task-review.md), made by a reviewer that had written neither the rules nor the implementation. It read the rules against the semantics and probed the oracle of slice 4. The repairs of 22 November hold up. Its findings RT1 to RT4 are open |
| RD3 | Closed 22 December 2026. Section 12 of the [core](core.md) has the choices that RO9 names since 23 November. Section 3 of [the oracle](oracle.md) has the grammar of the whole text form, with one text that holds every form (`the_text_with_every_form_reads_and_so_does_its_print` and `the_text_form_names_every_word_and_glyph_of_its_reader`, `v2/tests/documents.rs`). Its sections 4 and 7 are of slice 1, as section 7 says in its title; sections 12, 15 and 18 have what the later slices add. |
| RT1 to RT4 | Closed: found 23 November 2026 ([task-review.md](task-review.md)). RT1: a cancelled `run` of an extern control can discard an argument that it cannot release, and [E-Run] does not say how an extern root asks the host. RT2: no rule withdraws the host operation that an owner waits for when a member's fault reaches the owner. RT3: nothing bounds `spawn`, so `count` can pass the range that [A3] gives it. RT4: the expansion of Theorem 4 loses the turn that `await` on a defined control gives up. The rules answer all four since 24 November 2026 (core section 12): [E-Run] and [TK4] for RT1, [E-MemberFault] for RT2, [E-Exhaust] for RT3 (which `push` and `insert` had too, for `len`), Theorem 4 for RT4; RT1 and RT3 by the author's choices of that day (core section 11). RT2 is closed on 24 November 2026: `runs_owner_waits` (`v2/tests/slice4/e_member_fault.core`) fails with the release taken out. RT4 is closed on 24 November 2026: `expand.rs` expanded only plain decisions already, and `slice_four_expansion_keeps_turns_and_runs_rt4` (`v2/tests/slice4.rs`) found and holds the case the theorem now leaves out, a control that runs an async one put into an async control. RT1 and RT3 are closed in the oracle and the erased semantics (`e_run.core`, `e_exhaust.core`). Since 25 November 2026 they are closed in the checker as well. For RT1, [TK4] refuses `bridge_lock` and `runs_finish_lock` (`e_run.core`), which give a lock by value to a run of a cancellable extern control and leave a run stuck. It accepts `bridge` and `runs_finish`, which give a lease. For RT3, a spawn adds one to the count with no condition, and [A3] bounds the count ([TK6]). `order` (`e_spawn_next.core`) proves `⊥` on the alternatives that the counts exclude, and `count_is_a_measure_that_spawn_and_await_next_change_tk6` holds the facts. Both tests are in `v2/tests/checker_slice4.rs`, and each fails when its part of the checker is taken out. Compiled code still lacks extern roots, member faults and capacity exhaustion (RB9) |
| RG1 | Closed 23 November 2026. `generate::valid` writes programs from their histories; `generated_valid_programs_run_to_an_end_and_reach_every_construct` and `the_checker_accepts_generated_valid_programs` (`v2/tests/harness.rs`) hold it, and `vn2 fuzz --seed 1 --count 300 --native` reports no finding. The mutation and backend tests run on generated programs too: `every_stuck_mutant_of_a_generated_program_is_rejected` (`v2/tests/checker.rs`) and `generated_valid_programs_agree_across_oracle_expansion_and_native_o0_o2` (`v2/tests/backend.rs`). The tests that run on `generate::template` name it |
| RG2 | Stands, and nothing rests on it since 23 November 2026. `generate::free` still writes shallow programs, most of them stuck early: they reach the ways of being stuck and no more. What a campaign counts as evidence comes from `generate::valid` and the generators built on it (RG1). |
| RC9 | Closed 23 November 2026. A certificate names its instances and holds no formula; the kernel makes the formula of each with its own matcher for the axiom list, and refuses a name that names none. `the_kernel_refuses_what_is_not_an_instance`, `the_kernel_grants_every_instance_that_the_search_makes` and `the_instances_of_the_arithmetic_axioms_hold_for_the_real_operations` (`v2/tests/kernel.rs`) hold it, with `certificate_kernel_rejects_corrupted_proofs_v1_to_v5` (`v2/tests/checker.rs`). The instances of [A3] to [A6] are held against real values since 24 November, as the last of these tests does for [A1], [A2] and [A7] to [A9]: `the_instances_of_the_data_axioms_hold_for_real_values`, `a_wrong_value_makes_the_instance_of_its_axiom_false` (`v2/tests/kernel.rs`) and `the_axioms_of_the_data_are_proved_and_what_they_do_not_say_is_not` (`v2/tests/checker_slice2.rs`) |
| RC10 | Closed 23 November 2026. The checker gives the kernel the goal, the premises, the terms and the rows (`kernel::Query`); the certificate names premises by their position in the checker's lists. The kernel has its own arithmetic and its own diagram, and uses of the crate the integers, the diagram package and the data of `terms`. `certificate_kernel_rejects_corrupted_proofs_v1_to_v5` holds it: the same certificate is refused for another goal, and so is a premise that the checker did not state. `CheckedProgram::revalidate` validates every certificate of a check again with a kernel that saw nothing of it, and the tests of the three slices call it |
| RC11 | Closed 23 November 2026: every question the checker asks goes through one function that validates a yes in the kernel and lists the certificate, with the clause `N1` for the feasibility of a history. `an_infeasible_history_is_ruled_out_by_a_validated_certificate` (`v2/tests/checker.rs`) holds it |
| RC12 | Closed 23 November 2026. The theory check (`v2/src/lia.rs`) gives a proof that the kernel validates (with the Split step of [V3]), a model that is evaluated, or the counted limit, which the checker reports with the clause `J6`. It is complete without bounds: where its splits do not end, the Omega test (`v2/src/lia/omega.rs`) decides the rows, by changes of variable in an equality without a unit coefficient and by the splinters of a variable that no side bounds with units, in the steps of [V3] as they are. `the_procedure_is_exact_on_integers_and_gives_up_only_at_a_counted_limit` and `a_condition_without_a_bound_is_decided_by_the_omega_test` (`v2/tests/checker.rs`) hold it: the second is a precondition on the difference of two parameters, whose answer was the limit. The tests of `lia.rs` compare 3,000 sets of rows with a search of every point, and those of `lia/omega.rs` compare the Omega test alone with it on 3,000 sets of rows in a box, 1,500 without a bound on any variable and 1,500 thin bands that only splinters refute; the kernel validates every proof. The limit remains for a search that is too long: the number of splinters grows with the coefficients. One theory check in the 1,252,564 of the mutant campaign goes on to the Omega test (the program of `a_condition_on_remainders_and_products_is_decided`), and none of the 300 generated programs or of the programs of the three slices |
| RC13 | Closed 23 November 2026. `vn2 check --certificates` writes a text that holds the tables of each body and, for every question, the goal and the premises as formulas, the names of the instances and the lemmas with their proofs (`v2/src/certificate.rs`; the format is in section 10 of the [oracle document](oracle.md)). `vn2 validate` reads a text and validates every certificate from it alone. `the_text_of_the_surface_programs_reads_back_and_validates`, `the_text_of_generated_programs_reads_back_and_validates`, `a_text_written_by_hand_validates`, `a_text_that_was_changed_is_refused`, `the_reader_refuses_what_is_not_a_text` and `a_proof_as_deep_as_the_search_goes_is_read_and_validated` (`v2/tests/certificate.rs`) hold it. Not there: a second checker by another hand; the reader is in the crate and uses its kernel |
| RC16 | Closed: 23 November 2026 for the time of a check, 24 November for the size of `check_body_inner`. The data kernel of the slice 2 backend test took 2,267 theory checks, and its expansion 2,538, in which the exchanges of the simplex method wrote 2.5 and 29.7 million entries of tableaus. They take 581 and 583 theory checks and write 120,731 and 5,333 entries; a check of either takes under half a second where it took 2.4 and 8.9, and the 300 generated programs take 5 seconds where they took 26. Four changes: the theory check looks for a model along its splits before it adds rounded sums, which had made 10,149 rows of 25; a model is asked only for the rows that a formula reads; every premise and every instance that a model fails is added at once; and the tables of the diagram have a hasher for small keys. The mutant campaign of 25 programs gives the numbers it gave before, mutant for mutant. While the theory check was not complete, adding the instances with the premises lost one valid mutant of the 5,403 to the limit of [J6], and they were added only for a model that failed no premise; since the Omega test decides that mutant (RC12), they are added together, which takes a fifth fewer theory checks over the campaign. `a_condition_on_remainders_and_products_is_decided` holds that program. `the_search_stays_small_on_the_kernel_program_of_slice_two` (`v2/tests/checker.rs`) holds it by counts, which `vn2 check --counts` prints, and `a_model_behind_a_refuted_branch_is_found_in_the_first_tableau` (`v2/src/lia.rs`) holds the first change. `check_body_inner` had grown to one function of 1,686 lines. Since 24 November it is the loop over the statements of a body, 58 lines: it makes the `Point` of each statement (its line, its selector, the histories that run it and the names they see), gives the statement to the method of its command (`check_bind`, `check_decide`, `check_loop`, `check_boundary` and the others), and keeps the histories that go on by [K3], whose three cases are the type `Flow`. There are 47 methods where there were two, the longest of 113 lines; what a call asks is one method for a capture and for a decision (`check_call`), and a leave of a loop is a `Leave` with a name for each part. The text of each rule was moved by a script and not retyped, and nothing that the checker does changed: the whole gate gives what it gave before, file for file, which is the certificates of the surface suites (450), the verdict on every generated program and on every mutant of both campaigns (6,851 of slice 1, 13,073 of slice 2), and the counts of the search of every campaign, number for number |
| RC15 | Closed on 1 December 2026, by tests of 24 and 25 November. Since 23 November tampering is tested on the instances, the premises and the goal of a certificate as well as on the steps of a lemma (`v2/tests/checker.rs`, `v2/tests/kernel.rs`). Since 24 November the checker is compared with the oracle for slice 2: control by control on the rule files of the data and on `facts_data.core` (`v2/tests/checker_slice2.rs`), and by `vn2 fuzz --slice 2` on generated programs and their mutants. Since 24 November the two are compared for slice 3 as well: control by control on the rule files of the borrows and on the clause tests of the loans (`the_rule_files_of_the_borrows_are_rejected_exactly_where_a_run_is_stuck`, `each_loan_rule_refuses_where_a_run_is_stuck_and_accepts_beside_it`, `v2/tests/checker_slice3.rs`), and on generated programs with borrows and their mutants (`the_checker_accepts_generated_programs_with_borrows`, `v2/tests/harness.rs`; `mutations_of_borrows_are_stuck_and_rejected`); and since 25 November for slice 4, on the rule files of the tasks (`the_rule_files_of_the_tasks_are_rejected_exactly_where_a_run_is_stuck`, `v2/tests/checker_slice4.rs`). This row said it was open after those tests had landed |
| RC17 | Closed 23 November 2026 for soundness: the kernel grants a range, the planes of a product and the constructor of a variant value only for a term that the checker wrote, and the search gives a term that it adds no range either. `a_term_that_the_search_added_has_no_range` (`v2/tests/kernel.rs`) holds it. Closed 24 November 2026 for the rest: the range that the element lacks cannot change an answer (the note in section 8 of the [fact logic](facts.md)), and a literal is a term of its type, so that every term has one sort; `a_literal_at_two_types_is_two_terms` (`v2/tests/kernel.rs`) |
| RC18 | Closed 23 November 2026: the search pairs constructor terms only when they have one number of arguments, and the kernel refuses the pair otherwise. `the_kernel_grants_every_instance_that_the_search_makes` and `the_kernel_refuses_what_is_not_an_instance` hold it |
| RC19 | Closed 23 November 2026: the checker keeps its names in ordered tables. `a_check_is_the_same_every_time` (`v2/tests/checker.rs`) checks 30 programs twice, the second time on another thread, and requires one certificate text (2,136 certificates) and one set of counts |
| RO1 | Closed 23 November 2026. A fault ends the scopes of an activation innermost first (`Machine::unwind` in `oracle.rs`, `trigger_unwind` in `erased.rs`), so a lexical boundary inside the body of a named boundary takes it first. The run `supervises` of `v2/tests/slice2/lexical_boundaries.core` holds it, with the trace of the finding |
| RO3 | Closed 23 November 2026. `resolve` refuses the ends that [E-Contingency] forbids, by [F5] and [F6] as the [core](core.md) lists them since that day: 22 files `v2/tests/slice2/reject_*.core`, one for each requirement. `terminate n` has a literal status, belongs to the entry control, which nothing invokes, ends its scopes by [E-Scope], and gives the end `terminated n` and no outcome; inside a loop of the contingency it ends the execution where it panicked (`ends_execution`, and `terminate_abandons` in `lexical_boundaries_stuck.core`). `□` in the body of a boundary, which `resolve` refused, leaves the loop around it (`leaves_inside`) |
| RO4 | Closed 23 November 2026. `recover ↑ ℓ` restarts the loop with its own parameters, read as operands, and no copy of them is kept; the body of the boundary does not mention them ([F5], `reject_f5_recover_parameter_in_work.core`). The runs `retries` and `recovers_outer` hold it, with `recover_without_parameter`, `recover_breaks_invariant` and `recover_abandons` for its stuck states. The backend restored a copy taken when the loop was first entered; its parameters stay in their slots now, and the twelve runs of `lexical_boundaries.core` agree with the oracle in compiled code |
| RC14 | Closed 23 November 2026 with RO3: the terminators of a contingency are requirements of form, and its end without one is `X1` by coverage ([K7]). The `reject` files hold it |
| RO2 | Closed 23 November 2026. An activation keeps the borrows it was passed, and the condition of an alternative reads the value at completion through them ([E-Formula], which says so since that day). `v2/tests/slice3/exit_conditions.core` holds it: the two controls of the finding, one that passes its parameter on with a true condition and one with a false one, beside the same two with a reborrow |
| RO6 | Closed 23 November 2026 for the two semantics and their hosts. A host names a place within one of its arguments and the step makes the reborrow ([E-Extern]); in a directive the place is written `&x…` or `&~x…`. `v2/tests/slice3/host_borrows.core` holds it with 11 runs that end and 10 violations, one for each way an answer can fail to be such a reborrow, and `the_seeded_host_answers_borrowed_payloads_with_places_within_its_arguments` (`v2/tests/slice3.rs`) for the seeded host. Closed for compiled code on 24 November 2026: a borrow in a payload points at the place the host names. `hosts_that_lend_from_and_write_behind_arguments_run_natively_ro6_ro11` (`v2/tests/backend_slice3.rs`) compiles the runs of the controls that the checker accepts in `checked_host_places.core`, `host_borrows.core` and `e_extern_writes.core` (28 runs; 15 with a host that lends) at both widths, at `-O0` and `-O2`, and compares them with the oracle and the erased semantics, end, trace and allocations; with the place replaced by a null pointer it fails. `slice_three_core_programs_agree_natively` names places now and is compared with the oracle too. ASan and `leaks` by hand: 73 runs, no error, no leak |
| RO7 | Stands: the erased interpreter is a transcription of the oracle, so an error of structure appears in both and compares as `Same`. What finds such an error is a rule file that states the end of each run, compiled code, which shares no line of either and is held to the end, the trace and what a run leaves behind its borrows, and the checker, which proves that a run of an accepted program is not stuck. RO1, the error that named this finding, was found by reading. |
| RO8 | Closed 23 November 2026. A resource type that occurs at any depth of a parameter or a payload makes a control impure (`Program::resource_occurs`), and the checker asks `control_is_pure`, which also looks for `run` in what the control reaches ([I10]). `v2/tests/slice2/pure_operations.core` holds it: two calls that return a resource inside a struct, and inside a variant, give two resources, and a pure control that answers in two ways is a violation |
| RO9 | Closed 23 November 2026. The contract of `insert` is that of the corpus prelude, `replaced {previous: v}`; the listing of section 3 of the [reference model](references.md) and the core form of its example 6.3 were short of the payload and are corrected (its section 16). The example runs as `touch` in `v2/tests/slice3/builtin_operands.core`. Section 6.6 of the [core](core.md) names the built-in operations, and the row X2 of its section 6.10 the clauses of the labels `X2 E-Field`, `X2 E-Index` and `X2 E-Supervise`, with an entry in its section 12; `X5 E-Resource` is a check of the oracle on its own table. `done terminated` went with RO3 |
| RO10 | Closed 23 November 2026. The operand of a built-in follows the rule of any operand for a parameter of that type. `reject_c1_push_shared.core`, `reject_c1_push_by_value.core`, `reject_c1_get_exclusive.core` and `reject_c1_remove_key_exclusive.core` (`v2/tests/slice2/`) hold the refusals, and `builtin_operands.core` (`v2/tests/slice3/`) the runs: `&~p` lends, and a name of type `&~` passes the borrow itself, after which a second use of it is `X2` |
| RO11 | Closed 24 November 2026 for the two semantics and their hosts. A host leaves a value behind an argument lent exclusively, and the step writes it through the argument's tag ([E-Extern], [E-Host]). `v2/tests/slice3/e_extern_writes.core` holds it with 13 runs: the write is what the condition reads, through a borrow name as well, a struct written whole or left, the write ends a borrow made through the argument before the call (`X4 B1`, with that cause in `DEATHS` of `v2/tests/slice3.rs`), the borrow of the payload is made after it, and six violations (a condition false after the write or without one, a value of the wrong type, a write behind an argument lent shared, in two controls, a change to a token). Closed for compiled code on 24 November 2026, with RO6: the stub of a host writes behind the argument, releasing what it replaces, after it prints the event and before it makes the borrows of the payload, and `script::native_runs` keeps the runs whose host writes. The same test holds it with 10 such runs; each of these fails it: no write behind a `bool` lent to a host (RB13), no release of the old value, the event printed after the write, and the borrows of the payload made before it. The test of the stand-in, `runs_whose_host_writes_are_left_out_of_compiled_code_ro11`, is gone with it |
| RO12 | Closed 24 November 2026. [E-Unwind] of the core gives the order of release under a fault (the names of a body in the reverse of the order in which its text first binds them, the parts of a value from the first), and the oracle follows it. `v2/tests/slice2/checked_release_order.core` holds it with ten runs in the oracle, the erased semantics and compiled code at `-O0` and `-O2`; one of them differed before |
| RO13 | Closed 1 December 2026. `outcome⟨f⟩` names the contract of a control `f` in a field of a struct or a variant and in a signature written before `f`, and is refused by [T6] where a payload of `f` holds a borrow or a view. `v2/tests/slice2/outcome_types.core` (5 runs: a struct and a variant that hold a captured outcome, a parameter that names a later control, and a struct left unconsumed, stuck X5), held against the checker by `outcome_types_in_declarations_are_held_against_the_oracle_ro13` (`v2/tests/checker_slice2.rs`: 1 refused by [O5] where the run is stuck, 4 accepted); refusals `reject_t1_outcome_cycle.core`, `reject_t1_outcome_itself.core`, `reject_t1_declared_outcome_cycle.core` (accepted before) and `reject_t6_outcome_of_lending_control.core` (refused by [C1] before). Each of four breaks of the fix fails a test |
| RO14 | Closed 24 November 2026. Where a borrow type is expected the reader takes `&p`, `&~p`, or a name or a field of a view of that type, and a function a place ([C1] and [W5a] of the [core](core.md), section 12). Eight files `v2/tests/slice3/reject_c1_*.core` hold the refusals: a value, a constructor and a literal key for a borrow parameter, a name of exclusive borrow type for a shared one, a value in a bind of borrow type and in a field of a view, `&p` and a constructor for a function |
| RO15 | Closed 24 November 2026. A formula reads through a borrow only while its tag is alive ([E-Formula], row X4 of section 6.10 of the [core](core.md)). `formula_through_dead`, `formula_through_gone` and `condition_through_dead` in `v2/tests/slice3/b1_access.core`; `formula_is_no_access` holds that a formula still changes no tag |
| RO16 | Closed 24 November 2026. A function reads a place given for a borrow parameter where it is and makes no borrow ([E-Fn]). `reads_in_place` and `function_read_ends_exclusive` in `v2/tests/slice3/e_borrow_operands.core`; the death of the second is named as a read |
| RO17 | Closed 24 November 2026. A call and an exit read a borrow for a formula only where the signature mentions it. `passes_dead` in `v2/tests/slice3/b1_access.core`: a dead borrow passed to a control that does not read it ends, and one passed to a control that does is stuck in the callee |
| RO18 | Closed 24 November 2026. The operand of a decision or a capture for a parameter `&~τ` is `&~p` or a name of that type, with or without the move mark ([C1]). `reject_c1_place_for_exclusive_parameter.core` and `reject_c1_move_mark_on_shared_borrow.core` (`v2/tests/slice3/`); the program of RC27 with `▾` is read and accepted |
| RO19 | Closed 3 December 2026. The work of an access of the oracle grows with the tags of its own root, not with every tag of the run (`TagTable::by_root`, `children` in `v2/src/oracle.rs`). `a_deep_recursion_runs_in_time_linear_in_its_depth` (`v2/tests/conformance.rs`: 200,000 activations in two minutes at most, about 4 s in a debug build); the borrow suites of slices 3 and 4 hold the answers, which did not change |
| RO20 | Closed 3 December 2026. A built-in operation captured at two types has an outcome type for each, that of its own contract ([C4]), where both had the type of the first (`intern_outcome_for_contract` in `v2/src/resolve.rs`). Test: `captures` of `v2/tests/slice2/op_checked.core` (`checked_mul` at `u8` and at `usize`) and of `checked_arithmetic.core` (`checked_add` at `u8` and at `i64`), in the oracle, the checker and compiled code; refused by [C1] before |
| RO21 | Closed 4 December 2026. Run directives resolve nominal outcomes from their declared type. Test `scripted_outcomes_are_read_in_the_declared_type_ro21` in `v2/tests/conformance.rs`. |
| RO22 | Closed 8 December 2026. The erased semantics forms a saturating product of two words with `checked_mul`; one past `i128` takes the bound of its sign, where `u64.max *| u64.max` gave 0. Tests: the control `product` of `v2/tests/slice1/e-arith-total.core` and of `checked_total.core` (compiled too), each failing with the old `erased.rs`. |
| RO23 | Closed 15 December 2026. `resolve` asks the generic declarations too before it reads `bytes(p)` as the byte view: a call of a generic function named `bytes` was refused as a view that stands outside a borrow. Test `a_generic_function_named_bytes_is_called` in `v2/tests/byte_views.rs`, which fails with the old test of the name (the break `the byte view hides a generic function`, oracle section 16.220). |
| RO24 | Closed 15 December 2026. A run is given a value of a type that holds a cell, and a directive writes a float, a vector, a map and a captured outcome behind boxes and cells: `Config::fits`, `fits_in_program` and the reader of directives look through both (`Type::held`), where they looked through a box alone or through neither. Test `a_run_is_given_a_cell_and_a_box_as_the_values_they_hold_ro24` in `v2/tests/cells_native.rs` (oracle section 16.222). |
| RO25 | Found and closed 15 December 2026. The reader accepted a map whose key type holds a float ([C1]) or a cell ([W16]) through an outcome type: `Globals::holds_float` never looked in the payloads of an outcome, and the keys in the payloads of the outcomes were asked once, where each was read, so a cell behind an outcome read after the map passed. `holds_float` looks in the payloads and the pass over the outcomes asks the keys again; [C1] of the core says where the float may stand. Tests `no_key_of_a_map_holds_a_float_a_cell_or_a_link_through_an_outcome_ro25` and `a_map_keyed_by_an_outcome_orders_its_payloads_and_none_is_a_float` in `v2/tests/map_keys.rs` (oracle section 16.227). |
| RO26 | Found and closed 16 December 2026. Where the fault of a member reached its owner while the owner was ready in the work of a named boundary, the erased semantics ended the work by the formulas after the statement at which the owner stood, and released nothing that the statement would take; the oracle and compiled code released it. `Machine::enter_named_contingency` of the erased semantics ends the work by the formulas before the statement where the owner stands before it. Older than `await first`. Test `a_member_fault_at_a_ready_owner_in_a_named_boundary_releases_before_the_statement_ro26` in `v2/tests/backend_slice4.rs` (oracle section 16.233). |
| RO27 | Found and closed 17 December 2026. The host completed a cancellable operation among the operands of `await first` with `cancelled`, which [E-Extern] allows and the operand does not list ([W18]); [E-First] selected the operation's site, which has no arm for it, so the run was stuck, compiled code reached `unreachable`, and the checker accepted the program. Core [W12] and [E-First]: such a completion selects the form's `cancelled`. Runs of `two_of_the_host` and `partial` in `v2/tests/first/e_first.core` (two semantics, compiled code), and `a_host_that_completes_an_operation_of_a_form_with_cancelled_selects_the_forms_ro27` in `v2/tests/generated_firsts.rs` (oracle section 16.239). |
| RC1 | Closed 24 November 2026. A loop renames at its entry every place its body lends exclusively ([I9]), a borrow bound in the body among them. `a_loop_renames_what_its_body_lends_exclusively_i9` (`v2/tests/checker_slice3.rs`): the six programs of the review (an assertion on a later turn, an overflow, an index past the end, a write through a field of a view, the precondition of a call through the borrow, an assertion after the loop), each stuck in the oracle and refused ([P1], [P3], [P5]) where it was accepted with validated certificates, and three of them with an invariant that says what the borrow writes, which run to their end and are accepted |
| RC2 | Closed 23 November 2026. A captured operation writes its `&~` operand at the capture: the place gets a fresh name there, and the conditions of the alternative relate the collection before and after when the outcome is decided ([I12] of the [fact logic](facts.md), which says so since that day). `a_captured_operation_writes_where_it_is_captured_i12_b5` (`v2/tests/checker_slice2.rs`) holds it with the program of the finding and three more that are stuck in the oracle and refused, and four that end and are accepted with what the alternative says of the length |
| RC3 | Closed 23 November 2026. The record of a capture goes with the value: an assignment to the name drops it, a bind or an assignment of a captured outcome carries it to the new name, and a loop that assigns the name drops it at its entry. `the_facts_of_a_capture_go_with_the_captured_value_i12` holds it, with a program that is stuck and refused for the assignment and one for the loop |
| RC4 | Closed 23 November 2026. The checker records the ownership of every name at each statement of `B₁` that may fault, and checks the terminators of `B₂` once for each such state, with the names around the boundary as they were then: [O5] at `terminate n`, and at `recover ↑ ℓ` [O2] for the parameters it reads, [O5] and [O6]. A statement of `B₂` that may fault passes those states on to the boundary around it, and [F2] and [F6] are required of the names around a boundary where its `B₁` faults ([F5] of the [core](core.md) says so since that day). `a_contingency_ends_in_the_state_of_the_fault_f5_o5`, `a_fault_of_an_inner_contingency_is_a_fault_of_the_work_around_it_f5`, `recover_reads_the_parameters_and_ends_the_iteration_o2_o5_o6` and `the_names_around_a_boundary_are_judged_where_the_work_faults_f2_f6` (`v2/tests/checker_slice2.rs`): 13 programs, each run in the oracle as well; the checker of before refused the valid ones and accepted the stuck ones |
| RC5 | Closed 23 November 2026. [E-Boundary] answers the question: what the boundary has in its care ends with the scope of `B₁`, so a terminator that ends that scope, and the end of `B₁`, are refused by [O5] where a value in its care holds an obligation. `what_a_boundary_has_in_its_care_ends_with_its_work_o5` (`v2/tests/checker_slice2.rs`): both programs of the oracle suite are refused, and a work that always faults, whose contingency consumes what it was given, is accepted |
| RC6 | Closed 23 November 2026. [E-Supervise] and [F6] answer the question: nothing encloses a statement of the contingency of a named boundary, so a call there that may fault is refused by [F1]; `fault` and `escalate` are its ends, and the contingency of a lexical boundary may call what faults where the control permits it. `nothing_encloses_the_contingency_of_a_named_boundary_f1_f6` |
| RC7 | Closed 23 November 2026. The move mark of the core text stands only on an expression that is consumed, which its position decides ([E-Var]); on an operand of an operator, an argument of a function, the base of a field or an index or the place of `len` or `clone` it is refused when the text is resolved, by [O3]: a read moves nothing. `a_move_mark_stands_on_what_is_consumed_o3` (`v2/tests/checker_slice2.rs`) refuses three such forms and accepts and runs the mark on a bind, a field of a constructor and an element of a vector |
| RC8 | Closed 23 November 2026. A component has the declared interval of its type only as a component of a value term, as [A9] of the [fact logic](facts.md) has it; read out of a constructor at any depth it is the term written there and has none. `a_component_read_out_of_a_constructor_has_no_declared_interval_a9`: a formula that holds for every `u32` and fails for `a + 1` at the end of the range is stuck in the oracle and refused, and the same formula of a component of a name is accepted |
| RC20 | Closed 23 November 2026. The effects of a named boundary include those of the boundaries its `B₁` supervises (`resolve.rs`), as [F6] says of what supervises. `the_effects_of_a_supervised_boundary_count_toward_what_supervises_f3_f6`: a boundary that supervises one that writes is accepted, and the control that supervises it must allow the effect |
| RC21 | Closed 23 November 2026. The statements of `B₂` have the histories of the statements of `B₁` that may fault: for a lexical boundary the disjunction of their reach, and for a named boundary, whose `B₂` is checked in a diagram of its own, all or none by whether one of them can happen. [F5] of the [core](core.md) says so now (section 12). `a_contingency_runs_on_the_histories_that_fault_f5_f6_p6` (`v2/tests/checker_slice2.rs`): five programs, each run in the oracle as well. |
| RC22 | Closed 24 November 2026. A model of a candidate gives a content one number (`v2/src/facts/completion.rs`), the theory check asks the Omega test before its splits take turns and looks for a model after every round of rounded sums, and a node of a diagram is a step of [J6] and a count. The five programs are in `v2/tests/kernels/`. Tests: `the_diagram_stays_small_on_programs_with_constructor_terms` (four programs: at most 500 theory checks and 150,000 nodes each, where one question had passed 540,000 nodes), `rows_that_keep_the_splits_are_decided_by_the_omega_test` (8.8 million entries where there were 81.8 million; since 3 December `rows_that_kept_the_splits_are_decided_rc22`, at most a million entries and no Omega test, see RC35) and `the_nodes_of_a_diagram_are_steps_j6` in `v2/tests/checker.rs`; `constructor_terms_are_one_value_exactly_where_their_contents_are_a4_m1` in `v2/tests/checker_slice2.rs` (one program accepted, two stuck and rejected). All 900 generated programs of slice 2 are answered, and both mutant campaigns give the answers they gave before, mutant for mutant: 6,851 mutants of 25 programs of slice 1 and 13,073 of 40 of slice 2 |
| RC23 | Closed 23 November 2026. On the histories that did not see the capture, a decision on a captured outcome adds the conditions of the captured operation over fresh names, each of the type of its parameter; `old(p)` is another name than `p` for an `&~` parameter alone ([I12], section 14 of the [fact logic](facts.md)). `a_captured_outcome_keeps_its_conditions_where_the_capture_is_not_visible_i12` (`v2/tests/checker_slice2.rs`): through the payload of a loop, as the parameter of a loop, with one fresh name in two conjuncts of a condition; a condition that says less than the exit claims is stuck in the oracle and refused, and what a condition says of an argument is not known of the name that was the argument |
| RC24 | Closed 24 November 2026. A name in the care of a boundary is, in the contingency, the constant expression that it was ([I3]). Test: `a_name_in_the_care_of_a_boundary_is_the_constant_it_was_i3` in `v2/tests/checker_slice2.rs` (a program that was refused, and one that is stuck and rejected); seed 781 of `vn2 fuzz --slice 2` |
| RC25 | Closed 24 November 2026. A counterexample gives no number for a name of a data type, and its length where the model has one ([M2]). `a_counterexample_gives_no_number_for_a_name_of_a_data_type_m2` (`v2/tests/checker_slice2.rs`) |
| RC27 | Closed 24 November 2026. An assignment through a name of exclusive borrow type asks [O2] of the name ([E-Assign]). `a_borrow_name_that_moved_is_not_written_through_o2` (`v2/tests/checker_slice3.rs`): three programs stuck in the oracle and refused (the name moved by a bind, by a bind with the move mark, by a call), one with the move mark accepted; and `old_name_is_moved` of the rule files |
| RC28 | Closed 24 November 2026. The arguments of a function applied in an operand are accesses while the borrows of the operands before them are live ([L2]). `a_function_in_an_operand_reads_while_the_statement_lends_l2` (`v2/tests/checker_slice3.rs`): the program above stuck in the oracle and refused, and the function applied to another name accepted; accepted before |
| RC29 | Closed 24 November 2026. A borrow in the operand of `len` is used where `len` is applied ([L2]). `a_borrow_in_the_operand_of_len_is_not_used_after_it_l2` (`v2/tests/checker_slice3.rs`): `len(&v)` in the payload of an exit, beside a move of `v`, and in the payload of a leave, each run in the oracle and accepted; refused before |
| RC30 | Closed 24 November 2026. At `recover ↑ ℓ` a name bound in a body within the restarted loop is not live after the restart ([L2a]). `a_name_bound_within_the_restarted_loop_is_not_live_after_recover_l2a` (`v2/tests/checker_slice3.rs`): the program above runs to its end in the oracle and is accepted (refused before), and one that carries the borrow on through a parameter of the loop is stuck (`X4 B1`) and refused by [L3]; the test fails with the old condition |
| RC31 | Closed on 25 November 2026. Held by `a_task_set_holds_shared_and_exclusive_loans_until_drained_tk3`, `an_inner_iteration_can_lend_to_a_set_carried_by_an_outer_loop_tk3`, and the scope, availability, payload and exclusive-write tests in `v2/tests/checker_slice4.rs` |
| RC32 | Closed 1 December 2026: the condition stays. The finding said that it makes no checked program safer, and the author chose to drop it on that ground; a run of the oracle showed the ground false before the rule changed. The host completes a member's awaited operation, cancels the root's cancellable wait on the turn where the member is ready, the root takes the turn and faults, and the member is stopped with a lock that is not fault-releasable (stuck X8 E-Stop). Without the condition the checker accepts that program; with it the member is refused by [TK4]. `a_stopped_member_can_hold_the_payload_of_its_awaited_extern_control_rc32` (`v2/tests/checker_slice4.rs`, program `ROOT_CANCEL_PAYLOAD`); [TK4] of the core says how the payload reaches a stopped task (section 12) |
| RC33 | Closed on 25 November 2026. `exclusive_call_operands_update_the_same_record_rc33` and `a_capture_keeps_both_exclusive_postconditions_rc33` in `v2/tests/checker_slice3.rs` hold the caller’s field values against the oracle. See section 5 |
| RC34 | Closed on 1 December 2026. A set had a name for each alternative of `await next`, and the model gave every name of a sort without arithmetic that no row speaks of one number, with task sets of no sort: one name for the producer's alternatives, a number of its own for such a name, `SortTag::Tasks`. `the_count_facts_of_a_set_keep_the_diagram_small_rc34` (`v2/tests/checker_slice4.rs`) fails without each (section 5) |
| RC35 | Closed on 3 December 2026. Nested calls of a function with `mod` in an operand reached the limit of [J6] on an overflow question (section 5). Since [A7] has one row for its case, seed 376 of slice 4 is accepted and `the_quotients_of_one_name_keep_the_diagram_small_rc35` holds the diagram; since the search adds the instances of the terms of a candidate before it checks it, the reproducer (`v2/tests/kernels/nested_quotients.core`) is accepted and a mutant that took 9.5 minutes is rejected in a second: `the_nested_quotients_of_rc35_are_decided`, `a_product_of_remainders_is_bounded_before_it_is_checked_rc35` |
| RC38 | Found and closed on 3 December 2026. After RC35 a candidate held the band of a quotient that its contradiction does not need, and the Omega test, choosing the removal with the fewest splinters however many rows it added, reached the limit of [J6] on seed 9890 of slice 4 (section 5). The test weighs the rows that a removal adds before its splinters: `v2/tests/kernels/nested_functions.core` is accepted, `the_nested_functions_of_rc38_are_decided`, `the_rows_that_a_removal_adds_are_weighed_before_its_splinters_rc38` |
| RC39 | Closed 4 December 2026. `the_three_quotient_programs_of_rc39_have_answers` in `v2/tests/checker.rs` checks all three original programs, validates their certificates and rejects the variants that the oracle gets stuck on (section 5). |
| RC40 | Closed 3 December 2026. A use on the path that bypasses a loop kept a loan live across a restart in the loop. The checker now accounts for the loop entry (section 5). Test `a_restart_keeps_the_history_that_entered_its_loop_rc40` in `v2/tests/checker_slice3.rs`. |
| RC41 | Closed 4 December 2026. A returning control inside a loop kept a local borrow live into a subsequent iteration. Held by `a_control_exit_ends_the_loop_without_a_later_use_rc41` in `v2/tests/checker_slice3.rs` (section 5). |
| RC42 | Closed 4 December 2026. `the_five_phase_five_search_findings_are_decided_rc42` in `v2/tests/harness.rs` holds all five seeds. The 10,000-seed phase 5 rerun accepted them within the original budget (sections 3 and 5). |
| RC43 | Closed 4 December 2026. The early Omega test keeps its allowance on slice 2 seed 2584. `an_early_omega_test_leaves_steps_for_the_next_round_rc43` validates both an integer refutation and a model of the reduced rows (section 5). |
| RC44 | Closed 4 December 2026. The ten-second release campaign checks seed 4180. `guarded_sites_share_their_parents_diagram_rc44` bounds the nodes for eight interleaved decisions. `the_witness_gives_interleaved_sites_in_program_order_m2` checks a stuck run and the order of its history (section 5). |
| RC45 | Closed 5 December 2026. `set_tick_limit` resets `TICKS` to `0` alongside `TOTAL_TICKS`, so a fresh tick budget does not inherit the preceding check's 4,096-call sampling phase. Held by `a_fresh_tick_budget_does_not_inherit_the_sampling_phase_rc45` in `v2/tests/checker.rs` and the WASM repeatability check in `editors/web/src/test/rails_and_wasm.test.ts` (section 5). |
| RC46 | Closed 11 December 2026. The retry prefers the fewest selected history outcomes. `the_map_contingencies_of_rc46_have_answers` and `the_repeated_conditional_of_rc46_has_an_answer` exercise the two reductions and their stuck variants. The long slice-5 campaign accepted all 10,000 (oracle section 16.85). |
| RC47 | Closed 10 December 2026 (found the same day). Lending a view made no access behind its borrows, so a borrow made through the view's exclusive borrow survived a call that wrote behind it, accepted and stuck (since `4e1fc7d`). Held by `through` and `inner` of `v2/tests/iterators/stuck/items.rails` (section 5) |
| RC48 | Closed 10 December 2026 (found the same day). The typer applied [W6] to written types only, so a vector literal or `box(…)` of a view was accepted and its run was stuck (`X4 B1`, checked with a `4e1fc7d` build). Held by `a_vector_literal_or_a_box_holds_no_view_w6_rc48` (`v2/tests/iterators.rs`, section 5) |
| RC49 | Closed 11 December 2026. `v2/tests/mixed_origins.rs` checks four items after writes to a separate root, rejects writes to their actual sources at [L3], and compares the oracle outcomes (section 5). |
| RC50 | Closed 11 December 2026. A later tableau splits in reverse term order. The seed-4 modulus mutation gets [P1] and is stuck at [X7]. The unshifted program checks. Held by `the_shifted_modulus_of_seed_four_gets_an_arithmetic_answer` (section 5). |
| RC51 | Closed 11 December 2026. The unchanged post-state of a captured swap miss refers to that capture. `a_captured_swap_miss_preserves_the_vector_at_capture` also rejects a stale element assertion after a subsequent swap (section 5). |
| RC53 | Found and closed 14 December 2026. The checker replaced `is_scalar_boundary` of a string literal at a numeral by a constant while it built the formula, with no axiom behind it and nothing in the certificate; [A3] gives the answer now, as an instance that the kernel computes (section 5, oracle section 16.213). Test: `at_a_numeral_the_boundaries_of_a_string_literal_are_known_a3` (`v2/tests/string_literal_facts.rs`). |
| RC52 | Closed 12 December 2026 (found the same day). The pairwise instances are walked from a count of the terms already paired instead of through a set of every pair; the same pairs in the same order. Held by `each_pair_of_terms_is_walked_once_across_calls` (section 5). |
| RC54 | Found and closed 14 December 2026. The search made the instance of its length for every string literal of every query, and the campaigns showed 9 to 21% more nodes of diagrams for the same queries; a literal waits for it until a term is the length of something that may be a text ([J3], section 5, oracle section 16.214). Test: `a_literal_has_its_length_once_the_length_of_a_text_is_asked_rc54` (`v2/tests/string_literal_facts.rs`). |
| RC55 | Found and closed 15 December 2026, in the checker's rules for a cell before they were published. The rules counted every `await` as a write to the contents of every cell ([L3] (a)) and not the supervision of an `async boundary`, whose body waits in the task that supervises it ([E-Supervise]): a control that held an opening across one was accepted, and its run is stuck by [B1] where a member that had the turn opened the cell. The core's [L3] (a) had the same gap and names the supervision since (core, section 12). Test `the_supervision_of_an_async_boundary_writes_the_contents_of_every_cell_l3` in `v2/tests/cell_rules.rs` (oracle section 16.221). |
| RC56 | Found and closed 16 December 2026, by the campaign of slice 5 that validated the generator of promises (seed 4955; older than the promise). The term of a conditional that is not a formula was a fresh name at each translation ([I14]), and a function is unfolded where it is called, so an obligation that repeated a bind of nested calls of a function with a conditional had two names for each and was decided only through the arithmetic above them: the limit of [J6]. The solver names a conditional once for its condition and branches (`Solver::conditional`; fact logic [I14], change 42). Tests `a_conditional_written_twice_is_one_name_rc56` and `conditionals_that_differ_are_two_names_rc56` in `v2/tests/checker.rs` (section 5, oracle section 16.232). |
| RC57 | Found and closed 17 December 2026. A feasibility query unused at the root exceeded [J6] for two link updates. Tested by `updating_slot_links_does_not_query_a_restart_of_the_root_rc57` in `v2/tests/checker.rs`. |
| RC58 | Closed 22 December 2026. Seven conditional writes to one index of a borrowed vector reached [J6] though the program is valid, and five fixtures of the port were split for it (section 5; `rattle-proposals.md`, section 3). Recorded here on 21 December 2026 (RD4), held by the twelve tests of `v2/tests/reads.rs` and the unit tests of `facts/search.rs` and `facts/completion.rs`. |
| RC59 | Found and closed 22 December 2026. A counterexample listed names that have no value on its history, `k = 0` for a name that another arm binds (section 5). Held by `a_counterexample_shows_the_names_that_have_a_value_rc59` (`v2/tests/messages.rs`). |
| RC60 | Closed 24 December 2026; found 22 December 2026. The queue fixture `wait_room.rails` checks, and with every call written out by `vn2 expand` it was refused at [J6], after 62 million nodes and with 8.3 GB of memory. The search for a model of a question joined every premise that leaves a choice (section 5; oracle section 16.663). Held by `v2/tests/written_out.rs`, unit tests of `facts.rs` and `facts/search.rs`, and a step of the workflow. |
| RC61 | Found and closed 22 December 2026. [I10] calls a built-in operation without effects pure, and the checker treated none as pure, so it refused programs that decide one twice on equal operands (section 5). Tests: `v2/tests/pure_operations.rs`. |
| RC62 | Found and closed 22 December 2026. The contracts of checked arithmetic said nothing of `overflow`, of a product or of a quotient, so no program could prove an overflow away (section 5). Tests: `v2/tests/checked_conditions.rs`, `v2/tests/corpus.rs`. |
| RC63 | Found and closed 22 December 2026. Each `swap` or `slide` on one vector doubled the work of the checker, and eight of 10,000 generated programs were not decided (section 5). Tests: `a_chain_of_moves_keeps_the_length_of_a_vector_rc63` (`v2/tests/reads.rs`), `a_move_in_a_copy_of_a_vector_answers_as_the_first_did_rc63` (`v2/tests/pure_operations.rs`). |
| RC64 | Found and closed 24 December 2026. A control that adds to a count under twelve conditions was refused at the checker's limit, since each combination of them was a case of its own (section 5). Tests: `v2/tests/bounds.rs`. |
| RC65 | Found and closed 26 December 2026. The kernel did not validate the certificate of a policy that holds, in two cases: one was refused with [V1], and the other was accepted while the text of its certificate was refused (section 5). Tests: `v6_a_silent_boundary_leaves_what_can_happen` (`v2/tests/policy_rules.rs`), `v6_what_the_body_has_proved_takes_nothing_from_a_policy` (`v2/tests/policy_tasks.rs`). |
| RC36 | Closed on 1 December 2026 (found on 30 November by the mutants of slice 4). The checker accepted a write to a lent place in the work of a boundary that faults when the contingency restarts the loop around (`recover ↑ ℓ`) and the borrow is used after the loop; a run was stuck (X4 B1). What is live at the start of a contingency is live throughout its work now: `what_a_contingency_that_restarts_a_loop_uses_is_live_in_the_work_rc36` (`v2/tests/checker_slice3.rs`, section 5) |
| RC37 | Closed on 1 December 2026 (found the same day). The checker refused by [L3] four programs of seeds 1 to 10,000 that the generator writes as valid and that are not stuck (slice 3: 3879, 7458, 9156; slice 4: 7326). In each, `↑ ℓ` or `recover ↑ ℓ` in a loop within the body of `ℓ` ends the scope of a borrow that the inner loop mentions, and [L2a] kept it live. A restart keeps alive only the names that outlive it now, and [L2a] says so: `a_restart_of_a_loop_ends_the_borrows_bound_in_its_body_rc37` (`v2/tests/checker_slice3.rs`, with the two reductions). A fifth refusal, seed 4088, was RG13 (section 4) |
| RC26 | Closed 1 December 2026 by the author's choice: [J1] and [J3] of the [fact logic](facts.md) say what the checker does. That a variant value has one of its constructors comes from a decision ([I11]), and `t = S {t.x₁, …, t.xₙ}` is an instance for two values whose fields are terms (facts.md section 14, entry 17). The three statements stay refused, and the table `LEFT_OUT` of `v2/tests/checker_slice2.rs` holds them |
| RO5 | Closed 24 November 2026 for tasks: the erased semantics stopped a task that is ready by the formulas of the statement it stood before, which count that statement's arguments as moved, and so missed the release of a lease the statement would give away (the review's probe `r6_repo_suite_other_schedule.core`); the same where the fault of a member arrives at an owner that is ready. `erased::Layout.before_at` holds the formulas before each statement's arguments move. Runs `runs_stops_keeper` (`v2/tests/slice4/e_stop.core`, the probe's schedule) and `runs_owner_ready` (`e_member_fault.core`) differed before; `slice_four_core_conforms_and_matches_erased`. Closed 23 November 2026 for one task. `the_erased_semantics_follows_ownership_through_nested_bodies` (`v2/tests/slice2.rs`) runs `v2/tests/slice2/erased_nested_ownership.core`: nine controls in which a loop, the work of a boundary or a loop inside the work consumes or assigns a name of the body around it before a fault, 12 runs, each with the trace of the oracle and each compared with the erased semantics; the checker accepts the file. Ten of the 12 runs differed before. The campaigns of `vn2 fuzz --slice 2` hold it on generated programs |
| RG3 | Closed 23 November 2026 for the generator and the differential fuzzing of slice 2 (section 3); the mutations of slice 2 are open. `generated_programs_with_data_run_to_an_end_and_reach_the_data_constructs` (`v2/tests/harness.rs`) requires every construct of the slice in 240 programs, and runs that end in a fault and with `terminate n` |
| RG4 | Closed 23 November 2026. Calls nest eight deep in one expression and no deeper (`MAX_CALLS`, `v2/src/generate/valid.rs`). `a_generated_expression_ends_where_calls_nest` (`v2/tests/harness.rs`) writes the program of the seed, which without the bound overflows the stack. Of the first 600 programs of slice 1, 599 are what they were; seed 511, whose expressions had nested deeper while they were written, gives another program |
| RG5 | Closed 23 November 2026. An operand is written over the names as the operands before it left them (`Generator::arguments`, the initial values of `make_loop`, the arguments of `↑`). `generated_programs_with_data_run_to_an_end_and_reach_the_data_constructs` (`v2/tests/harness.rs`), whose 160 seeds have no stuck run, holds it with the campaigns of section 3 |
| RG6 | Closed 23 November 2026. The resources of an entry are numbered from 1,000,000 (`ENTRY_RESOURCES`, `v2/src/generate.rs`). The same test holds it: among its 240 programs are controls that take a resource and call an operation that opens one |
| RG7 | Closed 24 November 2026. A value of an outcome type that an entry or a host gives is one that its operation gives ([E-Host] and section 8 of the core), and the generator writes parameters and payload fields of outcome types. Tests: `a_drawn_value_of_an_outcome_type_is_one_that_its_operation_gives_i12` in `v2/tests/harness.rs`; `vn2 fuzz --slice 2`, also with `--native` |
| RG8 | Closed 24 November 2026. `generated_programs_with_borrows_run_to_an_end_and_reach_the_borrow_constructs` (`v2/tests/harness.rs`) runs seed 204 among its 300 programs, and fails without the fix |
| RG9 | Closed 30 November 2026. The body of a loop and the work of a boundary start with what a borrow that holds on some of their histories only lends still lent (`Generator::body_env`). `a_loop_body_respects_a_borrow_bound_on_some_histories_rg9` (`v2/tests/harness.rs`) has the shape: a run is stuck and the checker refuses it by [L3]; it fails with the checker allowing a read beside an exclusive loan. Until RG10 changed it, seed 1236 of slice 4 was refused by [L3] without the fix; since then no program of seeds 1 to 3,000 of slice 3 or 1 to 2,000 of slice 4 is |
| RG10 | Closed 30 November 2026. Defined controls give borrows of places behind their borrowed parameters (`&τ ∈ p`, [L4]) in slices 3 and 4, and a payload name of `await next` holds the loans of the set ([TK3]) (`Generator::lend_from_control`, `Generator::derived_borrow`). `generated_programs_with_borrows_run_to_an_end_and_reach_the_borrow_constructs` and `generated_programs_with_tasks_run_to_an_end_and_reach_the_task_constructs` (`v2/tests/harness.rs`) ask for the six constructs, and fail without them |
| RG11 | Closed 1 December 2026. The generator leaves task sets out of the names it assigns ([W11]); `the_generator_never_assigns_a_task_set_rg11` (`v2/tests/harness.rs`) resolves the programs of seeds 7174, 7252 and 7542 of slice 4, and fails without the change |
| RG12 | Closed 1 December 2026. The generator writes a `run` in the work of a named boundary ([W10]) now and then (`Generator.named`); `generated_programs_with_tasks_run_to_an_end_and_reach_the_task_constructs` asks for `run-in-named-boundary`, and fails without it |
| RG13 | Closed 1 December 2026. While it writes a statement that ends the histories or may fault, the generator leaves out the names that hold a loan on a name that holds an obligation, which the discharge before the statement consumes (`Generator::hide_obligation_holders`); `the_checker_accepts_generated_programs_with_tasks` (`v2/tests/harness.rs`) has seed 4088 of slice 4, refused by [L3] before, and fails without the change |
| RG14 | Closed 1 December 2026. The generator captures an `await` or a `run` now and then (`Generator.captures`, one in sixteen), and looks up the signature of a captured async control (`Generator::captured_signature`); `generated_programs_with_tasks_run_to_an_end_and_reach_the_task_constructs` (`v2/tests/harness.rs`) asks for `capture-await` and `capture-run`, and fails without the captures |
| RG15 | Closed 2 December 2026. The generator writes the bulk operations `split_off`, `append` and `pop_first` in place of `pop`, `push` and an operation on a map one time in two (`Generator.bulk`); `generate::DATA_CONSTRUCTS` lists them, and the harness tests of slices 2 to 4 ask for every construct (section 4) |
| RG16 | Closed 4 December 2026. The differential harness draws the contents of a box and bounds recursive draws through variants and outcomes. Two regressions in `v2/tests/boxed_host.rs` (section 4). |
| RG17 | Closed on 9 December 2026. No generated run made a map of more than four entries; one map in three that a host or an entry draws now has 3 to 24 entries more, from a source of its own, and the harness gives one past a leaf as a tree where its count is odd. Generated runs seldom changed a tree; one program of slice 5 in two now changes a copy of a map (`generate/valid/changes.rs`), and the harness checks the shape of each tree it releases. In seeds 1 to 600, 28 changed programs have runs given a map past a leaf: inserts into a tree in 7, removals and rebalances in 4, `pop_first` in 2; a count not kept gives 12 findings and a share that does nothing 2. A finger kept after a remove gives none and is held by `checked_map_tree.core` alone (section 4) |
| RG18 | Closed 11 December 2026. A [J6] limit is a replayable finding with its original mutation and available oracle witness. The normal harness regression and the one-seed CLI comparison distinguish it from a semantic rejection and a timeout (section 4). |
| RG19 | Closed 11 December 2026. A checker panic, [M1] or [V1] is reported as an internal failure. An injected CLI audit retains its source, its diagnostic and the later accepted sample (section 4). |
| RG20 | Closed 15 December 2026. `host::ValueDraw::value` had no arm for a cell and gave every type without one the integer 0: a run of a control with a cell of a vector among its parameters was no execution (36 findings in each of the ten programs with cells among seeds 1 to 40 of slice 5), and a cell of a number always held 0. A cell is drawn as a value of what it holds, and the match names the types of its last arm. `a_run_is_given_cells_that_hold_values_of_their_types_rg20` (`v2/tests/generated_cells.rs`), which an arm that gives 0 fails (section 4) |
| RG21 | Closed 15 December 2026, in three steps: the two interpreters and the directives (`Run.left`, `leaves (v̄)`, core sections 6.11 and 8, oracle section 16.224; `v2/tests/left_behind.rs`), compiled runs (the `LEFT` line of the native harness, `NativeRunSpec::leaves`, oracle section 16.225; `v2/tests/left_behind_native.rs`), and the audits, which count a run of a mutant as differing where it leaves another list than the program's run (oracle section 16.226; the module test of `audit.rs`, and `the_audit_says_what_the_runs_of_its_mutants_leave` and `the_command_prints_what_the_runs_of_its_mutants_leave` in `v2/tests/audit.rs`). As found: a run is compared by its end and its events, so what a control leaves behind a borrowed argument of the entry is seen by no run: two controls that differ only in a write through `&~τ` are the same to `vn2 test`, to the campaigns and to the audit, which drew a mutant without the push of `append_shared` that differed on none of 3,072 runs. The four controls that a program with cells declares give back what they wrote. The draws of the 300 explained mutants of slices 3 to 5, run again, are the same mutant by mutant, and no run of them differs from its program's in what it leaves alone. Not looked at: whether what a generated run leaves is what its program should leave (section 4) |
| RG22 | Closed 16 December 2026. A campaign made the mutants of the generated tree, and resolved, ran and checked the tree that its text reads back to; a first draft of the generator wrote `await next(u)` in a form that prints as the reader's and does not resolve, and every mutant of such a program was counted as refused with no finding (all 334 of seed 3 of slice 5). The campaign asks that the generated tree have the shape of its reading, lines aside (`fuzz::shape`); a tree that has another is a finding of the kind `reader`. `a_generated_tree_that_is_not_the_tree_its_text_reads_back_to_is_a_finding_rg22` (`v2/src/fuzz.rs`; section 4) |
| RG23 | Closed 26 December 2026. The host of the generated programs never faulted, so no campaign had a run in which an operation of the host faults. Now one call in four of an operation that may fault does, in every campaign (section 4; oracle, section 16.676; the two tests named `…_rg23` in `v2/tests/harness.rs`) |
| RB1 | Closed 23 November 2026. `checked_core_programs_of_slice_two_run_natively_as_the_oracle_does` (`v2/tests/backend_slice2.rs`) compiles the files of `v2/tests/slice2/` that the checker accepts whole, `erased_nested_ownership.core` and `checked_faults_and_boundaries.core`, and compares the 36 runs of their directives with the oracle at `-O0` and `-O2`, end and trace; 19 of them differed before. `vn2 fuzz --slice 2 --native` gave no difference on 300 programs |
| RB2 | Closed 23 November 2026 (with RO4). The controls `retries` and `collects` of `checked_faults_and_boundaries.core`, in the same test |
| RB3 | Closed 23 November 2026. The controls `passes_on`, `keeps_message`, `faults_again`, `retries_with_text` and `supervises` of the same file, whose messages own memory, in the same test |
| RB4 | Closed 22 December 2026. A value narrower than 32 bits is given to a C host widened by its sign. `a_c_host_is_given_narrow_values_widened_and_payloads_where_they_are_taken_rb4_rb5` (`v2/tests/c_narrow_values.rs`) runs a C host at `-O0` and `-O2`; with the attributes taken out of the module the host fails at `-O2` |
| RB5 | Closed 22 December 2026. The place of a `bool` payload is written where its alternative is taken and nowhere else. The same test; with the branch taken out the C caller fails at both levels |
| RB6 | Closed 3 December 2026 for one machine: the eight kernels under `experiments/` are measured, and on an Apple M2 each is within 1.2 times the same algorithm in Rust (section 7). What the same kernels take on Linux is RB38. Measured again on the M2 on 22 December, after `take` changed: 176 of 177 cases are within it, and the other, which was RB39, is since 24 December. |
| RB7 | Found and closed 22 December 2026, for strings (oracle section 16.643, `a_string_that_the_harness_gives_is_released_once_rb7`). Since RB11 the harness counts the allocations of every compiled run, but the strings that it gave to an entry control, and those that hosts answered with, stood in constant storage, so that one destroyed twice or never was not seen. Each has storage of its own now, as a vector has. |
| RB10 | Closed 23 November 2026. `vn2 fuzz --slice 2 --native`: the programs of seeds 6, 11, 61, 116, 141, 201 and 259 did not compile |
| RB11 | Closed 23 November 2026. What a boundary has in its care ends with the scope of its work, and the native harness counts allocations, so a leak is a difference from the oracle in every compiled run. Tests: `checked_core_programs_of_slice_two_run_natively_as_the_oracle_does` (run 10 of `cares` had one allocation live without the repair) and `a_run_of_compiled_code_that_leaves_an_allocation_live_is_seen` in `v2/tests/backend_slice2.rs`; `vn2 fuzz --native` |
| RB12 | Closed 23 November 2026. After a boundary or a loop that did not run, a name of the bodies around it is as it was before. Tests: `v2/tests/slice2/checked_skipped_bodies.core` in the oracle, the erased semantics (2 of 10 runs differed) and compiled code (`checked_core_programs_of_slice_two_run_natively_as_the_oracle_does`, 5 of 10); seed 107 of `vn2 fuzz --slice 2 --native` |
| RB13 | Closed 24 November 2026. An argument `&bool` of an extern control is passed as the place itself, not as a copy in a temporary. `flips` and `flips_through_a_slot` of `v2/tests/slice3/checked_host_places.core`, in `hosts_that_lend_from_and_write_behind_arguments_run_natively_ro6_ro11`: both differ with the temporary |
| RB14 | Closed on 2 December 2026. A module from `vn2 emit-llvm` whose program had only borrowed payloads declared no `%vn2.vec`, and clang refused it; the aggregates are declared wherever the module names one, held by `a_module_whose_only_payload_is_a_borrow_declares_its_types_rb14` (section 7) |
| RB15 | Closed on 2 December 2026. `take` moved the remaining elements of its operand to the front of the buffer, so consuming a vector by `take` was quadratic (78 times Rust's time for 4,096 values in `experiments/partition`). Its tail is the rest of the same buffer now, marked by the top bit of the capacity, and the C interface says how a host frees one; held by `v2/tests/slice2/checked_take.core` (compiled) and `a_host_frees_the_tails_that_compiled_code_gives_it_by_their_storage_rb15` (section 7) |
| RB9 | Closed 3 December 2026. The backend of slice 4 compiles every construct that the checker accepts: defined roots and awaits, task sets in roots, members and awaited controls, host waits and runs, cancellation, the stop of members and of the sets they own, member faults delivered in root and member tasks, host faults in members, and capacities in the harness ([E-Exhaust]). `checked_core_programs_of_slice_four_run_natively_as_the_oracle_does` (`v2/tests/backend_slice4.rs`) runs every core file of `v2/tests/slice4` that the checker accepts whole (61 files, 382 runs since RB17) in compiled code to the oracle's end and trace, and the other tests of that file compare each at both widths and at `-O0` and `-O2` with its allocations (section 7) |
| RB16 | Closed on 2 December 2026. A field or parameter named by a word of C, a name that begins with `_` or a name in capitals is renamed in the C header by `codegen::c_name`, and `codegen::check_c_names` (asked by `vn2 emit-c`) refuses names that still meet, tag constants among them; test `a_field_or_parameter_that_is_no_name_of_c_is_renamed_and_two_alike_are_refused_rb16` (section 7) |
| RB17 | Closed 3 December 2026. Every request of compiled code asks whether it was given storage, and a refusal ends the execution `exhausted` (a trap in a program, the next run in the harness, which can refuse any request of a run); tests `a_refusal_of_storage_ends_a_run_exhausted_in_compiled_code_rb17` and `a_program_that_is_refused_storage_traps_rb17`. A capacity grows to `isize.max` at most, whose bit marks a tail, and the execution ends `exhausted` past it or where a size in bytes would wrap; test `a_capacity_never_passes_isize_max_rb17` (section 7) |
| RB18 | Found and closed 3 December 2026. The checks of RB17, inlined into each `push`, made the loops that push 13% to 41% slower (`sequence_storage`); a `push` grows through `@vn2_vec_grown`, by value, cold and out of line, and the vector stays in registers; test `a_loop_that_pushes_keeps_its_vector_in_registers_and_grows_out_of_line_rb6` (section 7). 3.5 to 5% by `take` against the vn2 of `246be26` is left, not explained |
| RB19 | Found and closed 3 December 2026. A field read of a struct that no name holds left the rest of it live; the temporary is destroyed once the field is read ([E-Temp]), and a box that no name holds gives its storage back. Test: `temporaries` of `v2/tests/slice2/checked_box.core` in compiled code (section 7) |
| RB20 | Closed 4 December 2026. Signed remainder by minus one gives zero, including at the signed minimum. `signed_remainder_handles_the_smallest_dividend_rb20` (`v2/tests/backend.rs`) tests all four signed widths, and the 228 native runs of seed 125 agree with the oracle after the repair. |
| RB23 | Closed on 10 December 2026: compiled code passes a shared borrow of a vector as its data and its length, and a C host a `struct vn2_slice` at its address. `compiled_code_runs_a_slice_as_its_data_and_length_rb23`, `a_c_host_gives_and_takes_slices_as_their_data_and_length_rb23` (`v2/tests/slices.rs`) |
| RB24 | Closed 11 December 2026. The native swap evaluates both indices before an explicit exclusive receiver. The allocator in `collection_swap_native.rs` observes all three operand requests on success and a miss (section 7). |
| RB25 | Closed 11 December 2026. The 25-scalar matrix in `v2/tests/string_trim.rs` holds the settings-key boundary at both target widths and optimization levels (section 7). |
| RB26 | Closed 11 December 2026. `impossible_successors.rs` and `native_exit_histories.rs` hold the public C witness, 24 branch layouts and the reachable negative (section 7). |
| RB27 | Closed 11 December 2026. `host_stop_committed.rs` checks both cancellation classes at both word widths and optimization levels, including the owned fault message (section 7). |
| RB28 | Closed 11 December 2026 (found the same day). With a 32-bit language word on a 64-bit target, the projection of a vector element widened its index as a signed number, and a position past 2,147,483,647 gave an address below the vector. `borrow_read_and_lend_a_vector_element_by_its_unsigned_position` (`v2/tests/backend_unsigned_indices.rs`) holds the returned address, the selected byte, the function operand and the checked case out of bounds against a C owner at both widths and two levels (section 7, oracle section 16.163). |
| RB29 | Found and closed 11 December 2026. At a 32-bit language word, the native trim and interpolation used a signed pointer index for unsigned positions. `trim_and_assemble_text_across_the_upper_half_of_usize32` (`v2/tests/backend_large_text.rs`) checks the source and output addresses at two widths and two levels (section 7, oracle section 16.167). |
| RB30 | Closed 13 December 2026. A native recursion deeper than the OS stack ended on `SIGSEGV`; a call within a cycle of the call graph now checks the stack and ends on `@vn2_exhaust` (status 133 on arm64 macOS), at no measurable cost at `-O2` (section 7, oracle section 16.198). Tests: `v2/tests/native_stack.rs`. |
| RB31 | Closed 13 December 2026. A select whose condition was the value of a decision lost its `!unpredictable` mark in LLVM's InstCombine; compiled code now reads such a condition through the decision's tag, and the generic ordered search matches Rust's `partition_point` on x86-64 (section 7, oracle sections 16.205 to 16.207). Test: `selects_run_in_compiled_code_as_in_the_oracle_e_select`. |
| RB32 | Found and closed 14 December 2026. The C header defined a struct before a variant or an outcome that it holds by value, and C refused it; they are defined first now (section 7, oracle section 16.210). Test: `a_struct_that_holds_a_variant_or_an_outcome_has_a_header_that_c_accepts_rb32` (`v2/tests/c_header_order.rs`). |
| RB33 | Found and closed 15 December 2026. The native harness freed nothing of what stands behind the borrows of a view among the arguments of an entry, so a run given a view of a vector that is not empty, or one that pushes through a borrow of its view, ended with an allocation live, which the driver reads as `undefined` ([R4]); no run of the suite or of a campaign was given such a view. `main` records the slots and frees them. Test `the_places_of_a_view_argument_are_said_and_freed` in `v2/tests/left_behind_native.rs` (oracle section 16.225). |
| RB34 | Found and closed 16 December 2026. Compiled code destroyed a value that no name holds twice, or read it after it was freed, where a reader took a component out of it through two components or more (`[named {s, 4}][0].n`), or read a component that is no `copy` where it stands by `len`, `clone` or `=`; older than the promise, whose clause file showed it. A read operand is a place or a component of a temporary with the temporary that owns it, which is destroyed once ([E-Temp]). Test `v2/tests/slice2/checked_temporary_paths.core`, run by `checked_core_programs_of_slice_two_run_natively_as_the_oracle_does` and counted by `a_run_of_compiled_code_that_leaves_an_allocation_live_is_seen` in `v2/tests/backend_slice2.rs` (oracle section 16.230). |
| RB35 | Found and closed 16 December 2026. Compiled code wrote the type of a member's frame just before the member's code, in the order of declaration, and the frame of a member that spawns a leaf member once holds that member's frame inline: where the owner was declared first, clang refused the module (an unsized type). Found by compiled runs of the programs with promises (nine of the first 900 of slice 5, all of their runs findings); older than the promise. Each member is emitted after the members of its own sets (`tasks::children_first`). `a_member_that_spawns_a_member_declared_after_it_compiles_rb35` (`v2/tests/backend_slice4.rs`; oracle section 16.232) |
| RB36 | Found and closed 22 December 2026. The merge of the stable sort told LLVM only of a comparator of a `copy struct` that nothing changes it, and read any other again for every element (section 7): the gap of the sort on the EPYC 9V74. `a_merge_reads_its_rule_once_rb36` (`v2/tests/library_stable_sort.rs`); timed on six machines, none of 1,296 ratios over 1.2 where 7 were. |
| RB37 | Found and closed 22 December 2026. The time of a small loop depends on the place that the linker gives it, and compiled code asked for none (section 7): the sort was over 1.2 times Rust in 30 of 216 ratios on a Xeon 8573C by its place alone. `every_loop_of_a_module_asks_for_its_alignment_rb37` and `the_machine_code_of_a_small_loop_starts_at_a_multiple_of_32_rb37` (`v2/tests/loop_alignment_native.rs`). Since the same day for x86-64 alone: `a_module_asks_for_the_place_of_its_loops_on_x86_64_alone_rb37`. |
| RB39 | Closed 24 December 2026. Found 22 December. On an Apple M2 the scan of a large map had two speeds, 1.5 and 13 to 15 ns an entry, and the exit's case met the slow one in two of three measurements, at 6.2 and 6.0 times Rust's time. One load of the map's root crossed the end of a page for every entry where the root stood 16 bytes before it. The two words that it reads come first in a node now (section 7, oracle section 16.661, `experiments/phase_four`). Measured again on the M2, that case takes 0.605 of Rust's time, and all 36 cases of the maps are within 1.003. |
| RB38 | Closed 23 December 2026, found the day before. The exit of phase 4 was measured on one Apple M2 only. On Linux several kernels took up to 1.41 times the same algorithm in Rust. Three causes were in the measurement, one in the branches of `take` and one in the code of a walk whose end is a result. The last was in the comparison of two texts: a lookup in a map of 512 of them took 1.20 to 1.21 on an EPYC 9V45, and 1.00 to 1.04 since (`the_order_of_two_texts_is_found_on_one_path_rb38`). Each case that was over 1.2 anywhere is within it as the mean of four places of its code (section 7, `experiments/phase_four`). |
| RB22 | Found and closed 9 December 2026. Expansion took a decision on a callable parameter for a call of the control of its name, and could put in place a callee that decides on that control, where the parameter takes the decision. `expansion_puts_in_place_no_control_that_a_callable_parameter_hides_w14` (`v2/tests/closures.rs`); three mutants each fail it |
| RB21 | Found and closed 5 December 2026. `fresh_names_follow_declaration_order_rb21` and the signature-width matrix compare exact expansions. |
| RB8 | Closed 2 December 2026. The names that an expansion makes meet no name of the program, a decision on a recursive control is kept and the program is not unrolled in every round, each kept decision is named with its reason (a control that reaches itself, an exit inside a boundary, `run` into an `async` control), and an operand that moves an `&~` parameter of the callee is a reborrow in the body put in place (section 7). `v2/tests/expansion.rs` |
| RS2 | Closed 23 November 2026. The renaming of [U9] reaches the name of a capture, the names of an unpacking, the root and the indexes of an assigned place, the parameters of an inner loop, the set of `await next`, and what a boundary captures. `u9_renames_inner_binders_and_the_places_that_use_them` (`v2/tests/surface.rs`) runs the three files of `v2/tests/loop_names/` in both semantics and refuses a free name that is spelled like a renamed one |
| RS4 | Closed 23 November 2026. The formatter prints from a tree that holds no comment at the end of a line, so it now notes the source line of each thing it prints and puts the comments of the source back between those lines (`FormatLines` in `surface.rs`); a comment between the two bodies of a named boundary in the plain form goes to the end of the first, since [Y12] makes the bodies touch. `g10_keeps_comments_in_order_through_layout_changes` (the 24 comments of `v2/tests/format/comments.rails` and the 9 of `plain_comments.rails`, which changes from braces to rails), `g10_keeps_comments_on_folded_lines_and_delimiters`, `g10_keeps_plain_boundary_comments_next_to_the_work_body`, and `g10_keeps_a_comment_in_every_position`, which puts a comment after every line and before every line of every Rails file of the suite, one at a time, and requires that the text is refused or every comment is kept in order by a formatter that is the identity on its output |
| RS7, RS8 | Closed 23 November 2026. `forward` takes any call that a decision takes (a control, the method form, a built-in), and the entries of a contract that is one outcome name are those of the declaration ([G2]), for `forward` and for `■ ▾x`. `u14_forwards_named_contracts_and_builtin_calls` (`v2/tests/surface.rs`) runs both; a payload of another type is refused by [U14] and a built-in with the wrong number of operands by [C1] |
| RS9 | Closed 23 November 2026. The layout stage finds `;`, braces, `:`, arrows and comment marks outside text literals only (one scan, `unquoted`), and recognizes a decision by its words and not by a prefix of the line. `layout_reads_decision_tokens_and_leaves_string_contents_alone` (`v2/tests/surface.rs`) holds it; a decision whose last arm is missing is still refused by [Y7] |
| RS11 | Closed 23 November 2026. A name that elaboration makes equals no identifier of the source ([U9] says a hidden name equals no name of the program), so a parameter may be called `_v0` and a read of an unbound `_v0` stays unbound. `■ auto` gives `u32` to a payload only when every exit gives an integer literal for it, as [G3] says, and refuses a payload that nothing types, or a literal that does not fit, by [G3]. `hidden_payload_names_are_inaccessible_and_auto_needs_type_evidence` (`v2/tests/surface.rs`) |
| RS5 | Closed 1 December 2026. The reader keeps `pub` on a function (`TopDecl::Function` holds it, since the core form of a function has no visibility), [U22] reads it, and the formatter prints it. `app.rails` of `v2/tests/modules/` calls `numbers.double`, a `pub function` of another file, and the test `the_files_of_a_program_import_each_other_u21_to_u23` (`v2/tests/modules.rs`) runs it |
| RS6 | Closed 1 December 2026. A defined control with the name of a built-in operation gets another name in the core program ([U21] of the surface), so the method form reaches the built-in and the plain call the control, as [U12] says: `settings.txt` declares `get` and calls `values.get(key)`, and reads, checks and runs (`v2/tests/corpus.rs`); `builtin_names.rails` runs both forms in one file, and fails without the renaming. A host declaration with the name of a built-in takes its place, as in a core program (the suite declares `extern control emit`), and [U23] says so; the reproduction above with `extern control pop()` is refused by design |
| RS1 | Closed 24 December 2026: a type parameter and an associated type take a bound on their kind ([U29] of the surface, oracle sections 16.664 and 16.665), held by `v2/tests/kind_bounds.rs` and `v2/tests/generated_generics.rs`. What was done before: modules have rules ([U21] to [U23] of the surface: imports, qualified names, `pub`, the host's declarations), and 7 of the 17 files read: the six files of the settings application with the two stand-ins for its library modules, which replace `host.txt` (corpus, section 9), and the retry client. The checker accepts the application whole (535 certificates) and the oracle runs nine runs of its entries (`the_settings_application_reads_checks_and_runs_rs1`, `v2/tests/corpus.rs`). Found on the way: the effects of a spawned member did not count toward the private control that spawns it, so `server.serve` was refused by [F3]. Generic declarations read since the same day ([U24] of the surface): the reader takes type parameters and type arguments, and `v2/src/surface/generics.rs` makes the closed instance that each use names where `resolve` asks for it (oracle.md 16.11). 10 of the 17 files read now: `membership.txt`, `sequence_batches.txt` and `traversal.txt` hold generic controls (and a generic view struct and function) alone, and their instances at two element types run in `v2/tests/generics/` (11 runs of `corpus_traversal.rails` and `corpus_batches.rails`), which the checker accepts (`generic_declarations_run_as_their_instances_u24`, `v2/tests/generics.rs`, with 6 more runs and 10 refusals). Since the same day each generic declaration is also checked once, against its bounds, as its instance at abstract types of the kind `must`, whether or not anything uses it (oracle.md 16.13; `each_generic_declaration_is_checked_once_as_its_abstract_instance_t1a`, four refusals); every generic declaration of the corpus is accepted so. `vn2 print` and `vn2 expand` take a program with generic declarations since the same day: they write the core program, in which each use names its instance, and the core reader reads the names of instances back (oracle.md 16.14; `a_generic_program_prints_as_core_text_that_reads_back_and_runs_u24`, `v2/tests/generics.rs`: every generic file that runs, printed and expanded, runs as the file does). Traits read since the same day ([U25] of the surface, oracle.md 16.12): an implementation's controls are controls of the program, `t⟨τ⟩.m`, and an instance calls the one that its type argument selects. 15 of the 17 files read now: `search.txt`, `reduction.txt`, `partition.txt`, `ordering.txt` and `ordered_search.txt` with implementations of their traits in `v2/tests/generics/` (18 runs of the four `corpus_*.rails` files that implement them), which the checker accepts. `ordering.txt` bound a name `run`, which is a word of the surface ([G7b]); it is `segment` now (corpus, section 9). Since the same day an implementation that is visible outside its file, where its trait and its type are, gives associated types that name only `pub` declarations of the file, as in v1 ([U25]): `tests/generics/reject_u25_private_item.rails` is refused (an item `[secret]`), and `private_items.rails` (2 runs, checked) has an implementation of a trait that is not `pub`, one for a type that is not `pub`, and one in a file that no file imports, each giving a type that is not `pub`; four mutants each fail `generic_declarations_run_as_their_instances_u24`. Found the same day and closed: a control of an implementation could have a precondition, which the trait's control has not; the generic declaration that called it was accepted, and each of its instances was refused by the checker ([P3]). Conformance refuses it now ([U25]): `tests/generics/reject_u25_precondition.rails`, which a mutant without the check lets through to the checker. Since the same day a control of a trait may write a precondition and conditions, and each implementation writes the same ones, its names for the parameters and the payload fields aside (the author chose equality on 1 December 2026; [U25]); a generic declaration is checked once against the trait's, through host signatures that carry them: `conditions.rails` (5 runs, checked: two implementations, one with other names, and a generic control that proves the precondition and builds on the condition), `reject_p3_trait_precondition.rails` (a generic declaration that nothing uses and that does not prove the precondition, refused in its abstract instance), and five refusals of conformance (`reject_u25_{other,no}_precondition`, `reject_u25_{no,extra,other}_condition`; the old `reject_g11_condition.rails` is the second of these); eight mutants each fail `generic_declarations_run_as_their_instances_u24` (each comparison skipped, the names not replaced, the host signatures without the precondition or the conditions). A bound on an associated type was owed until 24 December. Compiled code of a program with generic declarations or traits was owed too, since `codegen.rs` wrote the names of instances (`f⟨u8, string⟩`, `t⟨τ⟩.m`) into symbols as they are, which is not valid IR (found on 1 December); closed on 2 December 2026: a name enters a symbol as an identifier of C (`codegen::symbol_name`, oracle.md 16.19), a program in which two names would have one symbol name is refused, and the directives read the names of instances, so the instances of the eight library files compile and run as in the oracle (`the_library_runs_natively_as_the_oracle_does_phase_4`, `the_c_interface_of_the_library_names_each_instance_as_a_c_identifier`, `v2/tests/corpus.rs`; `a_name_enters_a_symbol_as_an_identifier_of_c_and_two_alike_are_refused`, `v2/tests/backend.rs`). The other two files wait for `box`, each pinned with the clause that stops it (`the_files_of_the_corpus_that_read_and_those_that_do_not_yet_rs1`). Since 2 December 2026 the retry client runs in the oracle too, 12 runs with tasks (`the_retry_client_reads_checks_and_runs_rs1`), and it and the settings application run in compiled code as in the oracle (section 3) Since 3 December 2026 the parser reads too (`box⟨τ⟩`, oracle section 16.30), and the checker accepts it whole (265 certificates); the interpreter reads since the same day, when the crate gave the checked arithmetic of the prelude (oracle section 16.32), and the checker accepts it whole (375 certificates): all 17 files read (`the_files_of_the_corpus_read_rs1`). The two run since the same day, 23 and 21 runs in the oracle and the erased semantics, and in compiled code at both widths and both levels (`the_parser_and_the_interpreter_read_check_and_run_rs1`, `the_parser_and_the_interpreter_run_natively_as_the_oracle_does_phase_4`; section 3). |
| RS12 | Closed 3 December 2026; in part since 1 December 2026. [Y1] takes `)` in the first column to close a parameter list, as the corpus and the reference programs write it. A payload field may have the name of a parameter where the condition of its alternative does not mention it ([W7] of the core says so now); `resolve` refused it. `host.txt` is replaced by Rails. `ordering.txt` binds `segment` where it bound `run` (corpus, section 9), which the reader refuses as a name. `next`, `view` and `release` are names where no word of the grammar can stand, as the author chose on 1 December 2026 (section 4 of the [surface](surface.md)); the reader took them so, and refuses an `async control` named `next` now ([G7b]); `contextual_words_are_names_and_next_names_no_async_control_g7b` (`v2/tests/surface.rs`) uses each such word as a field, a parameter, a payload field, a local and a control. Since 2 December 2026 `prelude.txt` says that it is a listing of the signatures of controls, at types that it leaves open, and `each_contract_of_the_prelude_is_proved_by_the_checker_and_holds_in_the_oracle_rs12` (`v2/tests/corpus.rs`) reads each of its 13 entries as the signature of a control that passes the operation on, at `u8`, `u16` and `u32` for `t`, `k` and `v`. The checker accepts that program, so it proves each condition of the prelude from what it knows of the operation; 19 runs through it take each alternative of each operation in the oracle, which holds the condition at each exit (26 with the bulk operations, 34 since checked arithmetic is built in: two runs of each of its four entries). Found with it: the checker gave `get`, `remove` and `entry_at` conditions that the prelude did not state (a map that `get` finds a key in has an entry; `removed` leaves a map one shorter and `missing` as long; `entry_at` gives `next = position + 1` below the length, and `finished` at or past it), while section 6.6 of the core gives each built-in operation the contract of the prelude. They are true of the operations, and the prelude states them now (corpus, section 9). Read and not tested: the checker knows nothing else of the operations (`apply_builtin_facts` and `shape_facts` in `check.rs`), beyond what [B5] says of a collection that an alternative leaves as it was. Nine mutants each fail the test (four wrong conditions in the prelude, three facts taken from the checker, `entry_at` of the oracle and `checked_add` of the host). Checked arithmetic, which the prelude lists with the built-in operations and `interpreter.txt` calls without declaring it, while section 6.6 of the core did not list it and the programs of the crate declare it as `extern control`: the author chose on 2 December 2026 that it is built in, and section 6.6 of the core lists it now. Since 3 December 2026 the crate provides it as built-in operations: the readers, `resolve`, the oracle, the erased semantics, the checker and compiled code (oracle section 16.32), and `interpreter.txt` reads; a program that declares one as an `extern control` still has that declaration take the built-in operation's place ([U23] of the surface) |
| RS13 | Closed 1 December 2026 by the author's choice: the grammar lists `outcome < QName >` ([surface](surface.md), section 14), and a decision on a name of that type takes the alternatives of the control it names. `v2/tests/slice2_surface/outcome_types.rails` (4 runs: a struct and a variant that hold a captured outcome, a parameter that names a later control; the checker accepts it) and `a_captured_outcome_has_the_type_outcome_of_its_control_rs13` (`v2/tests/surface.rs`, refusals by [T6] and [C1]) |
| RS18 | Found and closed 9 December 2026. A bind `x := ω(ā)` in a file that another imports decided the entry file's control of the name `ω` where there was one, and a bind of `a.ω` was refused by [U22]: the reader of modules renamed the name of a call in an expression only as a function's. `a_bind_of_an_operation_decides_the_control_of_its_own_file_rs18` (`v2/tests/modules.rs`) and `callable_parameters_in_rails_read_check_and_run_as_the_core_u27` (`v2/tests/closures.rs`); a mutant without the fix fails both |
| RS19 | Found and closed 9 December 2026, in two steps (marks at a call and in an instance, the hidden name of a literal: `tests/generics/resources.rails` and two `reject_u11_*` files; the types of the binders of a generic callee: `tests/generics/binders.rails`; both in `generic_declarations_run_as_their_instances_u24`, and mutants of each step fail it). The elaborator read a generic callee's parameter and payload types as the template writes them. In an instance at a type that holds an obligation, the template's unmarked move of a value of a parameter type was refused by [U11], and the call that instantiates it was refused when it carried the mark, against [U11]; no such control could be used at a resource. An expression that is not a place, given for a borrowed parameter of a type parameter, was refused (`first_of([5, 6])` for `source: &[item]`). A binder of a value given back at a resource could not be given on with the mark, nor a variant given back decided on |
| RS20 | Found and closed 9 December 2026. An instance did not replace a type parameter inside `box<…>`, nor close `S<τ̄>` inside one, and inference did not look into a box. `generic_declarations_run_as_their_instances_u24` with `tests/generics/boxes.rails` (`v2/tests/generics.rs`); mutants without the box arm of `substitute`, `close_type` or `unify` each fail it |
| RS21 | Found and closed 9 December 2026. A decision on a value of a generic variant type in a control that is not generic was taken for a Boolean decision and refused ([U8]): the instances that written types name were declared only after the bodies were elaborated. `generic_declarations_run_as_their_instances_u24` with `tests/generics/instances_in_bodies.rails` (`v2/tests/generics.rs`); mutants without the early declaration, or that leave its instances out of the program, fail it |
| RS22 | Found and closed 10 December 2026. The method form passed the receiver of a control of a trait as written, so a receiver `&~self` was refused by [U11], though [U12] lends it as the control declares. `the_trait_of_the_prelude_is_implemented_by_views_and_walked_by_generic_code_u24_u25` (`v2/tests/iterators.rs`, section 8) |
| RS23 | Closed 11 December 2026. A named leave may export an iterator item under its own name. Held by `walks_bind_their_named_outputs_and_read_constructed_iterators_u9_u10` (section 8). |
| RS24 | Closed 11 December 2026. `offset` and `prefix` in `walk_expressions.rails` exercise conditionals and slices in a constructor, and `stuck/walks.rails` retains [P5] for a bad bound (section 8). |
| RS25 | Closed 11 December 2026. The concrete associated type reaches an outcome binder used as the input of an owning walk. The string and resource callers and the duplicate-move refusal are held in `generic_associated_payloads.rs` (section 8). |
| RS26 | Found and closed 15 December 2026. A trait whose control has a cell in its signature was refused only where a generic declaration was bound by the trait, and then in the words of [W16] for an extern control and a host, since the abstract instance holds the controls of a bound as signatures. [W16] keeps a cell out of the signature of a control of a capability since (core, section 12), and the reader refuses the trait where it is declared, a payload of an outcome that the control names included. Test `no_trait_is_implemented_for_a_type_that_holds_a_cell_w16` in `v2/tests/cells.rs` (oracle section 16.221). |
| RS27 to RS67 | Closed 22 December 2026: 41 faults in the meaning of names, found by Astra on 20 and 21 December. Each has a test in `v2/tests/modules.rs`, whose names end in the number of the finding (section 8): RS27, RS28, RS29, RS30, RS31, RS32, RS33, RS34, RS35, RS36, RS37, RS38, RS40, RS41, RS43, RS39, RS42, RS44, RS45, RS46, RS47, RS48, RS49, RS50, RS51, RS52, RS53, RS54, RS55, RS56, RS57, RS58, RS59, RS60, RS61, RS62, RS63, RS64, RS65, RS66, RS67. RS59, RS63 and RS64 waited for the author, who answered on 22 December 2026. |
| RS68 | Found and closed 22 December 2026. A trait accepted a control with a callable parameter (section 8). Held by `a_control_of_a_trait_takes_no_callable_rs68`. |
| RS69 | Closed 22 December 2026. Messages showed names that the reader chose: `lib2__pack`, `trim_parameter` (section 8). Held by three tests of `v2/tests/messages.rs`. |
| RS70 | Found and closed 22 December 2026. An error that the resolver found in an imported file was reported with the entry file's name (section 8). Held by `an_error_of_an_imported_file_names_the_file_with_its_line_rs70` and `an_error_in_any_kind_of_declaration_names_its_file_rs70`. |
| RS71 | Found and closed 22 December 2026. A directive could not write some types as its file does (section 8). Held by `a_directive_writes_a_type_as_its_file_does_rs71`. |
| RS72 | Found and closed 22 December 2026. `vn2 check` dropped the warnings of section 8 of the surface (section 8). Held by three tests of `v2/tests/warnings.rs`. |
| RS73 | Found and closed 24 December 2026. Messages about a generic declaration of an import named it without the import (section 8). Held by `a_message_about_a_use_of_a_generic_declaration_names_it_as_its_file_would_rs73` (`v2/tests/messages.rs`). |
| RS74 | Found and closed 25 December 2026. The core text form took `top` and `retains` for words where Rails has them as names, so the printed core of the port did not read (section 8). Held by `every_name_of_rails_reads_back_from_the_printed_core_rs74` (`v2/tests/conformance.rs`). |
| RS17 | Found and closed 5 December 2026. `decl_host_declarations_reject_file_visibility` rejects an explicit file-visibility marker on a host resource and a host control. |
| RS16 | Found and closed 5 December 2026. `y12_the_fault_message_type_is_string_in_each_surface_form` executes the string handler and rejects three other annotations in each of the three surface forms. |
| RS14 | Closed 13 December 2026, when the last open part, the interior effect comma described below, was fixed. The 105-column contingency case is covered by `y12_handler_width_boundaries_in_rails_and_plain_forms`. The 113-column resource is covered by `decl_an_overwide_resource_wraps_its_release_clause`. The 105-column generic struct head is covered by `generic_layout_struct_header`. In `tests/generics/pairs.rails`, replace just the parameter `item` in the `pair` declaration and its fields with 90 copies of `t`. The parameter may begin an indented continuation after `pair<`. Both inputs produce identical core and all four runs agree with erasure, and the parameter now continues after the opening angle. The two 101-column fields of the same struct are covered by `field_layout_struct_fields_at_101_columns`; each type now continues after its colon. A short variant constructor in `tests/generics/choices.rails` is covered by `alternative_layout_variant_field_type`. Put `item` on an indented continuation after `some {value:`. The printer retains that break in the colon form, and both spellings elaborate identically and execute all three scripts. A break one token earlier is covered by `punctuation_layout_alternative_field_colon`. In the same fixture put the field colon on its own continuation, writing `some {value` on the first line and `: item}` on the next. The printer preserves the colon on its continuation. Both versions elaborate identically and execute three oracle and three erased runs each. `head_layout_struct_name` covers the continued struct name. In `tests/generics/pairs.rails`, put `pair<item>` on an indented continuation immediately after `struct`. The formatter keeps the name on its continuation. Both versions elaborate identically and execute all four fixture runs with erased comparisons. Since 6 December 2026 `contract_layout_control_predicate` keeps the marker comment when `true` starts on a continued line. Since 6 December 2026 `qualified_layout_effects` keeps a comment after the dot of `net.` when `read` begins the next line. Since 7 December 2026 `wrap_comment_control_close` holds the trailing comment after `■ ok` when parameter wrapping introduces new lines before a written `faults` clause. An interior effect comma was open until 13 December 2026, when `qualified_layout_interior_effect_comma` closed it. In a control with `■ ok uses net.` followed by a 72-character member name, put a comma and a trailing comment after that member and put `cache.write` on its own indented line. Formatting moved the comment to the result line; it now stays after the comma on the continuation that the width gives `uses` (surface section 3). With `FormatLines::carry_trailing` made a no-op the test fails. The test runs with `■ ok` and `■ auto`, and a misspelt effect is refused ([G8]). The original and formatted versions elaborate identically, reformat stably and execute the same scripted outcome with erased comparisons. Since 1 December 2026 the formatter wraps a declaration head and a function that do not fit in 100 columns, with `)` in the first column as the corpus does ([Y1], section 3 of the [surface](surface.md)). `g10_wraps_declaration_heads_at_100_columns_y1` (`v2/tests/surface.rs`, files `v2/tests/format/long_heads_input.rails` and `long_heads.rails`, 2 runs, accepted by the checker); five breaks each fail it. `tests/slice3_surface/views_and_loops.rails` has its function wrapped (it was 150 columns). Since the same day a control's signature keeps the line breaks its author wrote, and is broken further only where a line does not fit (section 3): 9 of the 15 corpus files that read are kept as they are written (written as 12 on 1 December, a miscount) (`the_formatter_keeps_the_corpus_files_as_they_are_written_g10`), and `g10_keeps_the_line_breaks_of_a_signature_and_wraps_what_does_not_fit_y1` (`v2/tests/format/signatures_input.rails` and `signatures.rails`, 2 runs) has inputs wider than 100 columns that must wrap, and signatures whose `⊢`, `│`, `faults` and `uses` begin a line where they would fit on the line before; ten mutants each fail them (no layout read, the breaks ignored, no field wrap, a wrapped list of parameters joined, several `■` on a line, a conditioned entry beside others, `uses`, `faults`, `⊢` or a `│` kept on the line before). `the_formatter_moves_the_comments_of_a_trait_with_its_items_y11` expected a head that its author wrapped to be joined, which section 3 no longer does; its input is now a signature too wide for its rail, which becomes three lines, with the comments after it in place. `g10_keeps_a_comment_in_every_position` put its comment before a line that continues a signature in the first column, which [Y1] and [Y8] refuse and which shows nothing; it puts it at that line's indentation now, inside the signature, and so found a defect: the formatter took the `│` of a contract's line `    │ cancelled` for a rail and wrote the comment before it as `    │ ┄ …`, which does not read back. `comment_prefix` reads the prefix as [Y2] and [Y8] define it now, and the old one fails the test. Since the same day an outcome declaration keeps the form its author wrote, `trim` and `count` are written in the method form wherever an expression stands, `contingency(` takes no space, and `retains` stays where its author wrote it if it fits there (section 3): `retry_client.txt` is kept as written too, 10 of 15, and `g10_keeps_the_heads_of_outcomes_and_boundaries_and_writes_the_method_forms_u12` (`v2/tests/format/heads_and_forms_input.rails` and `heads_and_forms.rails`, 5 runs, accepted by the checker) has an input with `trim(t)` in each place an expression is printed from, `count(s)` in a test, `contingency (`, outcomes on one line, written to lines and too wide, and `retains` beside and below heads that fit and that do not; eighteen mutants each fail it or another test of the formatter. The formatter put an outcome declaration with a status one alternative to a line however it was written, which no clause asked for and the corpus does not do (`main.txt`, `retry_client.txt`); `g10_formatter_canonical_rails_idempotence_and_semantic_equivalence` expected that of a one-line declaration in the word form, and expects one line now. It printed the conditions of tests, invariants, preconditions and exit conditions, and the body of a function, through the core text, which writes `count(s)`: the formatter's own printer writes them now. `tests/slice2_surface/boundaries_and_faults.rails`, `tests/slice4_surface/tasks_and_cancel.rails` (`contingency(`) and `tests/slice2_surface/records_and_variants.rails` (`raw.trim()`) are in the new canonical form. Since the same day the bodies of a run of labels are aligned only where each label names one alternative, and a list of parameters keeps the breaks its author wrote, a control's and a boundary's (section 3); the arms of three decisions of the corpus are aligned as in about 35 others (corpus, section 9): `partition.txt`, `main.txt` and `settings.txt` are kept as written too, 13 of 15 that read. `g10_aligns_labels_of_one_alternative_and_keeps_the_breaks_of_parameters_y1` (`v2/tests/format/alignment_input.rails` and `alignment.rails`, 3 runs) has labels padded as the old rule did, a label of two alternatives between two of one, parameters whose written breaks would fill into fewer lines, and a written line wider than 100 columns; eight mutants each fail it or another test. Found with it, and fixed: a comment between two lines of wrapped parameters went to the first column before the `)`, where [Y1] and [Y8] end the head, so the output did not read back (since the heads were first wrapped); `comment_prefix` puts it four spaces in. `g10_keeps_a_comment_in_every_position` puts its comment before a `)` in the first column four spaces in now, as before every other line that goes on with a signature (in the first column it was refused, and tried nothing), and fails without the fix. Since the same day the condition of a test that is a chain of `∨` or `∧` breaks before an operator where its author broke it and where a line would pass 100 columns (section 3): the reader keeps the line breaks of a test's continuation lines, which it joined with spaces, and `server.txt` is kept as written, 14 of 15. `g10_breaks_the_condition_of_a_test_at_its_operators_y8` (`v2/tests/format/conditions_input.rails` and `conditions.rails`, 5 runs) has conditions too wide on one line in a control's body, a loop's and an arm's, conditions broken where one line would do, a written line still too wide, an operand in brackets that holds the operator, and a body that no longer fits after the condition; nine mutants each fail it. `tests/slice3_surface/views_and_loops.rails` has a condition of 131 columns broken at `∨`. Since the same day a function's parameters that its author wrapped keep the author's breaks too (`TopDecl::Function` holds them, since the core's function has no layout); `alignment_input.rails` has one, and two mutants each fail the test. Since the same day a statement, a function's expression and a test's condition that do not fit are broken after the opening bracket of their outermost list, the items filling lines four spaces in; a struct's fields fill lines as a head's parameters do, with `}` in the first column; a label whose short form does not fit, alone or aligned, has its statements below it; and the lines of a trait's or an implementation's rail are 98 columns in the body too (they were measured without the rail) (section 3). `g10_wraps_statements_at_their_lists_y8` (`v2/tests/format/statements_input.rails` and `statements.rails`, 7 runs, accepted by the checker) has calls, a decision's head, payloads, struct and vector literals, a test's condition, `↑`, an invariant, a function's expression and a struct too wide, items too wide for their own line, strings that hold commas, brackets and escaped quotes, labels too wide alone and when aligned, and a line of 101 columns in an implementation; seventeen mutants each fail it or another test of the formatter. Found with it, and fixed: a comment after a statement that the formatter wraps went between its lines, where [Y8] has none, and the output did not read back; `FormatLines.continued` marks those lines and the comment goes after them (`g10_keeps_a_comment_in_every_position` fails without it). Since the same day an arm whose statement does not fit after it, with the arrows aligned, has the statement in its block, where it wraps as any other, under the single-line [Y7] rule in effect on 1 December; the arms that do not fit even without the alignment move first, and the arrows of the rest are aligned again (section 3). `g10_puts_the_statement_of_a_wide_arm_in_its_block_y7` (`arms_input.rails` and `arms.rails`, 12 runs, accepted by the checker) has such arms in a control's body, as the last arm, from a horizontal decision, in a loop and in an implementation, where one arm moves only at the width of the rail, an arm that stays aligned once a wider one has moved, and an adapter's arm that stays on its line; seven mutants each fail it (no arm moved, the width without the rail, an adapter's arm moved, the alignment ignored, every arm measured against the widest head, a comment let between a moved statement and its arm, a moved arm left in the column of the arrows). Found with it, and fixed: a comment before the next arm went into the block of the arm moved above it; the lines of a moved statement are marked as continued. At that checkpoint, adapter arms, over-width arm heads and authored list breaks were outstanding. On 4 December an expression without a list and the fields of a wide variant constructor or outcome alternative were wrapped. The tests are `g10_wraps_a_long_expression_before_its_operators_y8`, `a_wide_variant_constructor_uses_signature_continuations_rs14` and `a_wide_outcome_payload_keeps_its_status_and_next_alternative_rs14`. Each checks idempotence, elaboration and a scripted execution. On 4 December the author approved marked-arm continuations under [Y7]. The previous assertion that the 104-column adapter must stay on one line described the earlier rule. `g10_continues_wide_marked_arms_without_opening_a_block_rs14` requires the payload to wrap, keeps the comment before the next arm, compares elaborations, runs both outcomes and rejects an adapter block and a continuation on the wrong rail. A trailing comment on the unwrapped arm originally moved after the opening brace. The same test checks a short comment after the final field, and a longer one on its own line before the next arm. On 4 December, `g10_keeps_argument_breaks_in_rail_statements_rs14` holds the breaks of a binding and a forwarded call, including nested calls and punctuation inside a quoted string. It compares elaborations, runs the script and rejects an interrupted continuation. The published formatter joined all three calls in the fixture. `g10_keeps_argument_breaks_in_a_function_expression_rs14` extends this to a function body, checks idempotence and its core program, runs the enclosing control, and rejects an under-indented function continuation. `g10_keeps_vector_constructor_and_exit_field_breaks_rs14` holds each of the three list layouts in one program, with an oracle-and-erased run, equal elaborations and a wrong-rail rejection. `g10_keeps_list_breaks_in_conditions_decisions_and_marked_arms_rs14` checks the same rule in a test condition, a horizontal decision and a marked adapter, including both oracle runs and an ill-nested rail. `g10_matches_written_lists_across_redundant_parentheses_rs14` distinguishes two occurrences of the same call after grouping parentheses disappear. A call rewritten to a zero-argument method has no corresponding argument. `g10_aligns_only_arrows_on_the_junction_line_rs14` holds the wide-head case. Its neighboring short arm was split to align with a column the wrapped head no longer used. Both outcomes run and a missing final junction is refused. `g10_keeps_argument_breaks_when_plain_statements_become_rails_rs14` compares the same plain and Rails program and runs it. `g10_marked_arms_at_columns_99_100_and_101_rs14` checks both arm positions at three rail depths. All 18 forms compare elaborations and reformat byte-for-byte, with two checked oracle runs each. On 5 December 2026, `g9_shared_lines_keep_only_the_owning_statements_argument_breaks` holds a split call between two calls of the same name on its first and last lines. The previous formatter joined it. The test compares elaborations, executes the printed program and rejects a missing closing parenthesis. Since 2 December 2026 a string literal is written as its author wrote it, escapes included (section 3 of the surface), so `\{` and `\}`, which keep a brace from interpolation, stay where the formatter took them out: `settings/http.txt` is kept as written, and so is every one of the 15 files that read (`the_formatter_keeps_the_corpus_files_as_they_are_written_g10` fails on it without the change). `g10_writes_a_string_literal_as_its_author_wrote_it_rs3` has escaped braces, braces meant for interpolation, an escape that the core text does not write, and a value written in two ways, in both orders, which is written as the core text writes it; three mutants each fail it (the formatter's own printer not used for strings, nothing recorded by the lexer, a value written in two ways kept in the first) |
| RS15 | Closed 4 December 2026. `script_directives_run_the_supplied_entry_text_u21` requires an expectation from a stale entry to fail. `formatting_a_module_uses_the_entry_that_was_elaborated_u21` checks each module is read once, and `formatting_a_supplied_file_checks_its_own_imports_u21` checks a valid and a missing import name in a supplied entry. |
| RS3 | Closed 11 December 2026. `rails_interpolation.rs` checks expression holes, escaped braces, rejection and hygiene. The original retry and settings sources produce their application messages in `corpus.rs`. |
| RS10 | Closed 2 December 2026. Measured on 23 November, a level of blocks cost the reader about 42 KiB of stack in a debug build and a level of an expression about 18 KiB; measured again on 2 December with `vn2` on the 8 MiB of a main thread, a debug build overflowed on an operator chain 256 deep and on 256 nested tests, in the stages after the reader too, and a release build at 4,096. [G13] of the surface (section 4.4) limits a statement to 64 blocks, an expression's tree to 256 levels and its nested brackets and prefix operators to 1,024. The reader counts the brackets and prefix operators as it reads (`Parser.nesting`), holds the depth of a chain of operators, fields or indexes to the limit as the chain grows, so that no deeper tree is built, checks the depth of each expression it finishes (`expr_depth`), refuses a statement within more than four times 64 statements as it reads (`Nest`, before its recursion goes further) and counts the blocks exactly on what it made (`check_block_depth`). The reader and the formatter run on a stack of their own (`surface::on_stack`, 64 MiB), and `vn2` runs each command on one. `g13_limits_the_depth_of_blocks_and_expressions_rs10` (`v2/tests/surface.rs`) reads, formats, runs and checks a program at each limit and refuses one past it and one far past it (an inline chain of 600,000 tests, an operator chain of 1,500,000 terms, a million fields, a million parentheses); nine mutants each fail it: without the depth at the end of an expression, the guard of brackets or the count of blocks the test fails, and without the check of a growing chain, of fields, of a receiver, the guard of an inline chain, or the stack of the reader or of the formatter the test overflows its stack. A program at all the limits at once (63 tests around a call 255 deep) runs, checks, formats and compiles in a debug build of `vn2`, by hand: `bash rs10/lim2.sh` of the session's scratchpad. Not tested: the depth of a label's block and of an arm's, which the code counts as a test's |
| RA1 to RA5 | Found and closed 21 December 2026: the queue's C host and two replies (sections 11.2 and 11.3 name the test of each). |
| RA6 | Closed 22 December 2026. The server dropped a client that sends a job and leaves before its connection is accepted, and the job with it: on macOS over a Unix socket, on both systems where the client reset a TCP connection. Found on macOS by the gate of batch 580 (oracle 16.617). Held by `the_listener_keeps_a_ready_peer_when_a_wait_is_withdrawn` and the clients `endpoints` and `admission` of `beanstalkd_server.rs`. |
| RA7 | Closed 24 December 2026. Found 23 December. The port of beanstalkd took up to 6.8 times the original's time where 100 connections are open, 1.3 to 1.8 times for 500 watched tubes and 1.4 to 1.6 for large jobs, and 2.3 times its memory with 100 connections (section 11.2, `experiments/queue_server`). No load takes more than 1.2 times as long now. The memory is 1.22 times. Large jobs, which stayed at 1.06 to 1.20, take 0.87 to 1.05 since batch 650. |
| RD4 to RD8 | Found and closed 21 December 2026 (section 11.5). RC58, which RD4 brought here, was closed the day after. |
| RD9 | Found and closed 22 December 2026: [analysis.md](analysis.md) says for each form of phase 5 what phase 6 can know of it (section 11.5; `v2/tests/analysis_precision.rs`). |

## 10. The course

Approved by the author on 23 November 2026, in this order:

1. Withdraw the claims of completion and state what is verified (this
   document).
2. A real generator for slice 1, then fuzz the checker and the backend with
   it, and repair what that finds.
3. Bring the kernel and the decision procedure to the fact logic: validate
   instances (RC9, RC10), validate every proof the checker relies on (RC11),
   and report a counted limit where the procedure now panics (RC12).
4. Requalify slices 2, 3 and 4 in order, each with tests for every clause as
   slice 1 has, and repair the findings above. The fault-boundary rules of
   the oracle come first (RO1, RO3, RO4).
5. Extend the reader to imports, generics and traits so that the corpus runs
   (RS1), and repair the formatter (RS4). The formatter keeps comments
   since 23 November 2026, and RS2, RS7 to RS9 and RS11 are closed with it
   (section 9); the reader of the corpus is still owed. Since 1 December
   2026 modules have rules and the settings application reads, checks and
   runs (RS5 and RS6 closed, RS1 and RS12 in part), and generic declarations
   read as their closed instances ([U24]), each checked once against its
   bounds, and traits with them ([U25]). The parser and the interpreter of
   the corpus wait for recursion and `box`, which belong to phase 5 (core,
   section 10). The author let phase 5 begin with those forms on
   3 December 2026; the limits of a type are in the crate since that day
   ([E-Limit], oracle section 16.27), and recursion since the same day,
   with its text in the core (section 6.6), tests in the oracle, the
   checker and compiled code, and RO19 found and closed on the way (oracle
   section 16.28). Since 4 December the generator draws bounded recursive
   control calls (section 3). Equality on
   structs and variants has its rule since the same day ([E-Compare],
   [C1]; oracle section 16.29), and `box⟨τ⟩` is in the core, the readers,
   the oracle, the erased semantics and the checker since the same day
   ([E-Box], [T1], [W13], [C1]; oracle section 16.30), and in compiled
   code since the same day, where the stand-in that refused a program with
   a box is gone (oracle section 16.31; RB19 found and closed on the way).
   Since 4 December the generator constructs and consumes boxed recursive
   variants (section 3, oracle section 16.30). Checked arithmetic is built in since the
   same day, through every layer (oracle section 16.32; RO20 found and
   closed on the way), so the interpreter reads. The parser and the
   interpreter run since the same day, in the oracle and in compiled code
   (section 3, oracle section 16.33): every program of the corpus runs.
   On 4 December the author specified frame-storage refusal for a function
   or control call and the exception to Theorem 4 where expansion removes
   that request. The fifteen source and expanded cases in
   `v2/tests/frame_storage.rs` agree in both interpreters and in 60 native
   comparisons at both widths and optimization levels (oracle section 16.28). The OS stack
   limit of a standalone native program was measured on 13 December 2026:
   past it the process ended on `SIGSEGV`, not `exhausted`. Since the same
   day a call within a cycle checks the stack and ends `exhausted` (RB30,
   closed; oracle section 16.198).
   Numbers (plan, phase 5), added by Claude on 7 December 2026: the
   conversions between integer types, `u64(x)` ([E-Convert]), and the
   wrapping and saturating operators ([E-Arith], [A11]) are in the core
   text, the oracle, the erased semantics, the checker, the certificates
   and compiled code (oracle sections 16.37 and 16.38). Floats, `f32` and
   `f64` as the author chose them on 7 December ([E-Float], [I6]), are in
   the core text, the oracle, the erased semantics, the checker, the
   certificates (oracle section 16.39) and compiled code (oracle section
   16.40), where the stand-in that refused them for a checkpoint is gone;
   its first lowering of the decision `Δ i64(x)` called libm's `truncf` on
   x86-64 and did not link on Linux (workflow run 47862221111), and the
   lowering that replaced it the same day asks nothing of libm; the ordinary C float boundary was subsequently exercised in both
   directions on 11 December (oracle section 16.176). The Rails reader reads all three since 7 December
   (surface section 4.3, [G3]; oracle section 16.41): the six operators,
   float literals, a conversion as the receiver of a method form ([U12]),
   and `Δ total_order(a, b)` and `Δ τ(x)` of a float, held by
   `tests/slice1_surface/numbers.rails` (19 runs, checked whole, compiled at
   both widths, -O0 and -O2) and by refusals in `tests/surface.rs`. The
   generator of slice 5 writes the conversions and the six total operators
   in one program in four since 7 December (oracle section 16.42), with what
   the fact logic knows of each, so the campaigns of slice 5 exercise them
   in the oracle, the erased semantics, the checker and compiled code.
   Since 8 December it writes floats too, in half of those programs
   (oracle section 16.43): names, parameters and payload fields of `f32`
   and `f64`, their arithmetic, comparisons and conversions, and the
   decisions `Δ total_order(a, b)` and `Δ τ(x)`, with nothing known of a
   float or of a comparison of floats, as the fact logic knows nothing of
   them. Its first campaign found that `resolve` gave a loop's payload of
   float literals alone the type `u32`, where [C1] gives `f64`; fixed the
   same day, with a test that accepts and one that refuses. Since
   11 December, generated pure functions can take and return floats of
   either precision (oracle section 16.181), and generated vectors can
   hold them (oracle section 16.182), and generated programs lend float
   places shared and exclusively (oracle section 16.185), and maps hold
   float values (oracle section 16.188), and declared structs and variants
   have float fields (oracle section 16.189), and function types and lambda
   captures hold floats (oracle section 16.190), and conditionals give
   floats (oracle section 16.191), and slices of float vectors are read
   (oracle section 16.192), and views borrow floats (oracle section
   16.193), and boxed trees hold float leaves (oracle section 16.194), and
   choosers take and give floats (oracle section 16.195), and awaits,
   spawns, named boundaries, loops and recursive calls are held to carry
   floats (oracle sections 16.196 and 16.197). [C1] keeps floats
   out of map keys and out of compared types.
   The counted B+tree that the author chose for `k ⇀ v` on 7 and 8
   December (plan, phase 5), added by Claude on 8 December 2026, is in
   compiled code for the native harness (oracle section 16.45): a map of
   more than four entries there is a tree with leaves and nodes of at
   most four, a finger in its root and the O(1) tail of `pop_first`, held
   by `tests/slice2/checked_map_tree.core` (64 runs, checked whole,
   compiled at both widths, `-O0` and `-O2`, with each request for
   storage of nine runs refused in turn) and by a check of each tree's
   shape before the harness prints or releases it; since 9 December the
   native campaigns give generated programs maps that are trees, and one
   program of slice 5 in two changes a copy of one (RG17, closed). That is
   draft for the
   language:
   C hosts read and drop a map through the accessor functions of its type
   since 9 December (oracle section 16.46), and since the same day a
   program holds a map past one leaf as a tree too, with leaves of 64
   entries and inner nodes of 32 searched from the first key for every
   type of key, the author's choice after the paired measurements against
   the sorted array and `BTreeMap` (oracle section 16.47,
   `experiments/ordered_maps`).
   Value-position decisions, the next item of the phase, by the author's
   choices of 9 December 2026: the conditional expression `? c → a │ b`
   ([E-Cond], [C1], [P7] of the core, [I14] of the fact logic) is in the
   core text, Rails, the oracle, the erased semantics, the checker and
   compiled code since 9 December 2026 (oracle section 16.48), with a test
   for each clause, a checker test that pairs each obligation with a stuck
   run, and native runs at both widths. The generator of slice 5 writes it
   in one program in four since the same day (oracle section 16.50), each
   branch drawn where its condition chooses it; its first campaign found
   that the generator took a conditional of two equal literals for that
   literal, where the checker gives it a fresh term, and the checker
   refused two programs by [P5], rightly; fixed the same day. The
   decision that gives a value in a bind or an assignment ([U26] of the
   surface) and the short form `x := ω(ā)` ([U6]) are in Rails since the
   same day (oracle section 16.49): the reader gives the core the decision
   and one guarded bind or assignment for each arm, so the oracle, the
   erased semantics, the checker and compiled code take them as they are.
   A test reads, runs, checks and compiles two Rails files of them at both
   widths, and another refuses each form the clauses exclude. The
   generator writes neither: it writes core programs, and both are forms
   of the reader.
   Closures, the next item, by the author's choices of 9 December 2026:
   closures that do not escape the call, as closed instances, with
   parameters of function and control types and lambdas that capture by
   shared loans, are specified in the core ([W14], [W15], section 4.3,
   [C1], [L1], [P9]), the fact logic ([I8], [I10]) and Rails ([U27]) since
   that day. Since the same day they are in the core text, `resolve`, the
   oracle, the erased semantics and compiled code, which run the closed
   program of section 4.3 of the core (`v2/src/closing.rs`, oracle section
   16.51): a test runs 27 runs of `v2/tests/closures/e_callable.core` in
   both semantics, the 22 that end also in compiled code at both widths and
   both levels, and refuses 41 programs each by its clause ([W14], [W15],
   [C1]). Since the same day the checker checks them (oracle section
   16.52; the stand-in that refused them by [P9] is gone): a control with a
   callable parameter once, with a symbol for each ([I8], [I10]), and each
   lambda where it is given ([P9]). A test accepts
   `v2/tests/closures/checked_callable.core` whole (200 certificates, which
   the kernel validates again from their text; 19 runs, also in compiled
   code), and 13 programs that are stuck in a run are refused each by its
   clause; one more, with no stuck run, is refused by [P5] as [P9] says.
   Since the same day Rails reads and writes them ([U27], oracle section
   16.53): callable types of one, several and no parameters and control
   types, lambdas of one, two and no parameters, named functions and
   controls, also of an imported file, and parameters passed on, elaborated
   to the core; the formatter writes them, the word form included. A test
   reads `v2/tests/closures/callable.rails` (20 runs; the checker accepts it
   whole, 193 certificates) and `modules.rails` with the file it imports (4
   runs, 53 certificates), runs both in compiled code at both widths and
   both levels, holds the formatter to both, refuses 19 misuses each by its
   clause ([U27], [U7], [G8], [W14], [W15], [C1], [W10]), and refuses two
   programs in Rails whose lambda gets a run stuck ([P5], [P4]). RS18 and
   RB22 were found with it and closed. Since the same day generic controls
   take callable parameters ([U27], [U24], oracle section 16.54): a lambda
   gives a type parameter nothing, a named function or control gives the
   type parameters in its callable type, and a generic one given by its
   name is the instance that the parameter types of the callable type give.
   The reference program `first_match` runs on the syntax lab's `search.txt`,
   imported as it is written there (7 runs; the checker accepts it whole,
   49 certificates for the instances and 87 for the abstract instances), and
   `generic_operands.rails` gives generic and other named operands, a type
   parameter that only a control's payload gives, a generic struct in a
   callable type, type parameters that only a function's result or
   parameter types give, and a callable parameter passed on between generic
   controls (19 runs, 128 and 219 certificates); both run in compiled code
   at both widths and both levels, and six misuses are refused each by its
   clause. RS19, RS20 and RS21 were found with it and closed. Since the
   same day the generator of slice 5 writes them in one program in four
   (oracle section 16.58): choosers, controls with a parameter of a
   function or a control type that call or decide on it, and the lambdas,
   functions, choosers and parameters passed on given for them. Seeds 1 to
   900 give 143,340 runs with no stuck run and no difference from the
   erased semantics, and the checker accepts all 900 programs; 300 of them
   run in compiled code as in the oracle (94,140 runs); 18,145 mutants of
   40 of them leave no stuck mutant accepted (18,170 with the kinds
   below, measured by the full gate of 10 December). Since 10 December two
   mutation kinds aim at the rules of a lambda (oracle section 16.59):
   `LambdaParameter` reads a parameter of the lambda where its body read a
   captured name or an integer literal ([P9]), and `CaptureLent` reads the
   root of a place that another operand lends exclusively where it read a
   captured name ([L1], [L3]). A program of six callers holds them (a stuck
   mutant of each kind, every stuck mutant rejected, seven breaks caught).
   In generated programs they are few: 25 `LambdaParameter` mutants in
   three of the nine programs with closures among seeds 1 to 40 (4 with a
   stuck run, all rejected), and no `CaptureLent` mutant, since no operand
   beside a generated lambda lends exclusively. In the wider baseline of
   10,000 seeds, 25 programs did have such a call, but none gave a
   `CaptureLent` mutant. Since 11 December, a lambda can read a second
   string beside the exclusive operand. The same seeds give 18 mutants;
   all were refused and eight were reached stuck at both widths. See
   oracle section 16.178.
   Of the views and iteration of phase 5, slices are in the core since 10
   December 2026, by the author's choices of that day (plan, phase 5):
   `&p[e₁..e₂]` is a shared borrow of part of a vector, of the type `&[τ]`
   ([E-Slice], section 6.1, [E-Index], [C1], [P5], [L1]; [I7] of the fact
   logic; oracle section 16.60). The core text, Rails, the oracle, the
   erased semantics and the checker have them: `v2/tests/slices/e_slice.core`
   (15 runs: slices passed, of slices, in payloads and lent from by a host,
   and the ways to be stuck, X7 by the bounds and by an index, X4 by a write
   within the range and by a push; a write outside the range leaves the
   slice alive) is refused by the checker in exactly the controls where a
   run is stuck, by [P5] and [L3], and in one more where none is
   (`write_outside`: the loan of a slice covers every element, [L1]);
   `slices.rails` reads, checks, runs and formats; six misuses are refused
   by [C1]. Compiled code passes a shared borrow of a vector as its data and
   its length since RB23 was closed the same day; every run of the slice
   files that ends runs natively as in the oracle, and a C host gives and
   takes slices. The four forms of `∀` chosen the same day are in Rails
   since then, each elaborated into a loop of the core (surface [U10],
   oracle section 16.62): the positions of a vector, the entries of a map
   in the order of their keys, a vector by value and a range of integers.
   `v2/tests/slices/for_each.rails` (23 runs) reads, checks whole and
   formats; `stuck/for_each_bounds.rails` (13 runs) is refused by the
   checker in exactly the five controls where a run is stuck, by [P5],
   [P2], [O5] and [O2]; ten misuses are refused by [U10]; every run of
   both that ends runs natively as in the oracle. Not yet: the generator
   writes no slice and no `∀` of the new forms, no mutation aims at either,
   and the iterator trait is not begun. The author chose its form later
   that day (plan, phase 5): views mutable in their `copy` fields and lent
   as `&~V`, the origin `∈ it.*`, a built-in trait `iterator` with an
   associated type `item`, and `∀` over an implementation by value, with
   only view structs implementing it. The first part is in the crate since
   the same day (oracle section 16.63): a name or a loop parameter of view
   type may be bound `~` and assigned in its fields of `copy` kind, and a
   view is lent exclusively as `&~V` to a control ([W6], [W8]).
   `v2/tests/iterators/mutable_views.rails` (7 runs) reads, checks whole
   and formats; `stuck/mutable_views.rails` (10 runs) is refused in exactly
   the controls where a run is stuck or that lent the view to the one
   where it is, by [P5], [L3] and [O2]; thirteen misuses are refused by
   [W6], [W8] and [C1]; every run of both that ends runs natively as in the
   oracle. One defect of the checker was found with it and closed: lending
   a view held none of its loans, so a call that lent a cursor and,
   exclusively, the vector it borrows was accepted and stuck ([L5] says
   now that lending a view uses it). One refusal of
   `slice_three_core_well_formedness_and_kinds` (`v2/tests/slice3.rs`), a
   view bound `~`, became legal by the author's choice; the case refuses
   the assignment of a borrow field of a mutable view in its place, by
   [W8] still. The origin `∈ it.*` is in the crate since the same day
   (oracle section 16.64): an item of the shared borrows of the view behind
   `it` outlives the call of `next` that gave it while the cursor is lent
   again ([T4], [L1], [L4]), in defined controls and from hosts.
   `v2/tests/iterators/items.rails` (24 runs) reads, checks whole and
   formats; `stuck/items.rails` (7 runs) is refused in exactly the controls
   where a run is stuck or whose payload broke the caller's run, by [L3]
   and [L4]; five misuses are refused by [T4]; every run that ends runs
   natively as in the oracle, and the seeded host gives such items. One
   defect of `4e1fc7d` was found with it and closed, RC47: lending a
   view made no access behind its borrows (section 5). The
   checker distinguishes loans known to be carried only through exclusive
   fields at a constructor; an opaque return or loop summary can still
   retain extra loans (RC49, oracle section 16.69). The trait of
   the prelude, `iterator`, is in the crate since the same day (oracle
   section 16.65; surface [U24], [U25]): only view structs implement it,
   and generic code bound by it is checked once at an abstract view of
   the kind `drop`, which it may move, lend exclusively and drop.
   `v2/tests/iterators/trait.rails` (13 runs: three views, one of the kind
   `drop`, and generic code that walks them, keeps an item across a call
   and drops a view) reads, checks whole with its abstract instances and
   formats; `stuck/trait.rails` (4 runs) is refused exactly where a run is
   stuck, by [O2] in an abstract instance and its instance at a view of
   the kind `drop`, and by [L3] in a caller; eight misuses are refused by
   [U25], eight cases of generic code are held to [U24], and every run
   that ends runs natively as in the oracle. Two defects were found with it
   and closed: RS22, the method form passed the receiver of a control of a
   trait as written, so `it.next()` was refused (section 8); and RC48,
   older, a vector literal or a box of a view was accepted and its run
   stuck (section 5). `∀ x ∈ e` over an implementation is in Rails since
   the same day (oracle section 16.66; surface [U10]): `e` is copied or
   moved into a hidden mutable name, which a loop of the core without a
   parameter lends to the control `next` of the implementation each round,
   in generic code the control of the bound. `v2/tests/iterators/walks.rails`
   (22 runs: a view of the kind `copy` walked twice and within its own
   walk, a method called on an item, one of the kind `drop` moved, an item that leaves the walk through
   the origin of the view, generic code that walks a bound parameter)
   reads, checks whole with its abstract instances and formats;
   `stuck/walks.rails` (7 runs) is refused exactly where a run is stuck, by
   [O2] for a view walked after a walk moved it and by [L3] for a vector
   grown or read in the body or an item read after its vector grew; six
   misuses are refused by [U10], and every run that ends runs natively as
   in the oracle. Since 11 December the generator draws slices of live
   vector places (oracle section 16.68). Its seed 563 executes two nonempty
   ranges, both of whose reversals are rejected at [P5] and stuck at
   [E-Slice]. The generator also constructs views of one or more live
   places and reads a scalar through a field. In the standing 900-seed
   campaign 88 such constructors occurred in 64 programs (oracle section
   16.71). A second seed stream now draws actual Rails element and
   position walks on vectors and borrowed slices. The 900-seed campaign
   includes 57 such programs and 342 input/width pairs compared with
   explicit core loops and independently calculated observations (oracle
   section 16.72). The generator also declares iterator implementations
   and walks them. The 900-seed campaign drew 50 such implementations,
   exercising copied cursors and moved cursors with observable pulls
   (oracle section 16.74). It draws half-open integer walks with equal,
   reversed, singleton and longer ranges, including signed and unsigned
   64-bit limits. The same 900 seeds draw 58 such walks (oracle section
   16.75). They also draw 50 ordered-map walks. Both the original and an
   exhaustive core lookup agree with independently sorted entries (oracle
   section 16.76). The by-value generator moves nested vectors, including
   on early exits. It drew 47 of the 262 source programs checked at 900
   seeds (oracle section 16.77). A field-directed mutator
   now exercises the element loan of seed 111 before projection. The
   original finishes and the new borrow is refused by [L3] and stuck at
   [X4]. The 40-seed campaign and the 100-pair audit are recorded in
   oracle section 16.73. The ordinary mutant campaign also changes
   the by-value Rails itself. All four source mutants in its forty seeds
   are refused by [O2] and stuck at [X2] on both widths (oracle
   section 16.78).
   The stable ordering library has a generic natural-run scan. Its first
   406 oracle/erased cases and 20 compiled runs are recorded in oracle
   section 16.79. The author chose public checked indexed swap and a
   guarded shorter-run merge private to the ordering library (plan,
   phase 5). The boundary depth used to schedule merges is checked
   for the full unsigned width on both target sizes (oracle section
   16.80). The whole-sort speed and storage exits remain open.
   The generic ordered queries preserve the identity of the first matching
   row under either comparison direction. For 4,096 owning rows the three
   randomized searches took 64.567–69.540 ns, versus 17.140–31.374 ns for
   the Rust standard library. The compiler gap and complete comparison
   are recorded in oracle section 16.81.
   The public indexed exchange is in the oracle, erased semantics,
   checker and native backend. Its two outcomes and resource identity
   checks are recorded in oracle section 16.82. The slice-2 inventory
   now has twelve positive surface files and the prelude seventeen
   entries, including the newly specified exchange.
   The generic sequence library now splits and joins owning vectors.
   Twenty-nine oracle/erased cases, their 116 native executions, and
   the double-transfer refusal are recorded in oracle section 16.83.
   The generator also exercises cursor reuse and log interference in the
   original Rails for a declared iterator. Both source mutants have an
   independently observed stuck site on each width (oracle section 16.84).
6. An independent second review of the task rules (RD2). Made on 23
   November 2026: [task-review.md](task-review.md). Its findings are taken
   up with slice 4.



## 11. Review of batches 200 to 540 (21 December 2026)

Batches 200 to 540 are commits `712e50a6..610591e7` on `main`: 352 commits,
549 files and 74,972 added lines, published by Astra between 17 and
21 December. The author asked Claude Code on 21 December to read them as a
reviewer before anything is built on them. Claude Code wrote none of the
range except the draft of the first checkpoint of batch 200, which Astra
repaired and published (`3798340e`).

How it was read. The changes to the compiler were read whole, since they are
small: `check.rs` (RC57), `surface.rs` and `surface/modules.rs` (qualified
unpacking, the identity of a module), `mutate.rs` (three kinds for [TK9]).
The port of `beanstalkd` under `v2/applications/beanstalkd` is most of the
range (85 Rails files of 6,668 lines, a C host of 1,213 lines, 39 Rust test
programs). It was built from `610591e7` with `host/build.sh` and run beside
the original server at its pinned revision `25085c5f`; its stated evidence
was reproduced, two testers written for this review compared the two servers
on random traffic, and a second reader went through the C host. Every
finding below was reproduced by the reviewer on both servers. The probes are
in [`review-b540/`](review-b540/README.md), with their output.

Findings of the application have the letters RA, those of the records go on
from RD3. None of them is closed.

### 11.1 What held

- **The compiler changes.** No finding. RC57 drops only entries that nothing
  reads: `collect_body_mentions` returns before the feasibility queries of
  body 0, and every reader of those tables takes the key of a loop body, a
  restart target, a contingency or a nested body, while the root is built
  with `head: None`. Qualified unpacking has tests that accept, tests that
  reject (not public, absent, a variant, an import name as a binder, the
  count of fields) and two runs that are stuck and rejected
  (`v2/tests/modules.rs`). Each of the three mutation kinds has a written
  program that is stuck and rejected (`first_rules.rs`) and a generated seed
  (`generated_firsts.rs`).
- **Batch 200, checkpoint 1.** The handoff of 17 December guessed that the
  checker wrongly refused `members_own_cancelled` by [O5]. The checker was
  right: the test took the last member and never took `empty`, and only
  `empty` consumes the set ([TK2]). Astra's repair of the test is correct.
- **The 44 cases of the original's own tests.** `tests/upstream.sh` passes
  for the original and for the port (44 of the 63 cases of `testserv.c`, as
  the port's README says). The comparison can fail: with the time to run of a
  put of zero seconds made two seconds instead of one (`jobs.rails`,
  `seconds ← 2`), the checker accepts the port as before (15,430
  certificates) and the case `ttr_small` fails.
- **Random well-formed traffic.** `review-b540/diff.py` sends the same
  commands on three connections to both servers and compares every reply,
  with the fields of clocks and of the process masked. 1,500 trials of 150
  commands (seeds 100 to 1599): no reply differs. With the break above, 7 of
  20 trials differ.
- **Time.** `review-b540/timed.py` sends commands at scheduled instants,
  with delays, times to run, pauses and reserve timeouts of one to three
  seconds, and holds each reply of the port to within 0.30 s of the
  original's. 160 trials of 30 commands (seeds 100 to 259): no reply and no
  arrival time differs. It can fail: every deadline made half as long again
  (`schedule.rails:30`) differs in 12 of 12 trials, a pause made so
  (`schedule.rails:38`) in 4 of 12, and the warning of a deadline given two
  seconds ahead instead of one (`wait.rails:27`) in 1 of 12. So the tester
  holds deadlines firmly and the warning by the few trials that reach it.
- **Malformed input.** With malformed lines mixed in, 147 of 150 trials
  differ. All but two kinds of difference are among those that the port's
  README states (whole verbs where the original matches prefixes;
  `BAD_FORMAT` for a known verb with missing arguments; the end of the last
  number; a NUL, a bare LF or a lone CR; a named tube closes the connection,
  since the server on `main` has one tube). The two others are RA4 and RA5.
- **Trust.** No `extern` declaration of the port has a postcondition: the
  checker assumes nothing of the C host beyond its types and the alternative
  it returns. The port has six `⊥`.
- **Two measurement reports**, of the nine that the range added, were held
  against their data files: every median in the tables of
  `experiments/queue_log/README.md` and all 54 cells of
  `experiments/collections_review/reservations/README.md` are the figures of
  the CSV files beside them, and the derived figures follow. Both give their
  commands, machine and compilers, state the gaps to Rust (the indexed
  layout that the author chose takes 1.203 to 1.234 times Rust's time in 3
  of 18 cases) and claim no parity. Neither was run again.

### 11.2 Findings in the C host

The host is hand-written C that the checker does not see. The second reader
found no error of memory safety, no overflow and no error in the protocol of
start, withdraw and complete. The three findings below are of behaviour under
conditions that neither the suite nor the selection of the original's tests
produces. The original shows none of them. `queue` binds 127.0.0.1 only, so
they are in reach of local clients. All were observed on macOS (Apple M2);
none was tried on Linux. Each is one probe of
`python3 docs/v2/review-b540/host_probes.py UPSTREAM QUEUE`.

**RA1. A failed accept stops the server, and with it every job** (probes
`resets` and `idle`). Forty peers that connect and reset before the server
accepts them (`SO_LINGER` of zero seconds): the port exits 1 with `service
failed`, and the job put before is gone, since jobs are in memory. The
original logs `read(): Connection reset by peer` and answers `stats-job 1`.
The same with idle connections up to the limit of descriptors: with the
limit at 64 the sixtieth connection is refused and the port has exited,
where the original logs `accept(): Too many open files` and goes on serving
the connections it has. `host/incoming.c:23-33` returns `failed` for every
error of `accept` but an interruption, an aborted connection and an
empty queue, and where `queue_adopt` fails
(`host/connection.c:14-32`: `getpeername` on a peer that is gone), and
`service.rails:101` and `:108` leave the service on `failed`. The README
("Accepting connections") says that the accept waits again after a peer
that went away before acceptance; on macOS it does not.

*Closed 21 December 2026* (oracle 16.587). An error of the pending peer
gives another wait, a full table rests the listener, and only an error of
the listener ends the service. Held by the cases `resets` and `idle` of
`v2/applications/beanstalkd/tests/admission.rs`, run by
`v2/tests/beanstalkd_server.rs`, and by the C tests `incoming` and `listener`.

**RA2. More waiting operations than the limit of descriptors, and the
server answers nobody** (probe `crowd`). With the limit at 256 and 140
workers that each reserve one job: the 127th gets no reply, nor does any
connection after it, and the process takes 99% of a core, sampled in
`vn2_first_wait`, `vn2_pick_waiting` and `poll`. The original serves all
140. As read, not traced: `poll` refuses a count above the limit with
`EINVAL`, a timer is an entry of its own, `host/wait.c:69-86` handles only
`EINTR`, and the wait returns with its first entry selected, which retries.

*Closed 21 December 2026* (oracle 16.588). The reading above was right: a
trace shows `EINVAL` at 257 entries. `poll` is given the descriptors alone.
Held by the case `holders` of `admission.rs` and by the C test `wait`.

**RA3. A client that pipelines without pause starves every connection accepted
after it** (probe `flood`). While one client sends `list-tube-used` without
waiting, a second gets no reply in four seconds, and the first gets hundreds
of thousands meanwhile (728,273 in the run kept). The original answers the
second in 0.01 s. `host/wait.c:79-84` selects the first ready entry, and the
entries are in the order of spawning.

*Closed 21 December 2026* (oracle 16.589). The search begins after the entry
selected last. Held by the case `flood` of `admission.rs` and by the C test
`wait`.

Also read and not demonstrated, in code that the server does not link:
`host/writer.c:28-30` rounds a new log file up to blocks of 4,096 bytes, so
a file can pass its own limit, which `segment.c:41` refuses as too large.

### 11.3 Differences from the original that no document states

Each is one case of
`python3 docs/v2/review-b540/wire_probes.py UPSTREAM QUEUE`. Both are small;
either the port follows the original or the README's list of differences
gains a line.

**RA4.** After `put 1 0 60 1\na\r\n` both servers reply `BAD_FORMAT`; the
original then reports `cmd-put: 1` and the port `cmd-put: 0`. The original
counts a put once its four numbers are read. The port refuses the line for
its bare LF before it reads them. (With a NUL in that place both report 0.)

*Closed 21 December 2026* (oracle 16.590). Stated in the port's README and
held by `v2/applications/beanstalkd/tests/stated.rs`.

**RA5.** `kick N` with N of 2³² or more: the original keeps the low 32 bits
(`kick 4294967297` kicks one buried job, `kick 4294967296` replies
`KICKED 0`), and the port replies `BAD_FORMAT`.

*Closed 21 December 2026* (oracle 16.590). The truncation is not copied. The
difference is stated in the README and held by `stated.rs` and by
`all_commands_distinguish_bad_fields_from_an_unknown_verb`.

**RA6.** A client that sends a job and leaves before its connection is accepted loses
the job. After an accept the host asked for the peer's name and set an option on the
socket. Both fail where the peer has gone: on macOS over a Unix socket, and on macOS and
Linux where the client reset a TCP connection. The host then dropped the connection.

*Closed 22 December 2026* (oracle 16.617). `queue_admit` takes such a connection. The
gate of batch 580 found it on macOS.

**RA7. The port is slower than the original where many connections are open.** Its speed was
first measured on 23 December 2026 (`experiments/queue_server`). With up to a few connections it
takes 0.85 to 1.2 times as long. The first measurement gave 4.6 to 6.8 times for 100 busy
clients, 3.5 to 4.8 for 100 workers that wait, 1.4 to 1.6 for jobs of 60,000 bytes and 1.3 to
1.75 for 500 watched tubes. No document said so, and none claimed a speed.

*Closed 24 December 2026.* Three causes were repaired on 23 December: the host asked the system about
every connection for each event, the compiled scheduler walked all tasks in every turn (oracle
16.658), and a read took at most 16 KiB. After that 100 waiting workers still took 1.9 to 2.5 times
as long, 500 watched tubes 1.3 to 1.8 times, and the peak memory with 100 connections was 2.3 times
the original's. The causes of these three:

- the host used `poll`, where the original has `epoll`. The system keeps the set of sockets now
  (`host/events.c`);
- a worker entered the line of every watched tube and left it again, also where a job was
  ready. It takes that job at once (`prompt.rails`);
- each connection kept a read buffer of 16 KiB while it was idle, and its tasks kept every temporary
  of their code (oracle 16.660).

In eleven loads the port takes 0.37 to 1.20 times the original's time. Large jobs come closest to
the limit of 1.2, 1.06 to 1.20. The peak with 100 connections is 1.22 to 1.23 times the original's.
Held by `the_host_selects_a_ready_socket_without_using_the_other_stream`,
`the_queue_wakes_if_a_signal_arrives_just_before_poll`,
`the_listener_keeps_a_ready_peer_when_a_wait_is_withdrawn`,
`withdrawing_a_read_leaves_the_next_byte_for_a_later_request` and
`the_heap_keeps_the_storage_of_a_large_job_for_the_next_one` for the host
(`v2/tests/beanstalkd_socket.rs`), by
`a_ready_job_is_taken_by_its_order_and_behind_the_worker_of_its_tube`
(`v2/tests/beanstalkd_jobs.rs`), and for the scheduler and the frames by the tests of oracle 16.658
and 16.660.

*Large jobs, 24 December 2026, batch 650.* They were closest to the limit. A body was copied from each
read to the request and from there into the job. The host reads what follows the first 16 KiB
straight into the bytes that it gives now, and the job keeps those bytes (`host/read.c`,
`frames.rails`). Large jobs take 0.87 to 1.05 times the original's time on four machines, and on the
same machines the port of batch 640 took 0.98 to 1.14 times. Held by
`a_long_body_that_is_alone_in_the_window_keeps_its_storage`, by
`withdrawing_a_read_leaves_the_next_byte_for_a_later_request`, and by the wire programs
`pipelined`, `exchange` and `claims`. Of 40 faults planted one at a time in the three files, each is
noticed. Two were not at first: a host that ignores a refused `FIONREAD`, and a body that was waited
for and ends in the wrong byte before its line feed. Each has its case now.

### 11.4 The suites against changes to the port

A sample, to see whether the suites that a push runs would notice a wrong
port. `review-b540/mutants.py` drew 60 single changes (seed 1) from 1,796
sites in the 60 modules that `server.rails` links: a comparison, a
connective or an arithmetic operator replaced by its neighbour, a literal
one more or one less, an assignment deleted. The 60 fall in 26 modules.

- 12 the checker refuses ([P5] eight, [P4] three, [P2] one).
- 40 fail a run of a fixture of `v2/tests/beanstalkd/` in the oracle
  (`vn2 test` on every fixture that imports the changed module). The suites
  assert those runs first (`v2/tests/support/beanstalkd.rs:7`); one of the 40
  was run in `beanstalkd_jobs.rs` itself and fails there.
- 5 more fail `beanstalkd_wire.rs`, which has cases of its own for
  `metrics.rails`, `identity.rails` and `body.rails`.
- 3 pass all six suites (`review-b540/survivors.py`). As read, none changes
  what a client can see. `frames.rails:85` gives `remaining` another first
  value, and both readers assign it before they read. `buried.rails:70`
  turns `before = slot ∨ after = slot` into `∧`; after the check two lines
  above it (`links[before].next ≠ slot ∨ links[after].prev ≠ slot`), either
  equality gives the other. `tube_stats.rails:27` turns `added > u64.max -
  base` into `≥`, which differs only where the sum is exactly `u64.max`; no
  fixture stands on that boundary, and a server reaches it after 2⁶⁴ jobs.

So no sampled change that a client could observe passes the suites. The
sample is 60 of 1,796 sites and of simple kinds; it says nothing of the C
host, where RA1 to RA3 are, nor of timing. The six suites take long on the
reviewer's machine in a debug build (`beanstalkd_server.rs` 313 s,
`beanstalkd_socket.rs` 277 s, five of them 81 minutes together with four
threads), which is why the sample went through the fixtures first.

### 11.5 The records

The range added to this document one paragraph for checkpoint 200 and then
one short entry for each oracle section from 16.249 to 16.586. A second
reader checked about 130 statements in them that a command can check, and
found them right: all 79 tests that the entries name exist, the counts of
cases are those of the suites, and the port's README agrees with the last
entries. No entry calls the port or a part of it complete, done, verified or
green, and what stays open is said where it is (`tests/tube_lifetime.rs`
fails on the port at `use alpha`; the case of 16.563). What is wrong or
missing, each item run again by the reviewer:

**RD9. No form of phase 5 had its statement on phase 6.** Found and closed on
22 December 2026. The plan asks for one with each feature, and only the sharing
proposal had some. [analysis.md](analysis.md) has them, with a program for each thing
said of facts (`v2/tests/analysis_precision.rs`, oracle section 16.641). What it says
of traces is an argument, since no code of phase 6 exists.

**RD4. RC58 is open and this document does not have it.** `git grep RC58`
finds it in `docs/redesign-plan.md` and in
[`rattle-proposals.md`](rattle-proposals.md) (section 3, "Open"), nowhere
here. It is a finding of the checker: the control `write` of that section,
eleven lines with seven conditional writes to one index, runs to `done` in
both semantics and is refused at [J6] (22 queries, 3,196,411 nodes of
diagrams, 768 MB resident; reproduced with `vn2 test` and
`vn2 check --counts`). And five entries of section 3 record the same on
fixtures of the port: the checker reached the limit of [J6] or was stopped
by hand, on a program whose runs end, and the fixture was split until it
checked (16.329: 2,000,000 steps; the refusal fixture: 19 seconds and over
1 GiB; 16.520: [J6]; 16.523: 59 seconds without a result; 16.561: 26
seconds and over 1 GB). None is in section 5 or in section 9. A checker that
cannot decide a valid program within its limit is a finding here, as RC35,
RC43 and RC56 were; the port's sources are being shaped around it.

*Closed 21 December 2026* as a record: RC58 is in sections 5 and 9 with the
five entries. RC58 itself was closed on 22 December.

**RD5. The gates of batches 220 to 540 are not recorded in the
repository.** Section 3 has the gate of every tenth checkpoint through
checkpoint 200. The range added four links to hosted runs (batches 200 and
210, RC57) and none after. The runs exist: on `610591e7` the strict run
50797560731 and the workbench run 50797560722 succeeded, and the campaigns
of batch 540 are run 50785693492. What each tenth checkpoint ran, its counts
and its comparison with the gate before are in records outside the
repository.

*Closed 21 December 2026.* Section 3 has the table, read from GitHub.

**RD6. The comparison with the original server is run by hand, and no document
says so.** `tests/upstream.sh`, the scripts of the log and 29 of the 39 Rust
programs under `v2/applications/beanstalkd/tests/` are named by no workflow
and by no file of `v2/tests/`; ten are compiled into
`v2/tests/beanstalkd_server.rs`. The README gives each command with its
measured output, which is what a measurement owes. But a change that breaks
the port against the original fails no check that a push runs, and the entries
that say that both servers passed the selection (from 16.301 on) rest on runs
by hand. A job that clones the pinned revision and runs `upstream.sh` would
hold them.

*Closed 21 December 2026* (oracle 16.591) for the 44 cases and the clients of
one tube, by the job `queue` of `.github/workflows/v2.yml`. The programs that
compare the log are still run by hand, and the README says so.

**RD7. Three status tables are behind `main`.** `README.md` (the state "on
17 December": the application "reads one queue request at a time and has no
server yet"), `docs/v2/README.md` ("No server or upstream comparison yet")
and the phase 5 row of `CLAUDE.md` (requests with borrowed names and binary
bodies, sections 16.243 to 16.248). `main` has a server of one tube that
passes 44 of the original's cases. All three say less than is there.

*Closed 21 December 2026.* The three say what the server does and lacks.

**RD8. Small.** The entry after 16.256 that begins "The eighteen tests in
`v2/tests/beanstalkd_jobs.rs`" was right when written; the file has 97. "All
eleven corrected counters": `experiments/check_realloc.py` lists 13. The
entry of 16.517 gives 30.8 and 29.2 µs for Rust against 41.0 and 40.8 µs,
where `experiments/collections_review/requests/README.md` has 33.3 and
45.2 / 45.4 since it was measured again (`4aecdfd7`). And 39 lines of
section 3 carry a day earlier than the commit that added them ("18
December" in commits of 20 December): the day a draft was written, not the
day it passed its gate.

*Closed 21 December 2026.* The three figures are corrected where they stand.
The days of the 39 lines are left: each is the day its author wrote it.

### 11.6 What this review did not do

It did not read the Rails sources of the port line by line, nor the 182
fixtures; it ran them. It ran no campaign of the generator and no full gate:
the hosted runs above were read, not repeated. It did not try the port on
Linux. Of the nine measurement reports it held two against their data and ran
none again. It read about ten headings of the 7,494 lines that the range added
to `oracle.md`. The drafts of batches 550 and after are not on `main` and were
not read.

### 11.7 Batch 550: the evidence for the repairs

*22 December 2026.* The findings of this section are closed by ten checkpoints.
They ran on hosted Linux machines, one strict run for each checkpoint that
changes the crate: formatting, lints, every test, the conformance suite and the
certificates. The last one, on the tenth, passed 1,274 tests with 0 failures,
and the original's 44 cases and five clients pass on both servers there. The
twenty campaigns on the last code report no finding, and each report is
byte-identical to batch 540's. The gate on macOS ran on hosted machines too, in
parts that ran at the same time (`50937389351`): the lints, the conformance suite,
the certificates and the bridge crate in one job, and the tests of the crate in
five, 157 + 349 + 203 + 269 + 293 = 1,271 with 0 failures. One of the five first
found no machine and ran later. The same split on Linux gives the same 1,271;
the strict run counts three more, the tests of the settings adapter's crate.

Since the same day the workflow itself runs the tests of the crate in four parts
at the same time (`ci/v2-tests.py`). Each test is in exactly one part: the first
run (`50943360485`) passed the same 1,274 tests, compared by name, as the single
job had. The parts took 6.5, 9.6, 10.0 and 12.0 minutes on hosted Linux machines,
and the single job 91. One thing differs: the parts build the tests with light
optimisation, with overflow checks and debug assertions still on. A `cargo test`
by hand and the macOS gate build them without.

### 11.8 Batch 560: the evidence for named tubes

*22 December 2026.* Ten checkpoints give the server of the port its named
tubes (oracle sections 16.597 to 16.606). Astra drafted them. They were read,
repaired and tested again before they were committed. Each has a strict run of
its own on hosted Linux machines, with formatting, lints, every test, the
conformance suite, the certificates and the port beside the original. The ten
runs passed 1,279, 1,282, 1,287, 1,290, 1,296, 1,301, 1,310, 1,322, 1,334 and
1,339 tests with 0 failures. The server's certificates grew from 16,734 to
21,220.

On the last tree 52 of the original's 63 cases and eight clients pass on both
servers. `v2/src` is as batch 550 left it, so the twenty campaigns had nothing
new to try. They were run all the same, and each report is byte-identical to
batch 550's. The gate on macOS ran on hosted machines in parts (`50956612959`):
172 + 362 + 216 + 281 + 305 = 1,336 tests, the lints, the conformance suite and
the bridge crate, with 0 failures.

Each changed line was also broken by itself, 735 breaks in all. A case fails for
647 of them, the checker refuses 33 and 19 do not elaborate. The other 36 are
explained in the section of their checkpoint. Most of them are in a check that
repeats another one of the same turn. Six new fixtures came out of this list,
each on damaged state that no sequence of commands produces.

Three things are not shown. The time of `stats`, which walks every tube, is not
measured. On Linux four clients run against the port alone, since the original
can lose the timer that they wait for (the port's README has the bug). And the
measurements of the study of heads (16.604) are Astra's, not repeated.

### 11.9 Batch 570: the evidence for the meaning of names

*22 December 2026.* Eleven commits close 38 of the 41 faults RS27 to RS67 in how
the reader gives names their meaning (oracle sections 16.607 to 16.616), and
RS68, which came out of the breaks below. Astra found the 41 and drafted most of
the repairs. They were read, corrected and tested again before they were
committed. RS59, RS63 and RS64 needed a decision about the language and stayed open
then, as did RS69, the names that a message shows. All four are closed since
(section 8).

Each commit has a strict run of its own on hosted Linux machines, with
formatting, lints, every test, the conformance suite, the certificates and the
port beside the original. The eleven runs passed 1,352, 1,365, 1,375, 1,388,
1,396, 1,409, 1,422, 1,435, 1,447, 1,467 and 1,487 tests with 0 failures. The
twenty campaigns on the last tree (`50971493999`) report no finding, and each
report is byte-identical to batch 550's. The gate on macOS ran on hosted
machines in parts (`50971533642`): 172 + 363 + 216 + 428 + 305 = 1,484 tests,
the lints, the conformance suite and the bridge crate, with 0 failures.

None of the interpreters, the checker or compiled code can notice a name that
the reader resolved wrongly, since all of them read the core program that it
makes. So the tests state the right answer. 148 new tests do, most of them on
two files that use one name for different things, and nearly all fail on the
source before their repair. The changed lines were broken one at a time, 744
breaks in all: 717 fail a test, 15 stood in code that was then dropped, and 12
change nothing that a program can show. Section 16.616 says how the last 89 of
them were found out.

Two things are not shown. No generated program has two files, so the campaigns
do not try these rules. And the editor's own reading of names is v1's, which
these repairs do not touch.

### 11.10 Batch 580: the evidence for the first half of the log

*22 December 2026.* Ten checkpoints give the port a Unix socket and the modules
that read, plan and write its log (oracle sections 16.617 to 16.626). The server
does not open a log yet. Astra drafted them. They were read and tested again
before they were committed, and two things were added: a name that a killed
server left is taken again, and a record that a killed server left unfinished
ends its file instead of refusing the next start.

An eleventh commit repairs RA6. The gate on macOS (`50985771113`) failed in one
test: a server had taken two connections where three were due. The missing one
was that of another server, which connects to a socket only to ask whether its
name is free, and closes. It was reproduced on another Mac with the server held
still by a signal: any client that sends a job over a Unix socket and closes
before its connection is accepted lost the job, and so did a TCP client that
reset its connection, there and on Linux. The original keeps the job in each of
these cases. So does the port now, tried beside the original on hosted machines
of both systems (`50993742145`).

Each commit has a strict run of its own on hosted Linux machines. The eleven
runs passed 1,489, 1,496, 1,500, 1,504, 1,512, 1,518, 1,526, 1,532, 1,537, 1,544
and 1,544 tests with 0 failures. On the last tree 54 of the original's 63 cases
and eight clients pass on both servers, and nine programs let each server read
the log that the other wrote. `v2/src` is as batch 570 left it, and the twenty
campaigns were run all the same (`51002439961`): each report is byte-identical
to batch 550's. The gate on macOS ran again in parts on the last tree
(`50993705813`): 178 + 363 + 228 + 455 + 317 = 1,541 tests, the lints, the
conformance suite and the bridge crate, with 0 failures.

Each changed line of the ten was also broken by itself, 675 breaks in all. A
case fails for 541 of them, the checker refuses 49 and 24 do not elaborate. The
other 61 are explained in the section of their checkpoint. Four new fixtures
with 23 cases and six more cases in older ones came out of this list, most of
them on damaged state that no sequence of commands produces. The host's C code
is not in that list, and that is where RA6 was.

Three things are not shown. No run cuts the power: a record cut short is made by
cutting the file. No server runs with a log on disk before batch 590. And the
measurements behind the split of a long range at 32 files (16.623) are Astra's,
not repeated.

### 11.11 Batch 590: the evidence for the server with its log on disk

*22 December 2026.* `queue -b DIRECTORY` keeps the jobs of the port in a log
that either server reads (oracle sections 16.627 to 16.636). Astra drafted the
ten checkpoints. They were read and tested again before they were committed.
Added were three fixtures that harm the queue or the group of files, a test that
kills the server at any byte of its last record, and the comparisons with the
original on each other's files. The first commit is a repair of batch 550's and
580's tests: two helpers had made programs beside the suite fail to compile
without a warning, three of them used by scripts of this batch.

Each commit was tested by itself on hosted Linux machines. The strict runs of
the first seven passed 1,544, 1,551, 1,556, 1,560, 1,562, 1,564 and 1,567 tests
and failed one each, the same: the new test that compiles the programs beside
the suite gave five of them no crate. It was corrected, and that test, the
format and the lints then passed on each corrected tree (`51025341944`), which
differs in nothing else. The run of the ninth commit failed the lints alone, for
the type of a table in one test. It passed 1,570 tests, and the corrected tree
passed the lints and that test (`51036435190`). The other three passed whole,
with 1,572, 1,577 and 1,577 tests and 0 failures: the eighth (`51027074327`),
the tenth (`51036428729`) and the last (`51046330765`). A run whose lints fail
lacks the tests of the bridge crate, which come after them. On the last tree 62
of the original's 63 cases and eight clients pass on both servers (the last case
is for the version 5 log of the first servers). `v2/src` and the Cargo files are
byte for byte those that the twenty campaigns of batch 580 ran on
(`51002439961`), so the campaigns were not run again. On macOS the crate's tests
ran in five parts, 1,574 passed and 0 failed (`51026307493`), on the tree before
the type in that one test was corrected. On the last tree the lints, the
conformance suite, the certificates, the bridge crate and the tests that build
the corrected program passed (`51064903919`).

Beside the original, on hosted Linux machines (`50990977150`, `51011329685` and
`50993751797`), the port answered alike in 60 of the 63 cases with a log on both
servers, on a full disk, and in the scripts that start each server on the files
of the other: puts, deletions, burials, releases, histories of several files,
the files of version 1.4.6, and 12 workloads with 2,302 snapshots of what each
file holds. Where the two differ on purpose the port's README says so.

Each changed line of Rails was broken by itself, 420 breaks in all. A case fails
for 377 of them, the checker refuses 6 and 5 do not elaborate. The other 32 are
explained in the section of their checkpoint. The program's own C code was
broken at 25 places. A test fails for 24 of them, three only since cases were
added for them. The other leaves a message unfreed just before the program ends.

Three things are not shown. No run cuts the power: a record cut short is made by
killing the server and cutting the file. Old files are not removed yet, so a log
grows until its directory is emptied by hand. And no measurement compares the
speed of the two servers.

### 11.12 Batch 600: the evidence for the open findings of the checker and the sort

*22 December 2026.* The batch closes RC58, RC59 and RS69 to RS72 of the checker
and its messages, and RB4, RB5, RB36 and RB37 of compiled code. It records RC60 and
RB38, which stay open. The section of each finding says what was wrong and which tests hold it.

The checker's search changed, so every program was checked by the compiler of
batch 570 and by the new one: the library, the applications, the suites and the
port, 1,098 files (`51002387907`). No verdict differs, and both give 4,274,099
certificates. The nodes of the diagrams go from 3,236 to 668 million and the time
from 3,968 to 1,813 seconds. Three files cost more nodes than before:
`waiting_lines` 3.84 million against 0.90, `issuing` 1.23 against 0.18 and
`buried_kick` 1.88 against 1.10.

Each of the nine commits before this record was tested by itself on hosted Linux machines.
They passed 1,580, 1,581, 1,582, 1,615, 1,616, 1,620, 1,621, 1,625 and 1,625 tests with 0
failures, the first five in `51078428765` and the last four in `51103395663`. Two runs
before those failed, each for a fault of the batch:

- RC58 was two commits, and the first alone took 16 conditional writes past the bound of
  its own test (`51066676971`). The two are one commit now.
- A test in `v2/tests/promises.rs` compares what `vn2 emit-llvm` writes with the module of
  the library. Since RB37 the command asks for the place of loops where `vn2` itself runs
  on x86-64, and the library does not. The test failed there in each of the last four
  commits (`51078428765`) and passed on an Arm Mac. It asks for a module without the
  wish now, in the commit of RB37. So the output of `vn2 emit-llvm` depends on the machine
  that it runs on, unless `--align-loops` is given.

A third fault was out of reach of those runs, which test the crate and not the web
workbench. The workbench's own suite failed one of its 11 tests (`51121836544`). The
test checks a program with a budget of one poll and wants the check to run out. A poll
comes at each 4,096th count of the search, and the program, `ordered_search.txt`, makes
fewer since RC58: the search has 264 candidates there against 659 and adds 225 premises
against 873. No place that counts is gone. The test checks a program of 1,000 small
controls now and states that they ask more than 4,096 questions, each of which is a
count. It is in the commit of RC58 and passes on the last tree (`51123520649`). The tree of the
crate in each commit is the one that the runs above tested.

The gate on macOS is put together from runs on two trees, with 1,625 tests and 0 failures
in all. Parts 0, 2, 3 and 4 of 5 ran on an Arm Mac before the change of `promises.rs`
(`51071365975`). Part 1, the lints, the conformance suite and the bridge crate ran there
on the last tree of the crate (`51104062829`). GitHub had no Arm Mac left for
`promises.rs` as it is now, so its 11 tests ran on an Intel Mac (`51124910815`). On an
Arm Mac its new flag asks for what is the default there.

The twenty campaigns ran on the checker of this batch (`51046506438`). What changed in
it afterwards is the file that a message names. Every verdict, every run and every count
of a program is that of batch 580's (`51002439961`). Only the line of the search
differs. Over the twenty it has 2,342 million nodes of diagrams before and 1,381 after,
and 32.5 million premises before and 12.2 after. The number of questions rises by 7 in
28 million, all in two mutants that use a vector where it may have no value. The old
checker refused them because an index or a slice of it could be out of range ([P5]). The
new one knows the one length that the vector ever has, so it shows the range, asks on,
and refuses the same line because the name may not be bound ([O2]). The four campaigns
that run compiled code ran again later, for RB4, RB5 and RB37 (`51071372280`), on the
last tree but for the test in `promises.rs`. Their verdicts and counts are those of
batch 580 too.

The lines of the compiler that the batch wrote were broken one at a time, at 364 places
(`51015652102`, `51019907680` and `51038814433`). The suites failed at 301. Of the other
63, two were gone from the code by the last run, three could not matter and were taken
out, and 22 are held by tests written since: fifteen places that say which declaration
an error is about, and seven of the search and of the messages. The other 36 have a
reason in the batch's record: 23 change only the work or a count of it, five are in the
walk that finds a loop's header and cannot differ on what the backend writes, three
clear a name whose scope has ended, two write the text of a counterexample, one keeps
premises that are the body's own, one asks for a model that a refusal then does not
print, and one restores definitions that the facts beside them state too.

The eight kernels of phase 4 were timed before and after the loops were aligned
(`51042801605`, one link each), and three of them at the four places of a function
(`51048011859`). On two EPYC 9V74 the slowest place gains 5 to 18 %. On two
Neoverse-N2 the kernels lose 1 to 4 % at the mean place, so only a module for x86-64
asks for the alignment.

Four things are not shown. The kernels of phase 4 are not all within 1.2 times Rust on
Linux (RB38, open). A fixture of the port with every call written out is still refused
at [J6], after 62 million nodes and with 8.3 GB of memory (RC60). At the slowest place
that a linker can give it, the sort is over 1.2 times Rust in 4 of 864 ratios, on two
EPYC 7763. And the machine code of a small loop was looked at on x86-64 and AArch64 with
Clang, not with another compiler of the module.

### 11.13 Batch 610: the evidence for the exit of phase 5 and the kernels on Linux

*22 December 2026.* The batch closes RB7, RC61, RC62, RC63, RD9, RS59, RS63 and RS64,
and records what is left of RB38. The generator of slice 5 writes exchanges, block moves
and generic code. Section 12 takes the exit of phase 5 apart. The section of each
finding says what was wrong and which tests hold it.

Each of the ten commits before this record was tested by itself on hosted Linux
machines. They passed 1,629, 1,630, 1,637, 1,639, 1,642, 1,643, 1,644, 1,647, 1,652 and
1,662 tests with 0 failures, the first nine in `51136074328` and the tenth in
`51144828118`.

The gate on macOS ran in ten parts on the last tree of the crate, with 1,659 tests and 0
failures. GitHub had no Arm Mac free, so all of it ran on Intel Macs: parts 5 to 9 in
`51144840808`, and parts 0 to 4, the lints, the conformance suite and the bridge crate in
`51153218011`. The jobs of the first run that asked for an Arm Mac were cancelled without
one, so no test of this tree has run on an Arm Mac.

The twenty campaigns ran twice. The first run (`51130992331`) was of the ninth commit's
code, and its campaign of 10,000 programs of slice 5 failed: the checker did not decide
eight of them. That is RC63 (section 5). The published checker does not decide them
either, and no campaign before this batch had such programs. The tenth commit repairs
it. The second run (`51144834530`) is of that code and is compared with batch 600's
(`51046506438`). None of its twenty reports has a finding. What differs has three
causes:

- *The generator.* Programs of slice 5 with exchanges and block moves are other programs
  than before. The checker accepts all 10,000 of the wide campaign, with 1,999,230 runs,
  and 1,259 generic programs beside them, with 50,360 runs. The mutants of forty
  programs are 21,188, where they were 20,744, and every mutant with a stuck run is
  refused. Six of the forty seeds have a generic program beside theirs. Its 240 runs
  give what the model says, and of its 45 mutants none that is accepted at the abstract
  types is refused or stuck at a type.
- *The checker* (RC61, RC62, RC63). In slices 1 to 4 every verdict, run and count of a
  program is as before, and so is the number of questions. The search tries up to 0.3 %
  more candidates in slices 2 to 4, by the axioms for equal operations. In slice 5 four
  more mutants that leave out an arm are accepted (104 of 671, where it was 100): the
  checker proves now that the arm cannot be reached.
- *The harness* (RB7). The compiled runs of slices 2, 3 and 4 make 40,710, 47,112 and
  154,248 allocations, where they made 28,680, 32,506 and 108,342. The same code without
  the storage of given texts makes the old numbers exactly (`51135232033`).

The new lines of the checker and the readers were broken one at a time, 61 breaks
(`51136756856`). Tests saw 49. The other twelve are settled in the tenth commit, eleven
by new tests or by removing the line and one by a reason (oracle, section 16.647).

The kernels of phase 4 were timed on twelve Linux machines, and three forms of `take` on
27 (`experiments/phase_four`). The library's sort was timed with one LLVM on both sides
(`51047519075`, `experiments/collections_review/powersort_native/same_llvm`).

Four things are not shown. The sort of reversed records takes 1.23 times Rust's time on
an EPYC 9V45 (RB38, open). The kernels have not been timed on an Apple M2 since `take`
changed. A fixture of the port with every call written out is still refused at [J6]
(RC60). And generic code is generated for the operations of vectors alone, with no maps,
tasks or cells in it.

### 11.14 Batch 620: the evidence for the port's log and the last kernel on Linux

*22 December 2026.* The port of `beanstalkd` keeps its log small: it removes the files
that no job needs, when it starts and while it runs, and copies jobs out of old ones when
the original does. The sort of reversed records is within 1.2 times Rust on every Linux
machine now, which leaves one case of RB38 open. RB39 is new and open.

Each of the nine commits before this record was tested by itself on hosted Linux
machines, the first five in `51183154165` and the last four in `51197927954`. They pass
1,669, 1,672, 1,674, 1,676, 1,679, 1,679, 1,680, 1,680 and 1,680 tests with 0 failures.
Three faults were found on the way:

- Commits 1 to 4 expected 228 or 238 cases of a fixture that has 240, since that number
  had been put into the fifth. The file with that test, the only thing that changed,
  passed at the four commits in a run of its own (`51187790195`).
- Commits 6 and 7 lacked tests that had been put into the commit after them
  (`51186084894`).
- On macOS a sync of a pipe reports no error (`51186090657`). If a closed file of the log
  were replaced by one, the port would have taken the copies in it for stored, and
  removed the file that a job came from. It syncs ordinary files alone now.

The gate on macOS ran in ten parts on Intel Macs, with 1,680 tests and 0 failures. Three
parts ran on the last tree of the crate (`51197932745`). The other seven, the lints, the
conformance suite and the bridge crate ran before the last correction, which reaches no
test of theirs (`51186090657`).

The twenty campaigns ran on the compiler of this batch (`51183148246`) and are compared
with batch 610's (`51144834530`). All twenty reports are byte for byte the same, without
a finding.

Beside the original, on Linux:

- *Every request.* 200 runs of 160 requests to both servers agree in each answer, in the
  names and sizes of the files and in four counters, with 2,269 copies and 6,129 files
  removed. Each server then starts on the log of the other (oracle, section 16.655). A
  hosted run has 24 of them.
- *The scripts.* The hosted job runs four more of the port's scripts than before:
  `log_real_delete.sh`, `log_alter.sh`, `log_upkeep.sh` and `log_retirement.sh`.

The new lines were broken one at a time. Of 160 breaks of the cleanup at a start, 198 of
the list of jobs and 25 of the rule for walks, those that no test saw are settled in
oracle sections 16.648 to 16.650. Of 131 breaks of the cleanup while the server runs and
of its syncs a case fails for 123, the checker refuses one, and seven cannot matter
(section 16.654). 22 breaks of the C code that syncs (`host/sync.c`) each fail its test.

Four things are not shown. A lookup in a map of 512 texts takes 1.20 to 1.21 times Rust's
time on an EPYC 9V45 (RB38, open). The scan of a large map has two speeds on an Apple M2,
and nobody knows yet what the processor does (RB39, open). No run cuts the power: what a
sync covers is shown by the calls that the server makes, not by a disk that lost what was
not synced. And no measurement compares the speed of the two servers.

### 11.15 Batch 630: the evidence for the text order, the port under load and the scheduler

*23 December 2026.* A lookup in a map of texts is within 1.2 times Rust on every Linux
machine measured, which closes RB38. A shared borrow tells LLVM that nothing writes what
it refers to (RB39), and on an Apple M2 the median of the scan of a large map is within
that limit as well. The port of `beanstalkd` was timed beside the original for the first
time (RA7), and three repairs came of it: its wait, its reads and the compiled
scheduler.

Each of the nine commits before this record was tested by itself on hosted Linux
machines, the first five in `51216380577` and the last four in `51219518286`. They have
1,680, 1,682, 1,682, 1,682, 1,682, 1,683, 1,683, 1,683 and 1,683 tests. All pass at the
first seven, and all but one at the last two. That one holds the storage that the runs
of a generated program ask for, 1,430 requests, which are 1,306 now. The 124 fewer are
the choices of the host between two operations in those runs, counted by a run of its
own (`51226320058`). With the count corrected, its file passes at both commits
(`51226829378`). Nothing else of the crate has changed since. The documents have, and
their tests pass at each of the nine commits in the same run.

The gate on macOS ran in ten parts on Intel Macs (`51219522571`), 1,683 tests. The same
one failed there, and its file passes with the count corrected (`51226829378`). The
lints, the conformance suite and the bridge crate pass.

The twenty campaigns ran on the compiler of this batch (`51218115669`) and are compared
with batch 620's (`51183148246`). Nineteen reports are byte for byte the same. In the
last, one line differs: the compiled runs of slice 4 made 149,204 allocations, where
they made 154,248, since a choice of the host asks for no storage now (oracle, section
16.658). There is no finding.

What changed was broken on purpose, one change at a time, and every break fails a test:

- *The order of two texts:* eight breaks, two of which read past a text (oracle, section
  16.657).
- *The port's wait and its reads:* eleven breaks of the wait and four of the reads.
  Three of the wait were noticed by nothing at first and have tests now.
- *The scheduler:* thirty-two (`51215760399`, `51218030319`). Four were noticed by
  nothing at first and have programs now (oracle, section 16.658).

The scheduler offers the host what it offered before. Besides the tests, 1,600 generated
programs of slices 4 and 5 ran with the first form of its lists (`51213593327`), 517,692
compiled runs that end as the oracle's do.

Times, each in the README of its experiment: four forms of the text comparison on 33
machines (`51190995215`, `51206585306`, `51207474519`), the exit of `ordered_maps` and
`coroutines` on 13 (`51208287689`), map scans on eight (`51186369077`), the port beside
the original (`51207307272`, `51209608130`, `51213600440`) and the task kernels before
and after the scheduler (`51215114294`).

On the Apple M2 the 36 cases of `ordered_maps` were timed with the compiler of the
second commit, and a compile ran beside for a part of it. The slow speed of the scan was
looked for in some 1,800 processes of each compiler (`experiments/phase_four`).

Six things are not shown or stay open. A process in some hundreds still scans a large
map slowly on the M2 (RB39). The task kernels are not timed there since the scheduler
changed. 100 waiting workers take 1.9 to 2.5 times the original's time and 500 watched
tubes 1.3 to 1.4 times (RA7). Its peak memory with 100 connections is 2.3 times the
original's. Runs with one to three tasks take up to 1.16 times as long as before. And a
lookup in 64 texts takes 1.22 times as long as before on a Neoverse-N2, which is 0.89 of
Rust's time.

### 11.16 Batch 640: the evidence for the port's sockets, the ready jobs and the frames of tasks

*24 December 2026.* The port of `beanstalkd` takes at most 1.2 times the original's time in each of eleven
loads and 1.22 times its peak memory with 100 connections, which closes RA7. Its host keeps one set
of sockets with the system, a worker takes a ready job without entering a line, and a compiled task keeps
between its turns only what a later turn needs.

Each of the first eight commits was tested by itself on hosted Linux machines (`51561194150`,
`51561199604`): 1,683, 1,684, 1,685, 1,685, 1,690, 1,690, 1,698 and 1,698 tests, all passing. The lints, the
conformance suite and the comparison with the original server pass at each of them (`51563889194`;
these jobs of the first two runs stopped at once, since a script of theirs was missing on the branch). The
ninth commit changes documents and records of times alone.

The gate on macOS ran in ten parts on Intel Macs at the eighth commit (`51561204940`): 1,698 tests, all
passing, and the lints, the conformance suite and the bridge crate.

The twenty campaigns ran on the compiler of this batch (`51560024738`). All twenty reports are byte for byte
those of batch 630 (`51218115669`), with no finding.

What changed was broken on purpose, one change at a time, and every break fails a test:

- *The port's host:* twenty-nine of the sockets, the waits, the writes, the reads and the heap.
- *A ready job:* eight.
- *The formulas of a scope's end, the frames and the values:* twenty-two (oracle, sections 16.659 and 16.660).

Eight were noticed by nothing at first and have tests now. One of these tests found an error in the new host: a socket
whose peer went while it was watched for nothing stayed in the set. Linux reports such a socket at every
wait, so the server would not have slept until that connection's next operation.

Three other errors of this batch were found before publication. A formula could take all memory, which
a generated program showed (oracle, section 16.659). The first repair of that was unsound, which its property test
showed. And the first form of the frames left out the first write of a parameter, which the port's
smoke test showed.

1,600 generated programs of slices 4 and 5 ran in compiled code, with a pattern in every slot that a turn begins with
(`51248426956`): 505,404 runs that end as the oracle's do.

Times, each in the README of its experiment or in the section of the oracle: the port beside the original
(`51238883744`, `51239288832`, `51245825838`, `51248431236`), its large jobs with and without the rule for the
heap (`51246826095`) and the task kernels before and after (`51557526294`).

On the Apple M2 the maps and the task kernels were timed with this compiler. The 20 cases of the tasks take 0.45
of Rust's time in the mean and at most 0.91. Of the 36 cases of the maps 35 take at most 1.02. The scan
of 32,768 `u32` keys took 6.03 times as long, with the instructions that took 0.60 in batch 630. What that
batch said of RB39, that a process in some hundreds is slow, does not hold in general, and the documents
are corrected.

Four things are not shown or stay open. The cause of the two speeds of that scan is not known (RB39). Large jobs
take up to 1.20 times the original's time, which is at the limit. The port's time outside the kernel is up to 3.9 times
the original's. And the log was written to files in memory; a disk is not measured.

### 11.17 Batch 650: the evidence for the map's finger, long bodies and bounded numbers

*24 December 2026.* Three commits. The scan of a large map has one speed on an Apple M2, which closes RB39. The
port of `beanstalkd` reads a long body once and its job keeps it. And the checker accepts a control that adds to a count under
many conditions, which closes RC64.

Each of the three was tested by itself on hosted Linux machines (`51595487524`, `51610440207`): 1,702, 1,703 and
1,720 tests, all passing, with the lints, the conformance suite and the comparison with the original
server. The gate on macOS ran in ten parts on Intel Macs at the third (`51608820834`): the crate's 1,717 tests, as many as on
Linux, where the count above has three of the settings client beside them, all passing, and the lints, the conformance suite and the
bridge crate. GitHub had no machine for two parts and the lints at first, and for one part twice, so they ran later.

The twenty campaigns ran on the compiler of this batch (`51608816523`), with no finding. Against
the reports of batch 640 (`51560024738`) only the line that counts the search differs, in nineteen of the twenty: 0.14 % more
nodes in all.

The checkers before and after the third commit were run on every program of the repository (`51604841290`). Each of
the 1,137 verdicts and messages is what it was, with 0.04 % more nodes and 22,955 certificates more, those of the bounds.

What changed was broken on purpose, one change at a time:

- *The long bodies:* forty faults (`51585568154`). Thirty-nine were noticed in that run, and the last, a body that ends in the
  wrong byte before its line feed, by a case that was added for it.
- *The bounds, their proofs and the nearest refutation:* 33 faults (`51604837399`), each noticed. Three were not by
  the first tests and have one since. One of these let the checker accept a wrong program (oracle, section 16.662).

Four errors of this batch were found before publication, each by a test or a run made for the purpose. A case for the long bodies had
a number that 32 bits do not have. A draft of the long bodies changed how much the host is asked for, which scripts of
five programs showed. The bounds were facts without a proof (oracle, section 16.662). And seven of the first tests of the bounds
expected the wrong name of a rule, so that a first run of planted faults (`51590265046`) showed nothing.

Times: the exit's case on the M2 (`experiments/phase_four`), the maps on nine Linux machines (`51579660873`) and
the port's large jobs beside the original (`51585006942`; `experiments/queue_server`).

Three things are not shown or stay open. The other seven kernels of the exit were not timed again on the M2: the
compiler emits the same code for them as in batch 640. Of the loads of the port `single`, `window`, `clients` and `large` were timed. RC60 stays as it was, at 62
million nodes.

### 11.18 Batch 660: the evidence for programs with every call written out

*24 December 2026.* One commit. The checker accepts a fixture of the port with every call written out in its place,
which closes RC60 and leaves RS1 as the only open finding.

The commit was tested on hosted Linux machines (`51645186845`): 1,732 tests, all passing, with the lints, the
conformance suite and the comparison with the original server. That run also checks the fixture written out, in a
release build. The gate on macOS ran in ten parts on Intel Macs (`51642444530`): the crate's 1,726 tests that there were
then, all passing, and the lints, the conformance suite and the bridge crate. The compiler is the one of the commit.
Three unit tests are newer and two were made stricter; they ran on Linux and on an arm64 Mac.

The twenty campaigns ran on the same compiler (`51642444581`), with no finding. Against the reports of batch 650
(`51608816523`) only the line that counts the search differs, in nineteen of the twenty: 44 % fewer nodes in all,
between 27 and 62 % in each.

The checkers before and after ran on all 1,137 programs of the repository (`51640802299`). Each verdict and each count
of certificates is what it was, with 54 % fewer nodes. Two refusals name another number in their counterexample.

What changed was broken on purpose, one change at a time: 26 faults (`51644149378`, `51645121991`), each noticed. Four
were not by the first tests (`51640790726`) and one not by the second, and each has a test since. With one of the four a
model answered for a term that it does not know. The others cost only work.

An error of the first form was found before publication by a test of RC44, and is told in section 16.663 of the oracle.
Reading the change once more found a solver of the tests whose facts are exchanged, where models could have been kept
past them. No answer was wrong, and the models go with the facts now.

Not shown: how much time the checker takes on a machine of its own. The machines were shared, so the work is given as
counts.

### 11.19 Batch 670: the evidence for bounds on a kind

*24 December 2026.* Ten commits with this one. A type parameter and an associated type take the bound `copy` or `drop`,
by the [proposal](kind-bounds-proposal.md) that the author accepted that day. That closes RS1, the last open finding.
The batch also closes RS73 and records the author's acceptance of phase 5.

Each commit that changes the crate was tested on its own on hosted Linux machines, with the lints, the conformance suite and
the comparison with the original server. No test failed:

| Commit | Run | Tests |
| --- | --- | ---: |
| The bounds | `51662645919` | 1,744 |
| Names of imported generic declarations in messages (RS73) | `51663527223` | 1,745 |
| Promises of a bounded parameter in generic code | `51663530991` | 1,748 |
| The generator writes bounds | `51665697466` | 1,751 |
| Three cases more in the tests of the bounds, and the heap study | `51673460888` | 1,751 |
| A second copy of the clone rule removed | `51673815896` | 1,751 |

Each number counts three tests of a helper crate. The gate on macOS ran in ten parts on Intel Macs at the fourth of these
commits (`51665697615`): the crate's 1,748 tests, as many as on Linux, all passing, and the lints, the conformance suite and
the bridge crate. What the tests gained after it ran on Linux and on an arm64 Mac. The page of the workbench builds
(`51665697543`).

The twenty campaigns ran on the same commit (`51665697500`), with no finding. Against the reports of batch 660
(`51642444581`) eighteen are the same to the letter. The two others have generic programs, and differ in what is said of
those alone: 626 of the 1,259 programs of 10,000 seeds name a kind in their bound now, and all 45,352 runs give what the
model says. The commit after it that changes the compiler removes a function that no part of the compiler called.

**Planted faults.** What was built was broken on purpose, one change at a time: 45 faults (`51665697529`). 41 were noticed.
Three were not, for want of a test: a map that holds nothing, a `copy variant` taken for `drop`, and a kind read before a
dot, where `drop` is the name of an import. Each has a test now, which was seen to notice it. The fourth was in a second copy
of the clone rule that only a test asked. It is gone.

The generated programs notice a wrong kind of the type that stands for a parameter now, in each of the seven ways
that were tried. Section 16.645 of the oracle had to say that they did not.

**The heap.** With the bound, the heap of the library can hold its moving item in a name. Written so it takes 0.37 to 0.99 of
the time that it takes by exchanges, on eight hosted machines of four processors, but for one case on one machine (1.05;
`51665960463`, [the study](../../experiments/collections_review/job_queue/README.md)). The library is unchanged. Whether its
heap takes `copy` items alone is a question for the author.

Not shown: the time was not measured on Apple's processors with this heap in Villanelle.

### 11.20 Batch 680: the evidence for policies of controls without tasks

*25 December 2026.* Twenty-one commits with this one. Phase 6 begins. The author accepted its [form](behavior-proposal.md) that day, and
steps 1 and 2 of its order of work are done: the rules are written, and a policy that is required of a control without tasks is read
from both forms of the text, held by the oracle, checked, and certified. The library's heap takes `copy` items alone and holds the
one that moves, also by the author's choice of that day.

Each commit that changes the crate was tested on its own on hosted Linux machines, with the lints, the conformance suite and
the comparison with the original server. No test failed:

| Commit | Run | Tests |
| --- | --- | ---: |
| The library's heap holds the item that moves | `51756651511` | 1,752 |
| Policies in the core text form | `51758520590` | 1,763 |
| Policies in Rails | `51759973271` | 1,773 |
| The oracle holds policies | `51776774440` | 1,798 |
| Two cases more in its tests | `51779158388` | 1,798 |
| The checker's rules without tasks | `51805401088` | 1,839 |
| Five cases more in its tests | `51807973083` | 1,842 |
| The certificate of a policy | `51817000662` | 1,850 |
| Policies on generated programs | `51817886658` | 1,852 |
| What a silent task enters is named in the table | `51818899631` | 1,856 |
| The campaign weakens by effects and instances | `51819306356` | 1,857 |
| The figures of the campaign, and a task that nothing waits for | `51823718960` | 1,858 |
| `top` and `retains` are names in the core text (RS74) | `51844624641` | 1,859 |
| The condition of a captured alternative | `51844627545` | 1,861 |
| The host faults in the campaign of policies | `51844630366` | 1,862 |
| A control with 48 decisions | `51844621752` | 1,865 |
| A host that breaks a contract is a finding of the campaign | `51849671554` | 1,865 |

The other three change documents and a study alone. Each number counts three tests of a helper crate. The gate on macOS ran in
ten parts on Intel Macs at the commit of the control with 48 decisions (`51844644558`): the crate's 1,862 tests, as many as on Linux,
all passing, and the lints, the conformance suite and the bridge crate. The commit after it changes the campaign of policies alone. The page of the workbench
builds, and the four tests of its bridge crate pass (`51844647222`, before the last of these commits).

The twenty campaigns ran on the same commit (`51844641776`), with no finding. All twenty reports are the same to the letter as those of
batch 670 (`51665697500`), as they have to be: their programs have no policy, and only a program with one has anything new in its
check.

**Policies on generated programs.** `vn2 fuzz --policies` tried 23,114 policies on the programs of the seeds 1 to 1,000 of each slice, in 1,788,830 runs of the
oracle, 5,311 of them with a fault of the host (`51849674873`), and had no finding. The checker refused each of the 9,454 that a first run
breaks, and no further run broke one of the 11,186 that it accepted. It refused 2,118 more that no first run breaks: 334 of them are broken by a further
run, and why it refuses others, a sample shows (oracle, section 16.675). 356 were refused for a task. Of the policies weakened until the
runs keep them it accepted 2,309 and refused 333.

**Planted faults.** What was built was broken on purpose, one change at a time. How many were noticed, and what became of the others,
is in the section of the oracle that is named:

| Part | Faults | Noticed at once | Section |
| --- | ---: | ---: | --- |
| The heap | 79 | 79 | 16.666 |
| The reader of the core text | 53 | 46 | 16.667 |
| The reader of Rails | 50 | 50 | 16.668 |
| The oracle | 69 | 66 | 16.669 |
| The checker's rules | 85 | 77 | 16.670 |
| The certificate and its kernel | 165 | 149 | 16.671 |
| What came last: the captures, the host that faults, the two names | 15 | 14 | 16.673, 16.674 |

No fault in the search of the checker led to the acceptance of a policy that has to be refused: the kernel refused its table each time.
Faults in the question that the kernel is given can, and the tests by hand show them: two of the last fifteen gave a captured outcome a
fact that does not hold.
The fault that was not noticed of the last fifteen (`51844633008`) was a host that faults where the operation may not. A run that the host's own
mistake ends was the same with a policy and without it. It is a finding of the campaign now, and all four tests of
`v2/tests/generated_policies.rs` were seen to notice that fault.

**The time of a policy.** Measured on three hosted machines (`51844635972`), the whole command in turns with and without the policy, medians of twelve.
In the server of the port, a policy over the 227 bodies below `client.kick` takes 1.07 to 1.08 of the time without one (3.0 seconds to 3.2 on
the two faster machines). The controls with 48 decisions take 9 to 21 milliseconds without a policy and 35 to 144 with it. With 96 decisions
they take 40 to 94 milliseconds and 159 to 965. So where a question is asked after each decision the time grows by 6 to 8 times
for twice the decisions, and the nodes by 4 ([oracle](oracle.md), section 16.675). The cause of the difference was not looked for.

**Found on the way.** RS74 is closed. RG23 is open: the host of the generated programs never faulted, so no campaign but the one of
policies has a run in which an operation of the host faults. An error of the certificate's first version refused a policy that
holds where a silent body begins a task, and is repaired. No finding is of an accepted policy that a run breaks.

**Not shown.** Policies of tasks and of resources have rules on paper alone. Of the seven policies written by hand for two programs of
the repository, three are checked, and the exit of phase 6 asks for three that are enforced in the application. Whether the skeleton
that the kernel is given is the right one for a program is outside the kernel, as the query of an entailment is ([V4]). The
comparison with the oracle speaks for it, on the programs by hand and on generated ones.

### 11.21 Batch 690: the evidence for policies of controls with tasks

*26 December 2026.* Eight commits with this one. Step 3 of the order of work of phase 6 is done: a policy can be required of a control with
tasks, and four policies stand in the two applications. RG23 is closed.

Each commit that changes the crate was tested on its own on hosted Linux machines, with the lints, the conformance suite and
the comparison with the original server. No test failed:

| Commit | Run | Tests |
| --- | --- | ---: |
| The host faults in every campaign (RG23) | `51868470087` | 1,867 |
| The rule for tasks ([PL5]) | `51868472875` | 1,885 |
| Policies 3 and 4 on the real programs | `51871983686` | 1,888 |
| A refusal names the turns that it needs | `51871980817` | 1,890 |
| The certificates that the kernel refused (RC65) | `51871977884` | 1,892 |
| Four policies in the two applications | `51872692768` | 1,893 |
| The fault of a member at a boundary, held by a test | `51876756649` | 1,893 |

Each number counts three tests of a helper crate. This commit changes documents alone. The gate on macOS ran on Intel Macs at the last of these commits (`51876761906`): the
crate's 1,890 tests, as many as on Linux, all passing, and the lints, the conformance suite and the four tests of the bridge crate. The page of the
workbench builds (`51876766496`).

The twenty campaigns ran at the first commit (`51865523443`) and at the last of these (`51876759315`), with no finding, and all twenty reports are the same to the letter.
The first commit changes what they try: 36,531 runs of the oracle and 1,092 of compiled code have a fault of the host now, and none had one before (oracle, section 16.676).

**The rule was wrong on paper.** [PL5] was read again before it was built, and would have let four kinds of programs through that a run breaks (oracle, section
16.677). Each has a test, whose program is run in every way that its host can answer and its tasks can take turns, up to fourteen choices.

**Policies on generated programs.** `vn2 fuzz --policies` tried 26,151 policies on the seeds 1 to 1,000 of each slice, in 1,930,849 runs (`51871972091`), and had no finding. The
checker refused each of the 11,179 that a first run breaks, and no further run broke one of the 11,414 that it accepted, 2,853 of them with a task. It refused 3,558 more, 538 of which a
further run breaks. A sample says why it refuses others (oracle, section 16.682).

**Planted faults.** 47 in the rule for tasks (`51868475841`): 41 were noticed. One changes no verdict, since the next question leaves out the same histories, and one is noticed since refusals name their turns. The other four have tests
since. 19 in the commits after it, with those four and that one again (`51871974910`): 18 were noticed. The test written for the last passed with the fault in place. It was written anew, and seen to fail with
it. No planted fault in the search made the checker accept a program that the tests say has to be refused. Five faults in the question that the kernel is given did (which
sets are there, whose members fault, whether an operand faults or a boundary is `async`), and the tests noticed each.

**Found on the way.** RC65, found and closed: the kernel refused the certificates of some policies that hold (section 5). The first campaign after the rule for tasks had twelve findings of
it (`51868479271`), and the same seeds have none now. The rule for tasks had brought it, so no published version had it.

**The time of a policy.** Counted, not timed. Policy 4 on the server of the port adds 90 theory checks to 24,971 (oracle, section 16.678).

**Not shown.** Policies of resources have rules on paper alone, and policies 2 and 5 of the page wait for them. The settings server has two of the three policies that are written for it.
Members of a set are not counted, so some policies that hold are refused (section 7.9 of the core). Of the sampled refusals that need a turn, those of twelve
programs are not explained.

### 11.22 Batch 700: the evidence for the policies of resources

*26 December 2026.* Twelve commits with this one. A type of resource can keep a policy ([PL7]): it is read, run, checked and certified, and each connection of the port keeps one. That is step 4 of the order of
work of phase 6 but for the policy of the settings server, which waits for a question to the author. The settings server cannot lend a connection exclusively that a boundary retains ([the page](policies.md), policy 2).

Each commit that changes the crate was tested on its own on hosted Linux machines, with the lints, the conformance suite and
the comparison with the original server. No test failed:

| Commit | Run | Tests |
| --- | --- | ---: |
| The rule, written anew against the semantics | `51893677541` | 1,898 |
| The search | `51901286218` | 1,912 |
| The certificate and the kernel | `51896860010` | 1,932 |
| Two more parts of the kernel's rule, held by tests | `51901289131` | 1,932 |
| No step where the entry ends | `51920192931` | 1,933 |
| Where a program begins | `51920199465` | 1,933 |
| The campaign | `51921796607` | 1,935 |
| A refusal names the states of stores that it needs | `51946801803` | 1,936 |
| Policy 5 in the port | `51992137898` | 1,937 |
| More of the rule in the campaign | `51994412063` | 1,937 |
| A program for each part of a flow | `51996328226` | 1,945 |

Each number counts three tests of a helper crate. The third run is that of a commit with the same files. This commit changes documents alone. The gate on macOS ran on Intel Macs at the last of these commits (`51996331351`): the
crate's 1,942 tests, as many as on Linux, all passing, and the lints, the conformance suite and the four tests of the bridge crate. The page of the workbench builds (`51996383934`).

Policy 5 was committed once before and failed: six C tests of the port's host lent the connection by the pointer of the old header (`51948402414`). That commit is not on `main`.

The twenty campaigns ran at the commit that changes the generator last (`51994418293`), with no finding, and all twenty reports are the same to the letter as at batch 690. They draw no policies.

**The rule was wrong on paper again.** [PL7] was read against the semantics before it was built, and would have let programs through that a run breaks. A fault or a stop finds a link that is lent between two steps. A host that
is given a link can give another one back. A control can store what it is given and end after that. Core section 7.9 has the rule that was built, and `policy_resources.rs` the programs.

**Policies on generated programs.** `vn2 fuzz --policies` tried 29,575 policies that a type of resource keeps, on the seeds 1 to 1,000 of each slice, in 3,233,149 runs (`51994415228`), and had no finding. 23,268 of them are for 4,000 programs
that are made of what can be done with a link. The checker refused each of the 11,672 that a first run breaks, and no further run broke one of the 8,983 that it accepted. It refused 8,920 more, and a further run breaks 3,278 of
these. The generator had changed after a first campaign (`51921802124`), which had no finding either. What the reports say of the policies of controls is what they said at batch 690.

**Found on the way.** The campaign found that the checker accepted a program that a run breaks: a boundary that nothing supervises counted as a caller, so a control that it alone names was not looked at. The search and the kernel had
the same mistake. A decision that takes a box apart made the checker panic. Neither was ever on `main` (oracle, section 16.687). The oracle took a step of a policy where the entry ended. That one was published with batch 680, and is repaired (section 16.686).
It could call a run stuck that is not, for a policy that a resource keeps. The checker refused every such program then, since it had no rule for one.

**Planted faults.** 124 in the flows of the bodies, which the kernel takes from the search, and in what the search and the kernel have alike. Tests and campaign had noticed 84, four of them since the kernel refused the flow. Four of the other 40 let nothing through. The
other 36 have a program each now, and the tests notice each of them (`51993457335`, `51994220276`; oracle, section 16.692). The campaign notices less: with 240 seeds of each slice and the new generator it finds a broken
policy under 69 of the 118 (`51993878214`). For 18 of the others its reports do not change at all. Five that the former generator found with 120 seeds are among those that it misses. So these parts of the rule rest on the tests.

**The time of a policy.** Counted, not timed. Policy 5 on the server of the port adds 685 theory checks to 25,064 (oracle, section 16.690).

**Not shown.** The flows are not checked by the kernel, so a mistake in them is for the tests and the campaign to find. All stores of a program have one set of states, so some policies that hold are refused: of 35 programs with a
refusal that no run broke, 23 have the link out of a store (oracle, section 16.688). Policy 2 of the page does not stand in the settings server. Of the exit of phase 6, that third policy there and the CI gate are missing.

### 11.23 Batch 710: the evidence for the third policy of the settings server

*27 December 2026.* Five commits with this one. A parameter of a named boundary can be marked `~` ([W4], [G12]), as the author chose on 26 December, and with it policy 2 of [the page](policies.md) stands in the
settings server. Three policies are enforced there now, which is one of the four conditions of the exit of phase 6. That exit is not met: the gate that reports a change of behavior is missing.

Each commit that changes the crate was tested on its own on hosted Linux machines, with the lints, the conformance suite and the comparison with the original server. No test failed:

| Commit | Run | Tests |
| --- | --- | ---: |
| The mark | `52013038578` | 1,958 |
| A resource that is assigned to a parameter | `52030048211` | 1,959 |
| The generators | `52032731698` | 1,960 |
| Policy 2 in the settings server | `52032734536` | 1,961 |

Each number counts three tests of a helper crate. This commit changes documents alone. The gate on macOS ran on Intel Macs at the last of these commits (`52032746423`): 1,962 tests with the four of the bridge crate, all
passing. The page of the workbench builds (`52032748742`).

**Found by the campaign.** With marks in generated programs, the campaign of policies had findings at once (`52013064964`): the work of a boundary assigned another resource to the parameter that it retains, and the kernel refused the
certificate. The search had not begun the contingency in the states of that resource. The kernel refused each such certificate, so no program was accepted that a run breaks, and the mark was never on `main` without the repair (oracle,
section 16.694). The tests that were written by hand for the mark had not asked for a policy.

**Campaigns.** Both ran on the compiler of the commit that changes the generator last, with no finding. Of the twenty, nineteen have the reports of batch 690 to the letter, and the wide one of slice 5 has other programs (`52031959233`). The one of policies
tried 29,791 policies that a type of resource keeps, in 3,265,101 runs (`52031989463`). The checker refused each of the 11,746 that a first run breaks, and no further run broke one of the 9,159 that it accepted.

**Planted faults.** Ten in the code of the mark and nine in the repair, one at a time. The tests notice each (`52013488549`, `52029187121`).

**Failed on the way.** A first line of these commits is not on `main`. Its generator marked boundaries of the slices 2 to 5 in place and changed programs that explained mutants are of and that ten tests hold (`52013041324`). In
the first version that stands, 4 of 129 generated contingencies did anything to a marked parameter, so their bodies were made longer.

**Not shown.** The samples of explained mutants have no program with a mark (oracle, section 16.695). No statement of the settings server can fault, so its contingency has no history, and policy 2 says nothing of it until one can. A test
plants a fault there.

## 12. The exit of phase 5

**The author accepted the exit on 24 December 2026.** The rest of this section was
written on 22 December 2026, when every condition was met.

The [plan](../redesign-plan.md) ends phase 5 with one sentence:
"the collection library is rewritten idiomatically, its stable sort within 1.2× of
the same algorithm written in Rust, with the gap to Rust's own sort recorded; the
phase 8 application compiles". It also asks that each feature land "with its core
rule, oracle semantics, and a statement of how precisely phase 6 can analyze it".
This section takes the two sentences apart.

### 12.1 The conditions

| Condition | State | Evidence |
| --- | --- | --- |
| The library is rewritten idiomatically | Met | The eight modules of the paper corpus are public in `v2/library`. They walk with `∀`, take values from decisions, lend slices, and move elements by `swap` and `slide`. No arm is a filler. Three loops remain that a walk could not write: `partition` gives back the elements that it has not reached, and the ordered search and the sort do not go one element at a time. The six original clients run against the modules in both semantics and in compiled code (`corpus::the_eight_standard_collections_run_the_original_six_clients`). |
| Its sort is within 1.2× of the same algorithm in Rust | Met | [`same_llvm`](../../experiments/collections_review/powersort_native/same_llvm/README.md): with Rust's LLVM on both sides none of 2,592 ratios is over 1.2 (six machines, four places of the code, 108 workloads; the worst 1.162). Through the machines' own Clang 15 and 18 it is 3 of 2,592, all on one machine with Clang 15 at one place (the worst 1.259). |
| The gap to Rust's own sort is recorded | Met | [`merge_rule`](../../experiments/collections_review/powersort_native/merge_rule/README.md) has the time against `slice::sort_by` by pattern and machine. |
| The phase 8 application compiles | Met | The port of `beanstalkd` runs as a server with its log on disk and passes 62 of the original's 63 cases (section 11.11). |
| Each feature has its core rule, its semantics in the oracle and its statement for phase 6 | Met | Section 12.2, and [what phase 6 can know](analysis.md). |
| The three workarounds that phase 1 was accepted with "until phase 5" are gone ([README](README.md), Acceptance) | Met | Section 12.3. |

### 12.2 The features

One row for each form of [the page for phase 6](analysis.md). A test in the third
column runs the form in the oracle and in the erased semantics. One in the fourth
holds that the checker refuses a misuse of it, and one in the fifth compares compiled
code with the oracle. The last column has constructs that the campaigns of slice 5
must reach, or the test that counts them. `v2/tests/phase_five_exit.rs` reads this
table: each test stands in the suite named before it, each clause in the
specification, each construct in the generator's lists, and the forms are those of the
page.

| Form | Rules | Runs | Refused | Compiled | Generated |
| --- | --- | --- | --- | --- | --- |
| Numbers | [E-Limit], [E-Convert], [E-Arith], [E-Float] | `conformance::slice_one_conforms` | `checker::a_conversion_fits_its_target_type_unless_every_value_does_e_convert_p5_i6`, `checker::a_float_is_opaque_and_its_comparisons_are_symbols_e_float_i6`, `checked_conditions::both_alternatives_say_what_the_result_is_rc62` | `backend::conversions_run_in_compiled_code_as_in_the_oracle_e_convert`, `backend::total_operators_run_in_compiled_code_as_in_the_oracle_e_arith`, `backend::floats_run_in_compiled_code_as_in_the_oracle_e_float` | `limit-min`, `convert-narrowing`, `wrap-mul`, `sat-mul`, `float-arith` |
| Functions | [E-Fn] | `surface::surface_files_run_and_agree_with_erased_semantics` | `surface::every_surface_clause_of_slice_one_accepts_and_rejects` | `backend::native_backend_agrees_with_oracle_and_erased_on_rails_and_core_programs` | `function`, `function-where`, `expr-call` |
| Loops | [E-Loop], [E-Leave], [E-Again] | `conformance::slice_one_conforms` | `checker::every_stuck_mutation_and_dropped_invariant_is_rejected_by_the_checker` | `backend::native_backend_agrees_with_oracle_and_erased_on_rails_and_core_programs` | `loop`, `loop-invariant`, `leave-payload` |
| Calls and recursion | [E-Call] | `conformance::a_deep_recursion_runs_in_time_linear_in_its_depth` | `checker::a_recursive_call_is_checked_against_the_contract_of_its_callee_e_call_p3_p4` | `backend::recursion_runs_in_compiled_code_as_in_the_oracle_e_call` | `recursive-call` |
| Closures | [W14], [W15], [U27] | `closures::callable_parameters_run_as_their_closed_instances_w14_w15` | `closures::each_obligation_of_a_callable_parameter_is_refused_where_a_run_is_stuck` | `closures::callable_parameters_run_in_compiled_code_as_the_oracle_runs_them_w14_w15` | `lambda-capture`, `function-operand`, `control-operand` |
| Boxes | [E-Box] | `slice2::slice_two_core_conforms_and_matches_erased` | `checker_slice2::a_box_is_the_value_it_holds_for_the_facts_and_the_loans_e_box` | `backend_slice2::boxes_run_in_compiled_code_as_the_oracle_runs_them_e_box` | `box-build`, `boxed-self-field` |
| Views and iteration | [E-Slice], [T4], [U10], [U25] | `slices::a_slice_is_a_borrow_of_a_range_of_the_vector_e_slice`, `slices::each_form_of_for_each_reads_checks_and_runs_as_the_core_u10`, `iterators::a_walk_of_an_iterator_lends_a_hidden_copy_of_it_to_next_each_round_u10` | `slices::the_checker_refuses_a_slice_exactly_where_a_run_is_stuck_p5_l3`, `slices::the_checker_refuses_a_form_of_for_each_exactly_where_a_run_is_stuck_u10`, `iterators::the_checker_refuses_a_walk_of_an_iterator_exactly_where_a_run_is_stuck_o2_l3` | `slices::compiled_code_runs_a_slice_as_its_data_and_length_rb23`, `slices::the_forms_of_for_each_run_in_compiled_code_as_in_the_oracle_u10`, `iterators::walks_of_iterators_run_in_compiled_code_as_in_the_oracle_u10` | `slice`, `view-construction`, `view-field-read` |
| Decisions that give a value, conditionals, selects | [E-Cond], [E-Select], [U6], [U26] | `slice2::slice_two_surface_files_run_format_and_match_erased` | `checker::a_conditional_owes_each_branch_only_under_its_condition_e_cond_p5_i14`, `checker::a_select_owes_both_branches_wherever_it_is_evaluated_e_select_p7` | `backend::conditionals_run_in_compiled_code_as_in_the_oracle_e_cond`, `backend::selects_run_in_compiled_code_as_in_the_oracle_e_select`, `backend_slice2::decisions_that_give_a_value_run_in_compiled_code_as_the_oracle_runs_them_u26` | `conditional`, `select` |
| Equality of data | [E-Compare] | `slice2::slice_two_core_conforms_and_matches_erased` | `checker_slice2::a_test_of_equality_on_structs_and_variants_gives_its_facts_e_compare_a4_a5` | `backend_slice2::slice_two_surface_programs_agree_across_oracle_erased_expanded_and_native` | `compare-string`, `compare-struct`, `compare-variant` |
| `swap`, `slide` and the other collection operations | [E-Call] | `collection_swap::the_two_swap_outcomes_preserve_length_and_observe_the_owned_elements`, `collection_slide::the_two_slide_outcomes_preserve_length_and_move_the_owned_elements` | `collection_swap::using_an_old_element_loan_after_swap_is_stuck_and_rejected`, `collection_slide::an_impossible_alternative_needs_the_bounds_proved` | `collection_swap_native::a_fault_releases_each_swapped_resource_once_in_its_new_position`, `collection_slide_native::a_fault_releases_each_moved_resource_once_in_its_new_position` | `swap`, `slide`, `split-off`, `append` |
| Text | [E-Text], [E-Bytes], [E-AsText], [A3] | `byte_views::a_byte_view_reads_the_bytes_of_a_text_e_bytes`, `as_text::bytes_are_read_as_text_where_they_are_well_formed_e_as_text`, `iterators::text_walks_yield_scalar_values_and_their_byte_positions_u10` | `byte_views::the_checker_refuses_a_byte_view_exactly_where_a_run_is_stuck_p5_l3`, `as_text::the_checker_refuses_as_text_exactly_where_a_run_is_stuck_p5_l3_p1`, `string_literal_facts::a_text_range_of_a_literal_at_numerals_is_proved_a3_p5` | `byte_views::compiled_code_reads_the_bytes_of_a_text_where_they_are`, `as_text::compiled_code_reads_bytes_as_text_where_they_lie`, `iterators::text_walks_agree_in_native_code_at_both_widths_u10` | `text-join`, `byte-view`, `as-text`, `first-scalar` |
| Cells | [E-Cell], [E-Open], [B6], [W16] | `cells::an_opening_borrows_the_contents_of_a_cell_e_cell_e_open_b6` | `cell_rules::the_clause_file_is_refused_exactly_where_a_run_is_stuck` | `cells_native::the_runs_of_the_clause_file_that_end_agree_in_compiled_code` | `cell-made`, `cell-opened`, `spawn-borrowed-cell` |
| Promises and futures | [E-Promise], [E-Give], [E-Abandon], [E-Take], [E-Rest], [TK8] | `promises::a_link_has_two_ends_e_promise_e_give_e_abandon_e_take_e_rest` | `promise_rules::the_clause_file_is_refused_exactly_where_a_run_is_stuck` | `promises_native::the_runs_of_the_clause_file_that_end_agree_in_compiled_code` | `promise-made`, `promise-given`, `promise-abandoned`, `promise-taken` |
| `await first` | [E-First], [W18], [TK9], [U28] | `first::the_first_of_several_awaits_completes_e_first` | `first_rules::the_clause_file_is_refused_exactly_where_a_run_is_stuck` | `first_native::the_runs_of_the_clause_file_agree` | `first-host`, `first-take`, `first-next` |
| Generic code | [T1a], [U24] | `generics::generic_declarations_run_as_their_instances_u24` | `generics::each_generic_declaration_is_checked_once_as_its_abstract_instance_t1a` | `corpus::the_library_runs_natively_as_the_oracle_does_phase_4` | `generated_generics::generated_generic_code_reaches_every_step` |

### 12.3 The three workarounds

Phase 1 was accepted with three limits of the [corpus](corpus.md) (section 6.2) left as
workarounds until phase 5.

- **O1**, a vector consumed one element at a time: `∀ x ∈ ▾v` ([U10], 10 December).
- **O2**, the one result of an operation with one alternative: `all := join(a, b)`
  ([U6], 9 December).
- **O5**, an empty vector whose elements may hold obligations: it was thought to need
  an operation of its own. `Δ take(▾v): item → ⊥ │ empty` disposes of it. The
  contract of `take` says `len(v) = 0` on `empty` and more on `item`, so the first arm
  is proved away where the program knows that `v` is empty, and `empty` binds nothing.
  `v2/tests/slice2_surface/empty_vectors.rails` has it for a resource and in generic
  code. Without the precondition the checker refuses the arm and a run is stuck; with
  the `take` left out it refuses the end of the scope
  (`phase_five_exit::an_empty_vector_of_obligations_is_consumed_by_take_o5`).

### 12.4 What the exit does not ask, and is open

- **RS1**, closed on 24 December 2026. A type parameter took no bound on its kind. Generic
  code therefore moved an item where code for one `copy` type would copy it. The author
  accepted the [proposal](kind-bounds-proposal.md) of two bounds, `copy` and `drop`, that
  day, and the language has both ([U29] of the surface, oracle section 16.664).
- **The heap of the library**, decided on 25 December 2026. By exchanges it took up to 2.7
  times the time of a heap for one type, on x86-64. The author chose that it takes `copy`
  items alone. It holds the moving item now and takes up to 1.2 times (oracle section 16.666,
  [the study](../../experiments/collections_review/job_queue/README.md)).
- **Questions for the author:** proposals 1A and 1B of
  [the comparison](rattle-proposals.md), which are to be asked when the work on them is
  scheduled.
