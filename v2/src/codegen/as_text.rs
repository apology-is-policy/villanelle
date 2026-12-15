//! Bytes read as text ([E-AsText]): the validation of UTF-8, and the borrow
//! of the same bytes that it gives.
use super::{ControlBody, Expr, IrEmitter, ReadOperand, VarAccess};
use std::fmt::Write as _;

/// `@vn2_utf8_prefix`, the length of the longest well-formed prefix of the
/// bytes it is given.
pub(super) fn runtime(out: &mut String, u: &str) {
    out.push_str(&include_str!("utf8_prefix.ll").replace("USIZE", u));
}

pub(super) fn emit(
    em: &mut IrEmitter<'_, '_>,
    body: &ControlBody,
    args: &[Expr],
    out_slots: &[Vec<String>],
    on_done: impl FnOnce(&mut IrEmitter<'_, '_>, &str, &[Vec<String>], Vec<ReadOperand>),
) {
    em.reg.needed_utf8_prefix = true;
    let access = VarAccess::ControlSlots(body);
    let bytes = em.emit_read_operand(&args[0], &access);
    let header = em.read_operand_ptr(&bytes).to_owned();
    let u = em.usize_ty();
    let p = em.fresh_label("as_text");
    let text_out = &out_slots[0][0];
    let at_out = &out_slots[1][0];
    // A vector and a text have their data and their length in the same two
    // words, which a shared borrow of either is: the text is the bytes that
    // were lent, and nothing is copied.
    let _ = writeln!(
        em.code,
        r#"  %{p}.bytes = load %vn2.slice, ptr {header}
  %{p}.data = extractvalue %vn2.slice %{p}.bytes, 0
  %{p}.len = extractvalue %vn2.slice %{p}.bytes, 1
  %{p}.prefix = call fastcc {u} @vn2_utf8_prefix(ptr %{p}.data, {u} %{p}.len)
  %{p}.whole = icmp eq {u} %{p}.prefix, %{p}.len
  br i1 %{p}.whole, label %{p}.text, label %{p}.invalid
{p}.text:
  store %vn2.slice %{p}.bytes, ptr {text_out}
  br label %{p}.done
{p}.invalid:
  store {u} %{p}.prefix, ptr {at_out}
  br label %{p}.done
{p}.done:
  %{p}.tag = phi i32 [ 0, %{p}.text ], [ 1, %{p}.invalid ]"#
    );
    on_done(em, &format!("%{p}.tag"), out_slots, vec![bytes]);
}
