; The length of the longest prefix of the `len` bytes at `data` that is
; well-formed UTF-8 (the table of [E-AsText]): `len` where all of them are.
; A byte is read alone, or as one of sixteen or of thirty-two that are
; tested for a high bit together, so unaligned bytes and either byte order
; give one answer.
define internal fastcc USIZE @vn2_utf8_prefix(ptr %data, USIZE %len) nounwind {
entry:
  br label %next
next:
  %i = phi USIZE [ 0, %entry ], [ %j, %bytes ], [ %j, %bytes.load ], [ %i.two, %two ], [ %i.three, %three ], [ %i.four, %four ]
  %more = icmp ult USIZE %i, %len
  br i1 %more, label %lead, label %end
lead:
  %p = getelementptr i8, ptr %data, USIZE %i
  %b0 = load i8, ptr %p
  %ascii = icmp sgt i8 %b0, -1
  br i1 %ascii, label %words, label %multi
; Sixteen bytes that have no high bit, and after them thirty-two at a time
; while none has it, and sixteen once more.
words:
  %w.left = sub USIZE %len, %i
  %w.room = icmp uge USIZE %w.left, 16
  br i1 %w.room, label %words.load, label %bytes
words.load:
  %w.q = getelementptr i8, ptr %p, USIZE 8
  %w.a = load i64, ptr %p, align 1
  %w.b = load i64, ptr %w.q, align 1
  %w.or = or i64 %w.a, %w.b
  %w.high = and i64 %w.or, -9187201950435737472
  %w.clean = icmp eq i64 %w.high, 0
  br i1 %w.clean, label %words.clean, label %bytes
words.clean:
  %w.next = add USIZE %i, 16
  %c.left = sub USIZE %w.left, 16
  %c.room = icmp uge USIZE %c.left, 16
; The weights place `bytes` next in the code: where fewer than sixteen bytes
; are left after the first sixteen, no branch is taken to reach it, as none
; was when sixteen bytes at a time were all that this read, and a longer
; text takes one branch more, once.
  br i1 %c.room, label %long, label %bytes, !prof !{!"branch_weights", i32 1, i32 2000}
long:
  %g.room = icmp uge USIZE %c.left, 32
  br i1 %g.room, label %pairs.load, label %last.load
pairs.load:
  %q = phi USIZE [ %w.next, %long ], [ %q.next, %pairs.clean ]
  %q.p = getelementptr i8, ptr %data, USIZE %q
  %q.p1 = getelementptr i8, ptr %q.p, USIZE 8
  %q.p2 = getelementptr i8, ptr %q.p, USIZE 16
  %q.p3 = getelementptr i8, ptr %q.p, USIZE 24
  %q.a = load i64, ptr %q.p, align 1
  %q.b = load i64, ptr %q.p1, align 1
  %q.c = load i64, ptr %q.p2, align 1
  %q.d = load i64, ptr %q.p3, align 1
  %q.ab = or i64 %q.a, %q.b
  %q.cd = or i64 %q.c, %q.d
  %q.or = or i64 %q.ab, %q.cd
  %q.high = and i64 %q.or, -9187201950435737472
  %q.clean = icmp eq i64 %q.high, 0
  br i1 %q.clean, label %pairs.clean, label %last.load
pairs.clean:
  %q.next = add USIZE %q, 32
  %q.left = sub USIZE %len, %q.next
  %q.room = icmp uge USIZE %q.left, 32
  br i1 %q.room, label %pairs.load, label %last
last:
  %l.room = icmp uge USIZE %q.left, 16
  br i1 %l.room, label %last.load, label %bytes
last.load:
  %l = phi USIZE [ %w.next, %long ], [ %q, %pairs.load ], [ %q.next, %last ]
  %l.p = getelementptr i8, ptr %data, USIZE %l
  %l.q = getelementptr i8, ptr %l.p, USIZE 8
  %l.a = load i64, ptr %l.p, align 1
  %l.b = load i64, ptr %l.q, align 1
  %l.or = or i64 %l.a, %l.b
  %l.high = and i64 %l.or, -9187201950435737472
  %l.clean = icmp eq i64 %l.high, 0
  %l.next = add USIZE %l, 16
  %l.end = select i1 %l.clean, USIZE %l.next, USIZE %l
  br label %bytes
; Then byte by byte to the first that has it, or the end.
bytes:
  %j = phi USIZE [ %i, %words ], [ %i, %words.load ], [ %w.next, %words.clean ], [ %q.next, %last ], [ %l.end, %last.load ], [ %j.next, %bytes.ascii ]
  %j.more = icmp ult USIZE %j, %len
  br i1 %j.more, label %bytes.load, label %next
bytes.load:
  %j.p = getelementptr i8, ptr %data, USIZE %j
  %j.b = load i8, ptr %j.p
  %j.ascii = icmp sgt i8 %j.b, -1
  br i1 %j.ascii, label %bytes.ascii, label %next
bytes.ascii:
  %j.next = add USIZE %j, 1
  br label %bytes
; A scalar of two, three or four bytes: the lead says how many follow.
multi:
  %left = sub USIZE %len, %i
  %is.two = icmp ult i8 %b0, -32
  br i1 %is.two, label %two.lead, label %wide
two.lead:
  %two.low = icmp uge i8 %b0, -62
  %two.room = icmp uge USIZE %left, 2
  %two.may = and i1 %two.low, %two.room
  br i1 %two.may, label %two.read, label %end
two.read:
  %two.p = getelementptr i8, ptr %p, USIZE 1
  %two.b = load i8, ptr %two.p
  %two.ok = icmp slt i8 %two.b, -64
  br i1 %two.ok, label %two, label %end
two:
  %i.two = add USIZE %i, 2
  br label %next
wide:
  %is.three = icmp ult i8 %b0, -16
  br i1 %is.three, label %three.lead, label %four.lead
three.lead:
  %three.room = icmp uge USIZE %left, 3
  br i1 %three.room, label %three.read, label %end
; Three bytes: the first two, as one number, are E0 A0 at least (below it
; the scalar is less than U+0800, which fewer bytes encode) and none of
; ED A0 to ED BF (U+D800 to U+DFFF, which are no scalars); the second and
; the third each begin with the bits 10, which one mask tests in both.
three.read:
  %three.p1 = getelementptr i8, ptr %p, USIZE 1
  %three.p2 = getelementptr i8, ptr %p, USIZE 2
  %three.b1 = load i8, ptr %three.p1
  %three.b2 = load i8, ptr %three.p2
  %three.z0 = zext i8 %b0 to i32
  %three.z1 = zext i8 %three.b1 to i32
  %three.z2 = zext i8 %three.b2 to i32
  %three.s0 = shl i32 %three.z0, 8
  %three.pair = or i32 %three.s0, %three.z1
  %three.long = icmp uge i32 %three.pair, 57504
  %three.off = sub i32 %three.pair, 60832
  %three.scalar = icmp ugt i32 %three.off, 31
  %three.s2 = shl i32 %three.z2, 8
  %three.rest = or i32 %three.s2, %three.z1
  %three.bits = and i32 %three.rest, 49344
  %three.cont = icmp eq i32 %three.bits, 32896
  %three.a = and i1 %three.long, %three.scalar
  %three.ok = and i1 %three.a, %three.cont
  br i1 %three.ok, label %three, label %end
three:
  %i.three = add USIZE %i, 3
  br label %next
four.lead:
  %four.room = icmp uge USIZE %left, 4
  br i1 %four.room, label %four.read, label %end
; Four bytes: the first two, as one number, are F0 90 to F4 8F (U+10000 to
; U+10FFFF), and each of the other three begins with the bits 10.
four.read:
  %four.p1 = getelementptr i8, ptr %p, USIZE 1
  %four.p2 = getelementptr i8, ptr %p, USIZE 2
  %four.p3 = getelementptr i8, ptr %p, USIZE 3
  %four.b1 = load i8, ptr %four.p1
  %four.b2 = load i8, ptr %four.p2
  %four.b3 = load i8, ptr %four.p3
  %four.z0 = zext i8 %b0 to i32
  %four.z1 = zext i8 %four.b1 to i32
  %four.z2 = zext i8 %four.b2 to i32
  %four.z3 = zext i8 %four.b3 to i32
  %four.s0 = shl i32 %four.z0, 8
  %four.pair = or i32 %four.s0, %four.z1
  %four.off = sub i32 %four.pair, 61584
  %four.scalar = icmp ule i32 %four.off, 1023
  %four.s2 = shl i32 %four.z2, 8
  %four.s3 = shl i32 %four.z3, 16
  %four.r1 = or i32 %four.z1, %four.s2
  %four.rest = or i32 %four.r1, %four.s3
  %four.bits = and i32 %four.rest, 12632256
  %four.cont = icmp eq i32 %four.bits, 8421504
  %four.ok = and i1 %four.scalar, %four.cont
  br i1 %four.ok, label %four, label %end
four:
  %i.four = add USIZE %i, 4
  br label %next
end:
  %valid = phi USIZE [ %len, %next ], [ %i, %two.lead ], [ %i, %two.read ], [ %i, %three.lead ], [ %i, %three.read ], [ %i, %four.lead ], [ %i, %four.read ]
  ret USIZE %valid
}
