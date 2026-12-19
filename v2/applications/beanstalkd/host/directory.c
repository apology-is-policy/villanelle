#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <sys/stat.h>
#include <unistd.h>

static int directory_fd = -1;
static int lock_fd = -1;

int queue_directory_open(const char *path) {
    /* Closing ANY descriptor for the lock file drops our process's
     * record lock. Refuse a second start before opening the file. */
    if (directory_fd >= 0) {
        errno = EBUSY;
        return -1;
    }
    int dir = open(path, O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    if (dir < 0)
        return -1;
    int fd = openat(dir, "lock", O_WRONLY | O_CREAT | O_CLOEXEC | O_NOFOLLOW | O_NONBLOCK, 0600);
    if (fd < 0)
        goto failed;
    struct stat status;
    if (fstat(fd, &status) < 0)
        goto failed;
    if (!S_ISREG(status.st_mode) || status.st_nlink != 1) {
        errno = EINVAL;
        goto failed;
    }
    struct flock whole = {.l_type = F_WRLCK, .l_whence = SEEK_SET};
    if (fcntl(fd, F_SETLK, &whole) < 0)
        goto failed;
    directory_fd = dir;
    lock_fd = fd;
    return 0;

failed:
    {
        int cause = errno;
        if (fd >= 0)
            close(fd);
        close(dir);
        errno = cause;
        return -1;
    }
}

int queue_directory_fd(void) {
    return directory_fd;
}

int queue_directory_close(void) {
    if (directory_fd < 0)
        return 0;
    int result = close(directory_fd);
    if (close(lock_fd) < 0)
        result = -1;
    directory_fd = lock_fd = -1;
    return result;
}
