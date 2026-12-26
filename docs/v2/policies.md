# Seven policies by hand

Status: written 25 December 2026, for step 1 of [phase 6](behavior-proposal.md). The programs are those of the
repository. The derivations below were made by hand, by the rules of section 7.9 of the [core](core.md), before any code
had them. **The checker confirms 1, 6 and 7** since the same day, and **3 and 4**, whose controls have tasks, since the day
after. It accepts all but 7, refuses that one, and gives the reasons that stand here ([oracle](oracle.md), sections 16.670
and 16.678). **Policies 1, 3, 4 and 6 stand in the programs** since 26 December 2026, and every check of a program asks them
(section 16.681), and **5** and **2** since the same day, for each connection of the port (section 16.690) and of the settings
server (section 16.695).

[Index of the v2 design](README.md) · [The proposal](behavior-proposal.md) · [Core calculus](core.md) ·
[Surface](surface.md), [U30] and [U31]

The exit of phase 6 asks for three real policies that are enforced in the application. This page writes three for the
settings server (`v2/applications/settings`) and three for the port of `beanstalkd` (`v2/applications/beanstalkd`), each
from something that the program already relies on, and a seventh that holds and that the rules refuse.

| # | Policy | Of | The rules say | Changes to the program |
| --- | --- | --- | --- | --- |
| 1 | The file is not replaced unless it was read | Settings, `set` and `remove` | Holds | None |
| 2 | A connection is not closed while an answer is owed | Settings, each connection | Holds | Borrows become exclusive, and a boundary marks its parameter |
| 3 | After a stop nobody is accepted | Settings, `serve` | Holds | None |
| 4 | Nobody is accepted before the log is read | Port, `run_configured` | Holds | None |
| 5 | A failed connection is left alone | Port, each connection | Holds | Borrows become exclusive |
| 6 | No log file is removed after one that stayed | Port, `retire` | Holds | None |
| 7 | The directory is synced after its files alone | Port, `settle` | **Refused, though it holds** | A loop is split |

In each table a row is an operation or a call, in the order of the program, and a triple of a summary is written
`before, alternative, after`.

## 1. The settings file is not replaced unless it was read

```text
┄ A request replaces the file only with what it made of the file it read,
┄ or of none where there is no file.
pub policy reads_before_replacing
│ unread
│ ├ file_read: read → known │ missing → known │ read_failed │ too_large
│ └ file_replace → ⊥
│ known
│ └ file_replace
│   ├ replaced         → unread
│   ├ write_failed     → unread
│   ├ commit_uncertain → unread
│   └ too_large        → unread
╵
```

It stands in `json_file.rails` beside the two operations, and `settings.rails` says `require set satisfies
json_file.reads_before_replacing`, and the same of `remove`.

| Where | From `unread` |
| --- | --- |
| `json_file.load` | `loaded, known`; `invalid, known`; `missing, known`; `read_failed, unread`; `too_large, unread` |
| `settings.load` | `loaded, known`; `invalid_file, known`; `storage_failed, unread`; `too_large, unread` |
| `set`, after `load` | Only `loaded` goes on, so the state is `known` |
| `json_file.replace` | `file_replace` begins in `known` |

No fact is needed: the alternatives alone decide it.

**The whole server keeps it too.** `server.rails` says `require start satisfies json_file.reads_before_replacing`. All requests share one
file, and each is a task, so a request that waited between its read and its write would let another write in between. The state would be
`unread` then, and its own `file_replace` is forbidden there. It holds because a request reads and writes in one turn:

| Where | From `unread` | From `known` |
| --- | --- | --- |
| A turn of `prepare` after `http_receive`, which has all of `http.route` | `known`, or `unread` after a write and where nothing was read | `known`, or `unread` after a write |
| `file_replace` | Begins in `known`, as `load` comes before it in the same turn | The same |

The checker refuses an edit that awaits a lock after its read. The oracle has a run of that program in which two updates are both answered with
success, and the second takes away the first.

**What it would catch.** `load` turns a missing file into an empty configuration. If someone wrote the same for a file
that could not be read, `read_failed → loaded {∅}`, every signature would stay as it is and every outcome would be
handled, and the next `PUT` would replace all settings with one. With the policy, `settings.load` gets the triple `unread,
loaded, unread`, and `file_replace` in `json_file.replace` is refused in the state `unread`.

## 2. A connection is not closed while an answer is owed

```text
┄ Whoever sent a request gets an answer, or an attempt at one.
policy answers_before_closing(c: http_connection)
│ idle
│ └ http_receive(c)
│   ├ request                 → owed
│   ├ malformed               → owed
│   ├ headers_too_large       → owed
│   ├ body_too_large          → owed
│   ├ unsupported_transfer    → owed
│   ├ unsupported_expectation → owed
│   ├ timed_out               → owed
│   ├ cancelled               → owed
│   ├ disconnected
│   └ failed
│ owed
│ ├ http_send(c):          sent → idle │ failed → idle
│ ├ http_reply_failure(c): sent → idle │ unavailable → idle │ failed → idle
│ ├ http_finish(c) → ⊥
│ └ http_close(c)  → ⊥
╵

extern resource http_connection keeps answers_before_closing on fault release
```

`http_receive`, `http_send` and `http_reply_failure` change the state, so they take `&~http_connection` ([W21]), and so do the
five controls that pass the connection on to them. A connection has one user at a time already.

| Where | The connection |
| --- | --- |
| `serve` | `http_accept` makes it `idle`, and it goes to a member by value |
| `prepare` | `prepared, owed`; `disconnected, idle`; `failed, idle` |
| `exchange` | `http_send` leads from `owed` to `idle`, so every exit has `idle`. A fault could leave it `idle` or `owed`. No statement below can fault today |
| `request`, the body | `http_finish` begins in `idle` |
| `request`, the contingency | It begins `idle` or `owed` ([PL4]). `http_reply_failure` leads from `owed` to `idle` and leaves `idle` as it is. `http_close` begins in `idle` |

**What it would catch.** A new alternative of `http_receive` that ends in a silent close. The policy itself is refused until
it says whether an answer is owed ([U30]).

**What it needed.** `request` is a named boundary that retains the connection. Its work lends the connection to `exchange`, and has to
lend it exclusively. A parameter is not mutable ([W4]). A control binds such a parameter to another name first, as the test programs
of the port do. A boundary cannot: its contingency gets the retained parameters alone, so the work may not move one while something
can still fault. The derivation above did not see that. By the author's choice of 26 December a boundary marks such a parameter:

```text
async boundary request(~connection: http_connection, path: string, authority: string)
    retains connection
```

## 3. After a stop nobody is accepted

```text
┄ After a stop nobody is accepted.
policy stops_accepting
│ open
│ └ http_accept: accepted │ idle │ failed │ cancelled → stopping
│ stopping
│ └ http_accept → ⊥
╵

require serve satisfies stops_accepting
```

Both stand in `server.rails`. `serve` spawns members. None of them accepts, so no turn of a spawned thread moves this policy, `Wₛ` is
empty, and `J` is the identity for `serve` ([PL5]). `J*`, for the members, has the step to `stopping`, which none of them asks about.

| Where | State |
| --- | --- |
| Loop `admit`, from `open` | `accepted` goes round in `open`, so `H(stopping)` is `⊥` ([PL3]) |
| After `admit` | `exhausted, open`; `quiet, open`; `broken, open`; `stopped, stopping` |
| Loop `drain` | No `http_accept` |

A task that is cancelled gets `cancelled` without the host being asked. It is a step all the same ([E-Step]); otherwise
this policy could not be written.

**What it would catch.** A loop that takes a cancelled wait for one that it has to begin again, `cancelled → ↑ admit(remaining)`. The
server would then never stop, and every signature stays as it is but for `stopped`, which nothing produces.

## 4. Nobody is accepted before the log is read

```text
┄ The server accepts nobody before it has read its log.
policy recovers_first
│ starting
│ ├ admission.start: ready → open │ failed
│ └ queue_accept → ⊥
│ open
╵

require run_configured satisfies recovers_first
```

`run_configured` begins in `starting`. Under `admission.start` nothing accepts, so its summary keeps the state, and its
completion with `ready` leads to `open`. With `failed` the control closes the listener and exits. `run_server` begins in
`open`, and that state forbids nothing.

The policy names a control of the program. With operations of the host alone it would have to say what reading a log
consists of, and an empty log has nothing to read.

**What it would catch.** A server that begins with an empty queue when it cannot read its log: in place of `recovery_failed`, the
arm of `failed` makes the queue that `start` makes for a server without a log, and serves it. Every signature stays as it is. The
refusal is at `queue_accept` in `service.serve`, and says that `run_configured` awaits `run_server` in the state `starting` after
`start.failed`.

## 5. A failed connection is left alone

```text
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

`queue_read` and `queue_write` take `&~queue_connection`, and so do the controls between them and the owner. `queue_hangup`
keeps its shared borrow, as no line names it. `client.join` puts the connection into the struct `peer`, and `who.link` is a path of
struct fields, so the place is followed ([PL7]) and no store is involved.

| Where | The connection |
| --- | --- |
| `leases.receive` | `disconnected, down`; `failed, down`, and `failed, up` where the timer or the queue failed; every other exit `up` |
| `recovery.drain`, `frames.read`, `frames.payload` | They end at `disconnected` and `failed` of `receive`, and go on in `up` alone |
| `client.step` | `stop, up`; `stop, down`; `answer, up` |
| `leases.send` | `sent, up`; `disconnected, down`; `failed, up` or `down`; the others `up` |
| `client.talk_with_log` | The loop goes round after `answer` and `sent`, so in `up` alone. After `stop` nothing is read or written |
| `client.close` | `queue_close` has no line |

`step` reads in `frames.read` and `frames.payload` alone. They leave the connection `down` with `disconnected` and `failed`
only, and `step` ends with `stop` after both. `next.reserve` waits with `queue_hangup`, which is no step.

**What it would catch.** A client that goes on after an answer that could not be written, `failed → ↑ exchange`. Every signature
stays as it is. The refusal is at `queue_read` in `leases.receive`, and names the four calls that lead there from `client.talk`,
each with the state of the connection.

## 6. No log file is removed after one that stayed

```text
┄ A later file can hold the deletion of a job whose body is still in the
┄ file that stayed.
policy stops_at_the_first_refusal
│ removing
│ └ queue_retire: removed │ failed → refused
│ refused
│ └ queue_retire → ⊥
╵

require retire satisfies stops_at_the_first_refusal
```

The comment on `retire` in `log_retire.rails` says this today, and nothing holds it. In the loop `clean`, `removed` goes round in
`removing` and `failed` exits, so `H(refused)` is `⊥`.

It is a statement about one run of `retire`. The next one begins in `removing` and tries the file again, which is what the
program wants.

## 7. A policy that holds and is refused

`settle` in `log_sync.rails` syncs the files that wait, and then the directory that has their names, but the directory only
if no file failed:

```text
policy names_after_contents
│ sound
│ ├ queue_segment_sync: synced │ failed → doubtful
│ └ queue_writer_sync:  synced │ failed → doubtful
│ doubtful
│ └ queue_directory_sync → ⊥
╵

require settle satisfies names_after_contents
```

It holds. `reach` walks the files and remembers in a loop parameter whether all went well: `failed → ↑ closed(at + 1,
false)`. At the end, `? ok → ■ synced`.

The rules refuse it. The next iteration begins in `doubtful`, and nothing says there that `ok` is false ([PL3]). So `reach` gets
the triple `sound, synced, doubtful`, `settle` takes that for a success, and `queue_directory_sync` begins in `doubtful`.

**What the program can do.** Give the two cases a loop each: `closed(at)` leaves with `broken` at the first failure, and a second
loop syncs the rest and exits with `failed`. Then `synced` is reached in `sound` alone. The flag is gone, and the program is a
few lines longer.

**What the checker could do.** Keep, with each state, the value of a loop parameter of type `bool` where every way round in that
state gives the same one. Here one `↑` in `doubtful` gives `false`, and the other passes on the `ok` that it has, which is `false`
there already. This asks for no new form in the language. It is not in the rules. Steps 2 and 3 show how often it is needed.

## What the seven show

- **The six that are accepted need no fact.** The alternatives of the operations and the order of the calls decide them.
- **Two of seven change a program,** and only from `&` to `&~` where a connection is passed on. One of the two needed something that
  the language did not have, the mark `~` on a parameter of a named boundary.
- **One of seven is a false report.** Its cause is a flag that says what the state says too.
- **None needs proposal 1A or 1B** of the [comparison with Rattle](rattle-proposals.md).

Seven policies written by the one who made the rules are no measurement of how often a true one is refused. That
comes with step 3, from two whole programs.
