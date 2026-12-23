#include "alarm.h"
#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <unistd.h>

static int live, refuse, error, calls, allocations, timers, selections, polls;
static nfds_t offered;
static short notice;

static void *allocate(size_t bytes) {
    allocations++;
    if (refuse)
        return NULL;
    void *p = malloc(bytes);
    CHECK(p);
    live++;
    return p;
}

static void discard(void *p) {
    CHECK(p && live > 0);
    live--;
    free(p);
}

static int choose(struct pollfd *fds, nfds_t n, int timeout) {
    CHECK(n > 0 && (timers ? timeout == 3600000 : timeout == -1));
    calls++;
    offered = n;
    if (error) {
        errno = error;
        error = 0;
        return -1;
    }
    if (notice) {
        CHECK(n == 2);
        fds[0].revents = 0;
        fds[1].revents = notice;
        return 1;
    }
    /* Every test supplies a ready descriptor. Never hang on a bad
     * interest or a changed descriptor count. */
    int result = poll(fds, n, 0);
    CHECK(result > 0);
    return result;
}

#define poll choose
#define malloc allocate
#define free discard
#include "wait.c"
#undef poll
#undef malloc
#undef free

/* `attempts` calls of poll select the entry `index`. Without one the
 * answer comes from an earlier call, and nothing is allocated. */
static void expect(void *const *states, uint64_t n, uint64_t index, int attempts) {
    calls = allocations = 0;
    int wanted = n > 1 && (attempts || refuse);
    CHECK(vn2_pick_waiting(states, n) == index);
    CHECK(!live && calls == attempts);
    selections++;
    polls += calls;
    CHECK(allocations == wanted);
    const struct pollfd *interest = states[index];
    CHECK(!interest || !interest->revents);
}

int main(void) {
    alarm(10);
    int pair[2], other[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, other) == 0);
    void *a = queue_adopt(pair[0]), *b = queue_adopt(other[0]);
    CHECK(a && b);
    const void *left = a, *right = b;
    vn2_vec x = {0}, y = {0};
    struct vn2_wait_queue_read r = {NULL, &left, 1, &x};
    struct vn2_wait_queue_read s = {NULL, &right, 1, &y};
    vn2_start_queue_read(&r);
    vn2_start_queue_read(&s);
    void *both[] = {r.host_state, s.host_state};
    CHECK(write(other[1], "B", 1) == 1);
    expect(both + 1, 1, 0, 1);
    error = EINTR;
    expect(both, 2, 1, 2);
    void *three[] = {r.host_state, r.host_state, s.host_state};
    expect(three, 3, 2, 1);
    CHECK(write(pair[1], "A", 1) == 1);
    expect(both, 2, 0, 1);
    expect(both, 2, 1, 0);
    /* The poll that selects the first read answers for the second too. A
     * read that starts again does not take the answer of the one before. */
    expect(both, 2, 0, 1);
    CHECK(((struct pollfd *)both[1])->revents == POLLIN);
    vn2_withdraw_queue_read(&s);
    vn2_start_queue_read(&s);
    expect(both + 1, 1, 0, 1);
    CHECK(vn2_complete_queue_read(&r) == VN2_QUEUE_READ_RECEIVED);
    CHECK(x.len == 1 && *(unsigned char *)x.data == 'A');
    free(x.data);
    CHECK(vn2_complete_queue_read(&s) == VN2_QUEUE_READ_RECEIVED);
    CHECK(y.len == 1 && *(unsigned char *)y.data == 'B');
    free(y.data);

    void *empty[] = {queue_readable(a), NULL};
    expect(empty, 2, 1, 0);
    void *write_ready[] = {queue_readable(a), queue_writable(b)};
    expect(write_ready, 2, 1, 1);
    refuse = 1;
    expect(write_ready, 2, 0, 0);
    refuse = 0;
    error = EINVAL;
    expect(write_ready, 2, 0, 1);
    notice = POLLHUP;
    expect(write_ready, 2, 1, 1);
    notice = POLLERR;
    expect(write_ready, 2, 1, 1);
    notice = POLLNVAL;
    expect(write_ready, 2, 1, 1);
    notice = 0;

    /* A timer gives the delay and is no entry of the poll, so a wait
     * can hold more operations than the process may have descriptors:
     * here sixty timers and two sockets under a limit of sixteen. */
    struct queue_alarm far[2] = {{{-1, 0, 0}, INT64_MAX, -1}, {{-1, 0, 0}, INT64_MAX - 1, -1}};
    void *mixed[] = {&far[0], queue_readable(a), &far[1], queue_writable(b)};
    timers = 1;
    expect(mixed, 4, 3, 1);
    CHECK(offered == 2);
    struct rlimit all, few;
    CHECK(getrlimit(RLIMIT_NOFILE, &all) == 0);
    few = all;
    few.rlim_cur = 16;
    CHECK(setrlimit(RLIMIT_NOFILE, &few) == 0);
    void *crowd[62];
    for (int i = 0; i < 60; i++)
        crowd[i] = &far[i % 2];
    crowd[60] = queue_readable(a);
    crowd[61] = queue_writable(b);
    expect(crowd, 62, 61, 1);
    CHECK(offered == 2 && far[0].observed == -1 && far[1].observed == -1);
    CHECK(setrlimit(RLIMIT_NOFILE, &all) == 0);
    timers = 0;

    /* Ready operations take turns. The search begins after the entry
     * selected last and returns to the first one at the end. One poll
     * answers for all of them, and each answer is given out once. */
    struct pollfd third = {pair[1], POLLOUT, 0}, quiet = {pair[1], POLLIN, 0};
    void *ready[] = {queue_writable(a), queue_writable(b), &third};
    expect(ready, 3, 0, 1);
    expect(ready, 3, 1, 0);
    expect(ready, 3, 2, 0);
    expect(ready, 3, 0, 1);
    expect(ready, 2, 1, 0);
    expect(ready, 2, 0, 1);
    expect(ready, 2, 1, 0);
    void *late[] = {queue_writable(a), &quiet, queue_writable(b)};
    expect(late, 3, 2, 1);
    expect(late, 3, 0, 0);
    expect(late, 3, 2, 1);
    expect(late, 1, 0, 0);
    expect(late, 1, 0, 1);

    /* An answer is of the operation that waited when poll gave it. One
     * that starts later on the same socket asks again. */
    expect(ready, 2, 1, 1);
    CHECK(((struct pollfd *)ready[0])->revents == POLLOUT);
    ready[0] = queue_writable(a);
    expect(ready, 1, 0, 1);

    /* An operation that has failed and a timer that is due go before an
     * answer that is left, and leave it. */
    expect(ready, 2, 1, 1);
    void *failed[] = {ready[0], NULL};
    expect(failed, 2, 1, 0);
    struct queue_alarm due = {{-1, 0, 0}, 0, -1};
    void *timed[] = {ready[0], &due};
    expect(timed, 2, 1, 0);
    CHECK(due.observed > 0);
    void *distant[] = {&far[0], ready[0]};
    expect(distant, 2, 1, 0);
    CHECK(far[0].observed == -1);

    CHECK(close(other[1]) == 0);
    vn2_start_queue_read(&r);
    vn2_start_queue_read(&s);
    void *eof[] = {r.host_state, s.host_state};
    expect(eof, 2, 1, 1);
    CHECK(vn2_complete_queue_read(&s) == VN2_QUEUE_READ_DISCONNECTED);
    vn2_withdraw_queue_read(&r);
    CHECK(vn2_ext_queue_close(a) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(vn2_ext_queue_close(b) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(close(pair[1]) == 0);
    printf("%d selections by %d polls, sixty timers and two undisturbed streams\n", selections, polls);
    return 0;
}
