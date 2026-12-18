/* Compile with the module and header emitted for tests/beanstalkd/job_stats.rails. */
#include <inttypes.h>
#include <stdio.h>
#include "module.h"

static int64_t stamp(void) {
    static uint64_t state = 23;
    state = state * UINT64_C(6364136223846793005) + UINT64_C(1442695040888963407);
    if (state <= INT64_MAX) return (int64_t)state;
    return -1 - (int64_t)(UINT64_MAX - state);
}

static int64_t seconds(int64_t start, int64_t end) {
    return (int64_t)(((__int128)end - start) / 1000000000);
}

int main(void) {
    for (unsigned i = 0; i < 100000; ++i) {
        int64_t created = stamp();
        int64_t now = stamp();
        int64_t deadline = stamp();
        uint8_t kind = i % 4;
        int64_t age = 0, left = 0;
        int32_t tag = vn2_call_sample(kind, created, now, deadline, &age, &left);
        if (tag != 0 || age != seconds(created, now) ||
            left != (kind < 2 ? 0 : seconds(now, deadline))) {
            fprintf(stderr, "case %u: %" PRId64 " %" PRId64 " %" PRId64
                    " gave %" PRId32 " %" PRId64 " %" PRId64 "\n",
                    i, created, now, deadline, tag, age, left);
            return 1;
        }
    }
    puts("100000 triples, four job states");
}
