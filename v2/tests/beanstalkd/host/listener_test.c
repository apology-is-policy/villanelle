#include "events.h"
#include "expect.h"
#include "listener.h"
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/time.h>
#include <unistd.h>

/* Force setup errors after each successful step. Count descriptors
 * separately from the listener records that hold them. */
enum { OK, SOCKET, FLAGS, SIGNAL, REUSE, BIND, LISTEN, ADDRESS, ALLOCATE, CLOSE };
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

/* The wall clock in nanoseconds, or a failure. */
static int64_t wall;
static int reports;

static int sample(struct timeval *t, void *zone) {
    CHECK(t && !zone);
    if (wall < 0)
        return -1;
    t->tv_sec = (time_t)(wall / 1000000000);
    t->tv_usec = (suseconds_t)(wall % 1000000000 / 1000);
    return 0;
}

static int report(FILE *stream, const char *format, const char *reason) {
    CHECK(stream == stderr && !strcmp(format, "accept paused: %s\n") && *reason);
    reports++;
    return 0;
}

/* Each option of the socket fails by itself. */
static int declines(int fd, int level, int name, const int *on, socklen_t len) {
    CHECK(fd >= 0 && level == SOL_SOCKET && *on == 1 && len == sizeof *on);
    errno = ENOMEM;
    return fault == (name == SO_REUSEADDR ? REUSE : SIGNAL);
}

#define gettimeofday sample
#define fprintf report
#define socket(...) open_stream(__VA_ARGS__)
#define fcntl(...) (fault == FLAGS ? -1 : fcntl(__VA_ARGS__))
#define setsockopt(...) (declines(__VA_ARGS__) ? -1 : setsockopt(__VA_ARGS__))
#define bind bind_local
#define listen(...) (fault == LISTEN ? -1 : listen(__VA_ARGS__))
#define getsockname(...) (fault == ADDRESS ? -1 : getsockname(__VA_ARGS__))
#define malloc allocate
#define free discard
#define close close_stream
#include "listener.c"
#undef gettimeofday
#undef fprintf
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
    int fd = queue_incoming(link);
    CHECK(sockets == 1 && records == 1);
    struct sockaddr_in addr;
    socklen_t len = sizeof addr;
    CHECK(getsockname(fd, (struct sockaddr *)&addr, &len) == 0);
    CHECK(addr.sin_family == AF_INET && addr.sin_addr.s_addr == htonl(INADDR_LOOPBACK));
    CHECK(port && ntohs(addr.sin_port) == port);
    int reuse = 0;
    len = sizeof reuse;
    CHECK(getsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, &len) == 0 && reuse);
    int peer = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(peer >= 0);
    CHECK(connect(peer, (struct sockaddr *)&addr, sizeof addr) == 0);
    struct pollfd inbound = {fd, POLLIN, 0};
    CHECK(poll(&inbound, 1, 2000) == 1 && (inbound.revents & POLLIN));
    int accepted = accept(fd, NULL, NULL);
    CHECK(accepted >= 0 && close(peer) == 0);
    struct pollfd end = {accepted, POLLIN, 0};
    CHECK(poll(&end, 1, 2000) == 1);
#ifdef SO_NOSIGPIPE
    int quiet = 0;
    len = sizeof quiet;
    CHECK(getsockopt(accepted, SOL_SOCKET, SO_NOSIGPIPE, &quiet, &len) == 0 && quiet);
#endif
    char byte;
    CHECK(read(accepted, &byte, 1) == 0 && close(accepted) == 0);
    CHECK((fcntl(fd, F_GETFL) & O_NONBLOCK) != 0);
    CHECK((fcntl(fd, F_GETFD) & FD_CLOEXEC) != 0);
}

/* What an accept that starts now waits for, dismissed at once. A rest is
 * in the heap of timers for as long as the accept waits. */
static const struct queue_alarm *admission(void *link) {
    struct queue_event *event = queue_admission(link);
    CHECK(event);
    struct queue_alarm *rest = NULL;
    if (event->socket) {
        CHECK(event->socket->fd == queue_incoming(link) && event->waiting);
        CHECK(!queue_alarm_first());
    } else {
        rest = (struct queue_alarm *)event;
        CHECK(queue_alarm_first() == rest && rest->observed == -1);
    }
    queue_dismiss(event);
    CHECK(!event->waiting && !queue_alarm_first());
    return rest;
}

/* A rest is a timer a tenth of a second ahead. It is reported once
 * until a peer is admitted, and a clock set back does not lengthen it. */
static void rests(void *link) {
    enum { REST = 100000000 };
    wall = INT64_C(5000000000);
    CHECK(!admission(link) && !reports);
    CHECK(queue_rest(link, EMFILE) && reports == 1);
    const struct queue_alarm *rest = admission(link);
    CHECK(rest && rest->deadline == wall + REST);
    wall += 40000000;
    CHECK(queue_rest(link, ENFILE) && reports == 1);
    CHECK(admission(link) == rest && rest->deadline == wall + REST);
    wall += 50000000;
    CHECK(admission(link) == rest && rest->deadline == wall + REST / 2);
    wall -= 1000000000;
    CHECK(admission(link) == rest && rest->deadline == wall + REST);
    int64_t kept = wall;
    wall = -1;
    CHECK(admission(link) == rest && rest->deadline == kept + REST);
    CHECK(!queue_rest(link, EMFILE) && rest->deadline == kept + REST && reports == 1);
    wall = kept;

    queue_rouse(link, 0);
    CHECK(!admission(link) && !rest->deadline);
    CHECK(queue_rest(link, EMFILE) && reports == 1);
    queue_rouse(link, 1);
    CHECK(!admission(link));
    CHECK(queue_rest(link, EMFILE) && reports == 2);
    queue_rouse(link, 1);

    /* The last instant with a deadline, and the first without one. */
    wall = INT64_MAX / 1000 * 1000 - REST;
    CHECK(queue_rest(link, EMFILE) && rest->deadline == wall + REST && reports == 3);
    queue_rouse(link, 1);
    wall += 1000;
    CHECK(!queue_rest(link, EMFILE) && !admission(link) && reports == 3);
}

int main(void) {
    alarm(10);
    void *link, *other;
    uint16_t port, bound;
    CHECK(vn2_call_listen(0, &link, &port) == VN2_LISTEN_LISTENING);
    verify(link, port);
    rests(link);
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
#ifndef SO_NOSIGPIPE
        if (fault == SIGNAL)
            continue;
#endif
        CHECK(vn2_call_listen(0, &link, &bound) == VN2_LISTEN_FAILED);
        CHECK(!sockets && !records);
    }
    fault = CLOSE;
    CHECK(vn2_call_listen(0, &link, &bound) == VN2_LISTEN_LISTENING);
    verify(link, bound);
    CHECK(vn2_call_close(link) == VN2_CLOSE_FAILED);
    CHECK(!sockets && !records);
    puts("loopback bind, collision, reuse, an error of each call and four rests");
    return 0;
}
