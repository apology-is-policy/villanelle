/* Exercise the public options on a real listener. Move the test
 * clock only on completed writes. A touch and an immediate release
 * add no record. Quit after deleting the delayed job. Two records go
 * to each of the first two files and the deletion to the third, which
 * leaves the others without a job. */
#include "expect.h"
#include "module.h"
#include "queue_clock.h"

#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <signal.h>
#include <string.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/un.h>
#include <unistd.h>

static int peer, file, writes, mask, closed, fail_once;
static const char *path, *directory;

static int64_t instant(void) {
    static const int64_t times[] = {
        900000000, 1000000000, 1049999999, 1050000000, 1100000000, 1149999999
    };
    CHECK(writes >= 0 && writes <= 5);
    return times[writes];
}

/* The scheduler and the service must see the same epoch. */
#define queue_wall_time() instant()
#include "wait.c"
#undef queue_wall_time

int32_t vn2_ext_queue_now(int64_t *out) {
    *out = instant();
    return VN2_QUEUE_NOW_AT;
}

#define vn2_ext_queue_writer_append store_bytes
#include "append.c"
#undef vn2_ext_queue_writer_append

int32_t vn2_ext_queue_writer_append(const void **handle, const vn2_slice *header,
                                    const vn2_slice *body, const vn2_slice *trailer) {
    int32_t code = store_bytes(handle, header, body, trailer);
    CHECK(code == VN2_QUEUE_WRITER_APPEND_WRITTEN);
    file = ((const struct writer *)*handle)->fd;
    CHECK(++writes <= 5);
    return code;
}

/* The first file still waits for a sync when the writer has left it. */
static int flush_closed(int fd, int bit) {
    char name[128];
    struct stat got, first;
    CHECK(snprintf(name, sizeof name, "%s/binlog.1", directory) > 0);
    CHECK(fstat(fd, &got) == 0 && stat(name, &first) == 0);
    CHECK(got.st_ino == first.st_ino && got.st_size == 184);
    CHECK(!(closed & bit));
    closed |= bit;
    return fsync(fd);
}

static int flush(int fd) {
    CHECK(writes > 0 && writes <= 5);
    int bit = 1 << (writes - 1);
    CHECK(!(mask & bit));
    if (fd != file)
        return flush_closed(fd, bit);
    mask |= bit;
    if (fail_once) {
        fail_once = 0;
        errno = EIO;
        return -1;
    }
    return fsync(fd);
}

#define fsync(fd) flush(fd)
#include "sync.c"
#undef fsync

static int announce(FILE *stream) {
    char text[64] = {0};
    CHECK(fflush(stream) == 0);
    CHECK(pread(fileno(stream), text, sizeof text - 1, 0) > 0);
    CHECK(peer == -1);
    if (path) {
        CHECK(!strcmp(text, "unix\n"));
        struct sockaddr_un addr = {0};
        addr.sun_family = AF_UNIX;
        CHECK(strlen(path) < sizeof addr.sun_path);
        memcpy(addr.sun_path, path, strlen(path) + 1);
        peer = socket(AF_UNIX, SOCK_STREAM, 0);
        CHECK(peer >= 0 && !connect(peer, (struct sockaddr *)&addr, sizeof addr));
    } else {
        unsigned port;
        char end;
        CHECK(sscanf(text, "127.0.0.1:%u%c", &port, &end) == 2 &&
              port && port <= UINT16_MAX && end == '\n');
        struct sockaddr_in addr = {0};
        addr.sin_family = AF_INET;
        addr.sin_port = htons((uint16_t)port);
        addr.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        peer = socket(AF_INET, SOCK_STREAM, 0);
        CHECK(peer >= 0 && !connect(peer, (struct sockaddr *)&addr, sizeof addr));
    }
    static const char commands[] =
        "put 1 0 3 3\r\nx\0y\r\nreserve-job 1\r\ntouch 1\r\nrelease 1 2 0\r\n"
        "reserve-job 1\r\nbury 1 3\r\nkick 1\r\nreserve-job 1\r\nrelease 1 4 5\r\n"
        "delete 1\r\ndelete 1\r\nquit\r\n";
    CHECK(write(peer, commands, sizeof commands - 1) == (ssize_t)sizeof commands - 1);
    return 0;
}

#define vn2_ext_queue_close retire
#include "connection.c"
#undef vn2_ext_queue_close

int32_t vn2_ext_queue_close(void *connection) {
    int32_t result = retire(connection);
    CHECK(raise(SIGTERM) == 0);
    return result;
}

#define main entry
#define fflush(stream) announce(stream)
#include "main.c"
#undef fflush
#undef main

static void run(int local, char *first, char *second, int expected, int left, int inject) {
    char root[] = "/tmp/vn2-queue-sync-XXXXXXXX";
    CHECK(mkdtemp(root));
    char address[128], filename[128];
    CHECK(snprintf(address, sizeof address, "-lunix:%s/socket", root) > 0);
    path = local ? address + strlen("-lunix:") : NULL;
    file = peer = -1;
    writes = mask = closed = 0;
    directory = root;
    fail_once = inject;
    char *args[] = {"queue", local ? address : "-p0", "-s184", "-b", root, first, second, NULL};
    FILE *out = tmpfile(), *err = tmpfile();
    CHECK(out && err);
    int save_out = dup(STDOUT_FILENO), save_err = dup(STDERR_FILENO);
    CHECK(save_out >= 0 && save_err >= 0);
    CHECK(dup2(fileno(out), STDOUT_FILENO) == STDOUT_FILENO);
    CHECK(dup2(fileno(err), STDERR_FILENO) == STDERR_FILENO);
    alarm(10);
    int status = entry(first ? (second ? 7 : 6) : 5, args);
    CHECK(!fflush(stdout) && !fflush(stderr));
    CHECK(dup2(save_out, STDOUT_FILENO) == STDOUT_FILENO);
    CHECK(dup2(save_err, STDERR_FILENO) == STDERR_FILENO);
    CHECK(!close(save_out) && !close(save_err));
    CHECK(!status && writes == 5);
    CHECK(mask == expected && closed == left);
    CHECK(fail_once == (inject && !expected));
    static const char replies[] =
        "INSERTED 1\r\nRESERVED 1 3\r\nx\0y\r\nTOUCHED\r\nRELEASED\r\n"
        "RESERVED 1 3\r\nx\0y\r\nBURIED\r\nKICKED 1\r\nRESERVED 1 3\r\nx\0y\r\n"
        "RELEASED\r\nDELETED\r\nNOT_FOUND\r\n";
    char got[sizeof replies];
    CHECK(recv(peer, got, sizeof got, MSG_WAITALL) == (ssize_t)sizeof replies - 1);
    CHECK(!memcmp(got, replies, sizeof replies - 1));
    CHECK(!close(peer));
    alarm(0);

    rewind(err);
    char line[256];
    if (inject && expected) {
        CHECK(fgets(line, sizeof line, err));
        CHECK(strstr(line, "syncing the log: ") == line && strstr(line, strerror(EIO)));
    }
    CHECK(fgets(line, sizeof line, err));
    CHECK(!strcmp(line, "stopped after 1 connections with 0 errors\n"));
    CHECK(fgetc(err) == EOF && feof(err));
    CHECK(!fclose(out) && !fclose(err));

    for (int i = 1; i <= 4; i++) {
        CHECK(snprintf(filename, sizeof filename, "%s/binlog.%d", root, i) > 0);
        CHECK(i == 3 ? !unlink(filename) : access(filename, F_OK) < 0 && errno == ENOENT);
    }
    CHECK(snprintf(filename, sizeof filename, "%s/lock", root) > 0);
    CHECK(!unlink(filename) && !rmdir(root));
}

int main(void) {
    for (int local = 0; local <= 1; local++) {
        for (int fail = 0; fail <= 1; fail++) {
            run(local, NULL, NULL, 13, 4, fail);
            run(local, "-f", "50", 13, 4, fail);
            run(local, "-f0", NULL, 31, 0, fail);
            run(local, "-f100", NULL, 9, 8, fail);
            run(local, "-F", NULL, 0, 0, fail);
            run(local, "-F", "-f0", 31, 0, fail);
            run(local, "-f0", "-F", 0, 0, fail);
            run(local, "-f9223372036854", NULL, 0, 0, fail);
        }
    }
    puts("32 listener runs checked the sync calls after five writes");
    return 0;
}
