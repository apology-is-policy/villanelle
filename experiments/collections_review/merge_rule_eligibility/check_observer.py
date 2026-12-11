"""Show that the C observer distinguishes copying the rejected comparator receiver."""
from pathlib import Path
import os
import re
import signal
import subprocess
import sys


def main():
    directory = Path(sys.argv[1]).resolve()
    witness = Path(sys.argv[2]).resolve()
    module = (directory / "base-consumer-64.ll").read_text()
    wrappers = re.findall(r"^define i32 @[^\n(]*merge_adjacent[^\n(]*audited[^\n(]*\([^\n]*\) nounwind \{\n[\s\S]*?^\}", module, re.M)
    assert len(wrappers) == 1
    control = re.search(r"= call fastcc i32 (@vn2_ctrl_\d+)\(", wrappers[0])[1]
    definition = re.search(rf"^define internal fastcc i32 {control}\([^\n]*\) nounwind \{{\n[\s\S]*?^\}}\n", module, re.M)[0]
    mutated = definition
    for side in ["front", "back"]:
        call = rf"(  %{side}\.tag = call fastcc i32 @vn2_ctrl_\d+\()ptr %rule,"
        assert len(re.findall(call, mutated)) == 1
        mutated = re.sub(call, rf"\1ptr %{side}.observer_copy,", mutated)
        pos = f"  br label %{side}.loop\n{side}.loop:"
        assert mutated.count(pos) == 1
        mutated = mutated.replace(pos, f"  %{side}.bit = load i1, ptr %rule\n  %{side}.observer_copy = alloca i1\n  store i1 %{side}.bit, ptr %{side}.observer_copy\n" + pos)
    (directory / "observer-counterexample.ll").write_text(module.replace(definition, mutated))
    (directory / "module.h").write_bytes((directory / "consumer-64.h").read_bytes())
    subprocess.run([os.environ.get("CLANG", "clang"), "-O2", "-Wno-override-module", "-std=c11", "-Wall", "-Wextra", "-Werror",
                    "-I.", "observer-counterexample.ll", witness, "-Wl,--wrap=malloc,--wrap=realloc,--wrap=free",
                    "-o", "observer-counterexample"], cwd=directory, check=True)
    observed = subprocess.run([directory / "observer-counterexample"], text=True, capture_output=True)
    assert observed.returncode == -signal.SIGABRT and "expected_rule == rule" in observed.stderr, observed
    print("The external observer rejected a substituted receiver address at its first comparison.")


if __name__ == "__main__":
    main()
