/* Compile against the header emitted for json_file.rails at the native width. */
#include "settings.h"
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(((vn2_string *)0)->len) == sizeof(size_t), "native usize required");
typedef struct { const char *data; size_t len; } bytes;
typedef struct { bytes key, value; } pair;
typedef struct { int32_t ok, failed, missing, too_large, uncertain; } tags;

extern int32_t settings_file_read(bytes, uint32_t, void *, void *, tags);
extern int32_t settings_file_replace(bytes, bytes, uint32_t, void *, void *, tags);
extern int32_t settings_json_decode(bytes, void *, void *, tags);
extern int32_t settings_json_encode(const void *, size_t, void *, void *, tags);

static bytes view(const vn2_string *s) {
    return (bytes){s->data, s->len};
}

static vn2_string copy_text(bytes s) {
    if (!s.len) return (vn2_string){0};
    char *data = malloc(s.len);
    if (!data) abort();
    memcpy(data, s.data, s.len);
    return (vn2_string){data, s.len, s.len};
}

void settings_store_text(void *out, bytes text) {
    *(vn2_string *)out = copy_text(text);
}

void settings_begin_map(void *out, size_t count) {
    vn2_map_string_string_entry *entries = count ? calloc(count, sizeof *entries) : NULL;
    if (count && !entries) abort();
    *(vn2_map *)out = (vn2_map){entries, count, count};
}

void settings_put_entry(void *out, size_t pos, bytes key, bytes value) {
    vn2_map_string_string_entry *entries = ((vn2_map *)out)->data;
    entries[pos] = (vn2_map_string_string_entry){copy_text(key), copy_text(value)};
}

pair settings_get_entry(const void *map, size_t pos) {
    const vn2_map_string_string_entry *e = vn2_map_string_string_entry_at(map, pos);
    return (pair){view(&e->key), view(&e->value)};
}

int32_t vn2_ext_file_read(const vn2_string *path, uint32_t limit,
        vn2_string *text, vn2_string *failed) {
    const tags outcomes = {.ok = VN2_FILE_READ_READ, .failed = VN2_FILE_READ_READ_FAILED,
        .missing = VN2_FILE_READ_MISSING, .too_large = VN2_FILE_READ_TOO_LARGE};
    return settings_file_read(view(path), limit, text, failed, outcomes);
}

int32_t vn2_ext_file_replace(const vn2_string *path, const vn2_string *text, uint32_t limit,
        vn2_string *failed, vn2_string *uncertain) {
    const tags outcomes = {.ok = VN2_FILE_REPLACE_REPLACED, .failed = VN2_FILE_REPLACE_WRITE_FAILED,
        .too_large = VN2_FILE_REPLACE_TOO_LARGE, .uncertain = VN2_FILE_REPLACE_COMMIT_UNCERTAIN};
    return settings_file_replace(view(path), view(text), limit, failed, uncertain, outcomes);
}

int32_t vn2_ext_json_decode(const vn2_string *text, vn2_map *values, vn2_string *invalid) {
    const tags outcomes = {.ok = VN2_JSON_DECODE_DECODED, .failed = VN2_JSON_DECODE_INVALID};
    int32_t tag = settings_json_decode(view(text), values, invalid, outcomes);
    /* The source parameter is consumed even if the syntax is invalid. */
    if (text->cap) free((void *)text->data);
    return tag;
}

int32_t vn2_ext_json_encode(const vn2_map *values, vn2_string *text, vn2_string *failed) {
    const tags outcomes = {.ok = VN2_JSON_ENCODE_ENCODED, .failed = VN2_JSON_ENCODE_ENCODE_FAILED};
    return settings_json_encode(values, values->len, text, failed, outcomes);
}
