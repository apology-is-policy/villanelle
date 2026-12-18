#include "expect.h"
#include "module.h"
#include "queue_clock.h"

#include <string.h>
#include <sys/random.h>
#include <sys/resource.h>
#include <sys/utsname.h>
#include <unistd.h>

static int live, allocated, fail_at, real, starting, reading, ids, samples;

static void *allocate(size_t size) {
    CHECK(size > 0);
    if (++allocated == fail_at)
        return NULL;
    void *p = malloc(size);
    CHECK(p);
    live++;
    return p;
}

static void release(void *p) {
    if (p) {
        CHECK(live > 0);
        live--;
    }
    free(p);
}

static int64_t start_time(void) {
    return real ? queue_wall_time() : starting == 1 ? -1 : 7001;
}

static pid_t process_id(void) {
    return real ? getpid() : starting == 2 ? 0 : 11;
}

static int random_bytes(void *buf, size_t count) {
    CHECK(count == 8);
    ids++;
    if (real)
        return getentropy(buf, count);
    if (starting == 3)
        return -1;
    memcpy(buf, "\0abcdefg", count);
    return 0;
}

static int machine(struct utsname *n) {
    if (real)
        return uname(n);
    if (starting == 4)
        return -1;
    strcpy(n->nodename, "N");
    strcpy(n->version, "V2");
    strcpy(n->machine, "cpu");
    if (starting == 5)
        memset(n->nodename, 'x', sizeof n->nodename);
    if (starting == 6)
        memset(n->version, 'x', sizeof n->version);
    if (starting == 7)
        memset(n->machine, 'x', sizeof n->machine);
    if (starting == 8)
        n->version[0] = 0;
    return 0;
}

static int measure(int who, struct rusage *usage) {
    CHECK(who == RUSAGE_SELF);
    if (real)
        return getrusage(RUSAGE_SELF, usage);
    if (reading == 1)
        return -1;
    usage->ru_utime = (struct timeval){42, 0};
    usage->ru_stime = (struct timeval){++samples, 999999};
    if (reading == 2)
        usage->ru_utime.tv_sec = -1;
    if (reading == 3)
        usage->ru_stime.tv_sec = -1;
    if (reading == 4)
        usage->ru_utime.tv_usec = -1;
    if (reading == 5)
        usage->ru_stime.tv_usec = -1;
    if (reading == 6)
        usage->ru_utime.tv_usec = 1000000;
    if (reading == 7)
        usage->ru_stime.tv_usec = 1000000;
    return 0;
}

#define malloc allocate
#define free release
#define queue_wall_time start_time
#define getpid process_id
#define getentropy random_bytes
#define uname machine
#define getrusage measure
#include "process.c"
#undef malloc
#undef free
#undef queue_wall_time
#undef getpid
#undef getentropy
#undef uname
#undef getrusage

static void rejected(void) {
    int64_t start = -1;
    uint64_t pid = 2, us = 3, ss = 4;
    uint32_t um = 5, sm = 6;
    vn2_vec a = {0}, b = {0}, c = {0}, d = {0};
    allocated = 0;
    CHECK(vn2_ext_queue_process(&start, &pid, &us, &um, &ss, &sm, &a, &b, &c, &d) ==
          VN2_QUEUE_PROCESS_FAILED);
    CHECK(!live && start == -1 && pid == 2 && us == 3 && ss == 4 && um == 5 && sm == 6);
    CHECK(!a.data && !b.data && !c.data && !d.data);
    CHECK(!a.len && !b.len && !c.len && !d.len && !a.cap && !b.cap && !c.cap && !d.cap);
}

static void bytes(vn2_vec v, const void *data, size_t length) {
    CHECK(v.len == length && v.cap == length);
    if (length)
        CHECK(v.data && memcmp(v.data, data, length) == 0);
    else
        CHECK(!v.data);
}

static void drop(vn2_struct_sample s) {
    release(vn2_vec_storage(&s.instance, 1));
    release(vn2_vec_storage(&s.hostname, 1));
    release(vn2_vec_storage(&s.os, 1));
    release(vn2_vec_storage(&s.platform, 1));
}

int main(void) {
    vn2_struct_sample a, b;
    rejected();
    for (starting = 1; starting <= 7; starting++) {
        CHECK(queue_process_start() == -1);
        rejected();
    }
    starting = ids = 0;
    CHECK(queue_process_start() == 0 && ids == 1);
    CHECK(queue_process_start() == 0 && ids == 1);
    for (reading = 1; reading <= 7; reading++) {
        rejected();
        CHECK(allocated == 0);
    }
    reading = 0;
    for (fail_at = 1; fail_at <= 4; fail_at++) {
        rejected();
        CHECK(allocated == fail_at);
    }
    fail_at = samples = allocated = 0;
    CHECK(vn2_call_read(&a) == VN2_READ_FOUND);
    CHECK(a.started == 7001 && a.pid == 11);
    CHECK(a.user_seconds == 42 && a.user_micros == 0);
    CHECK(a.system_seconds == 1 && a.system_micros == 999999);
    CHECK(live == 4 && allocated == 4);
    bytes(a.instance, "\0abcdefg", 8);
    bytes(a.hostname, "N", 1);
    bytes(a.os, "V2", 2);
    bytes(a.platform, "cpu", 3);
    memset(a.instance.data, 42, 8);
    memset(a.hostname.data, 42, 1);
    CHECK(vn2_call_read(&b) == VN2_READ_FOUND);
    CHECK(ids == 1 && b.system_seconds == 2 && live == 8);
    bytes(b.instance, "\0abcdefg", 8);
    bytes(b.hostname, "N", 1);
    drop(a);
    drop(b);
    CHECK(!live);

    identity = (struct process_identity){0};
    starting = 8;
    CHECK(queue_process_start() == 0);
    CHECK(vn2_call_read(&a) == VN2_READ_FOUND && live == 3);
    bytes(a.os, "", 0);
    drop(a);
    CHECK(!live);

    identity = (struct process_identity){0};
    real = 1;
    struct utsname node;
    CHECK(uname(&node) == 0 && queue_process_start() == 0);
    CHECK(vn2_call_read(&a) == VN2_READ_FOUND);
    CHECK(vn2_call_read(&b) == VN2_READ_FOUND);
    CHECK(a.started >= 0 && b.started == a.started);
    CHECK(a.pid == (uint64_t)getpid() && b.pid == a.pid);
    CHECK(a.instance.len == 8 && a.instance.data != b.instance.data);
    bytes(b.instance, a.instance.data, 8);
    bytes(a.hostname, node.nodename, strlen(node.nodename));
    bytes(a.os, node.version, strlen(node.version));
    bytes(a.platform, node.machine, strlen(node.machine));
    CHECK(a.user_micros < 1000000 && a.system_micros < 1000000);
    CHECK(b.user_micros < 1000000 && b.system_micros < 1000000);
    drop(a);
    drop(b);
    CHECK(!live);
    puts("seven startup failures, seven usage failures, four allocation failures and five samples");
    return 0;
}
