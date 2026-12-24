#include "../../settings/host/loopback/signals.h"
#include "expect.h"
#include "queue_drain.h"
#include "queue_heap.h"
#include "queue_process.h"

#include <errno.h>
#include <signal.h>
#include <string.h>
#include <unistd.h>

/* Fail selected calls before they touch the real handler state. All
 * other calls run normally, including the compiled listener. */
static int failures, sequence, heap_starts;

static int attempt(int step, int (*run)(void)) {
    sequence = 10 * sequence + step;
    if (failures & (1 << step)) {
        errno = EIO;
        return -1;
    }
    return run();
}

static int stop_after_announcement(FILE *stream) {
    int status = fflush(stream);
    sequence = 10 * sequence + 4;
    CHECK(raise(SIGTERM) == 0);
    return status;
}

#define main entry
#define fflush(stream) stop_after_announcement(stream)
/* The heap is set up once, before anything can fail. */
#define queue_heap_start() (void)(heap_starts += sequence == 0)
#define queue_process_start() attempt(1, queue_process_start)
#define loopback_signals_install() attempt(2, loopback_signals_install)
#define queue_drain_install() attempt(3, queue_drain_install)
#define queue_drain_restore() attempt(5, queue_drain_restore)
#define loopback_signals_restore() attempt(6, loopback_signals_restore)
#include "main.c"
#undef loopback_signals_restore
#undef queue_drain_restore
#undef queue_drain_install
#undef loopback_signals_install
#undef queue_process_start
#undef queue_heap_start
#undef fflush
#undef main

static void check_entry(int mask, int expected, const char *reason, const char *also) {
    FILE *out = tmpfile(), *err = tmpfile();
    CHECK(out && err);
    int save_out = dup(STDOUT_FILENO), save_err = dup(STDERR_FILENO);
    CHECK(save_out >= 0 && save_err >= 0);
    CHECK(dup2(fileno(out), STDOUT_FILENO) == STDOUT_FILENO);
    CHECK(dup2(fileno(err), STDERR_FILENO) == STDERR_FILENO);

    char *args[] = {"queue", "-p0", NULL};
    failures = mask;
    sequence = heap_starts = 0;
    alarm(10);
    int status = entry(2, args);
    alarm(0);
    CHECK(fflush(stdout) == 0 && fflush(stderr) == 0);
    CHECK(dup2(save_out, STDOUT_FILENO) == STDOUT_FILENO);
    CHECK(dup2(save_err, STDERR_FILENO) == STDERR_FILENO);
    CHECK(close(save_out) == 0 && close(save_err) == 0);

    CHECK(sequence == expected);
    CHECK(heap_starts == 1);
    CHECK(status == (mask ? 1 : 0));
    rewind(out);
    rewind(err);
    char line[256];
    if (expected == 123456) {
        unsigned port;
        char end;
        CHECK(fgets(line, sizeof line, out));
        CHECK(sscanf(line, "127.0.0.1:%u%c", &port, &end) == 2);
        CHECK(port && port <= UINT16_MAX && end == '\n');
    }
    CHECK(fgetc(out) == EOF && feof(out));
    CHECK(fgets(line, sizeof line, err) && strstr(line, reason) == line);
    if (also)
        CHECK(fgets(line, sizeof line, err) && strstr(line, also) == line);
    CHECK(fgetc(err) == EOF && feof(err));
    CHECK(fclose(out) == 0 && fclose(err) == 0);

    /* A real process would exit here. Undo any injected failure so the
     * next case starts without the previous case's signal handlers. */
    CHECK((loopback_signals_fd() >= 0) == ((mask & (1 << 6)) != 0));
    if (mask & (1 << 5))
        CHECK(queue_drain_restore() == 0);
    if (mask & (1 << 6))
        CHECK(loopback_signals_restore() == 0);
}

int main(void) {
    check_entry(1 << 1, 1, "could not initialize process statistics\n", NULL);
    check_entry(1 << 2, 12, "installing signal handlers:", NULL);
    check_entry(1 << 3, 1236, "installing drain handler:", NULL);
    check_entry((1 << 3) | (1 << 6), 1236, "installing drain handler:",
                "restoring signal handlers:");
    check_entry(1 << 5, 123456, "restoring drain handler:", NULL);
    check_entry(1 << 6, 123456, "restoring signal handlers:", NULL);
    check_entry((1 << 5) | (1 << 6), 123456, "restoring drain handler:",
                "restoring signal handlers:");
    check_entry(0, 123456, "stopped after 0 connections with 0 errors\n", NULL);
    puts("seven failed entries and a clean start and stop");
    return 0;
}
