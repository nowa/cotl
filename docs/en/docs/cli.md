---
title: "Command-Line Reference (cotl)"
linkTitle: "CLI Manual"
weight: 20
description: "Complete reference for all subcommands, flags, JSON outputs, and exit codes of the cotl binary."
---

Every capability of the language and its two standard hosts lives inside one binary, `cotl`.

## Subcommands

### `cotl run`

```text
cotl run [--dry-run [--assume NAME=VALUE]…] [--trace] [--place FILE]
         [--parallel threads|processes|turns] FILE [WORD …]
```

Runs `FILE` as a Level 3 script ([RFC 0018](../rfcs/0018-cotl-run-a-host-for-everyday-scripts.md)). Options before `FILE` belong to `cotl run`; every word after `FILE` is parsed against the parameters of `action main(...)` (or selects a named public action when `main` is omitted).

- `--dry-run`: evaluates the control flow without executing external actions; mocked values come from `--assume` (written as `cotl` literals, e.g. `--assume proc.read='"v1.2"'`).
- `--trace`: prints `FILE:LINE: CALL` to stderr before each host call executes.
- `--place FILE`: restricts the script to a custom JSON place that mounts a subset of `run`.

### `cotl serve`

```text
cotl serve [--dry-run [--assume NAME=VALUE]…] [--trace] [--json] [--place FILE]
           [--state FOLDER] [--lines NAME | --pack FILE] FILE …
           [-- PROGRAM [ARGUMENT …]]
```

Stays running and triggers rules in `FILE …` from clock events and from the standard output of `PROGRAM` ([RFC 0019](../rfcs/0019-cotl-serve-a-host-for-rules.md)).

- `--lines NAME`: treats each output line of `PROGRAM` as an event named `NAME` (parsed as JSON fields if an object, else `{line: TEXT}`).
- `--pack FILE`: speaks the bidirectional JSON-lines pack protocol with `PROGRAM`.
- `--state FOLDER`: enables `keeps`, persisting `keep` values and mid-wait continuations across restarts.

### `cotl check`

```text
cotl check [--json] [--fix] [--place FILE] [--pack FILE]… [--lines NAME] FILE …
```

Checks grammar, name resolution against each file's declared `place` (or CLI options), and inline `example` assertions. `--fix` applies mechanical error fixes in up to eight rounds without touching files that have warnings only.

### `cotl fmt`

```text
cotl fmt [--check] FILE …
cotl fmt [--check] -
```

Rewrites files into the one canonical indentation and spacing layout ([RFC 0021](../rfcs/0021-cotl-fmt-one-layout-for-a-file.md)). `--check` exits with `1` when any file differs from canonical layout and `2` on syntax errors.

### `cotl effects`

```text
cotl effects [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …
```

Prints every external effect (`starts`, `writes`, `reads`, `removes`, `prints`, etc.) reachable from each public action and rule, with written literal arguments, maximum call multiplicity (`at most N`), and `deferred` status.

### `cotl try`

```text
cotl try [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--event JSON] [--assume NAME=VALUE]… FILE:LINE
```

Works out the single action or rule starting on `LINE` without executing external actions, printing rule trigger status, read facts, call sequence, updated `keep` bindings, and return value or failure.

### `cotl describe`, `cotl guide`, `cotl lsp`

- `cotl describe [--json] [function [NAME] | place [run | serve] | fact NAME | action NAME | event NAME]`: inspects language version, built-in function schemas, or mounted place definitions.
- `cotl guide [language | run | serve | moving]`: prints the embedded Markdown guides.
- `cotl lsp`: starts the Language Server Protocol server on stdin/stdout ([RFC 0020](../rfcs/0020-cotl-in-an-editor.md)).

## Exit statuses

| Status | Meaning |
|---|---|
| `0` | Success (`check` clean, `fmt --check` formatted, `run` / `try` completed). |
| `1` | Finding or runtime failure (`check` found errors, `fmt --check` saw unformatted files, `try` rule not set off, or unhandled `fail`). |
| `2` | Usage, CLI flag, or pre-run load error—nothing was executed or modified. |
| `1..255` | Propagated exit code of a failed child command in `cotl run`. |
| `128 + N` | Terminated by Unix signal `N`. |
