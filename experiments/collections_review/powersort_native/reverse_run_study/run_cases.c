    const size_t cases[][3] = {
        {31,1,0}, {31,0,0}, {31,1,1}, {32,1,1}, {33,1,1}, {64,1,0},
        {4096,1,1}, {4096,4,1}, {4096,3,0},
    };
    const int sequence[6] = {0, 1, 5, 2, 4, 3};
    for (size_t c = 0; c < sizeof(cases)/sizeof(*cases); ++c) {
        size_t n = cases[c][0];
        int pattern = (int)cases[c][1], down = (int)cases[c][2];
        expected_down = (uint8_t)((pattern == 1) != down);
        int groups = (pattern < 2 && n <= 64) ? 2 : 1;
        for (int group = 0; group < groups; ++group) {
            for (int m = 0; m < 6; ++m)
                trial(n, pattern, down, 0, group * 6 + m);
            for (int round = 0; round < 36; ++round) {
                for (int slot = 0; slot < 6; ++slot) {
                    int m = group * 6 + (sequence[slot] + round) % 6;
                    trial(n, pattern, down, round+1, m);
                }
            }
        }
    }
    return 0;
}
