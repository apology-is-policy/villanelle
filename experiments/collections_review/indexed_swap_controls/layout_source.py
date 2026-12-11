"""Generate ordinary Rails exchanges for four owning row layouts and scalar controls."""
import re,subprocess as sp,sys
from pathlib import Path
src=Path(__file__).resolve().parent
base=src.parent/'indexed_swap'
compiler=Path(sys.argv[1]).resolve();out=Path(sys.argv[2]).resolve();out.mkdir(parents=True,exist_ok=True)
shapes={'owner32':('u64',0),'padded32':('u8',0),'owner64':('u64',4),'owner128':('u64',12)}
for name in list(shapes)+['u8','i32','float64','usize']:
    d=out/name;d.mkdir(exist_ok=True)
    source=(base/'exchange.rails').read_text()
    if name in shapes:
        rank,count=shapes[name]
        extra=''.join(', x'+str(i)+': u64' for i in range(count))
        source=source.replace('rank: u64, id: string',f'rank: {rank}, id: string'+extra)
        rust=(base/'baseline.rs').read_text().replace('rank: u64,','rank: '+rank+',')
        rust=rust.replace('    id: OwnedString,','    id: OwnedString,'+''.join(f'\n    x{i}: u64,' for i in range(count)))
        (d/'baseline.rs').write_text(rust)
        c=(base/'measure.c').read_text().replace('initial[i] = (Row){i, {id, 1, 1}};', 'initial[i] = (Row){.rank = ('+('uint8_t' if rank=='u8' else 'uint64_t')+')i, .id = {id, 1, 1}'+''.join(', .x'+str(i)+' = i * '+str(2*i+1)+'u + '+str(i+1) for i in range(count))+'};')
        c=c.replace('assert(storage[i].id.len == 1', ''.join('assert(storage[i].x'+str(i)+' == wanted->x'+str(i)+');\n                ' for i in range(count))+'assert(storage[i].id.len == 1')
        c=c.replace('sizeof(Row) == 32','sizeof(Row) == '+str(32+8*count))
        if rank=='u8':
            c=c.replace('#include <stdlib.h>','#include <stdlib.h>\n#include <stddef.h>')
            c=c.replace('    puts("rows,','    _Static_assert(offsetof(Row, id) > 1, "padding before the owning field");\n    puts("rows,')
        (d/'measure.c').write_text(c)
    else:
        source=source[source.index('pub control exchange'):].replace('[row]','['+({'float64':'f64'}.get(name,name))+']')
    file=d/'exchange.rails';file.write_text(source)
    sp.run([compiler,'check',file],check=True)
    ir=sp.check_output([compiler,'emit-llvm',file,'--usize','64'],text=True)
    header=sp.check_output([compiler,'emit-c',file,'--usize','64'],text=True);(d/'exchange.h').write_text(header)
    (d/'new.ll').write_text(ir)
    pat=re.compile(r'  (?P<saved>%r\d+) = load (?P<ty>[^,]+), ptr (?P<left>%r\d+)\n  call void @llvm.memcpy.p0.p0.i64\(ptr (?P=left), ptr (?P<right>%r\d+), [^\n]+\n  store (?P=ty) (?P=saved), ptr (?P=right)')
    m,=pat.finditer(ir)
    old=(f"  {m['saved']} = load {m['ty']}, ptr {m['left']}\n  %old.other = load {m['ty']}, ptr {m['right']}\n"
         f"  store {m['ty']} %old.other, ptr {m['left']}\n  store {m['ty']} {m['saved']}, ptr {m['right']}")
    (d/'old.ll').write_text(ir.replace(m[0],old))
