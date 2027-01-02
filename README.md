# cotl — See what code may do before it runs

**cotl** (pronounced "cottle") is a lightweight, embeddable open-source programming language (`MIT OR Apache-2.0`) for everyday scripts, event daemons, and embedded extensions. It lets you approve a program that you did not write: what the program may do can be read before it runs.

One rule carries the language: **what a program does is written out in its text, and only what it does it with is computed.** From it follows the rest:

- **You see it first (`Value ∩ Step = ∅`).** A value (`let`, `fn`, `when`, `example`) computes and changes nothing. A step invokes a host `action` whose name is written literally in source and never computed. Because the call graph is closed when a file is loaded, `cotl` checks every name and inline unit test, lists each host operation by which a file may read, change or start something (`cotl effects`), and walks real branches without performing one action (`--dry-run --assume`). Where a script starts another program, the list says so; what that program does is beyond it.
- **One grammar, three host capability levels (`L1 ⊂ L2 ⊂ L3`).** Mount Level 1 for pure conditions at ~38ns; Level 2 for actions and for event and timer rules, without `while` and recursion, so that each run ends by its form; or Level 3 (`cotl run`) for full everyday scripts with `while`, streaming lines, and multicore `parallel N`.
- **Host-owned time: a wait can outlive a restart.** With `--state`, a Level 2 rule that waits for a time (`held 2m`, `every 15m`, `wait`) is written to disk as positions in its source and its values, and goes on after a daemon or machine restart.
- **What it is not given, it cannot use, in any host.** Hosts declare allowed facts, actions, and events in pure JSON Schema packs (`--pack`), and the language has no host globals of its own. One self-contained `cotl` binary checks, formats, dry-runs, and serves LSP intelligence for every host.
- **Fits on one page.** The entire language specification fits on one page (`cotl guide`), enabling both developers and zero-shot coding agents (`40/40` pass rate) to write clean, auditable automation immediately.

This repository holds the language engine, two standalone hosts (`cotl run` and `cotl serve`), the WebAssembly + `cotl-lsp` IDE Playground of [cotl.dev](https://cotl.dev), editor packages for five editors, and its own self-hosted build and verification scripts (`tasks.cotl`, `tools/verify.cotl`, `editors/queries.cotl`)—originally born in [cotty](https://nowa.im/cotty/):

- `cotl run` executes everyday command-line scripts and multi-subcommand project taskfiles—replacing fragile POSIX shell scripts, `justfile`s, and 50–400 line glue Python scripts.
- `cotl serve` runs long-lived event and timer rules, whose waits can outlive a restart, over `journalctl`, clocks, or custom JSON-lines protocols.
- `cotl-core` embeds directly into host applications (Levels 1 & 2, zero `unsafe`, 7–27% faster than Lua 5.4 and Python)—replacing opaque embedded Lua configs, plugins, and YAML string templates with capability packs in JSON Schema, which are all that a file can use, and a static manifest of the host operations that a file may request.

[Website & IDE Playground (cotl.dev)](https://cotl.dev) · [中文说明](README.zh.md) · [Design System](DESIGN.md) · [Born in cotty](https://nowa.im/cotty/)

## A script

```cotl file=release.cotl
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

# The name under which a page is served: without its ending, but for the first page.
fn served(page) =
  if path.stem(page) == "index" then "index.html" else path.stem(page)

example served("public/about.html") gives "about"
example served("public/index.html") gives "index.html"
```

The words of the command line are the arguments of `main`, and the head of `main` is the usage:

```text
$ cotl run release.cotl /srv/site --force
$ cotl run release.cotl --help
usage: release.cotl TO [--force]
  Builds the pages and copies them to where they are served.
  TO       text
  --force  bool, false without it
```

## Before it runs

`cotl check` reads a file and says what is wrong in it, each finding with its line, a code, and often the fix. The two examples of the file are computed there too.

```text
$ cotl check release.cotl
ok: 1 file
```

`cotl effects` lists what a file may start, write, remove and read. Below each use it says what the arguments are computed from (`from`) and what decides whether it happens (`by`):

```text
$ cotl effects release.cotl
release.cotl:3: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
release.cotl:7: starts: proc.run ["make", "build"]; in main; at most 1
release.cotl:8: reads: file.glob("public/*.html"); in main; at most 1
release.cotl:9: writes: file.copy … to=…; in main
  from from file.glob("public/*.html")
  to from file.glob("public/*.html"), the argument to
  by file.glob("public/*.html")
release.cotl:11: prints: out.print f"copied to {…}"; in main; at most 1
  text from the argument to
```

`cotl run --dry-run` works a run out and does nothing. Each call is printed, and gives what an `--assume` says:

```text
$ cotl run --dry-run --assume proc.read='" M a.md"' release.cotl /srv/site
release.cotl:3: proc.read ["git", "status", "--porcelain"]
release.cotl:5: script.fail "there are changes that are not committed"
release.cotl:5: failed: there are changes that are not committed
```

## A rule

```cotl file=journal.cotl
place serve lines journal

# Shows an error of the journal on the desktop. Twenty may wait, and what comes past that is
# passed over.
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Says each hour that the host is there.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

The first line says where the file is read: at the place `serve`, with a source whose lines are events named `journal`. The program after `--` is the source: each line that it writes is an event.

```text
$ cotl check journal.cotl
$ cotl serve journal.cotl -- journalctl -f -o json
```

## The tool

| Command | What it does |
|---|---|
| `cotl run FILE [WORD …]` | Runs a script. With `--dry-run` the run is worked out and nothing is done, and with `--trace` each call is printed before it is done. |
| `cotl serve FILE … [-- PROGRAM …]` | Stays and sets off the rules of the files, by the clock and by the lines of the program. |
| `cotl check FILE …` | Reads files and prints what it finds. With `--fix` it puts the fixes of the errors into the files. |
| `cotl fmt FILE …` | Writes files in the one layout of the language: how far each line stands in, and the spaces within it. The lines stay the author's. With `--check` it writes nothing and names the files that are not in the layout. |
| `cotl effects FILE …` | Lists each use that has an effect: what a file may start, write, remove and read, and what each use comes from. |
| `cotl try FILE:LINE` | Works out the action or the rule on a line, and does nothing. |
| `cotl try --events EVENTS FILE` | Plays events to rules by their times, on a clock of its own. |
| `cotl describe` | Prints the version of the language and its functions; `cotl describe place run` prints a place and every name that it mounts. |
| `cotl guide` | Prints the guide: the language on one page, a page for each host, and a page on moving a shell script, a justfile or a small Python script. |
| `cotl lsp` | Speaks the Language Server Protocol with an editor: the findings of `cotl check` while a file is written, their fixes, what each name is, where a name of a file is given and used, another name for it in every file that names it, and the layout of `cotl fmt`. |

`cotl help` prints the usage, and `cotl help COMMAND` or `cotl COMMAND --help` that of one command; `cotl version` prints the version of the tool. An option takes its value as the next word or behind `=`, as `--place=FILE`, and a word that a command does not take ends it before a file is read or written. How an editor takes the server, and the two grammars that colour a file where no server runs, are in [editors](editors/README.md).

## Installing and building

Each [release](https://github.com/nowa/cotl/releases) has the tool for Linux and macOS, and `cargo install cotl` builds it from crates.io: [Learn](docs/en/learn/_index.md) begins with that. From the root of the repository, with the stable toolchain of Rust:

```sh
cargo build --release -p cotl
```

The tool is `target/release/cotl`. Its tests run on Linux and on macOS. Three crates come from outside: `libc`, for the groups of processes and their signals, and `rustls` with `ring`, for `https`. `ring` holds C and assembly, so a build needs a C compiler; `--no-default-features` builds the tool without `https` and without them. Once built, the repository's own tasks and site verifier run in cotl itself (`cotl run tasks.cotl` and `cotl run tasks.cotl verify`).

## The crates

| Crate | What it holds |
|---|---|
| `cotl-core` | The language: the reader of its text with its findings, the engine and the reference that run a file, and what a host needs. It reaches no file, no clock and no thread, and has no `unsafe`. |
| `cotl-std` | The standard packs: `clock`, `env` and `file`. |
| `cotl-rules` | Rules in a program of one's own: events, waits, answers and what is kept, without a clock, a file or a thread. |
| `cotl-c` | The C interface: `cotl.h` with a shared and a static library, for a program that is not in Rust. |
| `cotl-http` | HTTP/1.1 as bytes, for a client and for a server. It opens no connection, and has no `unsafe`. |
| `cotl-http-server` | The program that hands requests of HTTP to the rules of `cotl serve`. |
| `cotl-run` | The two hosts, `cotl run` and `cotl serve`, with their places and their packs. |
| `cotl-lsp` | The server of `cotl lsp`, without its pipes. |
| `cotl-made` | Files of cotl made from the grammar, for the tests and for the fuzzer. |
| `cotl-wasm` | The WebAssembly analysis and dry-run engine of [cotl.dev](https://cotl.dev), with zero `unsafe` blocks. |
| `cotl` | The tool. |

## Documentation

| Part | Holds |
|---|---|
| [Learn](docs/en/learn/_index.md) | A first script, a first rule, and how scripts of other languages are moved. |
| [Guide](docs/en/guide/_index.md) | The language on one page, scripts, rules, tests, and the editors. |
| [Reference](docs/en/reference/_index.md) | Every form, function, step, fact and action, the command line, and the packs. |
| [Design](docs/en/design/_index.md) | Why the language is as it is, how it is built, and how an application takes it. |
| [Releases](docs/en/releases/_index.md) | What each version changed, and what is still to come. |

The language is at its version 0: what a file may say can still change, and each change is told in [the releases](docs/en/releases/_index.md).

## License

MIT or Apache-2.0, at your choice: [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
