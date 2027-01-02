---
title: "The three levels"
linkTitle: "Levels"
weight: 10
description: "How Level 1, Level 2 (+ keeps), and Level 3 stratify computation, and where cotl excels as an everyday scripting language."
---

Instead of designing three incompatible mini-languages—one expression filter for keybindings, one YAML DSL for event rules, and Bash or Python for CLI scripts—`cotl` defines **one coherent grammar** stratified into three formal capability levels.

The host program decides which level a **Place** accepts.

## Level 1: Pure values (`E = ∅`, always ends)

A Level 1 place admits only `let` definitions, non-recursive `fn` computations, and `example` assertions. No `action`, no `on` rule, no `keep` state, and no `while` loop can parse or load at Level 1.

- **Mathematical property:** Pure primitive-recursive computation bounded by the place's evaluation unit budget (for example, `10,000` units on a keystroke). It changes nothing outside, and it ends. What it reads are the facts that the host gives it.
- **Where it runs:**
  - Conditions of keybindings, such as `when = 'cwd starts "/srv/" and "vim" not in job'`, which an application works out at a keystroke.
  - Permission and request routing predicates.
  - Pure data transformations and declarative UI view functions (`fn view(data, state) = {…}`).

```cotl
fn is_rust_work(folder, files) =
  folder starts "/srv/" and any f in files where path.ext(f) in ["rs", "toml"]

example is_rust_work("/srv/cotl", ["Cargo.toml", "README.md"]) gives true
example is_rust_work("/tmp/notes", ["todo.txt"]) gives false
```

## Level 2: Bounded Steps & Durable Rules (`∀P, P↓`, optional `+ keeps`)

Level 2 adds `action` definitions, `on` event/clock rules, `for` loops over lists and over streams, `retry N wait D`, `wait until … up to D`, and `defer { … }` cleanup—while syntactically forbidding `while` and any recursive call cycle across functions or actions.

- **Mathematical property:** By Meyer and Ritchie's theorem on loop programs (1967), every execution path has a finite structural bound; combined with the place's unit and call caps, **every rule or action invocation ends**, provided that each action of the host that it uses returns. A loop over a stream has no such bound in its text: it ends with the stream, and at the latest at the cap of units, which no wait begins anew while the loop goes on.
- **With `keeps`:** When a place enables `keeps` (as `cotl serve --state FOLDER` does), `keep NAME = VALUE` persists state across invocations and waiting steps (`wait`, `held 2m`, `every 15m`, retry waits) are written to disk as text coordinates, so a run that waits for a time goes on after a restart. [Where the guarantees end](_index.md#where-the-guarantees-end) says which runs are not written.
- **Where it runs:**
  - `cotl serve` daemons watching logs, `inotifywait`, queues, or requests of HTTP by [`cotl-http-server`](../reference/http-server.md).
  - Actions of several steps that a person starts in an application.

```cotl
place serve lines deploy

keep consecutive_failures = 0

on deploy mode queue 5 when event.branch == "main" {
  proc.run ["make", "verify"] within=3m retry 1 wait 5s else {
    set consecutive_failures += 1
    if consecutive_failures >= 2 {
      proc.run ["notify-send", "--", "deploy", f"failed {consecutive_failures} times"]
    }
    fail failed
  }
  set consecutive_failures = 0
}
```

## Level 3: Everyday Command & File Scripting (`cotl run`)

When a developer explicitly starts a script from a terminal (`cotl run script.cotl`), work often continues until an external stream ends or a paginated API returns empty. Level 3 unlocks:

- `while VALUE { … }` loops;
- streaming loops (`for line in file.lines(path)`, `proc.lines(p)`, `script.lines`) that go on for as long as the stream does, where the place sets no caps;
- recursive pure functions and actions;
- multicore worker execution (`each x in items parallel N`).

Crucially, **Level 3 still preserves `Value ∩ Step = ∅` and literal action names**:

1. **Whole-file check before step 1:** A typo on line 180 aborts with exit status `2` before line 1 touches disk—unlike `bash`, which fails halfway through a deployment.
2. **Zero shell-quoting hazards:** `proc.run ["git", "commit", "-m", message]` passes `argv` directly to `execve`. Even `proc.run ["sh", "-c", f"rm {target}"]` is rejected at check time (`shell_placeholder`) with a hint showing positional `"$1"` passing.
3. **Zero-boilerplate CLI & Taskfile modes:**
   - With `action main(...)`, parameters automatically become positional arguments and `--flag` / `--no-flag` options with generated `--help`.
   - Without `main`, every public `action` becomes a subcommand (`cotl run tasks.cotl` lists commands with docstrings; `cotl run tasks.cotl test --loud` runs one), replacing `justfile`s with static types and effect auditing.
4. **Automatic process-group and temp-file hygiene:** Any background server started with `proc.start` (unless `stay=true`) and any scratch folder created with `file.temp` (unless `keep=true`) is automatically cleaned up after `defer` blocks when the script exits or receives `SIGINT`, `SIGTERM`, or `SIGHUP`.

## Choosing the right tool: `cotl` vs. general-purpose languages

| Task | Best choice | Why |
|---|---|---|
| Build, release, backup, CI, and migration scripts (`10–400` lines) | **`cotl run` (Level 3)** | Typed CLI flags, no quoting bugs, automatic cleanup, `cotl effects` audit, `--dry-run` simulation. |
| Multi-command repository task runner | **`cotl run tasks.cotl` (Level 3)** | Replaces `justfile` / `Makefile` shell recipes with checked cross-platform steps and `parallel N`. |
| Local log watcher, cron automation, or lightweight webhook responder | **`cotl serve` (Level 2 + `keeps`)** | Each rule ends by its form, `held` and `mode` control what goes on at a time, and a wait for a time outlives a restart. |
| App configuration, plugin hooks, policy predicates, and agent guardrails | **Embedded `cotl` (Levels 1 & 2)** | Replaces embedded Lua and YAML templates with ~38ns evaluation, no `unsafe` in the core, nothing in reach but what the host mounts, an end by its form, and a list of the host's operations that a file may request. |
| Heavy numerical algorithms, binary protocol parsers, or large libraries | **Rust, Go, or Python** | Build the core binary in Rust/Go/Python and orchestrate it cleanly from `cotl` via `proc.run` or a JSON pack. |
