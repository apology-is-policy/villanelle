#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "module.h"

#include <stdlib.h>

void vn2_start_queue_until(struct vn2_wait_queue_until *r) {
    struct queue_alarm *timer = malloc(sizeof *timer);
    if (timer)
        *timer = (struct queue_alarm){{-1, 0, 0}, r->in_deadline, -1};
    r->host_state = timer;
}

static void retire(struct vn2_wait_queue_until *r) {
    free(r->host_state);
    r->host_state = NULL;
}

void vn2_withdraw_queue_until(struct vn2_wait_queue_until *r) {
    retire(r);
}

int32_t vn2_complete_queue_until(struct vn2_wait_queue_until *r) {
    struct queue_alarm *timer = r->host_state;
    int64_t now = timer ? timer->observed : -1;
    retire(r);
    if (loopback_signals_cancelled())
        return VN2_QUEUE_UNTIL_CANCELLED;
    if (now < 0)
        return VN2_QUEUE_UNTIL_FAILED;
    *r->out_0_elapsed_0 = now;
    return VN2_QUEUE_UNTIL_ELAPSED;
}
