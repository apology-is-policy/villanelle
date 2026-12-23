#include "../../settings/host/loopback/signals.h"
#include "connection.h"
#include "module.h"

/* A read would wake on the next pipelined command. Wait only for the end
 * of the peer's writes, even when there are unread bytes. */
void vn2_start_queue_hangup(struct vn2_wait_queue_hangup *r) {
    struct queue_connection *link = (void *)*r->in_connection;
    r->host_state = queue_expect_end(&link->socket);
}

void vn2_withdraw_queue_hangup(struct vn2_wait_queue_hangup *r) {
    if (r->host_state)
        queue_settle(r->host_state);
    r->host_state = NULL;
}

/* A wait that the system failed is completed with no end in sight. */
int32_t vn2_complete_queue_hangup(struct vn2_wait_queue_hangup *r) {
    const struct queue_event *event = r->host_state;
    int closed = event && event->socket->ended;
    vn2_withdraw_queue_hangup(r);
    if (loopback_signals_cancelled())
        return VN2_QUEUE_HANGUP_CANCELLED;
    return closed ? VN2_QUEUE_HANGUP_CLOSED : VN2_QUEUE_HANGUP_FAILED;
}
