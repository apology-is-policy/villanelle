; Villanelle v2 Phase 4 typed LLVM IR (usize_bits = 64)

%vn2.string = type { ptr, i64, i64 }
%vn2.vec = type { ptr, i64, i64 }
%vn2.map = type { ptr, i64, i64 }
%vn2.slice = type { ptr, i64 }
%vn2.struct.0 = type { i64, %vn2.string }

define internal fastcc i32 @vn2_ctrl_0(ptr noalias align 8 dereferenceable(24) %p0, i64 %p1, i64 %p2) nounwind {
entry:
  %slot_0 = alloca ptr
  %slot_1 = alloca i64
  %slot_2 = alloca i64
  store ptr %p0, ptr %slot_0
  store i64 %p1, ptr %slot_1
  store i64 %p2, ptr %slot_2
  br label %b0_entry
b0_entry:
  br label %b0_s0
b0_s0:
  %r0 = load i64, ptr %slot_1
  %r1 = load i64, ptr %slot_2
  %r2 = load ptr, ptr %slot_0
  %r3 = getelementptr %vn2.vec, ptr %r2, i32 0, i32 1
  %r4 = load i64, ptr %r3
  %r5 = icmp ult i64 %r0, %r4
  %r6 = icmp ult i64 %r1, %r4
  %r7 = and i1 %r5, %r6
  %r9 = icmp ne i64 %r0, %r1
  br i1 %r7, label %swap_in_bounds_0, label %swap_out_of_bounds_1
swap_out_of_bounds_1:
  br label %swap_done_3
swap_in_bounds_0:
  br i1 %r9, label %swap_items_2, label %swap_done_3
swap_items_2:
  %r10 = load ptr, ptr %r2
  %r11 = getelementptr %vn2.struct.0, ptr %r10, i64 %r0
  %r12 = getelementptr %vn2.struct.0, ptr %r10, i64 %r1
  %r13 = load %vn2.struct.0, ptr %r11
  call void @llvm.memcpy.p0.p0.i64(ptr %r11, ptr %r12, i64 ptrtoint (ptr getelementptr (%vn2.struct.0, ptr null, i32 1) to i64), i1 false)
  store %vn2.struct.0 %r13, ptr %r12
  br label %swap_done_3
swap_done_3:
  %r8 = phi i32 [ 1, %swap_out_of_bounds_1 ], [ 0, %swap_in_bounds_0 ], [ 0, %swap_items_2 ]
  switch i32 %r8, label %b0_s0_unreach_4 [ i32 0, label %b0_s0_arm0_5 i32 1, label %b0_s0_arm1_6 ]
b0_s0_unreach_4:
  unreachable
b0_s0_arm0_5:
  br label %b0_s1
b0_s0_arm1_6:
  br label %b0_s2
b0_s1:
  ret i32 0
b0_s2:
  ret i32 1
b0_end:
  unreachable
}

define i32 @vn2_call_exchange(ptr align 8 dereferenceable(24) %p0, i64 %p1, i64 %p2) nounwind {
entry:
  %tag = call fastcc i32 @vn2_ctrl_0(ptr %p0, i64 %p1, i64 %p2)
  ret i32 %tag
}

declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)

declare void @llvm.trap()

define internal void @vn2_exhaust() cold noreturn nounwind {
  call void @llvm.trap()
  unreachable
}

