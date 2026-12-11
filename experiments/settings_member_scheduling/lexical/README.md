# Suspending request work and lexical recovery

At the investigated core revision, [W10] classifies both bodies of a named boundary as synchronous. The direct `await receive(&c)` in [named-await.core](named-await.core) was refused at line 5 with `[W10]`. Changing that one operation to `run receive(&c)` produced six validated certificates. Under [E-Run] and [E-Turn] the inner run holds the scheduler until its root finishes, including while its only ready work is waiting for the host. A slow read there can therefore hold up its surrounding accept task and sibling members. [Core task and boundary rules](../../../docs/v2/core.md) · [Named run control](named-run.core)

A lexical boundary in an async member can suspend. [F5] moves captured owners at entry. Borrowing the same captured resource in protected work was refused at line 6 with `[O2]`. A single-owner alternative keeps the open connection in the enclosing member, outside the capture list. A two-phase recovery loop sets its flag before entering the lexical boundary. The normal path can then lend the connection across awaits and finish it exactly once. On a fault, the contingency emits its diagnostic and restarts the loop through `recover ↑`. The recovery branch borrows the same connection for the emergency reply, then consumes it through close. Its network calls happen after the contingency, in ordinary recovered code. A named retained contingency performs those calls inside emergency work and statically constrains what they can call. [Capture refusal](lexical-capture.core) · [Minimal checked alternative](lexical-owner.core)

The larger specimens distinguish slow, cancelled and faulting members with observable host calls and resource identities.

| Specimen | Independent checker result | Oracle and erased results |
| --- | ---: | --- |
| [Single owner](lexical-owner.core) | 18 certificates | Normal finish, and a fault received from a faultable test operation followed by emergency response and close. |
| [Two members](lexical-members.core) | 40 certificates | Four traces. A second member completes receive, send and finish while the first is waiting. On a fault the first connection is closed, and its sibling serves. Cancellation yields a 503 send then finish with no receive completion. |
| [Source faults](lexical-source-fault.core) | 43 certificates | Two traces. A route faults before sending, the first connection receives an emergency reply and closes once, and its sibling serves. After a successful 404 send, a source fault leads to `reply_failure → unavailable`, followed by one close. |

The tests use scripted externs to model the original connection and HTTP outcomes. The real v2 transport's receive declaration returns a `failed` outcome and does not declare `faults`. The first two specimens deliberately use a faultable receive to exercise the general rule. The third uses explicit `fault` statements in the protected code. Its 404 trace checks the host-reported unavailable outcome without a second send. These specimens qualify checked core traces. The separate v1 experiment measures real sockets. [V1 replay](../v1/README.md)

From this directory, set `VN2` to a built compiler. The measurements used the release CLI with SHA-256 `94326fb7d0147a0164af51c85fd4c09b1ca5c2b7099dbcc981b0004915aa4d1f`.

```sh
"$VN2" check named-run.core lexical-owner.core lexical-members.core lexical-source-fault.core
"$VN2" test lexical-owner.core lexical-members.core lexical-source-fault.core
"$VN2" check named-await.core        # exit 1, W10
"$VN2" check lexical-capture.core    # exit 1, O2
```

The existing `e_turn.core`, `checked_owner_caught_faults.core` and `checked_stop_capture*.core` probes contributed 25 further oracle/erased comparisons. They cover nested runs stalling outer tasks, caught faults below an await and ordinary stop of a saved lexical capture. [Turn ordering](../../../v2/tests/slice4/e_turn.core) · [Caught faults below an await](../../../v2/tests/slice4/checked_owner_caught_faults.core)
