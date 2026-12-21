# Probes of the review of batches 200 to 540

These are the programs behind section 11 of [the review](../review.md), made
on 21 December 2026 against `610591e7`. Each compares the port of
`beanstalkd` with the original server and prints what it saw. None is run by
a workflow.

`UPSTREAM` is a `beanstalkd` built from revision `25085c5f` of
`https://github.com/beanstalkd/beanstalkd`, and `QUEUE` the executable that
`v2/applications/beanstalkd/host/build.sh VN2 QUEUE` writes. Both servers are
started by the probes, on loopback ports that the system chooses.

| Program | What it does | Findings |
| --- | --- | --- |
| `host_probes.py UPSTREAM QUEUE` | Reset peers, idle connections at a descriptor limit of 64, 140 workers at a limit of 256, a client that pipelines without pause | RA1, RA2, RA3 |
| `wire_probes.py UPSTREAM QUEUE` | A put with a bare LF, `kick` with a count of 2³² or more | RA4, RA5 |
| `bounds.py UPSTREAM QUEUE` | 34 cases at the limits of numbers, bodies, lines and names | none |
| `diff.py UPSTREAM QUEUE good\|bad SEED COUNT [STEPS]` | The same random commands on three connections to both servers, every reply compared | none (`good`); RA4, RA5 (`bad`) |
| `timed.py UPSTREAM QUEUE SEED COUNT [STEPS]` | Commands at scheduled instants; replies and their arrival times compared, to 0.30 s | none |
| `mutants.py COPY VN2 OUT SEED COUNT` | One change at a time to a module that the server links, then the checker and the fixtures that import the module | section 11.4 |
| `survivors.py COPY RESULTS OUT INDEXES BINARY...` | The mutants that pass the fixtures, through the test binaries of `v2/tests/beanstalkd_*.rs` | section 11.4 |

[`results.txt`](results.txt) has the commands that were run and what they
printed, on an Apple M2 with macOS. `diff.py` and `timed.py` start two
servers for each trial; the timed comparison is only as good as the machine
is quiet.
