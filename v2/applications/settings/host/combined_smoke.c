#include "settings.h"
#include <arpa/inet.h>
#include <stdbool.h>
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { assert(count); return 0; }

typedef struct { const char *data; size_t len; } bytes;
extern void settings_begin_report(void);
extern bool settings_end_report(bytes, bool, bytes, vn2_string *);

struct configured {
    void *listener;
    vn2_string authority, invalid, failed;
    vn2_map values;
};

static int32_t open_configured(const char *path, uint32_t port, struct configured *out) {
    vn2_string name = {path, strlen(path), 0};
    return vn2_call_open_configured(&name, port, &out->listener, &out->authority,
        &out->values, &out->invalid, &out->failed);
}

static void write_file(const char *path, const char *text) {
    FILE *f = fopen(path, "wb");
    assert(f && fwrite(text, 1, strlen(text), f) == strlen(text));
    assert(fclose(f) == 0);
}

static void drop_text(vn2_string text) {
    if (text.cap) free((void *)text.data);
}

int main(int argc, char **argv) {
    alarm(10);
    bool reporting = argc == 2 && !strcmp(argv[1], "--json");
    assert(argc == 1 || reporting);
    if (reporting) settings_begin_report();
    struct configured opened = {0}, refused = {0};
    assert(open_configured("absent.json", 0, &refused) == VN2_OPEN_CONFIGURED_MISSING);
    write_file("combined.json", "{");
    assert(open_configured("combined.json", 0, &refused) == VN2_OPEN_CONFIGURED_INVALID);
    assert(refused.invalid.len > 0);
    drop_text(refused.invalid);
    write_file("combined.json", "{\"theme\":\"snow\"}");
    assert(open_configured("combined.json", 0, &opened) == VN2_OPEN_CONFIGURED_OPENED);
    assert(opened.values.len == 1);
    const vn2_map_string_string_entry *e = vn2_map_string_string_entry_at(&opened.values, 0);
    assert(e->key.len == 5 && !memcmp(e->key.data, "theme", 5));
    assert(e->value.len == 4 && !memcmp(e->value.data, "snow", 4));
    vn2_map_string_string_drop(&opened.values);

    char name[32] = {0};
    const char prefix[] = "127.0.0.1:";
    assert(opened.authority.len < sizeof name && opened.authority.len > sizeof prefix - 1);
    memcpy(name, opened.authority.data, opened.authority.len);
    drop_text(opened.authority);
    assert(!strncmp(name, prefix, sizeof prefix - 1));
    char *end;
    unsigned long port = strtoul(name + sizeof prefix - 1, &end, 10);
    assert(!*end && port && port <= UINT16_MAX);
    assert(open_configured("combined.json", (uint32_t)port, &refused) == VN2_OPEN_CONFIGURED_FAILED);
    assert(refused.failed.len > 0);
    drop_text(refused.failed);

    const void *borrow = opened.listener;
    void *connection;
    vn2_string failed;
    assert(vn2_call_loopback_http__accept_cancellable(&borrow, 0, &connection, &failed)
           == VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_FAILED);
    drop_text(failed);
    assert(vn2_call_loopback_http__accept_cancellable(&borrow, 1, &connection, &failed)
           == VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_IDLE);

    int peer = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in address = {.sin_family = AF_INET, .sin_port = htons((uint16_t)port)};
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    assert(peer >= 0 && connect(peer, (struct sockaddr *)&address, sizeof address) == 0);
    assert(shutdown(peer, SHUT_WR) == 0);
    assert(vn2_call_loopback_http__accept_cancellable(&borrow, 2000, &connection, &failed)
           == VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED);
    assert(vn2_call_loopback_http__release(opened.listener) == VN2_LOOPBACK_HTTP__RELEASE_RELEASED);
    assert(vn2_call_loopback_http__close(connection, &failed) == VN2_LOOPBACK_HTTP__CLOSE_CLOSED);
    char byte;
    assert(read(peer, &byte, 1) == 0 && close(peer) == 0);
    void *next_listener;
    vn2_string next_authority;
    assert(vn2_call_loopback_http__listen(0, &next_listener, &next_authority, &failed)
           == VN2_LOOPBACK_HTTP__LISTEN_LISTENING);
    drop_text(next_authority);
    assert(vn2_call_loopback_http__release(next_listener) == VN2_LOOPBACK_HTTP__RELEASE_RELEASED);
    if (reporting) {
        vn2_string report;
        assert(settings_end_report((bytes){"completed", 9}, false, (bytes){0}, &report));
        assert(fwrite(report.data, 1, report.len, stdout) == report.len);
        putchar('\n');
        drop_text(report);
    } else {
        puts("combined settings host: missing and invalid config, decoded map, occupied port, client EOF");
    }
    return 0;
}
