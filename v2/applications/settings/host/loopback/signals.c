#define _POSIX_C_SOURCE 200809L
#include "signals.h"
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <unistd.h>

static volatile sig_atomic_t latched, wake_writer = -1;
static int wake_reader = -1;
static unsigned installs;
static struct sigaction former_int, former_term;

static void wake(int signum) {
    int saved = errno;
    if (latched) _exit(128 + signum);
    latched = 1;
    const char byte = 1;
    /* A full nonblocking pipe is already readable. */
    while (write((int)wake_writer, &byte, 1) < 0 && errno == EINTR) {}
    errno = saved;
}

static int configure_fd(int fd) {
    int flags = fcntl(fd, F_GETFL);
    if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0) return -1;
    flags = fcntl(fd, F_GETFD);
    return flags < 0 ? -1 : fcntl(fd, F_SETFD, flags | FD_CLOEXEC);
}

static int block_service_signals(sigset_t *old) {
    sigset_t blocked;
    sigemptyset(&blocked);
    sigaddset(&blocked, SIGINT);
    sigaddset(&blocked, SIGTERM);
    return sigprocmask(SIG_BLOCK, &blocked, old);
}

int loopback_signals_install(void) {
    if (wake_reader >= 0) { errno = EALREADY; return -1; }
    int fds[2];
    if (pipe(fds) < 0) return -1;
    sigset_t old;
    int saved;
    if (configure_fd(fds[0]) < 0 || configure_fd(fds[1]) < 0 || block_service_signals(&old) < 0) {
        saved = errno;
    } else {
        struct sigaction action = {0};
        action.sa_handler = wake;
        sigemptyset(&action.sa_mask);
        sigaddset(&action.sa_mask, SIGINT);
        sigaddset(&action.sa_mask, SIGTERM);
        if (sigaction(SIGINT, &action, &former_int) < 0) {
            saved = errno;
        } else if (sigaction(SIGTERM, &action, &former_term) < 0) {
            saved = errno;
            sigaction(SIGINT, &former_int, NULL);
        } else {
            latched = 0;
            wake_reader = fds[0];
            wake_writer = fds[1];
            installs++;
            return sigprocmask(SIG_SETMASK, &old, NULL);
        }
        sigprocmask(SIG_SETMASK, &old, NULL);
    }
    close(fds[0]);
    close(fds[1]);
    errno = saved;
    return -1;
}

int loopback_signals_restore(void) {
    if (wake_reader < 0) { errno = EINVAL; return -1; }
    sigset_t old;
    if (block_service_signals(&old) < 0) return -1;
    /* Both saved actions came from successful sigaction calls. Restore them
       before dropping either descriptor, so no handler can write a stale fd. */
    if (sigaction(SIGTERM, &former_term, NULL) < 0 || sigaction(SIGINT, &former_int, NULL) < 0) {
        int saved = errno;
        sigprocmask(SIG_SETMASK, &old, NULL);
        errno = saved;
        return -1;
    }
    close((int)wake_writer);
    close(wake_reader);
    wake_reader = -1;
    wake_writer = -1;
    latched = 0;
    return sigprocmask(SIG_SETMASK, &old, NULL);
}

int loopback_signals_cancelled(void) { return latched != 0; }
int loopback_signals_fd(void) { return wake_reader; }
unsigned loopback_signals_installs(void) { return installs; }
