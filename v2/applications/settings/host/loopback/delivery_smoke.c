#include "socket_test.h"

static const char body[] = "A\xe2\x98\x83\0B";
static const char media[] = "text/plain; charset=utf-8";

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { require(count > 0, "ready tasks"); return 0; }

static vn2_string owned_text(const char *bytes, size_t length) {
    if (!length) return (vn2_string){0};
    char *data = malloc(length);
    require(data != NULL, "allocate owned string");
    memcpy(data, bytes, length);
    return (vn2_string){data, length, length};
}

/* The generated Rails entry consumes each of these three string values. */
static int32_t send_response(struct socket_pair pair, uint32_t status, const char *allow,
                             vn2_string *failed) {
    const void *borrow = pair.connection;
    vn2_string data = owned_text(body, sizeof body - 1);
    vn2_string content_type = owned_text(media, sizeof media - 1);
    vn2_string methods = owned_text(allow, strlen(allow));
    return vn2_call_send(&borrow, status, &data, &content_type, &methods, failed);
}

static void rejected(struct socket_pair pair, uint32_t status, const char *message) {
    vn2_string failure;
    require(send_response(pair, status, "", &failure) == VN2_SEND_FAILED, "send rejected");
    require(text_matches(failure, message, strlen(message)), "specific send failure");
    drop_text(failure);
}

static void exchange(const char *method, uint32_t status, const char *reason, const char *allow) {
    struct socket_pair pair = open_pair();
    char wire[512];
    int length = snprintf(wire, sizeof wire, "%s /config HTTP/1.1\r\nHost: %s\r\n\r\n",
                          method, pair.authority);
    require(length > 0 && (size_t)length < sizeof wire, "request length");
    send_bytes(pair.peer, wire, (size_t)length);
    if (strcmp(method, "HEAD") == 0) {
        require(shutdown(pair.peer, SHUT_WR) == 0, "HEAD peer finishes writing");
    }
    struct request_fields request = {0};
    require(receive_request(pair, &request) == VN2_RECEIVE_CANCELLABLE_REQUEST, "receive request");
    require(text_matches(request.method, method, strlen(method)), "received method");
    drop_request(request);

    vn2_string failure;
    rejected(pair, 201, "unsupported response status");
    require(send_response(pair, status, allow, &failure) == VN2_SEND_SENT, "send permitted response");
    rejected(pair, status, "response already started");
    require(vn2_call_finish(pair.connection, &failure) == VN2_FINISH_CLOSED, "finish connection");

    char expected[512];
    length = snprintf(expected, sizeof expected,
        "HTTP/1.1 %u %s\r\nContent-Length: 6\r\nContent-Type: text/plain; charset=utf-8\r\n"
        "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n%s\r\n",
        (unsigned)status, reason, *allow ? "Allow: GET, HEAD\r\n" : "");
    require(length > 0 && (size_t)length + sizeof body < sizeof expected, "response length");
    size_t expected_size = (size_t)length;
    if (strcmp(method, "HEAD") != 0) {
        memcpy(expected + expected_size, body, sizeof body - 1);
        expected_size += sizeof body - 1;
    }
    size_t received = 0;
    for (;;) {
        ssize_t count = read(pair.peer, wire, sizeof wire);
        if (count < 0 && errno == EINTR) continue;
        require(count >= 0, "read response");
        if (!count) break;
        require((size_t)count <= expected_size - received, "no extra response bytes");
        require(memcmp(wire, expected + received, (size_t)count) == 0, "exact response bytes");
        received += (size_t)count;
    }
    require(received == expected_size, "complete response before EOF");
    require(close(pair.peer) == 0, "close peer");
}

int main(void) {
    alarm(15);
    exchange("GET", 200, "OK", "");
    exchange("HEAD", 200, "OK", "");
    exchange("POST", 405, "Method Not Allowed", "GET, HEAD");
    puts("loopback delivery: GET bytes, HEAD length without body, Allow, two send failures, finish EOF");
    return 0;
}
