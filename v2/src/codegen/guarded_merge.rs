//! Native body of the library's sealed adjacent merge. The smaller run lives
//! in an otherwise empty scratch vector. Between comparisons, the gap left
//! among the elements of the input is exactly as long as the remaining buffer.
//! Closing that gap recovers the reference's permutation even on termination.
use super::{IrEmitter, RuntimeRegistry, emit_grown_capacity, emit_storage_check, type_size_align};
use crate::typed::{ControlId, Kind, Program, Type};
use std::fmt::Write as _;

pub(super) fn emit<'a>(
    out: &mut String,
    program: &'a Program,
    reg: &mut RuntimeRegistry<'a>,
    id: ControlId,
    compare: ControlId,
    term_tys: &[Option<Type>],
) {
    let merge = &program.controls[id];
    let cmp = &program.controls[compare];
    let Type::Ref(_, vector) = &merge.parameters[0].ty else {
        unreachable!()
    };
    let Type::Vector(item) = &**vector else {
        unreachable!()
    };
    reg.needed_vec_grow = true; // Includes @vn2_vec_front for an empty tail.
    reg.needed_intrinsics
        .insert("declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)".into());
    let mut em = IrEmitter::new(program, reg);
    let u = em.usize_ty();
    let ll = em.llvm_ty(item);
    let rule_ty = em.llvm_ty(&merge.parameters[5].ty);
    let receiver = merge.parameters[5].ty.deref_type();
    let rule_attrs =
        if program.kind(receiver) == Kind::Copy && !program.contains_borrow_or_view(receiver) {
            // This shared receiver consists of plain copyable fields. None can
            // change while the runs are lent exclusively; LLVM may retain their
            // values across a comparison and a raw movement into the gap.
            let (size, align) = type_size_align(program, receiver, em.reg.usize_bits);
            format!("noalias readonly align {align} dereferenceable({size}) ")
        } else {
            String::new()
        };
    let extra = if term_tys[id].is_some() {
        ", ptr %out_term"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "define internal fastcc i32 @vn2_ctrl_{id}(ptr noalias %values, ptr noalias %scratch, {u} %first, {u} %middle, {u} %end, {rule_ty} {rule_attrs}%rule{extra}) nounwind {{\nentry:"
    );
    // An empty run needs no storage, even if a later call will need it.
    let _ = writeln!(
        em.code,
        r#"  %empty.left = icmp eq {u} %first, %middle
  %empty.right = icmp eq {u} %middle, %end
  %empty = or i1 %empty.left, %empty.right
  br i1 %empty, label %merged, label %merge.reserve
merge.reserve:
  %stride = ptrtoint ptr getelementptr ({ll}, ptr null, i32 1) to i64
  %scratch.cap.ptr = getelementptr %vn2.vec, ptr %scratch, i32 0, i32 2
  %cap.before = load {u}, ptr %scratch.cap.ptr
  %tail = icmp slt {u} %cap.before, 0
  br i1 %tail, label %scratch.front, label %scratch.check
scratch.front:
  call fastcc void @vn2_vec_front(ptr %scratch, i64 %stride)
  br label %scratch.check
scratch.check:
  %len.ptr = getelementptr %vn2.vec, ptr %values, i32 0, i32 1
  %len = load {u}, ptr %len.ptr
  %half = lshr {u} %len, 1
  %cap = load {u}, ptr %scratch.cap.ptr
  %fits = icmp uge {u} %cap, %half
  br i1 %fits, label %merge.buffer, label %scratch.reserve
scratch.reserve:"#
    );
    // With no growth factor the shared capacity check requests exactly half
    // of the entire vector. One allocation serves all subsequent merges.
    let (_, bytes) = emit_grown_capacity(&mut em.code, u, "0", "%half", "%stride", "reserve");
    let _ = writeln!(
        em.code,
        r#"  %owned = icmp ne {u} %cap, 0
  br i1 %owned, label %scratch.grow, label %scratch.new
scratch.grow:
  %old = load ptr, ptr %scratch
  %grown = call ptr @realloc(ptr %old, i64 {bytes})
  br label %scratch.install
scratch.new:
  %fresh = call ptr @malloc(i64 {bytes})
  br label %scratch.install
scratch.install:
  %storage = phi ptr [ %grown, %scratch.grow ], [ %fresh, %scratch.new ]"#
    );
    emit_storage_check(&mut em.code, "%storage", &bytes, "storage");
    let _ = writeln!(
        em.code,
        r#"  store ptr %storage, ptr %scratch
  store {u} %half, ptr %scratch.cap.ptr
  br label %merge.buffer
merge.buffer:
  %buffer = load ptr, ptr %scratch
  %array = load ptr, ptr %values"#
    );
    let first = em.emit_zext_usize_to_i64("%first");
    let mid = em.emit_zext_usize_to_i64("%middle");
    let end = em.emit_zext_usize_to_i64("%end");
    let _ = writeln!(
        em.code,
        r#"  %base = getelementptr {ll}, ptr %array, i64 {first}
  %split = getelementptr {ll}, ptr %array, i64 {mid}
  %limit = getelementptr {ll}, ptr %array, i64 {end}
  %left = sub i64 {mid}, {first}
  %right = sub i64 {end}, {mid}
  %forward = icmp ule i64 %left, %right
  br i1 %forward, label %front.start, label %back.start"#
    );
    for front in [true, false] {
        let (dir, side, source) = if front {
            ("front", "left", "%base")
        } else {
            ("back", "right", "%split")
        };
        let _ = writeln!(
            em.code,
            r#"{dir}.start:
  %{dir}.bytes = mul i64 %{side}, %stride
  call void @llvm.memcpy.p0.p0.i64(ptr %buffer, ptr {source}, i64 %{dir}.bytes, i1 false)
  br label %{dir}.loop
{dir}.loop:
  %{dir}.held = phi i64 [ %{side}, %{dir}.start ], [ %{dir}.held.next, %{dir}.consume.saved ], [ %{dir}.held, %{dir}.consume.main ]"#
        );
        // Keep the gap and both run cursors, so a hot iteration advances its
        // selected source and its destination by exactly one element.
        if front {
            em.code.push_str(r#"  %front.hole = phi ptr [ %base, %front.start ], [ %front.hole.next, %front.consume.saved ], [ %front.hole.next, %front.consume.main ]
  %front.saved = phi ptr [ %buffer, %front.start ], [ %front.saved.next, %front.consume.saved ], [ %front.saved, %front.consume.main ]
  %front.main = phi ptr [ %split, %front.start ], [ %front.main, %front.consume.saved ], [ %front.main.next, %front.consume.main ]
"#);
        } else {
            em.code.push_str(r#"  %back.hole = phi ptr [ %split, %back.start ], [ %back.hole, %back.consume.saved ], [ %back.main, %back.consume.main ]
"#);
        }
        // All closed element representations occupy at least one byte, even
        // an empty struct. The unbuffered run ends at its sentinel address.
        let (cursor, limit) = if front {
            ("%front.main", "%limit")
        } else {
            ("%back.hole", "%base")
        };
        let _ = writeln!(
            em.code,
            r#"  %{dir}.used = icmp eq i64 %{dir}.held, 0
  br i1 %{dir}.used, label %merged, label %{dir}.gap
{dir}.gap:
  %{dir}.drained = icmp eq ptr {cursor}, {limit}
  br i1 %{dir}.drained, label %{dir}.close, label %{dir}.compare
{dir}.compare:"#
        );
        let (dest, saved, main, left, right) = if front {
            (
                "%front.hole",
                "%front.saved",
                "%front.main",
                "%front.saved",
                "%front.main",
            )
        } else {
            let _ = writeln!(
                em.code,
                r#"  %back.last = sub i64 %back.held, 1
  %back.dest = getelementptr {ll}, ptr %back.hole, i64 %back.last
  %back.saved = getelementptr {ll}, ptr %buffer, i64 %back.last
  %back.main = getelementptr {ll}, ptr %back.hole, i64 -1"#
            );
            (
                "%back.dest",
                "%back.saved",
                "%back.main",
                "%back.main",
                "%back.saved",
            )
        };
        let mut args = vec![format!("{rule_ty} %rule")];
        let ty = &cmp.parameters[1].ty;
        for element in [left, right] {
            let value = em.borrow_at(element, ty);
            args.push(format!("{} {value}", em.llvm_ty(ty)));
        }
        if term_tys[compare].is_some() {
            args.push("ptr %out_term".into());
        }
        // A comparator on a cycle of the call graph takes the limit of the
        // stack (RB30).
        args.extend(em.limit_argument(compare));
        let args = args.join(", ");
        let next_destination = if front {
            format!("  %front.hole.next = getelementptr {ll}, ptr %front.hole, i64 1\n")
        } else {
            String::new()
        };
        // Tags are validated by the seal: before=0, equal=1, after=2.
        // On a tie the algorithm takes the left element going forwards,
        // and the right element going backwards.
        let _ = writeln!(
            em.code,
            r#"  %{dir}.tag = call fastcc i32 @vn2_ctrl_{compare}({args})
  %{dir}.abnormal = icmp slt i32 %{dir}.tag, 0
  br i1 %{dir}.abnormal, label %{dir}.close, label %{dir}.move
{dir}.move:
{next_destination}  %{dir}.take.saved = icmp ne i32 %{dir}.tag, 2
  br i1 %{dir}.take.saved, label %{dir}.consume.saved, label %{dir}.consume.main"#
        );
        for (arm, src) in [("saved", saved), ("main", main)] {
            let _ = writeln!(
                em.code,
                r#"{dir}.consume.{arm}:
  call void @llvm.memcpy.p0.p0.i64(ptr {dest}, ptr {src}, i64 %stride, i1 false)"#
            );
            if front {
                let _ = writeln!(
                    em.code,
                    "  %front.{arm}.next = getelementptr {ll}, ptr {src}, i64 1"
                );
            }
            if arm == "saved" {
                let _ = writeln!(em.code, "  %{dir}.held.next = sub i64 %{dir}.held, 1");
            }
            let _ = writeln!(em.code, "  br label %{dir}.loop");
        }
        let _ = writeln!(
            em.code,
            r#"{dir}.close:
  %{dir}.status = phi i32 [ 0, %{dir}.gap ], [ %{dir}.tag, %{dir}.compare ]
  %{dir}.restore.bytes = mul i64 %{dir}.held, %stride"#
        );
        let remaining = if front { "%front.saved" } else { "%buffer" };
        let _ = writeln!(
            em.code,
            r#"  call void @llvm.memcpy.p0.p0.i64(ptr %{dir}.hole, ptr {remaining}, i64 %{dir}.restore.bytes, i1 false)
  ret i32 %{dir}.status"#
        );
    }
    out.push_str(&em.code);
    out.push_str("merged:\n  ret i32 0\n}\n\n");
}
