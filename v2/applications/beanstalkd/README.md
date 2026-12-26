# Port of beanstalkd

The target is the job queue at upstream revision
[`25085c5f`](https://github.com/beanstalkd/beanstalkd/tree/25085c5f).
The [server](#starting-the-server) keeps its jobs in memory or in
[a log on disk](#keeping-jobs-on-disk), in any number of named tubes. It handles all the commands of the protocol
over loopback TCP or a Unix socket, and protocol errors. A worker that
watches several tubes gets the most urgent job of them all. See the
[upstream tests](#running-upstream-tests) run against both servers.
Either server reads the log of the other.

## Reading one request

Call `request.read` with the unread bytes and the configured job size
limit. The count in each completed request or error includes the
header. Finish using the borrowed fields before advancing the buffer.

- On `incomplete`, preserve the entire input and supply more bytes.
- On `discard_line`, consume the given prefix and continue with
  `wire.command_line` in discard mode until `bad_format`.
- On `discard_body`, consume this whole read and use `body.skip_body`
  with the returned count until `job_too_big`.
- After either recovery resume `request.read` on the unread tail.

## Reading one command line

Give `wire.command_line` the unread bytes, initially with `discarding`
false. A line ends at its first CR LF pair. The 224-byte limit includes
the pair, as in `LINE_BUF_SIZE` in upstream `dat.h`. The longest ordinary
command is `pause-tube` with a 200-byte name and a ten-digit delay.

- `line` gives the bytes consumed, including CR LF. Parse only the preceding
  bytes. Keep every later byte for the job body or the next command.
- `incomplete` consumes nothing. Preserve both the bytes and the mode
  when reading more.
- `discard` gives a prefix to remove. Set `discarding` true and continue.
  Send no reply yet. Keep the last byte of a full window because it could
  start the delimiter.
- `bad_format` consumes through CR LF. Send one `BAD_FORMAT` reply, clear
  the mode and retain later bytes.

A NUL, a bare LF or a CR followed by something other than LF invalidates
the line. The scanner still finds its delimiter. This follows the
protocol's framing even where the original `scan_line_end` inspects only
the first CR in a window. Command recognition and token validation are
separate. A body is binary and must never be scanned as a command line.

## Reading fields

Pass the line without CR LF and a byte position. A successful read
leaves `end` on the separating space or at the end of the input.
After the last field check that `end` equals the line length.

- `decimal` reads an unsigned 64-bit job identifier. `decimal32` reads
  an unsigned 32-bit field. Both skip ASCII spaces before the digits,
  allow leading zeroes and reject signs and overflow.
- `tube_name` starts at the first byte of the name. It borrows the
  text from the line and checks the protocol alphabet and the 200-byte
  limit. A caller keeping the name after the read buffer is reused
  must first make an owned copy.

## Parsing a command

Pass `commands.parse` the bytes that `command_line` classified as a
line, without its final CR LF. The 25 successful alternatives carry the
fields in wire order. `use_tube` is the `use` command. A hyphen in a
verb becomes an underscore in its alternative. Job identifiers are
64-bit. A reserve timeout is limited to 2,147,483,647 seconds, as in
upstream `prot.c`. The parser preserves a zero time to run. Job creation
must raise it to one second. A valid put header still needs a size
check, a body and its final CR LF.

The port compares whole verbs. An unknown verb gives
`unknown_command`, a known verb with missing or extra arguments
`bad_format`. Upstream `which_cmd` uses prefixes, some including a
trailing space. It can classify malformed input differently. The port
also insists on the end of the last numeric field, including for
`reserve-with-timeout`, and on one space before a tube name.

Two more replies differ by choice (`tests/stated.rs`):

- The bound of `kick` is an unsigned 32-bit field. The original reads
  it with `strtoul` and keeps the low 32 bits, so that `kick 4294967296`
  kicks nothing there. The port replies `BAD_FORMAT` to a bound of
  4,294,967,296 or more.
- A bare LF invalidates the whole line, so its fields are not read.
  After `put 1 0 60 1`, LF, `a` and CR LF both servers reply
  `BAD_FORMAT`, and only the original counts the command in `cmd-put`.

One error takes precedence over extra bytes after a put size.
If the four fields fit in unsigned 32-bit integers and the size
exceeds the configured limit, both readers drain that many body
bytes and two trailer bytes before returning `JOB_TOO_BIG`. For
example, at a limit of four, `put 1 0 1 5x` skips seven bytes
after the line. At a limit of five the same line gives `BAD_FORMAT`
without consuming any body.

## Reading a put body

Pass `body.job_body` the bytes after the header, the declared size and
the configured limit. Upstream defaults to 65,535 bytes and permits
up to 1,073,741,824. A larger limit gives `invalid_limit`.

- `incomplete` gives the number of additional bytes needed. Retain
  the bytes so far. CR LF inside the body is ordinary data.
- `body` lends just the job data. The consumed count includes CR LF.
  `expected_crlf` consumes the same count when the trailer is wrong.
- Above the limit, drain the declared size plus two. A `discard`
  consumes the entire input. Give `body.skip_body` the next read and
  the remaining count. Reply `JOB_TOO_BIG` only on `job_too_big`.
  The consumed count then leaves the following command untouched.

## Job storage

`jobs.create` starts with ID 1. `put` takes ownership of the body and
stores the supplied tube, priority, delay, time to run and creation
time. A zero time to run becomes one second. The last nonzero 64-bit
ID can be issued once. Zero in the next-ID field records exhaustion.

`locate` turns a live ID into a ticket. `read` borrows the record and
`delete` releases it and returns its slot to the free list. Both check
the ID as well as the slot. A ticket saved by a queue therefore fails
after the job has been deleted, even if its slot holds another job.
`missing` is an ordinary stale or absent ticket. `inconsistent` reports
a broken index or free list and the caller must stop using the directory.

## Ready and delayed queues

Each queue is a vector of `queues.entry`. Use the job priority as the
rank for ready jobs and the absolute deadline in nanoseconds for
delayed jobs. The least rank comes first, then the least job ID.
`first` reads that entry and `pop` removes it.

Keep one shared vector of heap positions. Append `usize.max` when the
directory grows by one slot. Before calling `enqueue`, get a live
ticket from the directory. Enqueue refuses an unknown slot or a slot
already in any heap. It has no access to the directory itself.
`remove` checks the slot and ID at the recorded position, since two
heaps may have entries at the same position. Remove a queued job
before freeing its slot.

## One tube

`schedule.place` reads a live job in the specified tube. A delay of
zero makes it ready immediately. Otherwise the delay in seconds is
added to the supplied time in nanoseconds. If the result would exceed
the signed 64-bit limit, the heaps stay unchanged.

`schedule.promote` moves one due job to the ready queue. It gives the
next deadline when the first delayed job is still waiting, or `empty`
when there are none. After a move the caller may serve a waiter before
checking again. The urgent count tracks ready priorities below 1,024.
Treat `inconsistent` as a bookkeeping error and stop using the tube.

## A pool shared by tubes

Start a pool with `store.create`. Use `store.put` with the selected
tube, priority, delay, time to run, current time and owned bytes.
The pool grows the position and link vectors together. On `overflow` or
`no_ids` no job has been added. On `inconsistent` stop using the pool.

`store.detach` takes a ticket out of the ready heap, delayed heap
or burial list and leaves the job in the directory. `store.delete`
takes an ID, detaches the job and frees the slot. Neither control
removes a reservation or a job in another tube. Reusing the slot
requires both links to be clear.

## Claiming one job

Use `reserve.next` to take the first ready job from a tube, or
`reserve.claim` with a ticket to select a ready, delayed or buried job.
Both store the supplied connection ID and a deadline computed from
the current time and the job's time to run. The job leaves its queue
and stays in the directory. A second claim gives `missing`.

Only the owner can call `reserve.touch` successfully. It starts the
time to run again at the supplied time. Overflow leaves the previous
deadline unchanged. These controls receive a clock reading and an
owner ID from the caller. They do not wait for jobs or run timers.

For each reservation, `schedule.requeue` accepts a tick or a disconnect
from the owner. At the exact reservation deadline the tick still gives
`waiting`. A later tick returns the job to the ready queue and counts
one timeout. Disconnect returns it immediately without counting a
timeout. Both keep the priority and bypass the original delay.

Use `schedule.release` with the owner ID, a new priority and delay
and the current time. Zero delay makes the job ready. A positive
delay starts now. A failed release keeps the reservation in place.
To delete a reserved job use `reserve.delete` with its tube, ticket
and owner ID. After release the usual `store.delete` applies again.

## Pausing delivery

`schedule.pause` takes the current time in nanoseconds and a delay
in seconds. It replaces the existing pause. Overflow leaves both
the timer and the count of pauses unchanged. As in the
[upstream handler](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L1834-L1844),
a delay of zero sets a timer for one nanosecond.

While the tube is paused, `reserve.next` gives `empty` even with
ready jobs. The jobs stay in the heap. Delayed jobs can still become
ready and `reserve.claim` can still reserve a job by ticket.
`schedule.poll_pause` reports the deadline while waiting, gives
`resumed` once at or after expiry and then gives `active`.
`reserve.next` polls before looking at the ready heap. The caller
must arrange to wake waiting clients.

## Moving a delayed job early

`schedule.kick_delayed` selects a job by ticket. The control
`schedule.kick_first_delayed` takes the earliest delayed job. Both
move one job to the ready heap and count the kick. For a batch
use the pool operations below.

## Burial order

Call `reserve.bury` with the reservation owner's ID and the new
priority. The job leaves the reservation and joins the back of
its tube's burial list. The operation increments the job's burial
count and preserves the delay. A client can reserve it by ticket
and bury it again. A waiter cannot take it from the ready queue.

`buried.line` holds the tube number, oldest slot and count.
Share one vector of `buried.link` between all tubes. There must
be one link pair for each directory slot. Both fields start at
`usize.max`. An unlinked slot has the same two sentinels. A lone
buried job points to itself. For longer lists the predecessor of
the oldest slot is the most recently buried slot.

`buried.append` adds a ticket at the back. `buried.first` reads
the oldest ticket. `buried.remove` unlinks a given ticket in
constant time. The caller must pass the line of the right tube
and keep each linked job in the directory until removal. These
operations check the ticket and local links they use. They do
not traverse the list to certify its entire contents.

## Kicking a buried job

`store.kick` takes a ticket. It can select a buried job or a
delayed job even when both queues have entries. A ready or
reserved job gives `missing`. To kick the oldest buried job use
`store.kick_first_buried`. Neither operation changes the delay
stored in the job. Ready order follows the priority set at burial.

## A batch of kicks

`store.begin_kicks` takes the tube and the bound in the command.
If there is a buried job, the whole command takes jobs in burial
order. Otherwise it takes delayed jobs in deadline order. This
follows [kick_jobs](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L678-L683).

Call `store.next_kick` with that batch, the pool and the same tube.
After `kicked`, serve waiting clients before taking another step.
On `finished`, stop and use the returned count in the reply. A
batch that empties its chosen queue stops even with capacity left.

## Reading a job without reserving it

`peek.by_id` reads any live job by ID, including a reservation.
`peek.in_tube` takes the current tube and one of `ready`, `delayed`
or `buried`. It reads the corresponding heap root or the oldest
buried job. A pause does not hide a ready job.

Both operations copy the body. The caller can keep the bytes while
another client deletes the job. See the [upstream command
handlers](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L1360-L1436).

## Testing the reader with the pool

From `v2`, run `cargo test --test beanstalkd_jobs two_puts`.
The [test client](../../tests/beanstalkd/submit.rails) takes a buffer
with two puts. It passes a copy of each borrowed body to `store.put`
and drops the buffer before reserving a job. The test checks the
selected job and the length of the unread tail. There is no network
connection or command dispatcher in this test.

Run `cargo test --test beanstalkd_jobs pipelined_commands_select` for
a [second test client](../../tests/beanstalkd/commands_pool.rails).
It handles `put`, `reserve-job`, `bury` and `kick-job` until the first
`peek-ready`, `peek-delayed` or `peek-buried`. A refusal or an unsupported
command stops the client. It uses one tube, one owner, time zero and
a four-byte body limit. It does not write replies to a socket.

## Timing a reserve command

Call `wait.begin` with the earliest reservation deadline for this
connection, if any. Pass the time in nanoseconds. Like
[conn_ready](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/conn.c#L196-L216),
the ready flag counts a watched tube with a ready job even if paused.
At or inside the final second, a client with no such job receives
`deadline_soon` immediately.

On `queue`, try to serve the client before polling the timer, even
for a zero timeout. While it waits, `wait.poll` gives `sleeping`
without a timer, `waiting` with the next wake time, or the end of the
wait. A late tick past both limits gives `deadline_soon` even if
the timeout came first. This follows the
[timeout handler](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L1863-L1902).
An unrepresentable timeout gives `overflow` unless an earlier warning
already limits the wait. The warning saturates at the minimum clock
reading. These controls neither register waiters nor requeue jobs.

## Single-line replies

`reply.line` takes a status and returns the complete line with
its CR LF. A successful `kick-job` uses `kicked`. For `kick`, use
`kick_count` with the number actually kicked. If a put buries a
job, `put_buried` includes the ID. A successful `bury` uses the bare
`buried`. See the [upstream messages](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c).
`reply.using_tube` checks the entire tube name before writing it.

## Replies with a body

`reply.with_body` takes ownership of the bytes. It returns a header
ending in CR LF and the same bytes. Use `reserved` or `found` with
the job ID, and `ok` for lists and statistics. The length in the
header excludes the CR LF to be written after the body, even when
the body is empty or already ends with those bytes.

## Partial writes

Use `output.word`, `output.using_tube` or `output.with_body` to
make a pending reply. `output.offer` lends the unsent header, body
and trailer for a single write. For a body the trailer borrows
the last two bytes of the header. A word has no trailer.

After the write, call `output.advance` with the number of bytes
written. A zero or excessive count gives `invalid` without changing
the positions. Offer the reply again until `finished`. This follows
the [upstream send loop](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L2034-L2084),
where a write can cross the boundary between the header and body.

## Sending a reply

`transport.send` consumes a pending reply and borrows the connection.
The asynchronous host operation `queue_write` takes three byte views in
wire order. A successful write returns the positive number of bytes
consumed across those views. The host must finish using them by the
time it completes or withdraws the operation. On a short write the
sender lends the remaining views again. On a bad count, cancellation,
disconnect or failure it stops. The owner calls `transport.close`.
The [send scripts](../../tests/beanstalkd/send.rails) give the host
answers and check the arguments and final close.

`transport.rails` has a policy, `quiet_after_failure`, that every
`queue_connection` keeps: after `disconnected` or `failed` it is
neither read nor written again. The checker follows each connection
through the server, so a caller that goes on after a failure is refused.

## Growing the unread part of a request

`input.unread` lends the unread suffix. After the last use of its
fields, `input.consume` advances the cursor without moving later
requests. Call `transport.receive` with the maximum unread length
when the reader needs more. A full window makes no host call.

The host can return a nonempty vector up to the number of bytes
requested. The receiver checks the count before changing the window.
A successful refill discards the consumed prefix. If the whole window
was consumed, it takes the new vector directly. This bound applies to
the unread bytes. It does not bound allocator capacity or peak memory.

The host reads up to 16 KiB into a buffer that all connections share and
gives a chunk of the size that came. Where that buffer was filled it asks
the system how much more is waiting and reads it into the same chunk, up to
256 KiB in all (`host/read.c`). So a long request that has arrived is one chunk.

## Resuming after a refused request

For a `discard_line` from `request.read`, consume its reported prefix
and start `recovery.drain` in `line` mode. For `discard_body`, consume
the whole unread window and use `oversized` with its remaining count.
The operation returns `bad_format` or `job_too_big` only after consuming
that frame. It may read several times. Leave the suffix for the next
request. Close on failure or cancellation during recovery.

## Reading a command

Pass `frames.read` the connection, the input window, the maximum job
size in bytes (at most 1,073,741,824) and the shared session.
The window allows 224 more bytes for the command line and two
for the job trailer. This is a limit on the next read plus unread
bytes. The host can return a smaller chunk.

For a put within the limit, `frames.read` returns the header
length and declared size. Leave the header in the window. Try
`frames.buffered` before awaiting `frames.payload` so a complete
body does not introduce another scheduling point. Both give the
body as bytes of its own, for the job to keep, and `used`, the count of
bytes that the window still holds of the request. It is 0 where the body took
the storage of the window with it: a body of 1,022 bytes or more does so
when nothing but its header is in the window with it. Any other body in the window
is copied. `frames.payload` reads what is missing of a body into the body's
own bytes. What came after the body is all that is left in the window then,
and `used` is 0.

After the last use of the borrowed fields, call `input.consume` with
`used`, unless it is 0. A `rejected` result has already consumed exactly one frame,
including any oversized body. Send its status before reading the
next request. Other errors end the connection.

## One scripted exchange

The [exchange test](../../tests/beanstalkd/exchange.rails) runs a
connection from the first read through close. It uses one private
tube and either a fixed or a scripted clock. Try a put followed
by `reserve-with-timeout 0` and delete, or send `reserve` with
a put already buffered and close the sending half. Run
`cargo test --test beanstalkd_transport pipelined_puts` from `v2`.

## Taking ownership of a socket

`host/connection.h` declares `queue_adopt`. Give it ownership of a
connected stream descriptor. The host sets nonblocking mode and
close-on-exec. It returns an opaque `queue_connection` or closes
the descriptor and returns null. A normal close reports failure
even if the operating system already released the descriptor.
The fault release entry frees the same resources. Neither retries
the close.

`queue_admit` does the same for a socket that `accept` has just given.
It does not ask for the peer, which can have left by then.

## Pending reads

The read host lends its interest until completion or withdrawal.
Withdrawal consumes no input. Completion makes one nonblocking
receive, retrying an interruption. It receives up to 16,384 bytes in
a buffer that all connections share, and the returned chunk owns as
many bytes as came. A connection keeps the chunk of its last command
until the next one comes, so an idle one holds a few bytes and not the
whole room. A client that fills the room gets more: after a read that
filled it, the next one gets four times as much, up to 262,144 bytes,
and after any other read 16,384 again. A chunk of more than 16,384 bytes
has the size of that room. EOF or a reset gives `disconnected`. A failed
allocation, zero budget or a receive that would block after selection
gives `failed`.

## Pending writes

The host submits up to three borrowed views to `sendmsg` in one call,
at most `INT_MAX` bytes in all. It does so where the scheduler asks
for an operation that is complete and has none that became so
earlier. Most replies fit into the socket, so the system is asked to watch
for room only after it has refused one. A write that is withdrawn before
that has sent nothing. Once it was sent, its result stands: the
completion reports it even after a stop.

A short write returns the count actually sent. A zero return or a
closed peer gives `disconnected`. The host suppresses SIGPIPE on
the socket or send call. It leaves the process signal policy alone.

## Choosing a socket

`host/wait.c` supplies `vn2_pick_waiting` for pending queue operations,
and `host/events.c` asks the system about the sockets. Like the original,
the port has one set of them that the system keeps: `epoll` on Linux and
`kqueue` elsewhere. A wait costs what has happened and not how many
connections there are, so 100 workers that wait cost nothing while
one is served.

Three operations can wait for one socket: for bytes, for the end of the
input alone, and for room to write. What the set reports of a socket is changed
only where an operation needs more than before, or after a report that no operation
waited for. So a client that sends command after command causes no
change at all. The set reports a state and not a change, so nothing that
arrived before an operation began is missed. The end of a peer's input
is remembered, and completes every later read. Linux reports a socket
whose peer has gone at every wait, even if it is watched for nothing, so
such a socket leaves the set until an operation needs it. Otherwise the
server would not sleep.

Operations that are complete stand in a list in the order of the reports, and each
is given out once. A peer that sends commands without pause goes behind
the others after each of them (the case `flood` of
`tests/admission.rs`). A null state denotes an immediate error and goes
first. Then come a stop and a timer that is due. If the system cannot wait,
the first entry gets a nonblocking completion. With no data or space
this can fail the connection. A run that a control starts while others wait is
offered its own operations. Those of the outer run keep their
answers.

## Running the socket exchange

From `v2`, run `cargo test --test beanstalkd_socket`. The linked
fixture generates the header and LLVM IR for the test client. It
runs both widths of `usize` at two optimization levels. The peer
uses a local stream socket, writes its requests, shuts down its
write side and checks the replies through EOF. A 240-byte oversized
job and a 400-byte command each span multiple reads.

## Listening on loopback

`listener.listen` takes a port and returns a listener and its actual
port. Zero asks the system to choose a port on 127.0.0.1. The socket
is nonblocking and close-on-exec. It requests `SO_REUSEADDR` as in
[upstream](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/net.c#L67).
Another live listener cannot bind the same address. Pass the
listener by value to `listener.close` to release it.

## Accepting connections

`incoming.accept` borrows the listener. It waits again after an
interruption, a peer that went away before acceptance, an error
that Linux reports for the pending peer alone or a readiness
indication without a connection. A peer that the host cannot adopt
is closed, and the accept waits for the next. Withdrawing the wait
accepts nothing. On `accepted` the caller owns the connection.

A peer can send a job and close before its connection is accepted.
The connection is taken all the same and the job is kept, as in the
original. Darwin sets no option on a Unix socket whose peer has
closed, so the listener declines SIGPIPE and its connections have
that from it.

Where the process has no descriptor or memory for the pending peer
(`EMFILE`, `ENFILE`, `ENOBUFS`, `ENOMEM`), the peer stays in the
backlog and the listener rests for a tenth of a second before it
tries again. During a rest the accept waits for a timer and not for
the socket, which the pending peer keeps readable, so the service
goes on serving the peers it has and takes no processor time for the
listener. The first rest after an admitted peer writes
`accept paused:` and the reason to the standard error stream. Only an
error of the listener itself returns `failed`.

The host asks for a descriptor of its own before each accept and
gives it back. Darwin closes the pending peer where `accept` finds
no descriptor, and Linux leaves it in the backlog. With the question
asked first a peer waits on both. The original server accepts
directly. On macOS, with ninety idle peers against a table of 64
descriptors, it closed the 32 peers it had no room for and wrote one
line for each; it was not tried on Linux.

From `v2`, run `cargo test --test beanstalkd_server`. Its cases
`resets` and `idle` (`tests/admission.rs`) reset forty peers before
their accept and hold ninety idle peers against a table of 64
descriptors. `resets` and `tests/endpoints.rs` also have a peer that
sends a job and closes before the accept, over TCP and over a Unix
socket.

## Sharing the tube directory

`session.create` returns a cell with one job pool and a tube directory.
The connection tasks borrow the cell, and each operation opens it for a
single turn. They start on the first slot, which holds the tube
`default`, and `use`, `watch` and `ignore` change the tubes of a
connection (`tube_choice.rails`).

- `session.storage` checks the lengths of the directory and that its
  first slot and first listing entry point to each other. Every
  operation on the first slot checks it.
- `session.named` also checks the number 1 and that there is a name. The
  alarm of the service, a pause and the reads of the name check it.
- `session.binding` requires the name `default` too. Admission and `put`
  check it before they change anything.
- `session.begin_on` and `session.head_on` take the slot that the
  connection has selected and check it. `session.finish`,
  `session.report`, `session.by_id` and `session.kick_job` find the tube
  of the job by the number in its row.
- `ownership.claim`, `alter`, `delete` and `return_one` find the tube the
  same way. A deletion that leaves a tube without jobs, users, watches and
  replies removes it from the listing. `tubes.before_delete` checks that
  removal before the job goes.

A put copies the input bytes. A peek returns owned bytes, so a writer
can wait even if another task deletes the job. The reply keeps a
receipt on the tube of the job until its last byte or the end of the
connection, and the tube stays in the directory until then.
`session.delete_free` acts on unreserved jobs. `session.promote` moves at
most one due job for a supplied clock reading.

## Serving the command subset

`client.talk` borrows a peer and the shared queue. The caller
supplies a job limit and a clock source. The client samples the
clock and ticks the tube at a valid put header, again after
additional reads for its body, at a request for a queue head,
at either kick command, at any of the three reports, on a reserve,
touch, release or bury, and before setting a pause. A peek or
deletion by ID needs no clock reading.
The caller closes the peer on every outcome.

## Two TCP clients

The [two-client fixture](../../tests/beanstalkd/peers.rails)
starts a member as soon as the first connection arrives. The
producer can submit a job while a consumer has sent only the
first byte of its command. The consumer can also connect after
the producer has gone. Both borrow the same cell. The fixture
drains the members after two admissions. If admission fails
it cancels the set first.

From `v2`, run `cargo test --test beanstalkd_socket the_producer`
for the loopback exchange. The peer waits for the insertion reply
and EOF before finishing the peek. The clock stays at zero and the
job size limit is four bytes.

## The clock

`clock.read` samples the host for a live source. It returns the
number of nanoseconds since the Unix epoch, in steps of one
microsecond, as in [time.c](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/time.c).
A wall clock can go backwards. Upstream compares a saved deadline
to the new wall time when it [recovers a delayed job](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L2320-L2332).
An invalid or unrepresentable sample gives `failed`. Tests can
supply a fixed reading without consulting the host.

## Kicking through the shared queue

`session.kick_job` looks up the current ticket inside the cell.
`session.kick_on` takes the slot of the selected tube, chooses the
source once and returns the number of jobs moved. `session.kick` acts
on the first slot. With no waiting workers, all the moves happen in the
same opening of the cell.

`kick-job` replies with `KICKED` or `NOT_FOUND`. The reply to
`kick` includes the count even for an empty queue, as in the
[command handlers](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L1616-L1651).

## Waking a tube

`session.tick` uses one reading to move all the due delayed jobs,
then expires a pause. The order follows
[prottick](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L2140-L2181).
The next wake time is the earlier of the next delayed job and the
end of the pause. With neither pending the outcome is `idle`.

## A deadline on accept

`alarm.accept_before` waits for a new connection and a timer
together. A retry preserves the deadline. The caller gets the
accepted connection, an observation at or after the deadline,
a failure or a cancellation. A timer that reports early fails.

## Timers and sockets

A pending `queue_until` owns one timer record and no descriptor. The timers
stand in a heap with the earliest deadline on top, so a
wait looks at one of them. The case `holders` of `tests/admission.rs` has
forty clients that wait for their socket and for a deadline, against
a table of 64 descriptors, and `wait_test.c` a thousand timers with
sixteen.

The host checks the earliest deadline before every selection. It rounds
the remaining interval up to milliseconds and caps a single wait
at one hour, following the cap in `prottick`. After a timeout or
an interrupt it checks the clock again. The winning timer returns
the reading that made it due. Withdrawal frees the record without
writing an output. If time cannot be read, that timer fails.

## Listening with no active clients

`service.admit` ticks the queue before waiting for a peer. If the
tube has a deadline, the listener waits for either event. A timer
supplies the time for the next tick. With no deadline the listener
waits only for a connection. Use this control when there are no
active clients that can change the next deadline.

## Serving connections

`service.serve` borrows the listener and shared queue. It takes the
maximum job size and an admission budget. `continuous` keeps
listening until failure or cancellation. `connections` stops after
the given number of admissions and lets those workers finish.

While admitting with active clients, the service waits for an
accept, a finished member, an earlier deadline from a worker
or the current alarm. It reads the tube again on each wake.
With no clients left it runs the idle listener.
The end reports why admission ended, the number admitted and the
number of issues. A disconnect or cancellation is ordinary. A
failed close counts once even if the request also failed. An
unbalanced waiting table adds one issue after the last join.

A departing peer gives up its seat first, so that no job can reach
it. Its reserved jobs then go back to their tubes, its watches end,
and last its use of the selected tube.
When such a peer holds reservations and another worker is waiting, a clock reading supplies the time of any new claims.
A failure to read that clock or dispatch those jobs leaves the
remaining claims to be returned without delivery. The worker
reports `stalled` even if closing the socket also failed. The
service stops admission and cancels outstanding waits so that
no worker has to wait for work left ready. During cancellation
or an admission failure a stalled worker adds one issue and
the original reason for stopping stands.

Once a finite budget runs out, the service drops the accept
from this wait. It continues to check the clock until the last
worker finishes. A due job can reach a waiting worker even
while the producer's reply is blocked.

From `v2`, run `cargo test --test beanstalkd_socket the_service_collects`.
The test listens on loopback. A producer and another client can
finish while the first peer has sent only `p`. The client that
finishes last can see the replacement of a deleted job. The test
also stops a continuous run with two clients waiting on reads.

## Starting the server

`server.start` takes the port and maximum job size. It caps the
size at 1,073,741,824 bytes as in [the original option parser](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/util.c#L173-L180).
Once listening, it announces the loopback address and actual port.
It runs until cancellation or a service error and then closes
the listener.

The host shares the settings server's signal handlers. Once a stop
has been recorded, completing a pending read, write, accept or
timer returns `cancelled` without doing I/O. If a system call
already transferred data, its result stands.

The set of sockets includes the signal pipe while the handlers are
installed. A stop can therefore wake an idle listener.

Before anything else `host/heap.c` uses one block of a megabyte. The GNU C
library then keeps up to two megabytes at the end of its heap, where it
would keep 128 KiB. A job of 60,000 bytes passes through several blocks of
its size. Without this the library gave them all back after each
job and the next one had every page cleared again, which took half as long
again. `heap_test.c` counts the page faults.

Build with Clang and the V2 compiler. From `v2`, run

```sh
cargo build --locked --release --bin vn2
applications/beanstalkd/host/build.sh target/release/vn2 /tmp/queue
/tmp/queue -p 0
```

The first line on stdout gives the address, for example
`127.0.0.1:51345`. Without options the server listens on
`127.0.0.1:11300` and accepts jobs up to 65,535 bytes.
`-p 0` requests an available port. Use `-z` to change the
job limit. Both numbers use unsigned decimal notation.

Use `-l 127.0.0.1` for loopback or `-l unix:path` for a Unix
socket. The last `-l` wins. A local listener accepts a valid
`-p` option and leaves the port unused. The caller supplies
the name, so the readiness line is simply `unix` even if the
name contains a newline. A failed announcement stops the server.

To run a local listener in a new private directory, use

```sh
dir=$(mktemp -d) || exit 1
/tmp/queue -l "unix:$dir/queue"
rmdir "$dir"
```

A server that stops normally removes its socket, and one that starts takes
the name of a killed server ([local socket ownership](#local-socket-ownership)).

Send SIGINT or SIGTERM to stop accepting, cancel pending
operations and close the connections. A second stop signal forces
an immediate exit. Send SIGUSR1 to refuse new jobs without stopping
the server. The change lasts until the process exits. Existing
jobs remain available. A put already in progress gets `DRAINING`
after a valid trailer, even if its header arrived before the signal.
Format, size and trailer errors keep their own replies.

Run `cargo test --test beanstalkd_server` to exercise the process.
[Its time beside the original's](../../../experiments/queue_server/README.md)
is measured under eleven loads.

## Keeping jobs on disk

```sh
/tmp/queue -b DIRECTORY -s 10485760
```

With `-b` the server writes every put, deletion, burial, delayed release and
kick to numbered files in that directory before it answers, and brings the jobs
back when it starts again. The directory must exist, and only one server at a
time can use it. `-s` sets the size of a file, from 4 to 2,147,479,552 bytes; the
size here is the one it takes without the option. A job and its deletion must
fit into one file: 174 bytes, the name of the tube and the body. A larger job
gets `OUT_OF_MEMORY`.

- *Old files.* After each record, and when it starts, the server removes the files
  that no job needs any more: the oldest ones, up to the first that holds the body of a
  job. While the files take three times the space that the jobs need, it also copies
  jobs out of the oldest file to the end of the log. The rule is the original's, and
  `binlog-records-migrated` counts the copies. The original removes the old file before
  it writes the copy, so that a crash in between loses the job. Here the copy is
  written first and, unless `-F` is given, synced. If a file cannot be removed, it and
  all later ones stay and the server goes on. It tries again after the next record.
- *IDs after a restart* go on from the highest one in a file that is left, as in the
  original. When the jobs with the highest IDs are deleted and their files are gone,
  the same IDs are given again.
- *Deadlines in the log.* A record has a deadline if the job is delayed, and 0
  otherwise. The original leaves the last deadline that the job had. Neither server
  reads the field of a job that is not delayed.
- *A killed server.* A record that was not finished is ignored at the next
  start. No client had an answer for it.
- *Damaged files.* Any other fault stops the start with the name of the file and
  the byte, and changes nothing. The original warns, leaves out the rest of
  that file and starts without its jobs.
- *A failed write* stops the server: the client gets no answer, and the other
  connections are closed. The original warns, goes on without its log and
  answers `INSERTED` for jobs that a restart loses.
- *A full disk.* If a command cannot reserve its space, it alone is refused:
  `OUT_OF_MEMORY` for a put and a delayed release, `INTERNAL_ERROR` for a burial,
  `NOT_FOUND` for the kick of one job. A batch of kicks reports the jobs it has
  moved. A worker keeps the reservation of the job it could not bury or release.
  In the original nobody can use that job any more until a restart, and a
  refused kick is counted.
- *Power failures.* The server calls `fsync` after a record if the last call is at
  least 50 milliseconds old. `-f MS` sets another interval, `-f 0` calls it for
  every record and `-F` never. What was written after the last call can be lost
  when the machine stops, but not when only the server does. A call covers every file
  written since the last one. The original syncs the current file alone, so its interval
  says nothing of the last records in the file before. A start syncs the files that
  stay before it removes others. A failed call is
  reported, and the client gets its answer all the same. If the call was to cover a
  copy, no file is removed until the next start.
- *A port in use* is found before the log is opened.

## Running upstream tests

With a local clone of [beanstalkd](https://github.com/beanstalkd/beanstalkd)
containing revision `25085c5f` and the executable above, run from
`v2` with `clone` set to the clone's directory

```sh
applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue
```

The runner uses Git, tar and GNU Make. It exports the pinned tree
and builds in a temporary directory. `CC` chooses the compiler and
`TEST_CC` can select a different compiler for `testserv.c`. For
the measured run on macOS, the command was

```sh
MACOSX_DEPLOYMENT_TARGET=15.0 CC=clang TEST_CC=gcc-15 \
    applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue
```

Both runs print 54 dots and `PASS`. The selection covers unknown
commands, recovery after a long header, job size, priority and
delay, peeking, deleting a ready job, kicking a delayed job by
ID, job reports, tube reports and malformed requests. In
`delayed_to_ready` the job changes queues while the total stays
at one. The tests for `reserve-job` take a ready, delayed
or buried job and refuse a second claim. Two more tests try
to touch and release a missing job. The script names the
individual cases.
The startup macro selects the executable. In `put_in_drain` the
test sets drain mode before starting the server. The upstream
child inherits it across fork. The port runs a new executable,
so its adapter remembers the request, sends SIGUSR1 and waits
for `draining: true` over a separate setup connection. The test
still checks the original reply to its own put.

Nine more cases exercise a waiting worker. They kick buried
jobs by count or ID, try deletion by another client, time a
pause, end a pause, check both deadline warnings and return
a job on close or quit. The maximum size test transmits
1,073,741,825 body bytes on each connection. Expect that volume
of loopback traffic when running the selection. The two servers
return `JOB_TOO_BIG` after the oversized body and its trailer.

Eight cases use named tubes: `multi_tube`, `underscore`, `2cmdpacket`,
`stats_tube`, `reserve_with_timeout_2conns`, `list_tube`,
`use_tube_long` and `longest_command`. To run only these, give
`--named` after the executable.

`peek_ok_unix` and `unix_auto_removal` use a Unix socket; `--unix` runs
only these. The second starts a server twice on one path. The port removes
its socket when it stops, so the case passes without the
[takeover](#local-socket-ownership) that it is named after.

`--binlog` runs six cases on the log: `binlog_empty_exit`, `binlog_bury`,
`binlog_basic`, `binlog_size_limit`, `binlog_allocation` and `binlog_read`. They
start a server twice on one directory.

The two cases on a full disk need a server whose files cannot grow. From `v2`

```sh
applications/beanstalkd/tests/log_full.sh target/release/vn2 "$clone"
```

builds both servers with a pattern of failures, runs `binlog_disk_full` and
`binlog_disk_full_delete` and then compares six more requests under three
patterns.

The three selections cover 62 of the 63 cases in `testserv.c`. The last one reads
the log of version 1.4.6 and earlier.

`tests/both.sh "$clone" /tmp/queue` runs both selections and then the
twelve clients of the sections below that end by themselves. The job
`queue` of the workflow `.github/workflows/v2.yml` does the same on
Linux for every push to `main` that changes `v2`, and lets
[each server read the other's log](#the-log-beside-the-original).

On Linux the script leaves out four clients, `stall`, `cross_lease`,
`copy_lifetime` and `reader`. Each waits for the deadline of a quiet
connection, and the original server loses such timers there. `conn_timeout` (`prot.c:1861`)
takes a connection whose time has come, reads the clock again and
stops at `deadline_at >= nanoseconds()`. The clock counts
microseconds. Where the second reading is the deadline itself, the
function returns without scheduling the connection again, and its
reservation expires only when the peer sends something. The wait on
Linux is cut to whole milliseconds (`linux.c`), so the server polls
through the last one and often meets that microsecond. Forty runs of
`stall` against the original on a hosted Linux runner lost 66 timers
in 37 runs, each with the clock equal to the deadline. With `>` in
place of `>=` forty runs lost none. Of 25 runs of each client against
the original there, 24 of `stall` failed and all of `copy_lifetime`
and `reader`. `cross_lease`, which waits for a single such deadline,
failed in none and is left out for the same cause. All 100 against
the port passed. The port takes a deadline as due
from the reading that reaches it, and runs the four exercises on
Linux in `cargo test --test beanstalkd_server`.

## Three clients

A separate local client exercises binary payloads, a split verb,
both kicks, all four peek forms, deletion, reuse and quit with
three connections. From `v2`, using the same compilers as above

```sh
rustc --edition 2024 applications/beanstalkd/tests/client.rs -o /tmp/queue-client
MACOSX_DEPLOYMENT_TARGET=15.0 CC=clang TEST_CC=gcc-15 \
    applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue /tmp/queue-client
```

Each server printed one dot and `PASS`. The client checks that a
failed trailer spends an ID, and a malformed header or a job over
the configured limit leaves the next ID unchanged.
It checks a tube report with one ready and two delayed jobs.
After four deletions it reads the report with three clients,
then two, then one, waiting for EOF on each closed connection.
Each report comes between a request for a missing tube and a
query for the current tube name.

## Job IDs across connections

The server assigns the ID at a valid put header within the size
limit. A disconnect or bad trailer releases the unfinished slot.
A second producer can finish first and still get the higher ID.

The directory supports split puts. `jobs.begin` issues a ticket
for a header, `jobs.finish` makes its bytes available by ID and
`jobs.discard` gives the slot back. A ticket cannot finish or
discard an already published job or a later occupant.

`session.begin_on` records the tube that the producer has selected and
the creation time of the header; `session.begin` selects the default. The
connection keeps its use of the tube while it waits for the rest of the
body. `session.finish` finds the tube by the number in the pending row,
copies the bytes and measures the delay from that second time.
`session.discard` releases an unfinished slot.
A job with an earlier ID wins a tie on priority even if the
other body arrived first.

## Looking up a tube

The [name study](../../../experiments/collections_review/tube_names/README.md)
compares three ways to find a tube while retaining the observable order
of the list. The port scans the listing up to 159 tubes and keeps an
ordered index from the 160th.

The [list writer](listing.rails) takes a name at a time in the
caller's order. It counts the opening `---` line and the LF after every
line. The CR LF after the document is outside the announced count.

The server starts with `default`. `list-tubes` and
`list-tubes-watched` return a document, and `list-tube-used` returns a
`USING` line.

`use` and `watch` create a tube that does not exist yet. A name is
watched once: `watch` gives the same count when it is repeated.
Ignoring the only watch returns `NOT_IGNORED`, and ignoring a name
that is not watched leaves the count as it is. A tube goes when no
job, connection or outgoing reply needs it any more.

A `pause-tube` command sets the timer of the tube that it names
before replying `PAUSED`. An unknown name returns `NOT_FOUND`
without consulting the clock. The timer survives a failed write.

## Reading a job's state

[inspect.read](inspect.rails) takes a job ID and returns a copy of
the metadata for the supplied tube. A delay is a recorded duration,
so it can remain nonzero after a job is ready. Only an outstanding
lease or a delayed entry supplies a deadline.

### Checking the job clock

From `v2` with `vn` set to the V2 executable, run

```sh
out=$(mktemp -d)
source_file=tests/beanstalkd/job_stats.rails
for bits in 32 64
do
    "$vn" emit-c "$source_file" --usize "$bits" > "$out/module.h"
    "$vn" emit-llvm "$source_file" --usize "$bits" > "$out/module.ll"
    for level in 0 2
    do
        clang -std=gnu11 -O"$level" -Wall -Wextra -Werror -Wno-override-module \
            -I"$out" "$out/module.ll" applications/beanstalkd/tests/seconds.c -o "$out/probe"
        "$out/probe"
    done
done
```

All four runs printed `100000 triples, four job states`. Two further
runs with `-O1 -fsanitize=address,undefined` on the C driver gave
the same output. The driver requires a C compiler with `__int128`.

The writer checks a complete tube name before quoting it and prints
the current state and counters. It reports file number zero for
a job without a record in a log.

### Reading a report over the wire

`stats-job ID` returns the document for a live job after the queue
has processed due entries. A missing, deleted or still arriving job
gets `NOT_FOUND`. The ID is spent at header acceptance. The job
becomes visible to queries only when the body is complete.

The three-client exchange also checks tube lists and the name in
use, watch counts, the last-watch refusal, pause replies and a full
job report followed by another command. The only variable field in
that document is the age in whole seconds. The client measures the
interval around the put and the report to bound it.

## Tube statistics

`total_jobs` counts completed puts for the life of the tube.
`total_deletes` counts successful deletions, including a deletion
by a reservation owner. A producer can spend an ID without adding
to the first counter. A failed delete leaves the second unchanged.

Call [tube_stats.job_counts](tube_stats.rails) after completing a queue
operation. It reads the live total and queue sizes without walking
job bodies. A job temporarily detached during a transfer would look
like a reservation at that point.

`client.join` consumes an accepted socket. On success it gives you
a peer with one use, one watch and a ticket for its waiting seat.
Pass the peer and the same waiting table to `client.close` after
ending any wait. On failed admission the socket has already
been closed or the close has failed. Do not retry the close.

The service creates the [shared table](wait_hall.rails) before
the first worker and closes it after joining the last. If admission
fails, it cancels and drains other workers. The accepted count
includes the socket that could not join. A new connection can use
a vacated seat. Its ticket carries a fresh owner number.

After a tick, `session.tube_report` takes the same time and returns
the name, job counts, users, watchers, waiting clients, pause count
and whole seconds for the duration and time left. The result can
outlive the opening of the shared queue.

`tube_stats.write` checks the tube name and returns an owned
reply for `transport.send`. The length on the `OK` line excludes
the final CR LF.

`stats-tube default` asks the server for this report. A missing
name gives `NOT_FOUND`. Repeating `use default` or `watch default`
leaves the client counts unchanged.

If a reply takes several writes, its counts are those at the
request. The next report sees jobs and disconnections that
occurred while the first one was being written.

## Checking the server counters

Compile a second client from `v2`. Use the same clone, server
build and compiler settings as in [the upstream test](#running-upstream-tests).

```sh
rustc --edition 2024 applications/beanstalkd/tests/observe.rs -o /tmp/queue-activity
MACOSX_DEPLOYMENT_TARGET=15.0 CC=clang TEST_CC=gcc-15 \
    applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue /tmp/queue-activity
```

The client observes two connections through 22 pairs of reports.
It checks malformed and rejected puts, a successful put, missing
and successful deletes and pauses, both kicks and disconnection.
The same client runs against both servers. A `stats` request
counts itself, first moves due jobs and then takes a snapshot.
The server returns `INTERNAL_ERROR` for a failed process read or
an invalid sample. The next request can use the same connection.

A peer takes the producer role at the first accepted put header.
The command itself counts earlier, once its four numbers have
been read. A timed-out job increments its own count and the
directory's lifetime count. Deleting a job leaves the lifetime
count in place.

The current jobs are added over all the tubes in the listing. The
numbers of jobs put and deleted belong to the pool and outlive a
tube. A waiting connection counts once in `current-waiting`, and
once on each tube that it watches in the reports of those tubes.

The [native process adapter](host/process.c) keeps one public
instance ID for a server run. It reads the CPU counters on each
request. The names come from the node name, version and machine
fields of `uname`. The test uses controlled failures and compares
two samples against the running process without logging its names.

The process test also runs this observer on a fresh instance.
The parent checks the PID against the child it started. The
standalone client checks a positive and stable PID. Both check
the order of the 51 keys, the CPU readings and the stability
of the identity fields.

One oversized body contains a complete `quit` line. The test
requires the server to skip the body and its CR LF, keep the
connection open and answer the next `peek`. The two reports
separate bad durations from bad tube names when counting pauses.

## Comparing drain mode

From `v2`, with `original` pointing to the upstream executable
built from the revision above, run

```sh
rustc --edition 2024 applications/beanstalkd/tests/drain_client.rs -o /tmp/queue-drain
/tmp/queue-drain upstream "$original"
/tmp/queue-drain port /tmp/queue
```

The driver signals only the child it started. It waits for two
producers before signaling and for the server to report drain mode
before finishing an upload. Both executables passed 20 consecutive
runs. The process test includes the same exchange against the port.

## Reading the upstream log layout

Use the pinned upstream commit from the start of this file. From
`v2`, with `clone` set to the path to its checked-out tree, run

```sh
clang -std=gnu11 -Wall -Wextra -Werror -I "$clone" \
    applications/beanstalkd/tests/log_layout.c -o /tmp/queue-layout
/tmp/queue-layout
```

The measured columns below are the field, its offset within
`Jobrec` and its width in bytes.

```text
version 7, int 4, Jobrec 80
id 0 8
pri 8 4
delay 16 8
ttr 24 8
body_size 32 4
created_at 40 8
deadline_at 48 8
reserve_ct 56 4
timeout_ct 60 4
release_ct 64 4
bury_ct 68 4
kick_ct 72 4
state 76 1
little endian, five states, 84 bytes per short record
```

The four-byte name length precedes the name and the 80 bytes
above. A full record also has a body ending in CR LF. A zero
name length denotes a short update with neither name nor body.
The upstream layout depends on its C target. The port targets
the measured little-endian layout at both V2 index widths.

## Restarting upstream with a rewritten log

From `v2`, set `clone` to an upstream clone containing the pinned
commit. With `target/release/vn2` built as above, run

```sh
(
    set -eu
    d=$(mktemp -d)
    trap 'rm -rf "$d"' EXIT
    git -C "$clone" archive 25085c5f090031fd7110613a77fd6f816681d801 > "$d/src.tar"
    tar -xf "$d/src.tar" -C "$d"
    MACOSX_DEPLOYMENT_TARGET=15.0 make -C "$d" CC=clang beanstalkd
    a=applications/beanstalkd
    rustc --edition 2024 -D warnings "$a/tests/log_roundtrip.rs" -o "$d/restart"
    for width in 32 64
    do
        target/release/vn2 emit-c "$a/log_frame.rails" --usize "$width" > "$d/module.h"
        target/release/vn2 emit-llvm "$a/log_frame.rails" --usize "$width" > "$d/log.ll"
        clang -std=gnu11 -Wall -Wextra -Werror -Wno-override-module -O2 \
            -I "$d" "$d/log.ll" "$a/tests/log_copy.c" -o "$d/copy"
        "$d/restart" "$d/beanstalkd" "$d/copy"
    done
)
```

Each width printed

```text
4 full, 5 short, 807 bytes. Both restarts agree on all four jobs and the next ID.
```

For the other builds replace `-O2` by `-O0` or by
`-O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer`.
The driver takes a single 4 KiB segment on standard input and writes
the used prefix. Only the test driver has this size limit. Upstream
writes the original log and recovers both copies.

## Which records survive restart

With `upstream` set to the executable built from the pinned commit
and the current directory set to `v2`, run

```sh
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_recovery.rs -o /tmp/recover
/tmp/recover "$upstream"
```

```text
First buried 2 -> 1, buries 1 -> 2, priority 2 -> 13, total jobs 5 -> 0, next ID 6
```

With the port's executable as a second argument the program lets each server
write four logs, in files of 184, 256, 512 and 4,096 bytes, and starts both
servers on each. It prints

```text
8 queues and 16 restarts, every reader recovered four jobs and issued ID 6
```

The priority is that of job 3. Upstream writes a release to the log
only for a nonzero delay. A kick does write an update, so job 4 is
ready despite still reporting a delay of 3,600 seconds. Job 5 was
deleted. The restart test checks both job and tube reports.

## Job size at restart

With the same upstream build, from `v2` run

```sh
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_limit.rs -o /tmp/log-limit
/tmp/log-limit "$upstream"
```

The columns are the payload size in bytes, the reply from a server
with `-z 16`, the result of `peek 1` on restart with `-z 16` and
the result on a fresh copy at the default limit. Each row uses a
fresh directory. The test checks the returned payload too.

```text
13 | INSERTED 1 | FOUND 1 13 | FOUND 1 13
14 | INSERTED 1 | FOUND 1 14 | FOUND 1 14
15 | INSERTED 1 | NOT_FOUND | FOUND 1 15
16 | INSERTED 1 | NOT_FOUND | FOUND 1 16
17 | JOB_TOO_BIG | NOT_FOUND | NOT_FOUND
```

Upstream printed two warnings that data might be missing.
[The put handler](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L1326-L1346)
compares the requested bytes with the limit and adds two for CR LF
afterward. [The file reader](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/file.c#L224-L240)
compares the stored size, including CR LF, with the same limit.
The Rails reader deliberately compares the payload length on both
paths. It reports an oversized record with its offset.

`log_interop.rs` takes the port's executable and the original and starts each on
the other's logs, with limits of 13, 16 and 65,535 bytes. It prints

```text
60 restarts, 30 recovered, 6 refused, 12 missing upstream, 12 never inserted
```

The port refuses to start where a job in the log is over its limit. The original
starts, and an accepted job is missing.

## Replaying two upstream files

From `v2`, with `upstream` set to the pinned executable, run

```sh
cargo build --locked --lib
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_replay.rs \
    --extern villanelle_v2=target/debug/libvillanelle_v2.rlib \
    -L dependency=target/debug/deps -o /tmp/log-replay
/tmp/log-replay "$upstream"
```

```text
Two upstream segments, 290 and 445 bytes used. Both files and second alone agree at both widths.
```

With both files, job 4 is ready, job 2 delayed and job 1 first
among the two buried jobs. Its four bytes are `61 00 ff 62` in
hexadecimal. With only the second file, the two short updates
have no job to change. Only job 4 remains. The next ID is 6
in either case.

The test reads the segments and hands them to Rails.

## Reading a log written by 1.4.6

Run from the repository root with the executable from
[the upstream comparison](#restarting-upstream-with-a-rewritten-log)
in `upstream`. For the historical writer the following build
uses GNU C and libevent 2.1.13. The compatibility header reads
stdio before the old debug macro and selects the callback
member by its current name. The checkout stays unchanged.

```sh
(
    set -eu
    d=$(mktemp -d)
    trap 'rm -rf "$d"' EXIT
    git clone --quiet --depth 1 --branch v1.4.6 https://github.com/beanstalkd/beanstalkd.git "$d/old"
    test "$(git -C "$d/old" rev-parse HEAD)" = b4dbe7ec2ac6193c262b49cfdaede31a1af0e5f5
    printf '%s\n' '#define VERSION "1.4.6"' '#define HAVE_STDINT_H 1' > "$d/config.h"
    printf '%s\n' '#include <stdio.h>' '#include <event.h>' \
        '#define ev_callback ev_evcallback.evcb_cb_union.evcb_callback' > "$d/compat.h"
    (
        cd "$d/old"
        gcc-15 -include ../compat.h -std=gnu11 -I .. $(pkg-config --cflags libevent) \
            -O2 -Wall -Werror beanstalkd.c binlog.c conn.c job.c ms.c net.c port.c \
            pq.c primes.c prot.c tube.c util.c $(pkg-config --libs libevent) -o ../legacy
    )
    rustc --edition 2024 -D warnings v2/applications/beanstalkd/tests/log_legacy.rs -o "$d/compare"
    "$d/compare" "$d/legacy" "$upstream"
)
```

```text
Version 5: 558 bytes used, 4 full records, 2 updates. Buried 1, delayed 2, ready 3, next ID 5.
```

Both programs run on loopback. The historical writer emits the
binary body and its CRLF only in the full record. The short
burial sets the priority to 17. Recovery counts the burial again.

## Replaying a version change

Build the library as for [two current files](#replaying-two-upstream-files).
In [the 1.4.6 build](#reading-a-log-written-by-146), use an absolute
path for `upstream` and add these lines before leaving the subshell
that holds the historical executable.

```sh
cd v2
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_mixed.rs \
    --extern villanelle_v2=target/debug/libvillanelle_v2.rlib \
    -L dependency=target/debug/deps -o "$d/mixed"
"$d/mixed" "$d/legacy" "$upstream"
```

```text
Version 5 then 7, 558 and 184 bytes used. Ready 3 then 5, delayed 2, first buried 1, next ID 5 then 6.
```

After the first recovery the newer writer puts job 5 and buries
job 3. Its 84-byte update has no payload. Only the older file
has job 3's body. A second recovery must still find the job.

## Which file holds a job

From `v2`, with the same pinned upstream executable, run

```sh
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_files.rs -o /tmp/log-files
/tmp/log-files "$upstream"
```

```text
Job 1 stayed in file 1 across a short update in 2. File 3 received the full job. Oldest file 2, current file 4.
```

A short burial leaves the job's `file` alone. A full migration
changes it. The comparison also checks the five log fields
of `stats` before and after the migration and on restart.

The segment reader takes the file number alongside the bytes.
It records the number on new and replacement full records. Short
updates retain it. Jobs supplied without a file start with zero.

## The original version 5 test

The upstream test looks for a version 1.4.6 executable on
`PATH` and skips if it cannot find one. The driver requires
that executable, restricts it to loopback and checks that it
ran. From the repository root with `clone` set to the upstream
Git clone and `writer` to the [old executable](#reading-a-log-written-by-146),
run

```sh
CC=clang TEST_CC=gcc-15 sh v2/applications/beanstalkd/tests/log_original.sh "$clone" "$writer"
```

This command fails on the pinned upstream server. The first
report after restart contains a quoted name. The original
substring check still requires the name without quotes.

```text
cttest_binlog_v5: failure
testserv.c:330: test: strstr(line, sub)
1 failures; 0 errors.
```

The [test](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/testserv.c#L1918-L1929)
and [report writer](https://github.com/beanstalkd/beanstalkd/blob/25085c5f/prot.c#L211-L220)
are unchanged. This test remains outside the 52 passing cases.

## Comparing the current job reports

Run as for [the version change](#replaying-a-version-change),
using the following command and program in `v2` inside the same
subshell with `d` and `upstream` set.

```sh
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_reports.rs \
    --extern villanelle_v2=target/debug/libvillanelle_v2.rlib \
    -L dependency=target/debug/deps -o "$d/reports"
"$d/reports" "$d/legacy" "$upstream"
```

```text
Version 5, tube test, 191 bytes used. Two quoted reports from file 1 agree at both widths.
```

The test gives Rails the bytes from 1.4.6. It compares both
job documents with what the pinned server sent after restart.
A request that crosses a visible change of second fails the
test because the two observations would be ambiguous.

## Competing log writers

From `v2`, with `upstream` the executable built from `25085c5f`
and `d` an empty temporary directory, run

```sh
host=applications/beanstalkd/host
clang -std=gnu11 -Wall -Wextra -Werror -O2 -I "$host" -c "$host/directory.c" -o "$d/directory.o"
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_lock.rs \
    -C "link-arg=$d/directory.o" -o "$d/locks"
"$d/locks" "$upstream"
```

```text
Upstream exit 10. Host refused a live writer and reopened after shutdown.
```

The test puts and peeks one job while the pinned server holds the
lock. It compares the bytes of its first segment before and after
the directory host next takes and releases the lock.

## Which log names a restart reads

With the same directory and pinned executable as above, in `v2` run

```sh
rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_names.rs -o "$d/names"
"$d/names" "$upstream"
```

Among the output lines are

```text
"binlog.0" sets writer 1, replay Some(0)
"binlog.9" sets writer 10, replay Some(9)
"binlog.009" sets writer 10, replay None
"binlog.9.tmp" sets writer 1, replay None
File 2 then 10 restores the buried job and starts file 11.
```

Here `Some(n)` means the pinned server recovered the job from file
`n` and reported it in `stats-job`. The eleven missing-file
warnings come from the pinned reader trying the decimal spelling
and each missing number between 2 and 10.

## Reading a numbered segment from disk

In [the 1.4.6 build](#reading-a-log-written-by-146), set `vn` to
the V2 compiler and add these lines in the outer subshell after
building the old server. Run them from the repository root.

```sh
a=v2/applications/beanstalkd
t=v2/tests/beanstalkd/replay_file.rails
rustc --edition 2024 -D warnings "$a/tests/log_read.rs" -o "$d/compare-reads"
for width in 32 64; do
    "$vn" emit-c "$t" --usize "$width" > "$d/module.h"
    "$vn" emit-llvm "$t" --usize "$width" > "$d/read-$width.ll"
    for opt in 0 2 san; do
        if test "$opt" = san; then
            set -- -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer
        else
            set -- "-O$opt"
        fi
        clang -std=gnu11 -Wall -Wextra -Werror -Wno-override-module "$@" \
            -I "$d" -I "$a/host" "$d/read-$width.ll" "$a/host/directory.c" \
            "$a/host/segment.c" "$a/tests/log_read.c" -o "$d/reader-$width-$opt"
    done
done
"$d/compare-reads" "$d/legacy" "$upstream" "$d"/reader-*
```

All six builds printed the same line.

```text
Twelve reads agreed. All seven files unchanged.
```

## When the writer changes

Set `upstream` to the pinned server. Run from the repository root.

```sh
(
    set -eu
    d=$(mktemp -d)
    trap 'rm -rf "$d"' EXIT
    rustc --edition 2024 -D warnings v2/applications/beanstalkd/tests/log_space.rs -o "$d/space"
    "$d/space" "$upstream"
)
```

```text
Limit 4095, file 2 opened at 19, first used at 28, closed file 1 has 3865 bytes.
Limit 4096, file 2 opened at 19, first used at 28, closed file 1 has 3865 bytes.
Limit 4097, file 2 opened at 19, first used at 28, closed file 1 has 3865 bytes.
Limit 7679, file 2 opened at 34, first used at 53, closed file 1 has 7440 bytes.
Limit 8192, file 2 opened at 37, first used at 57, closed file 1 has 8012 bytes.
Limit 8193, file 2 opened at 37, first used at 57, closed file 1 has 8012 bytes.
Limit 601, full records in files 1, 1, 2, 3, 5. All five jobs survived restart.
```

In the first six cases each of the sixty jobs has 50 payload bytes.
At a configured size of 4,097 the zero-filled file has 8,192
bytes. Only the configured space counts toward the next reservation.

At 601 bytes the five payloads grow by 67 bytes each. File 4
opens during the fourth put. During the fifth the writer closes
files 3 and 4 and writes the record in file 5. File 4 keeps only
the version word. After restart the test reads all five bodies.

## Restarting on files written by the port

Build the library as for [two current files](#replaying-two-upstream-files).
Set `vn` and `upstream` to absolute paths for the compiler and
the pinned server. From the repository root run

```sh
(
    set -eu
    d=$(mktemp -d)
    trap 'rm -rf "$d"' EXIT
    a=v2/applications/beanstalkd
    t=v2/tests/beanstalkd/log_append.rails
    for width in 32 64; do
        "$vn" emit-c "$t" --usize "$width" > "$d/module.h"
        "$vn" emit-llvm "$t" --usize "$width" > "$d/write-$width.ll"
        for opt in 0 2 san; do
            if test "$opt" = san; then
                set -- -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer
            else
                set -- "-O$opt"
            fi
            clang -std=gnu11 -Wall -Wextra -Werror -Wno-override-module "$@" \
                -I "$d" -I "$a/host" "$d/write-$width.ll" "$a/host/directory.c" \
                "$a/host/writer.c" "$a/host/append.c" "$a/tests/log_write.c" -o "$d/emit-$width-$opt"
        done
    done
    cd v2
    rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_write.rs \
        --extern villanelle_v2=target/debug/libvillanelle_v2.rlib \
        -L dependency=target/debug/deps -o "$d/compare"
    "$d/compare" "$upstream" "$d"/emit-*
)
```

The first line appeared six times, once per build.

```text
Original server recovered jobs 1 to 4, next ID 6.
Rails read 290 and 445 bytes at both widths. Job 3 still belongs to file 1.
```

The delayed job has a fixed deadline of 4,100,000,000 seconds
since the epoch. The test assumes a clock before that deadline.

## Interrupting a burial

Build the V2 library and set `vn` as for [the restart
test](#restarting-on-files-written-by-the-port). Run from the
repository root.

```sh
(
    set -eu
    d=$(mktemp -d)
    trap 'rm -rf "$d"' EXIT
    a=v2/applications/beanstalkd
    t=v2/tests/beanstalkd/log_append.rails
    "$vn" emit-c "$t" --usize 64 > "$d/module.h"
    "$vn" emit-llvm "$t" --usize 64 > "$d/write.ll"
    clang -std=gnu11 -O2 -Wall -Wextra -Werror -Wno-override-module -I "$d" -I "$a/host" \
        "$d/write.ll" "$a/host/directory.c" "$a/host/writer.c" "$a/tests/log_interrupt.c" \
        -o "$d/stop"
    cd v2
    rustc --edition 2024 -D warnings applications/beanstalkd/tests/log_interrupt.rs \
        --extern villanelle_v2=target/debug/libvillanelle_v2.rlib \
        -L dependency=target/debug/deps -o "$d/interrupt"
    "$d/interrupt" "$d/stop"
)
```

With a direct write into the preallocated file the result was

```text
85 prefixes. Original 5, invalid 32, deleted 44, updated 4.
```

Only the port reads these files. Each writer exits after the
specified prefix has reached the operating system. This does
not simulate a power failure.

The same command now checks both the earlier unguarded prefixes
and the file left by the guarded writer. It prints

```text
Without the guard, 44 deletions. With it, job 1 kept at all 85 cuts.
After the last byte, priority 91.
```

A record whose first byte is still 255 ends its file at the next
start. The server had not replied to that command, and it writes
nothing behind such a record, so no reply is contradicted: a job
that was being stored is gone, and one that was being deleted is
back. The original stops at the same byte with a warning. Any other
damage refuses the start and names the file and the byte, where the
original leaves out the rest of the file and starts. Replacing the
first byte does not flush the file to stable storage.

## Observe the original writer's accounts

With `upstream_repo` pointing to the Git checkout containing
`25085c5f`, run from the repository root.

```sh
v2/applications/beanstalkd/tests/log_account.sh "$upstream_repo"
```

```text
12 workloads, 2302 snapshots. All offsets, reservations and live byte totals agreed.
```

This driver stops at reservation and write. It issues no maintenance
calls. Each line from the C driver has a phase (`I` at startup,
`R` before writing or `W` after), the current file number, total
reserved and live bytes, then one triple for each file still open
for writing. Each triple is the write offset, reserved bytes and
free bytes. The Rust test checks these counts against the operations
requested. It also checks the number of open files at the peak
and the number of reservations advancing more than one file.

Supply the compiler path as a second argument to compare the
[reservation model](../../tests/beanstalkd/log_model.rails) with
every line of that trace. The script builds the model with Clang
at levels 0 and 2 and with address and undefined behavior
sanitizers, each with 32-bit and 64-bit indices.

```sh
v2/applications/beanstalkd/tests/log_account.sh "$upstream_repo" "$vn2"
```

```text
6 model builds agreed at all 2302 observations.
12 workloads, 2302 snapshots. All offsets, reservations and live byte totals agreed.
```

The model simulates successful appends. Only the original driver
creates files. Compaction and sync are outside this comparison.

## Scan and recover a mixed directory

Set `legacy` to the 1.4.6 binary and `upstream` to the pinned
`25085c5f` binary. From the repository root run

```sh
v2/applications/beanstalkd/tests/log_start.sh "$vn2" "$legacy" "$upstream"
```

The pinned server logged 20 missing names. The checker printed

```text
Files 2 and 10. Four live jobs, next ID 6, next writer 24.
V2 rejected the damaged copy at file 10 offset 100.
```

The script calls the real reader at both index widths, optimization
levels 0 and 2 and with address and undefined behavior sanitizers.
For each inspection the driver checks the two requested numbers
and compares the input files with the original bytes. Only the
valid directory is given to the pinned server.

### Reservation order

The [connection ledger](held.rails) shares the directory's
slot positions and links. The [deadline heap](deadlines.rails)
orders by time and then original claim number. A touch keeps
that number. The same links that held a job in a tube's buried
list can now keep it in claim order on one connection.

Run the component tests from `v2` with
`cargo test --locked --test beanstalkd_jobs`. They exercise
the ledger outside the socket service.

### Which waiter receives a job

From the repository root, with the original server at revision
`25085c5f` built in `$upstream` and an empty scratch directory
`$out`, run the six-client test.

```sh
rustc --edition=2024 -D warnings v2/applications/beanstalkd/tests/dispatch.rs -o "$out/dispatch"
"$out/dispatch" "$upstream/beanstalkd"
```

The test starts the original on loopback with a temporary log
directory. Each of the six clients sends one reservation per
round. The producer waits for the tube to count each client
before the next one asks, then puts six jobs. In the last round
client 3 watches two tubes and gets its job from the second one.

```text
Jobs 1 through 6 went to [1, 2, 3, 6, 5, 4].
Jobs 7 through 12 went to [2, 3, 4, 6, 1, 5].
Jobs 13 through 18 went to [3, 2, 6, 1, 5, 4].
```

### Reserving by ID

Use the server built at `25085c5f` in `$upstream` and an empty
scratch directory `$out`. From the root, run

```sh
rustc --edition 2024 -D warnings v2/applications/beanstalkd/tests/holds.rs -o "$out/holds"
"$out/holds" "$upstream/beanstalkd"
```

```text
Six explicit claims during a pause. One disconnect returned job 2.
```

One client puts the jobs and checks reports while two workers
exchange ownership. A client cannot claim an already held job,
even its own. Only its owner can touch, release, bury or delete
it. A later successful claim transfers that right.

To compare the two servers, build the port as `/tmp/queue`
as above. From the root with the same `clone` and `out`, run

```sh
MACOSX_DEPLOYMENT_TARGET=15.0 CC=clang TEST_CC=gcc-15 \
    v2/applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue "$out/holds"
```

Each server printed one dot and `PASS`. The process test
in `beanstalkd_server.rs` runs this exchange on the port too.

### Reservation timers during an exchange

A connection keeps two orders of its reservations. A timer
returns the jobs whose deadlines have passed. Disconnect
returns the rest in claim order. A timer may win while a
header, a body or the tail of a reply is still on the wire.
Resume at the same byte in that case. The tests in
`v2/tests/beanstalkd/lease_peer.rails` start with reservations
made by the fixture.

### Waiting for bytes

From the repository root with the same clone, executable
and scratch directory as in [Reserving by ID](#reserving-by-id),
run

```sh
rustc --edition 2024 -D warnings v2/applications/beanstalkd/tests/stall.rs -o "$out/stall"
MACOSX_DEPLOYMENT_TARGET=15.0 CC=clang TEST_CC=gcc-15 \
    v2/applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue "$out/stall"
```

Each server printed one dot and `PASS`. The client checks
two expired reservations before the workers resume sending.
It leaves one unexpired job on the first worker and a
half-written put on the second.

### A slow reader

For this client, supply `--large` after the client path
to set both job limits to 8 MiB. From the repository root

```sh
rustc --edition 2024 -D warnings v2/applications/beanstalkd/tests/reader.rs -o "$out/reader"
MACOSX_DEPLOYMENT_TARGET=15.0 CC=clang TEST_CC=gcc-15 \
    v2/applications/beanstalkd/tests/upstream.sh "$clone" /tmp/queue "$out/reader" --large
```

Each server printed one dot and `PASS`. After the first 17
body bytes the reader waits for another client to observe
the timeout, delete the job and put its replacement.

To force the server to keep the remaining bytes until the
replacement job is present, run from `v2`

```sh
cargo test --locked --test beanstalkd_server the_sender_reoffers
```

The test host stops after writing 17 body bytes, checks the
withdrawal and retry and resumes the write when the server
offers `INSERTED 2` to the producer.

### Waiting for the next job

Send `reserve\r\n` to wait for the next job in the watched tubes,
or `reserve-with-timeout 3\r\n` to wait up to three seconds. Among
the ready jobs of tubes that are not paused and have a waiting
worker, the lowest priority number goes first, then the lowest job
number. The tube then chooses among its waiting workers in turn. A
timeout of zero still gives a ready job a chance. A worker gets
`RESERVED` with the job number and byte count followed by the body,
`TIMED_OUT` if its wait expires, or `DEADLINE_SOON` if it needs
to attend to an earlier claim. A client that closes only its
sending half while waiting can still read `TIMED_OUT` and the
replies to commands already sent.

A worker that finds a ready job takes it at once
([prompt.rails](prompt.rails)). It looks through its watched tubes once
for the job that a dispatch would give out next, and enters no line.
Three cases go the longer way: no tube has a job, the server
has stopped handing them out, or a worker already waits in the line of the
tube that has the job, and is then served first. The 238 runs of
`v2/tests/beanstalkd/prompt.rails` compare the choice with a model of the
rule: priority, then number, over ready, delayed and paused tubes.

A worker that waits and the producer that wakes it are two tasks, which can
take turns in either order. The worker keeps
its receiver until it recovers its ledger, even on cancellation.

From `v2` run

```sh
cargo test --locked --test beanstalkd_transport a_second_task_finishes_the_request
cargo test --locked --test beanstalkd_socket the_worker_withdraws_only
```

The first fixes the outcomes and host events of 118
schedules and checks the ready queue after disconnect.
The second observes shutdown, timeouts and half closes
on live sockets. The original server's behaviour over
TCP is recorded in [oracle 16.491](../../../docs/v2/oracle.md#16491-close-the-sending-half-during-a-reservation-wait-18-december-2026).

To check repeated assignments on a single tube, run

```sh
cargo test --locked --test beanstalkd_jobs two_rounds_assign
```

This calls dispatch directly. The six-worker cases check the
first two rounds of the [upstream client](#which-waiter-receives-a-job)
with a fresh reply link per reservation.

## Delivery inside one command

The two workers in this test register in a known order. They
observe a delayed kick, a buried kick, a departing owner and
a kick while paused. Run from the repository root with the
pinned executable in `original`, its clone in `clone` and a
temporary output directory in `out`.

```sh
a=v2/applications/beanstalkd
rustc --edition 2024 -D warnings "$a/tests/wake_order.rs" -o "$out/order"
"$out/order" "$original"
"$a/host/build.sh" vn2 "$out/queue"
"$a/tests/upstream.sh" "$clone" "$out/queue"
"$a/tests/upstream.sh" "$clone" "$out/queue" "$out/order"
rustc --edition 2024 -D warnings "$a/tests/hangup.rs" -o "$out/half"
"$a/tests/upstream.sh" "$clone" "$out/queue" "$out/half"
```

Both implementations delivered these pairs in order.

```text
Clients A and B received [1, 2].
Clients A and B received [3, 4].
Clients A and B received [6, 5].
Clients A and B received [7, 8].
```

The second client closes the sending half during an ordinary
or timed wait, with zero, one or forty commands behind it. Each
case gets `TIMED_OUT` before the queued replies. With the sending
half open the same input stays queued until the job arrives.
A full disconnect returns that job to the ready queue.

Both clients run as part of the server test. From `v2` run
`cargo test --locked --test beanstalkd_server the_queue_process_checks`.
See oracle 16.546 for the comparison with the old executable.

## Which names survive

From the repository root, with the original executable in
`original`, its clone in `clone` and a temporary build directory
in `out`, run

```sh
a=v2/applications/beanstalkd
rustc --edition 2024 -D warnings "$a/tests/tube_lifetime.rs" -o "$out/lifetime"
"$out/lifetime" "$original"
"$a/host/build.sh" vn2 "$out/queue"
"$a/tests/upstream.sh" "$clone" "$out/queue" "$out/lifetime"
```

The original leaves the server list in the order
`default A D B C`. The remaining client still watches
`default A B C D`. The same test now first uses `red`,
watches it and ignores `default`. The server lists both
names, but this client watches only `red`. The test also
crosses 160 live names and checks the order after removals
and additions. The port gives the same replies (oracle 16.603).

### A copy still in flight

```sh
rustc --edition 2024 -D warnings "$a/tests/copy_lifetime.rs" -o "$out/copy"
"$out/copy" "$original"
"$a/tests/upstream.sh" "$clone" "$out/queue" "$out/copy" --large
```

With a slow reader, deleting the last job still leaves the tube
listed while the server sends the copy. The original shows this
for both a peek and an expired reservation, and so does the port
(oracle 16.603).

## Jobs from several tubes

Three clients give work to a worker that waits on several tubes. They read
the job before any other command is sent, since a command can move the queue
too. With the variables of [Delivery inside one command](#delivery-inside-one-command)

```sh
for c in cross_tube cross_lease cross_watch; do
    rustc --edition 2024 -D warnings "$a/tests/$c.rs" -o "$out/$c"
    "$a/tests/upstream.sh" "$clone" "$out/queue" "$out/$c"
done
```

- `cross_tube` puts an earlier job on a second tube, shortens a pause, kicks
  one tube while a delayed job waits on the other, and lets two ready jobs of
  equal priority compete.
- `cross_lease` hands a job on after its owner's deadline, after a delayed
  release and after the owner quits with two jobs.
- `cross_watch` keeps a worker on 157 tubes while the directory passes 160
  names and shrinks again. The tube `blue` moves in the listing while a delayed
  job waits on it.

## Named tubes in the directory

The commands of a connection use the following operations.

- `tubes.create` puts default at slot zero. Names and scheduling
  state occupy parallel vectors. A watch stores the slot. A job
  stores the slot plus one. Listing positions can move while
  those references stay fixed.
- `membership.select` acquires the requested tube before dropping
  the old one. `watch` adds a name at most once. `ignore` leaves
  the last watch in place.
- `membership.retire` takes the watches off the client seat. After
  returning the jobs, call `finish` to drop the watches and then
  the tube used for puts. A user, watch, job or pending reply
  keeps its name alive. The default tube remains throughout.
- `tube_heads.rails` keeps the next ready job, delay and pause of every
  tube. One or two tubes are scanned; from the third on there are three
  heaps, which stay when tubes go. After changing a tube, call
  `session.refresh` with its slot in the same turn. Add and remove tubes
  through `tube_changes.rails`, which also refreshes a tube that moved
  in the listing.
- `tube_list.all`, `watched` and `used` build pending replies for
  the three listing commands. A client can see its watches in
  a different order from the server's list.

From `v2`, run `cargo test --test beanstalkd_jobs disconnect_drops_watch_zero`
for the two orders after a disconnect. The first case follows
the upstream client above.

## Local socket ownership

`listener.local` takes the bytes of a file name and gives a listener that
accepts and closes like any other. The host keeps a copy of the name. Use a
directory that nobody else can write to.

- *A name in use.* If another server listens there, or if the name belongs to
  something that is not a socket, the call fails and nothing changes. To find
  out, the host connects once. The other server sees a connection that ends
  without a command.
- *A name left behind.* A server that was killed leaves its socket. Nobody
  answers there, so the port removes it and takes the name. The original
  removes any socket it finds, also that of a running server.
- *Closing.* The port removes its own socket, and only if the name still has
  the device and inode of that socket.

Each check and the removal after it are two steps, and another process can
act between them.

## The log beside the original

Ten scripts compare the modules of the log with the pinned server. Each
compiles its driver six times, for 32-bit and 64-bit indices at `-O0`, at `-O2`
and with the address and undefined behaviour sanitizers, and works in a
directory of its own that it removes. From the repository root, with `vn2` and
`upstream` set to the compiler and to the server built from `25085c5f`

```sh
for t in oldest index history tubes real_put real_delete rotation preallocate session alter; do
    v2/applications/beanstalkd/tests/log_$t.sh "$vn2" "$upstream"
done
```

The original writes the files and the port reads them:

- `log_tubes.sh` has nine jobs in five tubes, with deletions and burials. Give
  [a 1.4.6 server](#reading-a-log-written-by-146) as a third argument to put
  the first six jobs in a file of version 5.
- `log_index.sh` has listings of 159 to 164 tubes, where the index of names
  begins, with removed and reused tubes.
- `log_oldest.sh` looks for the first file that a restart still needs.
- `log_preallocate.sh` compares the number of files that a start reserves, for
  13 file sizes and up to eight numbers of jobs, with the files that the
  original leaves in 92 restarts.
- `log_session.sh` has a first client read what those restarts recovered.

The port writes the files, and the original starts on them, reports the jobs
and takes a new one:

- `log_history.sh` writes two records of one job, the second after a change of
  its state.
- `log_real_put.sh` writes the first put after a restart, and
  `log_real_delete.sh` the first deletion.
- `log_alter.sh` writes a burial or a delayed release of a held job.
- `log_rotation.sh` writes jobs whose records and deletions end in another file.

`log_upkeep.sh` compares the two servers while they run. Both get the same 160 random
requests, and after each one the answers, the names and sizes of the files and four
counters have to agree. In every second run all jobs are deleted at the end. Then each
server starts on the log of the other, and the two have to report the same jobs and
give the same ID to a new one. A third argument sets the number of runs, 24 without it.

`log_retirement.sh` takes the compiler alone. It builds the server a second time with a
removal that fails for one file, starts it on a log of four files, and starts the
ordinary server on what is left.
