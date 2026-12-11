#include "socket_test.h"

static uint64_t cancel_at;
uint8_t vn2_should_cancel_root(uint64_t turn) { return cancel_at != 0 && cancel_at == turn; }
uint64_t vn2_pick_turn(uint64_t count) { require(count > 0, "ready tasks"); return 0; }

static void close_pair(struct socket_pair pair) {
    vn2_string failure;
    require(vn2_call_close(pair.connection, &failure) == VN2_CLOSE_CLOSED, "close connection");
    char byte;
    require(read(pair.peer, &byte, 1) == 0, "peer EOF after close");
    require(close(pair.peer) == 0, "close peer");
}

static void check_header(const vn2_map *headers, size_t rank, const char *key, const char *value) {
    const vn2_map_string_string_entry *entry = vn2_map_string_string_entry_at(headers, rank);
    require(entry && text_matches(entry->key, key, strlen(key)) &&
            text_matches(entry->value, value, strlen(value)), "typed header key and value");
}

static void already_started(struct socket_pair pair) {
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_RECEIVE_CANCELLABLE_FAILED, "second receive");
    const char message[] = "request reception already started";
    require(text_matches(fields.failed, message, sizeof message - 1), "second-receive reason");
    drop_text(fields.failed);
}

int main(void) {
    alarm(15);
    struct socket_pair pair = open_pair();
    const char contents[] = "A\xe2\x98\x83\0B";
    char head[256];
    int length = snprintf(head, sizeof head,
        "GET /config?view=full HTTP/1.1\r\nHost: %s\r\nX-Trace: smoke\r\nContent-Length: %zu\r\n\r\n",
        pair.authority, sizeof contents - 1);
    require(length > 0 && (size_t)length < sizeof head, "request length");
    send_bytes(pair.peer, head, (size_t)length);
    send_bytes(pair.peer, contents, sizeof contents - 1);
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish request bytes");
    struct request_fields fields = {0};
    require(receive_request(pair, &fields) == VN2_RECEIVE_CANCELLABLE_REQUEST, "GET request");
    require(text_matches(fields.method, "GET", 3) &&
            text_matches(fields.target, "/config?view=full", 17), "method and target");
    require(text_matches(fields.body, contents, sizeof contents - 1), "Unicode and NUL in body");
    require(fields.headers.len == 3, "three headers");
    check_header(&fields.headers, 0, "content-length", "6");
    check_header(&fields.headers, 1, "host", pair.authority);
    check_header(&fields.headers, 2, "x-trace", "smoke");
    drop_request(fields);
    already_started(pair);
    close_pair(pair);

    pair = open_pair();
    require(shutdown(pair.peer, SHUT_WR) == 0, "empty peer closes its write half");
    require(receive_request(pair, &fields) == VN2_RECEIVE_CANCELLABLE_DISCONNECTED, "empty EOF");
    close_pair(pair);

    pair = open_pair();
    const char older_http[] = "GET / HTTP/1.0\r\n\r\n";
    send_bytes(pair.peer, older_http, sizeof older_http - 1);
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish HTTP/1.0 request");
    require(receive_request(pair, &fields) == VN2_RECEIVE_CANCELLABLE_MALFORMED, "HTTP version");
    const char mismatch[] = "HTTP/1.1 required";
    require(text_matches(fields.malformed, mismatch, sizeof mismatch - 1), "HTTP version reason");
    drop_text(fields.malformed);
    close_pair(pair);

    pair = open_pair();
    cancel_at = 1;
    require(receive_request(pair, &fields) == VN2_RECEIVE_CANCELLABLE_CANCELLED, "cancel receive");
    cancel_at = 0;
    require(shutdown(pair.peer, SHUT_WR) == 0, "finish cancelled peer");
    already_started(pair);
    close_pair(pair);
    puts("loopback receive: exact request, typed headers, EOF, HTTP version, repeated receive and cancellation");
    return 0;
}
