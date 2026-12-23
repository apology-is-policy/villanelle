"""form.py FORM < module: the module with another body of @vn2_str_cmp."""
import re,sys
H='''define internal fastcc i32 @vn2_str_cmp(ptr %a, ptr %b) nounwind {
entry:
  %va = load %vn2.string, ptr %a
  %vb = load %vn2.string, ptr %b
  %la = extractvalue %vn2.string %va, 1
  %lb = extractvalue %vn2.string %vb, 1
  %a_lt = icmp ult i64 %la, %lb
  %minl = select i1 %a_lt, i64 %la, i64 %lb
  %pa = extractvalue %vn2.string %va, 0
  %pb = extractvalue %vn2.string %vb, 0
  %mc = call i32 @memcmp(ptr %pa, ptr %pb, i64 %minl)
'''
LEN='''  %a_gt = icmp ugt i64 %la, %lb
  %gt = zext i1 %a_gt to i32
  %lt = zext i1 %a_lt to i32
  %by_len = sub i32 %gt, %lt
'''
F={
 'one':H+LEN+'''  %same = icmp eq i32 %mc, 0
  %res = select i1 %same, i32 %by_len, i32 %mc
  ret i32 %res
}
''',
 'two':H+'''  %nz = icmp ne i32 %mc, 0
  br i1 %nz, label %bytes, label %length
bytes:
  ret i32 %mc
length:
'''+LEN+'''  ret i32 %by_len
}
''',
 'three':H+'''  %nz = icmp ne i32 %mc, 0
  br i1 %nz, label %bytes, label %length
bytes:
  ret i32 %mc
length:
  %eq = icmp eq i64 %la, %lb
  br i1 %eq, label %zero, label %other
zero:
  ret i32 0
other:
  %r = select i1 %a_lt, i32 -1, i32 1
  ret i32 %r
}
''',
}
F['weighted']=F['two'].replace('label %bytes, label %length\n','label %bytes, label %length, !prof !{!"branch_weights", i32 2000, i32 1}\n')
W=', !prof !{!"branch_weights", i32 2000, i32 1}\n'
F['guarded']=F['weighted'].replace('  %pa = extract','  %has = icmp ne i64 %minl, 0\n  br i1 %has, label %do, label %length'+W+'do:\n  %pa = extract')
t=sys.stdin.read(); f=sys.argv[1]
if f!='old':
    t,n=re.subn(r'define internal fastcc i32 @vn2_str_cmp\(.*?\n}\n',lambda m:F[f],t,flags=re.S); assert n==1,n
sys.stdout.write(t)
