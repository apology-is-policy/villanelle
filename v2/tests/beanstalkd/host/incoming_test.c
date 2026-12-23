#include "connection.h"
#include "expect.h"
#include "listener.h"
#include "module.h"
#include "queue_clock.h"

#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>

static int accepts, error, refuse, spares, full_table;
static uint64_t cancellation;

uint8_t vn2_should_cancel_root(uint64_t turn) {
    return cancellation && turn == cancellation;
}

uint64_t vn2_pick_turn(uint64_t count) {
    CHECK(count == 1);
    return 0;
}

static int admit_peer(int fd, struct sockaddr *addr, socklen_t *len) {
    accepts++;
    if (error) {
        errno = error;
        error = 0;
        return -1;
    }
    return accept(fd, addr, len);
}

static void *adopt(int fd) {
    if (refuse) {
        CHECK(close(fd) == 0);
        return NULL;
    }
    return queue_admit(fd);
}

/* The descriptor that the host asks for before each accept. */
static int spare(int fd) {
    spares++;
    if (full_table) {
        errno = full_table;
        return -1;
    }
    return dup(fd);
}

#define accept admit_peer
#define dup spare
#define queue_admit adopt
#include "incoming.c"
#undef queue_admit
#undef dup
#undef accept

/* The accept waits for the socket itself, and not for the end of a rest. */
static int waits_for(const struct vn2_wait_queue_accept *request, const void *listener) {
    const struct queue_event *event = request->host_state;
    CHECK(event);
    CHECK(!event->socket || (event->waiting && event->socket->fd == queue_incoming(listener)));
    return event->socket != NULL;
}

static int connect_peer(uint16_t port) {
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(fd >= 0);
    CHECK(connect(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    return fd;
}

static void eof(int fd) {
    char c;
    CHECK(read(fd, &c, 1) == 0);
    CHECK(close(fd) == 0);
}

/* The bytes of a peer, its end or its reset, once the system has it. */
static ssize_t receive(int fd, char *data, size_t length) {
    struct pollfd interest = {fd, POLLIN, 0};
    CHECK(poll(&interest, 1, 2000) == 1);
    return read(fd, data, length);
}

/* The peer sends three bytes and leaves before its connection is
 * taken. They are still read, also where the peer reset it. */
static void leave(const void *listener, int peer, int reset) {
    CHECK(write(peer, "job", 3) == 3);
    struct linger abort = {reset, 0};
    CHECK(setsockopt(peer, SOL_SOCKET, SO_LINGER, &abort, sizeof abort) == 0);
    CHECK(close(peer) == 0);
    void *client = NULL;
    struct vn2_wait_queue_accept request = {NULL, &listener, &client};
    vn2_start_queue_accept(&request);
    CHECK(vn2_pick_waiting(&request.host_state, 1) == 0);
    CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_ACCEPTED && client);
    int fd = queue_fd(client);
#ifdef SO_NOSIGPIPE
    int on = 0;
    socklen_t len = sizeof on;
    CHECK(getsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &on, &len) == 0 && on);
#endif
    char data[4];
    CHECK(receive(fd, data, sizeof data) == 3 && !memcmp(data, "job", 3));
    ssize_t end = receive(fd, data, 1);
    CHECK(end == 0 || (reset && end < 0 && errno == ECONNRESET));
    CHECK(vn2_ext_queue_close(client) == VN2_QUEUE_CLOSE_CLOSED);
}

static void leave_local(void) {
    char directory[] = "/tmp/vn2-leaver-XXXXXX";
    CHECK(mkdtemp(directory));
    struct sockaddr_un addr = {.sun_family = AF_UNIX};
    int length = snprintf(addr.sun_path, sizeof addr.sun_path, "%s/queue", directory);
    vn2_slice name = {addr.sun_path, length};
    void *listener;
    CHECK(vn2_ext_queue_local(&name, &listener) == VN2_QUEUE_LOCAL_LISTENING);
    int peer = socket(AF_UNIX, SOCK_STREAM, 0);
    CHECK(peer >= 0 && connect(peer, (struct sockaddr *)&addr, sizeof addr) == 0);
    leave(listener, peer, 0);
    CHECK(vn2_ext_queue_unlisten(listener) == VN2_QUEUE_UNLISTEN_CLOSED);
    CHECK(rmdir(directory) == 0);
}

int main(void) {
    alarm(15);
    void *listener;
    uint16_t port;
    CHECK(vn2_ext_queue_listen(0, &listener, &port) == VN2_QUEUE_LISTEN_LISTENING);
    const void *socket = listener;
    void *client = NULL;
    struct vn2_wait_queue_accept request = {NULL, &socket, &client};

    /* The socket is empty. The next selection must wait for readiness
     * again, including after a peer leaves the pending queue. */
    vn2_start_queue_accept(&request);
    CHECK(waits_for(&request, listener));
    CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_RETRY);
    CHECK(!request.host_state && !client && accepts == 1);

    int peer = connect_peer(port);
    vn2_start_queue_accept(&request);
    CHECK(vn2_pick_waiting(&request.host_state, 1) == 0);
    vn2_withdraw_queue_accept(&request);
    CHECK(!request.host_state && !client && accepts == 1);
    cancellation = 2;
    CHECK(vn2_call_admit(&socket) == VN2_ADMIT_CANCELLED && accepts == 1);
    cancellation = 0;

    /* Without a descriptor or memory the peer stays pending. The next
     * accept waits for the end of a rest and not for the socket, which
     * the peer keeps readable. Withdrawing it leaves the rest armed. */
    static const int full[] = {EMFILE, ENFILE, ENOBUFS, ENOMEM};
    for (int i = 0; i < 4; i++) {
        error = full[i];
        vn2_start_queue_accept(&request);
        CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_RETRY);
        CHECK(!request.host_state && !client && accepts == 2 + i);
        int64_t now = queue_wall_time();
        vn2_start_queue_accept(&request);
        const struct queue_alarm *rest = request.host_state;
        CHECK(!waits_for(&request, listener) && queue_alarm_first() == rest);
        CHECK(rest->deadline > now && rest->deadline - now <= 100000000);
        vn2_withdraw_queue_accept(&request);
        CHECK(!request.host_state && !queue_alarm_first());
    }
    /* With no descriptor to spare the host does not accept at all: on
     * Darwin that accept would close the pending peer. */
    full_table = EMFILE;
    spares = 0;
    vn2_start_queue_accept(&request);
    CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_RETRY);
    CHECK(!client && accepts == 5 && spares == 1);
    vn2_start_queue_accept(&request);
    CHECK(!waits_for(&request, listener));
    vn2_withdraw_queue_accept(&request);
    full_table = EBADF;
    vn2_start_queue_accept(&request);
    CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_FAILED);
    CHECK(!client && accepts == 5 && spares == 2);
    full_table = 0;

    int64_t before = queue_wall_time();
    error = EMFILE;
    CHECK(vn2_call_incoming__accept(&socket, &client) == VN2_INCOMING__ACCEPT_ACCEPTED);
    CHECK(client && accepts == 7 && spares == 4);
    CHECK(queue_wall_time() - before >= 100000000);
    vn2_start_queue_accept(&request);
    CHECK(waits_for(&request, listener));
    vn2_withdraw_queue_accept(&request);
    int fd = queue_fd(client);
    CHECK((fcntl(fd, F_GETFL) & O_NONBLOCK) != 0);
    CHECK((fcntl(fd, F_GETFD) & FD_CLOEXEC) != 0);
    CHECK(write(fd, "X", 1) == 1);
    char c;
    CHECK(read(peer, &c, 1) == 1 && c == 'X');
    CHECK(vn2_ext_queue_close(client) == VN2_QUEUE_CLOSE_CLOSED);
    eof(peer);

    /* A peer that cannot be adopted is closed, and the accept waits
     * for the next one. */
    peer = connect_peer(port);
    refuse = 1;
    client = NULL;
    vn2_start_queue_accept(&request);
    CHECK(vn2_pick_waiting(&request.host_state, 1) == 0);
    CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_RETRY);
    CHECK(!request.host_state && !client && accepts == 8);
    eof(peer);
    refuse = 0;

    /* An error of the pending peer alone, or none pending. */
    static const int passing[] = {EAGAIN,       EWOULDBLOCK, EINTR,        ECONNABORTED,
                                  ENETDOWN,     EPROTO,      ENOPROTOOPT,  EHOSTDOWN,
#ifdef ENONET
                                  ENONET,
#endif
                                  EHOSTUNREACH, EOPNOTSUPP,  ENETUNREACH,  EPERM};
    int tried = accepts;
    for (size_t i = 0; i < sizeof passing / sizeof *passing; i++) {
        error = passing[i];
        vn2_start_queue_accept(&request);
        CHECK(waits_for(&request, listener));
        CHECK(vn2_complete_queue_accept(&request) == VN2_QUEUE_ACCEPT_RETRY);
        CHECK(!request.host_state && !client && accepts == ++tried);
    }

    /* An error of the listener itself ends the wait. The peer is
     * still pending after each. */
    peer = connect_peer(port);
    static const int broken[] = {EBADF, EINVAL, ENOTSOCK, EFAULT, EIO};
    for (int i = 0; i < 5; i++) {
        error = broken[i];
        CHECK(vn2_call_admit(&socket) == VN2_ADMIT_FAILED && accepts == ++tried);
    }
    error = EINTR;
    CHECK(vn2_call_admit(&socket) == VN2_ADMIT_CLOSED && accepts == tried + 2);
    eof(peer);
    leave(listener, connect_peer(port), 0);
    leave(listener, connect_peer(port), 1);
    CHECK(vn2_ext_queue_unlisten(listener) == VN2_QUEUE_UNLISTEN_CLOSED);
    leave_local();
    puts("three peers, three leavers, withdrawal, cancellation, six rests, retries and refusals");
    return 0;
}
