#!/usr/bin/env python3
"""Exercise the candidate and unmodified vn2 through emitted C and LLVM."""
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


def run(cmd, **kw):
    try:
        return subprocess.run([str(x) for x in cmd], check=True, text=True, **kw)
    except subprocess.CalledProcessError as e:
        if e.stdout: print(e.stdout, file=sys.stderr)
        if e.stderr: print(e.stderr, file=sys.stderr)
        raise


def section_text(obj):
    result=run(['objdump','-h',obj],capture_output=True).stdout
    parts=re.findall(r'^\s*\d+\s+(?:\.text(?:\.\S+)?|__text)\s+([0-9a-fA-F]+)\s+',result,re.M)
    return sum(int(part,16) for part in parts)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('baseline',type=Path);parser.add_argument('candidate',type=Path)
    parser.add_argument('output',type=Path);parser.add_argument('--focus-only',action='store_true')
    parser.add_argument('--sections',action='store_true')
    parser.add_argument('--lld',action='store_true')
    args=parser.parse_args();out=args.output.resolve();out.mkdir(parents=True,exist_ok=True)
    compilers=[args.baseline.resolve(),args.candidate.resolve()]
    cc=os.environ.get('CC','clang');platform_name=platform.system()
    section_dir=HERE.parent/'sections'
    if args.sections:
        sys.path.insert(0,str(section_dir))
        from retarget import adapt
    darwin=platform_name=='Darwin'
    linker=['-fuse-ld=lld'] if args.lld else []
    script=[] if darwin else ['-Wl,-T,'+str(section_dir/'literals.ld')]
    model=run(['sysctl','-n','machdep.cpu.brand_string'] if platform_name=='Darwin' else ['lscpu'],capture_output=True).stdout
    (out/'environment.txt').write_text(model+'\n'+run([cc,'--version'],capture_output=True).stdout)
    sample=(HERE/'ranges.rails.in').read_text().replace('<NUL>','\0')
    returned='''\npub control returned(first: &string, second: &string, other: bool, a: usize, b: usize)
    ■ copied {value: string} uses io
│ Δ response(first, second, other, a, b): returned {part}
│ ■ copied {clone(part)}
╵
'''
    with tempfile.TemporaryDirectory() as tmp, (out/'timing.csv').open('w',newline='') as tf, (out/'sizes.csv').open('w',newline='') as sf:
        d=Path(tmp);source=d/'sample.rails';timing=csv.writer(tf);sizes=csv.writer(sf)
        timing.writerow(['candidate','opt','literals','length','case','iterations','median_ns','second_ns','tenth_ns','checksum'])
        sizes.writerow(['candidate','opt','literals','length','ir_bytes','object_bytes','text_bytes','dead_strip_binary_bytes'])
        linked_file=(out/'linked.csv').open('w',newline='')
        linked=csv.writer(linked_file)
        linked.writerow(['literals','length','opt','keep','qualified','binary_bytes','extent'])
        for candidate, vn2 in enumerate(compilers):
            qualified=args.sections and candidate==1
            ld=linker+(script if qualified else [])
            source.write_text(sample)
            with (d/'cert').open('w') as f:run([vn2,'check',source,'--certificates'],stdout=f)
            run([vn2,'validate',d/'cert'])
            for bits in (32,64):
                with (d/'module.h').open('w') as f:run([vn2,'emit-c',source,'--usize',bits],stdout=f)
                ir=run([vn2,'emit-llvm',source,'--usize',bits],capture_output=True).stdout
                assert ir.count('@vn2_literal_region = private constant')==candidate
                assert ('a\\00\\CE\\BBxy\\00' in ir)
                if qualified:ir=adapt(ir,darwin)
                variants=[('real',ir,None)]
                if candidate:
                    old='br i1 %is_zero, label %share, label %heap';assert ir.count(old)==1
                    variants.append(('unterminated',ir.replace(old,'br label %share'),'out.data[len]'))
                    old='br i1 %readable_end, label %literal_end, label %heap';assert ir.count(old)==1
                    variants.append(('foreign_end',ir.replace(old,'br label %literal_end'),'AddressSanitizer'))
                if qualified:
                    old='br i1 %within_atom, label %next_byte, label %heap';assert ir.count(old)==1
                    variants.append(('atom_end',ir.replace(old,'br label %next_byte'),'AddressSanitizer'))
                for name, variant, marker in variants:
                    # Observe the real generated allocation site in qualification only.
                    variant=variant.replace('@malloc(','@study_malloc(')
                    variant=re.sub(r'^(define .*) \{$',r'\1 sanitize_address {',variant,flags=re.M)
                    (d/'ranges.ll').write_text(variant)
                    for opt in (0,2):
                        flags=[cc,f'-O{opt}','-fsanitize=address','-fno-omit-frame-pointer']
                        run([*flags,'-Wno-override-module','-c',d/'ranges.ll','-o',d/'ranges.o'])
                        run([*flags,'-std=c11','-Wall','-Wextra','-Werror','-I',d,f'-DSTUDY_BITS={bits}',f'-DCANDIDATE={candidate}',HERE/'ranges.c',d/'ranges.o',*ld,'-o',d/'check'])
                        if name=='atom_end':
                            other_ir=run([vn2,'emit-llvm',section_dir/'other.rails','--usize',bits],capture_output=True).stdout
                            (d/'other.ll').write_text(adapt(other_ir,darwin))
                            run([*flags,'-Wno-override-module','-c',d/'other.ll','-o',d/'other.o'])
                            run([*flags,'-I',d,f'-DSTUDY_BITS={bits}','-DQUALIFIED=1',section_dir/'origins.c',d/'other.o',d/'ranges.o',*ld,'-o',d/'check'])
                        result=subprocess.run([d/'check'],text=True,capture_output=True)
                        if marker is None:
                            assert result.returncode==0,result.stderr
                        else:
                            assert result.returncode!=0 and marker in result.stderr,(marker,result.stderr)
                        if qualified and name=='real':
                            other_ir=run([vn2,'emit-llvm',section_dir/'other.rails','--usize',bits],capture_output=True).stdout
                            (d/'other.ll').write_text(adapt(other_ir,darwin))
                            run([*flags,'-Wno-override-module','-c',d/'other.ll','-o',d/'other.o'])
                            for enabled in ([1] if darwin else [0,1]):
                                links=linker+(script if enabled else [])
                                run([*flags,'-I',d,f'-DSTUDY_BITS={bits}',f'-DQUALIFIED={enabled}',section_dir/'origins.c',d/'other.o',d/'ranges.o',*links,'-o',d/'origins'])
                                run([d/'origins'])
                                if not enabled:
                                    run([*flags,'-I',d,f'-DSTUDY_BITS={bits}','-DCANDIDATE=0',HERE/'ranges.c',d/'ranges.o',*links,'-o',d/'unqualified'])
                                    run([d/'unqualified'])
                                print('independent C-return origin',bits,opt,enabled,flush=True)
                        print('ranges',candidate,bits,opt,name, 'accepted' if marker is None else 'caught '+marker,flush=True)
            if args.focus_only:continue
            for count in ((1,1024) if args.lld else (1,16,256,1024)):
                for length in ((8,4096) if args.lld else (8,512,4096)):
                    words=[f'"{i:04x}\0λ'+('x'*(length-7))+'"' for i in range(count)]
                    catalog='\npub control catalog() ■ built {items: [string]}\n│ ■ built {['+', '.join(words)+']}\n╵\n'
                    source.write_text(sample+returned+catalog)
                    with (d/'module.h').open('w') as f:run([vn2,'emit-c',source,'--usize',64],stdout=f)
                    ir=run([vn2,'emit-llvm',source,'--usize',64],capture_output=True).stdout
                    assert ir.count('@vn2_literal_region = private constant')==candidate
                    if qualified:ir=adapt(ir,darwin,observer=True)
                    (d/'program.ll').write_text(ir)
                    for opt in (0,2):
                        flags=[cc,f'-O{opt}','-march=native']
                        run([*flags,'-ffunction-sections','-fdata-sections','-Wno-override-module','-c',d/'program.ll','-o',d/'program.o'])
                        run([*flags,'-Wall','-Wextra','-Werror','-std=c11','-I',d,HERE/'time.c',d/'program.o',*ld,'-o',d/'bench'])
                        result=run([d/'bench'],capture_output=True)
                        prefix=[candidate,opt,count,length]
                        assert len(result.stdout.splitlines())==6
                        for line in result.stdout.splitlines():timing.writerow([*prefix,*line.split(',')])
                        # Link a consumer that reaches only the single fixed six-byte literal.
                        flags.append('-Wl,-dead_strip' if platform_name=='Darwin' else '-Wl,--gc-sections')
                        run([*flags,'-I',d,HERE/'retained.c',d/'program.o',*ld,'-o',d/'one'])
                        run([d/'one'])
                        if qualified:
                            for enabled in ([1] if darwin else [0,1]):
                                links=linker+(script if enabled else [])
                                for keep in (0,1):
                                    run([*flags,'-I',d,f'-DKEEP_LITERAL={keep}',f'-DQUALIFIED={enabled}',section_dir/'retain.c',d/'program.o',*links,'-o',d/'live'])
                                    extent=int(run([d/'live'],capture_output=True).stdout)
                                    linked.writerow([count,length,opt,keep,enabled,(d/'live').stat().st_size,extent])
                                    if enabled and keep:
                                        if darwin:
                                            layout=run(['objdump','-h',d/'live'],capture_output=True).stdout
                                            assert re.search(r'__vn2txt\s+0*7\s',layout),layout
                                        else:
                                            layout=run(['readelf','-W','-S',d/'live'],capture_output=True).stdout
                                            row=next(row for row in layout.splitlines() if '.vn2_immutable' in row)
                                            assert re.search(r'000007\s+00\s+A\s',row),row
                            linked_file.flush()
                        sizes.writerow([*prefix,len(ir.encode()),(d/'program.o').stat().st_size,section_text(d/'program.o'),(d/'one').stat().st_size])
                    tf.flush();sf.flush()
                    print('hot+size',candidate,count,length,flush=True)


if __name__=='__main__':main()
