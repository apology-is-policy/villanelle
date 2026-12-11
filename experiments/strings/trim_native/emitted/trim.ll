; Villanelle v2 Phase 4 typed LLVM IR (usize_bits = 64)

%vn2.string = type { ptr, i64, i64 }
%vn2.vec = type { ptr, i64, i64 }
%vn2.map = type { ptr, i64, i64 }
%vn2.slice = type { ptr, i64 }
%vn2.outcome.0 = type { i32, [3 x i64] }
%vn2.outcome.0.a0 = type { %vn2.string }

declare ptr @malloc(i64)
declare ptr @realloc(ptr, i64)
declare void @free(ptr)
declare ptr @memcpy(ptr, ptr, i64)
declare ptr @memmove(ptr, ptr, i64)
declare i32 @memcmp(ptr, ptr, i64)

define internal fastcc i32 @vn2_ctrl_0(ptr align 8 dereferenceable(24) %p0, ptr %out_0_0) nounwind {
entry:
  %slot_0 = alloca ptr
  store ptr %p0, ptr %slot_0
  br label %b0_entry
b0_entry:
  br label %b0_s0
b0_s0:
  %r0 = load ptr, ptr %slot_0
  %r1 = call fastcc %vn2.string @vn2_str_trim(ptr %r0)
  store %vn2.string %r1, ptr %out_0_0
  ret i32 0
b0_end:
  unreachable
}

define i32 @vn2_call_stripped(ptr align 8 dereferenceable(24) %p0, ptr %c_out_0_0) nounwind {
entry:
  %tag = call fastcc i32 @vn2_ctrl_0(ptr %p0, ptr %c_out_0_0)
  ret i32 %tag
}

declare void @llvm.trap()

define internal void @vn2_exhaust() cold noreturn nounwind {
  call void @llvm.trap()
  unreachable
}

define internal fastcc void @vn2_str_drop(ptr %s) nounwind {
entry:
  %p_p = getelementptr %vn2.string, ptr %s, i32 0, i32 0
  %c_p = getelementptr %vn2.string, ptr %s, i32 0, i32 2
  %cap = load i64, ptr %c_p
  %owned = icmp ne i64 %cap, 0
  br i1 %owned, label %do_free, label %done
do_free:
  %p = load ptr, ptr %p_p
  call void @free(ptr %p)
  br label %done
done:
  ret void
}

define internal fastcc %vn2.string @vn2_str_clone(ptr %s) nounwind {
entry:
  %v = load %vn2.string, ptr %s
  %cap = extractvalue %vn2.string %v, 2
  %is_heap = icmp ne i64 %cap, 0
  br i1 %is_heap, label %heap_copy, label %ret_static
ret_static:
  ret %vn2.string %v
heap_copy:
  %p = extractvalue %vn2.string %v, 0
  %len = extractvalue %vn2.string %v, 1
  %is_empty = icmp eq i64 %len, 0
  br i1 %is_empty, label %ret_empty, label %alloc
ret_empty:
  ret %vn2.string zeroinitializer
alloc:
  %new_cap = add i64 %len, 1
  %buf = call ptr @malloc(i64 %new_cap)
  %buf_null = icmp eq ptr %buf, null
  %buf_sized = icmp ne i64 %new_cap, 0
  %buf_refused = and i1 %buf_null, %buf_sized
  br i1 %buf_refused, label %buf_exhausted, label %buf_given
buf_exhausted:
  call void @vn2_exhaust()
  unreachable
buf_given:
  call ptr @memcpy(ptr %buf, ptr %p, i64 %len)
  %nul = getelementptr i8, ptr %buf, i64 %len
  store i8 0, ptr %nul
  %s0 = insertvalue %vn2.string undef, ptr %buf, 0
  %s1 = insertvalue %vn2.string %s0, i64 %len, 1
  %s2 = insertvalue %vn2.string %s1, i64 %new_cap, 2
  ret %vn2.string %s2
}

define internal fastcc i1 @vn2_str_eq(ptr %a, ptr %b) nounwind {
entry:
  %va = load %vn2.string, ptr %a
  %vb = load %vn2.string, ptr %b
  %la = extractvalue %vn2.string %va, 1
  %lb = extractvalue %vn2.string %vb, 1
  %same_len = icmp eq i64 %la, %lb
  br i1 %same_len, label %chk_zero, label %diff
chk_zero:
  %is_z = icmp eq i64 %la, 0
  br i1 %is_z, label %same, label %cmp_bytes
cmp_bytes:
  %pa = extractvalue %vn2.string %va, 0
  %pb = extractvalue %vn2.string %vb, 0
  %rc = call i32 @memcmp(ptr %pa, ptr %pb, i64 %la)
  %eq = icmp eq i32 %rc, 0
  ret i1 %eq
same:
  ret i1 true
diff:
  ret i1 false
}

define internal fastcc i32 @vn2_str_cmp(ptr %a, ptr %b) nounwind {
entry:
  %va = load %vn2.string, ptr %a
  %vb = load %vn2.string, ptr %b
  %la = extractvalue %vn2.string %va, 1
  %lb = extractvalue %vn2.string %vb, 1
  %a_lt = icmp ult i64 %la, %lb
  %minl = select i1 %a_lt, i64 %la, i64 %lb
  %has = icmp ne i64 %minl, 0
  br i1 %has, label %do_memcmp, label %cmp_len
do_memcmp:
  %pa = extractvalue %vn2.string %va, 0
  %pb = extractvalue %vn2.string %vb, 0
  %mc = call i32 @memcmp(ptr %pa, ptr %pb, i64 %minl)
  %nz = icmp ne i32 %mc, 0
  br i1 %nz, label %ret_mc, label %cmp_len
ret_mc:
  ret i32 %mc
cmp_len:
  %eq = icmp eq i64 %la, %lb
  br i1 %eq, label %ret_zero, label %not_eq
ret_zero:
  ret i32 0
not_eq:
  %res = select i1 %a_lt, i32 -1, i32 1
  ret i32 %res
}

; Width in bytes of a Unicode White_Space scalar immediately following or
; preceding the boundary. The caller supplies the nonempty remaining span.
; Examine individual bytes so unaligned strings and either endianness agree.
define internal fastcc i64 @vn2_trim_width(ptr %boundary, i64 %available, i1 %back) nounwind {
entry:
  %edge.offset = select i1 %back, i64 -1, i64 0
  %edge.ptr = getelementptr i8, ptr %boundary, i64 %edge.offset
  %edge = load i8, ptr %edge.ptr
  %ascii = icmp ult i8 %edge, 128
  br i1 %ascii, label %one, label %check.two
one:
  ; U+0009 through U+000D and U+0020.
  %relative = sub i8 %edge, 9
  %control = icmp ult i8 %relative, 5
  %space = icmp eq i8 %edge, 32
  %match.one = or i1 %control, %space
  %width.one = zext i1 %match.one to i64
  ret i64 %width.one
check.two:
  %has.two = icmp uge i64 %available, 2
  br i1 %has.two, label %two, label %none
two:
  ; U+0085 (C2 85) and U+00A0 (C2 A0).
  %two.offset = select i1 %back, i64 -2, i64 0
  %two.ptr = getelementptr i8, ptr %boundary, i64 %two.offset
  %two.first = load i8, ptr %two.ptr
  %two.next = getelementptr i8, ptr %two.ptr, i64 1
  %two.last = load i8, ptr %two.next
  %c2 = icmp eq i8 %two.first, 194
  %nel = icmp eq i8 %two.last, 133
  %nbsp = icmp eq i8 %two.last, 160
  %tail.two = or i1 %nel, %nbsp
  %match.two = and i1 %c2, %tail.two
  br i1 %match.two, label %width.two, label %check.three
width.two:
  ret i64 2
check.three:
  %has.three = icmp uge i64 %available, 3
  br i1 %has.three, label %three, label %none
three:
  %three.offset = select i1 %back, i64 -3, i64 0
  %three.ptr = getelementptr i8, ptr %boundary, i64 %three.offset
  %first.ptr = getelementptr i8, ptr %three.ptr, i64 1
  %last.ptr = getelementptr i8, ptr %three.ptr, i64 2
  %a = load i8, ptr %three.ptr
  %b = load i8, ptr %first.ptr
  %c = load i8, ptr %last.ptr
  %x = zext i8 %a to i32
  %y = zext i8 %b to i32
  %z = zext i8 %c to i32
  %high = shl i32 %x, 16
  %middle = shl i32 %y, 8
  %top = or i32 %high, %middle
  %bytes = or i32 %top, %z
  ; Compare the packed UTF-8 bytes, including every leading/continuation bit.
  switch i32 %bytes, label %range [
    i32 14785152, label %width.three ; U+1680
    i32 14844072, label %width.three ; U+2028
    i32 14844073, label %width.three ; U+2029
    i32 14844079, label %width.three ; U+202F
    i32 14844319, label %width.three ; U+205F
    i32 14909568, label %width.three ; U+3000
  ]
range:
  ; U+2000 through U+200A have consecutive three-byte encodings.
  %relative.three = sub i32 %bytes, 14844032
  %match.range = icmp ult i32 %relative.three, 11
  br i1 %match.range, label %width.three, label %none
width.three:
  ret i64 3
none:
  ret i64 0
}

define internal fastcc %vn2.string @vn2_str_trim(ptr %s) nounwind {
entry:
  %v = load %vn2.string, ptr %s
  %p = extractvalue %vn2.string %v, 0
  %len = extractvalue %vn2.string %v, 1
  br label %leading
leading:
  %fs = phi i64 [ 0, %entry ], [ %advanced, %lead.next ]
  %remaining = sub i64 %len, %fs
  %empty = icmp eq i64 %remaining, 0
  br i1 %empty, label %ret_z, label %lead.check
lead.check:
  %first = getelementptr i8, ptr %p, i64 %fs
  %left.width = call fastcc i64 @vn2_trim_width(ptr %first, i64 %remaining, i1 false)
  %keep.first = icmp eq i64 %left.width, 0
  br i1 %keep.first, label %trailing, label %lead.next
lead.next:
  %advanced = add i64 %fs, %left.width
  br label %leading
trailing:
  %fe = phi i64 [ %len, %lead.check ], [ %retreated, %trail.next ]
  %nlen = sub i64 %fe, %fs
  %past = getelementptr i8, ptr %p, i64 %fe
  %right.width = call fastcc i64 @vn2_trim_width(ptr %past, i64 %nlen, i1 true)
  %keep.last = icmp eq i64 %right.width, 0
  br i1 %keep.last, label %do_alloc, label %trail.next
trail.next:
  %retreated = sub i64 %fe, %right.width
  br label %trailing
ret_z:
  ret %vn2.string zeroinitializer
do_alloc:
  %cap = add i64 %nlen, 1
  %dst = call ptr @malloc(i64 %cap)
  %dst_null = icmp eq ptr %dst, null
  %dst_sized = icmp ne i64 %cap, 0
  %dst_refused = and i1 %dst_null, %dst_sized
  br i1 %dst_refused, label %dst_exhausted, label %dst_given
dst_exhausted:
  call void @vn2_exhaust()
  unreachable
dst_given:
  %src = getelementptr i8, ptr %p, i64 %fs
  call ptr @memcpy(ptr %dst, ptr %src, i64 %nlen)
  %zpos = getelementptr i8, ptr %dst, i64 %nlen
  store i8 0, ptr %zpos
  %r0 = insertvalue %vn2.string undef, ptr %dst, 0
  %r1 = insertvalue %vn2.string %r0, i64 %nlen, 1
  %r2 = insertvalue %vn2.string %r1, i64 %cap, 2
  ret %vn2.string %r2
}
