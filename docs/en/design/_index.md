---
title: "Why cotl exists"
linkTitle: "Design"
weight: 40
description: "Why cotl exists: what more than 10,000 public configurations and scripts showed, the three levels, and how it compares with other choices."
---

Every programmable tool—and every workflow where humans supervise coding agents—eventually outgrows static configuration files. When that day comes, software designers have historically faced a binary choice: invent an ad-hoc template dialect inside YAML or JSON, or embed an unconstrained general-purpose scripting runtime such as Bash, Python, Lua, or JavaScript.

We met that choice while building a terminal whose keys, rules and agents had to be programmable. Before designing a new language, we measured what people actually write across more than 10,000 public configurations, automations, hooks, and everyday scripts.

## What the measurements showed

1. **Where a program offers only static data, a hidden language grows inside strings.**
   - Across **5,719** public Home Assistant YAML automations, **34.3%** embed template expressions inside strings.
   - Across **273** n8n workflows, **45.8%** drop into code nodes.
   - Once logic becomes "text inside text", tools lose exact line and column spans, static name checking, canonical formatting, and safe cross-file refactoring.
2. **Where a program embeds a full Turing-complete language, 90% of real code is tiny, and nobody is told ahead what it may do.**
   - Across **3,440** WezTerm Lua configurations (`2,864` functions) and **1,424** Rex configurations (`2,485` functions), only **2.8%** to **8.2%** contain an unbounded loop, and only **8.6%** to **10.2%** retain state across calls.
   - Yet a general-purpose language gives no list, before a file runs, of the programs that it may start and the files that it may write. **What the file calls, and with what, is computed as it runs,** so a tool that reads its text can often say no more than that it may do anything.
3. **Time, retries, and persisted state matter far more than arbitrary loops.**
   - In the Home Assistant corpus, only **1.0%** use an unbounded loop (and `56` of those `60` loops merely wait each turn), whereas **15.8%** require a condition to hold for a duration (`held 2m`), **13.0%** specify re-entrancy policy (`mode`), and **35.8%** persist state across runs (`keep`).
   - In GitHub Actions and n8n workflows reaching external programs or networks, **18.9%** need guaranteed cleanup (`defer`) and **3.7%–8.1%** need bounded retries and explicit failure branches (`retry N wait D`, `else`).
4. **Agents learn a clean one-page language immediately.**
   - Given a single page specifying `cotl` and one page listing a host's mounted names, coding agents that had never seen `cotl` rewrote **50** real automations (**42** valid on the first try, **48** after one round of compiler diagnostics) and **40** everyday Bash/Python/just scripts (**34** valid on the first try, **40/40** after one diagnostic round), without hallucinating keywords from other languages.

## Design thesis

> What a program may ask of the outside world is decided when it is loaded, and not observed when it runs.

`cotl` is a language of first-order effects that its host interprets. The engine performs no effect of its own. A step that uses an action, and a value that reads a fact, is a request to the host: the name of an operation with its arguments. The run goes on with the reply. One restriction carries the design:

**The operation of a request is a constant of the source text. Only its arguments are computed.**

Facts and actions are second-class: no name holds one, no function takes or gives one, and no text is turned into one. A function is no value either, so the call graph has no indirect call and is closed when a file is loaded.

The grammar keeps the two kinds of constructs apart (`Value ∩ Step = ∅`):

- **Values (`let`, `fn`, `when`, `example`)** compute over immutable data and read-only host facts. A value uses no action, waits for no time and changes nothing outside. A `fn` of several lines, with `let`, `set` and `for` of its own, is pure for whoever uses it.
- **Steps (`action`, `on`)** use host actions by literal names (`proc.run ["make", "build"]`, `file.copy from=a to=b`).

### What follows from it

| Property | Why it holds | Where it holds |
|---|---|---|
| **The set of operations that a program may request is decidable.** | The call graph is closed and of first order. `cotl effects` walks it and gives an over-approximation: each use that may happen, its written arguments, and a bound on how often where the loops around it have one. | At every level |
| **Where a request comes from is decidable.** | The same graph carries, for each request, the inputs that its arguments are computed from and those that decide whether it is made. The list is an over-approximation too: it may name an input that changes nothing, and leaves out none that does. A failure, which ends the run, is said apart. | At every level |
| **The interpreter of the effects can be replaced.** | The engine and the host share requests and replies alone. `--dry-run --assume` is a host that performs nothing. The same source with the same sequence of replies takes the same steps and counts the same units. | At every level |
| **A program has no ambient authority.** | Each fact and each action comes from the packs that a place mounts. At a place without packs a program computes and does nothing else. | At every level |
| **Every run ends by its form.** | Loops range over finite lists, and there is no `while` and no recursion (Meyer and Ritchie, 1967). A loop over a stream ends with the stream, and at the latest at the limit of units, which no wait begins anew meanwhile. | At levels 1 and 2, where each action returns |
| **A waiting run is data.** | Values hold no closure. The continuation is a position in the source, the bindings and the counts, with the hash of each file, and is written in terms of the text and not of the engine. | At a place that keeps, for waits on a time |

### Three levels

A host chooses for each place how much of the language it admits. [Levels](levels.md) describes each of them.

| Level | Admits | Guarantees | Canonical places |
|---|---|---|---|
| **1** | Expressions, comprehensions, `fn` without recursion | No effects (`E = ∅`). Ends within the units of the place. | Conditions of keybindings, routing and policy guards, functions that describe a view |
| **2** | Level 1, with actions, `for` over lists and streams, `retry`, `defer` and `on` | Ends by its form, and in a loop over a stream at the latest at its limit of units, where each action returns. Waits for a time can outlive the host (`keeps`). | `cotl serve` for events and times, actions that a person starts in an application |
| **3** | Level 2, with `while`, recursion, runs without a limit and multicore `parallel N` | The whole-file check, the `example`s, the manifest and the dry run of the other levels. No guarantee that it ends. | `cotl run` for everyday scripts and multi-command project taskfiles |

### Host-owned time

In Python or Bash, a script that sleeps for 15 minutes (`sleep 900`) holds a live process. When the daemon is upgraded or the machine restarts, what was to come after is gone. In `cotl`, time belongs to the host. A Level 2 rule that enters `wait`, `held 2m`, `every 15m` or the delay of a retry, at a place that `keeps`, is written down as data: `(line, column, lexical bindings, file SHA-256)`. No process waits for it, and the run goes on from that step when the host starts again.

### Where the guarantees end

- **A started program is opaque.** The manifest reaches as far as the operations of the host. `proc.run` is to `cotl` what a foreign function is to a typed language: the manifest says that a program is started, and which one where the text names it, and nothing of what that program does. A place that needs the full guarantee does not mount it.
- **The manifest is an upper bound.** The analysis does not follow conditions, so a use in a branch that is never taken is listed. An argument that is computed is shown as `…`.
- **Termination is that of the program, not of its actions.** An action that never returns holds its run. For started programs, `within` sets a limit.
- **A persisted run goes on at most once.** It leaves the [state](../reference/serve.md#state) before its next step is taken. A host that is killed after that has lost the run and repeats none of it. A run that waits for the answer to an action is written only where its host can find out later what became of the call ([A call that outlasts its host](../reference/rules.md)); `cotl serve` says so of none. No run is written while it waits for a program, nor while it holds something that ends with it, as a program that `proc.start` began or a file that `file.temp` made.

### What it costs

An action cannot be passed to a function or chosen by a text that was read, so nothing abstracts over actions. A choice between two actions is an `if` with both of them written. [Trade-offs](decisions.md) has the numbers behind this and behind the other choices.

### Related work

- **Effects.** Algebraic effects and their handlers separate an operation from its interpretation in the same way, and the I/O of Haskell before monads was a sequence of requests and responses. `cotl` gives up handlers that a program defines and computations as values, and has a decidable set of operations in return.
- **Termination.** Starlark and Datalog also give up general recursion for programs that end.
- **Authority.** In languages with object capabilities, as E, authority is a reference that is handed on while a program runs. In `cotl` the authority to begin an operation is a name that is bound when a file is loaded, so it can be listed, and cannot be handed on. A file may narrow what a file that it uses reaches, by `use "PATH" as NAME only [ … ]`, and that is settled at the same moment. What an operation gave, as the record of a program that `proc.start` began, is a value like any other.
- **Durable execution.** Temporal replays a recorded history. `cotl` writes the continuation itself and needs no server, and its guarantee is weaker, as described above.

None of these ideas is new by itself. What `cotl` adds is one restriction from which they follow together, in a language for everyday scripts.

## How `cotl` compares to existing choices

| Property | YAML / TOML | Starlark | POSIX Shell (`sh`/`bash`) | Python / Lua | `cotl` |
|---|---|---|---|---|---|
| Static syntax & name check before run | Keys only | Yes | No (line-by-line) | Partial (external linters) | **Yes (`cotl check --fix`)** |
| Structural termination guarantee | Trivial | Yes | No | No | **Yes at Levels 1 & 2** |
| List of the host's operations that a file may request, before it runs | N/A | No (host-dependent) | No | No | **Yes (`cotl effects`)** |
| Zero-side-effect dry run with mocked inputs | N/A | No | Manual `$DRY_RUN` | Manual mocks | **Built in (`--dry-run --assume`, `cotl try`)** |
| Zero shell word-splitting / quoting traps | Yes | Yes | No | Unless `shell=True` | **Yes (`shell_placeholder` error)** |
| Built-in CLI parser & `--help` from signature | No | No | Manual `getopts` | `argparse` boilerplate | **Built in (`action main(...)`)** |
| Durable mid-wait resume across host restarts | No | No | No | No | **Built in (`keeps` / `--state`)** |
| Canonical formatter & LSP in the same binary | Separate | Separate | Separate | Separate | **Built in (`cotl fmt`, `cotl lsp`)** |

## One language for every host

No name of an application stands in `cotl`'s grammar or in its engine: a host brings its facts, actions and events as packs, and says in a place which of them a file may use. `cotl-core` has no external crate, forbids `unsafe`, touches no interface of the operating system, and is licensed under **MIT OR Apache-2.0**. An engineer or coding agent that learns `cotl` once can use it in everyday scripts with `cotl run`, in rules with `cotl serve`, and in every [application that embeds it](embedding.md).
