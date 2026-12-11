/* Compile against the current loopback_http.rails at the native pointer width. */
#include "loopback.h"
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(((vn2_string *)0)->len) == sizeof(size_t), "native usize required");
extern bool settings_http_listen(uint32_t, void **, void *, void *);
extern void settings_http_release(void *);

void loopback_store_text(void *out, const char *data, size_t len) {
    char *owned = len ? malloc(len) : NULL;
    if (len && !owned) abort();
    if (len) memcpy(owned, data, len);
    *(vn2_string *)out = (vn2_string){owned, len, len};
}

int32_t vn2_ext_http_listen(uint32_t port, void **listener, vn2_string *authority, vn2_string *failure) {
    return settings_http_listen(port, listener, authority, failure)
        ? VN2_HTTP_LISTEN_LISTENING : VN2_HTTP_LISTEN_FAILED;
}

int32_t vn2_ext_http_release(void *listener) {
    settings_http_release(listener);
    return VN2_HTTP_RELEASE_RELEASED;
}
