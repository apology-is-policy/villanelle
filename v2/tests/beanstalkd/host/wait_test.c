#include "connection.h"
#include "expect.h"
#include "module.h"

#include <errno.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

static int fail, waits, selections, idle;
static int delay;

/* Never hang on a report that does not come. Every wait but an idle one
 * has something to report. */
static int collect(int timeout) {
    waits++;
    delay = timeout;
    if (fail)
        return -1;
    CHECK(queue_collect(idle ? 0 : 2000) == 0);
    if (idle) {
        CHECK(!queue_ready(NULL));
        return -1;
    }
    CHECK(queue_ready(NULL));
    return 0;
}

#define queue_collect collect
#include "wait.c"
#undef queue_collect

/* `asked` waits for the system are made before the entry `index` is
 * selected. Without one the answer comes from an earlier wait. */
static void expect_at(int line, void *const *states, uint64_t n, uint64_t index, int asked) {
    waits = 0;
    uint64_t at = vn2_pick_waiting(states, n);
    if (at != index || waits != asked) {
        fprintf(stderr, "line %d: entry %d after %d waits\n", line, (int)at, waits);
        exit(1);
    }
    selections++;
}
#define expect(...) expect_at(__LINE__, __VA_ARGS__)

struct peer {
    int fd, other;
    void *link;
    const void *borrow;
    vn2_vec data;
    __typeof__(((vn2_vec *)0)->len) wrote;
    struct vn2_wait_queue_read read;
    struct vn2_wait_queue_write write;
};

static vn2_slice word = {"abc", 3}, none;

static void open_peer(struct peer *p) {
    int pair[2], small = 4096;
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    CHECK(setsockopt(pair[0], SOL_SOCKET, SO_SNDBUF, &small, sizeof small) == 0);
    *p = (struct peer){.fd = pair[0], .other = pair[1], .link = queue_adopt(pair[0])};
    CHECK(p->link);
    p->borrow = p->link;
    p->read = (struct vn2_wait_queue_read){NULL, &p->borrow, 100, &p->data};
    p->write = (struct vn2_wait_queue_write){NULL, &p->borrow, &none, &word, &none, &p->wrote};
}

static void close_peer(struct peer *p) {
    CHECK(vn2_ext_queue_close(p->link) == VN2_QUEUE_CLOSE_CLOSED && close(p->other) == 0);
}

static void *start_read(struct peer *p) {
    vn2_start_queue_read(&p->read);
    CHECK(p->read.host_state);
    return p->read.host_state;
}

static void *start_write(struct peer *p) {
    vn2_start_queue_write(&p->write);
    CHECK(p->write.host_state);
    return p->write.host_state;
}

static void received(struct peer *p, const char *text) {
    CHECK(vn2_complete_queue_read(&p->read) == VN2_QUEUE_READ_RECEIVED);
    CHECK((size_t)p->data.len == strlen(text) && !memcmp(p->data.data, text, strlen(text)));
    free(p->data.data);
    p->data = (vn2_vec){0};
}

static void say(struct peer *p, const char *text) {
    CHECK(write(p->other, text, strlen(text)) == (ssize_t)strlen(text));
}

/* One wait answers for every socket that is ready, each is given out
 * once, and a read that starts later waits for a report of its own. */
static void reads(void) {
    struct peer a, b, c;
    open_peer(&a), open_peer(&b), open_peer(&c);
    void *s[] = {start_read(&a), start_read(&b), start_read(&c)};
    say(&b, "B");
    expect(s, 3, 1, 1);
    received(&b, "B");
    s[1] = start_read(&b);
    say(&a, "A1");
    say(&b, "B1");
    say(&c, "C1");
    /* All three have been reported, in some order, by a single wait. */
    waits = 0;
    int seen = 0;
    for (int i = 0; i < 3; i++) {
        uint64_t at = vn2_pick_waiting(s, 3);
        CHECK(at < 3 && !(seen & 1 << at));
        seen |= 1 << at;
        selections++;
    }
    CHECK(seen == 7 && waits == 1);
    received(&a, "A1");
    received(&b, "B1");
    received(&c, "C1");

    /* A withdrawn read gives up its answer and leaves its bytes. */
    s[0] = start_read(&a);
    s[1] = start_read(&b);
    say(&a, "2");
    say(&b, "2");
    waits = 0;
    int first_b = (int)vn2_pick_waiting(s, 2);
    struct peer *taken = first_b ? &b : &a, *left = first_b ? &a : &b;
    CHECK(waits == 1 && queue_ready(NULL) == left->read.host_state);
    selections++;
    vn2_withdraw_queue_read(&left->read);
    CHECK(!queue_ready(NULL));
    received(taken, "2");
    void *again[] = {start_read(left)};
    expect(again, 1, 0, 1);
    received(left, "2");

    /* A socket that no operation waits for is reported once, not at
     * every wait, and its bytes are found by the next read. */
    s[0] = start_read(&a);
    say(&b, "B3");
    idle = 1;
    expect(s, 1, 0, 1);
    const struct queue_connection *link = b.link;
    CHECK(link->socket.input == QUEUE_NOTHING);
    idle = 0;
    void *both[] = {s[0], start_read(&b)};
    CHECK(link->socket.input == QUEUE_BYTES);
    expect(both, 2, 1, 1);
    received(&b, "B3");

    /* The end of the input completes a read, now and at every later one. */
    CHECK(shutdown(b.other, SHUT_WR) == 0);
    both[1] = start_read(&b);
    expect(both, 2, 1, 1);
    CHECK(vn2_complete_queue_read(&b.read) == VN2_QUEUE_READ_DISCONNECTED);
    both[1] = start_read(&b);
    expect(both, 2, 1, 0);
    CHECK(vn2_complete_queue_read(&b.read) == VN2_QUEUE_READ_DISCONNECTED);
    vn2_withdraw_queue_read(&a.read);
    close_peer(&a), close_peer(&b), close_peer(&c);
}

/* A write is tried without asking the system, and is sent only when it
 * is selected. One that finds no room waits for it. */
static void writes(void) {
    struct peer a, b;
    open_peer(&a), open_peer(&b);
    char got[8];
    void *s[] = {start_read(&a), start_write(&b)};
    CHECK(recv(b.other, got, sizeof got, MSG_DONTWAIT) < 0 && errno == EAGAIN);
    expect(s, 2, 1, 0);
    CHECK(recv(b.other, got, sizeof got, MSG_DONTWAIT) == 3 && !memcmp(got, "abc", 3));
    CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE && b.wrote == 3);

    /* An answer that came first is given out first. */
    say(&a, "A1");
    CHECK(queue_collect(1000) == 0);
    s[1] = start_write(&b);
    expect(s, 2, 0, 0);
    expect(s, 2, 1, 0);
    received(&a, "A1");
    CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE);
    CHECK(recv(b.other, got, sizeof got, MSG_DONTWAIT) == 3);

    static char large[1 << 20];
    vn2_slice all = {large, sizeof large};
    b.write.in_body = &all;
    size_t sent = 0;
    const struct queue_connection *link = b.link;
    for (;;) {
        s[1] = start_write(&b);
        s[0] = start_read(&a);
        say(&a, "x");
        waits = 0;
        uint64_t at = vn2_pick_waiting(s, 2);
        selections++;
        if (at == 0) {
            CHECK(waits == 1 && link->socket.output && !link->tried);
            received(&a, "x");
            break;
        }
        CHECK(!waits && vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE);
        sent += b.wrote;
        expect(s, 1, 0, 1);
        received(&a, "x");
    }
    CHECK(sent > 0);
    /* Room comes with the peer's reads. */
    s[0] = start_read(&a);
    size_t drained = 0;
    while (drained < sent) {
        ssize_t n = recv(b.other, large, sizeof large, 0);
        CHECK(n > 0);
        drained += (size_t)n;
    }
    expect(s, 2, 1, 1);
    CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE && b.wrote > 0);
    CHECK(link->socket.output);
    /* With no write waiting the report of room is of no use. */
    while (recv(b.other, large, sizeof large, MSG_DONTWAIT) > 0) {}
    idle = 1;
    expect(s, 1, 0, 1);
    idle = 0;
    CHECK(!link->socket.output);

    /* A withdrawn write that waits for room is not sent later. */
    do {
        s[1] = start_write(&b);
        CHECK(((struct queue_event *)s[1])->attempt(s[1]) == link->tried);
        if (link->tried)
            CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE);
    } while (link->tried);
    vn2_withdraw_queue_write(&b.write);
    while (recv(b.other, large, sizeof large, MSG_DONTWAIT) > 0) {}
    idle = 1;
    expect(s, 1, 0, 1);
    idle = 0;
    CHECK(recv(b.other, large, 1, MSG_DONTWAIT) < 0 && errno == EAGAIN);

    /* A peer that has gone completes a write that waits. */
    do {
        s[1] = start_write(&b);
        CHECK(((struct queue_event *)s[1])->attempt(s[1]) == link->tried);
        if (link->tried)
            CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE);
    } while (link->tried);
    queue_unready(s[1]);
    CHECK(close(b.other) == 0);
    expect(s, 2, 1, 1);
    CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_DISCONNECTED);
    vn2_withdraw_queue_read(&a.read);
    b.other = dup(a.other);
    close_peer(&a), close_peer(&b);
}

/* What goes before the answers, and what is left without any. */
static void precedence(void) {
    struct peer a, b;
    open_peer(&a), open_peer(&b);
    void *s[] = {start_read(&a), start_write(&b)};
    char got[8];
    /* An operation that has failed. The write is not tried. */
    void *failed[] = {s[0], s[1], NULL};
    expect(failed, 3, 2, 0);
    struct queue_alarm due = {.deadline = 0}, far = {.deadline = INT64_MAX};
    CHECK(queue_alarm_set(&due) == 0 && queue_alarm_set(&far) == 0);
    void *timed[] = {s[1], &far, &due};
    expect(timed, 3, 2, 0);
    CHECK(due.observed > 0 && far.observed == -1);
    CHECK(recv(b.other, got, sizeof got, MSG_DONTWAIT) < 0 && errno == EAGAIN);
    queue_alarm_drop(&due);
    expect(timed, 2, 0, 0);
    CHECK(far.observed == -1);
    CHECK(vn2_complete_queue_write(&b.write) == VN2_QUEUE_WRITE_WROTE);

    /* A wait that the system fails completes the first operation. */
    fail = 1;
    void *both[] = {s[0], &far};
    expect(both, 2, 0, 1);
    CHECK(delay == 3600000);
    expect(both, 1, 0, 1);
    CHECK(delay == 3600000 || delay == -1);
    fail = 0;
    vn2_withdraw_queue_read(&a.read);
    queue_alarm_drop(&far);

    /* A run inside another one is offered its own operations. Those of
     * the outer run keep their answers and their timers. */
    struct queue_alarm outer = {.deadline = 1}, inner = {.deadline = INT64_MAX};
    CHECK(queue_alarm_set(&outer) == 0);
    void *outside[] = {start_read(&a), &outer};
    say(&a, "out");
    CHECK(queue_collect(1000) == 0 && queue_ready(NULL) == outside[0]);
    CHECK(queue_alarm_set(&inner) == 0);
    void *inside[] = {start_read(&b), &inner};
    say(&b, "in");
    waits = 0;
    /* The report for the outer read must not be taken for an answer. */
    CHECK(queue_collect(1000) == 0);
    expect(inside, 2, 0, 0);
    CHECK(outer.observed == -1 && inner.observed == -1);
    received(&b, "in");
    queue_alarm_drop(&inner);
    inner.deadline = 2;
    CHECK(queue_alarm_set(&inner) == 0);
    inside[0] = start_read(&b);
    expect(inside, 2, 1, 0);
    CHECK(outer.observed == -1 && inner.observed > 0);
    queue_alarm_drop(&inner);
    vn2_withdraw_queue_read(&b.read);
    expect(outside, 2, 1, 0);
    queue_alarm_drop(&outer);
    expect(outside, 1, 0, 0);
    received(&a, "out");
    close_peer(&a), close_peer(&b);
}

/* A timer holds no descriptor: here a thousand of them and one socket
 * under a limit of sixteen. The first deadline gives the delay. */
static void crowd(void) {
    enum { N = 1000 };
    static struct queue_alarm timers[N];
    static void *states[N + 1];
    struct peer a;
    open_peer(&a);
    struct rlimit all, few;
    CHECK(getrlimit(RLIMIT_NOFILE, &all) == 0);
    few = all;
    few.rlim_cur = 16;
    CHECK(setrlimit(RLIMIT_NOFILE, &few) == 0);
    const int64_t year = INT64_C(4000000000000000000);
    for (int i = 0; i < N; i++) {
        timers[i].deadline = year + i * INT64_C(7919) % N;
        CHECK(queue_alarm_set(&timers[i]) == 0);
        states[i] = &timers[i];
    }
    states[N] = start_read(&a);
    say(&a, "x");
    expect(states, N + 1, N, 1);
    CHECK(delay == 3600000);
    received(&a, "x");
    CHECK(setrlimit(RLIMIT_NOFILE, &all) == 0);
    /* Drop every third where it stands. The others leave in order. */
    int left = N;
    for (int i = 0; i < N; i += 3, left--)
        queue_alarm_drop(&timers[i]);
    int64_t last = 0;
    for (; left; left--) {
        struct queue_alarm *first = queue_alarm_first();
        CHECK(first && first->deadline > last && (first - timers) % 3);
        last = first->deadline;
        queue_alarm_drop(first);
    }
    CHECK(!queue_alarm_first());
    close_peer(&a);
}

/* Nothing is reported any more. A report that nobody waits for may come
 * once, but one that the system repeats would keep the server busy. */
static void quiet(void) {
    for (int i = 0; i < 3; i++)
        CHECK(queue_collect(20) == 0);
    struct timespec from, to;
    CHECK(clock_gettime(CLOCK_MONOTONIC, &from) == 0);
    CHECK(queue_collect(60) == 0);
    CHECK(clock_gettime(CLOCK_MONOTONIC, &to) == 0);
    CHECK((to.tv_sec - from.tv_sec) * 1000 + (to.tv_nsec - from.tv_nsec) / 1000000 >= 50);
    CHECK(!queue_ready(NULL));
}

/* The socket stays watched for input after a read has been withdrawn. */
static void watch_input(struct peer *p) {
    start_read(p);
    vn2_withdraw_queue_read(&p->read);
}

static void next_read_ends(struct peer *p) {
    void *s[] = {start_read(p)};
    CHECK(vn2_pick_waiting(s, 1) == 0);
    selections++;
    CHECK(vn2_complete_queue_read(&p->read) == VN2_QUEUE_READ_DISCONNECTED);
}

/* A peer leaves while no operation waits for it. */
static void departures(void) {
    struct peer a;
    open_peer(&a);
    watch_input(&a);
    CHECK(close(a.other) == 0);
    quiet();
    next_read_ends(&a);
    a.other = dup(STDOUT_FILENO);
    close_peer(&a);

    /* Or after a report of its bytes, since which the socket has been
     * watched for nothing. They come before the end. */
    open_peer(&a);
    watch_input(&a);
    say(&a, "x");
    quiet();
    const struct queue_connection *link = a.link;
    CHECK(link->socket.input == QUEUE_NOTHING);
    CHECK(close(a.other) == 0);
    quiet();
    void *s[] = {start_read(&a)};
    CHECK(vn2_pick_waiting(s, 1) == 0);
    received(&a, "x");
    next_read_ends(&a);
    a.other = dup(STDOUT_FILENO);
    close_peer(&a);

    /* One that only stops sending still takes replies, and a write that
     * finds no room can wait for it. A report of that room does not take
     * back the end of the input. */
    static char bulk[1 << 20];
    vn2_slice all = {bulk, sizeof bulk};
    open_peer(&a);
    link = a.link;
    watch_input(&a);
    CHECK(shutdown(a.other, SHUT_WR) == 0);
    quiet();
    a.write.in_body = &all;
    struct queue_event *write;
    for (;;) {
        write = start_write(&a);
        if (!write->attempt(write))
            break;
        CHECK(vn2_complete_queue_write(&a.write) == VN2_QUEUE_WRITE_WROTE);
    }
    queue_unready(write);
    CHECK(link->socket.output);
    while (recv(a.other, bulk, sizeof bulk, MSG_DONTWAIT) > 0) {}
    s[0] = write;
    expect(s, 1, 0, 1);
    CHECK(vn2_complete_queue_write(&a.write) == VN2_QUEUE_WRITE_WROTE);
    s[0] = start_read(&a);
    expect(s, 1, 0, 0);
    CHECK(vn2_complete_queue_read(&a.read) == VN2_QUEUE_READ_DISCONNECTED);
    close_peer(&a);
}

int main(void) {
    alarm(20);
    reads();
    writes();
    precedence();
    departures();
    crowd();
    CHECK(!queue_ready(NULL) && selections > 25);
    puts("reads, writes, precedence, departures, nested runs and a thousand timers");
    return 0;
}
