#include "loopback.h"
#include <arpa/inet.h>
#include <errno.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static uint64_t cancel_at;

static void require(int ok, const char *reason) {
    if (!ok) {
        fprintf(stderr, "loopback accept: %s\n", reason);
        exit(1);
    }
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    return cancel_at != 0 && turn == cancel_at;
}

uint64_t vn2_pick_turn(uint64_t count) {
    require(count > 0, "empty ready list");
    return 0;
}

static void drop_text(vn2_string text) {
    if (text.cap) free((void *)text.data);
}

struct endpoint {
    void *handle;
    struct sockaddr_in address;
};

static struct endpoint open_listener(void) {
    struct endpoint endpoint = {0};
    vn2_string authority, failure;
    int32_t result = vn2_call_loopback_http__listen(0, &endpoint.handle, &authority, &failure);
    require(result == VN2_LOOPBACK_HTTP__LISTEN_LISTENING && endpoint.handle, "bind port zero");
    const char prefix[] = "127.0.0.1:";
    size_t start = sizeof prefix - 1;
    require(authority.len > start && authority.len <= start + 5 &&
            memcmp(authority.data, prefix, start) == 0, "IPv4 loopback authority");
    unsigned port = 0;
    for (size_t i = start; i < authority.len; i++) {
        char c = authority.data[i];
        require(c >= '0' && c <= '9', "decimal port");
        port = port * 10 + (unsigned)(c - '0');
    }
    require(port > 0 && port <= UINT16_MAX, "assigned port");
    endpoint.address.sin_family = AF_INET;
    endpoint.address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    endpoint.address.sin_port = htons((uint16_t)port);
    drop_text(authority);
    return endpoint;
}

static int connect_peer(const struct endpoint *endpoint) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    require(fd >= 0, "client socket");
    require(connect(fd, (const struct sockaddr *)&endpoint->address,
                    sizeof endpoint->address) == 0, "connect to assigned address");
    require(shutdown(fd, SHUT_WR) == 0, "client completed its request");
    return fd;
}

static void expect_eof(int fd) {
    struct pollfd watch = {.fd = fd, .events = POLLIN};
    char byte;
    require(poll(&watch, 1, 2000) == 1 && read(fd, &byte, 1) == 0, "peer saw connection close");
    require(close(fd) == 0, "client descriptor closed");
}

static void release_listener(struct endpoint endpoint) {
    require(vn2_call_loopback_http__release(endpoint.handle) == VN2_LOOPBACK_HTTP__RELEASE_RELEASED,
            "listener release");
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    require(fd >= 0, "post-release client socket");
    require(connect(fd, (const struct sockaddr *)&endpoint.address, sizeof endpoint.address) == -1
                && errno == ECONNREFUSED, "released listener stopped accepting");
    require(close(fd) == 0, "post-release descriptor closed");
}

int main(void) {
    alarm(15);
    struct endpoint left = open_listener(), right = open_listener();
    require(left.address.sin_port != right.address.sin_port, "distinct listeners");
    const void *a = left.handle, *b = right.handle;
    uint32_t first, second;
    int peer = connect_peer(&right);
    require(vn2_call_wait_pair(&a, &b, 60000, 1, &first, &second) == VN2_WAIT_PAIR_FINISHED &&
            first == 22 && second == 0, "ready younger socket wins, older accept withdrawn");
    expect_eof(peer);
    peer = connect_peer(&right);
    require(vn2_call_wait_pair(&a, &b, 50, 0, &first, &second) == VN2_WAIT_PAIR_FINISHED &&
            ((first == 22 && second == 1) || (first == 1 && second == 22)),
            "one socket accepted, other listener reached its deadline");
    expect_eof(peer);

    void *connection;
    vn2_string failure;
    for (unsigned i = 0; i < 2; i++) {
        uint32_t invalid = i ? 60001 : 0;
        require(vn2_call_loopback_http__accept_cancellable(&a, invalid, &connection, &failure)
                    == VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_FAILED &&
                failure.len > 0, "invalid idle period refused");
        drop_text(failure);
    }
    peer = connect_peer(&left);
    /* The wrapper has issued its await when the first scheduling turn begins. */
    cancel_at = 1;
    require(vn2_call_loopback_http__accept_cancellable(&a, 60000, &connection, &failure)
                == VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_CANCELLED, "root cancelled pending accept");
    cancel_at = 0;
    require(vn2_call_loopback_http__accept_cancellable(&a, 1000, &connection, &failure)
                == VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED, "cancel left queued client intact");
    require(vn2_call_loopback_http__close(connection, &failure) == VN2_LOOPBACK_HTTP__CLOSE_CLOSED,
            "connection released");
    expect_eof(peer);
    release_listener(left);
    release_listener(right);
    puts("loopback accepts: two live listeners, queued clients, idle, invalid periods, set and root cancellation");
    return 0;
}
