#include "expect.h"
#include "module.h"
#include "queue_clock.h"

#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>

typedef __typeof__(((vn2_vec *)0)->len) word_size;
static uint64_t cancellation;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    return cancellation && turn == cancellation;
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count == 1);
    return 0;
}

static int peer(uint16_t port) {
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(fd >= 0 && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    return fd;
}

static void eof(int fd) {
    char c;
    CHECK(read(fd, &c, 1) == 0);
    CHECK(close(fd) == 0);
}

static void admit(const void *socket, int64_t start, word_size ready) {
    word_size n = 7, d = 7;
    uint8_t reason = 9;
    CHECK(vn2_call_idle(&socket, start, 0, &reason, &n, &d) == VN2_IDLE_OBSERVED);
    CHECK(!reason && n == ready && d == 2 - ready);
}

int main(void) {
    alarm(15);
    uint16_t port;
    void *owner;
    CHECK(vn2_ext_queue_listen(0, &owner, &port) == VN2_QUEUE_LISTEN_LISTENING);
    const void *socket = owner;
    int64_t now = queue_wall_time();
    CHECK(now > 0 && now < INT64_MAX - INT64_C(86405000000000));
    int64_t soon = now + 20000000, later = now + INT64_C(86400000000000);
    int64_t sample = -1;
    void *link = NULL;
    CHECK(vn2_call_alarm__accept_before(&socket, soon, &link, &sample)
          == VN2_ALARM__ACCEPT_BEFORE_ELAPSED);
    CHECK(sample >= soon && !link);

    /* A timer that is already due takes precedence over a queued peer.
     * Withdrawing the accept leaves that connection in the backlog. */
    int fd = peer(port);
    int64_t observed = -1;
    CHECK(vn2_call_alarm__accept_before(&socket, 0, &link, &observed)
          == VN2_ALARM__ACCEPT_BEFORE_ELAPSED);
    CHECK(observed > 0 && !link);
    CHECK(vn2_call_alarm__accept_before(&socket, later, &link, &observed)
          == VN2_ALARM__ACCEPT_BEFORE_ACCEPTED);
    CHECK(link && vn2_ext_queue_close(link) == VN2_QUEUE_CLOSE_CLOSED);
    link = NULL;
    eof(fd);

    fd = peer(port);
    cancellation = 1;
    CHECK(vn2_call_alarm__accept_before(&socket, later, &link, &observed)
          == VN2_ALARM__ACCEPT_BEFORE_CANCELLED);
    CHECK(!link);
    cancellation = 0;
    admit(socket, later, 0);
    eof(fd);
    fd = peer(port);
    admit(socket, 0, 2);
    eof(fd);
    CHECK(vn2_ext_queue_unlisten(owner) == VN2_QUEUE_UNLISTEN_CLOSED);
    puts("a timed poll, two withdrawals and three accepted peers");
    return 0;
}
