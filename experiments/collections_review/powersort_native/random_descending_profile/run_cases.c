    // Capture one normal full run. Each trace invocation appends to these
    // fixed arrays; use a single sample for this otherwise untimed check.
    trial(ROWS, 4, 1, 0, 16);
    assert(prep_count == RUNS && merge_count == MERGES && mark_count == SNAPSHOTS);
    size_t comparisons = 0, writes = 0;
    for (size_t k = 0; k < merge_count; ++k) {
        Interval s = merged[k];
        fprintf(stderr, "merge,%zu,%" PRIu64 ",%" PRIu64 ",%" PRIu64 "\n", k, s.first, s.middle, s.end);
        const size_t split = s.middle - s.first, length = s.end - s.first;
        assert(split == length - split); // This workload always chooses the left buffer.
        const Mark *a = &snapshots[s.offset];
        size_t i = 0, j = split;
        writes += split;
        while (i < split && j < length) {
            if (a[i].rank < a[j].rank) ++j; else ++i;
            ++comparisons;
            ++writes;
        }
        writes += split - i;
    }
    // Compute the natural-run and adjacent insertion counters on original
    // keys independently of either compiler or their counters.
    uint32_t keys[ROWS];
    ranks(keys, ROWS, 4);
    size_t scan = 0, reversed = 0, entered = 0, icmp = 0, shifted = 0, blocks = 0;
    for (size_t k = 0; k < prep_count; ++k) {
        Interval s = prepared[k];
        assert(s.first == 32 * k && s.end == s.first + 32);
        size_t e = s.first + 2;
        int falling = keys[s.first + 1] > keys[s.first];
        ++scan;
        while (e < ROWS) {
            ++scan;
            if ((keys[e] > keys[e - 1]) != falling) break;
            ++e;
        }
        if (falling) {
            reversed += 2 * ((e - s.first) / 2);
            for (size_t low = s.first, high = e - 1; low < high; ++low, --high) {
                uint32_t key = keys[low]; keys[low] = keys[high]; keys[high] = key;
            }
        }
        for (; e < s.end; ++e) {
            ++entered;
            size_t i = e;
            uint32_t key = keys[i];
            while (i > s.first) {
                ++icmp;
                if (key <= keys[i - 1]) break;
                keys[i] = keys[i - 1];
                --i;
            }
            keys[i] = key;
            shifted += e - i;
            blocks += e != i;
        }
        for (size_t i = s.first; i < s.end; ++i)
            assert(keys[i] == snapshots[s.offset + i - s.first].rank);
    }
    fprintf(stderr, "counters,scan=%zu,reverse_writes=%zu,entries=%zu,insert_compares=%zu,predecessors=%zu,blocks=%zu,merge_compares=%zu,merge_writes=%zu,total_compares=%zu\n",
            scan, reversed, entered, icmp, shifted, blocks, comparisons, writes, scan+icmp+comparisons);
    assert(scan+icmp+comparisons == 64769 && entered == 3781 && icmp == 36020);
    assert(reversed+writes+2*shifted == 108145 && reversed+writes+shifted+blocks == 79069);

    checking = 1;
    for (int m = 6; m < 14; ++m) {
        replay_preps = replay_merges = 0;
        trial(ROWS, 4, 1, 0, m);
        assert(replay_preps == RUNS * 4 && replay_merges == MERGES * 4);
    }
    checking = 0;
    check_schedule = 1;
    for (int m = 14; m < 16; ++m) {
        schedule_preps = schedule_merges = 0;
        trial(ROWS, 4, 1, 0, m);
        assert(schedule_preps == RUNS && schedule_merges == MERGES);
    }
    check_schedule = 0;
    fprintf(stderr, "matched %d run outputs, %d active merge inputs, %zu rank+owner records in all eight stage replays and both scheduler traces\n", RUNS, MERGES, mark_count);
    const int groups[][2] = {{0,6}, {6,4}, {10,4}, {14,2}};
    for (size_t group = 0; group < 4; ++group) {
        int base = groups[group][0], count = groups[group][1];
        for (int round = 0; round < 36; ++round) {
            for (int slot = 0; slot < count; ++slot) {
                int offset = slot % 2 ? (slot + 1) / 2 : (count - slot / 2) % count;
                trial(ROWS, 4, 1, round+1, base + (round + offset) % count);
            }
        }
    }
    return 0;
}
