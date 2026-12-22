#include "../../settings/host/loopback/signals.h"
#include "expect.h"
#include "module.h"
#include "queue_directory.h"
#include "queue_drain.h"

#include <errno.h>
#include <signal.h>
#include <string.h>
#include <unistd.h>

/* Fail only after the actual close or handler restoration. Keep the
 * listener, directory, file and both signal handlers real. */
static int fail, order;
enum { UNLISTEN = 1, UNLOCK = 2, DRAIN = 4, SIGNALS = 8 };

#define vn2_ext_queue_unlisten close_listener
#include "listener.c"
#undef vn2_ext_queue_unlisten

int32_t vn2_ext_queue_unlisten(void *socket) {
    order = 10 * order + 3;
    int32_t result = close_listener(socket);
    return fail & UNLISTEN ? VN2_QUEUE_UNLISTEN_FAILED : result;
}

static int acquire(const char *name) {
    order = 10 * order + 1;
    return queue_directory_open(name);
}

static int announce(FILE *stream) {
    int result = fflush(stream);
    order = 10 * order + 2;
    CHECK(raise(SIGTERM) == 0);
    return result;
}

static int finish(int step, int bit, int (*close_it)(void)) {
    order = 10 * order + step;
    int result = close_it();
    if (fail & bit) {
        errno = EIO;
        return -1;
    }
    return result;
}

#define main entry
#define fflush(stream) announce(stream)
#define queue_directory_open(path) acquire(path)
#define queue_directory_close() finish(4, UNLOCK, queue_directory_close)
#define queue_drain_restore() finish(5, DRAIN, queue_drain_restore)
#define loopback_signals_restore() finish(6, SIGNALS, loopback_signals_restore)
#include "main.c"
#undef loopback_signals_restore
#undef queue_drain_restore
#undef queue_directory_close
#undef queue_directory_open
#undef fflush
#undef main

static void expect(FILE *err, const char *reason) {
    char line[256];
    CHECK(fgets(line, sizeof line, err));
    if (strchr(reason, '\n')) {
        if (strcmp(line, reason))
            fprintf(stderr, "mask %d, order %d, expected %sreceived %s", fail, order, reason, line);
        CHECK(!strcmp(line, reason));
    } else
        CHECK(strstr(line, reason) == line);
}

enum stage { START, RECOVER, BIND, OPEN };

static void check(enum stage stage, int faults, int local) {
    char root[] = "/tmp/vn2-queue-entry-XXXXXXXX";
    CHECK(mkdtemp(root));
    char log[128], lock[128], address[128];
    CHECK(snprintf(log, sizeof log, "%s/binlog.1", root) > 0);
    CHECK(snprintf(lock, sizeof lock, "%s/lock", root) > 0);
    CHECK(snprintf(address, sizeof address, "-lunix:%s/socket", root) > 0);
    char *path = address + strlen("-lunix:");
    if (stage == RECOVER) {
        FILE *file = fopen(log, "wb");
        CHECK(file && fwrite("\x63\0\0\0", 1, 4, file) == 4 && !fclose(file));
    }
    if (stage == BIND) {
        FILE *occupied = fopen(path, "wb");
        CHECK(occupied && !fclose(occupied));
    }

    FILE *out = tmpfile(), *err = tmpfile();
    CHECK(out && err);
    int save_out = dup(STDOUT_FILENO), save_err = dup(STDERR_FILENO);
    CHECK(save_out >= 0 && save_err >= 0);
    CHECK(dup2(fileno(out), STDOUT_FILENO) == STDOUT_FILENO);
    CHECK(dup2(fileno(err), STDERR_FILENO) == STDERR_FILENO);
    char *args[] = {"queue", local ? address : "-p0", "-s128", "-b",
                    stage == OPEN ? log : root, NULL};
    fail = faults;
    order = 0;
    alarm(10);
    int status = entry(5, args);
    alarm(0);
    CHECK(fflush(stdout) == 0 && fflush(stderr) == 0);
    CHECK(dup2(save_out, STDOUT_FILENO) == STDOUT_FILENO);
    CHECK(dup2(save_err, STDERR_FILENO) == STDERR_FILENO);
    CHECK(!close(save_out) && !close(save_err));

    if (stage == START || stage == RECOVER) CHECK(!unlink(log));
    if (stage != OPEN) CHECK(!unlink(lock));
    if (stage == BIND) CHECK(!unlink(path));
    CHECK(!rmdir(root));
    CHECK(queue_directory_fd() < 0 && loopback_signals_fd() < 0);
    CHECK(order == (stage == START ? 123456 : stage == RECOVER ? 13456 :
                    stage == BIND ? 1456 : 156));
    CHECK(status == (stage != START || faults));
    rewind(out);
    rewind(err);
    if (stage == START) {
        char line[128];
        unsigned port;
        char end;
        CHECK(fgets(line, sizeof line, out));
        if (local)
            CHECK(!strcmp(line, "unix\n"));
        else
            CHECK(sscanf(line, "127.0.0.1:%u%c", &port, &end) == 2 &&
                  port && port <= UINT16_MAX && end == '\n');
    } else if (stage == RECOVER) {
        expect(err, "log recovery failed: binlog.1 has unsupported version 99\n");
    } else if (stage == BIND) {
        expect(err, "could not listen\n");
    } else {
        expect(err, "no such log directory\n");
    }
    CHECK(fgetc(out) == EOF && feof(out));
    if (faults & UNLISTEN) expect(err, "could not close listener\n");
    if (faults & UNLOCK) expect(err, "closing the log directory:");
    if (faults & DRAIN) expect(err, "restoring drain handler:");
    if (faults & SIGNALS) expect(err, "restoring signal handlers:");
    if (!status) expect(err, "stopped after 0 connections with 0 errors\n");
    CHECK(fgetc(err) == EOF && feof(err));
    CHECK(!fclose(out) && !fclose(err));
}

int main(void) {
    for (int local = 0; local < 2; local++) {
        for (int mask = 0; mask < 16; mask++) {
            check(START, mask, local);
            check(RECOVER, mask, local);
            if (!(mask & (UNLISTEN | UNLOCK))) check(OPEN, mask, local);
            if (local && !(mask & UNLISTEN)) check(BIND, mask, local);
        }
    }
    puts("80 queue entries kept the launch and cleanup results in order");
    return 0;
}
