#include "expect.h"
#include "module.h"
#include "../../../applications/settings/host/loopback/signals.h"

#include <errno.h>
#include <signal.h>

static int fail_empty, fail_action, on_install, actions;
static volatile sig_atomic_t former;

static void mark(int number) {
    (void)number;
    former = 1;
}

static int empty(sigset_t *mask) {
    if (fail_empty) {
        errno = EINVAL;
        return -1;
    }
    return sigemptyset(mask);
}

static int replace(int number, const struct sigaction *action, struct sigaction *old) {
    CHECK(number == SIGUSR1);
    actions++;
    if (fail_action) {
        errno = EINVAL;
        return -1;
    }
    if (old) {
        CHECK(action->sa_flags & SA_RESTART);
        CHECK(sigismember(&action->sa_mask, SIGINT) == 0);
        CHECK(sigismember(&action->sa_mask, SIGTERM) == 0);
    }
    int result = sigaction(number, action, old);
    if (!result && old && on_install)
        CHECK(raise(SIGUSR1) == 0);
    return result;
}

#undef sigemptyset
#define sigemptyset(mask) empty(mask)
#define sigaction(...) replace(__VA_ARGS__)
#include "drain.c"
#undef sigaction
#undef sigemptyset

static void read_mode(uint8_t wanted) {
    uint8_t mode = 99;
    CHECK(vn2_call_read(&mode) == VN2_READ_CURRENT);
    CHECK(mode == wanted);
    CHECK(!former);
}

int main(void) {
    struct sigaction saved, action = {0};
    action.sa_handler = mark;
    CHECK(empty(&action.sa_mask) == 0);
    CHECK(sigaction(SIGUSR1, &action, &saved) == 0);
    CHECK(loopback_signals_install() == 0);
    CHECK(queue_drain_restore() == 0 && actions == 0);

    fail_empty = 1;
    CHECK(queue_drain_install() == -1 && errno == EINVAL && actions == 0);
    fail_empty = 0;
    fail_action = 1;
    CHECK(queue_drain_install() == -1 && errno == EINVAL && actions == 1);
    CHECK(raise(SIGUSR1) == 0 && former);
    former = 0;
    fail_action = 0;
    CHECK(queue_drain_install() == 0 && actions == 2);
    read_mode(0);
    CHECK(raise(SIGUSR1) == 0);
    read_mode(1);
    CHECK(queue_drain_install() == 0 && actions == 2);
    read_mode(1);
    CHECK(raise(SIGUSR1) == 0);
    read_mode(1);
    CHECK(!loopback_signals_cancelled());

    fail_action = 1;
    CHECK(queue_drain_restore() == -1 && errno == EINVAL && actions == 3);
    CHECK(raise(SIGUSR1) == 0);
    read_mode(1);
    fail_action = 0;
    CHECK(queue_drain_restore() == 0 && actions == 4);
    CHECK(queue_drain_restore() == 0 && actions == 4);
    CHECK(raise(SIGUSR1) == 0 && former);
    former = 0;

    on_install = 1;
    CHECK(queue_drain_install() == 0 && actions == 5);
    read_mode(1);
    CHECK(queue_drain_restore() == 0 && actions == 6);
    on_install = 0;
    for (int i = 0; i < 2; i++) {
        CHECK(queue_drain_install() == 0);
        read_mode(0);
        CHECK(raise(i ? SIGINT : SIGTERM) == 0 && loopback_signals_cancelled());
        read_mode(0);
        CHECK(raise(SIGUSR1) == 0 && loopback_signals_cancelled());
        read_mode(1);
        CHECK(queue_drain_restore() == 0);
        CHECK(loopback_signals_restore() == 0);
        if (!i)
            CHECK(loopback_signals_install() == 0);
    }
    CHECK(raise(SIGUSR1) == 0 && former);
    CHECK(sigaction(SIGUSR1, &saved, NULL) == 0);
    puts("drain at install, two shutdown signals and three handler failures");
    return 0;
}
