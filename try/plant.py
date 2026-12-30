# plant.py LIST.json PART PARTS -- COMMAND…: plants one defect after another, and says which tests see it.
import json, subprocess, sys
listed, part, parts = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
command = sys.argv[5:]
def test():
    try:
        ran = subprocess.run(command, capture_output=True, text=True, timeout=600)
        return ran.returncode, ran.stdout + ran.stderr
    except subprocess.TimeoutExpired:
        return 124, ""
status, said = test()
print("BEFORE", status, flush=True)
if status != 0:
    print(said[-3000:])
    sys.exit(1)
for at, (name, file, a, b) in enumerate(json.load(open(listed))):
    if at % parts != part:
        continue
    kept = open(file).read()
    if kept.count(a) != 1:
        print("NO PLACE", name, flush=True)
        continue
    open(file, "w").write(kept.replace(a, b))
    status, said = test()
    open(file, "w").write(kept)
    seen = sorted({line.split("'")[1].split("::")[-1] for line in said.split("\n") if line.startswith("thread '")})
    wrong = [line for line in said.split("\n") if line.startswith("error")][:2]
    print("SEEN" if seen else "TIMED OUT" if status == 124 else "NOT SEEN", name, "|", ", ".join(seen)[:160] if seen else wrong, flush=True)
