"""Add read-only allocation events to the existing stateful comparator host."""
from pathlib import Path
import sys

source = Path(sys.argv[1]).read_text()

def once(text, old, new):
    assert text.count(old) == 1, old
    return text.replace(old, new)

source = once(source, "#include <stdlib.h>", "#include <stdlib.h>\n#include <stdio.h>")
start = "static unsigned count, seen, stateful;"
source = once(source, start, start + r"""
static struct { char kind; size_t bytes; unsigned pair; } events[64];
static unsigned event_count, tracking;
extern void *__real_malloc(size_t);
extern void *__real_realloc(void *,size_t);
extern void __real_free(void *);
static void add_event(char kind, size_t bytes) {
    if (!tracking) return;
    assert(event_count < 64);
    events[event_count].kind = kind;
    events[event_count].bytes = bytes;
    events[event_count].pair = seen;
    ++event_count;
}
void *__wrap_malloc(size_t bytes) {
    add_event('M',bytes);
    return __real_malloc(bytes);
}
void *__wrap_realloc(void *old,size_t bytes) {
    add_event('R',bytes);
    return __real_realloc(old,bytes);
}
void __wrap_free(void *p) {
    if (p) add_event('F',0);
    __real_free(p);
}""")
old = "    assert(vn2_call_arrange(&input, &rule, &output) == VN2_ARRANGE_SORTED);"
source = once(source, old, """    event_count=0; tracking=1;
""" + old + """
    tracking=0;
    if ((n==31 && shape==1) || (n==64 && shape==3)) {
        FILE *ledger = fopen(getenv("SORT_ALLOC_LOG"),"a");
        assert(ledger);
        fprintf(ledger,"%s,%s,%s,%u,%u,%u,%u,%u",
                getenv("SORT_BITS"),getenv("SORT_OPT"),getenv("SORT_VERSION"),n,shape,down,stateful,seen);
        for (unsigned i=0;i<event_count;++i)
            fprintf(ledger,",%c:%zu@%u",events[i].kind,events[i].bytes,events[i].pair);
        fputc('\\n',ledger);
        assert(!fclose(ledger));
    }""")
source = once(source, '                    "host.c",',
              '                    "host.c",\n                    "-Wl,--wrap=malloc,--wrap=realloc,--wrap=free",')
source = once(source, '            let run = Command::new(dir.join("host")).output().unwrap();',
              '            let run = Command::new(dir.join("host")).env("SORT_BITS", bits.to_string()).env("SORT_OPT",opt).output().unwrap();')
Path(sys.argv[2]).write_text(source)
