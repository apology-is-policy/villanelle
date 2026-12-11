//! The module's interned, zero-terminated byte strings occupy one immutable region.
use std::fmt::Write as _;

pub(super) fn extent(literals: &[(String, Vec<u8>)]) -> usize {
    literals.iter().map(|(_, bytes)| bytes.len() + 1).sum()
}

pub(super) fn declare(out: &mut String, literals: &[(String, Vec<u8>)]) {
    if literals.is_empty() {
        return;
    }
    let total = extent(literals);
    // The address is significant: all alias comparisons use this exact backing object.
    let _ = write!(
        out,
        "@vn2_literal_region = private constant [{total} x i8] c\""
    );
    for (_, bytes) in literals {
        out.push_str(&super::format_llvm_cbytes(bytes));
    }
    out.push_str("\", align 1\n");
    let mut offset = 0;
    for (name, bytes) in literals {
        let len = bytes.len() + 1;
        let _ = writeln!(
            out,
            "{name} = private alias [{len} x i8], ptr getelementptr (i8, ptr @vn2_literal_region, i64 {offset})"
        );
        offset += len;
    }
    out.push('\n');
}

/// The ordinary copy path has a nonempty readable `%p` and its length. Return
/// a static owner only when its byte at `len` belongs to this module and is zero.
pub(super) fn share_or_copy(out: &mut String, total: usize, usize_ty: &str, len64: &str) {
    if total == 0 {
        return;
    }
    let _ = writeln!(
        out,
        "  %addr = ptrtoint ptr %p to i64
  %base = ptrtoint ptr @vn2_literal_region to i64
  %offset = sub i64 %addr, %base
  %inside = icmp ult i64 %offset, {total}
  %remaining = sub i64 {total}, %offset
  %room = icmp ult i64 {len64}, %remaining
  %readable_end = and i1 %inside, %room
  br i1 %readable_end, label %literal_end, label %heap
literal_end:
  %end = getelementptr i8, ptr %p, i64 {len64}
  %terminator = load i8, ptr %end
  %is_zero = icmp eq i8 %terminator, 0
  br i1 %is_zero, label %share, label %heap
share:
  %borrowed_static = insertvalue %vn2.string %v, {usize_ty} 0, 2
  ret %vn2.string %borrowed_static
heap:"
    );
}
