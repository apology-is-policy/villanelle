#!/usr/bin/env python3
"""Select the private ELF layout when the native harness compiles generated IR."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile

directory = Path(os.environ["STUDY_SECTIONS"])
sys.path.insert(0, str(directory))
from retarget import adapt

args = sys.argv[1:]
with tempfile.TemporaryDirectory() as work:
    for index, value in enumerate(args):
        if value.endswith(".ll"):
            source = Path(value)
            transformed = Path(work) / f"input{index}.ll"
            transformed.write_text(adapt(source.read_text(), False))
            args[index] = str(transformed)
    if "-c" not in args and any(value.endswith((".ll", ".o", ".c")) for value in args):
        args.append(f"-Wl,-T,{directory / 'literals.ld'}")
    sys.exit(subprocess.run([os.environ["STUDY_REAL_CLANG"], *args]).returncode)
