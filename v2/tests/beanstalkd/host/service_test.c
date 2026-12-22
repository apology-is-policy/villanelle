#include "expect.h"
#include "module.h"

#include <errno.h>
#include <netinet/in.h>
#include <pthread.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static int accepted, closed, fail_at, fail_close;
static uint64_t cancellation;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    return cancellation && turn == cancellation;
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0);
    return 0;
}

static int admit(int fd, struct sockaddr *addr, socklen_t *len) {
    if (fail_at && accepted + 1 == fail_at) {
        /* An error of the listener itself. A full table only rests it. */
        errno = EBADF;
        return -1;
    }
    int peer = accept(fd, addr, len);
    if (peer >= 0)
        accepted++;
    return peer;
}

static int retire_peer(int fd) {
    CHECK(closed < accepted);
    CHECK(close(fd) == 0);
    closed++;
    /* Report the error after releasing the descriptor. Retrying
     * could close a different peer that reused its number. */
    if (fail_close && closed == fail_close) {
        errno = EIO;
        return -1;
    }
    return 0;
}

#define accept admit
#include "incoming.c"
#undef accept
#define close retire_peer
#include "connection.c"
#undef close

static int connect_peer(uint16_t port) {
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_port = htons(port);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(fd >= 0 && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    return fd;
}

static void expect(int peer, const char *reply, size_t n) {
    char got[80];
    CHECK(n <= sizeof got);
    if (n) {
        CHECK(recv(peer, got, n, MSG_WAITALL) == (ssize_t)n);
        CHECK(!memcmp(got, reply, n));
    }
    CHECK(read(peer, got, 1) == 0);
    CHECK(close(peer) == 0);
}

#define SEND(fd, bytes) CHECK(write(fd, bytes, sizeof(bytes) - 1) == (ssize_t)sizeof(bytes) - 1)
#define REPLY(fd, bytes) expect(fd, bytes, sizeof(bytes) - 1)

struct peers {
    uint16_t port;
    int first;
};

/* The first client waits while two later ones finish, then leaves
 * the fourth a job to find. No sleeps order these commands. */
static void *drive(void *arg) {
    const struct peers *peers = arg;
    int producer = connect_peer(peers->port);
    SEND(producer, "put 8 0 2 3\r\nx\x00\xff\r\nquit\r\n");
    REPLY(producer, "INSERTED 1\r\n");
    int other = connect_peer(peers->port);
    SEND(other, "use other\r\nlist-tube-used\r\nquit\r\n");
    REPLY(other, "USING other\r\nUSING other\r\n");
    SEND(peers->first, "eek-ready\r\ndelete 1\r\nput 8 0 1 1\r\ny\r\nquit\r\n");
    REPLY(peers->first, "FOUND 1 3\r\nx\x00\xff\r\nDELETED\r\nINSERTED 2\r\n");
    int last = connect_peer(peers->port);
    SEND(last, "peek 1\r\npeek 2\r\nquit\r\n");
    REPLY(last, "NOT_FOUND\r\nFOUND 2 1\r\ny\r\n");
    return NULL;
}

static void serve(const void *socket, int limit, uint8_t reason, int count,
                  uint64_t errors, size_t jobs) {
    accepted = closed = 0;
    uint8_t end = 99;
    uint64_t n = 99, failures = 99;
    __typeof__(((vn2_vec *)0)->len) left = 99;
    CHECK(vn2_call_start(&socket, limit < 0 ? 0 : limit, limit < 0,
                         &end, &n, &failures, &left) == VN2_START_RESULT);
    CHECK(end == reason && n == (uint64_t)count && failures == errors && left == jobs);
    CHECK(accepted == count && closed == count);
}

int main(void) {
    alarm(20);
    uint16_t port;
    void *owner;
    CHECK(vn2_ext_queue_listen(0, &owner, &port) == VN2_QUEUE_LISTEN_LISTENING);
    struct peers peers = {port, connect_peer(port)};
    SEND(peers.first, "p");
    serve(owner, 0, 0, 0, 0, 0);
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, drive, &peers) == 0);
    fail_close = 2;
    serve(owner, 4, 0, 4, 1, 1);
    fail_close = 0;
    CHECK(pthread_join(thread, NULL) == 0);

    int one = connect_peer(port), two = connect_peer(port);
    cancellation = 12;
    serve(owner, -1, 1, 2, 0, 0);
    cancellation = 0;
    REPLY(one, "");
    REPLY(two, "");

    one = connect_peer(port);
    two = connect_peer(port);
    int three = connect_peer(port);
    fail_at = 3;
    serve(owner, -1, 2, 2, 0, 0);
    fail_at = 0;
    REPLY(one, "");
    REPLY(two, "");
    SEND(three, "quit\r\n");
    serve(owner, 1, 0, 1, 0, 0);
    REPLY(three, "");
    CHECK(vn2_ext_queue_unlisten(owner) == VN2_QUEUE_UNLISTEN_CLOSED);
    puts("five service runs, nine connections closed once");
    return 0;
}
