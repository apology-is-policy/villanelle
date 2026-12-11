#include "study.h"
#include <assert.h>

#if STRATEGY == 2
static bool contains(loan origin, vn2_text_span result) {
    uintptr_t offset = (uintptr_t)result.data - (uintptr_t)origin.data;
    return origin.immortal && offset <= origin.len && result.len <= origin.len - offset;
}
#endif

loan study_known(size_t index) {
    assert(index < study_literal_count);
    loan value = {.data=study_literals[index], .len=(word)study_literal_length};
#if STRATEGY == 2
    value.immortal = true;
#endif
    return value;
}

loan study_foreign(const vn2_string *source) {
    return (loan){.data=source->data, .len=source->len};
}

/* The study caller supplies checked byte ranges with known scalar boundaries. */
loan study_slice(loan input, word start, word end) {
    assert(start <= end && end <= input.len);
    if (start) input.data += start;
    input.len = end - start;
    return input;
}

loan study_return(loan first, loan second, bool choose_second, word start, word end) {
    vn2_string a = {first.data, first.len, 0}, b = {second.data, second.len, 0};
    const vn2_text_span out = study_host_choose(&a, &b, choose_second, start, end);
    loan result = {.data=out.data, .len=out.len};
#if STRATEGY == 2
    /* Both public origins are valid. The callback never supplies a private bit. */
    result.immortal = contains(first, out) || contains(second, out);
#endif
    return result;
}

vn2_string study_clone(loan input) {
#if STRATEGY != 0
    if (!input.len) return (vn2_string){0};
#if STRATEGY == 1
    uintptr_t offset = (uintptr_t)input.data - (uintptr_t)study_pool;
    bool may_read_end = offset < study_pool_size && input.len < study_pool_size - offset;
#else
    /* A known origin has at least one safe byte at the end of its full literal.
       All derived ranges lie within that original extent. */
    bool may_read_end = input.immortal;
#endif
    if (may_read_end && input.data[input.len] == '\0') {
        return (vn2_string){input.data, input.len, 0};
    }
#endif
    const vn2_string header = {input.data, input.len, 0};
    vn2_string out = {0};
    int32_t tag = vn2_call_copy_text(&header, &out);
    assert(tag == VN2_COPY_TEXT_COPIED);
    return out;
}

uint64_t study_read(const loan *inputs, size_t count) {
    uint64_t sum = 0;
    for (size_t i = 0; i < count; ++i) {
        sum += inputs[i].len + (uint8_t)inputs[i].data[0];
    }
    return sum;
}
