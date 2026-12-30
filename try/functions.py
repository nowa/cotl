import concurrent.futures, os, re, subprocess, sys
folder, *names = sys.argv[1:]
same = "glibc.cpu.x86_rep_movsb_threshold=1000000000:glibc.cpu.x86_rep_stosb_threshold=1000000000:glibc.cpu.hwcaps=-AVX2"
def total(more, name, what, rounds):
    env = {"PATH": os.environ["PATH"], "GLIBC_TUNABLES": same + more}
    said = subprocess.run(["valgrind", "--tool=cachegrind", "--cache-sim=no", "--cachegrind-out-file=/dev/null", f"./{name}.symbols", what, str(rounds)], cwd=folder, env=env, capture_output=True, text=True, check=True).stderr
    return int(re.search(r"I\s+refs:\s+([\d,]+)", said)[1].replace(",", ""))
m = ":glibc.malloc."
kinds = ["", *(f"{m}top_pad={n}" for n in (131072, 131584, 132096, 133120, 134144, 1048576, 16777216)), f"{m}mxfast=0", f"{m}tcache_count=0",
    f"{m}trim_threshold=1000000000", f"{m}trim_threshold=1000000000{m}mmap_threshold=1000000000", f"{m}trim_threshold=1000000000{m}mmap_threshold=1000000000{m}top_pad=16777216"]
with concurrent.futures.ThreadPoolExecutor(4) as pool:
    asked = {(k, n, w, r): pool.submit(total, k, n, w, r) for k in kinds for n in names for w in ("shell_seen", "texts") for r in (4, 0)}
    for k in kinds:
        for w in ("shell_seen", "texts"):
            print("total", w, *[(asked[k, n, w, 4].result() - asked[k, n, w, 0].result()) // 4 for n in names], k.replace("glibc.malloc.", ""), flush=True)
