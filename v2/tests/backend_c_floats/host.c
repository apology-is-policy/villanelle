#include "module.h"
#include <assert.h>
#include <float.h>
#include <math.h>

static int calls;
static const double input = 0x1.0000000000001p0;
static const float fraction = 0x1.000002p-2f;

int32_t vn2_ext_measure(double wide, float narrow, double *value, float *weight) {
    ++calls;
    assert(wide == input && narrow == fraction);
    if (calls == 3) {
        return VN2_MEASURE_ABSENT;
    }
    *value = 0x1.0000000000001p2;
    *weight = calls == 1 ? 1.0f : fraction;
    return VN2_MEASURE_VALUES;
}

int main(void) {
    double value = -8.0;
    float narrow = -4.0f;
    assert(vn2_call_measured(input, fraction, &value, &narrow) == VN2_MEASURED_RESULT);
    assert(value == 0x1.0000000000001p2 && narrow == 1.0f);
    assert(vn2_call_measured(input, fraction, &value, &narrow) == VN2_MEASURED_RESULT);
    assert(value == 0x1.c000018000002p0 && narrow == fraction);
    assert(vn2_call_measured(input, fraction, &value, &narrow) == VN2_MEASURED_ABSENT);
    assert(calls == 3);

    assert(vn2_call_rank(-0.0f, 0.0f) == VN2_RANK_BEFORE);
    assert(vn2_call_rank(FLT_TRUE_MIN, 0.0f) == VN2_RANK_AFTER);
    assert(vn2_call_rank(-NAN, NAN) == VN2_RANK_EQUAL);
    assert(vn2_call_rank(NAN, INFINITY) == VN2_RANK_AFTER);
    assert(vn2_call_rank(-INFINITY, -FLT_MAX) == VN2_RANK_BEFORE);

    int64_t integer = 0;
    assert(vn2_call_integer(-3.75, &integer) == VN2_INTEGER_TRUNCATED && integer == -3);
    assert(vn2_call_integer(-0x1p63, &integer) == VN2_INTEGER_TRUNCATED && integer == INT64_MIN);
    assert(vn2_call_integer(0x1p63, &integer) == VN2_INTEGER_OUTSIDE);
    assert(vn2_call_integer(NAN, &integer) == VN2_INTEGER_OUTSIDE);
    assert(vn2_call_integer(INFINITY, &integer) == VN2_INTEGER_OUTSIDE);
}
