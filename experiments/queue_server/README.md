# The port of beanstalkd beside the original, under load

`load.rs` puts one of eight loads on a running queue server over its Unix socket and checks every
reply, so both servers are known to have done the same work. `measure.py` starts a new server for
each run, gives server and client a processor each, shuffles the runs and takes the medians of
seven rounds. From the root of the repository, on Linux:

```sh
python3 -B experiments/queue_server/measure.py out.csv original=BEANSTALKD port=QUEUE
```

The original is beanstalkd at `25085c5f`, built by Clang 18 with `-O2`. The port is
[v2/applications/beanstalkd](../../v2/applications/beanstalkd/README.md), built by its
`build.sh` with the same Clang.

## Results, 24 December 2026

Time that the client sees, port over original, on three hosted machines for each case. "Before" is
the port of batch 630 and "now" that of batch 640, on the same machines, so the lowest and the
highest of three medians are given.

| Load | Before | Now | Time outside the kernel, now |
| --- | ---: | ---: | ---: |
| `single`: put, reserve, delete, each after the reply to the last | 1.01 to 1.16 | 0.90 to 1.06 | 1.51 to 1.79 |
| `window`: the same with 64 commands under way | 0.87 to 1.10 | 0.57 to 0.73 | 1.12 to 1.55 |
| `deep`: 100,000 jobs wait in one tube, by random priorities | 0.88 to 1.14 | 0.61 to 0.87 | 1.13 to 1.42 |
| `delayed`: 100,000 delayed jobs, deleted in a random order | 0.84 to 1.14 | 0.61 to 0.95 | 1.16 to 1.59 |
| `tubes`: jobs in 500 tubes, and a worker that watches all | 1.32 to 1.75 | 0.37 to 0.39 | 0.30 to 0.34 |
| `large`: as `single`, with 60,000 bytes in each job | 1.11 to 1.26 | 1.06 to 1.20 | 3.14 to 3.92 |
| `clients`: as `single`, from 100 connections at a time | 0.94 to 1.34 | 0.74 to 1.03 | 1.70 to 2.32 |
| `waiters`: 100 workers wait, and each put wakes one | 2.39 to 2.53 | 0.93 to 1.11 | 2.04 to 2.94 |
| `single+log`: with the log on disk | 0.81 to 0.85 | 0.70 to 0.72 | 0.35 to 0.39 |
| `window+log` | 0.82 to 0.95 | 0.63 to 0.70 | 0.73 to 0.88 |
| `deep+log` | 0.93 to 1.16 | 0.75 to 0.93 | 1.15 to 1.54 |

`large` was timed again for batch 650, beside the port of batch 640 on four machines (two EPYC 9V45, an
EPYC 7763 and a Xeon 8573C):

| `large` | Port of batch 640 | Port of batch 650 |
| --- | ---: | ---: |
| Time that the client sees | 0.98 to 1.14 | 0.87 to 1.05 |
| Time outside the kernel | 1.95 to 3.04 | 1.04 to 1.97 |
| Peak memory | 1.12 to 1.13 | 1.10 to 1.11 |

`single`, `window` and `clients` were run beside it. Each took 0.98 to 1.03 times as long as with the
port of batch 640. The other loads were not timed again.

The machines of the first table are two EPYC 9V45, an EPYC 9V74, two Xeon 6975P-C and a Xeon 8370C. Peak memory
with 100 connections is 1.22 to 1.23 times the original's, where it was 2.27 to 2.34. In the other
loads it is 0.99 to 1.17 times.

The log is written to files in memory, and no file is synced. A disk is not measured.

The first port that was timed, that of batch 620, took 5.13 to 5.57 times the original's time for
`clients`, 4.20 to 4.75 for `waiters`, 1.43 to 1.75 for `tubes` and 1.50 to 1.60 for `large`.

## What was repaired

In batch 630:

1. **The wait.** The host asked the system about every connection for each single event. One answer
   of the system served every connection that it spoke of from then on.
2. **The scheduler.** Compiled code walked all tasks up to three times in every turn. It finds the
   ready task, the operations of the host and the complete forms without that (oracle section 16.658).
3. **The reads.** A read took at most 16 KiB. The room grew to 256 KiB while a client filled it
   (item 8 replaced this).

In batch 640:

4. **The sockets.** The system keeps the set of them, as it does for the original, and a reply is
   sent without asking for room first (`host/events.c`, `host/write.c`). `waiters` took 0.87 to 1.23
   times the original's time with this alone.
5. **A ready job.** A worker that asked for a job entered the line of every tube that it watches and
   left them all again, also where a job was ready. It takes that job at once now
   (`prompt.rails`). Before this `tubes` took 1.19 to 1.65
   times the original's time, and after it 0.40 to 0.44.
6. **Memory.** An idle connection kept a read buffer of 16 KiB, and its tasks about 9 KiB. The
   first is shared now. A task keeps what a later turn needs (oracle section 16.660), which took
   the largest frame of a connection from 7,168 bytes to 2,160.
7. **The heap.** With the shared read buffer `large` took 1.56 to 1.61 times the original's time: the
   C library gave the end of its heap back after each job. It keeps it now (`host/heap.c`).

In batch 650:

8. **Long bodies.** The port copied a body from each read to the request, and from there into the job.
   A read takes at most 16 KiB into a shared buffer. If that is full, the host asks the system how much
   more has come and reads it straight into the bytes that it gives, at most 256 KiB (`host/read.c`).
   The job then keeps those bytes: the window gives them away where a body of 1,022 bytes or more and
   its header are all that it holds, and a body that needs another read is collected in bytes of its
   own (`frames.rails`). A shorter body, and one with another request behind it, is copied, so that a small job
   does not hold a large chunk.

## What is left

- **`large`.** The first 16 KiB of a body are copied once, and the whole body is copied into the reply.
  The original copies neither. The copy for the reply stays, since a job can be deleted while another
  client's reply is still being sent.
- **Time outside the kernel** is 1.0 to 2.9 times the original's in the loads without a log, but
  for `tubes`.
- **Memory** with 100 connections, 1.22 times.
