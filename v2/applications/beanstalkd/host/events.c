#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#include "../../settings/host/loopback/signals.h"
#include "events.h"

#include <errno.h>
#include <fcntl.h>
#include <stddef.h>
#include <unistd.h>

#ifdef __linux__
#include <sys/epoll.h>
#else
#include <sys/event.h>
#include <sys/time.h>
#endif

static struct queue_event ready = {.before = &ready, .after = &ready};

static int rouse(struct queue_event *e) {
    if (!e->waiting || e->after)
        return 0;
    e->before = ready.before;
    e->after = &ready;
    ready.before->after = e;
    ready.before = e;
    return 1;
}

void queue_unready(struct queue_event *e) {
    if (!e->after)
        return;
    e->before->after = e->after;
    e->after->before = e->before;
    e->before = e->after = NULL;
}

struct queue_event *queue_ready(const struct queue_event *after) {
    struct queue_event *next = after ? after->after : ready.after;
    return next == &ready ? NULL : next;
}

void queue_settle(struct queue_event *e) {
    queue_unready(e);
    e->waiting = 0;
}

void queue_socket_open(struct queue_socket *s, int fd) {
    *s = (struct queue_socket){.fd = fd};
    s->bytes.socket = s->end.socket = s->room.socket = s;
}

/* The set of watched descriptors. A closed one leaves it by itself. */
static int set = -1;

#ifdef __linux__
static int create(void) {
    return epoll_create1(EPOLL_CLOEXEC);
}

/* A socket whose peer has gone is reported even if it is watched for
 * nothing. Only its removal ends that. */
static int change(struct queue_socket *s, int input, int output) {
    struct epoll_event e = {.data.ptr = s};
    if (input)
        e.events |= EPOLLRDHUP;
    if (input == QUEUE_BYTES)
        e.events |= EPOLLIN;
    if (output)
        e.events |= EPOLLOUT;
    int gone = !e.events && s->ended;
    if (epoll_ctl(set, gone ? EPOLL_CTL_DEL : s->known ? EPOLL_CTL_MOD : EPOLL_CTL_ADD, s->fd, &e) < 0)
        return -1;
    s->known = !gone;
    return 0;
}

static int change_stop(int fd) {
    struct epoll_event e = {.events = EPOLLIN};
    return epoll_ctl(set, EPOLL_CTL_ADD, fd, &e);
}
#else
static int create(void) {
    int k = kqueue();
    if (k >= 0 && fcntl(k, F_SETFD, FD_CLOEXEC) < 0) {
        close(k);
        return -1;
    }
    return k;
}

/* The end alone: like the original server on Darwin, set a low water mark
 * that no input reaches. Input that fills the buffer is still reported,
 * and EV_CLEAR keeps that report from being repeated without end. The flag
 * holds from EV_ADD on, so a filter that is changed is made anew. */
static int change(struct queue_socket *s, int input, int output) {
    struct kevent changes[3];
    int n = 0;
    if (input != s->input) {
        int alone = input == QUEUE_END;
        if (s->input)
            EV_SET(&changes[n++], s->fd, EVFILT_READ, EV_DELETE, 0, 0, s);
        if (input)
            EV_SET(&changes[n++], s->fd, EVFILT_READ, EV_ADD | (alone ? EV_CLEAR : 0),
                   alone ? NOTE_LOWAT : 0, alone ? 1 << 30 : 0, s);
    }
    if (output != s->output)
        EV_SET(&changes[n++], s->fd, EVFILT_WRITE, output ? EV_ADD : EV_DELETE, 0, 0, s);
    if (kevent(set, changes, n, NULL, 0, NULL) == 0)
        return 0;
    if (input != s->input)
        s->input = QUEUE_NOTHING;
    return -1;
}

static int change_stop(int fd) {
    struct kevent e;
    EV_SET(&e, fd, EVFILT_READ, EV_ADD, 0, 0, NULL);
    return kevent(set, &e, 1, NULL, 0, NULL);
}
#endif

static int watch(struct queue_socket *s, int input, int output) {
    if (s->input == input && s->output == output)
        return 0;
    if ((set < 0 && (set = create()) < 0) || change(s, input, output) < 0)
        return -1;
    s->input = input;
    s->output = output;
    return 0;
}

static struct queue_event *expect(struct queue_event *e, int input) {
    struct queue_socket *s = e->socket;
    e->waiting = 1;
    if (s->ended) {
        rouse(e);
    } else if (s->input < input && watch(s, input, s->output) < 0) {
        e->waiting = 0;
        return NULL;
    }
    return e;
}

struct queue_event *queue_expect_bytes(struct queue_socket *s) {
    return expect(&s->bytes, QUEUE_BYTES);
}

struct queue_event *queue_expect_end(struct queue_socket *s) {
    return expect(&s->end, QUEUE_END);
}

struct queue_event *queue_expect_room(struct queue_socket *s, int (*attempt)(struct queue_event *)) {
    s->room.waiting = 1;
    s->room.attempt = attempt;
    rouse(&s->room);
    return &s->room;
}

int queue_await_room(struct queue_socket *s) {
    return watch(s, s->input, 1);
}

/* An end also completes a read, which finds it behind the last bytes. */
static void report(struct queue_socket *s, int bytes, int end, int room) {
    s->ended |= end;
    int used = (bytes || end) && rouse(&s->bytes);
    used |= end && rouse(&s->end);
    used |= room && rouse(&s->room);
    if (used)
        return;
    /* Nothing waited for this, and the system would repeat it at once. A
     * failure to say so costs time and no report. */
    int input = bytes || end ? (s->end.waiting && !end ? QUEUE_END : QUEUE_NOTHING) : s->input;
    (void)watch(s, input, room ? 0 : s->output);
}

/* A stop writes to a pipe, so that it also ends a wait that begins just
 * after the check of the latch. Each installation has a pipe of its own. */
static unsigned installs;

static int watch_stop(void) {
    unsigned now = loopback_signals_installs();
    int fd = loopback_signals_fd();
    if (fd < 0 || now == installs)
        return 0;
    if (change_stop(fd) < 0)
        return -1;
    installs = now;
    return 0;
}

enum { REPORTS = 64 };

int queue_collect(int timeout) {
    if ((set < 0 && (set = create()) < 0) || watch_stop() < 0)
        return -1;
#ifdef __linux__
    struct epoll_event found[REPORTS];
    int n = epoll_wait(set, found, REPORTS, timeout);
    for (int i = 0; i < n; i++) {
        uint32_t e = found[i].events;
        int gone = (e & (EPOLLERR | EPOLLHUP)) != 0;
        if (found[i].data.ptr)
            report(found[i].data.ptr, e & EPOLLIN, gone || (e & EPOLLRDHUP), gone || (e & EPOLLOUT));
    }
#else
    struct kevent found[REPORTS];
    struct timespec limit = {timeout / 1000, timeout % 1000 * 1000000L};
    int n = kevent(set, NULL, 0, found, REPORTS, timeout < 0 ? NULL : &limit);
    for (int i = 0; i < n; i++) {
        int end = (found[i].flags & EV_EOF) != 0, room = found[i].filter == EVFILT_WRITE;
        if (found[i].udata)
            report(found[i].udata, !room, end && !room, room);
    }
#endif
    return n < 0 && errno != EINTR ? -1 : 0;
}
