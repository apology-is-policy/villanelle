#include "module.h"
#include "queue_writer.h"

#include <errno.h>
#include <stdio.h>
#include <unistd.h>

/* Keep the write and the sync separate. Like the original server,
 * report a sync error without claiming that the append failed. */
int32_t vn2_ext_queue_writer_sync(const void **handle) {
    const struct writer *file = *handle;
    int result;
    do {
        result = fsync(file->fd);
    } while (result < 0 && errno == EINTR);
    if (result < 0) {
        perror("syncing the log");
        return VN2_QUEUE_WRITER_SYNC_FAILED;
    }
    return VN2_QUEUE_WRITER_SYNC_SYNCED;
}
