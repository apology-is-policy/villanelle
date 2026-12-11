//! A C view input retains its original string-header pointer fields. The
//! language holds captured text ranges inline, including across a return.

use super::{
    BorrowMode, Program, Type, c_header_value_ty, c_name, is_slice, is_text_span, llvm_ty,
    symbol_name,
};
use std::fmt::Write as _;

pub(super) fn changed_view(program: &Program, ty: &Type) -> Option<usize> {
    let Type::Struct(sid, _) = ty else {
        return None;
    };
    let def = &program.structs[*sid];
    (def.is_view
        && def
            .fields
            .iter()
            .any(|field| is_text_span(&field.ty) || changed_view(program, &field.ty).is_some()))
    .then_some(*sid)
}

fn returned_type(program: &Program, sid: usize) -> String {
    format!("vn2_returned_{}", symbol_name(&program.structs[sid].name))
}

pub(super) fn returned_field(program: &Program, ty: &Type, bits: u32) -> String {
    changed_view(program, ty).map_or_else(
        || c_header_value_ty(program, ty, bits),
        |sid| format!("struct {}", returned_type(program, sid)),
    )
}

pub(super) fn write_returned_declaration(
    out: &mut String,
    program: &Program,
    sid: usize,
    bits: u32,
) {
    if changed_view(program, &Type::Struct(sid, String::new())).is_none() {
        return;
    }
    let name = returned_type(program, sid);
    let _ = write!(out, "typedef struct {name} {{ ");
    for f in &program.structs[sid].fields {
        let ty = returned_field(program, &f.ty, bits);
        let _ = write!(out, "{ty} {}; ", c_name(&f.name));
    }
    let _ = writeln!(out, "}} {name};");
}

pub(super) fn write_input_types(out: &mut String, program: &Program, bits: u32) {
    for (sid, def) in program.structs.iter().enumerate() {
        if changed_view(program, &Type::Struct(sid, String::new())).is_none() {
            continue;
        }
        let fields = def
            .fields
            .iter()
            .map(|f| {
                if is_text_span(&f.ty) {
                    "ptr".into()
                } else if let Some(inner) = changed_view(program, &f.ty) {
                    format!("%vn2.input_view.{inner}")
                } else {
                    llvm_ty(program, &f.ty, bits)
                }
            })
            .collect::<Vec<_>>();
        let _ = writeln!(
            out,
            "%vn2.input_view.{sid} = type {{ {} }}",
            fields.join(", ")
        );
    }
}

struct CopyField {
    native: String,
    caller: String,
    ty: Type,
}

/// Ordinary copy fields can change through an exclusive view parameter. They
/// can also be the origin of a returned reference, including to a subfield.
/// Remember both addresses for the duration of this foreign call.
pub(super) struct Inputs<'p> {
    program: &'p Program,
    bits: u32,
    next: usize,
    copy_fields: Vec<CopyField>,
}

impl<'p> Inputs<'p> {
    pub(super) fn new(program: &'p Program, bits: u32) -> Self {
        Self {
            program,
            bits,
            next: 0,
            copy_fields: Vec::new(),
        }
    }

    fn value(&mut self) -> String {
        self.next += 1;
        format!("%text_view_{}", self.next)
    }

    fn field(&mut self, out: &mut String, record: &str, at: &str, index: usize) -> String {
        let result = self.value();
        let _ = writeln!(
            out,
            "  {result} = getelementptr {record}, ptr {at}, i32 0, i32 {index}"
        );
        result
    }

    fn copy(&mut self, out: &mut String, ty: &str, from: &str, to: &str) {
        let value = self.value();
        let _ = writeln!(
            out,
            "  {value} = load {ty}, ptr {from}\n  store {ty} {value}, ptr {to}"
        );
    }

    pub(super) fn import(
        &mut self,
        out: &mut String,
        sid: usize,
        argument: &str,
        exclusive: bool,
    ) -> String {
        let native = self.value();
        let ty = format!("%vn2.struct.{sid}");
        let _ = writeln!(out, "  {native} = alloca {ty}");
        self.read_fields(out, sid, argument, &native, exclusive);
        if exclusive {
            format!("ptr {native}")
        } else {
            let value = self.value();
            let _ = writeln!(out, "  {value} = load {ty}, ptr {native}");
            format!("{ty} {value}")
        }
    }

    fn read_fields(
        &mut self,
        out: &mut String,
        sid: usize,
        caller: &str,
        native: &str,
        exclusive: bool,
    ) {
        for (i, f) in self.program.structs[sid].fields.iter().enumerate() {
            let from = self.field(out, &format!("%vn2.input_view.{sid}"), caller, i);
            let to = self.field(out, &format!("%vn2.struct.{sid}"), native, i);
            if is_text_span(&f.ty) {
                let header = self.value();
                let _ = writeln!(out, "  {header} = load ptr, ptr {from}");
                self.copy(out, "%vn2.slice", &header, &to);
            } else if let Some(inner) = changed_view(self.program, &f.ty) {
                self.read_fields(out, inner, &from, &to, exclusive);
            } else {
                self.copy(out, &llvm_ty(self.program, &f.ty, self.bits), &from, &to);
                if exclusive && !matches!(f.ty, Type::Ref(..)) {
                    self.copy_fields.push(CopyField {
                        native: to,
                        caller: from,
                        ty: f.ty.clone(),
                    });
                }
            }
        }
    }

    pub(super) fn finish(&mut self, out: &mut String, control: &super::Control) {
        let changes = std::mem::take(&mut self.copy_fields);
        if changes.is_empty() {
            return;
        }
        for f in &changes {
            self.copy(
                out,
                &llvm_ty(self.program, &f.ty, self.bits),
                &f.native,
                &f.caller,
            );
        }
        for (alt_index, alt) in control.contract.iter().enumerate() {
            if !alt.fields.iter().any(|f| has_address(self.program, &f.ty)) {
                continue;
            }
            let selected = self.value();
            let _ = writeln!(
                out,
                "  {selected} = icmp eq i32 %tag, {alt_index}\n  br i1 {selected}, label %view_return_{alt_index}, label %view_next_{alt_index}\nview_return_{alt_index}:"
            );
            for (i, f) in alt.fields.iter().enumerate() {
                self.return_addresses(out, &f.ty, &format!("%c_out_{alt_index}_{i}"), &changes);
            }
            let _ = writeln!(
                out,
                "  br label %view_next_{alt_index}\nview_next_{alt_index}:"
            );
        }
    }

    fn return_addresses(&mut self, out: &mut String, ty: &Type, at: &str, changes: &[CopyField]) {
        if !has_address(self.program, ty) {
            return;
        }
        if let Type::Struct(sid, _) = ty {
            for (i, f) in self.program.structs[*sid].fields.iter().enumerate() {
                let field = self.field(out, &format!("%vn2.struct.{sid}"), at, i);
                self.return_addresses(out, &f.ty, &field, changes);
            }
            return;
        }
        let actual = self.value();
        let address = self.value();
        let _ = writeln!(
            out,
            "  {actual} = load ptr, ptr {at}\n  {address} = ptrtoint ptr {actual} to i64"
        );
        let mut result = actual;
        for f in changes {
            let start = self.value();
            let offset = self.value();
            let inside = self.value();
            let caller = self.value();
            let next = self.value();
            let ll = llvm_ty(self.program, &f.ty, self.bits);
            let _ = writeln!(
                out,
                "  {start} = ptrtoint ptr {} to i64\n  {offset} = sub i64 {address}, {start}\n  {inside} = icmp ult i64 {offset}, ptrtoint (ptr getelementptr ({ll}, ptr null, i32 1) to i64)\n  {caller} = getelementptr i8, ptr {}, i64 {offset}\n  {next} = select i1 {inside}, ptr {caller}, ptr {result}",
                f.native, f.caller
            );
            result = next;
        }
        let _ = writeln!(out, "  store ptr {result}, ptr {at}");
    }
}

fn has_address(program: &Program, ty: &Type) -> bool {
    match ty {
        Type::Ref(BorrowMode::Shared | BorrowMode::Exclusive, _) => !is_slice(ty),
        Type::Struct(sid, _) if program.structs[*sid].is_view => program.structs[*sid]
            .fields
            .iter()
            .any(|f| has_address(program, &f.ty)),
        _ => false,
    }
}
