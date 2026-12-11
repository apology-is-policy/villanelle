#include "module.h"
#include <assert.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

static const char *expected_data;
static size_t expected_len;
static unsigned calls;

int32_t vn2_ext_observe(const vn2_string *input, vn2_text_span *out) {
    ++calls;
    assert(input->data == expected_data && input->len == expected_len && input->cap == 0);
    *out = (vn2_text_span){input->data, input->len};
    return VN2_OBSERVE_RETURNED;
}

static void check(vn2_text_span result, vn2_string source) {
    assert(result.data == source.data && result.len == source.len);
    if (source.len) assert(!memcmp(result.data, source.data, source.len));
}

int main(void) {
    const char original[] = "f\0x";
    char *data = malloc(sizeof original);
    assert(data);
    memcpy(data, original, sizeof original);
    vn2_string left = {data, sizeof original - 1, sizeof original};
    vn2_string right = {"other", 5, 0}, empty = {NULL, 0, 0};
    vn2_text_span first, second, observed;
    assert(vn2_call_through(&left, &right, 1, &first) == VN2_THROUGH_SELECTED);
    assert(vn2_call_through(&left, &right, 0, &second) == VN2_THROUGH_SELECTED);
    check(first, left);
    check(second, right);
    expected_data = left.data;
    expected_len = left.len;
    assert(vn2_call_via_host(&left, &observed) == VN2_VIA_HOST_RETURNED);
    check(observed, left);
    expected_data = NULL;
    expected_len = 0;
    assert(vn2_call_via_host(&empty, &observed) == VN2_VIA_HOST_RETURNED);
    check(observed, empty);
    assert(vn2_call_text_span(&left, &observed) == VN2_TEXT_SPAN_DEFINED);
    check(observed, left);
    check(first, left);
    assert(calls == 2 && left.cap == sizeof original && !memcmp(data, original, sizeof original));
    free(data);
}
