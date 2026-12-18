#include "module.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>

/* The scheduler offers a nonempty array. A null state is already
 * finished with an error. On a poll or allocation failure, select
 * the first request for one nonblocking completion. */
uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    if (!count || count > SIZE_MAX / sizeof(struct pollfd) || (nfds_t)count != count)
        return 0;
    struct pollfd one;
    struct pollfd *fds = count == 1 ? &one : malloc(count * sizeof *fds);
    if (!fds)
        return 0;
    uint64_t selected = 0;
    for (uint64_t i = 0; i < count; i++) {
        const struct pollfd *interest = states[i];
        if (!interest) {
            selected = i;
            goto finished;
        }
        fds[i] = *interest;
    }
    int ready;
    do {
        ready = poll(fds, (nfds_t)count, -1);
    } while (ready < 0 && errno == EINTR);
    if (ready > 0) {
        /* Include hangups and errors. The operation itself observes
         * remaining input or the socket error when it completes. */
        for (uint64_t i = 0; i < count; i++) {
            if (fds[i].revents) {
                selected = i;
                break;
            }
        }
    }
finished:
    if (fds != &one)
        free(fds);
    return selected;
}
