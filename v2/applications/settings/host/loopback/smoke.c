/* Exercise the normal generated public callers on a real local socket. */
#include "loopback.h"
#include <arpa/inet.h>
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

/* Only the synchronous public entries are invoked by this consumer. */
uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { assert(count); return 0; }

static void release_text(vn2_string *s) {
    assert(s->cap && s->data);
    free((void *)s->data);
    *s = (vn2_string){0};
}

int main(void) {
    void *listener = NULL, *conflict = NULL;
    vn2_string authority = {0}, failed = {0}, untouched = {0};
    assert(vn2_call_listen(65536, &listener, &authority, &failed) == VN2_LISTEN_FAILED);
    assert(!listener && !authority.data && failed.len == strlen("invalid port"));
    assert(memcmp(failed.data, "invalid port", failed.len) == 0);
    release_text(&failed);

    for (unsigned attempt = 0; attempt < 8; ++attempt) {
        assert(vn2_call_listen(0, &listener, &authority, &failed) == VN2_LISTEN_LISTENING);
        assert(listener && !failed.data);
        const char prefix[] = "127.0.0.1:";
        assert(authority.len > sizeof(prefix) - 1 && authority.len <= sizeof(prefix) + 4);
        assert(memcmp(authority.data, prefix, sizeof(prefix) - 1) == 0);
        unsigned port = 0;
        for (size_t i = sizeof(prefix) - 1; i < authority.len; ++i) {
            assert(authority.data[i] >= '0' && authority.data[i] <= '9');
            port = 10 * port + (unsigned)(authority.data[i] - '0');
        }
        assert(port && port <= 65535);
        assert(vn2_call_listen(port, &conflict, &untouched, &failed) == VN2_LISTEN_FAILED);
        assert(!conflict && !untouched.data && failed.len);
        release_text(&failed);

        int client = socket(AF_INET, SOCK_STREAM, 0);
        assert(client >= 0);
        struct sockaddr_in address = {.sin_family = AF_INET, .sin_port = htons((uint16_t)port)};
        assert(inet_pton(AF_INET, "127.0.0.1", &address.sin_addr) == 1);
        assert(connect(client, (struct sockaddr *)&address, sizeof address) == 0);
        assert(close(client) == 0);

        assert(vn2_call_release(listener) == VN2_RELEASE_RELEASED);
        listener = NULL;
        assert(vn2_call_listen(port, &listener, &untouched, &failed) == VN2_LISTEN_LISTENING);
        assert(listener && !failed.data && untouched.len == authority.len);
        assert(memcmp(untouched.data, authority.data, authority.len) == 0);
        assert(vn2_call_release(listener) == VN2_RELEASE_RELEASED);
        release_text(&untouched);
        release_text(&authority);
    }
    puts("8 loopback listeners: ephemeral port, genuine TCP connect, duplicate bind refused, port reused after release");
    return 0;
}
