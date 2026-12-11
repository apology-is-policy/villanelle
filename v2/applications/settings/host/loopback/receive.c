/* Only the selected outcome's fields are initialized, as in the generated ABI. */
#include "loopback.h"
#include <stdlib.h>

typedef struct { void *method, *target, *headers, *body, *malformed, *failed; } fields;
typedef struct { int32_t request, malformed, headers_too_large, body_too_large,
    unsupported_transfer, unsupported_expectation, timed_out, disconnected, failed, cancelled; } tags;

extern void loopback_store_text(void *, const char *, size_t);
extern void *settings_receive_start(const void *);
extern void settings_pending_withdraw(void *);
extern int32_t settings_receive_complete(void *, const void *, fields, tags);

void loopback_begin_headers(void *out, size_t count) {
    vn2_map_string_string_entry *entries = count ? calloc(count, sizeof *entries) : NULL;
    if (count && !entries) abort();
    *(vn2_map *)out = (vn2_map){entries, count, count};
}
void loopback_store_header(void *out, size_t pos, const char *key, size_t key_len,
        const char *value, size_t value_len) {
    vn2_map_string_string_entry *entries = ((vn2_map *)out)->data;
    loopback_store_text(&entries[pos].key, key, key_len);
    loopback_store_text(&entries[pos].value, value, value_len);
}

void vn2_start_http_receive(struct vn2_wait_http_receive *r) {
    r->host_state = settings_receive_start(*r->in_connection);
}
void vn2_withdraw_http_receive(struct vn2_wait_http_receive *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}
int32_t vn2_complete_http_receive(struct vn2_wait_http_receive *r) {
    const fields out = {r->out_0_request_0, r->out_0_request_1, r->out_0_request_2,
        r->out_0_request_3, r->out_1_malformed_0, r->out_8_failed_0};
    const tags outcomes = {VN2_HTTP_RECEIVE_REQUEST, VN2_HTTP_RECEIVE_MALFORMED,
        VN2_HTTP_RECEIVE_HEADERS_TOO_LARGE, VN2_HTTP_RECEIVE_BODY_TOO_LARGE,
        VN2_HTTP_RECEIVE_UNSUPPORTED_TRANSFER, VN2_HTTP_RECEIVE_UNSUPPORTED_EXPECTATION,
        VN2_HTTP_RECEIVE_TIMED_OUT, VN2_HTTP_RECEIVE_DISCONNECTED, VN2_HTTP_RECEIVE_FAILED,
        VN2_HTTP_RECEIVE_CANCELLED};
    int32_t tag = settings_receive_complete(r->host_state, *r->in_connection, out, outcomes);
    r->host_state = NULL;
    return tag;
}
