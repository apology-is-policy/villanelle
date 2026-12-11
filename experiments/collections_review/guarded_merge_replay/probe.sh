set -eu -o pipefail
compiler=../../../v2/target/release/vn2
for mode in sealed ordinary; do
  cp ../../../v2/library/{ordering,powersort_schedule}.rails .
  if test "$mode" = ordinary;then printf '\n┄ Independent comparison of the checked reference.\n' >> ordering.rails;fi
  "$compiler" check app.rails --certificates > cert.txt
  "$compiler" validate cert.txt
  for bits in 32 64; do
    "$compiler" emit-llvm app.rails --usize "$bits" > module.ll
    "$compiler" emit-c app.rails --usize "$bits" > module.h
    if test "$mode" = sealed;then grep -q '^merge.reserve:' module.ll;else ! grep -q '^merge.reserve:' module.ll;fi
    for level in 0 2;do
      clang -O"$level" -Wno-override-module module.ll host.c -o host
      ./host > "$mode-$bits-O$level.txt"
      if test "$mode" = ordinary;then cmp "ordinary-$bits-O$level.txt" "sealed-$bits-O$level.txt";fi
    done
  done
done
wc -l sealed-64-O2.txt
sha256sum *-O?.txt
