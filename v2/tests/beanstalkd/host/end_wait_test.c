#include "connection.h"
#include "expect.h"
#include "module.h"
#include "queue_clock.h"
#include "../../settings/host/loopback/signals.h"

#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t ready_count) {
    CHECK(ready_count == 1);
    return 0;
}

static void retired(struct vn2_wait_queue_hangup *r) {
    const struct queue_connection *link = *r->in_connection;
    CHECK(!r->host_state && !link->socket.end.waiting && !queue_ready(NULL));
}

/* Start a wait, and look whether the system reports the end at once. */
static void start(struct vn2_wait_queue_hangup *r, int ended) {
    const struct queue_connection *link = *r->in_connection;
    vn2_start_queue_hangup(r);
    CHECK(r->host_state == &link->socket.end && link->socket.end.waiting);
    CHECK(queue_collect(0) == 0);
    CHECK(queue_ready(NULL) == (ended ? r->host_state : NULL) && link->socket.ended == ended);
}

/* What nobody can use is reported once at most, or a server with nothing
 * to do would never rest. */
static void quiet(void) {
    int64_t before, after;
    CHECK(queue_collect(0) == 0 && (before = queue_wall_time()) > 0);
    CHECK(queue_collect(60) == 0 && (after = queue_wall_time()) > 0);
    CHECK(after - before > 50000000);
}

/* `queued` bytes stay unread. A read before the wait watches the socket
 * for bytes, and that must not wake the wait either. A peer that fills
 * the buffer of the socket is still seen to leave. */
static void watch(size_t queued, int read_first) {
    static char input[1 << 21], output[1 << 21];
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *handle = queue_adopt(pair[0]);
    CHECK(handle);
    const void *borrow = handle;
    const struct queue_connection *link = handle;
    struct vn2_wait_queue_hangup r = {NULL, &borrow};
    if (read_first) {
        vn2_vec data = {0};
        struct vn2_wait_queue_read reading = {NULL, &borrow, 100, &data};
        vn2_start_queue_read(&reading);
        CHECK(link->socket.input == QUEUE_BYTES);
        vn2_withdraw_queue_read(&reading);
    }
    for (size_t i = 0; i < sizeof input; i++)
        input[i] = (char)(i * 7 + i / 251);
    size_t kept = 0;
    ssize_t n;
    CHECK(fcntl(pair[1], F_SETFL, O_NONBLOCK) == 0);
    while (kept < queued && (n = write(pair[1], input + kept, queued - kept)) > 0)
        kept += (size_t)n;
    CHECK(kept == queued || errno == EAGAIN);

    start(&r, 0);
    vn2_withdraw_queue_hangup(&r);
    retired(&r);
    start(&r, 0);
    CHECK(link->socket.input == (queued || !read_first ? QUEUE_END : QUEUE_BYTES));
    quiet();
    CHECK(!queue_ready(NULL));
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_FAILED);
    retired(&r);

    start(&r, 0);
    CHECK(shutdown(pair[1], SHUT_WR) == 0);
    CHECK(queue_collect(1000) == 0 && queue_ready(NULL) == r.host_state);
    vn2_withdraw_queue_hangup(&r);
    retired(&r);
    /* The end lasts, also for a wait that starts after it was reported. */
    start(&r, 1);
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_CLOSED);
    retired(&r);
    quiet();
    CHECK(!queue_ready(NULL));
    for (size_t got = 0; got < kept; got += (size_t)n)
        CHECK((n = read(pair[0], output + got, sizeof output - got)) > 0);
    CHECK(!memcmp(input, output, kept));
    char bytes[2];
    CHECK(read(pair[0], bytes, 2) == 0);
    CHECK(write(pair[0], "ok", 2) == 2);
    CHECK(read(pair[1], bytes, 2) == 2 && !memcmp(bytes, "ok", 2));

    CHECK(loopback_signals_install() == 0);
    start(&r, 1);
    CHECK(raise(SIGTERM) == 0);
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_CANCELLED);
    retired(&r);
    CHECK(loopback_signals_restore() == 0);
    CHECK(vn2_ext_queue_close(handle) == VN2_QUEUE_CLOSE_CLOSED);
    CHECK(close(pair[1]) == 0);
}

/* A socket that the system does not watch has no wait. */
static void refused(void) {
    struct queue_connection broken = {.window = QUEUE_WINDOW};
    queue_socket_open(&broken.socket, -1);
    const void *borrow = &broken;
    struct vn2_wait_queue_hangup r = {NULL, &borrow};
    vn2_start_queue_hangup(&r);
    CHECK(!r.host_state);
    CHECK(vn2_complete_queue_hangup(&r) == VN2_QUEUE_HANGUP_FAILED);
    retired(&r);
}

int main(void) {
    alarm(10);
    for (int read_first = 0; read_first < 2; read_first++) {
        watch(0, read_first);
        watch(16, read_first);
        watch(1 << 21, read_first);
    }
    refused();
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *link = queue_adopt(pair[0]);
    CHECK(link && close(pair[1]) == 0);
    uint8_t code = 9;
    CHECK(vn2_call_observe(link, &code) == VN2_OBSERVE_CLOSED && code == 0);
    puts("six half closes, retained input, one refusal and one complete close");
    return 0;
}
