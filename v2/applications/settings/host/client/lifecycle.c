#ifdef __APPLE__
#define _DARWIN_C_SOURCE 1
#endif
#define _POSIX_C_SOURCE 200809L
#include "client.h"
#include "../loopback/signals.h"
#include <arpa/inet.h>
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

extern int settings_client_open_socket_real(uint16_t port);
static bool refuse_next_socket;

/* The failure control returns one selected OS error at the socket-open boundary.
   All other operations use the real nonblocking loopback adapter. */
int settings_client_open_socket(uint16_t port) {
    if (refuse_next_socket) {
        refuse_next_socket = false;
        errno = ECONNREFUSED;
        return -1;
    }
    return settings_client_open_socket_real(port);
}
extern bool settings_pending_ready(void *, int *, bool *, int *);
uint64_t vn2_pick_turn(uint64_t n) { assert(n); return 0; }
uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return loopback_signals_cancelled(); }
static const vn2_string local = {"127.0.0.1", 9, 0};

static uint64_t nanos(void) {
    struct timespec now;
    assert(clock_gettime(CLOCK_MONOTONIC, &now) == 0);
    return (uint64_t)now.tv_sec * 1000000000 + (uint64_t)now.tv_nsec;
}

static int bound_socket(uint16_t *port) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0);
    struct sockaddr_in addr = {.sin_family = AF_INET, .sin_addr.s_addr = htonl(UINT32_C(0x7f000001))};
    assert(bind(fd, (const struct sockaddr *)&addr, sizeof addr) == 0);
    socklen_t len = sizeof addr;
    assert(getsockname(fd, (struct sockaddr *)&addr, &len) == 0);
    *port = ntohs(addr.sin_port);
    return fd;
}

/* Observe this machine's response to a SYN without using the Rust or C adapter. */
static int raw_connect_error(uint16_t port, int timeout_ms) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    assert(fd >= 0);
    int flags = fcntl(fd, F_GETFL);
    assert(flags >= 0 && fcntl(fd, F_SETFL, flags | O_NONBLOCK) == 0);
    struct sockaddr_in addr = {.sin_family=AF_INET, .sin_port=htons(port)};
    assert(inet_pton(AF_INET, "127.0.0.1", &addr.sin_addr) == 1);
    int error = 0;
    if (connect(fd, (const struct sockaddr *)&addr, sizeof addr) < 0) {
        error = errno;
        if (error == EINPROGRESS || error == EINTR || error == EWOULDBLOCK) {
            struct pollfd wait = {.fd=fd, .events=POLLOUT};
            int ready = poll(&wait, 1, timeout_ms);
            assert(ready >= 0);
            if (ready) {
                socklen_t len = sizeof error;
                assert(getsockopt(fd, SOL_SOCKET, SO_ERROR, &error, &len) == 0);
            } else {
                error = ETIMEDOUT;
            }
        }
    }
    assert(close(fd) == 0);
    return error;
}

static int accept_peer(int listener) {
    struct pollfd p = {.fd = listener, .events = POLLIN};
    assert(poll(&p, 1, 1500) == 1);
    int peer = accept(listener, NULL, NULL);
    assert(peer >= 0);
    return peer;
}
static void peer_eof(int fd) {
    struct pollfd p = {.fd = fd, .events = POLLIN};
    assert(poll(&p, 1, 1500) == 1);
    char byte;
    assert(read(fd, &byte, 1) == 0);
    assert(close(fd) == 0);
}
static void dial_and_close(void) {
    uint16_t port;
    int listener = bound_socket(&port);
    void *owner = NULL;
    vn2_string reason = {0};
    assert(vn2_call_dial(&local, port, 0, &owner, &reason) == VN2_DIAL_TIMED_OUT);
    const vn2_string other = {"127.0.0.1\0bad", 13, 0};
    assert(vn2_call_dial(&other, port, 1000, &owner, &reason) == VN2_DIAL_UNREACHABLE);
    const char expected[] = "settings client requires 127.0.0.1";
    assert(!owner && reason.len == sizeof expected-1 && reason.cap >= reason.len);
    assert(memcmp(reason.data, expected, reason.len) == 0);
    free((void *)reason.data);
    assert(listen(listener, 4) == 0);
    int outbound = settings_client_open_socket(port);
    assert(outbound >= 0);
    int flags = fcntl(outbound, F_GETFL);
    assert(flags >= 0 && (flags & O_NONBLOCK));
    flags = fcntl(outbound, F_GETFD);
    assert(flags >= 0 && (flags & FD_CLOEXEC));
#ifdef __APPLE__
    int value = 0;
    socklen_t value_size = sizeof value;
    assert(getsockopt(outbound, SOL_SOCKET, SO_NOSIGPIPE, &value, &value_size) == 0 && value);
#endif
    int raw_peer = accept_peer(listener);
    /* The connected client's source port is reserved and has no listener. */
    struct sockaddr_in source = {0};
    socklen_t source_size = sizeof source;
    assert(getsockname(outbound, (struct sockaddr *)&source, &source_size) == 0);
    const int timeout = 500;
    uint16_t source_port = ntohs(source.sin_port);
    int error = raw_connect_error(source_port, timeout);
    assert(error != 0);
    int32_t expected_tag;
    if (error == ECONNREFUSED) expected_tag = VN2_DIAL_REFUSED;
    else if (error == ETIMEDOUT) expected_tag = VN2_DIAL_TIMED_OUT;
    else expected_tag = VN2_DIAL_UNREACHABLE;
    reason = (vn2_string){0};
    int32_t tag = vn2_call_dial(&local, source_port, timeout, &owner, &reason);
    printf("local TCP probe errno=%d (%s), expected tag=%d, observed tag=%d reason=%.*s\n",
           error, strerror(error), (int)expected_tag, (int)tag, (int)reason.len,
           reason.data ? reason.data : "");
    fflush(stdout);
    assert(tag == expected_tag && !owner);
    if (tag == VN2_DIAL_UNREACHABLE) {
        assert(reason.len && reason.cap >= reason.len);
        free((void *)reason.data);
    } else assert(!reason.data);
    reason = (vn2_string){0};
    refuse_next_socket = true;
    assert(vn2_call_dial(&local, port, 2000, &owner, &reason) == VN2_DIAL_REFUSED);
    assert(!refuse_next_socket && !owner && !reason.data);
    assert(close(outbound) == 0);
    peer_eof(raw_peer);
    for (unsigned attempt = 0; attempt < 2; ++attempt) {
        assert(vn2_call_dial(&local, port, 2000, &owner, &reason) == VN2_DIAL_CONNECTED && owner);
        int peer = accept_peer(listener);
        if (attempt == 0) assert(vn2_call_retire(owner) == VN2_RETIRE_CLOSED);
        else vn2_release_connection(owner);
        peer_eof(peer);
    }
    /* The started operation retains its socket until complete or withdrawal.
       Withdraw the unselected operation after the kernel established the connection. */
    struct vn2_wait_connect w = {.in_host=&local, .in_port=port, .in_timeout_ms=2000};
    vn2_start_connect(&w);
    int peer = accept_peer(listener);
    vn2_withdraw_connect(&w);
    assert(!w.host_state);
    peer_eof(peer);
    assert(loopback_signals_install() == 0);
    owner = NULL;
    reason = (vn2_string){0};
    w = (struct vn2_wait_connect){.in_host=&local, .in_port=port, .in_timeout_ms=2000,
                                  .out_0_connected_0=&owner, .out_3_unreachable_0=&reason};
    vn2_start_connect(&w);
    peer = accept_peer(listener);
    assert(raise(SIGTERM) == 0);
    assert(vn2_pick_waiting(&w.host_state, 1) == 0);
    assert(vn2_complete_connect(&w) == VN2_CONNECT_CANCELLED);
    assert(!w.host_state && !owner && !reason.data);
    peer_eof(peer);
    assert(loopback_signals_restore() == 0);
    assert(close(listener) == 0);
}

static void timers(void) {
    uint32_t first = 0, last = 9;
    uint64_t start = nanos();
    assert(vn2_call_timer(25, 19, &first) == VN2_TIMER_DONE && first == 19);
    assert(nanos() - start >= 25000000);
    start = nanos();
    assert(vn2_call_race(UINT32_MAX, &first, &last) == VN2_RACE_FINISHED);
    assert(first == 2 && last == 0 && nanos() - start < 2000000000);
    struct vn2_wait_sleep w = {.in_ms=UINT32_MAX};
    vn2_start_sleep(&w);
    int fd, ms;
    bool writable;
    assert(!settings_pending_ready(w.host_state, &fd, &writable, &ms));
    assert(fd == -1 && !writable && ms == INT_MAX);
    vn2_withdraw_sleep(&w);
    assert(!w.host_state);
}

static void signal_a_parked_timer(void) {
    assert(loopback_signals_install() == 0);
    struct vn2_wait_sleep w = {.in_ms=5000};
    vn2_start_sleep(&w);
    int fd, ms;
    bool writable;
    assert(!settings_pending_ready(w.host_state, &fd, &writable, &ms));
    pid_t parent = getpid(), child = fork();
    assert(child >= 0);
    if (!child) {
        struct timespec delay = {.tv_nsec=30000000};
        while (nanosleep(&delay, &delay) < 0 && errno == EINTR) {}
        _exit(kill(parent, SIGTERM) < 0);
    }
    uint64_t start = nanos();
    assert(vn2_pick_waiting(&w.host_state, 1) == 0);
    assert(vn2_complete_sleep(&w) == VN2_SLEEP_CANCELLED && !w.host_state);
    assert(nanos() - start < 2000000000);
    int status;
    assert(waitpid(child, &status, 0) == child && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    assert(loopback_signals_restore() == 0);
}

int main(void) {
    alarm(12);
    dial_and_close();
    timers();
    signal_a_parked_timer();
    return 0;
}
