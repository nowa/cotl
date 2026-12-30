import collections, os, re, subprocess, sys
folder, *names = sys.argv[1:]
same = "glibc.cpu.x86_rep_movsb_threshold=1000000000:glibc.cpu.x86_rep_stosb_threshold=1000000000:glibc.cpu.hwcaps=-AVX2"
def counted(name, rounds):
    out = f"{folder}/{name}.{rounds}.cg"
    env = {**os.environ, "GLIBC_TUNABLES": same}
    subprocess.run(["valgrind", "--tool=callgrind", f"--callgrind-out-file={out}", f"{folder}/{name}", "shell_seen", str(rounds)], env=env, capture_output=True, check=True)
    text = subprocess.run(["callgrind_annotate", "--auto=no", "--tree=none", "--threshold=100", out], capture_output=True, text=True).stdout
    found = collections.Counter()
    for line in text.split("\n"):
        m = re.match(r"\s*([\d,]+)\s+\(\s*[\d.]+%\)\s+(.*?)( \[[^\[]*\])?$", line)
        if m and "PROGRAM" not in line and "events annotated" not in line:
            found[re.sub(r"^\S*?:(?=[^:])", "", m[2], count=1)[:140]] += int(m[1].replace(",", ""))
    return found
all = []
for name in names:
    two, none = counted(name, 2), counted(name, 0)
    all.append(collections.Counter({k: two[k] - none.get(k, 0) for k in two}))
one, other = all
print("all", sum(one.values()), sum(other.values()))
rows = sorted(((other.get(k, 0) - one.get(k, 0), one.get(k, 0), other.get(k, 0), k) for k in {*one, *other}), key=lambda row: -abs(row[0]))
for row in rows[:25]:
    print(*row)
