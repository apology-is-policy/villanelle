"""steps.py JOB NAME=COMMIT... : at each commit, every `run` step of that commit's own job JOB of v2.yml, each step
whatever became of the one before it; ends 1 if any step failed. Actions (`uses`) are the calling workflow's."""
import os, subprocess, sys, time
import yaml
job, bad = sys.argv[1], []
for spec in sys.argv[2:]:
    name, commit = spec.split("=")
    subprocess.run(["git", "checkout", "-q", "--force", "--detach", commit], check=True)
    flow = yaml.safe_load(open(".github/workflows/v2.yml"))
    j = flow["jobs"][job]
    home = j.get("defaults", {}).get("run", {}).get("working-directory", ".")
    for step in j["steps"]:
        if "run" not in step: continue
        title = step.get("name", step["run"][:40]); assert "${{" not in step["run"], title
        print(f"::group::{name} {commit[:8]}: {title}", flush=True); t = time.time()
        env = os.environ | {k: str(v) for k, v in (j.get("env", {}) | step.get("env", {})).items()}
        r = subprocess.run(["bash", "-e", "-o", "pipefail", "-c", step["run"]], cwd=step.get("working-directory", home), env=env)
        print("::endgroup::"); print(f"STEP {name} {'ok' if r.returncode == 0 else 'FAILED'} {time.time()-t:.0f}s {title}", flush=True)
        if r.returncode: bad.append(f"{name}: {title}")
print("ALL STEPS PASSED" if not bad else "FAILED STEPS:\n" + "\n".join(bad)); sys.exit(bool(bad))
