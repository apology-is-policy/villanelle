/* A C host of the program of `a_program_that_is_refused_storage_traps_rb17`
 * (`backend_slice2.rs`) whose allocator refuses one request of the module
 * (review finding RB17): the one that the first argument numbers, counting
 * from 0, or none without an argument. Compiled code asks whether it was
 * given storage, and a program that is refused it ends as its system ends a
 * process ([E-Exhaust]): it traps. The host takes the trap, says so and
 * exits with 86, so that no report of a crash is written. Without a refusal
 * it prints how many requests the module made. The host's own vectors are
 * its storage and are not counted. */
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <unistd.h>
#include "refused.h"

static long refuse = -1, asked = 0;

void *t_malloc(uint64_t n) {
    if (asked++ == refuse) return NULL;
    return malloc(n);
}
void *t_realloc(void *old, uint64_t n) {
    if (asked++ == refuse) return NULL;
    return realloc(old, n);
}
void t_free(void *p) { free(p); }

static void trapped(int sig) {
    (void)sig;
    static const char said[] = "trapped\n";
    write(1, said, sizeof said - 1);
    _exit(86);
}

/* A vector of the values first, first + 1, ... with a buffer of its own. */
static vn2_vec own(uint32_t n, uint32_t first) {
    if (n == 0) return (vn2_vec){NULL, 0, 0};
    uint32_t *d = malloc(n * sizeof(uint32_t));
    for (uint32_t i = 0; i < n; i++) d[i] = first + i;
    return (vn2_vec){d, n, n};
}
static uint32_t fixed[3] = {1, 2, 3};
/* A static vector: capacity 0, storage that the host keeps. */
static vn2_vec fixed_vector(uint32_t n) { return (vn2_vec){fixed, n, 0}; }

static void show(const char *what, int32_t tag, const vn2_vec *v) {
    const uint32_t *d = v->data;
    printf("%s: %d [", what, tag);
    for (uint64_t i = 0; i < v->len; i++) printf(i ? ", %u" : "%u", d[i]);
    printf("]\n");
    free(vn2_vec_storage(v, sizeof(uint32_t)));
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IONBF, 0);
    signal(SIGTRAP, trapped);
    signal(SIGILL, trapped);
    if (argc > 1) refuse = atol(argv[1]);
    vn2_vec v, other, more = {0};
    int32_t tag;
    /* `push`: onto a full buffer (realloc), onto an empty vector and onto a
     * static one (a buffer of its own: malloc). */
    v = own(2, 1);
    tag = vn2_call_grow(&v, 9, &more);
    show("grow own", tag, &more);
    v = own(0, 1);
    tag = vn2_call_grow(&v, 9, &more);
    show("grow empty", tag, &more);
    v = fixed_vector(2);
    tag = vn2_call_grow(&v, 9, &more);
    show("grow static", tag, &more);
    /* `append`: onto a full buffer (realloc) and onto a static vector
     * (malloc). */
    v = own(2, 1), other = own(2, 7);
    tag = vn2_call_extend(&v, &other, &more);
    show("extend own", tag, &more);
    v = fixed_vector(2), other = own(2, 7);
    tag = vn2_call_extend(&v, &other, &more);
    show("extend static", tag, &more);
    /* `take` of a static vector copies it into a buffer of its own. */
    v = fixed_vector(3);
    uint32_t head = 0;
    vn2_vec tail = {0};
    tag = vn2_call_rest(&v, &head, &tail);
    printf("rest static: head %u, ", head);
    show("tail", tag, &tail);
    printf("fixed %u %u %u\n", fixed[0], fixed[1], fixed[2]);
    printf("asked %ld\n", asked);
    return 0;
}
