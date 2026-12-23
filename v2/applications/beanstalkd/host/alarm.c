#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "module.h"

#include <stdlib.h>

static struct queue_alarm **heap;
static size_t used, room;

static void put(struct queue_alarm *timer, size_t slot) {
    heap[slot] = timer;
    timer->slot = slot;
}

/* Move a timer from a free slot up or down to its place. */
static void settle(struct queue_alarm *timer, size_t slot) {
    while (slot && timer->deadline < heap[(slot - 1) / 2]->deadline) {
        put(heap[(slot - 1) / 2], slot);
        slot = (slot - 1) / 2;
    }
    for (size_t child; (child = 2 * slot + 1) < used; slot = child) {
        if (child + 1 < used && heap[child + 1]->deadline < heap[child]->deadline)
            child++;
        if (timer->deadline <= heap[child]->deadline)
            break;
        put(heap[child], slot);
    }
    put(timer, slot);
}

int queue_alarm_set(struct queue_alarm *timer) {
    if (used == room) {
        size_t next = room ? 2 * room : 16;
        void *data = realloc(heap, next * sizeof *heap);
        if (!data)
            return -1;
        heap = data;
        room = next;
    }
    timer->observed = -1;
    settle(timer, used++);
    return 0;
}

void queue_alarm_drop(struct queue_alarm *timer) {
    struct queue_alarm *last = heap[--used];
    if (last != timer)
        settle(last, timer->slot);
}

struct queue_alarm *queue_alarm_first(void) {
    return used ? heap[0] : NULL;
}

void vn2_start_queue_until(struct vn2_wait_queue_until *r) {
    struct queue_alarm *timer = malloc(sizeof *timer);
    if (timer) {
        *timer = (struct queue_alarm){.deadline = r->in_deadline};
        if (queue_alarm_set(timer) < 0) {
            free(timer);
            timer = NULL;
        }
    }
    r->host_state = timer;
}

static void retire(struct vn2_wait_queue_until *r) {
    if (r->host_state) {
        queue_alarm_drop(r->host_state);
        free(r->host_state);
        r->host_state = NULL;
    }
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
