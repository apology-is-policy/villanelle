#!/usr/bin/env python3
"""Check guarded bounds, correct substring termination and origin recovery."""
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


HERE = Path(__file__).resolve().parent
FILES = ('copy.rails','driver.c','host.c','methods.c','study.h','run.py')
FOREIGN = 'return (loan){.data=source->data, .len=source->len};'
ORIGINS = 'result.immortal = contains(first, out) || contains(second, out);'
CASES = (
    ('trust foreign borrowed storage', 'provenance', FOREIGN,
     FOREIGN.replace('.len=source->len', '.len=source->len, .immortal=true'), 'AddressSanitizer'),
    ('share a prefix without its terminator', 'region', "may_read_end && input.data[input.len] == '\\0'",
     'may_read_end', 'out.data[out.len]'),
    ('trust either origin regardless of the selected result', 'provenance', ORIGINS,
     'result.immortal = contains(first, out) || contains(second, out) || first.immortal;', 'AddressSanitizer'),
)


def main():
    vn2 = Path(sys.argv[1]).resolve()
    with tempfile.TemporaryDirectory() as work:
        tmp = Path(work)
        for name in FILES:
            shutil.copyfile(HERE/name, tmp/name)
        command = [sys.executable, tmp/'run.py', vn2, tmp/'out', '--quick', '--verify-only', '--sanitize']
        subprocess.run(command, check=True)
        clean = (tmp/'methods.c').read_text()
        for description, method, old, new, marker in CASES:
            assert clean.count(old)==1
            (tmp/'methods.c').write_text(clean.replace(old,new))
            result = subprocess.run([*command,'--method',method], capture_output=True, text=True)
            if not result.returncode or marker not in result.stderr:
                raise AssertionError((description,result.stdout,result.stderr))
            print(f'caught {description}: {marker}', flush=True)


if __name__ == '__main__':
    main()
