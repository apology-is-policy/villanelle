#include "connection.h"
#include "expect.h"
#include "listener.h"
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <sys/socket.h>
#include <unistd.h>

static int accepts, error, refuse;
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
    return queue_adopt(fd);
}

#define accept admit_peer
#define queue_adopt adopt
#include "incoming.c"
#undef queue_adopt
#undef accept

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
    CHECK(request.host_state == queue_incoming(listener));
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
    error = EMFILE;
    CHECK(vn2_call_admit(&socket) == VN2_ADMIT_FAILED && accepts == 2);

    error = ECONNABORTED;
    CHECK(vn2_call_incoming__accept(&socket, &client) == VN2_INCOMING__ACCEPT_ACCEPTED);
    CHECK(client && accepts == 4);
    int fd = queue_fd(client);
    CHECK((fcntl(fd, F_GETFL) & O_NONBLOCK) != 0);
    CHECK((fcntl(fd, F_GETFD) & FD_CLOEXEC) != 0);
    CHECK(write(fd, "X", 1) == 1);
    char c;
    CHECK(read(peer, &c, 1) == 1 && c == 'X');
    CHECK(vn2_ext_queue_close(client) == VN2_QUEUE_CLOSE_CLOSED);
    eof(peer);

    peer = connect_peer(port);
    refuse = 1;
    CHECK(vn2_call_admit(&socket) == VN2_ADMIT_FAILED && accepts == 5);
    eof(peer);

    peer = connect_peer(port);
    refuse = 0;
    error = EINTR;
    CHECK(vn2_call_admit(&socket) == VN2_ADMIT_CLOSED && accepts == 7);
    eof(peer);
    CHECK(vn2_ext_queue_unlisten(listener) == VN2_QUEUE_UNLISTEN_CLOSED);
    puts("three peers, withdrawal, cancellation, retry and refusal");
    return 0;
}
