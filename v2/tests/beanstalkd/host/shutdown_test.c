#include "../../settings/host/loopback/signals.h"
#include "alarm.h"
#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <netinet/in.h>
#include <poll.h>
#include <signal.h>
#include <sys/socket.h>
#include <unistd.h>

static int interrupt, calls;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return loopback_signals_cancelled();
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count > 0);
    return 0;
}

/* Model interruption before the system call transferred anything.
 * A second attempt would run the real call. */
static int interrupted(void) {
    calls++;
    if (!interrupt)
        return 0;
    CHECK(raise(interrupt) == 0);
    interrupt = 0;
    errno = EINTR;
    return 1;
}

#define recv(...) (interrupted() ? -1 : recv(__VA_ARGS__))
#define sendmsg(...) (interrupted() ? -1 : sendmsg(__VA_ARGS__))
#define accept(...) (interrupted() ? -1 : accept(__VA_ARGS__))
#include "read.c"
#include "write.c"
#include "incoming.c"
#undef accept
#undef sendmsg
#undef recv

static void begin(int sig, int during) {
    calls = 0;
    CHECK(loopback_signals_install() == 0 && !loopback_signals_cancelled());
    if (during)
        interrupt = sig;
    else
        CHECK(raise(sig) == 0);
}

static void end(int during) {
    CHECK(!interrupt && calls == during && loopback_signals_cancelled());
    CHECK(loopback_signals_restore() == 0 && !loopback_signals_cancelled());
}

static void streams(int sig, int during) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *connection = queue_adopt(pair[0]);
    CHECK(connection && write(pair[1], "r", 1) == 1);
    const void *borrow = connection;
    vn2_vec input = {0};
    struct vn2_wait_queue_read read_req = {NULL, &borrow, 1, &input};
    vn2_start_queue_read(&read_req);
    CHECK(read_req.host_state);
    begin(sig, during);
    CHECK(vn2_complete_queue_read(&read_req) == VN2_QUEUE_READ_CANCELLED);
    CHECK(!read_req.host_state && !input.data && !input.len);
    end(during);
    vn2_start_queue_read(&read_req);
    CHECK(vn2_complete_queue_read(&read_req) == VN2_QUEUE_READ_RECEIVED);
    CHECK(input.len == 1 && *(char *)input.data == 'r');
    free(input.data);

    vn2_slice header = {"w", 1}, empty = {0};
    __typeof__(header.len) wrote = 99;
    struct vn2_wait_queue_write write_req = {NULL, &borrow, &header, &empty, &empty, &wrote};
    vn2_start_queue_write(&write_req);
    CHECK(write_req.host_state);
    begin(sig, during);
    CHECK(vn2_complete_queue_write(&write_req) == VN2_QUEUE_WRITE_CANCELLED);
    CHECK(!write_req.host_state && wrote == 99);
    end(during);
    vn2_start_queue_write(&write_req);
    CHECK(vn2_complete_queue_write(&write_req) == VN2_QUEUE_WRITE_WROTE && wrote == 1);
    CHECK(vn2_ext_queue_close(connection) == VN2_QUEUE_CLOSE_CLOSED);
    char c;
    CHECK(read(pair[1], &c, 1) == 1 && c == 'w');
    CHECK(read(pair[1], &c, 1) == 0 && close(pair[1]) == 0);
}

static void listener(int sig, int during) {
    void *server = NULL, *client = NULL;
    uint16_t port;
    CHECK(vn2_ext_queue_listen(0, &server, &port) == VN2_QUEUE_LISTEN_LISTENING);
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_port = htons(port);
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(fd >= 0 && connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    const void *borrow = server;
    struct vn2_wait_queue_accept req = {NULL, &borrow, &client};
    vn2_start_queue_accept(&req);
    CHECK(req.host_state && vn2_pick_waiting(&req.host_state, 1) == 0);
    begin(sig, during);
    CHECK(vn2_complete_queue_accept(&req) == VN2_QUEUE_ACCEPT_CANCELLED);
    CHECK(!req.host_state && !client);
    end(during);
    vn2_start_queue_accept(&req);
    CHECK(vn2_complete_queue_accept(&req) == VN2_QUEUE_ACCEPT_ACCEPTED && client);
    vn2_release_queue_connection(client);
    vn2_release_queue_listener(server);
    CHECK(close(fd) == 0);
}

static void elapsed(int sig) {
    int64_t now = -1;
    struct vn2_wait_queue_until req = {NULL, 0, &now};
    vn2_start_queue_until(&req);
    CHECK(req.host_state && vn2_pick_waiting(&req.host_state, 1) == 0);
    CHECK(((struct queue_alarm *)req.host_state)->observed > 0);
    begin(sig, 0);
    CHECK(vn2_complete_queue_until(&req) == VN2_QUEUE_UNTIL_CANCELLED);
    CHECK(!req.host_state && now == -1);
    end(0);
    vn2_start_queue_until(&req);
    CHECK(vn2_pick_waiting(&req.host_state, 1) == 0);
    CHECK(vn2_complete_queue_until(&req) == VN2_QUEUE_UNTIL_ELAPSED && now > 0);
}

int main(void) {
    alarm(10);
    int signals[] = {SIGINT, SIGTERM};
    for (int i = 0; i < 2; i++) {
        elapsed(signals[i]);
        for (int during = 0; during < 2; during++) {
            streams(signals[i], during);
            listener(signals[i], during);
        }
    }
    puts("two shutdown signals, eight ready operations and six interruptions");
}
