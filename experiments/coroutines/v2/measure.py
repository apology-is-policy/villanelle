"""The async specimens of `experiments/coroutines`, compiled Villanelle v2
against Rust `async fn`s on a minimal single-threaded executor, on arm64
macOS (review finding RB6; the baseline is the author's choice of
2 December 2026).

Five specimens: `sets.rails` (three members tick, the first done cancels
the others), `host_fault.rails` (a fault reaches the owner of a set while
its member's operation is pending), `cancellation.rails` (two concurrent
receives on borrowed handles, the cancellation of one, closes after the
join), and `fault.rails` and `nested-fault.rails` (a member faults, directly
or in a control it awaits, and its owner takes the fault while another
member's operation may be pending; the native backend compiles them since
2 December 2026). The Rust baseline of all five is `coroutines.rs`; the C
host of each is `driver_<specimen>.c`, and `driver_fault.c` for the last
two, whose host is the same.

A case is one schedule: one `//! run` directive of the specimen, in the
order of the file, which gives the host's answers, the host's choices of the
operation that completes (`waiting`), the end and the trace of events that
the oracle gives. Both binaries run the schedule REPETITIONS times, each run
a call of the root, with the host's answers and choices scripted as the
directive gives them, the ready task taken first in the order the tasks
became ready (the native backend offers them in spawn order, which is that
order in these schedules), and an operation completed only when no task is
ready, as [E-Turn] of the core says. Each event is hashed as it happens: its
code (the operation and the alternative) and a word for each value (a
string or a byte vector by its length, first and last byte; a handle or a
number by itself). This script computes the same digest from the oracle's
trace of the directive and checks, on every run of either binary, the end,
the number of events, the digest of the counted run and the sum of the
digests of all runs. The building, the counting of allocations, the
interleaved trials and the results are those of `experiments/v2_measure.py`.

Usage (from the repository root):
    python3 -B experiments/coroutines/v2/measure.py VN2 experiments/coroutines/results/v2
"""
from pathlib import Path
import re
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent.parent))
import v2_measure  # noqa: E402

MASK = (1 << 64) - 1
OFFSET = 14695981039346656037
PRIME = 1099511628211

SPECIMENS = {
    "sets": {
        "codes": ["tick.ticked", "emit.done"],
        "ends": ["done"],
        "cases": ["a first", "b first", "c first"],
    },
    "host_fault": {
        "codes": ["emit.done", "tick.ticked", "pause.fault"],
        "ends": ["done"],
        "cases": ["pause first", "tick first"],
    },
    "cancellation": {
        "codes": ["open.opened", "open.not_found", "open.denied", "receive.data",
                  "receive.closed", "receive.failed", "close.closed", "close.failed",
                  "emit.done", "handle.release.released"],
        "ends": ["answered", "unanswered", "unavailable", "cleanup_failed"],
        "cases": ["primary answers", "backup answers late", "primary closed",
                  "neither answers", "invalid text", "first close fails",
                  "second close fails", "both closes fail", "backup missing",
                  "backup denied, close fails", "primary denied"],
    },
    "fault": {
        "codes": ["emit.done", "tick.ticked", "pause.resumed"],
        "ends": ["done"],
        "cases": ["tick first", "pause first"],
        "driver": "driver_fault.c",
    },
    "nested_fault": {
        "codes": ["emit.done", "tick.ticked", "pause.resumed"],
        "ends": ["done"],
        "cases": ["tick first", "pause first"],
        "file": "nested-fault.rails",
        "driver": "driver_fault.c",
    },
}


def file_of(specimen):
    return SPECIMENS[specimen].get("file", f"{specimen}.rails")


def split(text, separator):
    """`text` split at `separator` outside quotes and brackets."""
    parts, depth, quoted, start, i = [], 0, False, 0, 0
    while i < len(text):
        c = text[i]
        if c == '"':
            quoted = not quoted
        elif not quoted and c in "[{(":
            depth += 1
        elif not quoted and c in "]})":
            depth -= 1
        elif not quoted and depth == 0 and text.startswith(separator, i):
            parts.append(text[start:i])
            i += len(separator)
            start = i
            continue
        i += 1
    if text[start:]:
        parts.append(text[start:])
    return parts


def word(token):
    """The word of a value in the trace text."""
    if token.startswith('"'):
        data = token[1:-1].encode()
    elif token.startswith("handle#"):
        return int(token[len("handle#"):])
    elif token.startswith("["):
        data = bytes(int(b) for b in split(token[1:-1], ", "))
    else:
        return int(token)
    return (len(data) << 16) | (data[0] << 8) | data[-1] if data else 0


EVENT = re.compile(r'^([\w.]+)\((.*)\) -> (?:fault (".*")|(\w+)(?: \{(.*)\})?)$')


def schedules(specimen):
    """(end, events) of each directive of the specimen, in order: the end as
    the binaries print it (the index of the alternative, or -1 for a fault)
    and each event as its code and words."""
    table = SPECIMENS[specimen]
    out = []
    for line in (HERE / file_of(specimen)).read_text().splitlines():
        if not line.startswith("//! run"):
            continue
        end, trace = re.search(r"=> (.*) trace \[(.*)\]$", line).groups()
        if end.startswith("faulted "):
            tag = -1
        else:
            tag = table["ends"].index(end[len("done "):])
        events = []
        for event in split(trace, "; "):
            name, arguments, message, alternative, payload = EVENT.match(event).groups()
            key = f"{name}.{'fault' if message else alternative}"
            values = split(arguments, ", ") + ([message] if message else split(payload or "", ", "))
            events.append((table["codes"].index(key) + 1, [word(v) for v in values]))
        out.append((tag, events))
    assert len(out) == len(table["cases"]), specimen
    return out


def digest(events):
    h = OFFSET
    for code, words in events:
        for w in [code, *words]:
            h = ((h ^ w) * PRIME) & MASK
    return h


def main():
    for specimen, table in SPECIMENS.items():
        expected = {name: (tag, len(events), digest(events))
                    for name, (tag, events) in zip(table["cases"], schedules(specimen))}
        index = {name: i for i, name in enumerate(table["cases"])}

        def check(case, count, fields, expected=expected):
            tag, events, first, total = (int(f) for f in fields)
            want_tag, want_events, want_digest = expected[case]
            assert (tag, events, first) == (want_tag, want_events, want_digest), (case, fields)
            assert total == (want_digest * count) & MASK, (case, fields)

        print(f"\n{specimen}")
        v2_measure.main(
            __doc__, HERE, file_of(specimen), table.get("driver", f"driver_{specimen}.c"),
            "coroutines.rs",
            table["cases"],
            {"villanelle": lambda case, count, index=index: [str(index[case]), str(count)],
             "rust": lambda case, count, index=index, specimen=specimen:
                 [specimen, str(index[case]), str(count)]},
            check, 200000, part=specimen)


if __name__ == "__main__":
    main()
