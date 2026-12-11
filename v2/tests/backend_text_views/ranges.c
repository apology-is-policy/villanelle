#include "module.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

int main(void) {
    /* a, U+1F98A, e, U+0301, and NUL. The last two scalars are separate. */
    const char bytes[] = {'a', (char)0xf0, (char)0x9f, (char)0xa6, (char)0x8a,
                          'e', (char)0xcc, (char)0x81, 0};
    const uint8_t boundary[] = {1,1,0,0,0,1,1,0,1,1,0,0};
    char *data = malloc(sizeof bytes);
    assert(data);
    memcpy(data, bytes, sizeof bytes);
    const vn2_string owner = {data, sizeof bytes, sizeof bytes}, empty = {NULL, 0, 0};
    vn2_text_span span;
    uint8_t observed;
    for (unsigned a = 0; a < sizeof boundary; ++a) {
        assert(vn2_call_at_boundary(&owner, a, &observed) == VN2_AT_BOUNDARY_RESULT);
        assert(observed == boundary[a]);
        assert(vn2_call_literal(a, &observed) == VN2_LITERAL_RESULT);
        assert(observed == (a == 0 || a == 4));
        for (unsigned b = 0; b < sizeof boundary; ++b) {
            int32_t tag = vn2_call_range(&owner, a, b, &span);
            if (a <= b && boundary[a] && boundary[b]) {
                assert(tag == VN2_RANGE_SLICE && span.len == b-a && span.data == data+a);
                assert(!memcmp(span.data, bytes+a, span.len));
            } else {
                assert(tag == VN2_RANGE_INVALID_RANGE);
            }
        }
    }
    assert(vn2_call_middle(&owner, 1, 8, 4, 7, &span) == VN2_MIDDLE_SLICE);
    assert(span.data == data+5 && span.len == 3 && !memcmp(span.data, bytes+5, 3));
    assert(vn2_call_middle(&owner, 1, 8, 1, 7, &span) == VN2_MIDDLE_INVALID_RANGE);
    assert(vn2_call_range(&empty, 0, 0, &span) == VN2_RANGE_SLICE && !span.data && !span.len);
    assert(vn2_call_at_boundary(&empty, 0, &observed) == VN2_AT_BOUNDARY_RESULT && observed);
    assert(vn2_call_at_boundary(&empty, UINT32_MAX, &observed) == VN2_AT_BOUNDARY_RESULT && !observed);
    assert(vn2_call_range(&empty, 0, UINT32_MAX, &span) == VN2_RANGE_INVALID_RANGE);
    assert(owner.data == data && owner.cap == sizeof bytes && !memcmp(owner.data, bytes, sizeof bytes));
    free(data);
}
