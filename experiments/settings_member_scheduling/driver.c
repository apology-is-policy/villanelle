#include "settings.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { assert(count); return 0; }

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    uint8_t style;
    if (!strcmp(argv[1], "nested")) style = 0;
    else if (!strcmp(argv[1], "await")) style = 1;
    else if (!strcmp(argv[1], "split")) style = 2;
    else if (!strcmp(argv[1], "async-boundary")) style = 3;
    else return 2;
    alarm(12);
    vn2_string path = {argv[2], strlen(argv[2]), 0}, authority = {0}, error = {0};
    void *listener = NULL;
    assert(vn2_call_loopback_http__listen(0, &listener, &authority, &error) ==
           VN2_LOOPBACK_HTTP__LISTEN_LISTENING);
    fwrite(authority.data, 1, authority.len, stdout);
    puts("");
    fflush(stdout);
    const void *borrowed = listener;
    assert(vn2_call_serve_two(&borrowed, &path, &authority, style) ==
           VN2_SERVE_TWO_DONE);
    assert(vn2_call_loopback_http__release(listener) == VN2_LOOPBACK_HTTP__RELEASE_RELEASED);
    if (authority.cap) free((void *)authority.data);
    puts("drained and released");
}
