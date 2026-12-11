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
    // Once those cases are excluded, a multibyte lead in a valid view has
    // all its continuation bytes before the end of that view. Read one byte
    // per position and put each payload in its final bit position once the
    // width is known.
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
  br label %{p}.second
{p}.second:
  %{p}.second.ptr = getelementptr i8, ptr %{p}.start, {u} 1
  %{p}.second.byte = load i8, ptr %{p}.second.ptr
  %{p}.second.wide = zext i8 %{p}.second.byte to i32
  %{p}.second.bits = and i32 %{p}.second.wide, 63
  br i1 %{p}.three, label %{p}.third, label %{p}.two.value
{p}.two.value:
  %{p}.two.head = and i32 %{p}.lead, 31
  %{p}.two.high = shl i32 %{p}.two.head, 6
  %{p}.two.scalar = or i32 %{p}.two.high, %{p}.second.bits
  br label %{p}.found
{p}.third:
  %{p}.third.ptr = getelementptr i8, ptr %{p}.start, {u} 2
  %{p}.third.byte = load i8, ptr %{p}.third.ptr
  %{p}.third.wide = zext i8 %{p}.third.byte to i32
  %{p}.third.bits = and i32 %{p}.third.wide, 63
  br i1 %{p}.four, label %{p}.fourth, label %{p}.three.value
{p}.three.value:
  %{p}.three.head = and i32 %{p}.lead, 15
  %{p}.three.high = shl i32 %{p}.three.head, 12
  %{p}.three.middle = shl i32 %{p}.second.bits, 6
  %{p}.three.low = or i32 %{p}.three.middle, %{p}.third.bits
  %{p}.three.scalar = or i32 %{p}.three.high, %{p}.three.low
  br label %{p}.found
{p}.fourth:
  %{p}.fourth.ptr = getelementptr i8, ptr %{p}.start, {u} 3
  %{p}.fourth.byte = load i8, ptr %{p}.fourth.ptr
  %{p}.fourth.wide = zext i8 %{p}.fourth.byte to i32
  %{p}.fourth.bits = and i32 %{p}.fourth.wide, 63
  %{p}.four.head = and i32 %{p}.lead, 7
  %{p}.four.high = shl i32 %{p}.four.head, 18
  %{p}.four.second = shl i32 %{p}.second.bits, 12
  %{p}.four.third = shl i32 %{p}.third.bits, 6
  %{p}.four.upper = or i32 %{p}.four.high, %{p}.four.second
  %{p}.four.lower = or i32 %{p}.four.third, %{p}.fourth.bits
  %{p}.four.scalar = or i32 %{p}.four.upper, %{p}.four.lower
  br label %{p}.found
{p}.found:
  %{p}.value = phi i32 [ %{p}.lead, %{p}.read ], [ %{p}.two.scalar, %{p}.two.value ], [ %{p}.three.scalar, %{p}.three.value ], [ %{p}.four.scalar, %{p}.fourth ]
  %{p}.width.found = phi {u} [ 1, %{p}.read ], [ 2, %{p}.two.value ], [ 3, %{p}.three.value ], [ 4, %{p}.fourth ]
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
