#include "module.h"
#include <assert.h>
#include <stddef.h>

typedef __typeof__(((vn2_struct_fields *)0)->index) index_type;
static const char *expected_data;
static unsigned starts, completes;
static void check_heading(const vn2_struct_fields *v) {
    assert(v->heading && (const void *)v->heading != (const void *)expected_data);
    assert(v->heading->data == expected_data && v->heading->len == 3 && !v->heading->cap);
}
int32_t vn2_ext_inspect_fields(const vn2_struct_fields *v, index_type *length) {
    check_heading(v);
    *length = v->heading->len;
    return VN2_INSPECT_FIELDS_RESULT;
}
int32_t vn2_ext_mark(vn2_struct_nested *v, const index_type **place) {
    check_heading(&v->row);
    assert(v->row.index == 19);
    v->row.index = 29;
    v->other = 0;
    *place = &v->row.index;
    return VN2_MARK_RESULT;
}
void vn2_start_mark_later(struct vn2_wait_mark_later *r) {
    assert(!r->host_state);
    check_heading(&r->in_value->row);
    assert(r->in_value->row.index == 29 || r->in_value->row.index == 7);
    r->host_state = &starts;
    ++starts;
}
int32_t vn2_complete_mark_later(struct vn2_wait_mark_later *r) {
    assert(r->host_state == &starts);
    check_heading(&r->in_value->row);
    r->in_value->row.index += 30;
    *r->out_0_result_0 = &r->in_value->row.index;
    ++completes;
    return VN2_MARK_LATER_RESULT;
}
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    assert(count == 1 && states[0] == &starts);
    return 0;
}
uint64_t vn2_pick_turn(uint64_t count) { assert(count); return 0; }

int main(void) {
    const vn2_string word = {"abc", 3, 0};
    vn2_struct_fields old_input = {.heading = &word, .index = 7};
    vn2_struct_nested original = {.row = old_input, .other = 1};
    vn2_returned_fields made;
    vn2_returned_nested result;
    vn2_text_span text;
    expected_data = word.data;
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
    assert(vn2_call_inspect_in_host(&old_input, &length) == VN2_INSPECT_IN_HOST_RESULT && length == 3);
    assert(vn2_call_mark_in_host(&original, &place) == VN2_MARK_IN_HOST_RESULT);
    assert(place == &original.row.index && *place == 29 && !original.other);
    assert(vn2_call_wait_in_host(&original, &place) == VN2_WAIT_IN_HOST_RESULT);
    assert(place == &original.row.index && *place == 59 && original.row.heading == &word);
    assert(vn2_call_spawn_in_host(&word, &length) == VN2_SPAWN_IN_HOST_DONE && length == 37);
    assert(starts == 2 && completes == 2);
}
