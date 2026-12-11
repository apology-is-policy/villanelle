    for (int pattern = 0; pattern < 6; ++pattern) {
        for (int down = 0; down < 2; ++down) {
            pair_count = pair_pos = 0;
            pair_replay = 0;
            size_t n = pattern == 4 ? ROWS : 257;
            trial(n, pattern, down, 0, 21);
            pair_replay = 1;
            trial(n, pattern, down, 0, 22);
            assert(pair_pos == pair_count && pair_count > 0);
            fprintf(stderr, "ordered_pairs,%zu,%d,%d,%zu\n", n, pattern, down, pair_count);
        }
    }
    const int groups[][6] = {{0,1,17,18,2,3}, {10,11,19,20,12,13}};
    const int slots[] = {0,1,5,2,4,3};
    for (size_t group = 0; group < 2; ++group) {
        for (int round = 0; round < 36; ++round) {
            for (int slot = 0; slot < 6; ++slot) {
                trial(ROWS, 4, 1, round+1, groups[group][(round + slots[slot]) % 6]);
            }
        }
    }
    return 0;
}
