#define _POSIX_C_SOURCE 200809L
#ifdef __APPLE__
#define _DARWIN_C_SOURCE
#endif
/* This fixture imports the transport through the two-listener Rails program. */
#define vn2_call_listen vn2_call_loopback_http__listen
#define VN2_LISTEN_LISTENING VN2_LOOPBACK_HTTP__LISTEN_LISTENING
#define vn2_call_accept_cancellable vn2_call_loopback_http__accept_cancellable
#define VN2_ACCEPT_CANCELLABLE_ACCEPTED VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED
#define vn2_call_release vn2_call_loopback_http__release
#define VN2_RELEASE_RELEASED VN2_LOOPBACK_HTTP__RELEASE_RELEASED
#define vn2_call_receive_cancellable vn2_call_loopback_http__receive_cancellable
#include "socket_test.h"
#include "signals.h"
#include <poll.h>
#include <signal.h>
#include <sys/wait.h>

static int witnessed_poll(struct pollfd *, nfds_t, int);
#define poll witnessed_poll
#define vn2_complete_http_accept saved_complete_accept
#define vn2_withdraw_http_accept saved_withdraw_accept
#include "wait.c"
#undef poll
#undef vn2_complete_http_accept
#undef vn2_withdraw_http_accept

static int notify_child = -1;
static int observing, wake_polls, latched_polls, selected_accepts, withdrawn_accepts;
static volatile sig_atomic_t restored_signals;

static void saved_handler(int sig) { (void)sig; ++restored_signals; }
uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return loopback_signals_cancelled(); }
uint64_t vn2_pick_turn(uint64_t count) { require(count > 0, "ready tasks"); return 0; }

int32_t vn2_complete_http_accept(struct vn2_wait_http_accept *r) {
    int32_t result = saved_complete_accept(r);
    if (observing) {
        require(result == VN2_HTTP_ACCEPT_CANCELLED, "ordinary selected accept is cancelled");
        ++selected_accepts;
    }
    return result;
}
void vn2_withdraw_http_accept(struct vn2_wait_http_accept *r) {
    if (observing) ++withdrawn_accepts;
    saved_withdraw_accept(r);
}

static int witnessed_poll(struct pollfd *fds, nfds_t count, int ms) {
    if (observing) {
        int has_pipe = 0;
        for (nfds_t i = 0; i < count; ++i) {
            if (fds[i].fd == loopback_signals_fd()) has_pipe = 1;
        }
        if (notify_child >= 0) {
            require(has_pipe && count >= 2, "poll covers signal pipe and actual sockets");
            char ready = 1;
            require(write(notify_child, &ready, 1) == 1, "release signal sender");
            require(close(notify_child) == 0, "close synchronization pipe");
            notify_child = -1;
            ++wake_polls;
        } else if (loopback_signals_cancelled()) {
            require(!has_pipe, "a latched signal cannot spin the noncancellable wait");
            ++latched_polls;
        }
    }
    return poll(fds, count, ms);
}

static pid_t signal_during_wait(int sig) {
    int sync[2];
    require(pipe(sync) == 0, "signal synchronization pipe");
    pid_t parent = getpid(), child = fork();
    require(child >= 0, "fork signal sender");
    if (child == 0) {
        close(sync[1]);
        char ready;
        ssize_t result;
        do { result = read(sync[0], &ready, 1); } while (result < 0 && errno == EINTR);
        _exit(result == 1 && kill(parent, sig) == 0 ? 0 : 1);
    }
    close(sync[0]);
    notify_child = sync[1];
    observing = 1;
    wake_polls = latched_polls = selected_accepts = withdrawn_accepts = 0;
    return child;
}

static void reap(pid_t child) {
    int status;
    pid_t done;
    do { done = waitpid(child, &status, 0); } while (done < 0 && errno == EINTR);
    require(done == child && WIFEXITED(status) && WEXITSTATUS(status) == 0, "signal sender exited");
    require(wake_polls == 1 && notify_child == -1 && loopback_signals_cancelled(), "observed signal");
    observing = 0;
}

static void install(void) {
    require(loopback_signals_install() == 0 && !loopback_signals_cancelled(), "fresh installation");
    errno = 0;
    require(loopback_signals_install() == -1 && errno == EALREADY, "duplicate install refused");
}

static void restore(int sig) {
    require(loopback_signals_restore() == 0 && loopback_signals_fd() == -1 &&
            !loopback_signals_cancelled(), "removed process handler and signal pipe");
    sig_atomic_t old = restored_signals;
    require(raise(sig) == 0 && restored_signals == old + 1, "restore preceding signal action");
}

static void *listen_zero(void) {
    void *listener;
    vn2_string authority, failure;
    require(vn2_call_listen(0, &listener, &authority, &failure) == VN2_LISTEN_LISTENING, "listen");
    drop_text(authority);
    return listener;
}

static void two_accepts(int sig) {
    void *a = listen_zero(), *b = listen_zero();
    const void *left = a, *right = b;
    install();
    pid_t child = signal_during_wait(sig);
    uint32_t first = 99, second = 99;
    require(vn2_call_wait_pair(&left, &right, 60000, 0, &first, &second) == VN2_WAIT_PAIR_FINISHED &&
            first == 0 && second == 0, "two parked accepts return cancelled");
    reap(child);
    require(selected_accepts == 1 && withdrawn_accepts == 1,
            "one accept selected by host, one withdrawn by root");
    restore(sig);
    require(vn2_call_release(a) == VN2_RELEASE_RELEASED &&
            vn2_call_release(b) == VN2_RELEASE_RELEASED, "release both listeners after cancellation");
}

static void waiting_reader(int sig) {
    struct socket_pair pair = open_pair();
    install();
    pid_t child = signal_during_wait(sig);
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_CANCELLED,
            "selected reader returned cancellation");
    reap(child);

    const void *borrow = pair.connection;
    const vn2_string body = {"stopping", 8, 0}, media = {"text/plain; charset=utf-8", 25, 0},
                     allow = {0};
    vn2_string failed;
    require(vn2_call_loopback_http__send(&borrow, 503, &body, &media, &allow, &failed)
            == VN2_LOOPBACK_HTTP__SEND_SENT, "cancelled reader can still send shutdown response");
    require(shutdown(pair.peer, SHUT_WR) == 0, "peer finished input");
    require(vn2_call_loopback_http__finish(pair.connection, &failed)
            == VN2_LOOPBACK_HTTP__FINISH_CLOSED, "finish after shutdown response");
    char response[512];
    size_t size = 0;
    while (size < sizeof response) {
        ssize_t n = read(pair.peer, response + size, sizeof response - size);
        if (n < 0 && errno == EINTR) continue;
        require(n >= 0, "read shutdown response");
        if (!n) break;
        size += (size_t)n;
    }
    const char expected[] = "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 8\r\n"
        "Content-Type: text/plain; charset=utf-8\r\nConnection: close\r\nCache-Control: no-store\r\n"
        "X-Content-Type-Options: nosniff\r\n\r\nstopping";
    require(size == sizeof expected - 1 && !memcmp(response, expected, size), "exact 503 and EOF");
    require(close(pair.peer) == 0, "release peer");
    restore(sig);
}

static void draining_writer(int sig) {
    struct socket_pair pair = open_pair();
    install();
    pid_t child = signal_during_wait(sig);
    vn2_string failed;
    require(vn2_call_loopback_http__finish(pair.connection, &failed)
            == VN2_LOOPBACK_HTTP__FINISH_CLOSED, "signal preserves noncancellable bounded finish");
    reap(child);
    char byte;
    require(read(pair.peer, &byte, 1) == 0 && close(pair.peer) == 0, "drained connection EOF");
    restore(sig);
}

static void second_signal(int first, int second) {
    pid_t child = fork();
    require(child >= 0, "fork second signal scenario");
    if (child == 0) {
        if (loopback_signals_install() != 0 || raise(first) != 0 ||
            !loopback_signals_cancelled() || raise(second) != 0) _exit(1);
        _exit(2);
    }
    int status;
    pid_t done;
    do { done = waitpid(child, &status, 0); } while (done < 0 && errno == EINTR);
    require(done == child && WIFEXITED(status) && WEXITSTATUS(status) == 128 + second,
            "second signal exits immediately with its CLI status");
}

int main(void) {
    alarm(15);
    struct sigaction action = {0}, old_int, old_term;
    action.sa_handler = saved_handler;
    sigemptyset(&action.sa_mask);
    require(sigaction(SIGINT, &action, &old_int) == 0 && sigaction(SIGTERM, &action, &old_term) == 0,
            "install preceding signal actions");
    two_accepts(SIGTERM);
    two_accepts(SIGINT);
    waiting_reader(SIGTERM);
    waiting_reader(SIGINT);
    draining_writer(SIGTERM);
    second_signal(SIGTERM, SIGINT);
    second_signal(SIGINT, SIGTERM);
    require(sigaction(SIGINT, &old_int, NULL) == 0 && sigaction(SIGTERM, &old_term, NULL) == 0,
            "restore process defaults");
    puts("loopback signals: SIGINT and SIGTERM wake parked accepts and receives; 503, finish, EOF, second statuses 130/143");
    return 0;
}
