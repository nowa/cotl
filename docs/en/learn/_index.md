---
title: "Get started with cotl"
linkTitle: "Learn"
weight: 10
description: "Install cotl, write your first everyday script and durable event rule, inspect static side effects, and simulate runs with --dry-run."
---

`cotl` is one program without parts to install beside it, for Linux and macOS.

## 1. Install

Each [release](https://github.com/nowa/cotl/releases) has the program for four systems. Set `target` to yours:

```sh
version=0.2.7
target=x86_64-unknown-linux-gnu
from=https://github.com/nowa/cotl/releases/download/v$version
curl -fLO "$from/cotl-$version-$target.tar.gz"
tar -xzf "cotl-$version-$target.tar.gz"
sudo install -m 755 "cotl-$version-$target/cotl" /usr/local/bin/cotl
cotl version
```

| System | `target` |
|---|---|
| Linux on x86-64, with glibc 2.35 or newer | `x86_64-unknown-linux-gnu` |
| Linux on ARM, with glibc 2.35 or newer | `aarch64-unknown-linux-gnu` |
| macOS on Apple silicon | `aarch64-apple-darwin` |
| macOS on Intel | `x86_64-apple-darwin` |

The archive also has [`cotl-http-server`](../guide/http.md), which hands requests of HTTP to rules. Install it in the same way where you need it.

Beside the archives, `SHA256SUMS` has the checksum of each. The programs for macOS are tried on macOS 15, and carry no signature of a registered developer: macOS runs one that `curl` loaded, and stops one that a browser loaded until you allow it.

With Rust 1.100 or newer, Cargo builds the programs from [crates.io](https://crates.io/crates/cotl), on Linux without glibc as well. It needs a C compiler, as `cc` of GCC or Clang, since the library for TLS holds C and assembly:

```sh
cargo install cotl cotl-http-server
```

At any moment offline, `cotl guide` prints the complete built-in documentation (`language`, `run`, `serve`, `moving`), and `cotl describe place run` prints every mounted fact and action.

## 2. Write an everyday script (`release.cotl`)

```cotl
# Builds the pages and copies them to where they are served.
action main(to: text, force: bool = false) {
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" and not force {
    script.fail "there are changes that are not committed"
  }
  proc.run ["make", "build"]
  for page in file.glob("public/*.html") {
    file.copy from=page to=path.join(to, served(page))
  }
  out.print f"copied to {to}"
}

# The name under which a page is served: without its ending, except index.html.
fn served(page) =
  if path.stem(page) == "index" then "index.html" else path.stem(page)

example served("public/about.html") gives "about"
example served("public/index.html") gives "index.html"
```

## 3. Audit, dry-run, and execute

Before executing a single process, inspect what the file does:

```sh
# 1. Static check + run inline examples
cotl check release.cotl

# 2. Canonical format
cotl fmt release.cotl

# 3. What it may start, read and write, and where the arguments come from
cotl effects release.cotl

# 4. Zero-side-effect dry run with mocked git output
cotl run --dry-run --assume proc.read='" M a.md"' release.cotl /srv/site

# 5. Auto-generated CLI help from `action main(...)`
cotl run release.cotl --help

# 6. Execute for real
cotl run release.cotl /srv/site --force
```

## 4. Run a durable event rule (`journal.cotl`)

```cotl
place serve lines journal

# Shows desktop notifications on priority 0..3 journal errors.
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Prints an hourly heartbeat.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

Check and run it against `journalctl`:

```sh
cotl check journal.cotl
cotl serve --state ~/.local/state/journal-rules journal.cotl -- journalctl -f -o json
```
