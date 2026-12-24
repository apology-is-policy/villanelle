#include "expect.h"
#include "module.h"

#include <netinet/in.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

/* Use real loopback sockets. Advance time only when the wait would
 * block, after reading the complete reply on the client. */
static int stage, client, last_client, admissions;
static int started, withdrawn, finished;
static uint16_t port;
static int64_t seconds;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0);
    return 0;
}

static int fixed_time(struct timeval *now, void *zone) {
    CHECK(!zone);
    now->tv_sec = seconds;
    now->tv_usec = 0;
    return 0;
}

#define gettimeofday fixed_time
#include "clock.c"
#undef gettimeofday

#define vn2_start_queue_until start_timer
#define vn2_withdraw_queue_until withdraw_timer
#define vn2_complete_queue_until complete_timer
#include "alarm.c"
#undef vn2_start_queue_until
#undef vn2_withdraw_queue_until
#undef vn2_complete_queue_until

void vn2_start_queue_until(struct vn2_wait_queue_until *r) {
    const int64_t due[] = {13, 10, 13};
    CHECK(started < 3 && r->in_deadline == due[started] * INT64_C(1000000000));
    CHECK(started == withdrawn + finished);
    start_timer(r);
    CHECK(r->host_state);
    started++;
}

void vn2_withdraw_queue_until(struct vn2_wait_queue_until *r) {
    CHECK(started == 1 && withdrawn == 0 && seconds == 9);
    withdraw_timer(r);
    CHECK(!r->host_state);
    withdrawn++;
}

int32_t vn2_complete_queue_until(struct vn2_wait_queue_until *r) {
    CHECK(started == 2 + finished && withdrawn == 1);
    int32_t result = complete_timer(r);
    CHECK(result == VN2_QUEUE_UNTIL_ELAPSED && !r->host_state);
    CHECK(*r->out_0_elapsed_0 == seconds * INT64_C(1000000000));
    finished++;
    return result;
}

static int connect_peer(void) {
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_port = htons(port);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(fd >= 0 && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    return fd;
}

#define SEND(fd, bytes) CHECK(write(fd, bytes, sizeof(bytes) - 1) == (ssize_t)sizeof(bytes) - 1)

static void reply(const char *text) {
    char got[20];
    size_t n = strlen(text);
    struct pollfd read_reply = {client, POLLIN, 0};
    CHECK(poll(&read_reply, 1, 1000) == 1 && n <= sizeof got);
    CHECK(recv(client, got, n, MSG_WAITALL) == (ssize_t)n);
    CHECK(memcmp(text, got, n) == 0);
}

static int drive(int timeout) {
    CHECK(queue_collect(0) == 0);
    if (queue_ready(NULL))
        return 0;
    if (stage == 0 && timeout == 4000) {
        reply("INSERTED 1\r\n");
        SEND(client, "put 1 1 2 1\r\nb\r\n");
        stage++;
    } else if (stage == 1 && timeout == 1000) {
        reply("INSERTED 2\r\n");
        seconds = 10;
        stage++;
        return 0;
    } else if (stage == 2 && timeout == 3000) {
        CHECK(finished == 1);
        seconds = 13;
        stage++;
        return 0;
    } else if (stage == 3 && timeout == -1) {
        CHECK(finished == 2);
        SEND(client, "quit\r\n");
        if (admissions == 2) {
            last_client = connect_peer();
            SEND(last_client, "quit\r\n");
        }
        stage++;
    }
    for (int tries = 0; !queue_ready(NULL); tries++)
        CHECK(tries < 10 && queue_collect(1000) == 0);
    return 0;
}

#define queue_collect drive
#include "wait.c"
#undef queue_collect

static void expect_end(int fd) {
    char c;
    CHECK(read(fd, &c, 1) == 0);
    CHECK(close(fd) == 0);
}

static void exercise(const void *socket, int limit) {
    admissions = limit;
    seconds = 9;
    started = withdrawn = finished = stage = 0;
    last_client = -1;
    client = connect_peer();
    SEND(client, "put 1 4 2 1\r\na\r\n");
    uint8_t reason = 99;
    uint64_t accepted = 0, errors = 99;
    int64_t pause = 99;
    __typeof__(((vn2_vec *)0)->len) ready = 0, delayed = 99;
    CHECK(vn2_call_probe(&socket, 0, limit, &reason, &accepted, &errors, &ready, &delayed,
                         &pause) == VN2_PROBE_RESULT);
    CHECK(reason == 0 && accepted == (uint64_t)limit && errors == 0);
    CHECK(ready == 2 && delayed == 0 && pause == 0);
    CHECK(started == 3 && withdrawn == 1 && finished == 2 && stage == 4);
    expect_end(client);
    if (limit == 2)
        expect_end(last_client);
}

int main(void) {
    alarm(12);
    void *owner;
    CHECK(vn2_ext_queue_listen(0, &owner, &port) == VN2_QUEUE_LISTEN_LISTENING);
    exercise(owner, 1);
    exercise(owner, 2);
    CHECK(vn2_ext_queue_unlisten(owner) == VN2_QUEUE_UNLISTEN_CLOSED);
    puts("two listener runs, six timers, two withdrawals, four expiries");
    return 0;
}
