"""Check the C allocation counters independently of the timed kernels."""

from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parent
DRIVERS = [
    "collections_review/buried_queue/driver.c",
    "collections_review/job_directory/driver.c",
    "collections_review/job_queue/driver.c",
    "collections_review/reservations/driver.c",
    "coroutines/v2/driver_cancellation.c",
    "coroutines/v2/driver_fault.c",
    "coroutines/v2/driver_host_fault.c",
    "coroutines/v2/driver_sets.c",
    "ordered_maps/v2/driver.c",
    "ordered_maps/v2/driver_u32.c",
    "partition/v2/driver.c",
    "sequence_storage/v2/driver.c",
    "stable_ordering/v2/driver.c",
]

# Compile just the counters from each standalone driver. Erase the key of
# a successful resize so looking up the old pointer afterwards always fails,
# even when the allocator returns the same address.
PROBE = r"""
#include <assert.h>

static int fail;
static void *resize(void *old, size_t n) {
    if (fail) return NULL;
    if (old) {
        size_t i = 0;
        while (i < blocks && block_at[i] != old) i++;
        assert(i < blocks);
        block_at[i] = NULL;
    }
    void *next = realloc(old, n);
    assert(next);
    return next;
}

#define realloc resize
"""

TEST = r"""
int main(void) {
    counting = 1;
    void *a = vn2_m_realloc(NULL, 16);
    void *b = vn2_m_malloc(32);
    assert(a && b && calls == 2 && requested == 48 && live == 48);
    fail = 1;
    assert(vn2_m_realloc(a, 128) == NULL);
    assert(calls == 2 && requested == 48 && live == 48 && blocks == 2);
    fail = 0;
    a = vn2_m_realloc(a, 64);
    assert(live == 96 && peak == 96 && blocks == 2);
    a = vn2_m_realloc(a, 8);
    assert(live == 40 && peak == 96 && calls == 4 && requested == 120);
    vn2_m_free(b);
    assert(live == 8);
    vn2_m_free(a);
    assert(!blocks && !live);
    return 0;
}
"""


def check(driver, scratch):
    source = driver.read_text()
    start = source.index("static uint64_t calls, requested, live, peak;")
    end = source.index("\n}", source.index("void vn2_m_free(")) + 2
    counters = source[start:end]
    split = counters.index("void *vn2_m_realloc(")
    program = ("#include <stdint.h>\n#include <stdlib.h>\n"
               + counters[:split] + PROBE + counters[split:] + TEST)
    binary = scratch / "check"
    subprocess.run(["clang", "-O2", "-Wall", "-Wextra", "-Werror",
                    "-x", "c", "-", "-o", binary], input=program, text=True, check=True)
    subprocess.run([binary], check=True, cwd=scratch)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        for name in DRIVERS:
            check(ROOT / name, Path(tmp))
            print(name, "ok")
