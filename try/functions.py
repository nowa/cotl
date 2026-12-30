import collections, os, re, subprocess, sys
folder, *names = sys.argv[1:]
same = "glibc.cpu.x86_rep_movsb_threshold=1000000000:glibc.cpu.x86_rep_stosb_threshold=1000000000:glibc.cpu.hwcaps=-AVX2"
env = {"PATH": os.environ["PATH"], "GLIBC_TUNABLES": same}
def valgrind(tool, options, name, rounds):
    run = subprocess.run(["valgrind", f"--tool={tool}", *options, name, "shell_seen", str(rounds)], cwd=folder, env=env, capture_output=True, text=True, check=True)
    return run.stderr
def total(name, rounds):
    said = valgrind("cachegrind", ["--cache-sim=no", "--cachegrind-out-file=/dev/null"], name, rounds)
    return int(re.search(r"I\s+refs:\s+([\d,]+)", said)[1].replace(",", ""))
def counted(name, rounds):
    out = f"{folder}/{name}.{rounds}.cg"
    valgrind("callgrind", [f"--callgrind-out-file={out}"], name, rounds)
    text = subprocess.run(["callgrind_annotate", "--auto=no", "--tree=none", "--threshold=100", out], capture_output=True, text=True).stdout
    found = collections.Counter()
    for line in text.split("\n"):
        m = re.match(r"\s*([\d,]+)\s+\(\s*[\d.]+%\)\s+(.*?)( \[[^\[]*\])?$", line)
        if m and "PROGRAM" not in line and "events annotated" not in line:
            found[re.sub(r"^\S*?:(?=[^:])", "", m[2], count=1)[:140]] += int(m[1].replace(",", ""))
    return found
for strip in ["symbols"]:
    for name in names:
        n = f"./{name}.{strip}"
        rows = [total(n, r) for r in (0, 1, 2, 3, 4)]
        print("total", strip, name[:8], *rows, "of a round", *[b - a for a, b in zip(rows, rows[1:])], flush=True)
all = []
for name in names:
    four, none = counted(f"./{name}.symbols", 4), counted(f"./{name}.symbols", 0)
    all.append(collections.Counter({k: four[k] - none.get(k, 0) for k in four}))
one, other = all
print("total by function", sum(one.values()), sum(other.values()))
rows = sorted(((other.get(k, 0) - one.get(k, 0), one.get(k, 0), other.get(k, 0), k) for k in {*one, *other}), key=lambda row: -abs(row[0]))
for row in rows[:12]:
    print("total of", *row)

# Where a text of the program lies that is compared more often than others: the calls into the C library.
subprocess.run(["readelf", "-SW", f"{folder}/{names[0]}.symbols"], check=True)
subprocess.run(["readelf", "-SW", f"{folder}/{names[1]}.symbols"], check=True)
print("total", subprocess.run(["ldd", "--version"], capture_output=True, text=True).stdout.split("\n")[0])
