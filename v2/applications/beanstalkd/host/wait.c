#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "module.h"
#include "queue_clock.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>

/* The deadline is strictly in the future. Round up a fraction of a
 * millisecond and revisit even distant deadlines at least once an
 * hour, the cap used by the original server. */
static int timeout_ms(int64_t remaining) {
    if (remaining >= INT64_C(3600000000000))
        return 3600000;
    return (int)((remaining + 999999) / 1000000);
}

/* Where the search for a ready descriptor begins: after the entry
 * that the last one selected, so that a peer that is always ready
 * cannot keep the others waiting. The array keeps the order of its
 * members between calls. One that comes or goes shifts those after
 * it, and an operation can then miss a turn, not every turn. */
static uint64_t turn;

/* One poll answers for every operation it was given. The answers stay
 * in the interests, and each is given out once, so a hundred clients
 * that are ready together cost one poll and not a hundred. An answer
 * holds for as long as its operation waits: nothing else reads from
 * that socket or writes to it. An operation that starts forgets the
 * answer that an earlier one left. */
static uint64_t answered(void *const *states, uint64_t count) {
    struct pollfd *found = NULL;
    uint64_t selected = 0;
    for (uint64_t i = 0; i < count; i++) {
        struct pollfd *interest = states[i];
        if (interest->fd < 0 || !interest->revents)
            continue;
        if (!found || i >= turn) {
            found = interest;
            selected = i;
        }
        if (i >= turn)
            break;
    }
    if (found)
        found->revents = 0;
    turn = selected + 1;
    return selected;
}

/* The scheduler offers a nonempty array. A null state is already
 * finished with an error. Prefer it even if the poll array cannot
 * be allocated. Otherwise fall back to a nonblocking completion. */
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    int wake = loopback_signals_fd();
    uint64_t total = count + (wake >= 0);
    if (!count || total < count || total > SIZE_MAX / sizeof(struct pollfd) ||
        (nfds_t)total != total)
        return 0;
    uint64_t selected = 0, earliest = 0;
    int left = 0;
    struct queue_alarm *timer = NULL;
    for (uint64_t i = 0; i < count; i++) {
        const struct pollfd *interest = states[i];
        if (!interest)
            return i;
        if (interest->fd >= 0) {
            left |= interest->revents;
            continue;
        }
        struct queue_alarm *next = states[i];
        if (!timer || next->deadline < timer->deadline) {
            earliest = i;
            timer = next;
        }
    }
    struct pollfd local[2];
    struct pollfd *fds = left || count == 1 ? local : malloc(total * sizeof *fds);
    if (!fds)
        return 0;
    /* poll refuses more entries than the process may have descriptors,
     * and a waiting client is a descriptor and a timer. Offer only the
     * descriptors: one pending operation each keeps them within the
     * limit. Put the pipe after them. A signal between the latch check
     * and poll leaves a byte in the pipe. On a stop, complete the first
     * wait as cancelled. */
    nfds_t open = 0;
    for (uint64_t i = 0; !left && i < count; i++) {
        const struct pollfd *interest = states[i];
        if (interest->fd >= 0)
            fds[open++] = *interest;
    }
    nfds_t pipe = open;
    if (wake >= 0)
        fds[open++] = (struct pollfd){wake, POLLIN, 0};
    while (!loopback_signals_cancelled()) {
        int timeout = -1;
        if (timer) {
            int64_t now = queue_wall_time();
            if (now < 0 || now >= timer->deadline) {
                selected = earliest;
                timer->observed = now;
                break;
            }
            timeout = timeout_ms(timer->deadline - now);
        }
        if (left) {
            selected = answered(states, count);
            break;
        }
        int ready = poll(fds, open, timeout);
        /* A timeout is a reason to check the clock. The wall time
         * can move backwards. Recompute after interruptions too. */
        if ((ready < 0 && errno == EINTR) || (!ready && timer))
            continue;
        if (ready > 0) {
            if (wake >= 0 && fds[pipe].revents)
                break;
            /* Include hangups and errors. The operation itself observes
             * remaining input or the socket error when it completes. */
            nfds_t at = 0;
            for (uint64_t i = 0; i < count; i++) {
                struct pollfd *interest = states[i];
                if (interest->fd >= 0)
                    interest->revents = fds[at++].revents;
            }
            selected = answered(states, count);
        }
        break;
    }
    if (fds != local)
        free(fds);
    return selected;
}
