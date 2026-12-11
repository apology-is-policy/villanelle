#include "loopback.h"
#include <stdbool.h>
#include <stdlib.h>

typedef struct { const char *data; size_t len; } bytes;
typedef struct { const void *connection; uint32_t status; bytes body, media, allow; } send_args;
extern void *settings_send_start(send_args);
extern bool settings_send_complete(void *, send_args, void *);
extern void *settings_finish_start(void *);
extern bool settings_finish_complete(void *, void *, void *);
extern void settings_pending_withdraw(void *);

static bytes view(const vn2_string *s) { return (bytes){s->data, s->len}; }
static void consume(const vn2_string *s) { if (s->cap) free((void *)s->data); }

static send_args send_inputs(const struct vn2_wait_http_send *r) {
    return (send_args){*r->in_connection, r->in_status, view(r->in_body), view(r->in_media),
                       view(r->in_allow)};
}
void vn2_start_http_send(struct vn2_wait_http_send *r) {
    r->host_state = settings_send_start(send_inputs(r));
}
void vn2_withdraw_http_send(struct vn2_wait_http_send *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}
int32_t vn2_complete_http_send(struct vn2_wait_http_send *r) {
    bool sent = settings_send_complete(r->host_state, send_inputs(r), r->out_1_failed_0);
    r->host_state = NULL;
    /* Withdrawal returns these owners to the runtime. Only completion consumes them. */
    consume(r->in_body);
    consume(r->in_media);
    consume(r->in_allow);
    return sent ? VN2_HTTP_SEND_SENT : VN2_HTTP_SEND_FAILED;
}

void vn2_start_http_finish(struct vn2_wait_http_finish *r) {
    r->host_state = settings_finish_start(r->in_connection);
}
void vn2_withdraw_http_finish(struct vn2_wait_http_finish *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}
int32_t vn2_complete_http_finish(struct vn2_wait_http_finish *r) {
    bool closed = settings_finish_complete(r->host_state, r->in_connection, r->out_1_failed_0);
    r->host_state = NULL;
    return closed ? VN2_HTTP_FINISH_CLOSED : VN2_HTTP_FINISH_FAILED;
}

extern int32_t settings_http_reply_failure(const void *, void *, int32_t, int32_t, int32_t);

int32_t vn2_ext_http_reply_failure(const void **connection, vn2_string *failure) {
    return settings_http_reply_failure(*connection, failure, VN2_HTTP_REPLY_FAILURE_SENT,
        VN2_HTTP_REPLY_FAILURE_UNAVAILABLE, VN2_HTTP_REPLY_FAILURE_FAILED);
}
