#include "module.h"
#include "connection.h"

#include "expect.h"
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/socket.h>
#include <unistd.h>

/* Exercise the same code on a real descriptor, counting its release
 * paths. Report an interrupted close after the descriptor is gone. */
static int closes, live, refuse, interrupted, controls, reject_at;
static int counted_close(int fd) {
    closes++;
    int result = close(fd);
    if (interrupted) {
        errno = EINTR;
        return -1;
    }
    return result;
}

static void *counted_malloc(size_t size) {
    if (refuse)
        return NULL;
    void *p = malloc(size);
    CHECK(p);
    live++;
    return p;
}

static void counted_free(void *p) {
    CHECK(p && live > 0);
    live--;
    free(p);
}

#define fcntl(...) (++controls == reject_at ? -1 : fcntl(__VA_ARGS__))
#define close counted_close
#define malloc counted_malloc
#define free counted_free
#include "connection.c"
#undef fcntl
#undef close
#undef malloc
#undef free

static void gone(int fd) {
    CHECK(fcntl(fd, F_GETFD) == -1 && errno == EBADF);
    CHECK(closes == 1 && live == 0);
    closes = 0;
}

static void eof(int fd) {
    char byte;
    CHECK(recv(fd, &byte, 1, MSG_DONTWAIT) == 0);
    CHECK(close(fd) == 0);
}

static void retire(int unwind, int fail) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    void *link = queue_adopt(pair[0]);
    CHECK(link && live == 1 && !closes);
    CHECK(queue_fd(link) == pair[0]);
    int descriptor = fcntl(pair[0], F_GETFD);
    int flags = fcntl(pair[0], F_GETFL);
    CHECK(descriptor >= 0 && (descriptor & FD_CLOEXEC) != 0);
    CHECK(flags >= 0 && (flags & O_NONBLOCK) != 0);
#ifdef SO_NOSIGPIPE
    int on;
    socklen_t len = sizeof on;
    CHECK(getsockopt(pair[0], SOL_SOCKET, SO_NOSIGPIPE, &on, &len) == 0 && on);
#endif
    interrupted = fail;
    if (unwind) {
        vn2_release_queue_connection(link);
    } else {
        int32_t result = vn2_ext_queue_close(link);
        CHECK(result == (fail ? VN2_QUEUE_CLOSE_FAILED : VN2_QUEUE_CLOSE_CLOSED));
    }
    interrupted = 0;
    gone(pair[0]);
    eof(pair[1]);
}

int main(void) {
    alarm(10);
    retire(0, 0);
    retire(0, 1);
    retire(1, 0);
    retire(1, 1);
    CHECK(!queue_adopt(-1) && !closes);
    int unconnected = socket(AF_INET, SOCK_STREAM, 0);
    CHECK(unconnected >= 0 && !queue_adopt(unconnected));
    gone(unconnected);
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_DGRAM, 0, pair) == 0);
    CHECK(!queue_adopt(pair[0]));
    gone(pair[0]);
    CHECK(close(pair[1]) == 0);
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    for (reject_at = 1; reject_at <= 4; reject_at++) {
        controls = 0;
        CHECK(!queue_adopt(pair[0]) && controls == reject_at);
        gone(pair[0]);
        eof(pair[1]);
        CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    }
    reject_at = 0;
    refuse = 1;
    CHECK(!queue_adopt(pair[0]));
    gone(pair[0]);
    eof(pair[1]);
    refuse = 0;

    /* The peer of an accepted socket can have left. Darwin takes no
     * option for that socket, so it needs the one of its listener. */
    for (int quiet = 0; quiet < 2; quiet++) {
        CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
#ifdef SO_NOSIGPIPE
        if (quiet)
            CHECK(setsockopt(pair[0], SOL_SOCKET, SO_NOSIGPIPE, &quiet, sizeof quiet) == 0);
#endif
        CHECK(close(pair[1]) == 0);
        void *link = queue_admit(pair[0]);
#ifdef SO_NOSIGPIPE
        if (!quiet) {
            CHECK(!link);
            gone(pair[0]);
            continue;
        }
#endif
        CHECK(link && queue_fd(link) == pair[0]);
        CHECK(vn2_ext_queue_close(link) == VN2_QUEUE_CLOSE_CLOSED);
        gone(pair[0]);
    }
    CHECK(!queue_admit(-1) && !closes);
    puts("four retirements, eight refusals and two departed peers");
    return 0;
}
