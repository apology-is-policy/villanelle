#include "module.h"
#include <assert.h>

static int64_t seen[6];

/* Each parameter is widened by the compiler of C, which takes it as the
 * calling convention gives it. */
int32_t vn2_ext_widen(int8_t a, uint8_t b, int16_t c, uint16_t d, uint8_t e, int8_t f,
                      int64_t *out_a, int64_t *out_b, int64_t *out_c, int64_t *out_d,
                      int64_t *out_e, int64_t *out_f) {
    *out_a = seen[0] = a;
    *out_b = seen[1] = b;
    *out_c = seen[2] = c;
    *out_d = seen[3] = d;
    *out_e = seen[4] = e;
    *out_f = seen[5] = f;
    return VN2_WIDEN_WIDENED;
}

static void saw(int64_t a, int64_t b, int64_t c, int64_t d, int64_t e, int64_t f) {
    assert(seen[0] == a && seen[1] == b && seen[2] == c);
    assert(seen[3] == d && seen[4] == e && seen[5] == f);
}

int main(void) {
    int64_t a, b, c, d, e, f;
    assert(vn2_call_passes(100, 200, 30000, 60000, &a, &b, &c, &d, &e, &f) == VN2_PASSES_PASSED);
    saw(-56, 144, -5536, 54464, 1, 0);
    assert(a == -56 && b == 144 && c == -5536 && d == 54464 && e == 1 && f == 0);
    assert(vn2_call_passes(-100, 1, -30000, 1, &a, &b, &c, &d, &e, &f) == VN2_PASSES_PASSED);
    saw(56, 2, 5536, 2, 0, 0);

    int8_t low = -3;
    uint16_t high = 65535;
    vn2_slice values = {&low, 1}, lengths = {&high, 1};
    assert(vn2_call_lends(&values, &lengths, &a, &d) == VN2_LENDS_PASSED);
    saw(-3, 0, 0, 65535, 1, -3);
    assert(a == -3 && d == 65535);

    /* A payload is written where its alternative is taken, and nowhere else. */
    uint8_t even = 7, small = 7, other = 7;
    assert(vn2_call_answers(4, &even, &small, &other) == VN2_ANSWERS_LOW);
    assert(even == 1 && small == 1 && other == 7);
    even = small = 7;
    assert(vn2_call_answers(101, &even, &small, &other) == VN2_ANSWERS_HIGH);
    assert(even == 7 && small == 7 && other == 0);
    assert(vn2_call_answers(6, &even, &small, 0) == VN2_ANSWERS_LOW);
    assert(vn2_call_answers(0, 0, 0, 0) == VN2_ANSWERS_NONE);
    return 0;
}
