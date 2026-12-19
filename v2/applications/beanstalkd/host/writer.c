#include "module.h"
#include "queue_directory.h"
#include "segment.h"

#include <errno.h>
#include <fcntl.h>
#include <stdlib.h>
#include <unistd.h>

struct writer {
    int fd;
    uint32_t limit;
    uint32_t used;
};

static int write_all(int fd, const unsigned char *data, size_t count) {
    while (count) {
        ssize_t n = write(fd, data, count);
        if (n < 0 && errno == EINTR)
            continue;
        if (n <= 0)
            return -1;
        data += n;
        count -= (size_t)n;
    }
    return 0;
}

/* Reserve whole blocks before accepting the file. A sparse extension
 * would defer the need for space until the jobs are written. */
static int prepare(int fd, uint32_t limit, const vn2_slice *header) {
    static const unsigned char zero[4096] = {0};
    for (uint32_t i = 0; i < limit; i += sizeof zero)
        if (write_all(fd, zero, sizeof zero) < 0)
            return -1;
    if (lseek(fd, 0, SEEK_SET) < 0)
        return -1;
    return write_all(fd, header->data, header->len);
}

int32_t vn2_ext_queue_writer_create(uint32_t number, uint32_t limit, const vn2_slice *header,
                                    void **out) {
    int root = queue_directory_fd();
    char path[QUEUE_SEGMENT_PATH];
    if (root < 0 || !number || queue_segment_name(path, number) < 0 ||
        limit < 4 || limit > 2147479552 || header->len != 4)
        return VN2_QUEUE_WRITER_CREATE_FAILED;
    struct writer *file = malloc(sizeof *file);
    if (!file)
        return VN2_QUEUE_WRITER_CREATE_FAILED;
    int fd = openat(root, path, O_WRONLY | O_CREAT | O_EXCL | O_CLOEXEC | O_NOFOLLOW, 0400);
    if (fd < 0) {
        int exists = errno == EEXIST;
        free(file);
        return exists ? VN2_QUEUE_WRITER_CREATE_EXISTS : VN2_QUEUE_WRITER_CREATE_FAILED;
    }
    if (prepare(fd, limit, header) < 0) {
        close(fd);
        unlinkat(root, path, 0);
        free(file);
        return VN2_QUEUE_WRITER_CREATE_FAILED;
    }
    *file = (struct writer){fd, limit, 4};
    *out = file;
    return VN2_QUEUE_WRITER_CREATE_CREATED;
}

int32_t vn2_ext_queue_writer_close(void *handle, uint8_t trim) {
    struct writer *file = handle;
    int failed = trim && ftruncate(file->fd, file->used) < 0;
    if (close(file->fd) < 0)
        failed = 1;
    free(file);
    return failed ? VN2_QUEUE_WRITER_CLOSE_FAILED : VN2_QUEUE_WRITER_CLOSE_CLOSED;
}

void vn2_release_queue_writer(void *handle) {
    (void)vn2_ext_queue_writer_close(handle, 0);
}
