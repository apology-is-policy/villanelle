#include "module.h"
#include <assert.h>
#include <stddef.h>

int main(void) {
    const vn2_string word = {"abc", 3, 0};
    vn2_struct_fields old_input = {.heading = &word, .index = 7};
    vn2_struct_nested original = {.row = old_input, .other = 1};
    vn2_returned_fields made;
    vn2_returned_nested result;
    vn2_text_span text;
    typedef __typeof__(old_input.index) index_type;
    index_type length = 100;
    const index_type *place = NULL;
    assert(vn2_call_view_of(&word, &made) == VN2_VIEW_OF_READY);
    assert(made.heading.data == word.data && made.heading.len == word.len && made.index == 7);
    assert(vn2_call_read(&old_input, &length) == VN2_READ_RESULT && length == 3);
    assert(vn2_call_forward_view(&original, &result) == VN2_FORWARD_VIEW_RESULT);
    assert(result.row.heading.data == word.data && result.row.heading.len == 3);
    assert(result.row.index == 7 && result.other);
    assert(vn2_call_edit(&original, &place) == VN2_EDIT_RESULT);
    assert(place == &original.row.index && *place == 19);
    assert(vn2_call_heading(&original, &text) == VN2_HEADING_RESULT);
    assert(text.data == word.data && text.len == 3 && original.row.heading == &word);
    assert(result.row.index == 7 && made.heading.data[2] == 'c');
}
