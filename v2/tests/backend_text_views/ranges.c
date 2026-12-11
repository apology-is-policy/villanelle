#define _DEFAULT_SOURCE
#include "module.h"
#include <assert.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#if defined(__linux__) && UINTPTR_MAX > UINT32_MAX
#include <sys/mman.h>

/* A sparse, zero-filled array is valid UTF-8. Only the page holding the
 * four-byte scalar is written, including in the usize32 configurations. */
static void upper_half_offsets(void) {
    const uint32_t first = UINT32_C(0x80000004);
    const uint32_t size = first + 12;
    unsigned char *data = mmap(NULL, size, PROT_READ | PROT_WRITE,
                               MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    assert(data != MAP_FAILED);
    const unsigned char scalar[] = {0xf0, 0x9f, 0xa6, 0x8a};
    memcpy(data + first, scalar, sizeof scalar);
    const vn2_string text = {(const char *)data, size, 0};
    vn2_text_span part;
    uint8_t yes;
    assert(vn2_call_at_boundary(&text, first, &yes) == VN2_AT_BOUNDARY_RESULT && yes);
    assert(vn2_call_at_boundary(&text, first + 1, &yes) == VN2_AT_BOUNDARY_RESULT && !yes);
    assert(vn2_call_range(&text, first, first + 4, &part) == VN2_RANGE_SLICE);
    assert(part.data == (const char *)data + first && part.len == 4);
    assert(!memcmp(part.data, scalar, 4));
    assert(vn2_call_range(&text, first + 2, first + 4, &part) == VN2_RANGE_INVALID_RANGE);
    const vn2_slice input = {data, size};
    vn2_slice bytes;
    assert(vn2_call_bytes(&input, first, first + 4, &bytes) == VN2_BYTES_SLICE);
    assert(bytes.data == data + first && bytes.len == 4);
    assert(!memcmp(bytes.data, scalar, 4));
    assert(munmap(data, size) == 0);
}
#endif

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
    vn2_string copy = {0}, zero = {0}, literal = {0};
    assert(vn2_call_copy_range(&owner, 1, 5, &copy) == VN2_COPY_RANGE_COPIED);
    assert(copy.len == 4 && copy.cap >= 4 && copy.data != data + 1);
    assert(vn2_call_copy_range(&owner, 5, 5, &zero) == VN2_COPY_RANGE_COPIED);
    assert(!zero.len && !zero.cap && !zero.data);
    assert(vn2_call_copy_constant(&literal) == VN2_COPY_CONSTANT_COPIED);
    assert(literal.len == 5 && !literal.cap && !memcmp(literal.data, "fixed", 5));
    free(data);
    assert(!memcmp(copy.data, bytes + 1, 4));
    free((void *)copy.data);
#if defined(__linux__) && UINTPTR_MAX > UINT32_MAX
    upper_half_offsets();
#endif
}
