---
title: "Trade-offs"
linkTitle: "Trade-offs"
weight: 20
description: "What was weighed while cotl was designed, what was left out, and what each choice costs."
---

Each entry says what was chosen, what else was weighed, and what the choice costs you.

## The shape of the language

- **Actions are never values.** An action is named in the text of a step, and no name holds one. That is why `cotl effects` can list what a file may do. The cost: you cannot pass an action to a function, or choose one by a text that was read. An `if` with both actions written takes its place.
- **Functions are not values either.** `sort(xs, by=x => x.size)` takes a function where it is written, and no name holds it. With functions as values, `fn run(f) = f(f)` would never end, and no reader of the text could tell. Of 41 Python scripts that pass a lambda, 24 pass it as the key of a sort, a `min` or a `max`, which this form covers.
- **Loops without a bound only in scripts.** At levels 1 and 2 there is no `while` and no function that reaches itself, so every rule ends by its form. Of nine measured automations with such a loop, seven could be written without it. Scripts at level 3 have `while` and recursion.
- **A step ends with its line.** An earlier draft gave line ends no meaning. The first argument of a call then could not stand without its name, since the next step would be read as part of it.
- **Texts read values only after `f`.** JSON, templates and other languages have braces of their own, so a text without the `f` stays as it is written. One that holds a known name in braces without the `f` is a warning.
- **`defer` stands beside what it undoes.** A `finally` at the end of a block stands far from the step it belongs to, and reads names that the run may not have reached. `defer` runs when its block ends, and not when the action ends as in Go, so nothing piles up in a loop.
- **An action of a file takes no block of steps.** What comes before and after some steps is a pair of actions, with a `defer` beside the use ([Do something before and after some steps](../guide/scripts.md#do-something-before-and-after-some-steps)). Actions that take a block were tried on 222 scripts in daily use. The pair that came up most, at seven places, takes 30 lines as two actions and 39 with a block: at six of the seven a result of the steps in the midst is used after them, and a name does not outlast its block. The cost: each use has to write the `defer` itself, and may forget it. This is looked at again once such a pair comes up in three projects or more, its steps give nothing that is used later, and a `defer` that was forgotten has done harm.
- **`retry` stands on one call.** Around several steps, it would do the first ones again when the last one fails. Steps that belong together are an action, and the `retry` stands on its call.
- **`concurrent` and `parallel` are two words.** Uses with `concurrent` take turns and share the run. Uses with `parallel` run on several cores and share nothing, which the tool checks. One word for both would leave a reader to guess which was meant.
- **No format strings.** `%05.2f` is a second language inside a text. `text(n, digits=2, whole=2)` and `pad(t, 20)` say the same by name.

## Scripts

- **A command is a list of words.** No text is handed to a shell, so a value with a blank or a quote in it stays one argument. The cost: a pipe is the parameter `pipe`, and a glob is `file.glob`. A script that wants a shell starts it by name.
- **Programs end with the script.** What `proc.start` began is ended when the run ends, unless `stay=true` is written. In a shell it is the other way round, and a script that fails half way leaves its programs behind.
- **Output is shown unless you ask for it.** `proc.run` shows what a program writes and `proc.read` gives it. One action that always took the output was measured first: 14 of 40 programs lost the progress that is seen while they run.
- **No action changes the folder or a variable for later calls.** Each call says its own `folder` and `env`. What a call does stands at the call, for you and for `cotl effects`.
- **The host sends requests itself.** `http.get` starts no program. With `curl` a key among the arguments can be seen by every process of the machine, a place that takes `curl` takes any address and any file with it, and the body of an answer that is a failure is hard to have together with its status. The cost is a library for TLS: `rustls` with `ring`, which only `https` uses.

## Rules

- **The host starts the source.** `cotl serve` starts the program after `--` and reads its lines, in place of listening on a port. It needs no reader of HTTP that faces strangers, and it can end what it began. [`cotl-http-server`](../reference/http-server.md) takes requests of HTTP, and is such a program.
- **A failure ends one run.** Another run of the same rule, the other rules and the host go on.
- **Rules run on one core.** Their work is mostly waiting, and kept values are whole between steps for that reason.

## The tool

- **One layout, no options.** `cotl fmt` has no setting for the width of a level or for tabs. It keeps your line ends: where a line ends is read by the language, and the tool changes only what stands within a line.
- **The language server is a command of the tool.** It reads a file with the same reader that runs it, so an editor and `cotl check` never disagree.
- **Few packages from outside.** The crates that a program embeds have none: `cotl-core`, `cotl-std`, `cotl-rules`, `cotl-lsp`, `cotl-c` and `cotl-http`. `cotl run` and `cotl serve` have `libc`, and for `https` `rustls` with `ring`. The cost is code of its own for JSON, patterns, HTTP and the protocol of editors.
