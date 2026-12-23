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

## Results, 23 December 2026

Time that the client sees, port over original. "First" is the port as published in batch 620, on
six hosted machines, and "now" the port with the three repairs below, on six others. Each case has
three machines of each six, so the lowest and the highest of three medians are given.

| Load | First | Now |
| --- | ---: | ---: |
| `single`: put, reserve, delete, each after the reply to the last | 1.01 to 1.20 | 0.98 to 1.00 |
| `window`: the same with 64 commands under way | 0.97 to 1.09 | 0.85 to 0.95 |
| `deep`: 100,000 jobs wait in one tube, by random priorities | 0.96 to 1.16 | 0.88 to 0.97 |
| `delayed`: 100,000 delayed jobs, deleted in a random order | 0.95 to 1.13 | 0.86 to 0.97 |
| `tubes`: jobs in 500 tubes, and a worker that watches all | 1.43 to 1.75 | **1.33 to 1.43** |
| `large`: as `single`, with 60,000 bytes in each job | 1.50 to 1.60 | 1.09 to 1.12 |
| `clients`: as `single`, from 100 connections at a time | 5.13 to 5.57 | 0.94 to 1.12 |
| `waiters`: 100 workers wait, and each put wakes one | 4.20 to 4.75 | **1.89 to 2.49** |
| `single+log`: with the log on disk | 0.78 to 0.85 | 0.76 to 1.00 |
| `window+log` | 0.81 to 0.94 | 0.83 to 0.86 |
| `deep+log` | 0.93 to 1.13 | 0.93 to 1.02 |

The two columns come from different machines. On one and the same machine the scheduler and the
reads took `clients` to 0.52 to 0.61 of the time after the first repair, `large` to 0.70 to 0.78
and `waiters` to 0.75 to 0.81. The other eight loads took 0.96 to 1.04 of it.

The log is written to files in memory, and no file is synced. A disk is not measured.

## What was repaired

1. **The wait.** The host asked the system about every connection for each single event. One answer
   of the system now serves every connection that it speaks of (`host/wait.c`).
2. **The scheduler.** Compiled code walked all tasks up to three times in every turn. It finds the
   ready task, the operations of the host and the complete forms without that (oracle section 16.658).
3. **The reads.** A read took at most 16 KiB. The room grows to 256 KiB while a client fills it
   (`host/read.c`).

## What is left

- **`waiters`.** Each put wakes one worker, so the system answers for one or two connections at a
  time and looks at all of them. The original uses `epoll`, which does not. In a profile after the
  first repair, about a third of the server's time was in the kernel's part of `poll`.
- **`tubes`.** The time is in the port's own code. The cause is not looked at.
- **Memory.** With 100 connections the port's peak is 2.3 times the original's (`clients` and
  `waiters`). It is 0.98 to 1.15 times in the other loads.
- **Time outside the kernel.** It is 1.3 to 3.9 times the original's in the loads without a log.
