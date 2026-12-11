/* Run the maintained HTTP read handlers against the actual file and JSON adapters. */
#include "settings.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static vn2_string literal(const char *s) {
    return (vn2_string){s, strlen(s), 0};
}

typedef struct {
    uint32_t status;
    vn2_string body;
} response;

static void expect_response(response r, uint32_t status, const char *body) {
    assert(r.status == status);
    assert(r.body.len == strlen(body));
    assert(memcmp(r.body.data, body, r.body.len) == 0);
    if (r.body.cap) free((void *)r.body.data);
}

static void list(const vn2_string *path, int32_t expected_tag, uint32_t status, const char *body) {
    response text = {0}, json = {0};
    int32_t tag = vn2_call_list_settings(path, &text.status, &text.body, &json.status, &json.body);
    assert(tag == expected_tag);
    expect_response(tag == VN2_LIST_SETTINGS_JSON ? json : text, status, body);
}

static void lookup(const vn2_string *path, const char *media, const char *request,
                   int32_t expected_tag, uint32_t status, const char *body) {
    vn2_map_string_string_entry entry = {literal("content-type"), literal(media)};
    vn2_map headers = {&entry, 1, 0};
    vn2_string input = literal(request);
    response text = {0}, json = {0};
    int32_t tag = vn2_call_lookup_setting(path, &headers, &input, &text.status, &text.body,
                                          &json.status, &json.body);
    assert(tag == expected_tag);
    expect_response(tag == VN2_LOOKUP_SETTING_JSON ? json : text, status, body);
}

int main(void) {
    vn2_string path = literal("case.json");
    list(&path, VN2_LIST_SETTINGS_JSON, 200, "{}");

    FILE *f = fopen(path.data, "wb");
    assert(f != NULL);
    assert(fputs("{\"é\":\"čaj\\u0000tea\",\"a\":\"\"}", f) >= 0);
    assert(fclose(f) == 0);

    const char *pretty = "{\n  \"a\": \"\",\n  \"é\": \"čaj\\u0000tea\"\n}";
    list(&path, VN2_LIST_SETTINGS_JSON, 200, pretty);
    lookup(&path, "application/json; charset=utf-8", "{\"key\":\"é\"}",
           VN2_LOOKUP_SETTING_JSON, 200, "{\n  \"value\": \"čaj\\u0000tea\"\n}");
    lookup(&path, "application/json", "{\"key\":\"a\"}",
           VN2_LOOKUP_SETTING_JSON, 200, "{\n  \"value\": \"\"\n}");
    lookup(&path, "application/json", "{\"key\":\"gone\"}",
           VN2_LOOKUP_SETTING_TEXT, 404, "Setting not found");
    lookup(&path, "application/json", "{\"key\":\" é\"}",
           VN2_LOOKUP_SETTING_TEXT, 400, "Invalid setting key");
    lookup(&path, "application/json", "{\"k\":\"é\"}",
           VN2_LOOKUP_SETTING_TEXT, 400, "Expected exactly one string field: key");
    lookup(&path, "text/plain", "broken",
           VN2_LOOKUP_SETTING_TEXT, 415, "Content-Type must be application/json");
    list(&path, VN2_LIST_SETTINGS_JSON, 200, pretty);
    puts("settings HTTP read handlers: real missing file, Unicode and escaped NUL, 200/400/404/415");
}
