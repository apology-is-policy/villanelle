/* Exercise the paper's fetch entry against the real settings service. */
#include "client.h"
#include <assert.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int synchronize_first_sleep;
extern void observed_start_sleep(struct vn2_wait_sleep *);
extern int32_t observed_complete_connect(struct vn2_wait_connect *);
extern int32_t observed_complete_close(struct vn2_wait_close *);

void vn2_start_sleep(struct vn2_wait_sleep *r) {
    observed_start_sleep(r);
    printf("sleep %" PRIu32 "\n", r->in_ms);
    fflush(stdout);
    if (synchronize_first_sleep) {
        synchronize_first_sleep = 0;
        assert(getchar() == '\n');
    }
}

int32_t vn2_complete_connect(struct vn2_wait_connect *r) {
    int32_t result = observed_complete_connect(r);
    if (result == VN2_CONNECT_CONNECTED) puts("connected");
    return result;
}

int32_t vn2_complete_close(struct vn2_wait_close *r) {
    int32_t result = observed_complete_close(r);
    assert(result == VN2_CLOSE_CLOSED);
    puts("closed");
    return result;
}

uint64_t vn2_pick_turn(uint64_t count) { assert(count); return 0; }
uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
void vn2_builtin_emit(const vn2_string *message) { (void)message; abort(); }

int main(int argc, char **argv) {
    assert(argc == 4);
    unsigned long port = strtoul(argv[1], NULL, 10);
    assert(port > 0 && port <= UINT16_MAX);
    const char *path = argv[2];
    assert(!strcmp(path, "/settings") || !strcmp(path, "/unknown"));
    const char host[] = "127.0.0.1";
    char wire[160];
    int n = snprintf(wire, sizeof wire,
        "GET %s HTTP/1.1\r\nHost: %s:%lu\r\nConnection: close\r\n\r\n", path, host, port);
    assert(n > 0 && (size_t)n < sizeof wire);
    vn2_string address = {host, sizeof host - 1, 0}, request = {wire, (size_t)n, 0};
    vn2_struct_policy policy = {2, 20, 20, 3000};
    synchronize_first_sleep = !strcmp(argv[3], "synchronize");
    assert(synchronize_first_sleep || !strcmp(argv[3], "ordinary"));
    uint32_t status = 0, rejected_status = 0, tried = 0;
    vn2_string fetched = {0}, rejected = {0}, last = {0};
    int32_t outcome = vn2_call_fetch(&address, (uint16_t)port, &request, &policy,
        &status, &fetched, &rejected_status, &rejected, &tried, &last);
    vn2_string text;
    if (outcome == VN2_FETCH_FETCHED) {
        printf("fetched %" PRIu32 "\n", status);
        text = fetched;
    } else if (outcome == VN2_FETCH_REJECTED) {
        printf("rejected %" PRIu32 "\n", rejected_status);
        text = rejected;
    } else {
        assert(outcome == VN2_FETCH_EXHAUSTED);
        printf("exhausted %" PRIu32 "\n", tried);
        text = last;
    }
    if (text.len) assert(fwrite(text.data, 1, text.len, stdout) == text.len);
    if (text.cap) free((void *)text.data);
    return 0;
}
