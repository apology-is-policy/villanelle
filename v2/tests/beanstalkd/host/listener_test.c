#include "expect.h"
#include "listener.h"
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

/* Force setup errors after each successful step. Count descriptors
 * separately from the listener records that hold them. */
enum { OK, SOCKET, FLAGS, REUSE, BIND, LISTEN, ADDRESS, ALLOCATE, CLOSE };
static int fault, sockets, records;

static int open_stream(int family, int type, int protocol) {
    if (fault == SOCKET)
        return -1;
    int fd = socket(family, type, protocol);
    CHECK(fd >= 0);
    sockets++;
    return fd;
}

static int bind_local(int fd, const struct sockaddr *addr, socklen_t len) {
    CHECK(len == sizeof(struct sockaddr_in));
    const struct sockaddr_in *v4 = (const struct sockaddr_in *)addr;
    CHECK(v4->sin_family == AF_INET && v4->sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    return fault == BIND ? -1 : bind(fd, addr, len);
}

static int close_stream(int fd) {
    CHECK(sockets > 0 && close(fd) == 0);
    sockets--;
    return fault == CLOSE ? -1 : 0;
}

static void *allocate(size_t bytes) {
    if (fault == ALLOCATE)
        return NULL;
    void *p = malloc(bytes);
    CHECK(p);
    records++;
    return p;
}

static void discard(void *p) {
    CHECK(p && records > 0);
    records--;
    free(p);
}

#define socket open_stream
#define fcntl(...) (fault == FLAGS ? -1 : fcntl(__VA_ARGS__))
#define setsockopt(...) (fault == REUSE ? -1 : setsockopt(__VA_ARGS__))
#define bind bind_local
#define listen(...) (fault == LISTEN ? -1 : listen(__VA_ARGS__))
#define getsockname(...) (fault == ADDRESS ? -1 : getsockname(__VA_ARGS__))
#define malloc allocate
#define free discard
#define close close_stream
#include "listener.c"
#undef socket
#undef fcntl
#undef setsockopt
#undef bind
#undef listen
#undef getsockname
#undef malloc
#undef free
#undef close

static void verify(const void *link, uint16_t port) {
    const struct pollfd *state = queue_incoming(link);
    CHECK(state && state->events == POLLIN && !state->revents);
    CHECK(sockets == 1 && records == 1);
    struct sockaddr_in addr;
    socklen_t len = sizeof addr;
    CHECK(getsockname(state->fd, (struct sockaddr *)&addr, &len) == 0);
    CHECK(addr.sin_family == AF_INET && addr.sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    CHECK(port && ntohs(addr.sin_port) == port);
    int reuse = 0;
    len = sizeof reuse;
    CHECK(getsockopt(state->fd, SOL_SOCKET, SO_REUSEADDR, &reuse, &len) == 0 && reuse);
    int peer = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(peer >= 0);
    CHECK(connect(peer, (struct sockaddr *)&addr, sizeof addr) == 0);
    struct pollfd inbound = *state;
    CHECK(poll(&inbound, 1, 2000) == 1 && (inbound.revents & POLLIN));
    int accepted = accept(state->fd, NULL, NULL);
    CHECK(accepted >= 0 && close(peer) == 0);
    struct pollfd end = {accepted, POLLIN, 0};
    CHECK(poll(&end, 1, 2000) == 1);
    char byte;
    CHECK(read(accepted, &byte, 1) == 0 && close(accepted) == 0);
    CHECK((fcntl(state->fd, F_GETFL) & O_NONBLOCK) != 0);
    CHECK((fcntl(state->fd, F_GETFD) & FD_CLOEXEC) != 0);
}

int main(void) {
    alarm(10);
    void *link, *other;
    uint16_t port, bound;
    CHECK(vn2_call_listen(0, &link, &port) == VN2_LISTEN_LISTENING);
    verify(link, port);
    CHECK(vn2_call_listen(port, &other, &bound) == VN2_LISTEN_FAILED);
    verify(link, port);
    CHECK(vn2_call_close(link) == VN2_CLOSE_CLOSED);
    CHECK(!sockets && !records);

    CHECK(vn2_call_listen(port, &link, &bound) == VN2_LISTEN_LISTENING);
    CHECK(bound == port);
    verify(link, bound);
    vn2_release_queue_listener(link);
    CHECK(!sockets && !records);
    for (fault = SOCKET; fault <= ALLOCATE; fault++) {
        CHECK(vn2_call_listen(0, &link, &bound) == VN2_LISTEN_FAILED);
        CHECK(!sockets && !records);
    }
    fault = CLOSE;
    CHECK(vn2_call_listen(0, &link, &bound) == VN2_LISTEN_LISTENING);
    verify(link, bound);
    CHECK(vn2_call_close(link) == VN2_CLOSE_FAILED);
    CHECK(!sockets && !records);
    puts("loopback bind, collision, reuse and eight injected errors");
    return 0;
}
