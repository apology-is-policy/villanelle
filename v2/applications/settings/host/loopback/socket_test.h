#ifndef SETTINGS_SOCKET_TEST_H
#define SETTINGS_SOCKET_TEST_H

#include "loopback.h"
#include <arpa/inet.h>
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

struct socket_pair {
    int peer;
    void *connection;
    char authority[32];
};

struct request_fields {
    vn2_string method, target, body;
    vn2_map headers;
    vn2_string malformed, failed;
};

static inline void require(int ok, const char *reason) {
    if (!ok) {
        fprintf(stderr, "loopback socket fixture: %s\n", reason);
        exit(1);
    }
}

static inline void drop_text(vn2_string text) {
    if (text.cap) free((void *)text.data);
}

static inline int text_matches(vn2_string text, const char *bytes, size_t length) {
    return text.len == length && (!length || memcmp(text.data, bytes, length) == 0);
}

/* Both peers belong to this fixture. The production library creates the
   listener and accepts the connection through its generated Rails entries. */
static inline struct socket_pair open_pair(void) {
    struct socket_pair pair = {0};
    vn2_string authority, failure;
    void *listener;
    require(vn2_call_listen(0, &listener, &authority, &failure) == VN2_LISTEN_LISTENING, "listen");
    require(authority.len < sizeof pair.authority, "authority length");
    memcpy(pair.authority, authority.data, authority.len);
    drop_text(authority);
    const char prefix[] = "127.0.0.1:";
    require(strncmp(pair.authority, prefix, sizeof prefix - 1) == 0, "bound IPv4 loopback");
    char *end;
    unsigned long port = strtoul(pair.authority + sizeof prefix - 1, &end, 10);
    require(*end == '\0' && port > 0 && port <= UINT16_MAX, "assigned port");
    struct sockaddr_in address = {.sin_family = AF_INET, .sin_port = htons((uint16_t)port)};
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    pair.peer = socket(AF_INET, SOCK_STREAM, 0);
    require(pair.peer >= 0 && connect(pair.peer, (struct sockaddr *)&address,
                                     sizeof address) == 0, "connect");
    const void *borrow = listener;
    require(vn2_call_accept_cancellable(&borrow, 2000, &pair.connection, &failure)
                == VN2_ACCEPT_CANCELLABLE_ACCEPTED, "accept");
    require(vn2_call_release(listener) == VN2_RELEASE_RELEASED, "release listener");
    return pair;
}

static inline void send_bytes(int fd, const char *bytes, size_t length) {
    while (length) {
        ssize_t n = write(fd, bytes, length);
        if (n < 0 && errno == EINTR) continue;
        require(n > 0, "write request");
        bytes += n;
        length -= (size_t)n;
    }
}

static inline int32_t receive_request(struct socket_pair pair, struct request_fields *fields) {
    const void *borrow = pair.connection;
    return vn2_call_receive_cancellable(&borrow, &fields->method, &fields->target,
        &fields->headers, &fields->body, &fields->malformed, &fields->failed);
}

static inline void drop_request(struct request_fields fields) {
    drop_text(fields.method);
    drop_text(fields.target);
    drop_text(fields.body);
    vn2_map_string_string_drop(&fields.headers);
}

#endif
