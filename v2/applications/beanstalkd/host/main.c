#include "../../settings/host/loopback/signals.h"
#include "module.h"
#include "queue_directory.h"
#include "queue_drain.h"
#include "queue_heap.h"
#include "queue_process.h"

#include <errno.h>
#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int output_failed;

void vn2_builtin_emit(const struct vn2_string *text) {
    if (fwrite(text->data, 1, text->len, stdout) != text->len ||
        putchar('\n') == EOF || fflush(stdout) == EOF)
        output_failed = 1;
}

uint8_t vn2_should_cancel_root(uint64_t turn) {
    (void)turn;
    return output_failed || loopback_signals_cancelled();
}

uint64_t vn2_pick_turn(uint64_t count) {
    (void)count;
    return 0;
}

static int decimal(const char *text, uint64_t limit, uint64_t *out) {
    if (!*text)
        return 0;
    uint64_t n = 0;
    for (; *text; text++) {
        unsigned digit = (unsigned char)*text - '0';
        if (digit > 9 || n > (limit - digit) / 10)
            return 0;
        n = n * 10 + digit;
    }
    *out = n;
    return 1;
}

static int usage(FILE *stream, int status) {
    fputs("usage: queue [-l 127.0.0.1|unix:path] [-p port] [-z max-job-bytes]"
          " [-b directory] [-s file-bytes] [-f milliseconds | -F]\n", stream);
    return status;
}

static void report_recovery(const vn2_variant_log_ready__problem *cause, uint8_t closed) {
    vn2_string message;
    if (vn2_call_explain(cause, &message) == VN2_EXPLAIN_MESSAGE) {
        fputs("log recovery failed: ", stderr);
        fwrite(message.data, 1, message.len, stderr);
        fputc('\n', stderr);
        if (message.cap)
            free((void *)message.data);
    } else {
        fputs("log recovery failed\n", stderr);
    }
    if (!closed)
        fputs("could not close listener\n", stderr);
}

/* A cleanup failure must not hide an earlier error. Report what the
 * listener returned before closing the directory and restoring signals. */
static int report_listener(int32_t result, const vn2_variant_log_ready__problem *cause,
                           uint8_t closed) {
    if (output_failed)
        fputs("could not announce listener\n", stderr);
    switch (result) {
    case VN2_START_STOPPED:
        return output_failed;
    case VN2_START_TIMED_RECOVERY_FAILED:
        report_recovery(cause, closed);
        break;
    case VN2_START_TIMED_INVALID_INTERVAL:
        fputs("invalid log sync interval\n", stderr);
        break;
    case VN2_START_LISTEN_FAILED:
        fputs("could not listen\n", stderr);
        break;
    case VN2_START_SERVICE_FAILED:
        fputs("service failed\n", stderr);
        break;
    case VN2_START_CLOSE_FAILED:
        fputs("could not close listener\n", stderr);
        break;
    default:
        fputs("server stopped unexpectedly\n", stderr);
        break;
    }
    return 1;
}

static int lock_directory(const char *directory) {
    if (queue_directory_open(directory) == 0)
        return 0;
    if (errno == ENOENT || errno == ENOTDIR)
        fputs("no such log directory\n", stderr);
    else if (errno == EAGAIN || errno == EACCES)
        fputs("could not get exclusive access to the log directory\n", stderr);
    else
        perror("opening or locking the log directory");
    return -1;
}

#define DEFAULT_FILE_SIZE 10485760

int main(int argc, char **argv) {
    uint64_t port = 11300, limit = 65535, size = DEFAULT_FILE_SIZE;
    int64_t sync_ms = 50;
    const char *path = NULL, *directory = NULL;
    for (int i = 1; i < argc; i++) {
        const char *arg = argv[i];
        if (!strcmp(arg, "-h"))
            return usage(stdout, 0);
        if (arg[0] != '-' || !arg[1])
            return usage(stderr, 2);
        if (!strcmp(arg, "-F")) {
            sync_ms = -1;
            continue;
        }
        const char *value = arg[2] ? arg + 2 : argv[++i];
        if (!value)
            return usage(stderr, 2);
        switch (arg[1]) {
        case 'l':
            if (!strcmp(value, "127.0.0.1"))
                path = NULL;
            else if (!strncmp(value, "unix:", 5) && value[5])
                path = value + 5;
            else
                return usage(stderr, 2);
            break;
        case 'b':
            if (!*value)
                return usage(stderr, 2);
            directory = value;
            break;
        case 's':
            if (!decimal(value, 2147479552, &size) || size < 4)
                return usage(stderr, 2);
            break;
        case 'f': {
            uint64_t ms;
            if (!decimal(value, INT64_MAX / 1000000, &ms))
                return usage(stderr, 2);
            sync_ms = (int64_t)ms;
            break;
        }
        case 'p':
            if (!decimal(value, UINT16_MAX, &port))
                return usage(stderr, 2);
            break;
        case 'z':
            if (!decimal(value, UINT64_MAX, &limit))
                return usage(stderr, 2);
            break;
        default:
            return usage(stderr, 2);
        }
    }

    queue_heap_start();
    if (queue_process_start() < 0) {
        fputs("could not initialize process statistics\n", stderr);
        return 1;
    }

    /* A reader can also close the pipe carrying the announcement. */
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR || loopback_signals_install() < 0) {
        perror("installing signal handlers");
        return 1;
    }
    if (queue_drain_install() < 0) {
        perror("installing drain handler");
        if (loopback_signals_restore() < 0)
            perror("restoring signal handlers");
        return 1;
    }
    uint64_t clients, errors;
    _Static_assert(VN2_START_STOPPED == VN2_START_LOCAL_STOPPED &&
                   VN2_START_LISTEN_FAILED == VN2_START_LOCAL_LISTEN_FAILED &&
                   VN2_START_SERVICE_FAILED == VN2_START_LOCAL_SERVICE_FAILED &&
                   VN2_START_CLOSE_FAILED == VN2_START_LOCAL_CLOSE_FAILED,
                   "both entry points must report the same outcomes");
    _Static_assert(VN2_START_TIMED_STOPPED == VN2_START_STOPPED &&
                   VN2_START_TIMED_LISTEN_FAILED == VN2_START_LISTEN_FAILED &&
                   VN2_START_TIMED_SERVICE_FAILED == VN2_START_SERVICE_FAILED &&
                   VN2_START_TIMED_CLOSE_FAILED == VN2_START_CLOSE_FAILED &&
                   VN2_START_LOCAL_TIMED_STOPPED == VN2_START_STOPPED &&
                   VN2_START_LOCAL_TIMED_LISTEN_FAILED == VN2_START_LISTEN_FAILED &&
                   VN2_START_LOCAL_TIMED_SERVICE_FAILED == VN2_START_SERVICE_FAILED &&
                   VN2_START_LOCAL_TIMED_CLOSE_FAILED == VN2_START_CLOSE_FAILED &&
                   VN2_START_LOCAL_TIMED_RECOVERY_FAILED == VN2_START_TIMED_RECOVERY_FAILED,
                   "both timed listeners must return the same outcomes");
    _Static_assert(VN2_START_LOCAL_TIMED_INVALID_INTERVAL == VN2_START_TIMED_INVALID_INTERVAL,
                   "both listeners check the sync interval");
    int failed = 0;
    vn2_variant_log_ready__problem cause;
    uint8_t closed = 0;
    if (directory && lock_directory(directory) < 0) {
        failed = 1;
    } else {
        int32_t result;
        uint8_t disk = directory != NULL;
        int configured = disk || size != DEFAULT_FILE_SIZE;
        if (path) {
            vn2_slice name = {path, strlen(path)};
            result = configured
                ? vn2_call_start_local_timed(&name, limit, disk, (uint32_t)size, sync_ms,
                                             &clients, &errors, &cause, &closed)
                : vn2_call_start_local(&name, limit, &clients, &errors);
        } else {
            result = configured
                ? vn2_call_start_timed((uint16_t)port, limit, disk, (uint32_t)size, sync_ms,
                                       &clients, &errors, &cause, &closed)
                : vn2_call_start((uint16_t)port, limit, &clients, &errors);
        }
        failed = report_listener(result, &cause, closed);
        if (disk && queue_directory_close() < 0) {
            perror("closing the log directory");
            failed = 1;
        }
    }
    if (queue_drain_restore() < 0) {
        perror("restoring drain handler");
        failed = 1;
    }
    if (loopback_signals_restore() < 0) {
        perror("restoring signal handlers");
        failed = 1;
    }
    if (failed)
        return 1;
    fprintf(stderr, "stopped after %" PRIu64 " connections with %" PRIu64 " errors\n",
            clients, errors);
    return 0;
}
