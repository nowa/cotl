# cotl

cotl, said "cottle", is a language for the logic that lies between data and a general language: an everyday script that starts programs, steps with a choice, another try and a clean-up, a rule that runs on events and on time. Data cannot say these. A general language can, but nothing can tell ahead whether its script ends, what it may start or change, or what becomes of it when its process ends while it waits. cotl is made so that the text tells, to the person who reads a file and to the agent that wrote it.

How the text tells:

- **Two kinds of line.** A value is computed and changes nothing. A step uses an action, whose name is written and never computed. So the whole of a file can be read before any of it runs: a tool checks every name, computes the examples that are written in the file, lists the programs that it may start and the files that it may write, and works a run out with nothing done.
- **Three levels.** A place takes values alone; or steps as well, where no loop is without a bound and nothing calls itself, so that every run ends by its form; or, for a script that a person starts, loops that go on until their work is done as well.
- **Time is the host's.** A rule joins an event to steps. A rule that waits is data that its host keeps: it goes on after the host has started again.
- **Nothing of a host is in the language.** The program that runs a file is its host. A host says in data which facts a file may read, which actions it may use and which events it may hear. So one tool checks, tries and lists the files of every host, and an agent that has learnt the language for one host writes it for another.
- **One page holds the language.** The guide comes with the tool, with the language on one page and a page for each host. It is written for a person and for an agent that has never seen cotl: each example of it is a file that `cotl check` accepts.

This repository holds the language, two standalone hosts, the WebAssembly engine of [cotl.dev](https://cotl.dev), and one tool, `cotl` (born in [cotty](https://nowa.im/cotty/)):

- `cotl run` runs a file as a script that a person starts from a shell. It stands where a shell script, a justfile or a small Python script stands, and it can be used every day as it is.
- `cotl serve` stays, takes the events of the clock and of one program that it starts, and sets off the rules of files.

[Website & Playground (cotl.dev)](https://cotl.dev) · [中文说明](README.zh.md) · [Born in cotty](https://nowa.im/cotty/)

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

`cotl effects` lists what a file may start, write, remove and read:

```text
$ cotl effects release.cotl
release.cotl:3: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
release.cotl:7: starts: proc.run ["make", "build"]; in main; at most 1
release.cotl:8: reads: file.glob("public/*.html"); in main; at most 1
release.cotl:9: writes: file.copy … to=…; in main
release.cotl:11: prints: out.print …; in main; at most 1
```

`cotl run --dry` works a run out and does nothing. Each call is printed, and gives what an `--assume` says:

```text
$ cotl run --dry --assume proc.read='" M a.md"' release.cotl /srv/site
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
| `cotl run FILE [WORD …]` | Runs a script. With `--dry` the run is worked out and nothing is done, and with `--trace` each call is printed before it is done. |
| `cotl serve FILE … [-- PROGRAM …]` | Stays and sets off the rules of the files, by the clock and by the lines of the program. |
| `cotl check FILE …` | Reads files and prints what it finds. With `--fix` it puts the fixes of the errors into the files. |
| `cotl fmt FILE …` | Writes files in the one layout of the language: how far each line stands in, and the spaces within it. The lines stay the author's. With `--check` it writes nothing and names the files that are not in the layout. |
| `cotl effects FILE …` | Lists each use that has an effect: what a file may start, write, remove and read. |
| `cotl try FILE:LINE` | Works out the action or the rule on a line, and does nothing. |
| `cotl describe` | Prints the version of the language and its functions; `cotl describe place run` prints a place and every name that it mounts. |
| `cotl guide` | Prints the guide: the language on one page, a page for each host, and a page on moving a shell script, a justfile or a small Python script. |
| `cotl lsp` | Speaks the Language Server Protocol with an editor: the findings of `cotl check` while a file is written, their fixes, what each name is, where a name of a file is given and used, another name for it in every file that names it, and the layout of `cotl fmt`. |

`cotl help` prints the usage, and `cotl help COMMAND` or `cotl COMMAND --help` that of one command; `cotl version` prints the version of the tool. An option takes its value as the next word or behind `=`, as `--place=FILE`, and a word that a command does not take ends it before a file is read or written. How an editor takes the server, and the two grammars that colour a file where no server runs, are in [editors](editors/README.md).

## Building

With the stable toolchain of Rust, from the root of the repository:

```sh
cargo build --release -p cotl
```

The tool is `target/release/cotl`. It is built for Linux, and its tests pass on macOS as well. One crate comes from outside, `libc`, for the groups of processes and their signals. Once built, the repository's own tasks and site verifier run in cotl itself (`cotl run tasks.cotl` and `cotl run tasks.cotl verify`).

## The crates

| Crate | What it holds |
|---|---|
| `cotl-core` | The language: the reader of its text with its findings, the engine and the reference that run a file, and what a host needs. It reaches no file, no clock and no thread, and has no `unsafe`. |
| `cotl-std` | The standard packs: `clock`, `env` and `file`. |
| `cotl-run` | The two hosts, `cotl run` and `cotl serve`, with their places and their packs. |
| `cotl-lsp` | The server of `cotl lsp`, without its pipes. |
| `cotl-made` | Files of cotl made from the grammar, for the tests and for the fuzzer. |
| `cotl-wasm` | The WebAssembly analysis and dry-run engine of [cotl.dev](https://cotl.dev), with zero `unsafe` blocks. |
| `cotl` | The tool. |

## The design

- The language: [RFC 0017](docs/en/rfcs/0017-a-language-for-rules-and-steps.md).
- `cotl run`: [RFC 0018](docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md).
- `cotl serve`: [RFC 0019](docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md).
- `cotl lsp` and the editors: [RFC 0020](docs/en/rfcs/0020-cotl-in-an-editor.md).
- `cotl fmt`: [RFC 0021](docs/en/rfcs/0021-cotl-fmt-one-layout-for-a-file.md).
- How it is built: [Architecture & Crates](docs/en/docs/architecture.md).

`cotl run` is built whole, as RFC 0018 says it, `cotl serve` as RFC 0019 says it for its version 0, `cotl lsp` as RFC 0020 says it, and `cotl fmt` as RFC 0021 says it. The language is at its version 0: what a file may say can still change, each time with a line in the revisions of its RFC.

## License

MIT or Apache-2.0, at your choice: [LICENSE-MIT](LICENSE-MIT) and [LICENSE-APACHE](LICENSE-APACHE).
