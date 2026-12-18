#include "module.h"
#include "queue_clock.h"
#include "queue_process.h"

#include <stdlib.h>
#include <string.h>
#include <sys/random.h>
#include <sys/resource.h>
#include <sys/utsname.h>
#include <unistd.h>

struct process_identity {
    int64_t started;
    pid_t pid;
    unsigned char instance[8];
    struct utsname node;
};

static struct process_identity identity;

int queue_process_start(void) {
    if (identity.pid > 0)
        return 0;
    struct process_identity next = {0};
    next.started = queue_wall_time();
    next.pid = getpid();
    if (next.started < 0 || next.pid <= 0 ||
        getentropy(next.instance, sizeof next.instance) != 0 ||
        uname(&next.node) != 0)
        return -1;
    if (!memchr(next.node.nodename, 0, sizeof next.node.nodename) ||
        !memchr(next.node.version, 0, sizeof next.node.version) ||
        !memchr(next.node.machine, 0, sizeof next.node.machine))
        return -1;
    identity = next;
    return 0;
}

static int valid_time(struct timeval t) {
    return t.tv_sec >= 0 && t.tv_usec >= 0 && t.tv_usec < 1000000;
}

/* Return four separately owned buffers. Publish none of them if a read
 * or allocation fails. The Rails writer will validate the name bytes. */
int32_t vn2_ext_queue_process(int64_t *start, uint64_t *pid,
                              uint64_t *us, uint32_t *um, uint64_t *ss, uint32_t *sm,
                              vn2_vec *instance, vn2_vec *hostname, vn2_vec *os,
                              vn2_vec *platform) {
    struct rusage usage;
    if (!identity.pid || getrusage(RUSAGE_SELF, &usage) != 0 ||
        !valid_time(usage.ru_utime) || !valid_time(usage.ru_stime))
        return VN2_QUEUE_PROCESS_FAILED;

    const struct utsname *n = &identity.node;
    const void *data[] = {identity.instance, n->nodename, n->version, n->machine};
    const size_t size[] = {sizeof identity.instance, strlen(n->nodename),
                           strlen(n->version), strlen(n->machine)};
    vn2_vec fields[4] = {0};
    for (size_t i = 0; i < 4; i++) {
        if (size[i] == 0)
            continue;
        void *copy = malloc(size[i]);
        if (!copy) {
            for (size_t j = 0; j < i; j++)
                free(fields[j].data);
            return VN2_QUEUE_PROCESS_FAILED;
        }
        memcpy(copy, data[i], size[i]);
        fields[i] = (vn2_vec){copy, size[i], size[i]};
    }

    *start = identity.started;
    *pid = (uint64_t)identity.pid;
    *us = (uint64_t)usage.ru_utime.tv_sec;
    *um = (uint32_t)usage.ru_utime.tv_usec;
    *ss = (uint64_t)usage.ru_stime.tv_sec;
    *sm = (uint32_t)usage.ru_stime.tv_usec;
    *instance = fields[0];
    *hostname = fields[1];
    *os = fields[2];
    *platform = fields[3];
    return VN2_QUEUE_PROCESS_SAMPLE;
}
