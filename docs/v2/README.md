# Villanelle v2 design

Phase 1 of the [redesign plan](../redesign-plan.md): the design on paper. The
author accepted it on 20 November 2026, and the documents here are the working
specification of v2 ([Acceptance](#acceptance)). An implementation is in
progress in the crate `v2/`. What it is verified to do, and what it is not, is
in the [review](review.md) of 23 November 2026.

v1, the language and compiler at 0.306, is described by the
[language reference](../language-reference.md) and stays as it is.

| Document | Deliverable | State |
| --- | --- | --- |
| [Core calculus](core.md) | The core language, its instrumented semantics, the checker's judgments, and the claims to test and mechanize | Draft 2, accepted. The synchronous language has two reviews folded in. Tasks and named boundaries were read by the combined review, which found four programs that the task rules accepted and the semantics left stuck, and no checking rule for named boundaries; the implementation of slice 4 folded three further repairs into `[W11]`, `[E-AwaitHost]`, `[TK6]` and `[I10]` (`core.md` section 12). The independent second review of the task rules ([task-review.md](task-review.md), 23 November 2026) found them right and four further defects, which the rules answer since 24 November 2026; RT1 and RT3 by the author's choices. Records the decisions on Q1 to Q5, Q18, RT1 and RT3, on RP1 to RP3 (the promise, 15 December 2026), and on RF1 and RF2 (`await first`, 16 December 2026). |
| [Fact logic](facts.md) | The interpreted fragment behind `⊨`, the decision procedure, certificates, counterexamples, worked examples | Draft 1, accepted; two reviews folded in. Records the decisions on Q6 to Q10. The corpus added the length of a vector literal. |
| [What phase 6 can know](analysis.md) | For each form of phase 5, the events it adds to a trace, the histories that the facts leave out, and what stays open | Written 22 December 2026. What it says of facts is held by programs; what it says of traces is an argument, since no code of phase 6 exists. |
| [Reference model](references.md) | Second-class borrows and views: the model, 36 worked examples in Rails and core form with verdicts, the tag semantics on an example | Draft 1, accepted; one review folded in, which found the 36 verdicts to agree with their clauses. Records the decisions on Q16 and Q17. |
| [Surface](surface.md) | The Rails grammar, layout, and the elaboration into the core, including the acknowledgement rule and outcome groups | Draft 1, accepted, with the task forms of the core's draft 2 and the forms the corpus needed (traits, named boundaries, `copy` types); one review folded in. Records the decisions on Q11 to Q15 and Q19. Since 22 December 2026 a name means the declaration of the file that writes it, in every position ([review](review.md), section 8, RS27 to RS67). |
| [Corpus on paper](corpus.md) | The settings application, the eight collection modules and three new programs, rewritten by hand, with counts and findings | Draft 1, accepted; checked by hand and read by one review, which found no error in the programs. Library 476 to 231 lines, application 635 to 304, no filler arm; thirteen gaps repaired in the other documents, thirteen limits left open. |
| [Oracle](oracle.md) | Phases 2 to 5: the crate `v2/` with its conformance suite. The instrumented and the erased semantics, the Rails reader, elaborator and formatter, the certificate-producing checker, call expansion (Theorem 4) and the typed LLVM IR and C ABI backend | The record of the implementation, one section for each checkpoint. The exits of phases 2 and 3 are met for the four slices, phase 4 is met on an Apple M2, and on Linux but for one case on one processor (RB38), and every condition of the exit of phase 5 is met and waits for the author ([review](review.md), sections 3 and 12). |
| [Review](review.md) | What the implementation is verified to do, each finding against it with its reproduction, what each slice still owes, the exit of phase 5, and the course | Of 23 November 2026, and kept up since: it governs every statement about the state of v2. Its section 9 has a row for each finding. None is open. |
| [Second review of the task rules](task-review.md) | An independent reading of the task rules of the core and the fact logic against the semantics, with probes of the oracle of slice 4 | 23 November 2026. Four findings, RT1 to RT4, open for slice 4; the repairs of 22 November hold up. |
| [Sharing between tasks: a proposal](sharing-proposal.md) | What the port of `beanstalkd` needed of tasks and the language lacked, a proposal in three parts (a cell opened between awaits, a promise, `await first`) and its alternatives | Written 14 December 2026 at the author's request, who accepted the recommendation of each part the same day. All three are in the core and in the crate from the readers to compiled code and the generator since 17 December (core, section 11, with the author's answers; oracle, sections 16.220 to 16.242). |
| [Queue protocol](../../v2/applications/beanstalkd/README.md) | The port of `beanstalkd`. Its server on loopback or a Unix socket has named tubes and keeps its jobs in memory or in a log on disk; it passes 62 of the 63 cases of the original's `testserv.c` (oracle sections 16.243 to 16.655). It removes the old files of its log, and copies jobs out of them, when the original does. |
| [A bound on the kind of a type parameter](kind-bounds-proposal.md) | What generic code cannot do with a value of a type parameter and what that costs, the bounds `copy` and `drop`, and the alternatives | Written and accepted by the author on 24 December 2026, and in the surface ([U29]) and the crate since that day. |
| [What a program may do, and in which order](behavior-proposal.md) | The form of phase 6: policies drawn as machines with named states, the protocol of a resource as such a policy, how they are checked, contracts of behavior, and what will not be proved | Written 24 December 2026, accepted by the author on 25 December with the recommendation of each of its five questions. Since that day the crate reads policies, the oracle holds them, and the checker has the rules for a policy of a control, with a certificate that its kernel validates (oracle, sections 16.667 to 16.682; review, sections 11.20 and 11.21). Since 26 December it has them for the policies that a type of resource keeps too (oracle, sections 16.683 to 16.685); no application has one yet. |
| [Seven policies by hand](policies.md) | Three policies for the settings server, three for the port of `beanstalkd`, and one that holds and is refused, each derived by the rules of section 7.9 of the core | Written 25 December 2026, by hand. The checker says of policies 1, 3, 4, 6 and 7 what the page says (oracle, sections 16.670 and 16.678), and all of these but 7 stand in the two applications (section 16.681). Policies 2 and 5 need the rules for resources, which it does not have yet. |
| [Comparison with Rattle](rattle-proposals.md) | Fifteen checker cases, two proposals for preserving facts, the cost of joining paths, trust reports and kernel proofs | Recorded 20 December 2026. Proposals 1A and 1B await the author. |
| [Reading and repair test](reading-test.md) | v1 and v2 versions of the same programs, given to people and to agents | First run with agents done: 24 runs, 23 fully correct, so no difference between the versions is shown on reading. The repair needs 8 edits in v2 against 14. People have not taken it. |

## Acceptance

The author accepted phase 1 on 20 November 2026, and with it the choices that
each document lists and the recommendation of every question, Q1 to Q19 (Q1 to
Q5 on 19 November). The documents are normative for the phases that follow.
They are corrected, with a note of what changed, when the oracle, the checker
or a review finds an error. A change to an accepted decision goes to the
author.

Three things were open at acceptance, and the author accepted with them named:

- **The task rules.** The repairs that the combined review led to
  ([TK3] to [TK6], [E-Await], [E-AwaitHost], [E-Stop], [N5], [F5] and [F6] of
  the core, [J3] and [I10] of the fact logic, [G3] of the surface) have not
  had their second review. On 22 November 2026 the implementation of slice 4
  folded three further repairs into `[W11]`, `[E-AwaitHost]`, `[TK6]`
  (`core.md` section 12) and `[I10]` (`facts.md`). They read as correct and
  stay, but they were made by the implementation and no review was written
  ([review](review.md), RD2). The independent review was made on 23
  November 2026 ([task-review.md](task-review.md)): the repairs hold up,
  and it made four findings of its own, RT1 to RT4. The rules answer them
  since 24 November 2026 (`core.md` section 12; RT1 and RT3 by choices of
  the author, section 11). The oracle and the erased semantics hold all
  four since 24 November 2026, and the checker holds RT1 and RT3 since 25
  November 2026 ([review](review.md), section 9).
- **Workarounds.** The plan's exit asks that the corpus show no construct that
  v2 cannot express without a workaround. Three of the thirteen open limits of
  the [corpus](corpus.md) (section 6.2) are workarounds until phase 5:
  consuming a vector element by element (O1), receiving a single result
  through a decision (O2) and disposing of an empty vector (O5).
  Phase 5 has a form for each since 22 December 2026 ([review](review.md),
  section 12.3).
- **The reading test.** It showed no difference between the versions in either
  direction, with agents only. People have not taken it.

## Conventions

- Program text is written in Rails, the adopted surface syntax, and placed in
  `text` fences so that the manual checks do not try to compile it. The
  reference for how Rails looks is
  [`experiments/syntax_lab/rails/`](../../experiments/syntax_lab/rails/).
- Core programs use the same glyphs without sugar, plus `▷` between a selector
  and the command it guards.
- Normative clauses carry identifiers in brackets. The phase 2 conformance suite
  takes an accepting and a rejecting test from each.
- A choice that goes beyond the accepted decisions is listed at the end of the
  document that makes it, as a question for the author with a recommendation.

## Order of work

1. Core calculus, draft 1, and its reviews (done).
2. Fact logic, since the worked examples of every other document depend on what
   can be proved (draft 1 done).
3. Surface and elaboration, then the reference model as examples in that
   syntax (draft 1 of both done).
4. Core calculus draft 2: tasks (done).
5. The corpus on paper, which tests all of the above and yields the counts the
   plan asks for (lines, labels, filler arms, annotations) (draft 1 done).
6. One independent review of all five documents together, for consistency and
   soundness (done; the repairs it led to have not been reviewed again).
7. The reading and repair test (first run with agents done; people are the
   author's part and open).
8. The author's acceptance of phase 1 (20 November 2026).
9. Code for phases 2 to 4 of all four slices, written on 21 and 22 November 2026
   ahead of the rule that a slice passes every phase before the next begins. The
   [review](review.md) of 23 November found that no slice met an exit. The oracle
   document has what was written, slice by slice (sections 7 to 18).
10. Requalification, in the order of section 10 of the review: a generator that
    writes programs from their histories, the kernel and the decision procedure
    brought to the fact logic, slices 2, 3 and 4 in order with a test for each
    clause, the independent second review of the task rules
    ([task-review.md](task-review.md)), and the reader extended until the corpus
    ran (done: phase 3 on 2 December 2026, phase 2 on 4 December).
11. The kernels of phase 4, measured one by one (review, RB6, RB38 and RB39).
12. Phase 5, form by form through every part of the crate, with the library and the
    port of `beanstalkd` (its conditions met on 22 December 2026, its exit accepted
    by the author on 24 December; review, section 12).
13. The bounds `copy` and `drop` on a type parameter ([proposal](kind-bounds-proposal.md),
    accepted on 24 December 2026).
14. Phase 6, which begins with a proposal on paper for the author. Its ground is
    [what phase 6 can know](analysis.md).
