---
title: "Get started with cotl"
linkTitle: "Learn"
weight: 10
description: "Install cotl, write your first everyday script and durable event rule, inspect static side effects, and simulate runs with --dry-run."
---

`cotl` builds as a single self-contained binary on Linux and macOS with Rust's stable toolchain (`libc` is its sole external dependency).

## 1. Install

```sh
cargo install --git https://github.com/nowa/cotl cotl
cotl version
```

Or build directly from a local clone:

```sh
git clone https://github.com/nowa/cotl
cd cotl
cargo build --release -p cotl
# Binary is at target/release/cotl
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
