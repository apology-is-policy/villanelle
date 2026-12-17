//! A C view input retains its original string-header pointer fields. The
//! language holds captured text ranges inline, including across a return.

use super::{
    BorrowMode, Control, IrEmitter, Program, Type, c_header_value_ty, c_name, is_slice,
    is_text_span, llvm_ty, symbol_name,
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
    temporary: String,
    original: String,
    ty: Type,
}

/// Ordinary copy fields can change through an exclusive view parameter. They
/// can also be the origin of a returned reference, including to a subfield.
/// Remember both addresses for the duration of this foreign call.
pub(super) struct Inputs<'p> {
    program: &'p Program,
    bits: u32,
    prefix: String,
    next: usize,
    copy_fields: Vec<CopyField>,
}

impl<'p> Inputs<'p> {
    pub(super) fn new(program: &'p Program, bits: u32, prefix: String) -> Self {
        Self {
            program,
            bits,
            prefix,
            next: 0,
            copy_fields: Vec::new(),
        }
    }

    fn value(&mut self) -> String {
        self.next += 1;
        format!("%{}_{}", self.prefix, self.next)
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
        let native = self.import_record(out, sid, argument, exclusive);
        let ty = format!("%vn2.struct.{sid}");
        if exclusive {
            format!("ptr {native}")
        } else {
            let value = self.value();
            let _ = writeln!(out, "  {value} = load {ty}, ptr {native}");
            format!("{ty} {value}")
        }
    }

    pub(super) fn import_record(
        &mut self,
        out: &mut String,
        sid: usize,
        argument: &str,
        exclusive: bool,
    ) -> String {
        let native = self.value();
        let _ = writeln!(out, "  {native} = alloca %vn2.struct.{sid}");
        self.read_fields(out, sid, argument, &native, exclusive);
        native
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
                        temporary: to,
                        original: from,
                        ty: f.ty.clone(),
                    });
                }
            }
        }
    }

    pub(super) fn finish(
        &mut self,
        out: &mut String,
        control: &Control,
        tag: Option<&str>,
        output: impl Fn(usize, usize) -> String,
    ) {
        let changes = std::mem::take(&mut self.copy_fields);
        if changes.is_empty() {
            return;
        }
        for f in &changes {
            self.copy(
                out,
                &llvm_ty(self.program, &f.ty, self.bits),
                &f.temporary,
                &f.original,
            );
        }
        let Some(tag) = tag else { return };
        for (alt_index, alt) in control.contract.iter().enumerate() {
            if !alt.fields.iter().any(|f| has_address(self.program, &f.ty)) {
                continue;
            }
            let selected = self.value();
            let prefix = self.prefix.clone();
            let _ = writeln!(
                out,
                "  {selected} = icmp eq i32 {tag}, {alt_index}\n  br i1 {selected}, label %{prefix}_return_{alt_index}, label %{prefix}_next_{alt_index}\n{prefix}_return_{alt_index}:"
            );
            for (i, f) in alt.fields.iter().enumerate() {
                self.return_addresses(out, &f.ty, &output(alt_index, i), &changes);
            }
            let _ = writeln!(
                out,
                "  br label %{prefix}_next_{alt_index}\n{prefix}_next_{alt_index}:"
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
                f.temporary, f.original
            );
            result = next;
        }
        let _ = writeln!(out, "  store ptr {result}, ptr {at}");
    }
}

/// The language lends a view in place. The C host sees its old pointer fields,
/// so a view that contains text needs a temporary input record. A suspended
/// request keeps its record, its header fields and its native destination in
/// the member frame until completion or withdrawal.
#[derive(Default)]
pub(super) struct HostInputs {
    exclusive: Vec<(usize, String, String)>,
}

impl HostInputs {
    /// Whether the host is given no view that it may change.
    pub(super) fn is_empty(&self) -> bool {
        self.exclusive.is_empty()
    }

    pub(super) fn argument(
        &mut self,
        em: &mut IrEmitter<'_, '_>,
        sid: usize,
        raw: &str,
        exclusive: bool,
    ) -> String {
        let legacy = em.alloc_temp(&format!("%vn2.input_view.{sid}"));
        let native = if exclusive {
            let slot = em.alloc_temp("ptr");
            let _ = writeln!(em.code, "  store ptr {raw}, ptr {slot}");
            self.exclusive.push((sid, legacy.clone(), slot));
            raw.to_owned()
        } else {
            let ty = format!("%vn2.struct.{sid}");
            let slot = em.alloc_temp(&ty);
            let _ = writeln!(em.code, "  store {ty} {raw}, ptr {slot}");
            slot
        };
        let prefix = em.fresh_label("host_input");
        let mut fields = Inputs::new(em.program, em.reg.usize_bits, prefix);
        fields.export_fields(em, sid, &native, &legacy);
        format!("ptr {legacy}")
    }

    pub(super) fn finish(
        &self,
        em: &mut IrEmitter<'_, '_>,
        control: &Control,
        tag: Option<&str>,
        outputs: &[Vec<String>],
    ) {
        if self.exclusive.is_empty() {
            return;
        }
        let prefix = em.fresh_label("host_writeback");
        let mut fields = Inputs::new(em.program, em.reg.usize_bits, prefix);
        for (sid, legacy, slot) in &self.exclusive {
            let native = em.fresh_reg();
            let _ = writeln!(em.code, "  {native} = load ptr, ptr {slot}");
            fields.mutable_fields(&mut em.code, *sid, &native, legacy);
        }
        fields.finish(&mut em.code, control, tag, |a, f| outputs[a][f].clone());
    }
}

impl Inputs<'_> {
    fn export_fields(
        &mut self,
        em: &mut IrEmitter<'_, '_>,
        sid: usize,
        native: &str,
        legacy: &str,
    ) {
        for (i, f) in self.program.structs[sid].fields.iter().enumerate() {
            let from = self.field(&mut em.code, &format!("%vn2.struct.{sid}"), native, i);
            let to = self.field(&mut em.code, &format!("%vn2.input_view.{sid}"), legacy, i);
            if is_text_span(&f.ty) {
                let slice = em.slice_of(&from);
                let header = em.host_text_header(&slice);
                let _ = writeln!(em.code, "  store ptr {header}, ptr {to}");
            } else if let Some(inner) = changed_view(self.program, &f.ty) {
                self.export_fields(em, inner, &from, &to);
            } else {
                self.copy(
                    &mut em.code,
                    &llvm_ty(self.program, &f.ty, self.bits),
                    &from,
                    &to,
                );
            }
        }
    }

    fn mutable_fields(&mut self, out: &mut String, sid: usize, native: &str, legacy: &str) {
        for (i, f) in self.program.structs[sid].fields.iter().enumerate() {
            // A view's borrow fields and their referents retain their identity
            // under [W8]. Only its non-borrow, non-view fields are reassigned.
            if matches!(f.ty, Type::Ref(..)) {
                continue;
            }
            let original = self.field(out, &format!("%vn2.struct.{sid}"), native, i);
            let temporary = self.field(out, &format!("%vn2.input_view.{sid}"), legacy, i);
            if let Some(inner) = changed_view(self.program, &f.ty) {
                self.mutable_fields(out, inner, &original, &temporary);
            } else {
                self.copy_fields.push(CopyField {
                    temporary,
                    original,
                    ty: f.ty.clone(),
                });
            }
        }
    }
}

/// The scripted host applies its answer to typed storage. Present it with the
/// same C argument record as a real host, translating its returned places
/// back into that record before the language resumes.
pub(super) fn script_body(
    out: &mut String,
    program: &Program,
    control: &Control,
    bits: u32,
    parameters: &[String],
    symbol: &str,
) -> String {
    if !control
        .parameters
        .iter()
        .any(|p| changed_view(program, p.ty.deref_type()).is_some())
    {
        return symbol.into();
    }
    let body = format!("vn2_script_body_{}", symbol_name(&control.name));
    let _ = writeln!(
        out,
        "define i32 @{symbol}({}) nounwind {{\nentry:",
        parameters.join(", ")
    );
    let mut args = parameters.to_vec();
    let mut inputs = Inputs::new(program, bits, "script_view".into());
    for (i, p) in control.parameters.iter().enumerate() {
        if let Some(sid) = changed_view(program, p.ty.deref_type()) {
            let exclusive = matches!(p.ty, Type::Ref(BorrowMode::Exclusive, _));
            let ptr = inputs.import_record(out, sid, &format!("%p{i}"), exclusive);
            args[i] = format!("ptr {ptr}");
        }
    }
    let _ = writeln!(out, "  %tag = call i32 @{body}({})", args.join(", "));
    inputs.finish(out, control, Some("%tag"), |a, f| format!("%out_{a}_{f}"));
    out.push_str("  ret i32 %tag\n}\n\n");
    body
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
