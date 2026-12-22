#include "module.h"
#include "queue_directory.h"
#include "segment.h"

#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

/* The server holds the directory lock for the whole replay and run.
 * As for reading, require exclusive use of the directory and reject
 * links. Never open a second descriptor for the lock file. */
int32_t vn2_ext_queue_retire(uint32_t number, uint32_t keep) {
    int root = queue_directory_fd();
    char path[QUEUE_SEGMENT_PATH];
    if (root < 0 || keep > INT32_MAX || number >= keep ||
        queue_segment_name(path, number) < 0)
        return VN2_QUEUE_RETIRE_FAILED;
    struct stat status;
    if (fstatat(root, path, &status, AT_SYMLINK_NOFOLLOW) < 0 ||
        !S_ISREG(status.st_mode) || status.st_nlink != 1)
        return VN2_QUEUE_RETIRE_FAILED;
    if (unlinkat(root, path, 0) < 0)
        return VN2_QUEUE_RETIRE_FAILED;
    return VN2_QUEUE_RETIRE_REMOVED;
}
