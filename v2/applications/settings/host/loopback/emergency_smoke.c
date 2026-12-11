/* This fixture imports the transport, so its public entries are module-qualified. */
#define vn2_call_listen vn2_call_loopback_http__listen
#define VN2_LISTEN_LISTENING VN2_LOOPBACK_HTTP__LISTEN_LISTENING
#define vn2_call_accept_cancellable vn2_call_loopback_http__accept_cancellable
#define VN2_ACCEPT_CANCELLABLE_ACCEPTED VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED
#define vn2_call_release vn2_call_loopback_http__release
#define VN2_RELEASE_RELEASED VN2_LOOPBACK_HTTP__RELEASE_RELEASED
#define vn2_call_receive_cancellable vn2_call_loopback_http__receive_cancellable
#include "socket_test.h"

static const char emergency[] =
    "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 21\r\n"
    "Content-Type: text/plain; charset=utf-8\r\nConnection: close\r\n"
    "Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\nInternal server error";
static const char ordinary[] =
    "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nContent-Type: application/json\r\n"
    "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n{}";

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { require(count > 0, "ready tasks"); return 0; }

static void expect_bytes_and_eof(int peer, const char *expected, size_t length) {
    char chunk[256];
    while (1) {
        ssize_t n = read(peer, chunk, sizeof chunk);
        if (n < 0 && errno == EINTR) continue;
        require(n >= 0, "read HTTP response");
        if (!n) break;
        require((size_t)n <= length && memcmp(chunk, expected, (size_t)n) == 0,
                "exact HTTP response before EOF");
        expected += n;
        length -= (size_t)n;
    }
    require(length == 0, "complete HTTP response");
    require(close(peer) == 0, "release peer");
}

static void fault_before_response(int head) {
    struct socket_pair pair = open_pair();
    const char *method = head ? "HEAD" : "GET";
    char request[128];
    int n = snprintf(request, sizeof request, "%s / HTTP/1.1\r\nHost: %s\r\n\r\n",
                     method, pair.authority);
    require(n > 0 && (size_t)n < sizeof request, "request length");
    send_bytes(pair.peer, request, (size_t)n);
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish request");
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_REQUEST,
            "receive method");
    require(text_matches(fields.method, method, strlen(method)), "received requested method");
    drop_request(fields);
    require(vn2_call_serve(pair.connection, 1) == VN2_SERVE_HANDLED, "handled request fault");
    expect_bytes_and_eof(pair.peer, emergency, strlen(emergency) - (head ? 21 : 0));
}

static void response_already_started(void) {
    struct socket_pair pair = open_pair();
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish request");
    const void *borrow = pair.connection;
    const vn2_string body = {"{}", 2, 0}, media = {"application/json", 16, 0}, allow = {0};
    vn2_string failure;
    require(vn2_call_loopback_http__send(&borrow, 200, &body, &media, &allow, &failure)
            == VN2_LOOPBACK_HTTP__SEND_SENT, "send ordinary response");
    require(vn2_call_attempt(&borrow, &failure) == VN2_ATTEMPT_UNAVAILABLE,
            "contingency unavailable after ordinary response starts");
    require(vn2_call_serve(pair.connection, 1) == VN2_SERVE_HANDLED, "fault after send");
    expect_bytes_and_eof(pair.peer, ordinary, strlen(ordinary));
}

static void first_attempt_only(void) {
    struct socket_pair pair = open_pair();
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish request");
    const void *borrow = pair.connection;
    vn2_string failure;
    require(vn2_call_attempt(&borrow, &failure) == VN2_ATTEMPT_SENT, "first failure reply sent");
    require(vn2_call_attempt(&borrow, &failure) == VN2_ATTEMPT_UNAVAILABLE, "second reply refused");
    require(vn2_call_serve(pair.connection, 0) == VN2_SERVE_HANDLED, "normal boundary close");
    expect_bytes_and_eof(pair.peer, emergency, strlen(emergency));
}

static void reset_peer(void) {
    struct socket_pair pair = open_pair();
    struct linger immediate = {.l_onoff = 1, .l_linger = 0};
    require(setsockopt(pair.peer, SOL_SOCKET, SO_LINGER, &immediate, sizeof immediate) == 0,
            "request TCP reset");
    require(close(pair.peer) == 0, "reset peer");
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_LOOPBACK_HTTP__RECEIVE_CANCELLABLE_DISCONNECTED,
            "observe reset before writing");
    const void *borrow = pair.connection;
    vn2_string failure;
    require(vn2_call_attempt(&borrow, &failure) == VN2_ATTEMPT_FAILED, "return write failure");
    require(failure.len > 0 && failure.cap >= failure.len, "own the I/O error message");
    drop_text(failure);
    require(vn2_call_attempt(&borrow, &failure) == VN2_ATTEMPT_UNAVAILABLE,
            "failed write consumed the reply opportunity");
    require(vn2_call_serve(pair.connection, 0) == VN2_SERVE_HANDLED, "consume reset connection");
}

int main(void) {
    alarm(15);
    fault_before_response(0);
    fault_before_response(1);
    response_already_started();
    first_attempt_only();
    reset_peer();
    puts("loopback contingency: GET and HEAD 500, committed response, one reply, reset failure, EOF");
    return 0;
}
