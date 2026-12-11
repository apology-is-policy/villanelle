/* One request through the generated settings application. The client owns the test file. */
#include "settings.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { assert(count); return 0; }

void vn2_builtin_emit(const vn2_string *message) {
    if (message->len) fwrite(message->data, 1, message->len, stderr);
    fputc('\n', stderr);
}

static void drop_text(vn2_string text) {
    if (text.cap) free((void *)text.data);
}

static int diagnostic(const char *operation, vn2_string message) {
    fprintf(stderr, "%s: ", operation);
    if (message.len) fwrite(message.data, 1, message.len, stderr);
    fputc('\n', stderr);
    drop_text(message);
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    alarm(15);
    vn2_string path = {argv[1], strlen(argv[1]), 0}, authority = {0}, failure = {0};
    void *listener, *connection;
    if (vn2_call_open_listener(0, 1, 5000, &listener, &authority, &failure)
        != VN2_OPEN_LISTENER_LISTENING) return diagnostic("listen", failure);
    fwrite(authority.data, 1, authority.len, stdout);
    puts("");
    fflush(stdout);

    const void *borrowed_listener = listener;
    int32_t accepted = vn2_call_loopback_http__accept_cancellable(
        &borrowed_listener, 5000, &connection, &failure);
    assert(vn2_call_loopback_http__release(listener) == VN2_LOOPBACK_HTTP__RELEASE_RELEASED);
    if (accepted != VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED) {
        drop_text(authority);
        return diagnostic("accept", failure);
    }

    const void *borrowed_connection = connection;
    vn2_string fault = {0}, cleanup = {0};
    int32_t exchanged = vn2_call_exchange(&path, &authority, &borrowed_connection, &failure, &fault);
    drop_text(authority);
    int status = 0;
    if (exchanged == VN2_EXCHANGE_FAILED) status = diagnostic("exchange", failure);
    else if (exchanged == VN2_FAULT) status = diagnostic("fault", fault);
    else assert(exchanged == VN2_EXCHANGE_SENT || exchanged == VN2_EXCHANGE_DISCONNECTED);
    if (vn2_call_loopback_http__finish(connection, &cleanup) != VN2_LOOPBACK_HTTP__FINISH_CLOSED)
        status = diagnostic("finish", cleanup);
    return status;
}
