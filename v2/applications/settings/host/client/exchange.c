/* Compile against the unchanged retry program's generated C interface. */
#include "client.h"
#include <stddef.h>

typedef struct { int32_t replied, timed_out, reset, cancelled; } exchange_tags;
extern void *settings_client_exchange_start(const void *, const uint8_t *, size_t, uint32_t);
extern int32_t settings_client_exchange_complete(void *, uint32_t *, void *, exchange_tags);
extern void settings_pending_withdraw(void *);

void vn2_start_exchange(struct vn2_wait_exchange *r) {
    r->host_state = settings_client_exchange_start(*r->in_link,
        (const uint8_t *)r->in_request->data, r->in_request->len, r->in_timeout_ms);
}

int32_t vn2_complete_exchange(struct vn2_wait_exchange *r) {
    const exchange_tags tags = {VN2_EXCHANGE_REPLIED, VN2_EXCHANGE_TIMED_OUT,
        VN2_EXCHANGE_RESET, VN2_EXCHANGE_CANCELLED};
    int32_t result = settings_client_exchange_complete(r->host_state, r->out_0_replied_0,
        r->out_0_replied_1, tags);
    r->host_state = NULL;
    return result;
}

void vn2_withdraw_exchange(struct vn2_wait_exchange *r) {
    settings_pending_withdraw(r->host_state);
    r->host_state = NULL;
}
