#include "expect.h"
#include "listener.h"
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

/* The fixture owns the working directory. Count descriptors even
 * when a host error happens before the handle can reach the caller. */
enum { OK, SOCKET, ALLOCATE, FLAGS, BIND, INSPECT, LISTEN, REMOVE, CLOSE, DEVICE, KIND, CONNECT };
static int fault, sockets, records, attempts;
static char directory[] = "/tmp/vn2-socket-XXXXXX";
static char full[sizeof(((struct sockaddr_un *)0)->sun_path) + 1];

static void cleanup(void) {
    if (!directory[0])
        return;
    unlink("a");
    unlink("raw\xff");
    unlink("job\xce\xbb");
    unlink("queue");
    unlink("original");
    if (full[0])
        unlink(full);
    chdir("/");
    rmdir(directory);
}

static int open_stream(int family, int type, int protocol) {
    CHECK(family == AF_UNIX && type == SOCK_STREAM && protocol == 0);
    attempts++;
    if (fault == SOCKET)
        return -1;
    int fd = socket(family, type, protocol);
    CHECK(fd >= 0);
    sockets++;
    return fd;
}

static int inspect(const char *path, struct stat *info) {
    if (fault == INSPECT) {
        errno = EACCES;
        return -1;
    }
    int result = lstat(path, info);
    if (fault == DEVICE && result == 0)
        info->st_dev ^= 1;
    if (fault == KIND && result == 0)
        info->st_mode = S_IFREG;
    return result;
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
#define bind(...) (fault == BIND ? (errno = EACCES, -1) : bind(__VA_ARGS__))
#define connect(...) (fault == CONNECT ? (errno = EAGAIN, -1) : connect(__VA_ARGS__))
#define listen(...) (fault == LISTEN ? -1 : listen(__VA_ARGS__))
#define lstat inspect
#define unlink(path) (fault == REMOVE ? -1 : unlink(path))
#define close close_stream
#define malloc allocate
#define free discard
#include "listener.c"
#undef socket
#undef fcntl
#undef bind
#undef connect
#undef listen
#undef lstat
#undef unlink
#undef close
#undef malloc
#undef free

static int present(const char *name) {
    struct stat status;
    if (lstat(name, &status) == 0)
        return 1;
    CHECK(errno == ENOENT);
    return 0;
}

static void *start(const char *name) {
    void *link = NULL;
    vn2_slice path = {name, strlen(name)};
    CHECK(vn2_call_local(&path, &link) == VN2_LOCAL_LISTENING);
    CHECK(link && present(name));
    return link;
}

static void reject(const char *name, size_t length) {
    int open = sockets, live = records;
    void *link;
    vn2_slice path = {name, length};
    CHECK(vn2_call_local(&path, &link) == VN2_LOCAL_FAILED);
    CHECK(sockets == open && records == live);
}

static void verify(const void *link, const char *name) {
    const struct pollfd *state = queue_incoming(link);
    CHECK(state && state->events == POLLIN && !state->revents);
    CHECK((fcntl(state->fd, F_GETFL) & O_NONBLOCK) != 0);
    CHECK((fcntl(state->fd, F_GETFD) & FD_CLOEXEC) != 0);
    struct sockaddr_un addr = {0};
    addr.sun_family = AF_UNIX;
    CHECK(strlen(name) < sizeof addr.sun_path);
    strcpy(addr.sun_path, name);
    int peer = socket(AF_UNIX, SOCK_STREAM, 0);
    CHECK(peer >= 0 && connect(peer, (struct sockaddr *)&addr, sizeof addr) == 0);
    struct pollfd copy = *state;
    CHECK(poll(&copy, 1, 2000) == 1 && (copy.revents & POLLIN));
    int other = accept(state->fd, NULL, NULL);
    CHECK(other >= 0 && write(peer, "job", 3) == 3);
    char body[3];
    CHECK(recv(other, body, 3, MSG_WAITALL) == 3 && !memcmp(body, "job", 3));
    CHECK(close(other) == 0 && close(peer) == 0);
}

/* The refused caller has asked for one connection and closed it. */
static void probed(const void *link) {
    char byte;
    int other = accept(queue_incoming(link)->fd, NULL, NULL);
    CHECK(other >= 0 && recv(other, &byte, 1, MSG_WAITALL) == 0 && close(other) == 0);
}

/* Let the filesystem decide whether this name can exist. */
static void raw_name(void) {
    const char name[] = "raw\xff";
    struct sockaddr_un addr = {0};
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, name, sizeof name);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    CHECK(fd >= 0);
    int bound = bind(fd, (struct sockaddr *)&addr, sizeof addr);
    int error = errno;
    CHECK(close(fd) == 0);
    if (bound < 0) {
        CHECK(error == EILSEQ);
        int before = attempts;
        reject(name, sizeof name - 1);
        CHECK(attempts == before + 1);
    } else {
        CHECK(unlink(name) == 0);
        void *link = start(name);
        verify(link, name);
        CHECK(vn2_call_close(link) == VN2_CLOSE_CLOSED && !present(name));
    }
    CHECK(!sockets && !records);
}

/* A socket whose server is gone keeps its name. */
static void leave(const char *name) {
    struct sockaddr_un addr = {0};
    addr.sun_family = AF_UNIX;
    strcpy(addr.sun_path, name);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    CHECK(fd >= 0 && bind(fd, (struct sockaddr *)&addr, sizeof addr) == 0);
    CHECK(listen(fd, 1) == 0 && close(fd) == 0 && present(name));
}

static void abandoned_name(void) {
    leave("queue");
    void *link = start("queue");
    verify(link, "queue");
    CHECK(vn2_call_close(link) == VN2_CLOSE_CLOSED && !present("queue"));

    /* The name may lead elsewhere. Leave it and what it names alone. */
    leave("original");
    CHECK(symlink("original", "queue") == 0);
    reject("queue", 5);
    CHECK(present("queue") && present("original"));
    CHECK(unlink("queue") == 0 && unlink("original") == 0);

    /* Without an answer from the socket itself the name stays. */
    const int failures[] = {FLAGS, INSPECT, KIND, CONNECT, REMOVE};
    for (size_t i = 0; i < sizeof failures / sizeof *failures; ++i) {
        leave("queue");
        fault = failures[i];
        reject("queue", 5);
        fault = OK;
        CHECK(present("queue") && unlink("queue") == 0);
    }
    CHECK(!sockets && !records);
}

int main(void) {
    alarm(10);
    CHECK(mkdtemp(directory) && chdir(directory) == 0);
    CHECK(atexit(cleanup) == 0);
    reject("", 0);
    reject("a\0b", 3);
    CHECK(!present("a"));
    memset(full, 't', sizeof full);
    full[sizeof full - 1] = 0;
    reject(full, strlen(full));
    CHECK(!attempts);
    raw_name();
    full[sizeof full - 2] = 0;
    void *first = start(full);
    verify(first, full);
    CHECK(vn2_call_close(first) == VN2_CLOSE_CLOSED && !present(full));

    /* Do not borrow the caller's storage after binding. */
    char name[] = "job\xce\xbb";
    first = start(name);
    name[0] = 'x';
    reject("job\xce\xbb", 5);
    probed(first);
    verify(first, "job\xce\xbb");
    CHECK(sockets == 1 && records == 1);
    vn2_release_queue_listener(first);
    CHECK(!present("job\xce\xbb") && !sockets && !records);

    first = start("queue");
    CHECK(rename("queue", "original") == 0);
    void *second = start("queue");
    CHECK(vn2_call_close(first) == VN2_CLOSE_CLOSED);
    verify(second, "queue");
    CHECK(unlink("original") == 0 && unlink("queue") == 0);
    CHECK(vn2_call_close(second) == VN2_CLOSE_CLOSED);
    first = start("queue");
    CHECK(rename("queue", "original") == 0 && symlink("original", "queue") == 0);
    CHECK(vn2_call_close(first) == VN2_CLOSE_CLOSED);
    CHECK(present("queue") && unlink("queue") == 0 && unlink("original") == 0);
    int file = open("queue", O_WRONLY | O_CREAT | O_EXCL, 0600);
    CHECK(file >= 0 && close(file) == 0);
    reject("queue", 5);
    CHECK(present("queue") && unlink("queue") == 0);

    abandoned_name();
    for (fault = SOCKET; fault <= LISTEN; fault++) {
        reject("queue", 5);
        /* If the host cannot establish ownership, leave the name alone. */
        CHECK(present("queue") == (fault == INSPECT));
        if (fault == INSPECT)
            CHECK(unlink("queue") == 0);
    }
    fault = KIND;
    reject("queue", 5);
    CHECK(present("queue") && unlink("queue") == 0);
    const int failures[] = {INSPECT, REMOVE, CLOSE, DEVICE, KIND};
    for (size_t i = 0; i < sizeof failures / sizeof *failures; ++i) {
        fault = OK;
        first = start("queue");
        fault = failures[i];
        int kept = fault == DEVICE || fault == KIND;
        CHECK(vn2_call_close(first) == (kept ? VN2_CLOSE_CLOSED : VN2_CLOSE_FAILED));
        CHECK(!sockets && !records && present("queue") == (fault != CLOSE));
        if (fault != CLOSE)
            CHECK(unlink("queue") == 0);
    }
    CHECK(chdir("/") == 0);
    int removed = rmdir(directory);
    directory[0] = 0;
    CHECK(removed == 0);
    puts("local listener, name limits, collisions, replacement, abandoned names and seventeen fault cases");
    return 0;
}
