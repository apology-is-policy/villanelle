#include "expect.h"
#include "module.h"

#include <sys/time.h>

static int calls, fail_at, real;
static struct timeval samples[2];

static int sample(struct timeval *t, void *zone) {
    CHECK(zone == NULL && calls < 2);
    int i = calls++;
    if (real)
        return gettimeofday(t, NULL);
    *t = samples[i];
    return calls == fail_at ? -1 : 0;
}

#define gettimeofday sample
#include "clock.c"
#undef gettimeofday

static void pair(int64_t left, int64_t right) {
    int64_t a = -1, b = -1;
    calls = 0;
    CHECK(vn2_call_sample(&a, &b) == VN2_SAMPLE_PAIR);
    CHECK(calls == 2 && a == left && b == right);
}

static void rejected(time_t seconds, long micros) {
    calls = 0;
    samples[0] = (struct timeval){seconds, micros};
    int64_t out = 41;
    CHECK(vn2_ext_queue_now(&out) == VN2_QUEUE_NOW_FAILED);
    CHECK(calls == 1 && out == 41);
}

int main(void) {
    int64_t a = -1, b = -1;
    CHECK(vn2_call_fixed(-7, &a) == VN2_FIXED_AT && a == -7 && !calls);
    samples[0] = (struct timeval){0, 0};
    samples[1] = (struct timeval){1, 999999};
    pair(0, 1999999000);
    samples[0] = (struct timeval){9223372036LL, 854775};
    samples[1] = (struct timeval){1923936472, 94123};
    pair(9223372036854775000LL, 1923936472094123000LL);
    for (fail_at = 1; fail_at <= 2; fail_at++) {
        calls = 0;
        int32_t result = vn2_call_sample(&a, &b);
        CHECK(result == (fail_at == 1 ? VN2_SAMPLE_FIRST_FAILED : VN2_SAMPLE_SECOND_FAILED));
        CHECK(calls == fail_at);
    }
    rejected(-1, 0);
    rejected(0, -1);
    rejected(1, -1);
    rejected(0, 1000000);
    rejected(9223372036LL, 854776);
    rejected(9223372037LL, 0);
    calls = 0;
    real = 1;
    CHECK(vn2_call_sample(&a, &b) == VN2_SAMPLE_PAIR);
    CHECK(calls == 2 && a > 0 && b > 0 && !(a % 1000) && !(b % 1000));
    puts("fixed time, three pairs and eight refusals");
    return 0;
}
