/* A real listener, two clients and one log. Send the put once the service
 * reads the reservation. Delete only after the producer has left and the
 * worker has its reply. No sleeps order the commands. */
#include "expect.h"
#include "module.h"
#include "queue_clock.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static char scratch[] = "/tmp/vn2-queue-service-XXXXXXXX";
static unsigned stop, attempts, last, accepted, closed, writers, requested;
static uint16_t port;
static int clients[2], peers[2], ready, sent;
static size_t replies[2];
static int64_t instant;

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0);
    return last ? count - 1 : 0;
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

int32_t vn2_ext_queue_now(int64_t *out) {
    *out = instant;
    return VN2_QUEUE_NOW_AT;
}

static void cleanup(void) {
    char path[128];
    for (unsigned i = 8; i <= 11; ++i) {
        snprintf(path, sizeof path, "%s/binlog.%u", scratch, i);
        unlink(path);
    }
    snprintf(path, sizeof path, "%s/lock", scratch);
    unlink(path);
    rmdir(scratch);
}

static ssize_t guard(int fd, const void *buf, size_t count, off_t at) {
    CHECK(count == 1);
    if (++attempts == stop) {
        errno = EIO;
        return -1;
    }
    return pwrite(fd, buf, count, at);
}

#define pwrite guard
#include "append.c"
#undef pwrite

static int finish_log(int fd) {
    CHECK(closed == 2 && writers++ == 0);
    CHECK(close(fd) == 0);
    if (stop == 3) {
        errno = EIO;
        return -1;
    }
    return 0;
}

#define prepare prepare_log
#define close finish_log
#include "writer.c"
#undef close
#undef prepare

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

static void delete_once(void) {
    if (ready && replies[0] == 19 && !sent) {
        sent = 1;
        SEND(clients[0], "delete 1\r\n");
    }
}

static int admit(int fd, struct sockaddr *addr, socklen_t *len) {
    int peer = accept(fd, addr, len);
    if (peer >= 0) {
        CHECK(accepted < 2);
        peers[accepted++] = peer;
    }
    return peer;
}

static int retire(int fd) {
    CHECK(closed++ < accepted);
    CHECK(close(fd) == 0);
    if (fd == peers[1]) {
        ready = 1;
        delete_once();
    }
    return 0;
}

static ssize_t receive(int fd, void *data, size_t room, int flags) {
    ssize_t n = recv(fd, data, room, flags);
    if (n > 0 && fd == peers[0] && requested < 9) {
        requested += (unsigned)n;
        if (requested == 9) {
            clients[1] = connect_peer(port);
            SEND(clients[1], "put 15 0 30 3\r\n\0\xff\x07\r\n");
        }
    }
    return n;
}

static ssize_t reply(int fd, const struct msghdr *msg, int flags) {
    CHECK(accepted == 2 && attempts > 0 && attempts != stop);
    unsigned i = fd == peers[1];
    CHECK(fd == peers[i]);
    ssize_t n = sendmsg(fd, msg, flags);
    if (n > 0) {
        replies[i] += (size_t)n;
        if (!i) delete_once();
        if (replies[i] == (i ? 12 : 28))
            SEND(clients[i], "quit\r\n");
    }
    return n;
}

#define accept admit
#include "incoming.c"
#undef accept
#define close retire
#include "connection.c"
#undef close
#define recv receive
#include "read.c"
#undef recv
#define sendmsg reply
#include "write.c"
#undef sendmsg

static void verify(unsigned records) {
    uint8_t expected[184] = {7};
    uint8_t *full = expected + 4;
    full[0] = 7;
    memcpy(full + 4, "default", 7);
    int64_t fields[] = {1, 15, 0, INT64_C(30000000000), 5, instant, 0};
    memcpy(full + 11, fields, sizeof fields);
    full[87] = 1;
    memcpy(full + 91, "\0\xff\x07\r\n", 5);
    uint8_t *deletion = full + 96;
    memcpy(deletion + 4, fields, sizeof fields);
    deletion[60] = 1;
    uint8_t got[185];
    size_t size = records == 2 ? 184 : records ? 100 : 4;
    int fd = openat(queue_directory_fd(), "binlog.8", O_RDONLY);
    CHECK(fd >= 0 && read(fd, got, sizeof got) == (ssize_t)size);
    CHECK(!memcmp(got, expected, size) && close(fd) == 0);
    CHECK(unlinkat(queue_directory_fd(), "binlog.8", 0) == 0);
    CHECK(faccessat(queue_directory_fd(), "binlog.9", F_OK, 0) < 0 && errno == ENOENT);
}

static void exercise(const void *owner, uint32_t limit) {
    attempts = accepted = closed = writers = requested = ready = sent = 0;
    peers[0] = peers[1] = clients[1] = -1;
    replies[0] = replies[1] = 0;
    clients[0] = connect_peer(port);
    SEND(clients[0], "reserve\r\n");
    instant = queue_wall_time();
    CHECK(instant > 0);
    uint8_t why = 99, halted = 99;
    uint64_t count = 99, errors = 99, writes = 99;
    __typeof__(((vn2_vec *)0)->len) live = 99;
    uint32_t current = 99;
    CHECK(vn2_call_probe(&owner, 2, 1, limit, &why, &count, &errors, &halted,
                         &live, &writes, &current) == VN2_PROBE_RESULT);
    CHECK(why == (stop ? 2 : 0) && count == 2 && errors == !!stop);
    CHECK(accepted == 2 && closed == 2 && writers == 1 && requested == 9);
    CHECK(live == (stop == 1) && halted == (stop == 1 || stop == 2));
    CHECK(attempts == (stop == 1 ? 1 : 2) && current == 8);
    CHECK(writes == (stop == 1 ? 0 : stop == 2 ? 1 : 2));
    if (stop == 1) {
        REPLY(clients[0], "");
        REPLY(clients[1], "");
    } else {
        REPLY(clients[1], "INSERTED 1\r\n");
        if (stop == 2)
            REPLY(clients[0], "RESERVED 1 3\r\n\0\xff\x07\r\n");
        else
            REPLY(clients[0], "RESERVED 1 3\r\n\0\xff\x07\r\nDELETED\r\n");
    }
    verify((unsigned)writes);
}

int main(void) {
    alarm(12);
    CHECK(mkdtemp(scratch) && atexit(cleanup) == 0);
    CHECK(queue_directory_open(scratch) == 0);
    void *owner;
    CHECK(vn2_ext_queue_listen(0, &owner, &port) == VN2_QUEUE_LISTEN_LISTENING);
    for (last = 0; last < 2; ++last)
        for (stop = 0; stop < 4; ++stop) {
            exercise(owner, 184);
            exercise(owner, 4096);
        }
    CHECK(vn2_ext_queue_unlisten(owner) == VN2_QUEUE_UNLISTEN_CLOSED);
    CHECK(queue_directory_close() == 0);
    puts("16 runs with two clients and a shared journal, 32 sockets closed");
    return 0;
}
