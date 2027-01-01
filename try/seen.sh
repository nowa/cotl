# seen.sh: the instructions of a few measures of two commits, and which functions differ.
set -eu
W=$RUNNER_TEMP/w; mkdir -p "$W"
export CARGO_PROFILE_RELEASE_STRIP=none RUSTFLAGS="--cfg fuzzing"
for c in $COMMITS; do
  git checkout -q --detach "$c"
  rustup run "$RUST" cargo build -q --locked --release --target-dir "$W/$c" -p cotl-bench
done
T=glibc.cpu.x86_rep_movsb_threshold=1000000000:glibc.cpu.x86_rep_stosb_threshold=1000000000:glibc.cpu.hwcaps=-AVX2
count() { env -i PATH="$PATH" GLIBC_TUNABLES=$T valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file="$4" "$W/$1/release/cotl-bench" "$2" "$3" 2>&1 | grep 'I *refs' | sed 's/.*refs: *//; s/,//g'; }
grep -m1 'model name' /proc/cpuinfo
for c in $COMMITS; do for r in 0 1 2 3 4 8; do echo "$c shell_seen $r $(count "$c" shell_seen $r /dev/null)"; done; count "$c" shell_seen 4 "$W/cg.$c" > /dev/null; done
python3 - $COMMITS <<'P'
import sys,re,os
W=os.environ['RUNNER_TEMP']+'/w/cg.'
def read(p):
    fn=None; d={}
    for l in open(p):
        if l.startswith('fn='): fn=re.sub(r'::h[0-9a-f]{16}|_[0-9]+$','',l[3:].strip())
        elif l[:1].isdigit() and fn: d[fn]=d.get(fn,0)+int(l.split()[1])
    return d
a,b=(read(W+x) for x in sys.argv[1:3])
for f in sorted(set(a)|set(b),key=lambda f:-abs(b.get(f,0)-a.get(f,0)))[:14]: print(b.get(f,0)-a.get(f,0),a.get(f,0),b.get(f,0),f[:150])
P
for c in $COMMITS; do
  env -i PATH="$PATH" GLIBC_TUNABLES=$T valgrind --tool=callgrind --callgrind-out-file="$W/call.$c" "$W/$c/release/cotl-bench" shell_seen 4 > /dev/null 2>&1
  echo "== $c: who calls memcpy and realloc"
  callgrind_annotate --tree=caller --threshold=99.9 "$W/call.$c" | grep -A0 -B14 -E '\* .*(memcpy|memmove|realloc)' | cut -c1-170 | head -60
done
