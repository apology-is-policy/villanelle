#define _POSIX_C_SOURCE 200809L
#ifdef __APPLE__
#define _DARWIN_C_SOURCE
#endif
#define vn2_call_listen vn2_call_loopback_http__listen
#define VN2_LISTEN_LISTENING VN2_LOOPBACK_HTTP__LISTEN_LISTENING
#define vn2_call_accept_cancellable vn2_call_loopback_http__accept_cancellable
#define VN2_ACCEPT_CANCELLABLE_ACCEPTED VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED
#define vn2_call_release vn2_call_loopback_http__release
#define VN2_RELEASE_RELEASED VN2_LOOPBACK_HTTP__RELEASE_RELEASED
#define vn2_call_receive_cancellable vn2_call_loopback_http__receive_cancellable
#include "loopback/socket_test.h"
#include "loopback/signals.h"
#include <signal.h>
#include <stdbool.h>

typedef struct { const char *data; size_t len; } bytes;
extern void settings_begin_report(void);
extern bool settings_end_report(bytes, bool, bytes, vn2_string *);
static const char contents[] = "A\0\xe2\x98\x83";
static const vn2_string body = {contents, sizeof contents - 1, 0};
static const vn2_string media = {"text/plain; charset=utf-8", 25, 0};
static const vn2_string allow = {"GET, HEAD", 9, 0};

static int cancel_on_first_turn;
uint8_t vn2_should_cancel_root(uint64_t turn) { return cancel_on_first_turn && turn == 1; }
uint64_t vn2_pick_turn(uint64_t count) { require(count > 0, "ready tasks"); return 0; }

static void consume_peer(int peer, const char *suffix, size_t suffix_len) {
    char wire[1024];
    size_t used = 0;
    for (;;) {
        require(used < sizeof wire, "bounded response");
        ssize_t n = read(peer, wire + used, sizeof wire - used);
        if (n < 0 && errno == EINTR) continue;
        require(n >= 0, "read actual response");
        if (!n) break;
        used += (size_t)n;
    }
    require(suffix_len ? (used >= suffix_len &&
            !memcmp(wire + used - suffix_len, suffix, suffix_len)) : used == 0,
            "reported payload delivered to peer");
    require(close(peer) == 0, "release peer");
}

static void request_and_send(void) {
    struct socket_pair pair = open_pair();
    char request[256];
    int n = snprintf(request, sizeof request,
        "POST /trace HTTP/1.1\r\nHost: %s\r\nX-Trace: yes\r\nContent-Length: %zu\r\n\r\n",
        pair.authority, (size_t)body.len);
    require(n > 0 && (size_t)n < sizeof request, "request length");
    send_bytes(pair.peer, request, (size_t)n);
    send_bytes(pair.peer, body.data, body.len);
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish request");
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_REQUEST,
            "selected request");
    drop_request(fields);
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_FAILED,
            "repeated receive failed");
    drop_text(fields.failed);
    const void *borrow = pair.connection;
    vn2_string failed;
    require(vn2_call_loopback_http__send(&borrow, 201, &body, &media, &allow, &failed)
            == VN2_LOOPBACK_HTTP__SEND_FAILED, "unsupported send failed");
    drop_text(failed);
    require(vn2_call_loopback_http__send(&borrow, 200, &body, &media, &allow, &failed)
            == VN2_LOOPBACK_HTTP__SEND_SENT, "selected send");
    require(vn2_call_loopback_http__reply_failure(&borrow, &failed)
            == VN2_LOOPBACK_HTTP__REPLY_FAILURE_UNAVAILABLE, "normal send already started");
    require(vn2_call_loopback_http__finish(pair.connection, &failed) == VN2_LOOPBACK_HTTP__FINISH_CLOSED,
            "selected finish");
    consume_peer(pair.peer, body.data, body.len);
}

static void refused_request(const char *request, size_t length, int tag) {
    struct socket_pair pair = open_pair();
    if (length) send_bytes(pair.peer, request, length);
    int wait = tag == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_TIMED_OUT ||
               tag == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_CANCELLED;
    if (!wait) require(shutdown(pair.peer, SHUT_WR) == 0, "end invalid request");
    if (tag == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_CANCELLED) {
        /* Isolate an ordinary host-selected cancellation. The root hook above stays false. */
        require(loopback_signals_install() == 0 && raise(SIGTERM) == 0, "latch process signal");
    }
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == tag, "selected refusal");
    const void *borrow = pair.connection;
    vn2_string failed;
    if (tag == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_MALFORMED) {
        drop_text(fields.malformed);
        require(vn2_call_loopback_http__reply_failure(&borrow, &failed)
                == VN2_LOOPBACK_HTTP__REPLY_FAILURE_SENT, "contingency sent");
    }
    if (tag == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_CANCELLED)
        require(loopback_signals_restore() == 0, "restore process signal");
    if (wait) require(shutdown(pair.peer, SHUT_WR) == 0, "end peer writes after refusal");
    require(vn2_call_loopback_http__close(pair.connection, &failed)
            == VN2_LOOPBACK_HTTP__CLOSE_CLOSED, "consume refused connection");
    if (tag == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_MALFORMED) {
        const char message[] = "Internal server error";
        consume_peer(pair.peer, message, sizeof message - 1);
    } else {
        consume_peer(pair.peer, "", 0);
    }
}

static void reset(void) {
    struct socket_pair pair = open_pair();
    struct linger immediate = {.l_onoff = 1, .l_linger = 0};
    require(setsockopt(pair.peer, SOL_SOCKET, SO_LINGER, &immediate, sizeof immediate) == 0 &&
            close(pair.peer) == 0, "reset peer");
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_DISCONNECTED,
            "observe reset");
    const void *borrow = pair.connection;
    vn2_string failed;
    require(vn2_call_loopback_http__reply_failure(&borrow, &failed) ==
            VN2_LOOPBACK_HTTP__REPLY_FAILURE_FAILED && failed.len, "record failed contingency write");
    drop_text(failed);
    require(vn2_call_loopback_http__close(pair.connection, &failed) ==
            VN2_LOOPBACK_HTTP__CLOSE_CLOSED, "consume reset connection");
}

static void withdrawn(void) {
    struct socket_pair pair = open_pair();
    struct request_fields fields = {0};
    cancel_on_first_turn = 1;
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_CANCELLED,
            "root withdrew pending receive");
    cancel_on_first_turn = 0;
    require(shutdown(pair.peer, SHUT_WR) == 0, "peer ends input");
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_FAILED &&
            text_matches(fields.failed, "request reception already started", 33),
            "first receive entered the frozen host before its withdrawal");
    drop_text(fields.failed);
    vn2_string failed;
    require(vn2_call_loopback_http__close(pair.connection, &failed) ==
            VN2_LOOPBACK_HTTP__CLOSE_CLOSED, "consume the borrowed connection");
    consume_peer(pair.peer, "", 0);
}

static void implicit_release(void) {
    struct socket_pair pair = open_pair();
    vn2_string fault;
    require(vn2_call_fault_connection(pair.connection, &fault) == VN2_FAULT &&
            text_matches(fault, "request fault", 13), "propagate the generated fault");
    drop_text(fault);
    consume_peer(pair.peer, "", 0);
}

#define REFUSE(req, tag) refused_request(req, sizeof(req) - 1, VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_##tag)

int main(void) {
    alarm(20);
    settings_begin_report();
    request_and_send();
    REFUSE("GET / HTTP/1.0\r\n\r\n", MALFORMED);
    char oversized[16384];
    memset(oversized, 'x', sizeof oversized);
    const char prefix[] = "GET / HTTP/1.1\r\nHost: localhost\r\nX-Large: ";
    memcpy(oversized, prefix, sizeof prefix - 1);
    refused_request(oversized, sizeof oversized, VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_HEADERS_TOO_LARGE);
    REFUSE("POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: 1048577\r\n\r\n", BODY_TOO_LARGE);
    REFUSE("POST / HTTP/1.1\r\nHost: localhost\r\nTransfer-Encoding: chunked\r\n\r\n", UNSUPPORTED_TRANSFER);
    REFUSE("POST / HTTP/1.1\r\nHost: localhost\r\nExpect: other\r\n\r\n", UNSUPPORTED_EXPECTATION);
    REFUSE("", TIMED_OUT);
    REFUSE("", CANCELLED);
    reset();
    withdrawn();
    implicit_release();
    vn2_string report;
    require(settings_end_report((bytes){"completed", 9}, false, (bytes){0}, &report),
            "complete structured report");
    require(fwrite(report.data, 1, report.len, stdout) == report.len, "write report");
    putchar('\n');
    drop_text(report);
    return 0;
}
