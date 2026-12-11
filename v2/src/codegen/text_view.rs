//! Scalar boundaries in UTF-8 text.

use super::{Expr, IrEmitter, VarAccess};
use std::fmt::Write as _;

/// Zero and the byte length are boundaries. At a strictly interior position
/// the signed bytes -128 through -65 are exactly the UTF-8 continuations.
/// An empty string may have a null data pointer.
pub(super) fn scalar_boundary(
    em: &mut IrEmitter<'_, '_>,
    text: &Expr,
    position: &Expr,
    access: &VarAccess<'_>,
) -> String {
    let source = em.emit_read_operand(text, access);
    let at = em.read_operand_ptr(&source).to_owned();
    let position = em.emit_expr(position, access);
    let u = em.usize_ty();
    let length_at = em.fresh_reg();
    let len = em.fresh_reg();
    let zero = em.fresh_reg();
    let before_end = em.fresh_reg();
    let at_zero = em.fresh_label("boundary_zero");
    let nonzero = em.fresh_label("boundary_nonzero");
    let read = em.fresh_label("boundary_read_byte");
    let other = em.fresh_label("boundary_edge");
    let done = em.fresh_label("boundary_done");
    let _ = writeln!(
        em.code,
        "  {length_at} = getelementptr %vn2.string, ptr {at}, i32 0, i32 1\n  {len} = load {u}, ptr {length_at}\n  {zero} = icmp eq {u} {position}, 0\n  br i1 {zero}, label %{at_zero}, label %{nonzero}\n{at_zero}:\n  br label %{done}\n{nonzero}:\n  {before_end} = icmp ult {u} {position}, {len}\n  br i1 {before_end}, label %{read}, label %{other}\n{other}:"
    );
    let end = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {end} = icmp eq {u} {position}, {len}\n  br label %{done}\n{read}:"
    );
    let address_offset = em.emit_zext_usize_to_i64(&position);
    let data = em.fresh_reg();
    let byte_at = em.fresh_reg();
    let byte = em.fresh_reg();
    let starts = em.fresh_reg();
    let result = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {data} = load ptr, ptr {at}\n  {byte_at} = getelementptr i8, ptr {data}, i64 {address_offset}\n  {byte} = load i8, ptr {byte_at}\n  {starts} = icmp sge i8 {byte}, -64\n  br label %{done}\n{done}:\n  {result} = phi i1 [true, %{at_zero}], [{end}, %{other}], [{starts}, %{read}]"
    );
    em.finish_read_operand(source);
    result
}
