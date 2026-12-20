"""Check the workloads without calling either implementation."""

import unittest
from unittest.mock import patch
from pathlib import Path
import struct
import tempfile

import measure as m


class Traces(unittest.TestCase):
    def test_population(self):
        for args in [(0, 0, "round"), (2, 4, "round"), (65537, 1, "hot"),
                     (7, 2, "random"), (4, 1, "missing")]:
            with self.assertRaises(AssertionError):
                m.prepare(*args)
        self.assertEqual(len(m.TRACES), 24)
        self.assertEqual(len(m.WORKLOADS), 72)
        self.assertEqual(len(m.CASES), 432)
        self.assertEqual(m.prepare(4096, 4096, "random").words[:5],
                         (369, 3134, 1147, 1513, 2171))
        self.assertEqual(m.prepare(1024, 64, "hot").words[:17],
                         (799,) + (15,) * 15 + (m.prepare(1024, 64, "random").words[16],))

    def test_movement(self):
        weights = [pow(257, i, 2 ** 64) for i in reversed(range(4096))]
        for n, active, order in m.TRACES:
            trace = m.prepare(n, active, order)
            clients = [(i + 1) * (n // active) - 1 for i in range(active)]
            self.assertEqual(len(trace.words), 4096)
            if order == "round":
                self.assertEqual(trace.words, tuple(clients) * (4096 // active))
            if order == "hot":
                other = m.prepare(n, active, "random").words
                self.assertEqual(trace.words[::16], other[::16])
                self.assertTrue(all(i % 16 == 0 or x == clients[0] for i, x in enumerate(trace.words)))
            digest = sum(w * (x + 1) for w, x in zip(weights, trace.words)) % (2 ** 64)
            self.assertEqual(trace.digest, digest)
            self.assertEqual(trace.remaining, n * (active + 1) // 2)
            self.assertEqual(trace.direct_swaps, 8192 - 2 * trace.words.count(n - 1))
            positions = {x: i for i, x in enumerate(clients)}
            moves = 0
            for client in trace.words:
                at = positions[client]
                last = clients.pop()
                if at < len(clients):
                    moves += 1
                    positions[last] = at
                    clients[at] = last
                positions[client] = len(clients)
                clients.append(client)
            self.assertEqual(trace.packed_swaps, moves)

    def test_totals(self):
        case = "packed 1024 64 round abandon cycle"
        work = m.prepare(1024, 64, "round")
        a, b = work.digest, 33280
        reply = [0, a, b, (a * 7) % (2 ** 64), b * 7]
        m.check(case, 7, reply)
        for i in range(len(reply)):
            bad = reply.copy()
            bad[i] += 1
            with self.assertRaises(AssertionError):
                m.check(case, 7, bad)

    def test_inputs(self):
        with tempfile.TemporaryDirectory() as work, patch.object(m.native.v2_measure, "main") as main:
            m.run(Path(work))
            cases, arguments, check, count = main.call_args.args[-4:]
            self.assertEqual(count, 5)
            self.assertEqual(set(cases), set(m.CASES))
            self.assertIs(check, m.check)
            for case in cases:
                layout, n, active, order, op, phase = case.split()
                fields = arguments(case, 7)
                self.assertEqual(fields[:5], (layout, n, active,
                                 {"move": "0", "abandon": "1", "send": "2"}[op], phase))
                self.assertEqual(fields[-1], "7")
                self.assertEqual(struct.unpack("<4096I", Path(fields[5]).read_bytes()),
                                 m.prepare(int(n), int(active), order).words)


if __name__ == "__main__":
    unittest.main()
