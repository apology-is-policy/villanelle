#include "module.h"
#include "queue_directory.h"
#include "queue_writer.h"
#include "segment.h"

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <sys/stat.h>
#include <unistd.h>

static int sync_descriptor(int fd) {
    int result;
    do {
        result = fsync(fd);
    } while (result < 0 && errno == EINTR);
    return result;
}

/* Keep the write and the sync separate. Like the original server,
 * report a sync error without claiming that the append failed. */
int32_t vn2_ext_queue_writer_sync(const void **handle) {
    const struct writer *file = *handle;
    if (sync_descriptor(file->fd) < 0) {
        perror("syncing the log");
        return VN2_QUEUE_WRITER_SYNC_FAILED;
    }
    return VN2_QUEUE_WRITER_SYNC_SYNCED;
}

/* Not every system refuses to sync a pipe. */
static int ordinary(int fd) {
    struct stat status;
    if (fstat(fd, &status) < 0)
        return 0;
    if (!S_ISREG(status.st_mode)) {
        errno = EINVAL;
        return 0;
    }
    return 1;
}

/* A file that the writer has left. Its last records can still be in
 * memory, and a sync of the next file does not cover them. */
int32_t vn2_ext_queue_segment_sync(uint32_t number) {
    int root = queue_directory_fd();
    char path[QUEUE_SEGMENT_PATH], text[8 + QUEUE_SEGMENT_PATH];
    if (root < 0 || queue_segment_name(path, number) < 0)
        return VN2_QUEUE_SEGMENT_SYNC_FAILED;
    snprintf(text, sizeof text, "syncing %s", path);
    int fd = openat(root, path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK);
    int failed = fd < 0 || !ordinary(fd) || sync_descriptor(fd) < 0;
    if (failed)
        perror(text);
    if (fd >= 0)
        close(fd);
    return failed ? VN2_QUEUE_SEGMENT_SYNC_FAILED : VN2_QUEUE_SEGMENT_SYNC_SYNCED;
}

/* A new file is only safe with its name in the directory. */
int32_t vn2_ext_queue_directory_sync(void) {
    int root = queue_directory_fd();
    if (root < 0)
        return VN2_QUEUE_DIRECTORY_SYNC_FAILED;
    if (sync_descriptor(root) < 0) {
        perror("syncing the log directory");
        return VN2_QUEUE_DIRECTORY_SYNC_FAILED;
    }
    return VN2_QUEUE_DIRECTORY_SYNC_SYNCED;
}
