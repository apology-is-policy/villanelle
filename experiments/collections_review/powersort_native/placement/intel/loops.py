"""The small loops of an objdump listing, and how many 64-byte lines each lies on at the four places. Usage: loops.py LISTING"""
import re,sys
f=sys.argv[1]; ins=[]; fn=None
for l in open(f):
    m=re.match(r"^([0-9a-f]+) <(.*)>:",l)
    if m: fn=m[2]; continue
    m=re.match(r"^\s*([0-9a-f]+):\t([0-9a-f ]+?)\s*(?:\t(.*))?$",l)
    if m and m[3]: ins.append((int(m[1],16),len(m[2].split()),m[3].strip(),fn))
    elif m: a=ins[-1]; ins[-1]=(a[0],a[1]+len(m[2].split()),a[2],a[3])
at={(i[0],i[3]):k for k,i in enumerate(ins)}
for k,(a,n,t,fn) in enumerate(ins):
    m=re.match(r"j\w+\s+([0-9a-f]+)\b",t)
    if m and (b:=int(m[1],16))<=a and (b,fn) in at:
        size=a+n-b; body=ins[at[b,fn]:k+1]
        if size<=128 and not any("call" in i[2] for i in body):
            lines=[len({(x+s)//64 for x in (b,a+n-1)}) if size<=64 else (a+n-1+s)//64-(b+s)//64+1 for s in (0,16,32,48)]
            print(f"{fn[:44]:44} {b:#x}..{a+n:#x} {size:3} bytes {len(body):2} ins; 64-byte lines at shift 0,16,32,48: {lines}")
