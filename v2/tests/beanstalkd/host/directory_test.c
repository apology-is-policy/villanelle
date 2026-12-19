#include "expect.h"
#include "queue_directory.h"

#include <errno.h>
#include <fcntl.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static int live, retirements, fail_close, fail_stat;
static char scratch[] = "/tmp/vn2-queue-dir-XXXXXXXX";
static char path[128], other[128];

static int opened(int fd) {
    if (fd >= 0) {
        CHECK(fcntl(fd, F_GETFD) == FD_CLOEXEC);
        live++;
    }
    return fd;
}

static int open_dir(const char *name, int flags) {
    CHECK(flags & O_DIRECTORY);
    return opened(open(name, flags));
}

static int open_lock(int dir, const char *name, int flags, mode_t mode) {
    CHECK(!strcmp(name, "lock") && mode == 0600);
    CHECK((flags & O_ACCMODE) == O_WRONLY && (flags & O_NONBLOCK));
    CHECK(!(flags & O_TRUNC));
    return opened(openat(dir, name, flags, mode));
}

static int describe(int fd, struct stat *status) {
    if (fail_stat) {
        errno = EIO;
        return -1;
    }
    return fstat(fd, status);
}

static int retire(int fd) {
    CHECK(live > 0 && close(fd) == 0);
    live--;
    errno = EINTR;
    return ++retirements == fail_close ? -1 : 0;
}

#define open open_dir
#define openat open_lock
#define fstat describe
#define close retire
#include "directory.c"
#undef close
#undef fstat
#undef openat
#undef open

static void cleanup(void) {
    unlink(other);
    unlink(path);
    rmdir(scratch);
}

/* The peer uses the whole-file write lock from walg.c directly.
 * A child does not inherit the parent's record locks. */
static void peer(int channel, int held) {
    int fd = open(path, O_WRONLY);
    if (fd < 0)
        _exit(1);
    struct flock range = {.l_type = F_WRLCK, .l_whence = SEEK_SET};
    if (fcntl(fd, F_GETLK, &range) < 0)
        _exit(2);
    if (held) {
        if (range.l_type != F_WRLCK || range.l_start || range.l_len ||
            range.l_pid != getppid())
            _exit(3);
    } else if (range.l_type != F_UNLCK) {
        _exit(4);
    }
    struct flock request = {.l_type = F_WRLCK, .l_whence = SEEK_SET};
    int result = fcntl(fd, F_SETLK, &request);
    if (held ? result != -1 || (errno != EACCES && errno != EAGAIN) : result != 0)
        _exit(5);
    char byte;
    if (write(channel, "x", 1) != 1 || read(channel, &byte, 1) != 1)
        _exit(6);
    _exit(0);
}

static void contend(int held) {
    int pair[2];
    CHECK(socketpair(AF_UNIX, SOCK_STREAM, 0, pair) == 0);
    pid_t pid = fork();
    CHECK(pid >= 0);
    if (!pid) {
        close(pair[0]);
        peer(pair[1], held);
    }
    close(pair[1]);
    char byte;
    CHECK(read(pair[0], &byte, 1) == 1 && byte == 'x');
    if (!held) {
        CHECK(queue_directory_open(scratch) < 0 && (errno == EACCES || errno == EAGAIN));
        CHECK(live == 0 && queue_directory_fd() < 0);
    }
    CHECK(write(pair[0], "y", 1) == 1);
    int status;
    CHECK(waitpid(pid, &status, 0) == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0);
    close(pair[0]);
}

int main(void) {
    alarm(10);
    CHECK(mkdtemp(scratch));
    snprintf(path, sizeof path, "%s/lock", scratch);
    snprintf(other, sizeof other, "%s/binlog.1", scratch);
    CHECK(atexit(cleanup) == 0);
    CHECK(queue_directory_close() == 0 && queue_directory_fd() == -1);
    CHECK(queue_directory_open(other) == -1 && errno == ENOENT && live == 0);
    int file = open(other, O_WRONLY | O_CREAT | O_EXCL, 0600);
    CHECK(file >= 0 && write(file, "kept", 4) == 4 && close(file) == 0);
    CHECK(queue_directory_open(other) == -1 && errno == ENOTDIR && live == 0);
    CHECK(symlink(other, path) == 0);
    CHECK(queue_directory_open(scratch) == -1 && live == 0);
    CHECK(unlink(path) == 0 && link(other, path) == 0);
    CHECK(queue_directory_open(scratch) == -1 && errno == EINVAL && live == 0);
    CHECK(unlink(path) == 0 && mkfifo(path, 0600) == 0);
    int fifo = open(path, O_RDONLY | O_NONBLOCK);
    CHECK(fifo >= 0 && queue_directory_open(scratch) == -1 && errno == EINVAL && live == 0);
    CHECK(close(fifo) == 0 && unlink(path) == 0);
    fail_stat = 1;
    CHECK(queue_directory_open(scratch) == -1 && errno == EIO && live == 0);
    fail_stat = 0;
    for (int fault = 0; fault <= 2; fault++) {
        CHECK(queue_directory_open(scratch) == 0 && live == 2);
        int root = queue_directory_fd();
        struct stat st;
        CHECK(root >= 0 && fstatat(root, "binlog.1", &st, 0) == 0 && st.st_size == 4);
        CHECK(queue_directory_open(scratch) == -1 && errno == EBUSY);
        CHECK(root == queue_directory_fd() && live == 2);
        contend(1);
        retirements = 0;
        fail_close = fault;
        CHECK(queue_directory_close() == (fault ? -1 : 0));
        CHECK(queue_directory_close() == 0 && queue_directory_fd() == -1);
        CHECK(live == 0 && retirements == 2);
        contend(0);
    }
    puts("two writers take turns, failed opens and both close errors release their descriptors");
}
