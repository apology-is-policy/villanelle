#include "../../settings/host/loopback/signals.h"
#include "module.h"
#include "queue_drain.h"
#include "queue_process.h"

#include <inttypes.h>
#include <signal.h>
#include <stdio.h>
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
    fputs("usage: queue [-l 127.0.0.1|unix:path] [-p port] [-z max-job-bytes]\n", stream);
    return status;
}

int main(int argc, char **argv) {
    uint64_t port = 11300, limit = 65535;
    const char *path = NULL;
    for (int i = 1; i < argc; i++) {
        const char *arg = argv[i];
        if (!strcmp(arg, "-h"))
            return usage(stdout, 0);
        if (arg[0] != '-' || !arg[1])
            return usage(stderr, 2);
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
    int32_t result;
    if (path) {
        vn2_slice name = {path, strlen(path)};
        result = vn2_call_start_local(&name, limit, &clients, &errors);
    } else {
        result = vn2_call_start((uint16_t)port, limit, &clients, &errors);
    }
    int failed = 0;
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
    if (output_failed) {
        fputs("could not announce listener\n", stderr);
        return 1;
    }
    switch (result) {
    case VN2_START_STOPPED:
        fprintf(stderr, "stopped after %" PRIu64 " connections with %" PRIu64 " errors\n",
                clients, errors);
        return 0;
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
