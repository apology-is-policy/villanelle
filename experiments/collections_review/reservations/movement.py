"""Count calls to earliest and 24-byte stores into the reservation heap."""

import csv
from pathlib import Path
import platform
import re
import sys
import tempfile

from measure import CASES, HERE, arguments, check, v2_measure


def measure(vn, result):
    program = HERE / 'holds.rails'
    ir, _ = v2_measure.declared(v2_measure.run(vn, "emit-llvm", str(program)).stdout)
    assert "%vn2.struct.1 = type { i64, i64, i64 }" in ir
    assert "@vn2_ctrl_4(" in ir.split("@vn2_call_earliest(")[1].split("\n}")[0]
    scan = r"  %r\d+ = call fastcc i32 @vn2_ctrl_4\("
    store = r"  store %vn2\.struct\.1 %r\d+, ptr %r\d+"
    # One insertion site and two stores for each swap in remove_at, rise and sink.
    ir, sites = re.subn(store, r"  call void @entry_write()\n\g<0>", ir)
    assert sites == 7
    ir, sites = re.subn(scan, r"  call void @rescan_list()\n\g<0>", ir)
    assert sites == 1
    ir += "\ndeclare void @entry_write()\ndeclare void @rescan_list()\n"
    driver = (HERE / 'driver.c').read_text()
    driver = driver.replace("int main(", """
static uint64_t writes, scans;
void entry_write(void) { if (counting) writes++; }
void rescan_list(void) { if (counting) scans++; }
int main(""").replace("    counting = 0;", """
    fprintf(stderr, "%llu,%llu\\n", (unsigned long long)writes, (unsigned long long)scans);
    counting = 0;""")
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        (base / "module.ll").write_text(ir)
        (base / "module.h").write_text(v2_measure.run(vn, 'emit-c', str(program)).stdout)
        (base / "driver.c").write_text(driver)
        linker = ["-fuse-ld=lld"] if platform.system() == "Linux" else []
        v2_measure.run("clang", "-O3", "-flto", "-Wall", "-Wextra", "-Werror",
                       "-Wno-override-module", *linker, "module.ll", "driver.c",
                       "-o", "count", cwd=base)
        result.mkdir(parents=True, exist_ok=True)
        with (result / 'movement.csv').open('w') as f:
            writer = csv.writer(f, lineterminator='\n')
            writer.writerow(('case', 'rows_scanned', 'heap_entry_bytes_written'))
            for case, (name, live, _, mode) in CASES.items():
                run = v2_measure.run(str(base / 'count'), *arguments(case, 1))
                check(case, 1, run.stdout.split(',')[4:])
                writes, scans = map(int, run.stderr.split(','))
                touches = 256 if mode == 0 else 4096
                if name == 'indexed':
                    assert scans == 0 and writes >= live + touches
                else:
                    assert writes == 0 and 0 <= scans <= touches
                    if name == 'rescan' or mode == 2 or live == 1:
                        assert scans == touches
                writer.writerow((case, scans * live, writes * 24))


if __name__ == '__main__':
    measure(str(Path(sys.argv[1]).resolve()), Path(sys.argv[2]))
