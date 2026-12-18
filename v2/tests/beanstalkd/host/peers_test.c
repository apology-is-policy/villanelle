#include "expect.h"
#include "listener.h"
#include "module.h"

#include <netinet/in.h>
#include <pthread.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return 0;
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0);
    return 0;
}

static int connect_peer(uint16_t port) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    CHECK(fd >= 0 && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    return fd;
}

static void expect(int peer, const char *reply, size_t n) {
    char got[96];
    CHECK(n <= sizeof got);
    CHECK(recv(peer, got, n, MSG_WAITALL) == (ssize_t)n);
    CHECK(!memcmp(got, reply, n));
    CHECK(read(peer, got, 1) == 0);
    CHECK(close(peer) == 0);
}

struct peers {
    int producer, consumer;
    uint16_t port;
};

/* The queue task must answer and close the producer before this peer
 * finishes its first command, or even connects in the final case. */
static void *drive(void *arg) {
    const struct peers *p = arg;
    static const char put[] = "put 8 0 2 3\r\nx\x00\xff\r\nquit\r\n";
    CHECK(write(p->producer, put, sizeof put - 1) == (ssize_t)sizeof put - 1);
    expect(p->producer, "INSERTED 1\r\n", 12);
    int fd = p->consumer;
    size_t sent = 1;
    if (fd < 0) {
        fd = connect_peer(p->port);
        sent = 0;
    }
    static const char commands[] = "peek-ready\r\ndelete 1\r\nquit\r\n";
    size_t n = sizeof commands - 1 - sent;
    CHECK(write(fd, commands + sent, n) == (ssize_t)n);
    static const char reply[] = "FOUND 1 3\r\nx\x00\xff\r\nDELETED\r\n";
    expect(fd, reply, sizeof reply - 1);
    return NULL;
}

static void pair(const void *socket, uint16_t port, int producer, int late) {
    int a = connect_peer(port);
    int b = late ? -1 : connect_peer(port);
    struct peers p = {producer == 1 ? a : b, producer == 1 ? b : a, port};
    if (!late)
        CHECK(write(p.consumer, "p", 1) == 1);
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, drive, &p) == 0);

    uint8_t admission = 99;
    vn2_vec order = {0}, results = {0};
    __typeof__(order.len) jobs = 99;
    int32_t tag = vn2_call_pair(&socket, &admission, &order, &results, &jobs);
    CHECK(pthread_join(thread, NULL) == 0);
    CHECK(tag == VN2_PAIR_ENDED && admission == 0 && jobs == 0);
    CHECK(order.len == 2 && results.len == 2);
    const unsigned char *numbers = order.data, *reason = results.data;
    CHECK(numbers[0] == producer && numbers[1] == 3 - producer);
    CHECK(!reason[0] && !reason[1]);
    free(vn2_vec_storage(&order, 1));
    free(vn2_vec_storage(&results, 1));
}

int main(void) {
    alarm(20);
    void *listener;
    uint16_t port;
    CHECK(vn2_ext_queue_listen(0, &listener, &port) == VN2_QUEUE_LISTEN_LISTENING);
    pair(listener, port, 1, 0);
    pair(listener, port, 2, 0);
    pair(listener, port, 1, 1);
    CHECK(vn2_ext_queue_unlisten(listener) == VN2_QUEUE_UNLISTEN_CLOSED);
    puts("three two-client exchanges over loopback");
    return 0;
}
