# counts.sh: a few measures of 0.2.2, of #218, and of #218 with one and with two patches.
set -eu
W=$RUNNER_TEMP/w; mkdir -p "$W"; cp try/*.patch "$W"
export CARGO_PROFILE_RELEASE_STRIP=none RUSTFLAGS="--cfg fuzzing"
set -- $COMMITS
build() { rustup run "$RUST" cargo build -q --locked --release --target-dir "$W/$1" -p cotl-bench; }
git checkout -q --detach "$1"; build old
git checkout -q --detach "$2"; build new
git apply "$W/one.patch"; build one
git apply "$W/two.patch"; build two
rustup run "$RUST" cargo test -q --locked -p cotl-core 2>&1 | grep -E '^test result|FAILED|panicked' || true
T=glibc.cpu.x86_rep_movsb_threshold=1000000000:glibc.cpu.x86_rep_stosb_threshold=1000000000:glibc.cpu.hwcaps=-AVX2
count() { env -i PATH="$PATH" GLIBC_TUNABLES=$T valgrind --tool=cachegrind --cache-sim=no --cachegrind-out-file=/dev/null "$W/$1/release/cotl-bench" "$2" "$3" 2>&1 | grep 'I *refs' | sed 's/.*refs: *//; s/,//g'; }
each() {
  line="$1"
  for v in old new one two; do
    none=$(count $v "$1" 0); some=$(count $v "$1" "$2")
    line="$line $(python3 -c "print(round(($some-$none)/($2*$3),1))")"
  done
  echo "COUNT $line"
}
"$W/two/release/cotl-bench" > "$W/all"
export -f count each; export W T
xargs -P4 -L1 bash -c 'each "$0" "$1" "$2"' < "$W/all"
