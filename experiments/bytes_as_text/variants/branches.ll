
; The length of the longest prefix of the `len` bytes at `data` that is
; well-formed UTF-8 (the table of [E-AsText]): `len` where all of them are.
; A byte is read alone, or as one of sixteen that are tested for a high bit
; together, so unaligned bytes and either byte order give one answer.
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
; Sixteen bytes at a time while none has its high bit.
words:
  %w = phi USIZE [ %i, %lead ], [ %w.next, %words.clean ]
  %w.left = sub USIZE %len, %w
  %w.room = icmp uge USIZE %w.left, 16
  br i1 %w.room, label %words.load, label %bytes
words.load:
  %w.p = getelementptr i8, ptr %data, USIZE %w
  %w.q = getelementptr i8, ptr %w.p, USIZE 8
  %w.a = load i64, ptr %w.p, align 1
  %w.b = load i64, ptr %w.q, align 1
  %w.or = or i64 %w.a, %w.b
  %w.high = and i64 %w.or, -9187201950435737472
  %w.clean = icmp eq i64 %w.high, 0
  br i1 %w.clean, label %words.clean, label %bytes
words.clean:
  %w.next = add USIZE %w, 16
  br label %words
; Then byte by byte to the first that has it, or the end.
bytes:
  %j = phi USIZE [ %w, %words ], [ %w, %words.load ], [ %j.next, %bytes.ascii ]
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
; A scalar of two, three or four bytes: the lead says how many follow and
; between which bounds the second lies; the others are 80 to BF.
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
three.read:
  %three.p1 = getelementptr i8, ptr %p, USIZE 1
  %three.b1 = load i8, ptr %three.p1
  %three.e0 = icmp eq i8 %b0, -32
  br i1 %three.e0, label %three.first, label %three.later
three.first:
  %three.first.d = and i8 %three.b1, -32
  %three.first.ok = icmp eq i8 %three.first.d, -96
  br i1 %three.first.ok, label %three.tail, label %end
three.later:
  %three.ed = icmp eq i8 %b0, -19
  br i1 %three.ed, label %three.last, label %three.middle
three.last:
  %three.last.ok = icmp slt i8 %three.b1, -96
  br i1 %three.last.ok, label %three.tail, label %end
three.middle:
  %three.middle.ok = icmp slt i8 %three.b1, -64
  br i1 %three.middle.ok, label %three.tail, label %end
three.tail:
  %three.p2 = getelementptr i8, ptr %p, USIZE 2
  %three.b2 = load i8, ptr %three.p2
  %three.c2 = icmp slt i8 %three.b2, -64
  br i1 %three.c2, label %three, label %end
three:
  %i.three = add USIZE %i, 3
  br label %next
four.lead:
  %four.max = icmp ule i8 %b0, -12
  %four.room = icmp uge USIZE %left, 4
  %four.may = and i1 %four.max, %four.room
  br i1 %four.may, label %four.read, label %end
four.read:
  %four.p1 = getelementptr i8, ptr %p, USIZE 1
  %four.b1 = load i8, ptr %four.p1
  %four.f0 = icmp eq i8 %b0, -16
  br i1 %four.f0, label %four.first, label %four.later
four.first:
  %four.first.d = sub i8 %four.b1, -112
  %four.first.ok = icmp ult i8 %four.first.d, 48
  br i1 %four.first.ok, label %four.tail, label %end
four.later:
  %four.f4 = icmp eq i8 %b0, -12
  br i1 %four.f4, label %four.last, label %four.middle
four.last:
  %four.last.ok = icmp slt i8 %four.b1, -112
  br i1 %four.last.ok, label %four.tail, label %end
four.middle:
  %four.middle.ok = icmp slt i8 %four.b1, -64
  br i1 %four.middle.ok, label %four.tail, label %end
four.tail:
  %four.p2 = getelementptr i8, ptr %p, USIZE 2
  %four.b2 = load i8, ptr %four.p2
  %four.c2 = icmp slt i8 %four.b2, -64
  br i1 %four.c2, label %four.third, label %end
four.third:
  %four.p3 = getelementptr i8, ptr %p, USIZE 3
  %four.b3 = load i8, ptr %four.p3
  %four.c3 = icmp slt i8 %four.b3, -64
  br i1 %four.c3, label %four, label %end
four:
  %i.four = add USIZE %i, 4
  br label %next
end:
  %valid = phi USIZE [ %len, %next ], [ %i, %two.lead ], [ %i, %two.read ], [ %i, %three.lead ], [ %i, %three.first ], [ %i, %three.last ], [ %i, %three.middle ], [ %i, %three.tail ], [ %i, %four.lead ], [ %i, %four.first ], [ %i, %four.last ], [ %i, %four.middle ], [ %i, %four.tail ], [ %i, %four.third ]
  ret USIZE %valid
}
