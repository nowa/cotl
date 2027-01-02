---
title: "cotl"
description: "A language whose programs can be judged before they run: what they do is written out in their text. For everyday scripts, for rules, and inside your own application."
---

**cotl** (pronounced "cottle") is an open-source programming language (`MIT OR Apache-2.0`) for everyday scripts, for rules that keep running, and for use inside an application. It lets you approve a program that you did not write: what the program may do can be read before it runs.

`cotl` was made for [cotty](https://nowa.im/cotty/), a native terminal for sessions on several machines. The grammar of `cotl` names nothing of any host, and `cotl` runs on its own on Linux, on macOS and as WebAssembly.

## One rule, and what follows

**What a program does is written out in its text. Only what it does it with is computed.** The name of a fact or of an action is never held by a variable and never put together while the program runs. [Design](design/_index.md) states this in full, with its limits.

1. **You see it first (`Value ∩ Step = ∅`).** A value (`let`, `fn`, `when`) computes and changes nothing. A step uses a host `action` whose name is written literally in the text. So `cotl effects` lists, before a run, each host operation by which a file may read, change or start something. Where it starts another program, the list says so, and cannot say what that program does.
2. **The host decides what there is (`L1 ⊂ L2 ⊂ L3`).** A file uses the facts and the actions that its host mounts, and nothing else. The host also says how much of the language a place admits:
   - **Level 1 (Pure Values):** expressions and pure `fn` definitions only; no side effects, and always an end within the units of the place.
   - **Level 2 (Bounded Steps & Durable Rules):** adds host actions, `retry`, `defer`, and `on` rules, without `while` and recursion, so every run ends by its syntactic form (Meyer & Ritchie loop programs), and in a loop over a stream at the latest at its limit of units, as long as each action returns. With `keeps`, a run that waits for a time is written to disk and goes on after a restart.
   - **Level 3 (Everyday Scripts via `cotl run`):** unlocks `while`, recursion and runs without a limit, as for the lines of a program that goes on, and multicore `parallel N`, and keeps the full check before a run, the list of `cotl effects`, and `--dry-run --assume`.
3. **One binary, one page.** The entire language fits on [one page](guide/language.md) so both engineers and coding agents write valid programs immediately, backed by `cotl run`, `cotl serve`, `cotl check --fix`, `cotl fmt`, `cotl effects`, `cotl try`, and `cotl lsp`.
