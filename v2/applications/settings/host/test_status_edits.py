"""Rebuild the real launcher from edited Rails contracts and observe its process status."""
from pathlib import Path
import shutil
import subprocess
import sys

host = Path(__file__).resolve().parent
compiler = Path(sys.argv[1]).resolve()
work = Path(sys.argv[2]).resolve() / "status-edits"
work.mkdir()
for name in ("json_file.rails", "settings.rails"):
    shutil.copyfile(host.parent / name, work / name)

source = (host.parent / "main.rails").read_text(encoding="utf-8")
# Keep the original file-only application's alternate entry-source contract.
start = source.index('import "server.rails"')
end = source.index("┄ The default entry", start)
source = source[:start] + "\n" + source[end:]
for old, new in (("display_result: done ↦ 0", "display_result: done ↦ 42"),
                 ("missing ↦ 3", "missing ↦ 107")):
    assert source.count(old) == 1, old
    source = source.replace(old, new)
entry = work / "main.rails"
entry.write_text(source, encoding="utf-8")
binary = work / "settings"
subprocess.run([host / "build.sh", "--entry-source", entry, compiler, binary], check=True)

for args, expected_status, expected_text in (
    ([], 42, "{}\ndone\n"),
    (["--entry", "get"], 107, "No setting has that key.\nmissing\n"),
    (["--entry", "remove"], 3, "missing\n"),
):
    values = ["--", "absent.json"] + (["unconfigured"] if args else [])
    result = subprocess.run([binary, *args, *values], cwd=work, capture_output=True, timeout=15)
    assert (result.returncode, result.stdout, result.stderr) == (
        expected_status, expected_text.encode(), b""
    ), (args, result)
print("edited Rails statuses reach the executable: main=42, get=107, remove=3")

result = subprocess.run([binary, "--entry", "serve"], capture_output=True, timeout=15)
assert result.returncode == 1 and b"unknown entry" in result.stderr, result
assert b"--entry serve" not in subprocess.check_output([binary, "--help"])
