//! Text interpolation keeps the input bytes alive until it has sized one result.
use super::*;

struct Part {
    data: String,
    len: String,
    owner: Option<ReadOperand>,
}

/// The place that supplies a segment, and any temporary that owns its storage.
/// In particular, keep the parent of a projected string alive through the copy.
fn held_place(
    em: &mut IrEmitter<'_, '_>,
    expr: &Expr,
    access: &VarAccess<'_>,
) -> (String, Option<ReadOperand>) {
    if let Some(ptr) = em.emit_expr_ptr_if_place(expr, access) {
        return (ptr, None);
    }
    match expr {
        Expr::Field(base, sid, field, _) => {
            let (base, owner) = held_place(em, base, access);
            let field_ptr = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {field_ptr} = getelementptr %vn2.struct.{sid}, ptr {base}, i32 0, i32 {field}"
            );
            (field_ptr, owner)
        }
        Expr::Unbox(base, _) => {
            let (base, owner) = held_place(em, base, access);
            let value = em.fresh_reg();
            let _ = writeln!(em.code, "  {value} = load ptr, ptr {base}");
            (value, owner)
        }
        Expr::Index(base, idx, ty) => {
            let (base, owner) = held_place(em, base, access);
            let idx = em.emit_expr(idx, access);
            let ll = em.llvm_ty(ty);
            let index = em.emit_zext_usize_to_i64(&idx);
            let data = em.fresh_reg();
            let element = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {data} = load ptr, ptr {base}\n  {element} = getelementptr {ll}, ptr {data}, i64 {index}"
            );
            (element, owner)
        }
        _ => {
            let operand = em.emit_read_operand(expr, access);
            (em.read_operand_ptr(&operand).to_owned(), Some(operand))
        }
    }
}

/// A later constructor may consume an earlier segment's owner even though
/// interpolation itself only reads. For example, len([s]) releases its vector
/// and s before the final copy of text(s, len([s])).
fn can_consume_name(program: &Program, expr: &Expr) -> bool {
    let moves_name = |field: &Expr| {
        matches!(field, Expr::Var(_, _) | Expr::Move(..))
            && program.kind(&field.ty()) != crate::typed::Kind::Copy
    };
    crate::typed::occurs(expr, &|inner| match inner {
        Expr::Vector(fields, _) | Expr::Struct(_, fields, _) | Expr::Variant(_, _, fields, _) => {
            fields.iter().any(moves_name)
        }
        // A cell made of a name, and the contents of a cell that is one,
        // consume it as a box does ([E-Cell]).
        Expr::Box(field, _) | Expr::Cell(field, _) | Expr::Contents(field, _) => moves_name(field),
        _ => false,
    })
}

fn segment(
    em: &mut IrEmitter<'_, '_>,
    expr: &Expr,
    access: &VarAccess<'_>,
    later_consumes: bool,
) -> Part {
    let mut owner = None;
    let descriptor = match expr.ty().deref_type() {
        Type::String => {
            let (ptr, held) = held_place(em, expr, access);
            let descriptor = em.fresh_reg();
            if later_consumes && held.is_none() {
                let _ = writeln!(
                    em.code,
                    "  {descriptor} = call fastcc %vn2.string @vn2_str_clone(ptr {ptr})"
                );
                let temp = em.alloc_temp("%vn2.string");
                let _ = writeln!(em.code, "  store %vn2.string {descriptor}, ptr {temp}");
                owner = Some(ReadOperand::OwnedTemp {
                    ptr: temp,
                    ty: Type::String,
                });
            } else {
                let _ = writeln!(em.code, "  {descriptor} = load %vn2.string, ptr {ptr}");
                owner = held;
            }
            descriptor
        }
        Type::Int(ty) => {
            let ty = *ty;
            let width = int_bits(ty, em.reg.usize_bits);
            let value = em.emit_expr(expr, access);
            let wide = if width == 64 {
                value
            } else {
                let extension = if ty.is_signed() { "sext" } else { "zext" };
                let wide = em.fresh_reg();
                let _ = writeln!(em.code, "  {wide} = {extension} i{width} {value} to i64");
                wide
            };
            let negative = if ty.is_signed() {
                let negative = em.fresh_reg();
                let _ = writeln!(em.code, "  {negative} = icmp slt i64 {wide}, 0");
                negative
            } else {
                "false".to_string()
            };
            // Both the greatest u64 and the least i64 take exactly 20 bytes.
            let buffer = em.alloc_temp("[20 x i8]");
            let descriptor = em.fresh_reg();
            let _ = writeln!(
                em.code,
                "  {descriptor} = call fastcc %vn2.string @vn2_text_decimal(ptr {buffer}, i64 {wide}, i1 {negative})"
            );
            descriptor
        }
        _ => unreachable!("text interpolation takes strings and integers"),
    };
    let data = em.fresh_reg();
    let len = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {data} = extractvalue %vn2.string {descriptor}, 0\n  {len} = extractvalue %vn2.string {descriptor}, 1"
    );
    Part { data, len, owner }
}

pub(super) fn emit(em: &mut IrEmitter<'_, '_>, exprs: &[Expr], access: &VarAccess<'_>) -> String {
    if exprs.is_empty() {
        return "zeroinitializer".into();
    }
    em.reg.needed_str = true;
    em.reg.needed_text_join = true;
    em.reg
        .needed_intrinsics
        .insert("declare void @llvm.memcpy.p0.p0.i64(ptr, ptr, i64, i1 immarg)".into());
    let u = em.usize_ty();
    let last_consume = exprs
        .iter()
        .rposition(|expr| can_consume_name(em.program, expr));
    let mut parts = Vec::with_capacity(exprs.len());
    let mut total = "0".to_string();
    for (index, expr) in exprs.iter().enumerate() {
        let part = segment(
            em,
            expr,
            access,
            last_consume.is_some_and(|last| index < last),
        );
        let next = em.fresh_reg();
        let _ = writeln!(
            em.code,
            "  {next} = call fastcc {u} @vn2_text_add({u} {total}, {u} {})",
            part.len
        );
        parts.push((part, total));
        total = next;
    }
    em.exhaust_past_capacity((u, &total), Some((u, "0")));
    let result = em.fresh_reg();
    let buffer = em.fresh_reg();
    let _ = writeln!(
        em.code,
        "  {result} = call fastcc %vn2.string @vn2_text_buffer({u} {total})\n  {buffer} = extractvalue %vn2.string {result}, 0"
    );
    for (part, offset) in parts {
        let dest = em.fresh_reg();
        let bytes = em.emit_zext_usize_to_i64(&part.len);
        let at = em.emit_zext_usize_to_i64(&offset);
        let _ = writeln!(
            em.code,
            "  {dest} = getelementptr i8, ptr {buffer}, i64 {at}\n  call void @llvm.memcpy.p0.p0.i64(ptr {dest}, ptr {}, i64 {bytes}, i1 false)",
            part.data
        );
        if let Some(owner) = part.owner {
            em.finish_read_operand(owner);
        }
    }
    result
}

pub(super) fn runtime(out: &mut String, u: &str) {
    let _ = writeln!(
        out,
        r#"
define internal fastcc %vn2.string @vn2_text_decimal(ptr %buffer, i64 %value, i1 %negative) nounwind {{
entry:
  %end = getelementptr i8, ptr %buffer, i64 20
  %opposite = sub i64 0, %value
  %magnitude = select i1 %negative, i64 %opposite, i64 %value
  br label %digit

digit:
  %remaining = phi i64 [ %magnitude, %entry ], [ %quotient, %digit ]
  %after = phi ptr [ %end, %entry ], [ %at, %digit ]
  %quotient = udiv i64 %remaining, 10
  %remainder = urem i64 %remaining, 10
  %number = trunc i64 %remainder to i8
  %ascii = add i8 %number, 48
  %at = getelementptr i8, ptr %after, i64 -1
  store i8 %ascii, ptr %at
  %last = icmp eq i64 %quotient, 0
  br i1 %last, label %sign, label %digit

sign:
  br i1 %negative, label %minus, label %done
minus:
  %before = getelementptr i8, ptr %at, i64 -1
  store i8 45, ptr %before
  br label %done
done:
  %start = phi ptr [ %at, %sign ], [ %before, %minus ]
  %end.address = ptrtoint ptr %end to {u}
  %start.address = ptrtoint ptr %start to {u}
  %len = sub {u} %end.address, %start.address
  %data = insertvalue %vn2.string zeroinitializer, ptr %start, 0
  %result = insertvalue %vn2.string %data, {u} %len, 1
  ret %vn2.string %result
}}

define internal fastcc {u} @vn2_text_add({u} %sum, {u} %part) nounwind {{
entry:
  %next = add {u} %sum, %part
  %overflow = icmp ult {u} %next, %sum
  br i1 %overflow, label %exhausted, label %done
exhausted:
  call void @vn2_exhaust()
  unreachable
done:
  ret {u} %next
}}

define internal fastcc %vn2.string @vn2_text_buffer({u} %len) nounwind {{
entry:
  %empty = icmp eq {u} %len, 0
  br i1 %empty, label %zero, label %sized
zero:
  ret %vn2.string zeroinitializer
sized:
  %cap = call fastcc {u} @vn2_text_add({u} %len, {u} 1)"#
    );
    let (bytes, len) = if u == "i64" {
        ("%cap", "%len")
    } else {
        out.push_str("  %bytes = zext i32 %cap to i64\n  %length = zext i32 %len to i64\n");
        ("%bytes", "%length")
    };
    let _ = writeln!(out, "  %buf = call ptr @malloc(i64 {bytes})");
    emit_storage_check(out, "%buf", bytes, "text");
    let _ = writeln!(
        out,
        r#"  %nul = getelementptr i8, ptr %buf, i64 {len}
  store i8 0, ptr %nul
  %data = insertvalue %vn2.string zeroinitializer, ptr %buf, 0
  %with.len = insertvalue %vn2.string %data, {u} %len, 1
  %result = insertvalue %vn2.string %with.len, {u} %cap, 2
  ret %vn2.string %result
}}
"#
    );
}
