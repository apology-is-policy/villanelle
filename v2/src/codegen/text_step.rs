//! Decode one scalar of a valid UTF-8 owner or borrowed text range.
use super::{ControlBody, Expr, IrEmitter, ReadOperand, VarAccess};
use std::fmt::Write as _;

pub(super) fn emit(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    args: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    let access = VarAccess::ControlSlots(body);
    let text = em.emit_read_operand(&args[0], &access);
    let header = em.read_operand_ptr(&text).to_owned();
    let pos = em.emit_expr(&args[1], &access);
    let offset = em.emit_zext_usize_to_i64(&pos);
    let u = em.usize_ty();
    let p = em.fresh_label("text_step");
    let value_out = &out_slots[0][0];
    let next_out = &out_slots[0][1];
    // UTF-8 validity is an invariant of the text. An arbitrary byte index
    // can still land on a continuation or beyond the end of a contained view.
    let _ = writeln!(
        em.code,
        r#"  %{p}.len.ptr = getelementptr %vn2.string, ptr {header}, i32 0, i32 1
  %{p}.len = load {u}, ptr %{p}.len.ptr
  %{p}.in = icmp ult {u} {pos}, %{p}.len
  br i1 %{p}.in, label %{p}.read, label %{p}.finished
{p}.read:
  %{p}.data = load ptr, ptr {header}
  %{p}.start = getelementptr i8, ptr %{p}.data, i64 {offset}
  %{p}.first = load i8, ptr %{p}.start
  %{p}.lead = zext i8 %{p}.first to i32
  %{p}.ascii = icmp ult i8 %{p}.first, 128
  br i1 %{p}.ascii, label %{p}.found, label %{p}.high
{p}.high:
  %{p}.continuation = icmp ult i8 %{p}.first, 192
  br i1 %{p}.continuation, label %{p}.finished, label %{p}.width
{p}.width:
  %{p}.three = icmp uge i8 %{p}.first, 224
  %{p}.four = icmp uge i8 %{p}.first, 240
  %{p}.long.width = select i1 %{p}.four, {u} 4, {u} 3
  %{p}.n = select i1 %{p}.three, {u} %{p}.long.width, {u} 2
  %{p}.remaining = sub {u} %{p}.len, {pos}
  %{p}.fits = icmp ule {u} %{p}.n, %{p}.remaining
  br i1 %{p}.fits, label %{p}.second, label %{p}.finished
{p}.second:
  %{p}.long.mask = select i1 %{p}.four, i32 7, i32 15
  %{p}.mask = select i1 %{p}.three, i32 %{p}.long.mask, i32 31
  %{p}.head = and i32 %{p}.lead, %{p}.mask"#
    );
    // Read precisely the continuation bytes of this scalar. A narrow load at
    // each position works for unaligned strings and both native byte orders.
    let mut previous = format!("%{p}.head");
    for (offset, name, further) in [
        (1, "second", "three"),
        (2, "third", "four"),
        (3, "fourth", ""),
    ] {
        let _ = writeln!(
            em.code,
            "  %{p}.{name}.ptr = getelementptr i8, ptr %{p}.start, {u} {offset}\n  %{p}.{name}.byte = load i8, ptr %{p}.{name}.ptr\n  %{p}.{name}.wide = zext i8 %{p}.{name}.byte to i32\n  %{p}.{name}.bits = and i32 %{p}.{name}.wide, 63\n  %{p}.{name}.prefix = shl i32 {previous}, 6\n  %{p}.{name}.value = or i32 %{p}.{name}.prefix, %{p}.{name}.bits"
        );
        previous = format!("%{p}.{name}.value");
        match offset {
            1 | 2 => {
                let next = if offset == 1 { "third" } else { "fourth" };
                let _ = writeln!(
                    em.code,
                    "  br i1 %{p}.{further}, label %{p}.{next}, label %{p}.found\n{p}.{next}:"
                );
            }
            _ => {
                let _ = writeln!(em.code, "  br label %{p}.found");
            }
        }
    }
    let _ = writeln!(
        em.code,
        r#"{p}.found:
  %{p}.value = phi i32 [ %{p}.lead, %{p}.read ], [ %{p}.second.value, %{p}.second ], [ %{p}.third.value, %{p}.third ], [ %{p}.fourth.value, %{p}.fourth ]
  %{p}.width.found = phi {u} [ 1, %{p}.read ], [ 2, %{p}.second ], [ 3, %{p}.third ], [ 4, %{p}.fourth ]
  %{p}.next = add {u} {pos}, %{p}.width.found
  store i32 %{p}.value, ptr {value_out}
  store {u} %{p}.next, ptr {next_out}
  br label %{p}.done
{p}.finished:
  br label %{p}.done
{p}.done:
  %{p}.tag = phi i32 [ 0, %{p}.found ], [ 1, %{p}.finished ]"#
    );
    on_done(em, &format!("%{p}.tag"), out_slots, vec![text]);
}
