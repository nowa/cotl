---
title: "Why cotl Exists"
linkTitle: "Why cotl"
weight: 10
description: "Why we built cotl while designing cotty: empirical data across 10,000+ configs and scripts, the sub-Turing hierarchy, and honest comparisons."
---

Every programmable tool—and every workflow where humans supervise coding agents—eventually outgrows static configuration files. When that day comes, software designers have historically faced a binary choice: invent an ad-hoc template dialect inside YAML or JSON, or embed an unconstrained general-purpose scripting runtime such as Bash, Python, Lua, or JavaScript.

We ran into that exact wall while designing [cotty](https://nowa.im/cotty/), a native terminal, cross-machine multiplexer, and programmable session kernel built for developers running fleets of coding agents. Before designing a new language, we measured what people actually write across more than 10,000 public configurations, automations, hooks, and everyday scripts ([RFC 0017](../rfcs/0017-a-language-for-rules-and-steps.md), [RFC 0018](../rfcs/0018-cotl-run-a-host-for-everyday-scripts.md)).

## What the measurements showed

1. **Where a program offers only static data, a hidden language grows inside strings.**
   - Across **5,719** public Home Assistant YAML automations, **34.3%** embed template expressions inside strings.
   - Across **273** n8n workflows, **45.8%** drop into code nodes.
   - Once logic becomes "text inside text", tools lose exact line and column spans, static name checking, canonical formatting, and safe cross-file refactoring.
2. **Where a program embeds a full Turing-complete language, 90% of real code is tiny—yet all static guarantees are lost.**
   - Across **3,440** WezTerm Lua configurations (`2,864` functions) and **1,424** Rex configurations (`2,485` functions), only **2.8%** to **8.2%** contain an unbounded loop, and only **8.6%** to **10.2%** retain state across calls.
   - Yet because the host admits arbitrary Turing-complete code, Rice's theorem applies: before running an agent-authored config or hook, **nothing can decide whether it halts or list which external binaries and files it may touch**.
3. **Time, retries, and persisted state matter far more than arbitrary loops.**
   - In the Home Assistant corpus, only **1.0%** use an unbounded loop (and `56` of those `60` loops merely wait each turn), whereas **15.8%** require a condition to hold for a duration (`held 2m`), **13.0%** specify re-entrancy policy (`mode`), and **35.8%** persist state across runs (`keep`).
   - In GitHub Actions and n8n workflows reaching external programs or networks, **18.9%** need guaranteed cleanup (`defer`) and **3.7%–8.1%** need bounded retries and explicit failure branches (`retry N wait D`, `else`).
4. **Agents learn a clean one-page language immediately.**
   - Given a single page specifying `cotl` and one page listing a host's mounted names, coding agents that had never seen `cotl` rewrote **50** real automations (**42** valid on the first try, **48** after one round of compiler diagnostics) and **40** everyday Bash/Python/just scripts (**34** valid on the first try, **40/40** after one diagnostic round), without hallucinating keywords from other languages.

## The mathematical answer: `Value ∩ Step = ∅` and `L1 ⊂ L2 ⊂ L3`

`cotl` resolves the tension between expressiveness and pre-execution transparency through three structural invariants:

### 1. Syntactic separation of pure computation and external effects

A `cotl` file has two disjoint kinds of constructs:

- **Values (`let`, `fn`, `when`, `example`)** compute over immutable data and read-only host facts. A value cannot invoke an action, wait on a clock, or mutate outside state. Even a multi-line `fn` with local `let`, `set`, and `for` loops is externally pure.
- **Steps (`action`, `on`)** invoke host actions by **literal names written in the source text** (`proc.run ["make", "build"]`, `file.copy from=a to=b`). Functions are never first-class values stored in variables, and action names are never computed dynamically.

Because the call graph of a file is closed and static, `cotl effects` computes the conservative upper-bound multiset of external effects—including literal arguments, loop bounds (`at most 1`), and `defer` status—in linear time before a single instruction runs.

### 2. Three stratified levels instead of one-size-fits-all Turing completeness

Rather than forcing keystroke hot paths and CLI build scripts into the same computability class, each host **Place** mounts `cotl` at one of three formal levels:

| Level | Permitted constructs | Formal guarantee | Canonical places |
|---|---|---|---|
| **Level 1** | Pure expressions, bounded comprehensions, non-recursive `fn` | Zero side effects (`E = ∅`); bounded units guarantee sub-microsecond halting | `cotty` keybinding `when` conditions, routing & policy guards, declarative view functions |
| **Level 2** | Level 1 + host `action` calls, `for` over finite lists, `retry`, `defer`, `on` rules (no `while`, no streams, no recursion) | Structural termination on every invocation (Meyer & Ritchie, 1967); optional `keeps` persists mid-wait continuations across restarts | `cotl serve` event/clock daemons, `cotty` interactive actions & session rules |
| **Level 3** | Level 2 + `while`, streaming `for` (`file.lines`, `proc.lines`, `script.lines`), recursion, multicore `parallel N` | Whole-file static checking, inline `example` verification, static `cotl effects` audit, and `--dry-run --assume` dry runs | `cotl run` everyday scripts and multi-command project taskfiles |

### 3. Host-owned time and algebraic continuations (`keeps`)

In Python or Bash, a script sleeping for 15 minutes (`sleep 900`) ties up a live OS process; if the daemon upgrades or the machine restarts, the pending action vanishes. In `cotl`, time belongs to the host: when a Level 2 rule enters `wait`, `held 2m`, `every 15m`, or a retry delay at a place that `keeps`, the VM serializes the run as pure text-anchored data—`(line, column, lexical bindings, file SHA-256)`—and resumes from that exact step when the host restarts.

## How `cotl` compares to existing choices

| Property | YAML / TOML | Starlark | POSIX Shell (`sh`/`bash`) | Python / Lua | `cotl` |
|---|---|---|---|---|---|
| Static syntax & name check before run | Keys only | Yes | No (line-by-line) | Partial (external linters) | **Yes (`cotl check --fix`)** |
| Structural termination guarantee | Trivial | Yes | No | No | **Yes at Levels 1 & 2** |
| Static side-effect manifest (`starts`/`writes`/`reads`) | N/A | No (host-dependent) | No | No | **Yes (`cotl effects`)** |
| Zero-side-effect dry run with mocked inputs | N/A | No | Manual `$DRY_RUN` | Manual mocks | **Built in (`--dry-run --assume`, `cotl try`)** |
| Zero shell word-splitting / quoting traps | Yes | Yes | No | Unless `shell=True` | **Yes (`shell_placeholder` error)** |
| Built-in CLI parser & `--help` from signature | No | No | Manual `getopts` | `argparse` boilerplate | **Built in (`action main(...)`)** |
| Durable mid-wait resume across host restarts | No | No | No | No | **Built in (`keeps` / `--state`)** |
| Canonical formatter & LSP in the same binary | Separate | Separate | Separate | Separate | **Built in (`cotl fmt`, `cotl lsp`)** |

## Why independent from `cotty`

Although [cotty](https://nowa.im/cotty/) is `cotl`'s first host, not a single identifier of `cotty` exists in `cotl`'s grammar or core engine. `cotl-core` depends on zero external crates, forbids `unsafe`, touches no OS interfaces, and is dual-licensed under **MIT OR Apache-2.0**. An engineer or coding agent that learns `cotl` once can use it for `cotty` terminal workflows, everyday `cotl run` build scripts, `cotl serve` system daemons, and custom host applications alike.
