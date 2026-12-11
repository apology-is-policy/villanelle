"""Give an emitted immutable-region module one linked range of collectible atoms."""
import re


def symbol(name, darwin):
    return f'@"\\01section${name}$__TEXT$__vn2txt"' if darwin else '@__vn2_literal_'+name


def adapt(ir, darwin, observer=False):
    pooled=re.search(r'^@vn2_literal_region = private constant \[(\d+) x i8\] c"(.*)", align 1$',ir,re.M)
    if not pooled:
        return ir
    total=int(pooled[1]); encoded=pooled[2]
    atoms=re.findall(r'^(?P<name>@\.str\.\d+) = private alias \[(?P<len>\d+) x i8\], ptr getelementptr \(i8, ptr @vn2_literal_region, i64 (?P<offset>\d+)\)$',ir,re.M)
    assert sum(int(length) for _,length,_ in atoms)==total
    cursor=0;offset=0;declarations=[]
    for i,(name,length,at) in enumerate(atoms):
        n=int(length);assert offset==int(at); first=cursor
        for _ in range(n):cursor+=3 if encoded[cursor]=='\\' else 1
        data=encoded[first:cursor];assert data.endswith('\\00')
        if darwin is None:
            declarations.append(f'{name} = private unnamed_addr constant [{n} x i8] c"{data}", align 1')
        else:
            section='__TEXT,__vn2txt,regular' if darwin else f'.vn2lit.{i}'
            declarations.append(f'{name} = private constant [{n} x i8] c"{data}", section "{section}", align 1')
        offset+=n
    assert cursor==len(encoded)
    start,end=symbol('start',darwin),symbol('end',darwin)
    linkage='external' if darwin else 'extern_weak hidden'
    if darwin is not None:declarations += [f'{start} = {linkage} global i8',f'{end} = {linkage} global i8']
    ir=ir[:pooled.start()]+'\n'.join(declarations)+ir[pooled.end():]
    ir=re.sub(r'^@\.str\.\d+ = private alias .*\n','',ir,flags=re.M)
    if darwin is None:
        ir=re.sub(r'^  %addr = ptrtoint ptr %p to i64\n  %base = ptrtoint ptr @vn2_literal_region to i64\n.*?^heap:\n','',ir,flags=re.M|re.S)
        assert '@vn2_literal_region' not in ir
        return ir
    old=f'''  %base = ptrtoint ptr @vn2_literal_region to i64
  %offset = sub i64 %addr, %base
  %inside = icmp ult i64 %offset, {total}
  %remaining = sub i64 {total}, %offset'''
    new=f'''  %base = ptrtoint ptr {start} to i64
  %limit = ptrtoint ptr {end} to i64
  %have_start = icmp ne i64 %base, 0
  %above = icmp uge i64 %addr, %base
  %below = icmp ult i64 %addr, %limit
  %bounded = and i1 %above, %below
  %inside = and i1 %have_start, %bounded
  %remaining = sub i64 %limit, %addr'''
    if old in ir:
        ir=ir.replace(old,new)
        probe=re.search(r'^literal_end:\n  %end = getelementptr i8, ptr %p, i64 (\S+)$',ir,re.M)
        assert probe
        # The public C span may legally include the atom's trailing NUL.
        # Each atom ends with zero, so a nonzero last byte necessarily has
        # a readable successor in the same atom, even with ASan red zones.
        checked=f'''literal_end:
  %last_offset = sub i64 {probe[1]}, 1
  %last_address = getelementptr i8, ptr %p, i64 %last_offset
  %last_byte = load i8, ptr %last_address, align 1
  %within_atom = icmp ne i8 %last_byte, 0
  br i1 %within_atom, label %next_byte, label %heap
next_byte:
  %end = getelementptr i8, ptr %p, i64 {probe[1]}'''
        ir=ir[:probe.start()]+checked+ir[probe.end():]
    assert '@vn2_literal_region' not in ir
    # An observation used only by the retained-size C consumer. It carries no
    # native reference to any individual literal.
    if not observer:
        return ir
    return ir+f'''\ndefine hidden i64 @study_section_extent() {{
entry:
  %lo = ptrtoint ptr {start} to i64
  %hi = ptrtoint ptr {end} to i64
  %width = sub i64 %hi, %lo
  ret i64 %width
}}
'''
