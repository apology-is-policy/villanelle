"""Rewrites each `take` of an emitted module so that it asks first whether the vector is a rest already."""
import re,sys
s=open(sys.argv[1]).read()
P=re.compile(r'''(take_item_\d+):
  (%r\d+) = icmp eq i64 (%\w+), 0
  br i1 \2, label %(take_own_\d+), label %(take_go_\d+)
\4:
  (%r\d+) = call preserve_mostcc ptr @vn2_vec_own\((.*?)\)
  br label %\5
\5:
  (%r\d+) = phi ptr \[ (%\w+), %\1 \], \[ \6, %\4 \]
(.*?)  (%r\d+) = icmp slt i64 \3, 0
  (%r\d+) = add i64 \3, 1
  (%r\d+) = select i1 \11, i64 \12, i64 -9223372036854775807
''',re.S)
n=0
def f(m):
    global n; n+=1
    item,isz,cap,own,go,owned,args,data,src,mid,isneg,plus,new=m.groups(); k=item.split('_')[-1]
    return f'''{item}:
  {isneg} = icmp slt i64 {cap}, 0
  br i1 {isneg}, label %take_rest_{k}, label %take_whole_{k}, !prof !9999
take_whole_{k}:
  {isz} = icmp eq i64 {cap}, 0
  br i1 {isz}, label %{own}, label %take_first_{k}
{own}:
  {owned} = call preserve_mostcc ptr @vn2_vec_own({args})
  br label %take_first_{k}
take_first_{k}:
  %take_data_{k} = phi ptr [ {src}, %take_whole_{k} ], [ {owned}, %{own} ]
  br label %{go}
take_rest_{k}:
  {plus} = add nuw i64 {cap}, 1
  br label %{go}
{go}:
  {data} = phi ptr [ {src}, %take_rest_{k} ], [ %take_data_{k}, %take_first_{k} ]
  {new} = phi i64 [ {plus}, %take_rest_{k} ], [ -9223372036854775807, %take_first_{k} ]
{mid}'''
s=P.sub(f,s)+'\n!9999 = !{!"branch_weights", i32 2000, i32 1}\n'
open(sys.argv[2],'w').write(s); print(n,'takes')
