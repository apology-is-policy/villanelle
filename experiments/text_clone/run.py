#!/usr/bin/env python3
"""Build the real shared-text clone and compare two private descriptor strategies."""
import argparse
import csv
import os
import platform
import re
import subprocess
import sys
import tempfile
from pathlib import Path


HERE = Path(__file__).resolve().parent
METHODS = ('copy', 'region', 'provenance')


def run(args, **kw):
    try:
        return subprocess.run([str(x) for x in args], check=True, text=True, **kw)
    except subprocess.CalledProcessError as error:
        if error.stdout:
            print(error.stdout, file=sys.stderr)
        if error.stderr:
            print(error.stderr, file=sys.stderr)
        raise


def literal(index, length):
    # The zero, Greek lambda, and suffix are all present at the smallest size.
    return f'{index:04x}'.encode() + b'\x00\xce\xbb' + b'x' * (length - 7)


def llvm_bytes(value):
    return ''.join(chr(c) if 32 <= c < 127 else f'\\{c:02X}' for c in value)


def emit_table(path, count, length, pooled, force_alias):
    contents = [llvm_bytes(literal(i, length) + b'\x00') for i in range(count)]
    extent = length + 1
    declarations = [f'@study_literal_count = hidden constant i64 {count}',
                    f'@study_literal_length = hidden constant i64 {length}']
    if pooled:
        size = count * extent
        declarations += [f'@study_pool_size = hidden constant i64 {size}',
                         f'@study_pool = hidden constant [{size} x i8] c"{"".join(contents)}"']
        pointers = [f'ptr getelementptr (i8, ptr @study_pool, i64 {i*extent})' for i in range(count)]
    else:
        for i, data in enumerate(contents):
            declarations.append(f'@.str.{i} = private unnamed_addr constant [{extent} x i8] c"{data}"')
        pointers = [f'ptr @.str.{i}' for i in range(count)]
    declarations += [f'@study_literals = hidden constant [{count} x ptr] [{", ".join(pointers)}]']
    if force_alias:
        duplicate = pointers[0]
    else:
        declarations.append(f'@.duplicate = private unnamed_addr constant [{extent} x i8] c"{contents[0]}"')
        duplicate = 'ptr @.duplicate'
    declarations.append(f'@study_duplicate = hidden constant {duplicate}')
    path.write_text('\n'.join(declarations) + '\n')


def text_bytes(path):
    sections = run(['objdump', '-h', path], capture_output=True).stdout
    matches = re.findall(r'^\s*\d+\s+(?:\.text|__text)\s+([0-9a-fA-F]+)\s+', sections, re.M)
    return sum(int(size, 16) for size in matches)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('vn2', type=Path)
    p.add_argument('output', type=Path)
    p.add_argument('--quick', action='store_true')
    p.add_argument('--verify-only', action='store_true')
    p.add_argument('--sanitize', action='store_true')
    p.add_argument('--method', choices=METHODS)
    args = p.parse_args()
    vn2, output = args.vn2.resolve(), args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    cc = os.environ.get('CC', 'clang')
    sysinfo = run([cc, '--version'], capture_output=True).stdout.splitlines()[0]
    cpu = run(['sysctl', '-n', 'machdep.cpu.brand_string'] if platform.system() == 'Darwin' else ['lscpu'], capture_output=True).stdout
    (output/'environment.txt').write_text(f'{platform.system()} {platform.machine()}\n{sysinfo}\n{cpu}')
    with tempfile.TemporaryDirectory() as tmp, (output/'timing.csv').open('w', newline='') as t, \
            (output/'size.csv').open('w', newline='') as s, (output/'safety.csv').open('w', newline='') as q:
        d = Path(tmp)
        timings, sizes, safety = csv.writer(t), csv.writer(s), csv.writer(q)
        timings.writerow(['bits','opt','literals','length','method','case','operations','median_ns','second_ns','eighth_ns','checksum'])
        sizes.writerow(['bits','opt','literals','length','method','text_bytes','table_object_bytes','kernel_object_bytes'])
        safety.writerow(['bits','opt','literals','length','method','forced_alias','private_bytes','public_bytes','observed_merge','allocations','requested_bytes'])
        cert = d/'copy.cert'
        with cert.open('w') as f: run([vn2,'check',HERE/'copy.rails','--certificates'], stdout=f)
        run([vn2,'validate',cert])
        for bits in (32,64):
            with (d/'module.h').open('w') as f: run([vn2,'emit-c',HERE/'copy.rails','--usize',bits],stdout=f)
            ir = run([vn2,'emit-llvm',HERE/'copy.rails','--usize',bits],capture_output=True).stdout
            assert '@malloc(i64' in ir
            if args.sanitize:
                ir = re.sub(r'^(define .*) \{$', r'\1 sanitize_address {', ir, flags=re.M)
            (d/'clone.ll').write_text(ir)
            (d/'counted.ll').write_text(ir.replace('@malloc(', '@study_malloc('))
            for opt in (0,2):
                flags = [cc, f'-O{opt}', '-march=native']
                if args.sanitize:
                    flags.extend(('-fsanitize=address', '-fno-omit-frame-pointer'))
                cflags = [*flags,'-std=c11','-Wall','-Wextra','-Werror','-I',d,'-I',HERE,f'-DSTUDY_BITS={bits}']
                for name in ('clone','counted'):
                    run([*flags, '-Wno-override-module','-c',d/f'{name}.ll','-o',d/f'{name}.o'])
                for k, method in enumerate(METHODS):
                    if args.method and args.method != method:
                        continue
                    kernel = d/'methods.o'
                    run([*cflags,f'-DSTRATEGY={k}','-c',HERE/'methods.c','-o',kernel])
                    run([*cflags,f'-DSTRATEGY={k}','-c',HERE/'host.c','-o',d/'host.o'])
                    for counting in (0,1):
                        run([*cflags,f'-DSTRATEGY={k}',f'-DCOUNTING={counting}','-c',HERE/'driver.c','-o',d/f'driver{counting}.o'])
                    counts, lengths = ((1,16), (8,64)) if args.quick else ((1,16,256,1024), (8,64,512,4096))
                    for count in counts:
                        for length in lengths:
                            # Both widths exercise the short and large edge configurations. Time
                            # all four collections/sizes on the machine's native 64-bit descriptor.
                            if bits == 32 and (count not in (counts[0],counts[-1]) or length not in (lengths[0],lengths[-1])): continue
                            for forced in (False, True):
                                # One explicit equal-address control per width/optimization/strategy.
                                if forced and (count != counts[0] or length != lengths[0]): continue
                                emit_table(d/'table.ll', count, length, method=='region', forced)
                                run([*flags,'-Wno-override-module','-c',d/'table.ll','-o',d/'table.o'])
                                for counting in (1,0):
                                    if not counting and (bits==32 or forced or args.verify_only): continue
                                    generated = d/('counted.o' if counting else 'clone.o')
                                    run([*flags,d/f'driver{counting}.o',kernel,d/'host.o',generated,d/'table.o','-o',d/'bench'])
                                    out = run([d/'bench'],capture_output=True).stdout.splitlines()
                                    prefix = [bits,opt,count,length,method]
                                    verified = out[0].split(','); assert verified[0]=='verified'
                                    if counting: safety.writerow([*prefix,int(forced),*verified[1:]])
                                    else:
                                        sizes.writerow([*prefix,text_bytes(kernel)+text_bytes(generated), (d/'table.o').stat().st_size, kernel.stat().st_size])
                                        assert len(out)==8
                                        for row in out[1:]:
                                            tag, *values = row.split(','); assert tag=='time'
                                            timings.writerow([*prefix,*values])
                    t.flush();s.flush();q.flush()
                    print(bits,opt,method,'qualified',flush=True)


if __name__ == '__main__':
    main()
