#include "descriptor.h"
#include "events.h"
#include "listener.h"
#include "module.h"
#include "queue_clock.h"

#include <errno.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

#define QUEUE_REST INT64_C(100000000)

/* The deadline is zero unless the listener rests. The path is empty
 * unless the socket has a name in the file system. */
struct listener {
    struct queue_socket incoming;
    struct queue_alarm rest;
    int reported;
    dev_t device;
    ino_t inode;
    char path[];
};

static struct listener *allocate_listener(int fd, size_t length) {
    struct listener *link = malloc(sizeof *link + length + 1);
    if (link) {
        *link = (struct listener){0};
        queue_socket_open(&link->incoming, fd);
        link->path[0] = 0;
    }
    return link;
}

int32_t vn2_ext_queue_listen(uint16_t port, void **out, uint16_t *bound) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0)
        return VN2_QUEUE_LISTEN_FAILED;
    struct sockaddr_in addr = {0};
    addr.sin_family = AF_INET;
    addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    addr.sin_port = htons(port);
    socklen_t len = sizeof addr;
    int reuse = 1;
    if (queue_prepare_fd(fd) < 0 || queue_decline_sigpipe(fd) < 0 ||
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, sizeof reuse) < 0 ||
        bind(fd, (struct sockaddr *)&addr, sizeof addr) < 0 ||
        listen(fd, SOMAXCONN) < 0 ||
        getsockname(fd, (struct sockaddr *)&addr, &len) < 0)
        goto failed;
    struct listener *link = allocate_listener(fd, 0);
    if (!link)
        goto failed;
    *out = link;
    *bound = ntohs(addr.sin_port);
    return VN2_QUEUE_LISTEN_LISTENING;
failed:
    close(fd);
    return VN2_QUEUE_LISTEN_FAILED;
}

/* Remove the name if it still belongs to our socket. The check and the
 * removal are two operations, so the caller must control the directory. */
static int remove_socket(const struct listener *link) {
    if (!link->path[0])
        return 0;
    struct stat current;
    if (lstat(link->path, &current) < 0)
        return errno == ENOENT ? 0 : -1;
    if (!S_ISSOCK(current.st_mode) || current.st_dev != link->device ||
        current.st_ino != link->inode)
        return 0;
    return unlink(link->path);
}

/* A server that was killed leaves its socket behind, and a connection
 * to it is refused. */
static int abandoned(const struct sockaddr_un *addr) {
    struct stat current;
    if (lstat(addr->sun_path, &current) < 0 || !S_ISSOCK(current.st_mode))
        return 0;
    int probe = socket(AF_UNIX, SOCK_STREAM, 0);
    if (probe < 0)
        return 0;
    int refused = queue_prepare_fd(probe) == 0 &&
                  connect(probe, (const struct sockaddr *)addr, sizeof *addr) < 0 &&
                  errno == ECONNREFUSED;
    close(probe);
    return refused;
}

/* Take the name of an abandoned socket, and of nothing else. */
static int bind_name(int fd, const struct sockaddr_un *addr) {
    const struct sockaddr *name = (const struct sockaddr *)addr;
    if (bind(fd, name, sizeof *addr) == 0)
        return 0;
    if (errno != EADDRINUSE || !abandoned(addr) || unlink(addr->sun_path) < 0)
        return -1;
    return bind(fd, name, sizeof *addr);
}

/* The name is borrowed for this call only. Keep a copy, and the identity
 * of the new socket, for its removal. */
int32_t vn2_ext_queue_local(const vn2_slice *path, void **out) {
    struct sockaddr_un addr = {0};
    if (!path->len || path->len >= sizeof addr.sun_path || memchr(path->data, 0, path->len))
        return VN2_QUEUE_LOCAL_FAILED;
    addr.sun_family = AF_UNIX;
    memcpy(addr.sun_path, path->data, path->len);
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    if (fd < 0)
        return VN2_QUEUE_LOCAL_FAILED;
    struct listener *link = allocate_listener(fd, path->len);
    if (!link)
        goto failed;
    memcpy(link->path, addr.sun_path, path->len + 1);
    struct stat created;
    if (queue_prepare_fd(fd) < 0 || queue_decline_sigpipe(fd) < 0 ||
        bind_name(fd, &addr) < 0 ||
        lstat(link->path, &created) < 0 || !S_ISSOCK(created.st_mode))
        goto discard;
    link->device = created.st_dev;
    link->inode = created.st_ino;
    if (listen(fd, SOMAXCONN) < 0) {
        (void)remove_socket(link);
        goto discard;
    }
    *out = link;
    return VN2_QUEUE_LOCAL_LISTENING;
discard:
    free(link);
failed:
    close(fd);
    return VN2_QUEUE_LOCAL_FAILED;
}

int queue_incoming(const void *listener) {
    const struct listener *link = listener;
    return link->incoming.fd;
}

struct queue_event *queue_admission(void *listener) {
    struct listener *link = listener;
    if (!link->rest.deadline)
        return queue_expect_bytes(&link->incoming);
    /* The wall clock can be set back. Never rest longer than intended. */
    int64_t now = queue_wall_time();
    if (now >= 0 && link->rest.deadline - now > QUEUE_REST)
        link->rest.deadline = now + QUEUE_REST;
    return queue_alarm_set(&link->rest) < 0 ? NULL : &link->rest.event;
}

void queue_dismiss(struct queue_event *admission) {
    if (admission->socket)
        queue_settle(admission);
    else
        queue_alarm_drop((struct queue_alarm *)admission);
}

int queue_rest(void *listener, int error) {
    struct listener *link = listener;
    int64_t now = queue_wall_time();
    if (now < 0 || now > INT64_MAX - QUEUE_REST)
        return 0;
    link->rest.deadline = now + QUEUE_REST;
    if (!link->reported) {
        fprintf(stderr, "accept paused: %s\n", strerror(error));
        link->reported = 1;
    }
    return 1;
}

void queue_rouse(void *listener, int admitted) {
    struct listener *link = listener;
    link->rest.deadline = 0;
    if (admitted)
        link->reported = 0;
}

int32_t vn2_ext_queue_unlisten(void *listener) {
    struct listener *link = listener;
    int removed = remove_socket(link);
    int closed = close(link->incoming.fd);
    free(link);
    return removed == 0 && closed == 0 ? VN2_QUEUE_UNLISTEN_CLOSED : VN2_QUEUE_UNLISTEN_FAILED;
}

void vn2_release_queue_listener(void *listener) {
    (void)vn2_ext_queue_unlisten(listener);
}
