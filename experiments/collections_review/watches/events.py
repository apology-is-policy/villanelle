"""Audit event selection, removals and final order with an index per tube."""

from collections import Counter
import measure


def verify(n, t, fan, shared, mode):
    result = measure.prepare(n, t, fan, shared, mode)
    assert len(result.words) == 4096
    rows = []
    members = [[] for _ in range(t)]
    for client in range(n):
        start = int(shared)
        row = list(range(start))
        tube = start + client % (t - start)
        while len(row) < fan:
            row.append(tube)
            tube = start if tube + 1 == t else tube + 1
        assert len(row) == len(set(row)) == fan
        rows.append(row)
        for tube in row:
            members[tube].append(client)
    positions = [{key: i for i, key in enumerate(line)} for line in members]
    cursors = [0 for _ in members]
    counts = Counter()
    digest = probes = moves = 0
    state = 1729
    for i, word in enumerate(result.words):
        state = (state * 6364136223846793005 + 1442695040888963407) % (1 << 64)
        if word < t:
            assert word == (0 if mode == "default" else (state >> 32) % t)
            at = cursors[word] % len(members[word])
            cursors[word] = at + 1
            client = members[word][at]
            counts["take"] += 1
        else:
            assert word == t + (state >> 32) % n
            client = word - t
            if mode == "mixed":
                assert i % 16 == 0
            counts["withdraw"] += 1
        digest = (digest * 257 + client + 1) % (1 << 64)
        for tube in rows[client]:
            pos, line = positions[tube], members[tube]
            index = pos.pop(client)
            assert line[index] == client
            if tube != word:
                probes += 1 + index
            tail = line.pop()
            if index < len(line):
                moves += 1
                pos[tail] = index
                line[index] = tail
            pos[client] = len(line)
            line.append(client)
    assert counts["take"] + counts["withdraw"] == 4096
    assert counts["withdraw"] == {"take": 0, "default": 0, "mixed": 256, "withdraw": 4096}[mode]
    for cursor, line, pos in zip(cursors, members, positions):
        assert len(line) == len(pos) > 0
        assert all(pos[client] == j for j, client in enumerate(line))
        for value in [cursor, len(line)] + [client + 1 for client in line]:
            digest = (digest * 257 + value) % (1 << 64)
    assert result.digest == digest
    assert result.probes == probes and result.moves == moves
    return probes, moves


def main():
    kinds = Counter()
    for args in measure.WORKLOADS:
        probes, moves = verify(*args)
        print(*args, probes, "probes", moves, "tail moves")
        kinds[args[-1]] += 1
    assert kinds == {"take": 19, "mixed": 19, "withdraw": 19, "default": 4}
    assert len(set(measure.WORKLOADS)) == 61
    assert len(measure.CASES) == 366


if __name__ == "__main__":
    main()
