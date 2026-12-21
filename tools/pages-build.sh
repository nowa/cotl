#!/bin/sh
# Reproducible Cloudflare Pages & CI site build script for cotl.dev.
# Ensures the exact pinned Hugo version from mise.toml (verified by SHA-256)
# before building site/public with --panicOnWarning.

set -eu

ROOT=$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)
cd "$ROOT"

HUGO_VERSION_PIN=$(sed -n 's/^hugo = "\(.*\)"$/\1/p' mise.toml)
HUGO_SHA256="841a5462853aefc9942e4de1e8a5d75584b6a5181941e6ad3f1d745190e03cd8"

HUGO_BIN=""
if command -v hugo >/dev/null 2>&1 && hugo version 2>/dev/null | grep -q "v${HUGO_VERSION_PIN}"; then
  HUGO_BIN="hugo"
elif command -v mise >/dev/null 2>&1 && mise exec -- hugo version 2>/dev/null | grep -q "v${HUGO_VERSION_PIN}"; then
  exec mise exec -- hugo --source site --gc --cleanDestinationDir --panicOnWarning
fi

if [ -z "$HUGO_BIN" ]; then
  CACHE_DIR="${TMPDIR:-/tmp}/cotl-hugo-${HUGO_VERSION_PIN}"
  if [ ! -x "$CACHE_DIR/hugo" ]; then
    mkdir -p "$CACHE_DIR"
    ARCHIVE="$CACHE_DIR/hugo.tar.gz"
    URL="https://github.com/gohugoio/hugo/releases/download/v${HUGO_VERSION_PIN}/hugo_${HUGO_VERSION_PIN}_linux-amd64.tar.gz"
    curl -sSfL -o "$ARCHIVE" "$URL"
    printf '%s  %s\n' "$HUGO_SHA256" "$ARCHIVE" | sha256sum --check
    tar -xzf "$ARCHIVE" -C "$CACHE_DIR" hugo
    rm -f "$ARCHIVE"
  fi
  HUGO_BIN="$CACHE_DIR/hugo"
fi

exec "$HUGO_BIN" --source site --gc --cleanDestinationDir --panicOnWarning
