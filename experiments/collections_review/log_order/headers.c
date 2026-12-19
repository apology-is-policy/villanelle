/* Shared by Rust and Rails. One call either reads an in-memory header
 * or opens, reads and closes one segment in a prepared directory. */
#include "module.h"

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int root = -1;
static unsigned char versions[65536];
static uint64_t probes;

void prepare(uint32_t *ids, unsigned n, unsigned stride, unsigned order, const char *path) {
    if (n > 4096 || !stride || order > 2 || (n && (n - 1) * (uint64_t)stride + 1 >= sizeof versions))
        abort();
    if (strcmp(path, "-")) {
        root = open(path, O_RDONLY | O_DIRECTORY);
        if (root < 0)
            abort();
    }
    for (unsigned i = 0; i < n; i++) {
        unsigned id = 1 + stride * i;
        versions[id] = i % 7 == 0 ? 5 : 7;
        ids[order == 1 ? n - 1 - i : i] = id;
    }
    if (order == 2) {
        uint64_t state = 1729;
        for (unsigned i = n; i > 1; i--) {
            state = state * UINT64_C(6364136223846793005) + UINT64_C(1442695040888963407);
            unsigned j = (state >> 32) % i;
            uint32_t tmp = ids[i - 1];
            ids[i - 1] = ids[j];
            ids[j] = tmp;
        }
    }
}

uint64_t attempts(void) {
    return probes;
}

void finish(void) {
    if (root >= 0 && close(root))
        abort();
}

int32_t vn2_ext_header(uint32_t n, uint32_t *version) {
    probes++;
    if (n >= sizeof versions)
        return VN2_HEADER_FAILED;
    if (root < 0) {
        if (!versions[n])
            return VN2_HEADER_MISSING;
        *version = versions[n];
        return VN2_HEADER_FOUND;
    }
    char path[32];
    int written = snprintf(path, sizeof path, "binlog.%u", n);
    if (written <= 0 || (size_t)written >= sizeof path)
        abort();
    int fd = openat(root, path, O_RDONLY | O_CLOEXEC);
    if (fd < 0)
        return errno == ENOENT ? VN2_HEADER_MISSING : VN2_HEADER_FAILED;
    unsigned char bytes[4];
    ssize_t count = read(fd, bytes, sizeof bytes);
    if (close(fd) || count != 4 || bytes[1] || bytes[2] || bytes[3])
        return VN2_HEADER_FAILED;
    *version = bytes[0];
    return VN2_HEADER_FOUND;
}
