/* Compile against the retry client's generated C header. */
#ifdef __APPLE__
#define _DARWIN_C_SOURCE 1
#endif
#define _POSIX_C_SOURCE 200809L
#include "client.h"
#include "../loopback/pick_waiting.h"
#include <arpa/inet.h>
#include <fcntl.h>
#include <poll.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

extern void *settings_client_start_connect(bool localhost, uint16_t port, uint32_t timeout_ms);
typedef struct { int32_t connected, refused, timed_out, unreachable, cancelled; } connect_tags;
extern int32_t settings_client_complete_connect(void *, void **, void *, connect_tags);
extern void *settings_client_start_close(void);
extern void settings_client_complete_close(void *, void *);
extern void settings_client_release(void *);
extern void *settings_client_start_sleep(uint32_t);
extern bool settings_client_complete_sleep(void *);

/* Keep native socket constants and sockaddr layouts on the platform's C side. */
int settings_client_open_socket(uint16_t port) {
    int fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) return -1;
#ifdef SO_NOSIGPIPE
    int yes = 1;
    if (setsockopt(fd, SOL_SOCKET, SO_NOSIGPIPE, &yes, sizeof yes) < 0) {
        int error = errno;
        close(fd);
        errno = error;
        return -1;
    }
#endif
    int flags = fcntl(fd, F_GETFL);
    if (flags >= 0 && fcntl(fd, F_SETFL, flags | O_NONBLOCK) >= 0 &&
        fcntl(fd, F_SETFD, FD_CLOEXEC) >= 0) {
        struct sockaddr_in address = {.sin_family = AF_INET, .sin_port = htons(port),
                                      .sin_addr.s_addr = htonl(UINT32_C(0x7f000001))};
        if (connect(fd, (const struct sockaddr *)&address, sizeof address) == 0 ||
            errno == EINPROGRESS || errno == EINTR || errno == EWOULDBLOCK) return fd;
    }
    int error = errno;
    close(fd);
    errno = error;
    return -1;
}

/* Read SO_ERROR only when poll has observed the connect's completion. */
int settings_client_connect_ready(int fd) {
    struct pollfd wait = {.fd = fd, .events = POLLOUT};
    int ready = poll(&wait, 1, 0);
    if (ready < 0 && errno == EINTR) return 0;
    return ready;
}

void settings_client_store_text(void *out, const uint8_t *bytes, size_t len) {
    vn2_string value = {0};
    if (len) {
        char *data = malloc(len);
        if (!data) abort();
        memcpy(data, bytes, len);
        value = (vn2_string){data, len, len};
        if (value.len != len) abort();
    }
    *(vn2_string *)out = value;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    return settings_pick_waiting(states, count);
}

void vn2_start_connect(struct vn2_wait_connect *r) {
    const char local[] = "127.0.0.1";
    bool allowed = r->in_host->len == sizeof local - 1 &&
                   memcmp(r->in_host->data, local, sizeof local - 1) == 0;
    r->host_state = settings_client_start_connect(allowed, r->in_port, r->in_timeout_ms);
}

void vn2_withdraw_connect(struct vn2_wait_connect *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}

int32_t vn2_complete_connect(struct vn2_wait_connect *r) {
    const connect_tags tags = {VN2_CONNECT_CONNECTED, VN2_CONNECT_REFUSED, VN2_CONNECT_TIMED_OUT,
                               VN2_CONNECT_UNREACHABLE, VN2_CONNECT_CANCELLED};
    int32_t tag = settings_client_complete_connect(r->host_state, r->out_0_connected_0,
                                                   r->out_3_unreachable_0, tags);
    r->host_state = NULL;
    return tag;
}

void vn2_start_close(struct vn2_wait_close *r) {
    r->host_state = settings_client_start_close();
}
int32_t vn2_complete_close(struct vn2_wait_close *r) {
    settings_client_complete_close(r->host_state, r->in_link);
    r->host_state = NULL;
    return VN2_CLOSE_CLOSED;
}

void vn2_release_connection(void *owner) {
    settings_client_release(owner);
}

void vn2_start_sleep(struct vn2_wait_sleep *r) {
    r->host_state = settings_client_start_sleep(r->in_ms);
}
void vn2_withdraw_sleep(struct vn2_wait_sleep *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}
int32_t vn2_complete_sleep(struct vn2_wait_sleep *r) {
    bool elapsed = settings_client_complete_sleep(r->host_state);
    r->host_state = NULL;
    return elapsed ? VN2_SLEEP_ELAPSED : VN2_SLEEP_CANCELLED;
}
