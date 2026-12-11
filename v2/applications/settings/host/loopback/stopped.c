/* The imported public entries have module-qualified names in this program. */
#define vn2_call_listen vn2_call_loopback_http__listen
#define VN2_LISTEN_LISTENING VN2_LOOPBACK_HTTP__LISTEN_LISTENING
#define vn2_call_accept_cancellable vn2_call_loopback_http__accept_cancellable
#define VN2_ACCEPT_CANCELLABLE_ACCEPTED VN2_LOOPBACK_HTTP__ACCEPT_CANCELLABLE_ACCEPTED
#define vn2_call_release vn2_call_loopback_http__release
#define VN2_RELEASE_RELEASED VN2_LOOPBACK_HTTP__RELEASE_RELEASED
#define vn2_call_receive_cancellable vn2_call_loopback_http__receive_cancellable
#include "socket_test.h"

/* Interpose counters on the actual C adapters and leave the Rust operations intact. */
#define vn2_pick_waiting socket_pick_waiting
#define vn2_release_http_connection socket_release_connection
#include "wait.c"
#undef vn2_pick_waiting
#undef vn2_release_http_connection
#define vn2_start_http_finish socket_start_finish
#define vn2_withdraw_http_finish socket_withdraw_finish
#define vn2_complete_http_finish socket_complete_finish
#define vn2_start_http_send socket_start_send
#define vn2_withdraw_http_send socket_withdraw_send
#define vn2_complete_http_send socket_complete_send
#include "delivery.c"
#undef vn2_start_http_finish
#undef vn2_withdraw_http_finish
#undef vn2_complete_http_finish
#undef vn2_start_http_send
#undef vn2_withdraw_http_send
#undef vn2_complete_http_send

static int stopping, finishing, checkpoint_token;
static unsigned starts, withdrawals, completions, releases, selected;
static void *parked, *connection;
static const char body[] = "owned reply";
static const char media[] = "text/plain; charset=utf-8";
static const char allow[] = "GET, HEAD";

uint8_t vn2_should_cancel_root(uint64_t turn) { (void)turn; return 0; }
uint64_t vn2_pick_turn(uint64_t count) { require(count > 0, "ready tasks"); return 0; }

void vn2_start_checkpoint(struct vn2_wait_checkpoint *r) {
    require(!r->host_state, "fresh checkpoint wait");
    r->host_state = &checkpoint_token;
}
int32_t vn2_complete_checkpoint(struct vn2_wait_checkpoint *r) {
    require(r->host_state == &checkpoint_token && parked && selected == 1, "selected checkpoint");
    r->host_state = NULL;
    if (!stopping) return VN2_CHECKPOINT_PROCEED;
    *r->out_fault = (vn2_string){"stop", 4, 0};
    return VN2_FAULT;
}

uint64_t vn2_pick_waiting(void *const *states, uint64_t count) {
    for (uint64_t i = 0; i < count; ++i) {
        if (states[i] == &checkpoint_token) {
            require(count == 2 && parked && states[1-i] == parked, "child parked alongside parent");
            ++selected;
            return i;
        }
    }
    return socket_pick_waiting(states, count);
}

void vn2_start_http_finish(struct vn2_wait_http_finish *r) {
    require(finishing && r->in_connection == connection, "finish starts with original ownership");
    socket_start_finish(r);
    parked = r->host_state;
    ++starts;
}
void vn2_withdraw_http_finish(struct vn2_wait_http_finish *r) {
    require(stopping && r->host_state == parked && r->in_connection == connection,
            "withdraw original parked finish");
    socket_withdraw_finish(r);
    require(!r->host_state, "finish withdrawal cleared state");
    parked = NULL;
    ++withdrawals;
}
int32_t vn2_complete_http_finish(struct vn2_wait_http_finish *r) {
    require(!stopping && selected && r->host_state == parked, "complete live finish");
    parked = NULL;
    ++completions;
    return socket_complete_finish(r);
}

static void check_send_inputs(struct vn2_wait_http_send *r) {
    require(*r->in_connection == connection &&
            r->in_body->cap && text_matches(*r->in_body, body, strlen(body)) &&
            r->in_media->cap && text_matches(*r->in_media, media, strlen(media)) &&
            r->in_allow->cap && text_matches(*r->in_allow, allow, strlen(allow)),
            "send borrows its connection and holds three live owned strings");
}

void vn2_start_http_send(struct vn2_wait_http_send *r) {
    require(!finishing, "send case");
    check_send_inputs(r);
    socket_start_send(r);
    parked = r->host_state;
    ++starts;
}
void vn2_withdraw_http_send(struct vn2_wait_http_send *r) {
    require(stopping && r->host_state == parked, "withdraw original parked send");
    check_send_inputs(r);
    socket_withdraw_send(r);
    require(!r->host_state, "send withdrawal cleared state");
    parked = NULL;
    ++withdrawals;
}
int32_t vn2_complete_http_send(struct vn2_wait_http_send *r) {
    require(!stopping && selected && r->host_state == parked, "complete live send");
    check_send_inputs(r);
    parked = NULL;
    ++completions;
    return socket_complete_send(r);
}

void vn2_release_http_connection(void *handle) {
    require(stopping && handle == connection && withdrawals == 1 && !parked && !releases,
            "release original connection once after withdrawal");
    ++releases;
    socket_release_connection(handle);
}

static vn2_string owned(const char *s) {
    size_t len = strlen(s);
    char *data = malloc(len);
    require(data != NULL, "allocate owned input");
    memcpy(data, s, len);
    return (vn2_string){data, len, len};
}

static void exercise(int finish, int stop) {
    struct socket_pair pair = open_pair();
    if (!stop) require(shutdown(pair.peer, SHUT_WR) == 0, "end peer writes before normal drain");
    finishing = finish;
    stopping = stop;
    starts = withdrawals = completions = releases = selected = 0;
    parked = NULL;
    connection = pair.connection;
    vn2_string failure;
    int32_t result;
    if (finish) {
        result = vn2_call_finish_at_checkpoint(pair.connection, &failure);
    } else {
        vn2_string payload = owned(body), type = owned(media), methods = owned(allow);
        result = vn2_call_send_at_checkpoint(pair.connection, &payload, &type, &methods, &failure);
    }
    require(starts == 1 && selected == 1 && !parked, "one parked child and one selected checkpoint");
    if (stop) {
        require(result == VN2_FAULT && text_matches(failure, "stop", 4), "propagated parent fault");
        drop_text(failure);
        require(withdrawals == 1 && completions == 0 && releases == 1, "fault withdrew and released");
    } else {
        int32_t expected = finish ? VN2_FINISH_AT_CHECKPOINT_DONE : VN2_SEND_AT_CHECKPOINT_DONE;
        require(result == expected && !withdrawals && completions == 1 && !releases,
                "normal completion consumed or explicitly closed the connection");
    }
    const char *expected = !finish && !stop ?
        "HTTP/1.1 200 OK\r\nContent-Length: 11\r\nContent-Type: text/plain; charset=utf-8\r\n"
        "Connection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n"
        "Allow: GET, HEAD\r\n\r\nowned reply" : "";
    size_t length = strlen(expected);
    char bytes[256];
    for (;;) {
        ssize_t n = read(pair.peer, bytes, sizeof bytes);
        if (n < 0 && errno == EINTR) continue;
        require(n >= 0, "read actual peer");
        if (!n) break;
        require((size_t)n <= length && !memcmp(bytes, expected, (size_t)n), "selected response bytes");
        expected += n;
        length -= (size_t)n;
    }
    require(!length && close(pair.peer) == 0, "complete transfer and peer EOF");
}

int main(void) {
    alarm(15);
    exercise(1, 1);
    exercise(1, 0);
    exercise(0, 1);
    exercise(0, 0);
    puts("loopback stops: parked send and finish, one withdrawal and one release, normal controls, EOF");
    return 0;
}
