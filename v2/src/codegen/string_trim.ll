; Width in bytes of a non-ASCII Unicode White_Space scalar immediately following or
; preceding the boundary. The caller supplies the nonempty remaining span.
; Examine individual bytes so unaligned strings and either endianness agree.
define internal fastcc USIZE @vn2_trim_unicode_width(ptr %boundary, USIZE %available, i1 %back) nounwind {
entry:
  %has.two = icmp uge USIZE %available, 2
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
  ret USIZE 2
check.three:
  %has.three = icmp uge USIZE %available, 3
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
  ret USIZE 3
none:
  ret USIZE 0
}

; Walk from one edge toward the other. The direction is constant at each
; call. Only a multibyte edge needs the size of the remaining span.
define internal fastcc ptr @vn2_trim_edge(ptr %start, ptr %limit, i1 %back) alwaysinline nounwind {
entry:
  %byte.offset = select i1 %back, i64 -1, i64 0
  %ascii.step = select i1 %back, i64 -1, i64 1
  br label %scan
scan:
  %current = phi ptr [ %start, %entry ], [ %ascii.next, %ascii.skip ], [ %wide.next, %wide.skip ]
  %finished = icmp eq ptr %current, %limit
  br i1 %finished, label %done, label %inspect
inspect:
  %edge = getelementptr i8, ptr %current, i64 %byte.offset
  %byte = load i8, ptr %edge
  %ascii = icmp ult i8 %byte, 128
  br i1 %ascii, label %ascii.check, label %wide.check
ascii.check:
  %relative = sub i8 %byte, 9
  %control = icmp ult i8 %relative, 5
  %space = icmp eq i8 %byte, 32
  %blank = or i1 %control, %space
  br i1 %blank, label %ascii.skip, label %done
ascii.skip:
  %ascii.next = getelementptr i8, ptr %current, i64 %ascii.step
  br label %scan
wide.check:
  %a = ptrtoint ptr %current to USIZE
  %b = ptrtoint ptr %limit to USIZE
  %forward.span = sub USIZE %b, %a
  %backward.span = sub USIZE %a, %b
  %remaining = select i1 %back, USIZE %backward.span, USIZE %forward.span
  %width = call fastcc USIZE @vn2_trim_unicode_width(ptr %current, USIZE %remaining, i1 %back)
  %keep = icmp eq USIZE %width, 0
  br i1 %keep, label %done, label %wide.skip
wide.skip:
  %negative = sub USIZE 0, %width
  %step = select i1 %back, USIZE %negative, USIZE %width
  %wide.next = getelementptr i8, ptr %current, USIZE %step
  br label %scan
done:
  ret ptr %current
}
