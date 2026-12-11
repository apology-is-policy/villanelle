set -eu -o pipefail
python3 make_abi.py
rustc --edition 2021 -D warnings -C opt-level=3 -C target-cpu=native --crate-type staticlib model_abi.rs -o models.a
clang -O3 -march=native -Wno-override-module -c module.ll -o native-plain.o
clang -O3 -march=native -std=c11 -Wall -Wextra -Werror native_timing.c native-plain.o models.a -lpthread -ldl -lm -o matched
./matched | tee matched.csv
