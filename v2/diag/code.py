"""Build the kernels of experiments/ as their measure.py does and keep the binaries. usage: code.py VN2 OUT KERNEL..."""
import importlib.util, sys
from pathlib import Path
vn2, out, *kernels = sys.argv[1:]; sys.path.insert(0, "experiments"); import v2_measure
def keep(description, here, kernel, driver, rust, *rest, part=None, **more):
    into = Path(out).resolve() / here.parent.name / (part or Path(kernel).stem); into.mkdir(parents=True, exist_ok=True)
    print(into, v2_measure.build(Path(vn2).resolve(), here, kernel, driver, rust, into), flush=True)
v2_measure.main = keep
for k in kernels:
    for script in sorted(Path(f"experiments/{k}/v2").glob("measure*.py")):
        spec = importlib.util.spec_from_file_location("m", script); m = importlib.util.module_from_spec(spec)
        sys.argv = [str(script), vn2, out]; m.__name__ = "__main__"; exec(compile(script.read_text(), str(script), "exec"), {**m.__dict__, "__file__": str(script.resolve()), "__name__": "__main__"})
