#include "settings.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

static vn2_string literal(const char *s) {
    return (vn2_string){s, strlen(s), 0};
}

static void expect_bytes(vn2_string s, const char *bytes, size_t len) {
    assert(s.len == len);
    assert(!len || memcmp(s.data, bytes, len) == 0);
}

static void expect_message(vn2_string message, const char *part) {
    assert(message.len > 0 && message.cap >= message.len);
    size_t len = strlen(part);
    size_t i = 0;
    while (i + len <= message.len && memcmp(message.data + i, part, len) != 0) ++i;
    assert(i + len <= message.len);
    free((void *)message.data);
}

static void write_bytes(const char *path, const char *bytes, size_t len) {
    FILE *f = fopen(path, "wb");
    assert(f && fwrite(bytes, 1, len, f) == len);
    assert(fclose(f) == 0);
}

static void expect_file(FILE *file, const char *expected) {
    size_t len = strlen(expected);
    char *bytes = malloc(len + 1);
    assert(file && bytes);
    assert(fread(bytes, 1, len + 1, file) == len && feof(file));
    assert(memcmp(bytes, expected, len) == 0 && fclose(file) == 0);
    free(bytes);
}

static void expect_entry(const vn2_map *map, size_t pos, const char *key, size_t klen,
                         const char *value, size_t vlen) {
    const vn2_map_string_string_entry *e = vn2_map_string_string_entry_at(map, pos);
    expect_bytes(e->key, key, klen);
    expect_bytes(e->value, value, vlen);
}

static void expect_small(const vn2_map *map) {
    assert(map->len == 3);
    expect_entry(map, 0, "a", 1, "", 0);
    expect_entry(map, 1, "z\0", 2, "v\n\"", 3);
    expect_entry(map, 2, "é", strlen("é"), "☃", strlen("☃"));
}

static void files_and_failures(void) {
    vn2_string path = literal("settings.json"), invalid, failed, uncertain, encode_failed;
    vn2_map map, other;
    assert(vn2_call_json_file__load(&path, 0, &map, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_MISSING);

    const char *input = "{\"é\":\"☃\",\"z\\u0000\":\"v\\n\\\"\",\"a\":\"\"}";
    const char *pretty = "{\n  \"a\": \"\",\n  \"z\\u0000\": \"v\\n\\\"\",\n  \"é\": \"☃\"\n}";
    write_bytes(path.data, input, strlen(input));
    assert(vn2_call_json_file__load(&path, strlen(input) - 1, &map, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_TOO_LARGE);
    assert(vn2_call_json_file__load(&path, strlen(input), &map, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_LOADED);
    expect_small(&map);

    assert(vn2_call_json_file__replace(&path, &map, strlen(pretty) - 1, &encode_failed,
                                      &failed, &uncertain) == VN2_JSON_FILE__REPLACE_TOO_LARGE);
    expect_file(fopen(path.data, "rb"), input);
    FILE *old = fopen(path.data, "rb");
    assert(vn2_call_json_file__replace(&path, &map, strlen(pretty), &encode_failed,
                                      &failed, &uncertain) == VN2_JSON_FILE__REPLACE_SAVED);
    expect_file(old, input);
    expect_file(fopen(path.data, "rb"), pretty);
    expect_small(&map);
    assert(vn2_call_json_file__load(&path, strlen(pretty), &other, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_LOADED);
    vn2_map_string_string_drop(&map);
    expect_small(&other);

    vn2_string absent_parent = literal("absent/destination");
    assert(vn2_call_json_file__replace(&absent_parent, &other, 1000, &encode_failed,
                                      &failed, &uncertain) == VN2_JSON_FILE__REPLACE_WRITE_FAILED);
    expect_message(failed, "");
    vn2_string directory = literal("directory");
    assert(mkdir(directory.data, 0700) == 0);
    assert(vn2_call_json_file__replace(&directory, &other, 1000, &encode_failed,
                                      &failed, &uncertain) == VN2_JSON_FILE__REPLACE_COMMIT_UNCERTAIN);
    expect_message(uncertain, "");
    vn2_map_string_string_drop(&other);

    const char *invalids[] = {"{\"a\":\"1\",\"\\u0061\":\"2\"}", "{\"x\":1}", "[]", "{}!"};
    for (size_t i = 0; i < sizeof invalids / sizeof *invalids; ++i) {
        write_bytes(path.data, invalids[i], strlen(invalids[i]));
        assert(vn2_call_json_file__load(&path, 1000, &map, &invalid, &failed) ==
               VN2_JSON_FILE__LOAD_INVALID);
        expect_message(invalid, i == 0 ? "duplicate key: a" : "");
    }
    write_bytes(path.data, "\xff", 1);
    assert(vn2_call_json_file__load(&path, 1, &map, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_READ_FAILED);
    expect_message(failed, "utf-8");
    write_bytes(path.data, "{}", 2);
    assert(vn2_call_json_file__load(&path, 2, &map, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_LOADED && map.len == 0);
    assert(vn2_call_json_file__replace(&path, &map, 2, &encode_failed, &failed, &uncertain) ==
           VN2_JSON_FILE__REPLACE_SAVED);
    expect_file(fopen(path.data, "rb"), "{}");
    vn2_map_string_string_drop(&map);
}

static void tree_roundtrip(void) {
    vn2_string path = literal("large.json"), invalid, failed, uncertain, encode_failed;
    FILE *f = fopen(path.data, "wb");
    assert(f && fputc('{', f) != EOF);
    for (int i = 79; i >= 0; --i) {
        assert(fprintf(f, "\"k%02d\":\"v%02d\"%s", i, i, i ? "," : "}") > 0);
    }
    assert(fclose(f) == 0);
    vn2_map flat, tree, reload;
    assert(vn2_call_json_file__load(&path, 4096, &flat, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_LOADED && flat.len == 80);
    assert(vn2_call_extend(&flat, &tree) == VN2_EXTEND_EXTENDED);
    /* Confirm that the input to the real encoder exercises both storage layouts. */
    assert(tree.len == 81 && tree.cap == VN2_VEC_TAIL);
    assert(vn2_call_json_file__replace(&path, &tree, 4096, &encode_failed, &failed, &uncertain) ==
           VN2_JSON_FILE__REPLACE_SAVED);
    assert(vn2_call_json_file__load(&path, 4096, &reload, &invalid, &failed) ==
           VN2_JSON_FILE__LOAD_LOADED && reload.len == tree.len);
    for (size_t which = 0; which < 2; ++which) {
        const vn2_map *m = which ? &reload : &tree;
        expect_entry(m, 0, "extra", 5, "☃", strlen("☃"));
        for (int i = 0; i < 80; ++i) {
            char k[4], v[4];
            assert(snprintf(k, sizeof k, "k%02d", i) == 3);
            assert(snprintf(v, sizeof v, "v%02d", i) == 3);
            expect_entry(m, i + 1, k, 3, v, 3);
        }
    }
    vn2_map_string_string_drop(&tree);
    vn2_map_string_string_drop(&reload);
}

int main(void) {
    files_and_failures();
    tree_roundtrip();
    puts("settings storage: real staged replacement, strict JSON, file failures and 81 tree entries");
    return 0;
}
