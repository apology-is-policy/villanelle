/* Each state belongs to one parked request. Only the ready choice accepts a peer. */
#include "loopback.h"
#include "pick_waiting.h"

extern void *settings_accept_start(const void *, uint32_t);
typedef struct { int32_t accepted, idle, failed, cancelled; } accept_tags;
extern int32_t settings_accept_complete(void *, const void *, uint32_t, void **, void *, accept_tags);
extern bool settings_http_close(void *, void *);
extern void settings_http_drop_connection(void *);

void vn2_start_http_accept(struct vn2_wait_http_accept *r) {
    r->host_state = settings_accept_start(*r->in_listener, r->in_idle_ms);
}

void vn2_withdraw_http_accept(struct vn2_wait_http_accept *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}

int32_t vn2_complete_http_accept(struct vn2_wait_http_accept *r) {
    const accept_tags tags = {VN2_HTTP_ACCEPT_ACCEPTED, VN2_HTTP_ACCEPT_IDLE,
        VN2_HTTP_ACCEPT_FAILED, VN2_HTTP_ACCEPT_CANCELLED};
    int32_t tag = settings_accept_complete(r->host_state, *r->in_listener, r->in_idle_ms,
        r->out_0_accepted_0, r->out_2_failed_0, tags);
    r->host_state = NULL;
    return tag;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    return settings_pick_waiting(states, count);
}

int32_t vn2_ext_http_close(void *connection, vn2_string *failure) {
    return settings_http_close(connection, failure) ? VN2_HTTP_CLOSE_CLOSED : VN2_HTTP_CLOSE_FAILED;
}

void vn2_release_http_connection(void *connection) {
    settings_http_drop_connection(connection);
}
