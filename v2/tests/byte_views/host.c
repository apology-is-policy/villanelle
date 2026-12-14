/* A C host of `byte_views/to_a_host.rails`: it is given byte views, the
   address of the first byte and the number of bytes of the text that each
   reads, and checks that they point into the text it lent. */
#include "module.h"
#include <assert.h>
#include <stddef.h>
#include <stdint.h>
#include <string.h>

static const uint8_t *expected_data;
static size_t expected_len;
static unsigned calls;

int32_t vn2_ext_checksum(const struct vn2_slice *xs, uint64_t *out) {
    const uint8_t *data = xs->data;
    uint64_t sum = 0;
    ++calls;
    assert(data == expected_data + (expected_len - xs->len));
    for (size_t i = 0; i < xs->len; ++i) {
        sum = sum * 31 + data[i];
    }
    *out = sum;
    return VN2_CHECKSUM_SUM;
}

static uint64_t reference(const uint8_t *data, size_t len) {
    uint64_t sum = 0;
    for (size_t i = 0; i < len; ++i) {
        sum = sum * 31 + data[i];
    }
    return sum;
}

int main(void) {
    /* `a`, a fox of four bytes, `e` with an acute accent of two, and a
       zero byte, which is a scalar like any other. */
    static const uint8_t text[] = {'a', 0xF0, 0x9F, 0xA6, 0x8A, 0xC3, 0xA9, 0, 'z'};
    const vn2_string owner = {(const char *)text, sizeof text, sizeof text};
    const vn2_string empty = {NULL, 0, 0};
    vn2_slice view = {NULL, 1};
    uint64_t whole = 0, tail = 0;

    assert(vn2_call_of(&owner, &view) == VN2_OF_VIEW);
    assert(view.data == (const void *)text && view.len == sizeof text);
    assert(vn2_call_of(&empty, &view) == VN2_OF_VIEW);
    assert(view.len == 0);

    expected_data = text;
    expected_len = sizeof text;
    /* From inside the fox: a view is cut at any byte. */
    for (size_t from = 0; from <= sizeof text; ++from) {
        assert(vn2_call_sums(&owner, from, &whole, &tail) == VN2_SUMS_OK);
        assert(whole == reference(text, sizeof text));
        assert(tail == reference(text + from, sizeof text - from));
    }
    assert(calls == 2 * (sizeof text + 1));

    expected_data = NULL;
    expected_len = 0;
    assert(vn2_call_sums(&empty, 0, &whole, &tail) == VN2_SUMS_OK);
    assert(whole == 0 && tail == 0);
    return 0;
}
