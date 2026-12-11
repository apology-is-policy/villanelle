#include "study.h"
#include <assert.h>

vn2_text_span study_host_choose(const vn2_string *first, const vn2_string *second,
                                bool choose_second, word start, word end) {
    const vn2_string *input = choose_second ? second : first;
    assert(input->cap == 0 && start <= end && end <= input->len);
    return (vn2_text_span){start ? input->data + start : input->data, end - start};
}
