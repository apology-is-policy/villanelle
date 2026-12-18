#include "module.h"
#include "queue_drain.h"

#include <signal.h>

static volatile sig_atomic_t draining;
static int installed;
static struct sigaction previous;

static void enter_drain(int number) {
    (void)number;
    draining = 1;
}

int queue_drain_install(void) {
    if (installed)
        return 0;
    struct sigaction action = {0};
    action.sa_handler = enter_drain;
    action.sa_flags = SA_RESTART;
    /* A signal can run before sigaction returns. */
    draining = 0;
    if (sigemptyset(&action.sa_mask) < 0 || sigaction(SIGUSR1, &action, &previous) < 0)
        return -1;
    installed = 1;
    return 0;
}

int queue_drain_restore(void) {
    if (!installed)
        return 0;
    if (sigaction(SIGUSR1, &previous, NULL) < 0)
        return -1;
    installed = 0;
    return 0;
}

int32_t vn2_ext_queue_drain(void) {
    return draining ? VN2_QUEUE_DRAIN_DRAINING : VN2_QUEUE_DRAIN_ACCEPTING;
}
