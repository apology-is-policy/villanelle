SECTIONS {
  .vn2_immutable : ALIGN(1) {
    HIDDEN(__vn2_literal_start = .);
    *(.vn2lit.*)
    HIDDEN(__vn2_literal_end = .);
  }
}
INSERT AFTER .rodata;
