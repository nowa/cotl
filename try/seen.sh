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
zeros() { printf "%0${1}d" "$2"; }
# The same work with a longer word on the command line: `00004` is read as 4. Only the heap lies otherwise.
for c in $COMMITS; do
  for z in 1 9 25 41 73 137 265 521 1033 2057 4105 9001; do
    none=$(count "$c" shell_seen "$(zeros $z 0)" /dev/null); some=$(count "$c" shell_seen "$(zeros $z 4)" /dev/null)
    echo "$c word of $z: $(python3 -c "print(round(($some-$none)/800,1))")"
  done
done
c=${COMMITS#* }
env -i PATH="$PATH" GLIBC_TUNABLES=$T valgrind --tool=callgrind --separate-callers=4 --callgrind-out-file="$W/call" "$W/$c/release/cotl-bench" shell_seen 4 > /dev/null 2>&1
callgrind_annotate --threshold=99.99 --inclusive=yes "$W/call" | grep -E "finish_grow|grow_one|do_reserve" | sed 's/\[.*//; s/<alloc::raw_vec:://g' | cut -c1-420 | head -60
