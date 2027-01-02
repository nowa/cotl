---
title: cotl, a language for rules and steps
rfc: 17
status: accepted
created: 2026-11-28
affects:
  - architecture/cotl.md
  - handbook/engineering.md
---

## Summary

cotl, said "cottle", is a language for the logic that lies between data and a general language: the condition of a key, steps with a choice, another try and a clean-up, a rule that runs on events and on time, an everyday script that starts programs. Data cannot say these. A general language can, but it says nothing ahead of whether a script ends and what it may start or change, and a script that waits is lost when its process ends. cotl is made so that the text tells, to the person who reads a file and to the agent that wrote it. It has two kinds of line. A value is computed and changes nothing. A step uses an action, whose name is written and never computed. A place takes it at one of three levels: values alone; steps as well, where nothing loops without a bound and no action or function calls itself, so that every value and every run ends by its form; and, for a script that a person starts, loops without a written end and functions that call themselves as well, which end with their steps, at a limit where the place sets one, or when the person ends them. The program that runs a file, its host, says with packs which facts the file may read, which actions it may use and which events it may hear, place by place, and the language names nothing of any host. So before a file is used, a tool checks it, computes the examples written in it, lists what it may use, and works a run out without using an action. Time is the host's: a rule ties events to a value or to steps, and one that waits is data that the host keeps, and goes on after the host starts again. An agent writes it from one page. cotty is its first host: the client computes conditions at a key and does the actions of the person's files, and a runner beside it runs their rules. A second host, `cotl run`, is to run everyday scripts, by [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md). The language is open source, under MIT OR Apache-2.0.

## Motivation

Logic that data cannot hold gets written all the same. Where a program gives people data alone, a language grows inside the data: 34.3% of 5,719 automations of Home Assistant carry a template in their YAML, and 45.8% of 273 workflows of n8n have a node of code ([What automation in other fields needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)). Where a program gives people a whole language, what they write in it is mostly small, and whoever is to let it run gets no list of what it may do. cotty met this in [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/), which gives a person three ways to add logic: a condition on a binding, steps in the settings file, and a script, with a runner for scripts whose language is its open question 1. Measurements of our own say what a language for this has to hold, in cotty and outside it.

- **What people write in a whole language is mostly small.** In 3,440 public configurations of WezTerm and 1,424 of Rex, the code differs by the place where it runs. Of the 2,864 functions of WezTerm at a key, an answer, a drawing, a start or an event, 2.8% have a loop without a bound and 10.2% keep a value between calls; of the 2,485 functions of Rex at a key or in an action, 8.2% and 8.6% ([What the code in terminal configurations needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-config-code-needs-of-a-language/)).
- **A form for rules removes most code.** Where a program has a form of its own for what sets a rule off, its condition and its steps, about four units in five do their steps in order: 79.1% of 5,719 automations of Home Assistant, with 1.0% that have a loop without a written bound, and of those 60, 56 wait each time round. Where a program only starts another program, people write shell and Python: of 243 hook programs of Claude Code, 14.0% have such a loop, and of those 34 programs, 20 go through a text word by word and 10 go up the folders of a path ([What automation in other fields needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)).
- **Time and kept values are asked for more often than loops.** In the same automations, 15.8% have a state that must hold for a time, 13.0% say what happens when the automation is set off while it runs, and 35.8% use a value that the program keeps for them.
- **People settle most of an agent's questions ahead.** Of 5,170 rules of permission in public settings of Claude Code, 62.4% allow, 30.5% refuse and 7.1% ask (the same record).
- **Failure is asked about where steps reach outside the program.** 18.9% of the conditions of GitHub Actions are `always()`, for a step that runs however the steps before it ended, and 4.2% are `failure()`. Of 273 workflows of n8n, 8.1% have a node that goes on after a failure and 3.7% a node that tries again, and every node that tries again reaches a service over the network (the same record).
- **An agent writes a language it has never seen from one page.** Fifty units of other people's automation were written again in a sketch of this language by agents that had its page and a list of a host's names. 42 programs were of the sketch at the first try and 48 after one round of a checker's lines, and none used a word of another language. What was wrong was wrong in the page, and this RFC changes those points ([Real automation written again in a sketch of a language](https://nowa.im/cotty/evidence/2026-11-real-automation-in-a-sketch-of-a-language/)).
- **Everyday scripts can be written in it, and what they lack is the host's.** Forty scripts were written again in the grammar of this RFC by agents that had one page of the language and one page of a stand-in host: thirty public shell scripts, Python scripts and justfiles, and ten of this repository. A checker of the grammar read 34 programs at the first try and all forty after one round of its lines. By the agents' notes 17 programs do all that their unit does and 23 a part. In fourteen units what is left out is the output of a started program seen while it runs, which is a host's to give; one unit has a loop without a bound. Four things that the checker refused or warned of, by the grammar as it stood, are changed here: `else pass` after `wait until`, a name that begins with `_`, the first argument of a file's action without its name, and the warning for a backslash in single quotes ([Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/)).
- **A script that stands where a Python script stands asks for more.** Of 119 public Python scripts that parse arguments and start programs, 62 use a function as a value, 24 of them as the key of a sort. 37 have a `while`: in 15 every such loop only waits or tries again, in 10 more it waits or reads what comes, and 12 have a loop that does neither. 14 do things at the same time, 8 have a function that calls itself, and 30 change `sys.path` to reach other files of their project, 21 of them with a folder above their own (the same record).

**Why the language is not cotty's alone.** These measurements come from other programs, and one form fits them: a home, a pipeline, a desktop and the guards of an agent each have facts, actions and events of their own, and the same few ways of putting them together. A language that names nothing of its host is checked, tried and listed for its effects by one tool, and an agent that has learnt it for one host writes it for another. It also makes plain what a file of cotty's can reach: what cotty mounts at that place, and nothing else.

**If nothing is done,** a condition stays without a test for a part of a text, every decision beyond a condition is a script in a general language, and cotty ships an interpreter of that language. A script in a general language can run without end, comes with no list of what it may start, and is lost when its process ends while it waits.

In cotty this serves the scenarios that RFC 0016 serves: a person who makes cotty their own, and an agent that sets it up for them. Outside cotty the two are the same: a person who keeps rules and scripts for their own tools, and an agent that writes them, whose work is read before it is used.

## Goals and non-goals

Goals:

1. One language for the places where a person writes logic: the condition of a binding, the steps of an action, and a rule on events. A condition of RFC 0016 is a value of it.
2. Three levels. A place that takes values only can compute a file with no chance of an effect. A place that takes steps as well runs actions and rules, and each run of it ends by its form. A place for scripts takes loops without a written end as well.
3. The language names nothing of its host. A host says in data what a file may read, use and hear at each place, and may give less at one place than at another.
4. At levels 1 and 2, every value and every run of steps ends by its form. What a file may use, and with which written arguments, is listed from its text alone at every level, and how often at most where the text says it.
5. Time and kept values belong to the host. A rule that waits holds no process, and goes on after the host starts again.
6. An agent writes it from one page. A checker reads the files and gives each finding with its place, and a fix where the fix is mechanical.
7. A value reaches a program as an argument, never as a piece of the text of a shell.
8. What the measured functions on keys do, and what `if-shell` and `run-shell` do in tmux, can be written in it.
9. It is small enough to implement in Rust without `unsafe` and to test in [the fuzzer](https://nowa.im/cotty/architecture/fuzzing/).
10. It serves everyday scripts as well: a host of its own mounts packs for programs, files and the network, and none of that is added to what cotty mounts.

Non-goals:

- **A general language at every place.** A loop without a written end and a function that calls itself are of level 3 alone, which no place of cotty takes. At no level is a function a value that is named, kept or handed on, and there are no exceptions. A file may say which fields a record has, so that what comes from outside is held to it once ([The language: records that a file declares](#the-language-records-that-a-file-declares)). That is all: there are no types with parameters, no inheritance and no methods.
- **Another place to bind keys.** Keys are bound in the settings file. A file of cotl adds actions for them to name.
- **The other hosts.** This RFC specifies what a host does, and cotty as one. The host for everyday scripts, `cotl run`, is that of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md), with its packs. A gateway of a home and a host for the tools of an agent are not planned.
- **A library for the network.** A host that reaches the network gives actions for it.
- **A sandbox.** What a file can reach is what its host mounts. What a program that a file starts can reach is the system's to limit.
- **Drawing,** as in RFC 0016.

## Prior art

- **VS Code** has a `when` clause over the names of its context. Of the 10,413 such clauses in a sample of public `keybindings.json` files, 75.5% are one name or names joined with and, and 1.6% use a regular expression; they name 673 different facts ([the record](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)).
- **Home Assistant** writes an automation as triggers, conditions and actions in YAML. A trigger has `for`, the time its state must hold, and an automation has `mode`, which says what happens when it is set off while it runs: `single`, `restart`, `queued` or `parallel`. A choice inside the actions is written as nested YAML.
- **Ladder logic,** the language of industrial controllers, is rules and nothing else: each rung is one rule, its conditions on the left and what it sets on the right. A timer in a rung gives its output only after its input has held for a set time without a break, and a latch keeps a value until another rung clears it (IEC 61131-3; [Ladder logic](https://en.wikipedia.org/wiki/Ladder_logic)).
- **Loop programs.** A language whose only loop runs a number of times that is fixed when the loop begins computes exactly the primitive recursive functions, and every program of it ends (Meyer and Ritchie, [The complexity of loop programs](https://dl.acm.org/doi/10.1145/800196.806014), 1967).
- **Starlark,** the language of Bazel's build files, is Python without `while`, without recursion and without exceptions, so that a file always ends. Codex uses it for the rules of what a command may do, where a rule carries examples that are checked when the file is read (Codex's source, `codex-rs/execpolicy`).
- **Codex takes a command apart before its rules see it,** in two ways: a strict one that gives the calls only when the text is plain calls joined by `&&`, `||`, `;` and `|`, and a loose one that gives every call whose words are written, which its source says must not be used to prove that a command is safe (`codex-rs/shell-command/src/bash.rs`).
- **Claude Code** lets a person write rules that allow, refuse or ask about a tool before the agent uses it, and takes the answer of a hook as the person's. The rules match a tool by its name and a command by its beginning or by a pattern with stars ([the record](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)).
- **tmux** has `if-shell -F`, a condition on its formats that starts no program, and formats with comparisons and matches of patterns (tmux 3.8, its manual).
- **Hyprland** had a settings language of its own without conditions, events or functions, and people wrote shell scripts around its command line. Of 300 such public scripts, 42.7% have a choice and 7.3% listen to its events and stay ([the record](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/)). Its version 0.55 made Lua its main format.
- **Swift and Zig have `defer`:** steps that are written beside the step that takes something, and done when the block they stand in is left, the last first. Go has the word too, for the end of a function (The Swift Programming Language, the Zig language reference, the Go specification).
- **Programs for workflows write a retry on one unit,** and not around several. A node of n8n has `retryOnFail`, with `maxTries` and `waitBetweenTries`; a task of Ansible has `retries` and `delay`; a state of AWS Step Functions has `Retry`, with `MaxAttempts`, `IntervalSeconds` and the errors that it is for (their documentation).

## Proposal

### Two kinds of line

- **A value** is computed, reads facts, and changes nothing. A function is called with brackets: `path.name(cwd)`.
- **A step** uses an action. It is written as the command line writes it, the name and then the arguments by name: `pane.focus to="left"`, as in `cotty do pane.focus to=left`.

A value never uses an action, and a step never stands inside a value. So a reader sees at each place whether a line can change something, and a host can take values alone where nothing may change: cotty does at a key.

### A condition is a value

The `when` of a binding takes a value. A condition that RFC 0016 allows keeps its meaning, and a value adds what that grammar leaves out: comparisons of size, tests of a part of a text, patterns, and the functions.

```toml
[[bind]]
key = "ctrl+t"
when = 'cwd starts "/srv/" and "vim" not in job and path.ext(var.file) in ["rs", "toml"]'
do = "popup.open"
with = { command = ["cargo", "test"] }
```

The client works it out, from the facts it holds, within a limit of work.

### An action is steps

A file of cotl in the folder `actions` adds actions to the registry. The settings file binds them by name, as any action. An action whose name begins with `_` stays the file's own.

```text
# Asks for a name and gives it to the tab.
action name_tab() {
  ask.text title="Name of the tab" initial=path.name(cwd) as name else { stop }
  tab.rename name=name
}
```

A step that fails ends the steps, unless `else` follows it. Here a person who leaves the question without an answer ends the action quietly. An action gives a value back with `return`.

### A function computes

A `fn` gives a value and changes nothing, so it can stand in a condition and in any other value. It is one value after `=`, or a block of what only computes:

```text
# The number of times that each word stands in a text.
fn counts(text) {
  let seen = {}
  for w in split(lower(text)) {
    set seen[w] = (seen[w] ?? 0) + 1
  }
  return seen
}
example counts("a b a") gives {a: 2, b: 1}
```

Such a block has `let`, `set` of its own names, `if`, `for`, `break`, `continue`, `return` and `fail`. It uses no action and waits for nothing. So a computation with a loop, or with several ways out, is a function and no action, and a place that takes values alone can have it.

A function may be given a value that it computes for each element, written where it is used:

```text
fn longest(text, n: int = 3) = slice(sort(split(text), by=w => len(w), down=true), 0, n)
```

`w => len(w)` stands as an argument of a function of the language that takes one, and nowhere else. It has no name, it is handed to no function of a file, and no parameter is ever called. So nothing is reached by a way that the text does not show.

A file takes the functions and the actions of another with `use "lib/ver.cotl" as ver`, and then writes `ver.parse(tag)`.

### A rule

A rule says what sets it off, when it applies, and what follows.

```text
# Tell me when an agent has waited for me for two minutes and I am looking elsewhere.
on agent held 2m every 15m when agent.state == "blocked" and session != event.session {
  notice.show text=f"{agent.app} in {path.name(cwd)} is waiting"
}
```

- `on` names events of the host. What the event carries is read under the name `event`.
- `when` is a value.
- `held 2m` lets the rule wait until its condition has held for two minutes without a break. `every 15m` does the steps again each quarter of an hour for as long as it still holds. `mode` says what happens when the rule is set off while its steps run.
- The host keeps the time. A rule that waits is a line in the host's state, with the place it has reached and the names it has given. It goes on when the host starts again.
- Where an event takes an answer, a rule gives one: with `=> VALUE` in place of its steps, or with `return` among them.

At levels 1 and 2 there is no `while`. What a loop without a bound is written for elsewhere is here a modifier of a rule, a `wait until` with a limit, a `for` over a list that is there, or a function.

### Failure is part of the flow

- In a value, `a ?? b` gives `b` when `a` is `none`, or when the data has not got what `a` asks for: a field that is not there, a text that is no number. Any other failure of `a` is a failure all the same.
- In steps, `else { }` after a step handles its failure, with what failed under the name `failed`. `fail failed` passes it on as it came.
- `retry 2 wait 5s` after a call uses the action again when it fails, before `else` has its turn.
- `defer { }` puts steps off until the block they stand in is left, however it is left. It is written beside the step that it undoes.

```text
# The pane fills its tab while its command runs, and goes back however this ends.
action zoom_while_busy() {
  pane.zoom set=true
  defer { pane.zoom set=false }
  wait until state == "prompt" up to 30m
}
```

The pane goes back when the shell is at its prompt, when the half hour is over and the wait fails, and when the client ends the run. There are no exceptions to raise or to catch.

### Packs and places

The language has words, operators and functions that compute. Everything else is the host's, and the host says it in data.

- **A pack** is a list of facts, actions and events, each with its name, its types and a line of description. cotty's pack is what `cotty describe` prints.
- **A place** is where a host takes cotl: the condition of a binding, a file of rules. For each place the host says the level, the packs, and if it likes the names of them that are there. A name that is not mounted at a place is an error when the file is read.
- **Three standard packs** come with the language, for a host to mount or to leave out: `clock`, the time and events of the clock; `env`, the variables of the environment; `file`, reading files and folders.

So the same file is as strong as its place makes it. A rule of a few lines can start a program where the host mounts an action that does, and a file with loops and functions can reach nothing where the host mounts nothing.

### A third level, for scripts

A script that a person starts at a terminal is another case than a rule in a client. The person can end it, nothing is drawn while it runs, and what it is written for often has no end that its text could state: a list of work that grows as it is done, or lines that come until a program ends.

- **Level 3** adds `while VALUE { }`, and a function or an action that reaches itself.
- **Levels 1 and 2 stay as they are,** and cotty's places are of those. A condition, an action and a rule of cotty still end by their form.
- **What ends a run of level 3** is its steps, a limit where its place sets one, or the person.

```text
# A script, at a place of level 3: every file that a file names, and those that they name.
fn reach(start) {
  let seen = []
  let todo = [start]
  while todo != [] {
    let f = todo[0]
    set todo = slice(todo, 1)
    if f not in seen {
      set seen += [f]
      set todo += [n for n in lines(file.read(f) ?? "") where n ends ".cotl"]
    }
  }
  return seen
}
```

What a file may use is read from its text at level 3 as at the others, since the names are written there too. What is lost inside such a loop is the count of how often.

### cotty as a host

- **At a key,** the client takes a value: level 1, cotty's facts of what is in front, the time now, and the functions. Nothing there waits or reads a disk.
- **For the files of the folder `actions`,** the client takes levels 1 and 2, with cotty's facts and actions, the time now, and nothing else. It does their steps itself: a binding of RFC 0016 names one call, and several calls at a key are an action of such a file.
- **For the files of the folder `rules`,** the runner takes levels 1 and 2: cotty's facts, actions and events, the three standard packs, and kept values. It is the runner of RFC 0016, a program beside the client that speaks the interface for scripts, and it runs cotl where that RFC had Lua: open question 1. So what lives long, waits, reads the disk and keeps state stands outside the program that draws.
- **Nothing is narrowed for the person's own files.** A file of the person's can start any program through `command.run`, so a limit on what it may read would stop no one. `cotty config effects` shows what a file starts, types and reads.
- **A rule may answer an agent's request,** on the machine where the request waits. That is decided, by open questions 3 and 6, and is built after v0.1.

### Other hosts

The measurements come from five fields. This is what a host of each would mount, and what of this RFC carries it. The counts are of the sketch, whose form this RFC changes; the units are to be written again, by [Verification](#verification). The everyday scripts alone were written in this grammar.

| Field | The host mounts | What carries it | Measured |
|---|---|---|---|
| Tools and desktops: an editor, a window manager, a terminal | Its state as facts, its commands as actions, its events | Conditions at level 1; actions and rules at level 2 | 10 scripts of Hyprland written in the sketch, 5 of them whole |
| The tools of an agent, used in one program | Each tool as an action, with its input schema as the action's parameters | An action with `for`, `take`, `break` and `return`; `retry` on a call; every written argument checked before the first call; effects with the most times of each call | Not sampled. The nearest, 9 Code nodes of n8n, are functions and nothing else |
| The guards of an agent | The use of a tool as an event that takes an answer, and no pack that reads or starts anything | Rules at level 1, with `=> VALUE`; `shell.calls` | 9 hook programs, 5 of them whole; 3 lacked an answer after steps, which is here |
| Tasks and pipelines | An action that starts a program with arguments and a limit of time; `file`, `env` | Actions; `else` and `retry` after a step; `defer` for what must be done on every way out; a value is one argument | 10 shell texts of workflows, 8 of them whole; in this grammar, 40 everyday scripts, 17 of them whole |
| Rules of a home, or of many tenants | Devices as facts and actions, `clock`, a store for kept values | `held`, `every`, `mode`, `keep`; limits of work | 10 automations of Home Assistant, 8 of them whole |

### What can be said before anything runs

The name of an action in a step is written, never computed. So a checker lists, for each rule and each action of a file, what it may use, with the arguments that are written and, where the text says it, the most times each use can happen, and works a rule out against an event without using anything.

## Specification

This specifies cotl in three parts. The first is the language: its text, its values, its steps, its rules, its examples, its limits, and the functions that are always there. The second is what a host gives: packs, places, the standard packs, and the tool that checks a file against them. The third is cotty as a host: its files, its places, its pack and its commands. cotty implements all three. It is for people who write a configuration, authors of agents, authors of programs that take cotl, and tests. The requirements use must, should and may.

### Stability and version

Version 0. `cotl describe` and `cotty describe` report the version as `language`. Until a host ships it, nothing here carries a promise of compatibility. Within a version:

- a word of the language keeps its meaning, and the words that are never names stay those of [The language: its text](#the-language-its-text);
- a new word is one that is read by its place, so no name of a person's file stops being a name;
- a function keeps its name and its meaning, the order of its arguments, and the name of each argument that may be given by its name. An argument that is given by its place alone has a name for the tables and the findings, and that name is no promise. A function may gain arguments that may be left out, behind those that it has;
- a new function may have any name, with a dot or without one. It changes no file and no place that has its name, since the names of a file come first, those of its place next, and those of the language last ([The language: values](#the-language-values));
- a file that is read without an error stays one that is read without an error. What a reader comes to find beside what this page has it refuse is a warning, and becomes an error with the next version alone. A reader that passed what this page has it refuse is mended, and that is no change of the language;
- a use of a function or of an operator that gives a value keeps giving it. A use that is refused for the kind of a value may come to give a value: this holds where the file is refused when it is read, with `bad_arguments` or `bad_kind` for a kind that is known ahead, and where the use fails while the file runs, with `wrong_kind`. So `sort` may come to order a kind of value that it does not order today, and a file that counted on the failure, as with `??` behind it, is given the value from then on. It holds for the kind of a value alone, and a failure with another code keeps its meaning;
- a field of a pack or of a place keeps its meaning, and new fields are optional. A pack and a place may gain names: a file that has one of them already keeps its own. Neither gains an answer or a fact with arguments under the name of a function that the language has by then, nor a family with arguments that holds one: the place comes before the language, so a file that uses the function would be given the pack's from then on;
- a limit is not lowered, what counts as a unit does not change, and a code keeps its meaning.

### Quick start

```text
# ~/.config/cotty/rules/agents.cotl
on agent held 2m when agent.state == "blocked" and session != event.session {
  notice.show text=f"{agent.app} in {path.name(cwd)} is waiting"
}
example {event: {state: "blocked", session: "laptop/s4"}, agent: {state: "blocked", app: "claude"},
  cwd: "/home/u/site", session: "laptop/s1"} gives ["notice.show"]
```

```text
$ cotty config check
ok: 2 files, 1 binding, 1 rule, 1 example
$ cotty rules try agents.cotl:2 --event '{"event":"agent","session":"laptop/s4","state":"blocked"}' --json
{"kind": "rule", "rule": "on agent", "set_off": true}
{"kind": "value", "when": "agent.state == \"blocked\" and session != event.session", "holds": true, "read": {"agent.state": "blocked", "session": "laptop/s1"}, "units": 16}
{"kind": "call", "do": "notice.show", "with": {"text": "claude in site is waiting"}, "file": "/home/u/.config/cotty/rules/agents.cotl", "line": 3}
{"kind": "summary", "rule": "on agent", "calls": 1, "units": 22, "held": "2m"}
```

Nothing was shown: `try` uses no action.

### Terms and invariants

| Term | Meaning |
|---|---|
| Value | Something computed from literals, names and functions. Computing it changes nothing. |
| Step | One use of an action, or a word that orders such uses: `if`, `for`, `wait`. |
| Level | How much of the language a place takes: level 1 is values, level 2 is values and steps, and level 3 is those with the loops and the functions that do not end by their form. |
| Function | A named computation with arguments that gives a value. The language has a fixed set, and a file adds its own with `fn`. |
| Rule | Events, a condition, and a value or steps, with the modifiers that say how its time is kept. |
| Run | One doing of the steps of a rule or of an action. It ends as done, as failed, or as stopped when the host ends it. |
| Kept value | A value of a file, made with `keep`, that the host keeps between runs. |
| Holds | What a value does as a condition, unless it is `none`, `false`, 0, an empty text, an empty list or an empty record. |
| Fails | What a value or a step does when it cannot be computed or done. A failure has a code and a message. |
| Example | A value with what it must give, checked when the file is read. |
| Host | A program that takes cotl: it reads files, computes values and runs steps. |
| Fact, action, event | What a host lets a file read, use and hear. In cotty they are those of RFC 0016. |
| Pack | A list of facts, actions and events that a host declares in data. |
| Place | Where a host takes cotl, with the level and the packs it mounts there. |
| Answer | A value that a rule gives to an event that takes one. |

Invariants:

1. Computing a value uses no action, starts nothing, and changes nothing.
2. At levels 1 and 2, every value and every run ends by its form, and at the latest at a limit of [The language: limits](#the-language-limits). A `for` over a stream ends with the stream, and at the latest at the limit of units: at levels 1 and 2 a `wait` does not begin the units anew while the run goes through a stream. At level 3 a run ends with its steps, at a limit where its place sets one, or when its host or the person ends it.
3. At levels 1 and 2, a function or an action of a file never reaches itself, by any chain.
4. The name of an action in a step, and the name of a function in a value, is written in the text and never computed. A function that is given to a function is written where it is given, and has no name.
5. A value becomes one argument. It is never read again as text of the language, and never split.
6. No word, function or rule of the language names something of one host.
7. A file reads, uses and hears only what its place mounts. What is not mounted is an error when the file is read, and never a failure at use.
8. A file with an error, or with an example that does not hold, is not loaded, and changes nothing that the other files give.
9. A rule that waits is data in the host's state, and no process or thread of its own.
10. A run does the deferred steps that it has reached at most once, and does them whenever it leaves their block while its host runs.
11. In cotty, no run delays a key or a frame.

### Format and semantics

#### The language: its text

```text
file      = [ place ] { item }
place     = "place" ( word | text ) { "pack" text } [ "lines" name ]
item      = use | let | function | kept | action | rule | example | record
use       = "use" text "as" word [ "only" "[" [ text { "," text } [ "," ] ] "]" ]
let       = "let" word "=" value
function  = "fn" word "(" [ param { "," param } [ "," ] ] ")" ( "=" body | block )
kept      = "keep" word "=" value
action    = "action" word "(" [ param { "," param } [ "," ] ] ")" block
param     = word [ ":" type ] [ "=" value ]
type      = "text" | "int" | "num" | "duration" | "time" | "bool" | "bytes" | "list" | "words" | "record" | "any"
          | text { "|" text } | "[" type "]" | [ word "." ] word
record    = "record" word "{" member { "," member } [ "," ] "}"
          | "record" word "=" name "|" name { "|" name }
          | "record" word "=" "[" type "]"
member    = ( word | text ) ":" type [ "=" written ]
written   = text | [ "-" ] ( number | duration ) | bytes | "true" | "false" | "none"
          | "[" [ written { "," written } [ "," ] ] "]"
          | "{" [ ( word | text ) ":" written { "," ( word | text ) ":" written } [ "," ] ] "}"
rule      = "on" trigger { "," trigger } { modifier } [ "when" value ] ( block | "=>" value )
trigger   = name [ text | number | duration | bytes ]
modifier  = "held" duration | "every" duration
          | "mode" ( "single" | "restart" | "queue" [ number ] | "parallel" [ number ] )
example   = "example" ( value [ "given" assumed ] | assumed ) expected
assumed   = value | "{" [ entry { "," entry } [ "," ] ] "}"
entry     = ( word | text | name "(" fixed { "," fixed } [ "," ] ")" ) ":" outcome
outcome   = value | "fails" value | "{" [ inner { "," inner } [ "," ] ] "}"
inner     = ( word | text ) ":" outcome
fixed     = [ word "=" ] written
expected  = ( "gives" | "fails" ) value [ "keeps" value ] | "keeps" value

block     = "{" { step end } "}"
step      = call
          | "let" word "=" value
          | "set" word { "[" value "]" | "." word } ( "=" | "+=" ) value
          | "if" value block { "else" "if" value block } [ "else" block ]
          | "for" word "in" value [ "where" value ] [ "take" value ] block
          | "match" value "{" { arms ( block | "pass" ) end } "}"
          | "while" value block
          | "wait" value
          | "wait" "until" value "up" "to" value [ "else" ( block | "pass" ) ]
          | "defer" block
          | "return" value | "stop" | "break" | "continue" | "fail" value
call      = name [ value ] { word "=" value } [ "retry" value [ "wait" value ] ] [ each ]
            [ "as" word ] [ "else" ( block | "pass" ) ]
each      = "each" word "in" value [ "where" value ] [ "take" value ]
            [ ( "concurrent" | "parallel" ) value ]
end       = line-end | ";"

body      = { "let" word "=" value end } value
value     = "if" value "then" value "else" value | "match" value "{" { arms "=>" value end } "}" | or
arms      = "else" | name { "|" name } | written { "|" written }
or        = and { "or" and }
and       = not { "and" not }
not       = "not" not | test
test      = default [ compare default ]
compare   = "==" | "!=" | "<" | "<=" | ">" | ">=" | "in" | "not" "in" | "starts" | "ends" | "matches"
default   = sum { "??" sum }
sum       = product { ( "+" | "-" ) product }
product   = unary { ( "*" | "/" | "%" ) unary }
unary     = [ "-" ] piece
piece     = atom { "." word | "[" value "]" }
atom      = name
          | name "(" [ argument { "," argument } [ "," ] ] ")"
          | text | ftext | pattern | bytes | number | duration | "true" | "false" | "none"
          | "[" [ value { "," value } [ "," ] ] "]"
          | "[" value "for" word "in" value [ "where" value ] [ "take" value ] "]"
          | "{" [ field { "," field } [ "," ] ] "}"
          | "{" "(" value ")" ":" value "for" word "in" value [ "where" value ] [ "take" value ] "}"
          | ( "any" | "all" | "count" | "first" ) word "in" default [ "where" value ]
          | "(" body ")"
argument  = [ word "=" ] ( value | word "=>" value )
field     = ( word | text | "(" value ")" ) ":" value
name      = word { "." word }
word      = ( letter | "_" ) { letter | digit | "_" }
letter    = "a" … "z" | "A" … "Z"
digit     = "0" … "9"
digits    = digit { [ "_" ] digit }
number    = digits [ "." digits ]
          | "0x" sixteen { [ "_" ] sixteen } | "0o" eight { [ "_" ] eight } | "0b" two { [ "_" ] two }
sixteen   = digit | "a" … "f" | "A" … "F"
eight     = "0" … "7"
two       = "0" | "1"
duration  = digits [ "." digits ] ( "ms" | "s" | "m" | "h" | "d" )
text      = '"' characters '"' | "'" characters "'"
          | '"""' line-end characters '"""' | "'''" line-end characters "'''"
ftext     = "f" text
pattern   = "re" text
bytes     = "x" '"' { sixteen sixteen } '"'
```

- **Lines.** A step, an item and a `let` at the head of a value end at the end of the first line on which they are complete, or at `;`. So a value goes on to the next line where it is not yet complete, after an operator, a comma or a word that needs something after it; inside round, square or curly brackets, where the end of a line means nothing; and where the next line begins with an operator that needs a value before it: `+`, `*`, `/`, `%`, `??`, `and`, `or`, or a comparison other than `not in`. No step, item or value begins with one of those. A line that begins with `-` or with `not` is a new one, since a value may begin with either. A name is written on one line: the word after a dot stands on the line of its dot, and the dot on the line of what it follows, with or without white space between them. So a line that ends with a dot ends a name half written, which is an error at the dot, and the line below it is read as a line of its own; inside brackets the end of a line means nothing between the parts of a name either. An `else` on the next line still belongs to the step before it, and a call goes on over the lines that begin with one of its parts: an argument, which is a name and `=` on one line, with or without a space between them, `retry`, `each` or `as`. A line that begins with `for` is a step of its own, which is why the list of a call has a word of its own. The last `end` of a block may be left out. A comment begins with `#` and ends with its line. A line ends with a line feed, before which a carriage return may stand. Outside a text in quotes, a carriage return that no line feed follows is an error, whose fix is a line feed: an editor shows the end of a line there, and the language has none.
- **A comma after the last one.** Elements of a list, the names of an `only`, fields of a record, arguments and parameters may have a comma after the last of them where the closing bracket stands on a later line. On the same line it is `syntax`, with the `fix` that takes it away.
- **A text in double quotes** reads `\"`, `\\`, `\n`, `\r`, `\t` and `\u{HEX}`, and nothing else.
- **A text in single quotes** is taken as it is. It reads no backslash, and cannot hold a single quote. One that is nothing but `\n`, `\r` and `\t`, as `'\n'` is, is a warning, `raw_escape`, with a hint that names the double quotes. A longer text is not warned of: a text of another language keeps its backslashes, and so does a path of Windows.
- **A text with values** is `f` with a text in quotes directly after it. It reads `{VALUE}` as the value written as text, and `{{` and `}}` are the braces themselves. `f"…"` reads the escapes of a text in double quotes. `f'…'` takes each backslash as it is, and holds no single quote outside the braces: it is for what is full of double quotes, as SVG, XML and JSON are. Between the braces a value is read as anywhere, a text in quotes of either kind included. A list, a record or `none` inside braces fails; `json.text` writes them. A `\n`, `\r` or `\t` in `f'…'` that no letter, digit or `_` follows is the warning `raw_escape`, outside the braces: a value inside them is not looked at, and `f'a: {join(xs, "\n")}'` has no warning. The hint names both ways out: `f"…"` for a line end or a tab, and `f"…\\n…"` or a text block `f'''` for the backslash and the letter.
- **A pattern** is `re` with a text directly after it. That text is taken as it is, in either kind of quotes, and a backslash in it keeps the character after it: `\"` does not end `re"…"`, nor `\'` a pattern in single quotes, and the pattern reads each as the quote. Nothing is lost by it, since no pattern ends with a single backslash.
- **A text block (`"""`, `'''`, `f"""` and `f'''`)** is for a text of several lines, without the indentation of the code around it. Three quotes side by side always begin one. Backslashes, escapes and braces are read as in the text of one line in the same quotes, and there is no `raw_escape`.
  - **Where it begins and ends.** After the first three quotes only spaces and tabs may stand on their line, and the text begins on the next one. Before the last three quotes only spaces and tabs may stand on their line, and the rest of the value may follow them. The same three quotes anywhere else in the text, as in `hello"""`, are `syntax`, with the `fix` that puts them on the next line, behind the white space that all lines of the text begin with. The `hint` says that three double quotes of the text itself are written `\"""`.
  - **The margin** is the white space before the last quotes. Each line of the text begins with it, space for space and tab for tab: no tab is counted as spaces. It is no part of the value. A line without it is `syntax`, at that line. A line of nothing but white space needs none, and is an empty line of the value.
  - **The value** is the lines without their margin, joined by `\n`, whether the lines of the file end with `\n` or with `\r\n`. Nothing follows the last one. An empty line before the last quotes gives a value that ends with a line end. A block without a line is `""`.
  - **An unescaped `\` at the end of a line,** in double quotes, says that the value has no line end there: the next line follows without its margin. Nothing may stand behind it, and a space or a tab there is `syntax`, with the `fix` that takes them away. `\\` at the end of a line is a backslash, and the line ends as any other. The last line of the text cannot end with such a `\`, and the `fix` takes it away.
  - **A value in braces** is written on one line. A longer one is given a name by `let` first.
  - **A value of several lines stands where its braces stand.** This is for a `{VALUE}` before which nothing but spaces and tabs is written on its line of the value: the line as it is without its margin, and behind the line before it where that one ends with `\`. What is put in is then cut at each `\n`. The first part stands as it is, and each later one that is not empty gets that same white space before it. So neither an empty line within it nor a line end at its end leaves white space at the end of a line. The white space that is added counts as all text that is made does, in units and toward the length of a text.
  - **Written wrong.** `"""x"""` on one line has the `fix` `"x"`, where `x` holds no `"` and no `\`. A text that begins right behind the first quotes has a `hint` that it begins on the next line.
- **A text over several lines.** A text in double or in single quotes, and a text with values, may go on over lines, and then holds the ends of those lines and the white space at their beginning as they are written. A text block holds neither. A pattern ends on the line on which it begins. A text or a pattern that is not closed is `syntax`, at its first quote.
- **Bytes (`x"…"`)** are written in hexadecimal digits, two for each byte, in either case: `x"89 50 4e 47"`. White space may stand around the bytes, and not between the two digits of one: spaces, tabs and line ends, `\n` or `\r\n`. `x""` is no bytes, and so is one with nothing but white space between the quotes. Any other character between the quotes is `syntax`, and so is a byte of one digit. `cotl fmt` leaves what stands between the quotes as it is.
- **A word that touches a quote.** Only `f` and `re`, before either kind of quotes, and `x`, before a double quote, stand directly before a quote. Any other word there is `syntax`. For a word of the grammar, as in `then"a"`, the finding carries the `fix` that puts a space between the two, since nothing else can be meant. Any other word may be the action of a step whose space is missing, or the beginning of a kind of text that another language has. So `b"hello"` and `r"\d+"` carry no `fix`, and the `hint` names what may have been meant: the space, and `utf8.encode("…")` or `x"…"` for `b"…"`, and single quotes or `re` for `r"…"`. `x'…'` carries no `fix` either, and its `hint` names the double quotes. Neither `re` nor `x` stands before three quotes. With this, a word that a later version reads before a quote, as it reads `f`, changes no file.
- **A name** is written with the letters `a` to `z`, small or capital, digits and `_`, and with no other letter: two names that look the same could otherwise be two, and this can be opened later with no file changed. A text and a comment hold any character.
- **A number** without a point is an `int`, of 64 bits with a sign; one with a point is a `num`, of 64 bits. It is written in tens, and a whole one also in sixteens, as `0xff`, in eights, as `0o755`, or in twos, as `0b1010`. A `_` may stand between two digits: `1_000_000`, `0xffff_ffff`. In each base the digits say the size of the number, and its sign stands before it: `0xffff_ffff_ffff_ffff` is past the range of an `int`, and is no other way to write `-1`. A whole number in tens with a 0 before it, as `0755`, is 755, and has the warning `leading_zero`, since a shell and C read it in eights. A duration is a number in tens with its unit directly after it.
- **Words that are never names:** `and`, `or`, `not`, `in`, `if`, `then`, `else`, `for`, `where`, `let`, `as`, `when`, `gives`, `starts`, `ends`, `matches`, `true`, `false`, `none` and `retry`. After a dot, any word is a name: `event.as`.
- **Words that are read by their place.** Every other word of the grammar is a word of the language only where the grammar puts it, and a name elsewhere: an argument may be named `to`, `set` or `on`, and a fact `mode`. Four places need a rule. At the start of a step, `set`, `wait`, `while`, `return`, `stop`, `break`, `continue`, `fail` and `defer` are the language's, so an action with one of those names cannot be used in a step. A file may still give an action such a name: a key or a command line uses it, and a step of the same file that begins with the word is the language's, with the warning `step_word`. After the arguments of a call, `each` with a name and `in` after it is the language's, and a line that begins so goes on the call above it: nothing else begins so, since `in` is never a name. At the start of a value, `any`, `all`, `count` and `first` begin a search of a list when a word and `in` follow them. `match` is the language's where a name or a written value stands directly behind it, and a `{` behind that value. Where that value is `given`, `fails` or `keeps` and the brackets hold a record, those are the words of an `example`, and `match` is a name: `example match keeps {n: 1}` is an example of an action called `match`. Where `(`, `[`, `{`, `.` or an operator stands directly behind it, or a word that may go on after a value there, as `take`, it is a name. So a function, an action or a name of a file that is called `match` stays what it is. `fails` is a word of the language only after the first value of an `example` or after its `given` record, and a name everywhere else. `keeps` is one only where it may stand in an `example`.
- **What is not of the language.** A reader must refuse a text that this grammar does not give, with `syntax`. Where the text holds a word or a mark that another language uses for something this one has, the finding must carry the `fix`: `&&` is `and`, `||` is `or`, `!` is `not`, `null` and `nil` are `none`, `elif` is `else if`, `True` and `False` are `true` and `false`, `def` and `function` are `fn`. For what other languages spread into a list or a record, `[0, ...xs]` and `{...r, b: 2}`, also with `..`, `*` and `**`, it carries a `hint` that names `[0] + xs` and `merge(r, {b: 2})`. A list that is built in round brackets, `(x for x in xs)`, or as an argument, `sum(x for x in xs)`, carries the `fix` that writes square ones. Not so as the argument of `any`, `all`, `count` or `first`: a search has no brackets, and the `hint` writes what is meant where the parts say it, `any x in xs where x > 0` for `any(x > 0 for x in xs)`. In a block after `else`, a name that is not there and is `error`, `err`, `e`, `ex` or `exception` carries a `hint` that names `failed`; where one of its fields follows, as in `error.message`, it carries the `fix` that writes `failed` instead. For `try`, `catch` and `finally` it carries a `hint` that names `else` after a step and `defer`. `NAME += VALUE` without `set` before it carries the `fix` that puts `set` there, and so does a name with places after it: `counts[k] += 1` is `set counts[k] += 1`. Another operator before `=` carries the `fix` that writes it out: `n -= 1` is `set n = n - 1`. A `retry` that stands after the `each` or the `as` of its call, and an `each` that stands after the `as`, carry the `fix` that puts them before. A `for` in the place of the `each` of a call carries the `fix` that writes `each`, also where it begins a line of its own and `concurrent`, `parallel` or `as` shows whose it is; a `for` with no block and none of those is read in two ways, as a loop whose `{` is missing and as the list of the call above, and the `hint` names both. An `if` where a `where` stands, in a list or a record that is built, in a search, in a `for` and in the `each` of a call, carries the `fix` that writes `where`. A key in square brackets with one value in them, `{[k]: v}`, carries the `fix` that writes round ones. So does a key that can only be a computed one and has no brackets: one of several words, `{p.id: v}`, an element, `{p[0]: v}`, what a function gives, `{lower(p): v}`, a text with values, `{f"a{k}": v}`, and in a record that is built the name that its `for` gives, `{k: v for k in xs}`. Any other key without round brackets is refused in a record that is built, since it would be the same name for each element. The `hint` then shows both things that may be meant, the brackets and a list of records: `{(name): v for x in xs}` and `[{name: v} for x in xs]`. A comparison that goes on with another, `0 <= x < 10`, carries the `fix` that writes both, `0 <= x and x < 10`, where both are of size and the middle is a name, a place of one or a number; any other is told of with a `hint`, since a middle that is computed would be computed twice. `??` beside `+`, `-`, `*`, `/` or `%` with no bracket between them is refused, and the `hint` has both ways of bracketing: `a + b ?? c` is read in two ways, and one of them loses `a` without a word. A `-` before a value is no such mark. A call with empty brackets, `name()`, carries the `fix` that takes them away. A value that stands after a call's first argument without a name carries the `fix` that puts its name before it, where the action tells which parameter it is: the next one of an action of the file, or the one that a pack's action still needs. A modifier of a rule that stands after its `when` carries the `fix` that puts it before: the grammar keeps one order. A comma with nothing after it, on the line of the bracket that closes a list, a record, the names of an `only`, the arguments of a function or the parameters of a head, is refused as well, and carries the `fix` that takes it away. A `return` with nothing behind it carries the `fix` that writes `return none`, which ends the action alone, and never `stop`, which ends the whole run. The name of a function where a function of the language takes `x => VALUE` carries the `fix` that writes the call, whether it is one of the language, of the file or of a file that is used: `by=len` is `by=x => len(x)`, and `by=lib.rank` is `by=x => lib.rank(x)`. In a declared record, a field that ends its line without a comma, or with `;`, carries the `fix` that writes the comma. `struct` and `interface` before a name and `{` carry the `fix` `record`. Of the types of other languages, `string`, `boolean`, `number` and `float` carry the `fix` `text`, `bool` and `num`. `TYPE[]`, `list[TYPE]` and `list<TYPE>` carry the `fix` `[TYPE]`; and `name?: TYPE`, `TYPE?`, `TYPE | none` and `TYPE | null` the `fix` that writes `= none` after the type, where no other value stands there. For `type NAME = {` the `hint` writes the head of the record. A backslash before the quotes of a text inside the braces of a text with values, as in `f"{join(xs, \", \")}"`, is an error at the first of them, with the `fix` that takes each such backslash of that text away. What follows is read on. Such a text may have an escaped quote of its own, as in `f"{"\""}"`.
- **A text in double quotes that holds the name of something in braces,** as `"{cwd}"`, is a warning, `plain_braces`, whose fix is the `f` before it.

#### The language: values

| Kind | Written | Notes |
|---|---|---|
| `none` | `none` | Nothing. |
| `bool` | `true`, `false` | |
| `int`, `num` | `12`, `0.5` | An `int` is a whole number of 64 bits with a sign. A `num` is a number of 64 bits with a point: it is always a finite number, and it has one zero, so `-0.0` is `0.0`. The two compare by their size, whichever each is. |
| `text` | `"a"`, `'a'`, `f"a {b}"` | A sequence of Unicode characters. |
| `bytes` | `x"89 50"` | A sequence of bytes. It is another kind than a `text`, and neither becomes the other by itself: `x"41" == "A"` is `false`, and `"a" + x"41"` fails with `wrong_kind`. Only [functions](#the-language-functions) lead from one to the other, and each names the encoding. No bytes do not hold, as an empty text does not. |
| `duration` | `200ms`, `30s`, `10m`, `2h`, `1d` | Whole microseconds, of 64 bits with a sign. One that is written with a point, as `1.5h`, is the nearest microsecond, and half of one is the microsecond above. |
| `time` | from a host, and from `time.parse` | A moment, in whole microseconds, within the years 0000 to 9999. It has the fields `year`, `month`, `day`, `hour`, `minute`, `second` and `weekday`, 1 for Monday, in the time zone of the host. |
| `list` | `[1, 2]` | |
| `record` | `{name: "a", (key): 2}` | Fields with names, in the order in which they were written. A key in round brackets is computed, and must be a text. |

A pattern is not a value. It stands only on the right of `matches` and as an argument of a function `re.*`, so every pattern of a file is known when the file is read. A `let` of the file may give a pattern a name, `let word = re"[a-z]+"`. The name stands where the pattern may, and in a file that uses this one it is `lib.word`. It is no value either: anywhere else it is `syntax`, and a `let` among the steps or at the head of a value names no pattern.

| Written | Gives | Fails when |
|---|---|---|
| `a.name`, `a["name"]`, `a[2]` | The field of a record, or the element of a list or the character of a text at that place, from 0, and from the end when negative. A place of bytes gives an `int` from 0 to 255. | `a` is `none`; the field or the place is not there. |
| `a ?? b` | `a`, or `b` when `a` is `none` or fails with `not_there` or with `bad_input`: the data has not got what was asked for. | `a` fails with another code; `b` fails. |
| `a or b`, `a and b` | `a or b` is `a` when `a` holds, else `b`. `a and b` is `b` when `a` holds, else `a`. The right side is computed only when it is needed. | |
| `not a` | `true` or `false`, by whether `a` holds. | |
| `a == b`, `a != b` | Whether they are equal. Values of two kinds are not equal, except an `int` and a `num` of the same size. | |
| `a < b`, `<=`, `>`, `>=` | The order of two numbers, two texts by their characters, two durations or two times. | The kinds differ. |
| `a in b`, `a not in b` | Whether `a` is an element of the list, a key of the record, or a part of the text. Of bytes, whether the bytes `a` stand in `b` side by side. | `b` is none of the four; `a` is no text for a text, or no bytes for bytes. |
| `a starts b`, `a ends b` | Whether the text begins or ends with the text, the bytes with the bytes, or the list with the list. | The kinds differ. |
| `a matches b` | With a text on the right, a pattern with stars that the whole of `a` must fit: `*` is any run of characters other than `/`, `**` any run, `?` one character other than `/`. With a pattern, whether it is found anywhere in `a`. | `a` is not a text. |
| `a + b` | The sum of two numbers; two texts, two lists or two sequences of bytes joined; a time or a duration moved by a duration. | Other kinds; a result past the range of its kind. |
| `a - b`, `a * b`, `a / b`, `a % b` | As in arithmetic. `/` gives a `num`. Two times give a duration, and a time or a duration less a duration is moved back by it. A duration times a number, or divided by one, is a duration; a duration divided by a duration is a `num`. `%` has the sign of what it divides by: `-1 % 5` is 4. | Division by 0; other kinds; a result past the range of its kind. |
| `if c then a else b` | `a` when `c` holds, else `b`. Only that one is computed. | |
| `any x in xs where c` | Whether `c` holds for an element. `all`: for every element. `count`: for how many. `first`: the first such element. Without `where`: whether there is one, `true`, how many there are, and the first. | `xs` is not a list; `first` finds none. |
| `[v for x in xs where c]` | A new list, of `v` for each element for which `c` holds. | `xs` is not a list. |
| `[v for x in xs where c take n]` | The same, for the first `n` elements for which `c` holds. The elements after them are not looked at. With or without `where`. | `n` is not an `int`. |
| `{(k): v for x in xs where c}` | A new record, with a field for each element for which `c` holds: `k` is its name and `v` its value. A name that comes again keeps its place and gets the later value, as with `set`. With `take n`, it is made of the first `n` elements for which `c` holds, however many fields they give. | `xs` is not a list; `k` is not a text; `n` is not an `int`. |

- **A name** is looked for in this order: a name given inside the value or the steps, with `let`, `for`, `as`, or as a parameter; a name of the file; `event`, `event_name` and `failed`, where they are; a fact of the place; `math.pi`, the `num` nearest to π, which is the one name that the language has a value for. A name that is none of them is an error when the file is read: `not_here` when a pack of the host has it and the place does not mount it, and `no_fact` otherwise, with `nearest`.
- **A name before brackets,** as in `pad(t)`, is a function, a fact with arguments or an answer. It is looked for in this order: a function of the file; a function of another file, behind the name that a `use` of the file gave it; an answer of the events of the rule, or a fact with arguments that the place mounts; a function of the language. So for these names too, what the file writes comes first, what its place gives comes next, and the language comes last. A name that is given inside the value or the steps hides none of them, since no value is called: after `use "my.cotl" as json`, the function `fn decode(json: text) = json.parse(json)` uses the `parse` of `my.cotl`. A fact without arguments, and one that the place does not mount, hide nothing either, since brackets cannot mean them: at a place with a fact `lines`, `lines(t)` is the function. A name of the file that hides another is not reported, since the file shows it. An answer or a fact that hides a function of the language does not show in the file, so each use of it is a warning, `hides_function`, whose hint names the pack, or each of the packs where the events of the rule are of several.
- **A name with dots** is read from its left: the longest beginning that is a name, and the words after it as fields. `agent.state` is a fact of cotty, and `event.session` the field `session` of `event`. A name of a [family of facts](#packs), as `var.file`, is a name as the others are.
- **A fact** has the type that its pack gives it, and is read from the host when the value is computed. A fact whose type does not take `none` always has a value, and `??` after it is a warning, `never_none`, whose fix is `or`. A value that is written and a parameter whose type does not take `none` always have one too, and `??` after them is the same warning. `??` is read before a comparison, so `first x in xs where x > 0 ?? 0` has its `??` after the `0`, and fails where no element fits: there the fix puts round brackets round the `first`.
- **A fact with arguments** is written as a function is: `env("HOME")`. Where every argument may be left out, the name alone reads it as well, and means what empty brackets do: `script.lines` is `script.lines()`.
- **A `let` at the head of a value** names a part of it for what follows. A `let` of a file is computed again in each value or run that reads it.
- **A function given to a function.** `NAME => VALUE` stands as an argument where the table of [The language: functions](#the-language-functions) says that a function is taken, and is the value for each thing that the function hands it under that name. It reads the names around it. It is no value: it is not named, not kept, not given to a function or an action of a file, and no parameter is called. Anywhere else it is `syntax`.
- **A function of a file** computes a value from its parameters, which are written as those of an action are, with a type and with a value after `=` where wanted. A parameter of a function that has no type takes any value, where that of an action is a text. A parameter whose value after `=` is `none` takes `none` beside its type, in a function and in an action. A value after `=` is held to the type of its parameter as an argument is: a written one when the file is read, and a computed one where the parameter is left out, as `bad_arguments`. After `=` it is one value. With a block, it is the steps that only compute: `let`, `set`, `if`, `match`, `for`, `break`, `continue`, `return`, `fail`, and `while` at level 3. A `set` in it gives a new value to a name of the block and to nothing else. A use of an action, `wait`, `defer`, `stop`, a `for` over a stream and a `set` of a kept value are errors there when the file is read, `not_here`, with the hint to write an action. The function gives what its `return` gives, and `none` at the end of its block; a `fail` fails the value with that failure. At levels 1 and 2 it must not reach itself, by any chain of the functions of the file. The reader follows the calls, and a chain that closes is an error of each function in it, `cycle`.
- **A type of a parameter** takes the kind of its name and no other, but for `num`, which takes an `int` too. A duration is no `num` and a time is no `text`, though JSON writes them as a number and as a text. An action whose parameter has a duration after `=` and no type has a text there, `limit = 5m`, and that is an error with the `hint` to write `limit: duration = 5m`.
- **`any`,** as the type of a parameter, takes every value, `none` as well. It is for a function, where it says what a parameter without a type takes, and for an action whose name begins with `_`. For any other action it is `syntax`: such an action is called from outside the file, as from a command line, whose word `3` may be meant as a text or as an int, and only a type says which.
- **`words`,** as the type of a parameter, is a list whose elements are all texts, as `shell.words` gives one and as a command is written. A list with any other element is `bad_arguments`, when the file is read where the elements are known, and else at the use. In every other way it is a list: `args: words = []` may be left out, `args: words` may not, and an empty list is one of texts. What a command line gives it is the host's to say, as [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-command-line) does.
- **A pattern** has the syntax of RE2 without `\C`, without named classes of Unicode other than `\pL`, a letter, `\pN`, a number, and `\pZ`, a space or another separator, and with the flags `i`, `m` and `s`. A repetition with a count, as `{3}` and `{2,5}`, takes a count of 1,000 at most, as in RE2. The size of a pattern is the number of its characters, where an escape and a class in square brackets count as one, and where each repetition with a count is written out as copies of what it repeats: as many as its largest count, or as its least where it has no largest. It is at least one for each whole 16 bytes of the text of the pattern. A pattern of a size over 10,000 is `syntax` when the file is read. An implementation must match in time that is at most in proportion to the length of the text times the size of the pattern. Brackets stand 64 deep at most in a pattern. `\pL` is a character that Unicode calls alphabetic and that is no number, `\pN` is a character of its categories Nd, Nl and No, and `\pZ` is one of Zs, Zl and Zp. Each may be written with braces, as `\p{Z}`, and turned, as `\PZ` and `\p{^Z}`. The ends of a line and the tab are none of `\pZ`, and `[\s\pZ]` takes them too. `\s`, `\d` and `\w` go by ASCII, as in RE2, while `split` and `trim` go by the white space of Unicode. `[\s\pZ]` takes the no-break space and the ideographic space (U+3000) as well. Where case does not count, two characters are the same where the lower case of their upper case is the same, each taken from the mapping of Unicode where that is one character, and as the character itself where it is several; a class takes a character where it holds one that is the same as it, so `(?i)[s]` takes what `(?i)s` takes. A match is the one that RE2 finds: the first in the text, and there the one that the pattern prefers. Of the matches of `re.all` and `re.replace`, an empty one that stands directly after the match before it is left out.
- **A number past its range.** An `int`, a `num`, a duration or a time that an operation or a function would give past its range fails with `out_of_range`, and so does a `num` that would be no number. A number or a duration that is written past its range is `syntax` when the file is read.
- **A value as a text.** `f"{x}"`, `text(x)` and `join` write a value in one way. A text is itself, a `bool` is `true` or `false`, and an `int` is its digits. A `num` is the fewest digits that are read back as the same `num`; of those the nearest to it; and of two that are as near, the one whose last digit is even. They are laid out as ECMAScript lays a number out, and with a point where the `num` is whole: all of the digits from 0.000001 up to 1e21, as `3.0` and `0.00001`, and an exponent outside that, as `1e+21` and `1.5e-7`. A duration is as the language writes one, in the largest of its units of which it is a whole number, as `90m` and `1500ms`, and in milliseconds with a point where it has a part of one. A time is as RFC 3339 writes it, in the zone of the host, with `Z` for UTC. A list and a record are not written so, and fail with `wrong_kind`: `json.text` writes them. `none` is not either, and fails with `not_there`, as where any operation is given `none` and does not take it. Bytes are not written as a text by themselves: `f"{b}"`, `text(b)` and `out.print b` fail with `wrong_kind`, and the message names `utf8.decode`, `hex.encode` and `base64.encode`. The same bytes have several writings, and the author says which.
- **A value as a file writes it.** Where a tool shows a value, as in a call that it prints, it writes the value as a file would: `none`, `true` and `false`, an `int`, a `num` and a duration as above, a text in double quotes with its escapes, a list in square brackets, and a record in braces with a name in quotes where it is no plain name. A control character of a text is written as `\u{…}`, so what is written is one line. Bytes have lower-case digits and no spaces: `x"89504e47"`. A time is the use of `time.parse` that gives it, in UTC, and a `num` that is laid out with an exponent is the use of `num` on its text. Read as a value, what is written gives the value again.
- **Between a value and JSON,** in the arguments of an action, in what it gives and in the fields of an event: a record is an object, a list an array, `none` is `null`, a duration is its seconds as a number, and a time is its text of RFC 3339. JSON has no bytes, so `json.text`, `toml.text` and `csv.text` fail with `wrong_kind` where they meet some. A pack says that something is bytes with a word of JSON Schema: `{"type": "string", "contentEncoding": "base64"}`. That stands for `bytes` alone. A `string` without it takes none, and an argument of an action then fails with `bad_arguments`. In the alternatives of `anyOf` and `oneOf` the word is read as `type` is, where it stands on a `string`: `{"anyOf": [{"type": "string"}, {"type": "string", "contentEncoding": "base64"}]}` takes a text and bytes. Any other `contentEncoding` is not held, and is told as one that is not. Between a host and a program they are a text in base64, with `=`, `+` and `/`. Where a pack says that something is bytes, and what comes is no text in base64, it does not stay a text. If a call gave it, the call fails with `bad_input`. If a field of an event has it, the host refuses the event with a warning, as it does with a name that the pack does not have. Both name the field. The limit of bytes is of their length once they are read. A pack of a program cannot say that one place takes both a text and bytes: it is refused when it is read, and the message says to have a parameter for each. A pack of the host itself has no JSON between, and may.
- **What the tool writes with `--json`.** In `cotl effects --json`, in a list that `cotl effects --since` reads, and in `cotl try --json`, bytes are `{"$bytes": "iVBORw=="}`, as in a recording and in `EVENTS`. So they are told from a text, and a call that has some is in the list as any other. `--json`, a recording and `EVENTS` have one way of writing: a record with a name that begins with `$` is a `{"$record": […]}` in each.
- **Bytes that leave a run** hold their own content alone, and nothing of what they were taken from. That is so for a kept value, for a run that waits, and for each value that a host is given: the arguments of an action, an answer, and what was computed or returned. Inside a run, a part of more than 64 bytes that is shorter than what it was taken from shares the underlying bytes, while taking the whole of bytes gives those bytes themselves. Where such a part leaves, it is copied, and that counts a unit for each 64 bytes, or part of 64 bytes, once for each part.

A value that fails has one of these codes, or the code that a `fail` in a function of the file gives:

| Code | When |
|---|---|
| `not_there` | A field, a place or an element that was asked for is not there, or a part of `none` was asked for, or an operation or a function was given `none` where it takes none, or a file that a fact was to read is not there. |
| `wrong_kind` | An operation or a function got a kind of value that it does not take, and that is not `none`. |
| `bad_input` | A function could not read its text: as a number, as JSON, CSV or TOML, as a time or as a command line. A text whose number is past the range of an `int` is no `int`. Or what a fact read is not UTF-8. Or a text has not as many places as `exactly` says. |
| `out_of_range` | A division by 0; an `int`, a `num`, a duration or a time past its range; a `concurrent` or a `parallel` of less than 1; a `retry` of less than 0; a base that is not from 2 to 36; a `digits` of less than 0 or a `whole` of less than 1, for `text`; or an `exactly` of less than 1. |
| `refused` | The host refused this use of a fact, or the system refused it to the host. |
| `limit` | A limit of [The language: limits](#the-language-limits) was reached. |

A condition that fails does not hold, whatever `not` stands before it, and the host keeps the failure for the person to see.

#### The language: records that a file declares

A file reads much that others wrote: the answer of a service, settings, what an event brings. A `record` among the items of a file says which fields such a value has. It is held to that once, where it comes in and before anything is done with it.

```text
# A release of a repository, as the service gives it.
record release {
  tag_name: text,
  draft: bool,
  # The notes. The service may leave them out, or give null.
  body: text = none,
  assets: [asset] = [],
}

record asset { name: text, size: int }

# How many bytes the files of a release have.
fn size_of(r: release) = sum([a.size for a in r.assets])

example release(json.parse('{"tag_name": "v1", "draft": false, "id": 7}')) gives {tag_name: "v1", draft: false, body: none, assets: []}
example size_of(json.parse('{"tag_name": "v1", "draft": false, "assets": [{"name": "a", "size": 3}]}')) gives 3
example release(json.parse('{"tag_name": "v1"}')) fails {code: "bad_input"}
example release(json.parse("[1, 2]")) ?? none gives none
```

- **The name is a function.** `release(x)` reads `x` by the declaration, and gives a record or fails. It takes one value, written without a name. With `release(draft=true)`, as other languages make a record, the finding is `bad_arguments` with the `fix` `release({draft: true})`.
- **What it gives** has the declared fields and no others, in the order of the declaration. It is a `record` as any other: `kind` gives `"record"`, records with the same fields are equal whatever they were read by, and a `set` changes one freely.
- **A field that is not there, or that is `none`,** gets the value after its `=`, as `x.size ?? 0` would give it. Without such a value the reading fails, but where the field is there and its type is `any`, which takes `none`. So every declared field is there afterwards, and one can be `none` only where `= none` stands after it or its type is `any`.
- **A field that is not declared** is dropped. So a service may add fields and nothing changes here. The value that was read stays as it was.
- **The type of a field** is always written, and is one that a parameter may have. It takes what it takes there, and nothing becomes another kind: `"3"` is no `int`. A field whose name is no word is written in quotes, `"content-type": text`. Two fields of one name are `syntax`, in quotes or not.
- **The value after `=`** is written out: a text, a number, a duration, bytes, `true`, `false`, `none`, or a list or a record of these. A name, a function, an operator or an `f"…"` is `syntax` there. The value is read by its type when the file is read: where that is a declared record, its own fields are filled in then, and a field that is not declared there is the warning `no_field`. So what a reading gives depends on `x` alone.
- **As a type,** the name stands wherever a type does: `r: release` for a parameter, `owner: person` for a field. A parameter of such a type reads what it is given. In the function or the action its name is what the reading gave, with the fields that the caller left out. What does not fit is `bad_arguments` there, as for every parameter.
- **`[TYPE]`,** for a parameter or a field, is a list whose elements each fit the type: `[int]`, `["open" | "closed"]`, `[release]`. Each element is read as a value alone is. `list` is a list of any elements, so `[any]` is `syntax`, with the `fix` `list`. `[text]` takes what `words` takes, and a command line fills the two in different ways ([RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-command-line)).
- **What fails.** `release(none)` fails with `not_there`. Anything else that does not fit fails with `bad_input`: a value that is no record, a field that is missing, and a field or an element of another kind. So `release(json.parse(t)) ?? none` is `none` for every text that holds no release. The fields are looked at in the order of the declaration, and the first that does not fit is told with its place: `` `release`: `assets[3].size` is a text, and takes an int ``.
- **Times, durations and bytes.** JSON has none of the three, so nothing that `json.parse` gives fits a field of the type `time`, `duration` or `bytes`. Declare `published_at: text`, and read it with `time.parse(r.published_at)`. The finding and the failure say so. It is another matter where a host begins an action with arguments: they are read by their types, at any depth, as [JSON is between a host and a file](#the-language-values). So a text of RFC 3339 is a time there, a number of seconds a duration and a text in base64 bytes, for a field as for a parameter.
- **What a declaration does not say.** It says no range, no length and no pattern: `if r.size < 0 { fail "…" }` does. It takes no type as a parameter and takes over no fields of another. It cannot hold itself, by any chain, which is `cycle`: a tree has a field of the type `record` or `list` where it goes on.
- **Its name** is one of the names of the file, as that of a function is, and may be used before the declaration stands. Another file uses it behind its `use`, as `lib.release(x)` and as `r: lib.release`. One that begins with `_` is the file's own. It is none of the words that are types. A word with a dot behind it is no such word: after `use "time.cotl" as time`, `time.window` is the record of that file. It may be the name of a function of the language, which the file then does not reach, as with a function of the file, so a function that the language gains breaks no file. A type that the language gains later is looked for after the names of the file, for the same reason.
- **Its description** is the comment directly above it, and that of a field the comment directly above the field.

#### The language: one of several records

Data from outside is often one of several things: a change adds, removes or renames a file. A `record` with `=` names the kinds that there are, and `match` has a part for each.

```text
record added { kind: "added", path: text, lines: int = 0 }
record removed { kind: "removed", path: text }
record renamed { kind: "renamed", from: text, to: text }
record change = added | removed | renamed

fn said(c: change) = match c {
  added => f"+ {c.path} ({c.lines})"
  removed => f"- {c.path}"
  renamed => f"{c.from} -> {c.to}"
}

example change({kind: "added", path: "a.txt"}) gives {kind: "added", path: "a.txt", lines: 0}
example said({kind: "removed", path: "a.txt"}) gives "- a.txt"
example change(json.parse('{"kind": "copied"}')) fails {code: "bad_input"}
```

- **What it may name** is two or more records that are declared with fields, of this file or of one that it uses. A name that is itself declared with `=` is `syntax`.
- **The tag** tells the kinds apart. It is a field that each of them has, whose type is one or more written texts, and no text stands in two of them. Where several fields are so, it is the first of these in the order of the first record. Without one the declaration is `syntax`, and the message says what each record lacks. A tag takes no value after `=`.
- **A kind for what is not known yet.** The last record may have `text` as the type of the tag: `record other { kind: text }`. Every value whose tag is none of the others is read as it, so a service may add a kind. Without it a new kind is refused. A record behind such a one is never read: that is the warning `never_equal`, at its name.
- **`change(x)`** looks at the tag and reads `x` as that record. It gives what `added(x)` gives, a record with nothing beside its fields. `change(none)` fails with `not_there`. A value that is no record, one without the tag, a tag that is not among them, and a field that does not fit fail with `bad_input`. The message is about that one kind: `` `change`: `kind` is "copied", and takes "added", "removed" or "renamed" ``.
- **As a type** the name stands wherever that of another record does: `c: change`, `[change]`, a field.
- **What is known of such a value** is that it is one of the kinds. Outside a `match` a field that each of them has can be read. One that some have not is `no_field`, with a `hint` that names `match`, and so is one that none has.

**`match`** computes one value, and takes the first part that fits. In a value each part is `=> VALUE`, and the `match` is what that gives. Among steps each part has a block, or `pass`. A part names one of three things:

- **Records:** `added`, or several, `added | renamed`. In the part the value is known to be one of these, so the fields that all of them have can be read, and no others. This holds for a value that is a name or a field of one, as `c` and `e.change`, and among steps as long as no `set` has given that name another value. The parts may stand in any order: that of `other` takes what has none of the other tags.
- **Written values:** `"open" | "closed"`, `1 | 28`, `x"01" | x"02"`, `1s`, `true`, `none`. They are held against the value as with `==`, so `1` fits `1.0`. Where a part has `none`, the value is known not to be `none` in the others. A list, a record, a text with values and a pattern are `syntax`, with a `hint` that names `if`.
- **`else`,** which fits what no part before it does. It is the last part.

What the reader holds a `match` to:

- **Every value has its part.** Where one has none, that is the error `missing_case`. Its `hint` names what is missing and how such a part begins. There is no `fix`: what is to be done with a kind is for the author to say, and a part that is made up would hide the question. Without an `else` all values are named where the value is known to be one of the kinds of a declaration, a `bool`, or one of the written texts of the type of a parameter or of a declared field, with `none` where the field may be that. Anywhere else an `else` is needed.
- **What a pack says of its values** is taken at its word for findings alone, as elsewhere, and so it needs an `else`.
- **A part that is never taken** is the warning `never_equal`: a value that the type has not, one that a part before it has, and an `else` where all are named.
- **A part with the name of a record** needs a value that is known to have been read by a declaration that names it. For any other it is `bad_kind`, and the `hint` is to read it first: `let c = change(c)`. So it is after a `set` of a place inside the name.
- **A part in the form of the other place** is `syntax`. Among steps, `added => index.put c.path` has the `fix` `added { index.put c.path }`. In a value, `added { c.path }` has the `fix` `added => c.path` where the braces hold one value, and a `hint` where they hold steps.

A `match` is counted as the tests that are made until a part fits, and its value is computed once.

#### The language: a list that is read as a whole

What a service answers is often a list as a whole, and a record where something went wrong. `record NAME = [TYPE]` reads the whole list by a type.

```text
record review { user: text, state: text = "open" }
record reviews = [review]

fn open(answer) = [r.user for r in reviews(answer) ?? [] where r.state == "open"]

example open([{user: "a"}, {user: "b", state: "closed"}]) gives ["a"]
example open({message: "Not Found"}) gives []
example reviews(json.parse('[{"user": 3}]')) fails {code: "bad_input"}
```

- **The type in the brackets** is one that `[TYPE]` of a parameter or a field may have: a declared record, one of several records, a type of the language, written texts, or a list again. `[any]` is `syntax`, since it says nothing of the elements.
- **`reviews(x)`** reads each element in turn and gives a list. An element is read as `review(x)` reads it: what was left out is filled in, and a field that is not declared is dropped.
- **It fails as a record does.** `reviews(none)` fails with `not_there`. A value that is no list, and an element that does not fit, fail with `bad_input`, and the message names the place: `` `reviews`: `[3].user` is an int, and takes a text ``. So `reviews(x) ?? []` takes an answer that is no list. `[review(r) for r in x]` does not: to go through a record as a list fails with `wrong_kind`, which says that the program is wrong.
- **As a type** the name stands wherever another type does: `all: reviews`, the type of a field, an element of another list. A command line fills such a parameter as it fills one of `[TYPE]` ([RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-command-line)).
- **What is known before a run** is what is known of a `[TYPE]`: with the declaration above, `reviews(x)[0].usr` is `no_field`.
- **It stands in no `a | b`,** and is no part of a `match`: these hold the tag of a record, and a list has none. That is `syntax`.
- **It cannot hold itself,** by any chain, as no record can, which is `cycle`.

#### The language: functions

| Function | Gives |
|---|---|
| `len(x)` | The number of characters, bytes, elements or fields. |
| `kind(x)` | The kind of the value, as a text: `"text"`, `"list"` and so on. |
| `lower(t)`, `upper(t)`, `trim(t)` | The text in lower case, in upper case, without white space at its ends. |
| `strip_prefix(t, prefix)`, `strip_suffix(t, suffix)` | The text without `prefix` at its start, or without `suffix` at its end, once. A text that has not got it there is given as it is. |
| `split(t, sep?, max?)`, `join(list, sep?)`, `lines(t)` | The parts of a text between `sep`, or between runs of white space, and its characters where `sep` is empty. With `max` there are no more than so many parts, and the last one is the rest of the text. It counts the parts and not the cuts, so it is from 2: one below that is `bad_arguments` where it is written, and else fails with `out_of_range`. `join` gives the elements of a list joined, each written as `text` writes it; the lines of a text, of which an empty text has none. For bytes see [below](#the-language-functions). |
| `replace(t, old, new, exactly?)` | The text with every `old` replaced. With `exactly` it fails with `bad_input` unless there are just so many of them. |
| `find(x, what, from?)` | The place where `what` stands first: a part of a text or of bytes, or an element of a list that is equal to it, as `in` looks for it. With `from` it is sought from that place on, which is counted as for `slice`. The place that is given is counted from the start of `x`, whatever `from` is, so `slice` takes it as it is. It fails with `not_there` where `what` does not stand there, and `find(x, what) ?? none` gives `none`. An empty text sought in a text, and `x""` sought in bytes, fail with `bad_input`; in a list each of them is an element like any other. |
| `slice(x, from, to?)` | The part of a text, of bytes or of a list from the place `from` up to the place `to`, which is left out, or to the end without `to`. Places are counted as for `a[2]`, from the end when negative. A place past either end is taken as that end, and the part is empty where `from` is not before `to`. So `slice` does not fail with `not_there`: `slice(xs, 0, 20)` of a list of fewer than 20 is the whole list. |
| `pad(t, width, left?)` | The text with spaces behind it until it has `width` characters, or before it where `left` is `true`. A text of so many characters or more is given as it is. `pad(name, 20)` makes a column of names, and `pad(text(n), 6, left=true)` one of numbers. Characters are counted as `len` counts them, so one that a terminal shows in two cells counts as one. `left` takes a `bool` and nothing else: `pad(t, 3, "0")` is refused, with a `hint` that names `text(n, whole=3)`. |
| `text(x, base?, digits?, whole?)`, `int(x, base?)`, `num(x)`, `bool(x)` | The value as a text or as a number; whether the value holds. `int` cuts a `num` at its point. `int` and `num` fail on a text that is no number. With `base`, which is from 2 to 36, `text` writes an `int` in the digits of that base, with `a` to `z` for 10 to 35, and `int` reads a text of such digits, the letters in either case, with a sign before them or not, and white space around it all is passed over, as without a `base`: `text(255, 16)` is `"ff"`, and `int("ff", 16)` is 255. Nothing else is read: `int("0xff", 16)` fails as a text that is no number does. A base that is not from 2 to 36 fails with `out_of_range`. How `text` sets the digits of a number is said under this table. |
| `round(x, digits?)`, `floor(x)`, `ceil(x)` | A number as a whole number, as an `int`: the nearest to it, the greatest that is not above it, and the least that is not below it. With `digits`, `round` gives the number rounded to so many digits after its point, as the kind that it was. A half goes away from 0, and a `num` is rounded as the number that it exactly is: `round(2.675, 2)` is 2.67. |
| `abs(x)` | A number or a duration without its sign. |
| `pow(x, power)` | A number at a `power`. Two `int`s give an `int` where `power` is not below 0. Everything else gives a `num`, the one nearest to the exact result, and of two that are as near, the one whose last bit is even, so every host gives the same bits, and `pow(x, 3)` is `pow(x, 3.0)` for a `num`. An `int` is taken as the `num` nearest to it there: `pow(2, -1)` is 0.5 and `pow(2, 0.5)` is 1.4142135623730951. Every number at 0 is 1, or 1.0. A result too small for a `num` is 0.0. Fails with `out_of_range`: a result past the range of its kind, 0 at a `power` below 0, and a number below 0 at a `power` that is not whole. |
| `math.sqrt(x)`, `math.exp(x)`, `math.log(x, base?)` | The square root of a number, *e* at the power `x`, and the logarithm of a number to a `base`, or the natural one where `base` is left out. Each is a `num`, the one nearest to the exact result, so every host gives the same bits, and `math.log(1000, 10)` is 3.0. An `int` is taken as the `num` nearest to it. Fails with `out_of_range`: a root of a number below 0, an *e* at a power whose result is past the range of a `num`, a logarithm of a number that is not above 0, and a `base` that is not above 0 or is 1. |
| `math.sin(x)`, `math.cos(x)`, `math.atan2(y, x)` | The sine and the cosine of an angle, and the angle at which the point (`x`, `y`) stands from the origin, from −π to π. Angles are in radians. Each is a `num`, the one nearest to the exact result, however large the angle is, so every host gives the same bits. An `int` is taken as the `num` nearest to it. `y` stands first, as in other languages. `math.atan2(0, 0)` is 0.0. None of them fails on a number. |
| `bit.and(x, with)`, `bit.or(x, with)`, `bit.xor(x, with)`, `bit.not(x)` | The bits that both of two `int`s have; those that one of them has, or both; those that one has and the other has not; and those that an `int` has not. An `int` is its 64 bits, of which the highest is set where it is below 0: `bit.not(0)` is `-1`. |
| `bit.left(x, places)`, `bit.right(x, places)` | An `int` with its bits so many places higher or lower, as is said below. |
| `min(list, by?)`, `max(list, by?)`, `sum(list)` | The least, the greatest and the sum. `min` and `max` also take texts, durations or times, and fail on an empty list; with `by` they give the element for which the field that it names, or the value of `by=x => VALUE`, is the least or the greatest, and the first of several. `min(a, b)` is an error that shows `min([a, b])`. The `sum` of an empty list is 0. |
| `clamp(x, low, high)` | `x` where it is from `low` to `high`, and else the nearer of the two. It takes what `min` takes: numbers, texts, durations or times, all three of one kind, with `int` and `num` together as numbers. Three values of the kind `int` give an `int`; where any of them is a `num`, the result is a `num`, whichever of the three it is, and an `int` past 2^53 is then the `num` nearest to it. A `low` above `high` is `bad_arguments` where both are written, and else fails with `out_of_range`. |
| `sort(list, by?, down?)`, `reverse(list)`, `unique(list, by?)`, `flat(list)` | A list in order, by a field named in `by` as `"user.id"`, or by the value that `by=x => VALUE` gives for each element, where elements that are equal keep the order that they had, with `down` too; turned round; without repeats, and with `by` without the elements whose field of that name, or whose value of `by=x => VALUE`, an earlier one had; with the lists inside it opened by one level. |
| `range(to)`, `range(from, to, step?)` | The whole numbers from one up to another, the last left out. Where `to` is not given, the number that is given is the end, and they begin at 0, also with a step: `range(6, step=2)` is `[0, 2, 4]`. |
| `random.numbers(count, bound, seed)`, `random.order(list, seed)` | What a seed draws: `count` `int`s, each from 0 up to `bound`, which is left out; and the elements of a list in another order. The seed is an `int` and must be given. The same arguments give the same result at every host, on every system and in every version. How it is drawn is said below. |
| `keys(r)`, `values(r)`, `entries(r)`, `merge(r, with)`, `without(r, names)` | Of a record: the names of its fields, their values, and both as a list of `{key, value}`, in the order of the fields; a record with the fields of both, where a field of `with` wins over the one of the same name: `merge(defaults, with=given)`. `without(r, names)` gives the record without the fields of these names, the others in their order. `names` is one name or a list of names, and a name that the record does not have is no error. |
| `group(list, by)` | A list of `{key, items}`, in the order in which each key first came. `by` is the name of a field, or `x => VALUE`. |
| `path.name(p)`, `path.stem(p)`, `path.ext(p)`, `path.parent(p)` | The last part of a path, that without its ending, the ending without its dot, and the path without its last part: `.` for a path of one part, and `/` for `/`. |
| `path.join(p, after?)`, `path.normal(p)` | Paths as one, with `/` between them: `p` and `after`, or the paths of a list `p`, with `after` behind them where it is given, and a path that begins at `/` in place of those before it; a path without `.` and `..`, by its text alone. |
| `path.ancestors(p)` | The folders above a path, the nearest first. |
| `path.within(p, root)`, `path.relative(p, root)` | Whether a path lies under another, by their texts made normal; the path from there, with `..` for each part of `root` that the path does not lie under. A `root` that leads above where it begins has nothing under it, and no path from it. |
| `shell.words(t)` | One call of a command line as its words, with the quotes read. It fails on an open quote. |
| `shell.quote(t)` | A text as one word of a command line: always in single quotes, with each `'` in it written `'\''`, so that it is that text at the place of a program too, and no word of the shell and no variable that is set. `shell.words` gives the text back. It is for a line that a shell reads, as the words after the host of `ssh`: a command that is a list needs none. A text that holds the character 0 fails with `bad_input`. |
| `shell.calls(t)` | A command line as a list of `{program, words, text, input}`. It fails unless the text is plain calls joined by `&&`, `\|\|`, `;` and `\|`, each word of which is the word that its program gets. |
| `shell.seen(t)` | Every call whose words are written in the text, as a list of the same records, however the text is built. It fails with `limit` alone, and it can miss a call that the text computes, or that a program runs which is not among those that it looks into. |
| `shell.flag(call, long, short?)` | Whether an option of a call is given, with a value or without one: as `--force`, `--force=now` or `-f`, and where its letter stands among others, as `f` in `-rf`. The words after `--` are no options. A long name counts only whole: a shortened one that a program takes, as `--forc`, is not seen. The short name is one letter, and a name of more fails with `bad_input`: it would be found inside other names, as `name` in `-iname`. |
| `shell.option(call, long, short?)`, `shell.options(call, long, short?)` | The value of an option of a call, or `none`: the text after `--base=`, the word after `--base` or `-b`, whatever it begins with, or what stands behind the letter in its word, as `main` in `-bmain`. Which options take a value is known to the program alone, so the option that is asked for is read as one that takes a value, and the word after it as no option. Of an option that is given several times `shell.option` gives the last value, as most programs read it, and `shell.options` gives every value in order. |
| `url.encode(t)`, `url.decode(t)` | A text as one part of an address: each byte of its UTF-8 is written `%XX`, with capital digits, but for A to Z, a to z, 0 to 9, `-`, `.`, `_` and `~`. And the text back. `url.decode` leaves a `+` as it is. It fails with `bad_input` where no two hexadecimal digits follow a `%`, and where the bytes are not UTF-8. |
| `utf8.encode(t)`, `utf8.decode(b, invalid?)` | The bytes of a text in UTF-8, and the text of such bytes. What is no UTF-8 fails with `bad_input`, or has U+FFFD in its place with `invalid="replace"`, as `file.read` has it. A byte order mark stays where it is. |
| `hex.encode(b)`, `hex.decode(t)` | The bytes as lower-case hexadecimal digits, and back. `hex.decode` takes both cases and no spaces, and fails with `bad_input` for an odd number of digits or any other character. |
| `base64.encode(b, url?)`, `base64.decode(t, url?)` | Base64 of RFC 4648. With `url=true` it has `-` and `_` and writes no `=`. To be read, a text without `url=true` has all the `=` that belong to it, and one with `url=true` has all of them or none. Any other count of `=` fails with `bad_input`. So do any character outside the alphabet, a space, a line end and those of the other alphabet among them, a length that makes no whole bytes, and bits left over that are not zero. |
| `gzip.decode(b, most?)`, `zlib.decode(b, most?)`, `zstd.decode(b, most?)` | The bytes that were compressed, in the formats of RFC 1952, RFC 1950 and RFC 8878. Data of gzip and of zstd may be several parts one behind another, and gives what they hold in that order. Data that breaks off, has something else behind its end, needs a dictionary, breaks a rule of its format or does not match its checksum fails with `bad_input`. With `most`, a result of more bytes than that fails with `out_of_range`. |
| `hash.sha256(b)`, `hash.hmac_sha256(b, key)` | SHA-256 and HMAC-SHA-256, each as 32 bytes. Both arguments are bytes, and a text is given as `utf8.encode(t)`. |
| `hash.same(a, b)` | Whether two sequences of bytes are the same, in a time that depends on their lengths alone and not on where they differ: for comparing signatures. |
| `bytes.list(b)`, `bytes.of(list)` | The bytes as a list of `int`s from 0 to 255, and back. A number outside fails with `out_of_range`, and `65.0` with `wrong_kind`. |
| `bytes.part(b, from, count)` | Exactly `count` bytes of `b` from the place `from` on. Where fewer are there it fails with `bad_input`, and `slice` gives what there is. Places are counted from 0, and none from the end. |
| `bytes.int(b, order, signed?)`, `bytes.of_int(n, size, order, signed?)` | One to eight bytes as an `int`, and back. `order` is `"big"` or `"little"`, and is always given. `signed` is `false` where it is left out, and with `true` the bytes are a two's complement. |
| `json.parse(t)`, `json.text(x, indent?)` | A value from JSON, and JSON from a value. |
| `csv.parse(t, sep?)`, `csv.rows(t, sep?)` | The rows of a text of CSV: as records, with the names that the first row has, or as lists, the first row as every other. Every field is a text. |
| `csv.text(list, columns?, sep?)` | CSV from a list of records or from a list of lists. |
| `toml.parse(t)`, `toml.text(record)` | A record from a text of TOML 1.1.0, and TOML from a record. |
| `re.find(t, pattern)`, `re.all(t, pattern)`, `re.replace(t, pattern, new, exactly?)` | `{text, groups}` of the first match, failing without one; a list of them; the text with every match replaced by `new`, which is a text, put in as it is, or `m => VALUE`, which is given each match as `{text, groups}`. With `exactly` it fails with `bad_input` unless there are just so many of them. |
| `re.places(t, pattern)` | A list of the matches, each as `{text, groups, from, to}`. The first two are those of `re.all`. The others are the places in `t` where the match begins and ends, counted as for `find` and `slice`, so `slice(t, m.from, m.to)` is `m.text`. They are the same for an empty match. The places of the groups are not given. |
| `time.parse(t)`, `time.text(time)` | A time from a text of RFC 3339, and that text. |

- A function reaches nothing: it reads no file, no clock and nothing of the host.
- A function takes its arguments in order, and each of them but a first one that must be given also by its name: `sort(list, by="size")`, `replace(t, old="-", new="+")`. Those with a name stand behind those without. A first argument that must be given is what the function works on, and its place says so: with its name, it is `bad_arguments`. Where it stands before every other argument, that comes with the `fix` that takes the name away, and behind another one without a `fix`, since `replace(old="-", t, new="+")` is refused as well. An argument marked `?` that is given `none` is as one that is left out.
- The functions of a file and the facts with arguments take theirs in the same way. Of a function of a file, the parameters with a value after `=` are those that may be left out. An answer takes its arguments as a [call](#the-language-steps) does: a main one may stand first without its name, and every other has its name.
- **The digits of a number.** `text(x, digits=N)` writes a number with exactly N digits after its point, rounded as `round` does it, and with no point where N is 0: `text(3.42, digits=3)` is `"3.420"`, and `text(3, digits=3)` is `"3.000"`. `text(x, whole=N)` puts zeros before a number until N digits stand before its point: `text(7, whole=2)` is `"07"`. They are counted after the rounding, and the sign before them is not counted: `text(9.999, digits=2, whole=2)` is `"10.00"`, and `text(-7, whole=2)` is `"-07"`. With either of the two, no exponent is written, and a number of which every digit that is written is 0 has no sign: `text(-0.001, digits=2)` is `"0.00"`. `whole` goes with a `base` as well: `text(10, 16, whole=2)` is `"0a"`. `digits` does not, and the two in one use are `bad_arguments`. A value that is no number fails with `wrong_kind` where `digits` or `whole` is given.
- **Bits that move.** `places` is from 0 to 63, and any other number fails with `out_of_range`. Both functions move the 64 bits as they are, and neither fails for what they hold. `bit.left` puts zeros behind the bits, and those that go past the highest are gone. So `bit.left(1, 63)` is the highest bit alone, which is the least `int`, where the product of the same numbers is past the range and fails. `bit.right` lets the lowest bits go, and the sign stays: `bit.right(-8, 1)` is `-4`. The highest 8 bits as a number of 0 or more are `bit.and(bit.right(x, 56), 0xff)`.
- **What a seed draws.** The way it is drawn is part of this specification and does not change later. All of it is in whole numbers of 64 bits without a sign, and what goes past the highest bit is gone.
  - **One draw after another.** They are those of SplitMix64. The state `s` begins as the 64 bits of the seed. Each draw makes `s = s + 0x9e3779b97f4a7c15`, then `z = s`, `z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9` and `z = (z ^ (z >> 27)) * 0x94d049bb133111eb`, and gives `x = z ^ (z >> 31)`.
  - **A number below `u`.** Let `t = 2^64 mod u`. Draw `x`; where `x < t`, pass it over and draw again, until `x >= t`. The number is `x mod u`. Each number then has exactly the same chance, and a draw is passed over less than one time in three. Where `u` is 1, one draw is made as well.
  - **`random.numbers`** draws `count` numbers below `bound`, one after another. So with the same seed and the same `bound`, a shorter list is how a longer one begins.
  - **`random.order`** goes by Fisher and Yates: `i` goes from the last place down to 1, and at each of them a number `j` below `i + 1` is drawn, and the elements at `i` and at `j` change places, or stay where `j` is `i`. A list of n elements takes exactly n − 1 such numbers. An empty list and a list of one element take no draw and are given as they are.
  - **What is looked at first.** Before anything is drawn, and in this order: a `count` below 0 fails with `out_of_range`; a `bound` below 1 fails with `out_of_range`, also where `count` is 0; and a `count` past the elements that a list may have fails with `limit`.
  - **Units.** Beside the use of the function, each element of the result counts one unit. A draw that is passed over counts none.
  - Two uses with one seed begin with the same draws. Where they are to have nothing to do with each other, each takes a seed of its own, as `seed` and `seed + 1`.
  - Whoever knows the seed knows the result, so neither function is for a password, a key or a token.
- **A place that must be there.** `replace` gives a text without `old` as it is, so a change that found nothing is not seen. `replace(t, old, new, exactly=1)` changes the one place there is, and fails where there is none or more than one; the message says how many there are. It is not the `count` of other languages, which changes the first ones and passes over the rest. A number below 1 is `bad_arguments` where it is written, and else fails with `out_of_range`. `??` takes the failure for another number of places, so `replace(t, old, new, exactly=1) ?? t` gives the text as it is and says nothing.
- **`find` from place to place.** `find(t, "\n", from) ?? len(t)` is the end of the line in which `from` stands. Behind a place `at` that was found, the next one is sought from `at + len(what)` on in a text and in bytes, or from `at + 1` where parts may overlap, and from `at + 1` in a list. A text has its places in characters and bytes have theirs in bytes, as for `x[i]`. Where the kind of `x` is known when the file is read, `what` has to go with it: a text for a text and bytes for bytes, or the file is refused with `bad_arguments`. For a byte that is written as a number, the hint writes it as bytes, `x"0a"` for `10`. An element that no element of the list can be equal to is the warning `never_equal`, as for `in`.

```text
example find("a=1;b=2", ";") gives 3
example find("a=1;b=2", "=", 4) gives 5
example find("é,é", "é", 1) gives 2
example find("abc", "x") ?? none gives none
example find([[1], []], []) gives 1
```

- **Bytes in the functions of a text.** The function that is given bytes gives bytes, and what stands beside them is bytes too.
  - In `split(b, sep, max?)`, `sep` is bytes and must be given: bytes have no white space, and without it the call fails with `wrong_kind`. `split(b, x"")` gives each byte as bytes of its own.
  - With bytes as `sep` the elements of `join` are bytes too, and so is what it gives: `join(parts, x"")` puts them one after another, and `join([], x"")` is `x""`. Without `sep`, or with a text, bytes among the elements fail with `wrong_kind`, and the message names `x""`.
  - `kind(b)` is `"bytes"`. What goes by equality takes bytes, as `unique` and `group` do. `sort`, `min`, `max`, `replace`, `lines`, `pad`, `strip_prefix`, `re.*`, `int` and `num` take none and fail with `wrong_kind`, and so does `10 in b`, whose `hint` is `x"0a" in b`. `<`, `matches` and `for … in` take none either. To go through bytes there is `bytes.list(b)`, which the `hint` names.
  - A number that does not fit fails with `out_of_range`, and nothing is cut off: an `n` that `size` bytes do not hold, which without `signed` is each number below zero; eight bytes whose highest bit is 1 without `signed`, since the greatest `int` is 2^63 − 1; and a count of bytes that is not from 1 to 8.
  - Any other `order` or `invalid` is `bad_arguments` where it is written, and fails with `bad_input` where it is computed.
  - For a file that is larger than a value may be there are `file.sha256(path)`, which gives lower-case hexadecimal digits, as a release page has them, and `file.hmac_sha256(path, key)`, which gives 32 bytes. Both read the file without holding it.
- **A part of some bytes that has to be there as a whole.** In a binary format the places and the lengths mostly come from the data itself. Where the data is cut off, `slice` gives the few bytes that are left, and `bytes.int` reads them as a number like any other: the result is wrong, and nothing tells of it. `bytes.part` fails there.
  - Where too few bytes are left it fails with `bad_input`, and the message says how many were to be taken, from which place, and how many there are. A `from + count` that no `int` holds is too many as well, and not `out_of_range`.
  - A `from` or a `count` below zero is `bad_arguments` where it is written, and fails with `bad_input` where it is computed. `slice` and `file.bytes` count such a `from` from the end. Here it mostly is a length that came out wrong, and would take another part.
  - With a `count` of 0 it gives `x""` for a `from` from 0 to `len(b)`, and fails with `bad_input` for a greater one.

```text
# A message: the length of its text in two bytes, then the text.
fn message(b: bytes) = utf8.decode(bytes.part(b, 2, bytes.int(bytes.part(b, 0, 2), "big")))

example message(x"0002 6f6b") gives "ok"
example message(x"0002 6f") ?? none gives none
example message(x"00") ?? none gives none
```

- **What is decompressed stays within the limits.** The data says how long the result is, and a few hundred bytes may give tens of millions. A result above the largest value of the place, or above the units that are left, fails with `limit` before more of it is written. `most` says how much the file takes, where that is less. To pass it is a matter of the data, so it fails with `out_of_range`, which an `else` takes. A length that the data declares is no reason to ask for memory.
  - A failure gives nothing of what was read until then.
  - The window of `zstd` is 8 MiB at the most, which is what RFC 9659 allows for data sent over HTTP. A larger one fails with `bad_input`.
  - A `most` below zero is `bad_arguments` where it is written, and fails with `bad_input` where it is computed. With `none` it is as if it was left out.
  - No function compresses. Two versions of a compressor give two results for one content, and what a function gives follows from its arguments alone. Use `proc.read` with the program that compresses.
- A function that is not there is an error when the file is read, `no_function`, with `nearest`. A value followed by a dot and a function, as in `cwd.split("/")`, is that error, with the `hint` `split(cwd, "/")`. A name that other languages have for what is written another way here has that way in its finding. Where a function of this language takes what is given and means the same by it, as for `json.stringify(x)`, `parseInt(t, 16)`, `length(xs)` and `strip(t)`, that is the `fix`, which puts its name there; where it does not, the `hint` has its parameters, as for `JSON.stringify(x, 2)`, whose second argument is no `indent`. For `starts_with`, `ends_with`, `contains`, `map`, `filter`, `push` and others of their kind the `hint` writes the form, with what is given where that is short: `t.startsWith("a")` is `t starts "a"`, `contains(xs, x)` is `x in xs`, `xs.map(x => x + 1)` is `[x + 1 for x in xs]`, and `xs.push(x)` is `xs + [x]`, or `set xs += [x]` among the steps. A function of the file, or a fact of the place, that has such a name is that one.
- A wrong number of arguments, or an argument whose kind is known to be wrong ([The language: kinds known ahead](#the-language-kinds-known-ahead)), is an error when the file is read, `bad_arguments`.
- **CSV as it is read.** A row ends with its line, at `\n` or `\r\n`. `sep` is the one character between two fields, a comma where it is left out. A field that begins with `"` goes on to the `"` that closes it, over the ends of lines as well, and two quotes in it are one; a quote at any other place is a character like others. Empty lines are passed over, and so is a byte order mark at the head of the text. No field is taken for a number or a date: `int(row.size)` says where one is meant. What would lose a field without a word fails with `bad_input`, and the message names the line: for `csv.parse`, a row with more or fewer fields than the first, and a name that the first row has twice; for both, a quote that is not closed, and a character behind the quote that closes a field.
- **CSV as it is written.** Each row is a line that ends with `\n`. Above records stands a row of names. Without `columns` those are the names of the first record, and every other record must have the same, in any order. With `columns` they are the names in that list, in its order, and what a record has beside them is not written. A list of lists has a row of names only where `columns` gives one, and each of its lists must then be as long. `none` is an empty field, and every other value is written as `text(x)` writes it, so a list or a record in a field is `wrong_kind`. A field that is missing, one that has no column where `columns` is left out, and a row without a field fail with `not_there`. A list whose fields are all texts is given again when what was written is read.
- **TOML as it is read.** A table is a record with its fields in the order in which they first stand, an array is a list, an integer an `int` and a float a `num`. A date and time with its distance from UTC is a time. A date, a time, or both without that distance is no moment, so it is a text, with `T` between the two and with the seconds: `time.parse(t + "Z")` reads a date and time as one in UTC. The end of a line inside a text is `\n`, whatever the file has, and a byte order mark at the head is passed over. Tables and arrays may stand 64 deep. What is no TOML fails with `bad_input`, and the message names the line and the column. So do `inf`, `nan` and a number past the range of its kind, for which the language has no value.
- **TOML as it is written.** In each table the fields that stand on a line come first, and the records and the lists of records that it holds follow, each under its header. A list that would make its line longer than 100 characters has one element to a line. A time is written with its distance from UTC, and a duration as its seconds. What is written is TOML 1.0.0 as well. `none` has no form in TOML and fails with `not_there`, and what stands more than 64 deep fails with `limit`. `toml.parse(toml.text(r)) == r` holds for each record that is written and holds no duration. The comments and the layout of a file are no part of its value: `replace` changes one place in the text of a file that a person keeps.
- `shell.calls` is for a rule that lets something through, since it gives a list only when it has understood all of the text. `shell.seen` is for a rule that refuses what it finds.
- `shell.calls` fails on a word that the shell computes: one that holds `$`, a backtick, `*`, `?`, a square or a curly bracket, `<(…)` or `>(…)` outside quotes that keep it, or a `~` at its head or after `=` or `:`. It fails as well on a stream that is led to or from a file (for a here-document and `<<<` see below), on `&`, on round brackets, on a variable that is set before a call, on a word of the shell such as `if`, `!` and `time`, on a comment, on the character 0, and on a text that holds no call. A carriage return outside quotes is a part of its word, as for a shell. `shell.seen` reads one at the end of a line as a blank, and one within a line in both ways.
- `shell.seen` looks into `$(…)`, `${ …; }`, backticks, `<(…)` and `>(…)`. It reads as a command line once more the text after `-c` of a shell, the words of `eval`, the words after the host of `ssh`, the words of `watch` without `-x`, and the word of `trap` that stands before the signals. It takes as a call the command after the options of `sudo`, `doas`, `env`, `nohup`, `nice`, `ionice`, `time`, `command`, `exec`, `builtin`, `xargs`, `stdbuf`, `setsid`, `timeout` and `watch -x`, what `env -S` holds, and what `find` runs after `-exec`, `-execdir`, `-ok` and `-okdir`. The options of those programs are read as `getopt` reads them. Texts that run inside one another are looked into 8 deep. Up to 16 programs such as `sudo`, `env` and `find -exec` may stand before one command, which is no depth. Beyond either the function fails with `limit`: it does not pass over what it has not read.
- **Backticks.** Before a shell reads the text between them, it takes away the backslash before a backtick, a `\`, a `$` and the end of a line, and where the backticks stand directly in double quotes, the one before a `"` too. `shell.seen` does the same, so backticks may stand in backticks.
- **A here-document** is the input of a call, and `shell.seen` takes none of its lines for a call or for a word. It begins on the line after its `<<WORD` or `<<-WORD` and ends at the line that is WORD without its quotes and backslashes and nothing more, where `<<-` first takes the tabs, and no spaces, from the head of the line. What stands behind `<<WORD` on its own line goes on as the command line, and of several on one line each has its lines in turn. A quote among the lines opens nothing. A backslash in WORD quotes as well, as in `<<\EOF`. Inside `$(…)` a line that begins with WORD and has a `)` anywhere behind it is such an end too, as `EOF)`, and the command line goes on directly behind WORD. Where no part of WORD is quoted, the shell runs each `$(…)` and each pair of backticks in the lines, whatever program gets them, so these are looked into; where a part of WORD is quoted, they are text. `<<<` has the one word behind it as its input, and no lines. In arithmetic, `$((1 << 2))`, `((…))` and `a[1<<2]=x`, `<<` begins nothing. Behind a blank in square brackets, as in `$[1 << 2]` and `a[1 << 2]=x`, bash reads arithmetic and other shells a here-document, and `shell.seen` gives the calls of both. Where the line that would end one is missing, a shell takes the rest of the text for its lines, and the writer may have meant another end: what follows is read as those lines and as calls. A rule that refuses should rather see too much.
- **A line that goes on.** A backslash directly before the end of a line joins it to the next, and `shell.calls` and `shell.seen` take both characters away as a shell does: between two words, within a word, within a mark such as `<<` or `$(`, in the WORD of a here-document, and among its lines where no part of WORD is quoted, so that `EO\` with `F` under it is the line EOF. It joins nothing in `'…'`, in a comment and in the lines of a here-document whose WORD is quoted.
- **`$'…'`** is a quote in which a backslash is read: `$'it\'s'` is one word, and leaves no quote open. `shell.seen` gives as the word what bash has there, and does the same with `$"…"`. A shell that does not know the two has another word there, so `shell.calls` fails on them.
- **`${…}`** is one part of its word up to the `}` that closes it, so `echo "${x%'"'}"; git push -f` is two calls. What `$(…)` and its like hold in it is looked into. A quote that opens in it closes in it, also where the `${…}` stands in double quotes itself. There the shells read a `'` behind `-`, `=`, `+` or `?` in two ways, as in `"${x:-it's}"`: in bash it opens a quote, and in POSIX it is a character like another. `shell.seen` gives the calls of both. Where nothing closes the `${`, a shell runs nothing of the text, and what follows is read as if the `${` were two characters like others.
- **The shell's own words.** `{`, `}` and the reserved words of the shell, as `then`, are its own only where a command may begin. Behind the name of a command they are arguments: `git push } -f` is one call with the option `-f`, and `${ echo }; }` ends with the second `}`. A command may stand directly behind them, as in `if [[ -n $x ]] then git push; fi`. The `)` behind the patterns of a `case` closes no other bracket. In bash a `-p` behind `time` is an option of it, and in POSIX an argument of a program `time`. `shell.seen` gives the calls of both.
- **Input that a shell may run.** Where a text has a call of `eval`, `ssh`, `source` or `.` anywhere, or a call with a shell among its words, as `sudo sh` and `docker exec -i web bash`, `shell.seen` reads the lines of each here-document in it, the word behind each `<<<`, and what each `echo` and `printf` writes, as a command line once more. A call that was found already is not given again. The call may get them, as in `bash <<'EOF'`, `cat <<'EOF' | sudo sh` and `eval "$(cat <<'EOF' …)"`, or may run the file into which they were written.
- **What `echo` and `printf` write.** `echo` writes its words with a blank between two of them, without the options before them that are made of `n`, `e` and `E`. Some shells read a backslash in them and some keep it, so a text that has one is read in both ways. `printf` skips `-v VAR` and `--` and puts its words into the places of its format, which it goes through again while there are more words. A backslash is read in the format and in a word for `%b`, and kept in one for `%s`. Where the shell computes the format, each word behind it is read by itself as well, and all of them with a blank between two. So the call of `git` is found in `echo -e 'git\x20push' | bash` and in `printf 'git %s -f\n' push | sh`. Where these texts together are longer than a text may be, the function fails with `limit`.
- **`input`** is what the command line itself writes for the standard input of a call: the lines of a here-document, each with its `\n` and without the tabs that `<<-` takes away, or the word behind `<<<` and a `\n`. Where no part of WORD is quoted, the shell also reads the backslashes in the lines: `\\`, `\$` and `` \` `` become the character behind the backslash, and one at the end of a line joins it to the next. `shell.calls` gives the text after that, which is what the program gets. `input` is `none` where nothing is written. That does not say that the call reads nothing: a pipe, a file or the terminal can still give it input.
- **`shell.calls`** takes a here-document and a `<<<` only where the text says all that the call reads. It fails where the shell would compute a part: an unescaped `$` or backtick in the lines of one where no part of WORD is quoted, and a word behind `<<<` that it would fail on as the word of a call, as `$X`, `~` or `*`; where the line that ends it is missing or is joined from two by a backslash, or WORD itself holds a `$` or a backtick; where one of the characters U+0001 and U+007F, which bash does not always hand over as they are written, stands in WORD, in the lines of one where no part of WORD is quoted, or in the word behind `<<<`; where the call is an `exec`, since every call behind it may read that input too; where one call has two of them, or one with a number before it, as `3<<E`; where the call stands behind a `|`; and where, in a `<<-` of which no part of WORD is quoted, a backslash joins two lines. In the last three the shells differ. Of several inputs, a pipe among them, bash takes the last, and zsh gives the call all of them, one after another. Of a tab behind such a backslash, bash takes it away where nothing stands before it on the line, and zsh leaves it.
- **`shell.seen`** gives what is written: the lines of a here-document with their backslashes, and the word behind `<<<` as it gives the words of a call. What the shell would compute stands in it as `$X` or `$(…)`. Several at one call follow one another in it. The command behind `sudo`, `timeout` and their like has it too. An input that stands at a group or a loop, as in `{ …; } <<'E'`, and one with a number other than 0 are given to no call. `input` stands there also where a `<` behind it leads another stream to the call. A call may read what is written for another: the commands in `sh -c '…'` and in `eval` read the input of the shell, and those behind `exec <<'E'` read that of the `exec`. Theirs is `none`, so a rule that refuses by an input looks at the `input` of every call.

A rule that lets such a line through first has `cotl effects --json -` list what the code would do. The text that is judged is the text that runs: no file stands between the two. The list is no sandbox: what a program that the script starts does is not in it, and a value that is only known in the run stands there as `…`.

```text
# The code of a command line that is one cotl given in itself, and none of any other.
fn inline_code(line) {
  let calls = shell.calls(line) ?? []
  return if len(calls) == 1 and calls[0].words == ["cotl", "run", "-"] then calls[0].input else none
}
```

#### The language: kinds known ahead

The reader follows the kinds of the values through a file, so that a use that cannot go well is told before anything runs.

- **What is known** of a value is the kinds that it may have. A literal has its own kind. An operation and a function of the language give what their tables say. `clamp` gives the kind that its three arguments have in common: an `int` where all three are, and a `num` where one of three numbers is a `num`. Three that cannot have an order with one another are `bad_arguments`. A parameter has the kinds that its type takes, and a parameter of a function that has no type has any. What a function or an action of the file gives has the kinds of its `return`s, and `none` where its steps can end without one. A fact has the kinds of the type that its pack gives it, and what an action of a pack gave has those of its `gives`. A kept value may have any kind, since an earlier form of the file may have written it, and so may a value of which nothing says a kind.
- **A type of a pack** stands for the kinds that are written so in JSON: `string` for a text and a time, for a time alone with the `format` `date-time`, and for bytes alone with the `contentEncoding` `base64`; `integer` for an `int`; `number` for an `int`, a `num` and a duration. The reader takes the type at its word. A host that gives another kind is at fault, and the use fails when it is done. An implementation must use such a type for findings alone, and must not run a file as if the type were proven.
- **Elements and fields.** The elements of a written list have the kinds of what is written, and those of `[VALUE for …]` the kinds of VALUE. `range`, `random.numbers` and `bytes.list` give ints; `split` gives texts for a text and bytes for bytes; `lines`, `keys`, `path.ancestors`, `shell.words` and `shell.options` give texts; `entries`, `group`, `re.all`, `re.places`, `shell.calls` and `shell.seen` give records; the elements of a parameter of type `words` are texts; and `sort`, `reverse`, `unique`, `slice` and `random.order` keep what is known of the list that they are given. The `items` and the `properties` of a type of a pack say the kinds of the elements of its lists and of the fields of its records. Any other element or field may have any kind, and so may each one of a name after a `set` of a place inside it.
- **A declared record is known for certain,** since the language makes it and no host. What `release(x)` gives and a parameter of such a type have the declared fields, each with its type and each there, and the elements of a `[TYPE]` have that type, at any depth. A name carries this as it carries the kinds.
  - **A field that is not declared** is the error `no_field` where a `.` or a name written in square brackets reads it, with `nearest`, and with a `fix` where one name is close. It is one also before a `??`, which would give its other side each time and never tell of the name.
  - **`??` after a field** whose type does not take `none` is the warning `never_none`, where the text writes the name of the field and the record is a name of the run that cannot be `none`: a parameter, or what a `let` or an `as` among steps gave. After `let r = release(x) ?? none` it can, and `r.tag_name ?? "unknown"` is right. A `let` of the file is computed where it is read and may fail there, which the `??` takes, so a field of one is not told of.
  - **A record that is written** where a declaration reads it is held to it field by field, and to the record that its tag names where the declaration names several. One that is missing or of another kind is `bad_arguments`. One that is not declared is the warning `no_field`, since the reading drops it.
  - **What `json.parse` gives** holds no time, no duration and no bytes, at any depth. Where a declaration needs a field of one of these, `release(json.parse(t))` is `bad_arguments`, and the `hint` says how the field is declared and read. A text that is given, as in `release(got)`, is `bad_arguments` as well, with the `hint` `release(json.parse(got))`.
  - **What keeps it.** What a function of the file gives has what its `return`s have. `sort`, `reverse`, `unique`, a `slice` of a list, `min` and `max` give the elements that they are given. A function that makes a record anew, as `without` and `merge` do, gives one of which no field is known, and so does a name with a place inside that a `set` writes.
  - **Where a value may be one of several,** as after `if … then … else`, a `match` or `??`, a field is `no_field` where each record that it may be is a declared one, and none of them has the field. `none` is left out of this, so `(release(x) ?? none).tagname ?? ""` is told. What is read by a declaration that names several records counts as one of them. Of a value that may be one of more than three declared records no field is known, unless one declaration names them all.
- **Bytes.** `x"…"` is bytes. `slice` and `+` give the kind that they are given, and `join` that of its `sep`, which is a text where it is left out.
- **A name carries what is known.** A name that a `let` or an `as` gives has the kinds of what it was given. The name of a `for`, of an `each`, of a list or a record that is made and of `any`, `all`, `count` and `first`, and the parameter of a function in `by=`, have the kinds of an element of the list. The type of a stream in its pack is that of one element, and the name of a `for` over it has those kinds. A name that a `set` writes has, wherever it is read, the kinds of everything that is written to it. The name of an `as` may be `none` as well where the `else` of its step goes on, and is a list where the call has an `each`.
- **What is an error.** A use is an error when the file is read where a value has no kind that is taken there, or where the two sides of an operation have no two kinds that it takes together, as in `"a" < 1`. An argument of a function, a fact, an answer or an action, and a value after `=` in a head, is then `bad_arguments`. So is the value that `text` is given with a `base` where it is no `int`, and with `digits` or `whole` where it is no number, and that `int` is given with a `base` where it is no text. These are `bad_kind`:
  - an operation, a field or an element that is asked of a value, as `xs.length` of a list, and a value in `f"…"`;
  - what a `for` among the steps goes through, which is a list or a stream, and what an `each`, a list or a record that is made, `any`, `all`, `count` and `first` go through, which is a list;
  - the number of `take`, `retry`, `concurrent` and `parallel`, which is an int, and the time of `wait`, of `up to` and of the `wait` of a `retry`, which is a duration;
  - the value of `fail`, which is a text or a record, a key in round brackets, which is a text, and in a `set` each place, and with `+=` the two values.

  The message says the kind, and the line that it is known from where that is another line.
- **An element of a list** is held to the kinds that a parameter takes for the elements of its list. `join` takes every kind there but bytes, a list and a record, and only bytes where its `sep` is bytes; `path.join` takes texts, `sum` numbers, and `csv.text` records and lists. The use is an error, `bad_arguments`, where no element that the list may have is of a kind that is taken, and also where one that it has for certain is not. Those are the elements that are written in it, where the list is written at the use, in a `let` that is its name's only value, on a side of `+`, or in `sort`, `reverse` or `random.order`. What `unique` is given is not among them, since it may leave an element out. So `proc.run cmd` is told before anything runs where `let cmd = ["echo", [1, 2]]` stands before it.
- **`none` is never the reason.** A function and an operation that do not take `none` fail with `not_there` where they are given it, and `??` may stand behind them for just that: `upper(x) ?? "-"` is right where `x` is `none`. So `none` is left out before the kinds are compared, but where it is taken, and a value that can only be `none` is passed. A `none` that is written as the argument of a parameter that does not take it is `bad_arguments`. Of a parameter that may be left out, one thing is told as a warning, below.
- **What is not certain is not reported.** A value that may have a kind that is taken is passed, and fails at the use where it has another. `==`, `!=`, `and`, `or`, `not` and `if` take every kind, so none of them is an error for a kind. Of a comparison with a written value, one thing is told as a warning, below.
- **What stands around a use does not change this.** A use that would fail is an error also behind a test that never holds, and in a step whose `else` would take the failure, as a written argument of a wrong kind is.
- **A parameter that may be left out.** Where the value after `=` in a head is `none`, a caller may leave the argument out, and the parameter is `none` then. That is certain from the text, so it is held against the place that reads the parameter first. Where `none` fails there, each use that leaves the argument out fails when it comes to that place, and this is told as the warning `may_be_none`, at that place and once for the parameter.
  - **`none` fails** where a use that is given it ends with `bad_arguments`, `not_there` or `wrong_kind`. So with `name = none` in the head, `_inner name` is told where `_inner` takes a text, and so are `trim(name)`, `name + "x"`, `f"{name}"` and `for x in name`. An element of a list and a field of a record that are written at the use are held to the type of the parameter as well, as in `proc.run ["git", "tag", name]`. Of a host it is known what the types of its packs say, and no more: `out.print` takes any value by its pack, so `out.print name` is not told.
  - **The first place** is the one that is computed first, in the order of the steps: the condition of an `if` and of a `while` before the block, and a `where` before what stands with it. It is told also where the steps may not come to it, as in the block of an `if` that asks for something else.
  - **Where the first place takes `none`,** nothing is told of the parameter, there or later. Such places are `name != none`, `if name`, `name and …`, `name ?? "-"` and `let n = name`; a parameter that has `= none` itself, that has the type `any`, or that has no type in the head of a function; and an optional argument of a function of the language, which `none` leaves out. The file may have learned there that nothing was given, and what it does about that is not followed.
  - **Nothing is told** where a `??` around the place or the `else` of its step takes the failure.
  - **The hint** says how the file can ask first, `if name != none { … }`, or give a value in its place, `name ?? VALUE`. Where a function or an action of a file is used there, it says first that the parameter of that one may have `= none`. There is no `fix`, since only the author knows which of these is meant.
- **A comparison that never holds.** Where one side of `==`, `!=`, `in` or `not in` is a written value, and by the type of the other side the two can never be equal, that is the warning `never_equal`, at the written value. The pack says that `file.stat(p).kind` is `"file"`, `"dir"` or `"link"`, so `file.stat(p).kind == "folder"` is told.
  - **Bytes.** Where one side is known to be bytes and the other is known to be something else, `==`, `!=`, and `in` or `not in` of a list are `never_equal` too, however the two sides are written. The `hint` says what may be meant: `x"52494646"` or `utf8.encode("RIFF")` for a written text, and `hex.encode(…)` beside a text of hexadecimal digits.
  - **The type** is the one that a pack gives to a fact, to what an action gave, to a field of an event, and to the elements and the fields inside these; the one that a parameter has in its head; and for the function `kind` the names that it can give. A name carries it as it carries the kinds. Nothing is told of a value that has no type or may be anything, of a kept value, and of a name that a `set` writes.
  - **A written value** is a text, a number, with a minus before it or without, a duration, `true`, `false` or `none`.
  - **The two can never be equal** where the type names all its values, by `enum`, by `const` or in the head, and the written one is none of them; and where the type has no kind that could be equal to it, as a number and a text. An `int` and a `num` are equal by their size, so where the type is `integer`, `size == 3.0` is not told and `size == 3.5` is. A `none` is told only where the value is certain to be there: a fact whose type does not take `none`, or a field that its pack lists in `required` and whose type does not take it.
  - **With `in` and `not in`,** where the right side is a list that is written there, each element that is written in it is held against the type by itself: `s.kind in ["dir", "folder"]` is told at `"folder"` alone. Where the right side is another list whose elements have a known type, the written value on the left is held against that. Where the right side may be a text, nothing is told, since `in` then looks for a part of the text.
  - **The finding** names the values or the kinds that the other side can have. Where one of the values is close in its letters, it has `nearest` and a `fix`.
  - **It is a warning and no error.** What a host gives is not held to its pack, and a pack may gain a value later. Such a file is loaded and run as any other.
- **A signature that is compared.** `compared_signature` warns where what comes from `hash.hmac_sha256` or `file.hmac_sha256` stands on either side of `==`, `!=`, `in`, `not in`, `starts` or `ends`: by a name of a `let`, by an encoding, as a part that `slice` or `bytes.part` takes, by `+` or in an `f"…"`. A plain comparison stops at the first difference, and from the time that it took a signature can be guessed byte by byte. The `hint` says how it is compared: with a header that begins with `sha256=`, take that off with `strip_prefix`, read the rest with `hex.decode`, and compare with `hash.same`. What `hash.sha256` gives is left alone: to compare the content of a file with `==` is right. Nothing is told of a comparison in an `example`.

#### The language: steps

- **A call** uses an action with its arguments, each by its name. Where the pack marks one argument of the action as its main one, that argument may be written first, without its name: `notify "done" title="build"`. The main argument of an action of a file is its first parameter. The arguments are checked against the action's parameters when the file is read, as far as their values are written or [their kinds are known](#the-language-kinds-known-ahead), and at use otherwise. What does not fit is `bad_arguments`. The arguments of an action of the file are computed in the order of its parameters, and those of an action of a pack in the order in which they are written.
- **`as NAME`** names what the action gave, for the steps after its own, to the end of its block. In the `else` of its own step the name is not there. It is `none` when the step failed and its `else` went on.
- **A step that fails** ends the run, as failed, with the failure's code. With `else { }` after the step, the steps of that block are done in its place and the run goes on. Inside the block, `failed` is a record with `code`, `message`, `result`, what the action gave if it gave anything, and `final`, whether the same call would fail again. `else pass` goes on and does nothing. A failure with `limit` is taken by no `else`: the run ends with it.
- **`retry N`** after the arguments of a call uses the action again when it fails, up to N more times, with the same arguments, which are computed once. `wait D` after it lets that time pass before each of those uses, and at no other time; D is computed before each of them. When the last use has failed, the step has failed with that failure, and its `else` has its turn. A failure that is final is not tried again: `bad_arguments`, `refused` and `limit` are final, and a host marks those of its own that the same call would meet again. N is a value, as every other bound of a step is: a whole number, 0 or more, computed when the use begins, after its arguments. Another kind of value fails the step with `wrong_kind`, and a number below 0 with `out_of_range`. Each use of an action of a pack counts as a call.
- **`let`** names a value for the steps after it, to the end of its block. **`set`** gives a new value to a name that a `let` or an `as` of these steps gave, or to a kept value of the file. Where both have the name, it is the name of these steps. A kept value that is set stays so for the runs after. The value of a `keep` names no fact and nothing of the file, so that it is one value, which the text says alone, and until a `set` the kept value is that value. A `set` of a kept value counts a unit for each 64 bytes, or part of 64 bytes, of the value's JSON on one line; against what a place keeps for a file, a kept value counts as its name and that JSON.
- **A name that stands before one outside.** `let` and `as` always give a new name. In a block inside, the name that is there already keeps its value, and is what the name means again after the block. In two cases this is nearly always a mistake, and the checker has the warning `shadowed`:
  - Nothing in the block reads or sets the new name, and the one outside is one that `set` could change at this place: of a `let`, an `as` or a `keep`.
  - The condition of a `while` reads the name outside, a block of the loop gives a new one, and no step of the loop sets the one outside. The condition never sees the new value.

  A name that begins with `_` has no such warning. Where `set` may stand in the place of the `let`, the warning has that as its `fix`.
- **`set NAME[KEY] = VALUE`** and **`set NAME.FIELD = VALUE`** give the name a value that differs in that one place, and the place may lie deeper, as in `set a.b[k] = v`. In a record the field is changed, or added at the end where it is not there. In a list the element must be there, or the step fails with `not_there`. No other name changes with it: a value that was given to another name, to a call or into another value before stays as it was. It counts as one operation, and as the elements of the value besides where something else still holds that value. The keys of the places are computed first, in the order of the text, and then the value.
- **`set NAME += VALUE`** is `set NAME = NAME + VALUE`: a number is added to, and a text or a list gets the value at its end, as in `set total += size` and `set done += [name]`. The name may have places after it, as in `set seen[k] += 1`, and a place that is not there fails with `not_there`, as reading it does. No other operator is written so.
- **`if`** does the steps of the first block whose value holds, or those of the last `else`.
- **`match`** does the steps of the first part that fits its value ([The language: one of several records](#the-language-one-of-several-records)).
- **`for`** does its steps for each element of a list, in order. The list is computed once. With `where`, the value is computed when an element's turn comes, and the steps are done for it if the value holds. With `take N`, the `for` ends once its steps have been done for N elements; N is computed once, with the list, and with 0 or less nothing is done. **`break`** ends the `for` it stands in, and the run goes on after it. **`continue`** ends the turn of the `for` it stands in, and the `for` goes on with its next element: the steps that the turn put off are done, and an element that had its turn counts for `take`, however the turn ended.
- **`while VALUE { }`**, at level 3, does its steps for as long as the value holds. The value is computed before each turn, `break` ends the loop, and `continue` ends the turn. At levels 1 and 2 it is `not_here`, with a hint that names `every`, `wait until` and `for`. A `while` whose steps wait and use no action is a warning, `polling`, with a hint that names `wait until` and `retry`.
- **A `for` over a stream.** A fact that its pack marks as a stream gives its elements one at a time, and the whole is never held. It stands only after the `in` of a `for` among the steps of an action or of a rule: the `for` waits for each element, takes it as it comes, and ends when the source does. `where`, `take`, `break` and `continue` are as for a list. Anywhere else such a fact is `not_here`: in a value, in a function of a file, where the hint says to write an action, and in a `defer`.
- **A call for each element.** `NAME ARGUMENTS each X in LIST` uses the action once for each element of the list, which is computed once, with the arguments computed anew for each, where they may read `X`. `where` and `take` are as in a `for`. `as NAME` then names the list of what the uses gave, in the order of the elements, and a `retry` before the `each` is of each use. With `concurrent N` or `parallel N` at most N uses go on at a time, and the next begins, in the order of the list, when one ends. Without either, they follow one another. N is computed once, with the list, and is a whole number of 1 or more: another kind of value fails the step with `wrong_kind`, and a smaller number with `out_of_range`. The `parallel` of the place is of a run: no more uses than that go on at a time, of all its calls for each element together, whichever of the two words they say. A use that waits for such a call inside it, in an action of the file, is not counted, and that call has its turn, so it always has one use going on. With `concurrent`, the uses are of the run: their steps are done one at a time, in turns, and only what the uses wait for goes on at the same time, so a `set` of a kept value is whole before another use goes on. With `parallel`, the uses of an action of the file are apart from the run, as the next point says. When a use fails, no further use begins, those that go on are awaited, and the step fails with the failure of the earliest element that failed, which is the one that would have failed first with the uses one after another. What the other uses had done by then stays done. A use of an action of the file has failed once the deferred steps of that action are done, and until then the next use may begin. A use that ends the run with `stop` is as one that failed in all of this, and where it is the earliest, the run ends as done once those that go on have ended. Once the run has reached its `units` or its `calls`, no further use begins and none is tried again, and those that go on are awaited as after any failure: what an action gives then is given up, a use of an action of the file fails with `limit` where it next goes on, and each does its deferred steps. A list, a `take`, a `concurrent` or a `parallel` that fails is the failure of the step, and its `else` has its turn.
- **Uses apart.** A use of an action of the file by a call with `parallel` is apart from the run and from the other uses: it has of the run its arguments and nothing else, and the run has of it what it gave, or its failure. So a host may do such uses at the same time, on several cores. An action that is used so reaches nothing that is of the run: a kept value, and a fact or an action that its pack marks `of_run`, as the standard input and a started program are in RFC 0018. A call with `parallel` of an action that uses one of these, itself or through the actions, the functions and the `let`s that it reaches, also those of the files that the file uses, is `not_here`, and its `fix` is `concurrent`. For an action of a pack the two words do the same, since the host does such an action whichever is written, and a call with `parallel` of one that is `of_run` is no error. A file gives the same however its host does the uses: the same list, or the failure of the same element, the earliest that failed. What differs is how many of the other uses had begun by then, since a use that computes holds no other back where they are apart. A host need not do uses apart, and some are never done so: where the action reaches one that the host asks another program for, as the source of its events; in an example and in a run that is worked out; in a `defer`, with the actions that a deferred step uses, so that a host which ends the run finds in it what tidies up; once the run has reached a limit or its host has ended it, so that its deferred steps are done in the run; and inside a use that is itself apart. There the uses take turns in the run, as those of `concurrent` do. Where a host does at most M uses apart at a time, each counts toward the place's `parallel` as that number divided by the lesser of it and M, a whole number of 1 or more, and has that many for the calls for each element inside it: so a run with its uses apart never has more going on than its place lets. What a use apart gave counts as what a host hands a run does, as what made it, and a part that the value holds in several places counts once.
- **Uses apart at a place that sets `units` or `calls`.** The run and its uses apart draw on the one amount that the place gives the run: together they count what the same uses count in turns, and pass a limit where those do. For this the uses take turns in the run where the action, or one that it reaches, has a `wait` or a `wait until`, since the units begin anew once a time has passed, and where the `retry` of the call has a `wait`. What a use is given and what it gives counts as what a host hands a run does, also where the uses take turns. What is copied between two threads is not counted; once a run has copied as much as the `units` of its place, its further uses take turns. Two things may differ from uses in turns. Where the run passes a limit, it is which actions of packs were used by then, and never more of them than `calls`. Where a use fails and the run is close to a limit, it is whether the run fails with that failure or with `limit`, since other uses had begun by then.
- **`wait 30s`** lets that time pass. **`wait until VALUE up to 5m`** goes on when the value holds, and fails with `timeout` at the limit. The host works the value out again when a fact or a kept value that it reads changes, and at the limit. A value of `wait until` that fails is the failure of the step, and its `else` has its turn. A `wait` of no time or less lets nothing pass.
- **`defer { }`** puts its steps off until the run leaves the block in which the `defer` stands, and they are done however it leaves: at the block's end, by `break`, `continue`, `return`, `stop` or `fail`, when a step fails, at a limit, and when the host ends the run. Of several in one block the last that was reached is done first, and one that was not reached is not done. The steps read the names of their block as they are by then.
- **In a `defer`** there is no `wait`, no `retry` with a `wait`, no `return`, no `stop`, no other `defer`, and no `break` and no `continue` that would leave it: each is `syntax`. A `for` over a stream is `not_here` there, and so is a use of an action of the file, or of a file that it uses, that has a `wait`, a `wait until`, a `retry` with a `wait`, a `for` over a stream or a `stop`, or that reaches such an action by any chain of actions. So what is put off waits for nothing but its calls.
- **A step that fails in a `defer`,** with no `else`, ends that `defer`. The others are still done, and the run then ends as failed. A run that fails more than once ends with its first failure, but a `limit` stands before any other, since nothing takes it. In an action of the file that a step used, it is that use which has failed once the deferred steps of the action are done, and the `else` of the step has its turn.
- **A `defer` that is the last step of its block** is done at once. The checker warns, `defer_last`, with a hint that names the block outside.
- **When the host ends a run,** for `restart` or for a reason of its own, the run leaves every block it is in, the innermost first, with the deferred steps of each, and ends as stopped. A call that it awaited is awaited no longer, and a run that computes leaves its blocks where its units are counted next. A run that is in the middle of deferred steps tidies up already, and is not cut short there: it does that `defer` to its end first, awaits the call of its deferred step still, and leaves its blocks then. The steps of an action that a deferred step uses are a part of that `defer`, and a deferred step that computes fails with `limit` where its units are counted, which ends its `defer`. Of uses side by side, each is ended so by itself. A deferred step that fails then makes the run end as failed, and so does a failure that no `else` had taken by then: once the host has ended a run, no `else` of a step that was begun before takes one, but for an `else` inside the `defer` that the run does to its end.
- **What `defer` does not promise.** A host that is killed does nothing more. At a place that keeps, a run that waited goes on when the host starts again, with its deferred steps still ahead of it; a run that was in the middle of its steps is lost, and they with it.
- **`return VALUE`** ends the action that it stands in and gives the value: to the step that used the action, or, where the action or a rule began the run, as what the run gives, which for a rule is its answer to the event. **`stop`** ends the whole run as done and gives `none`, in whatever action of the file it stands: the run leaves every block that it is in, with the deferred steps of each. **`fail VALUE`** ends it as failed. With a text, the code is `failed` and the text is the message. With a record, the failure is that record: `code`, a word in lower case, `message`, a text, and `result` and `final` where it has them. The code `limit` is the language's own, and a record with it is `wrong_kind`. So `fail failed` in an `else` passes a failure on as it came. Another kind of value is `wrong_kind`.
- **A `stop` where `return none` was meant.** The checker warns, `stops_caller`, of a `stop` in an `if` or a `match` of an action where no step before that one uses an action, where the action has steps after it, and where a step of the same file that uses the action has other steps than a `stop` after it. A later element of its `each`, and a later turn of a loop that it stands in, are such steps. The hint names `return none`, which ends the action alone. A use in another file is not looked at.
- **An action of a file** has the comment lines directly above it as its description, and the first of them is the line that a list shows. A first line of the file that begins with `#!` is a comment, and no part of a description. Its parameters are those of its head. The type `bytes` takes bytes. The types `text`, `int`, `num`, `bool`, `list` and `record` are `string`, `integer`, `number`, `boolean`, `array` and `object` of JSON Schema; `words` is an `array` whose `items` are a `string`; `duration` is a `number` with the `format` `duration`, and what a host gives for it is its seconds; `time` is a `string` with the `format` `date-time`, and what a host gives for it is a text of RFC 3339; a parameter without a type is a text; a type written as texts with `|` between them is an `enum`; and a parameter with a value after `=` may be left out. A declared record is an `object` with `properties`, with `required`, the fields without a value after `=`, and with the `description` and the `default` of each field; one with `= none` takes `null` beside its type; and `[TYPE]` is an `array` whose `items` are that type. What the declaration names is written out in its place. The first parameter is its main one. It gives what its run gives. The arguments with which a host begins an action are checked as those of a call are, before any step is done: with one that the action does not have, with one that its parameter does not take, or without one that it needs, the run fails with `bad_arguments`. An action whose name begins with `_` is the file's own, as a `fn` is: the steps and the rules of the file use it, and a host neither lists it nor lets anything outside the file use it.
- **At levels 1 and 2 no action reaches itself** through its calls, by any chain of actions. The reader follows the calls, and a chain that closes is an error of each action in it, `cycle`. At level 3 an action or a function may reach itself, and such calls inside one another are held to the limit of [The language: limits](#the-language-limits).

#### The language: a file that uses another

- **`use "PATH" as NAME`** stands at the head of a file, before its other items. The path is that of another file of cotl, taken from the folder of the file that writes it. It may lead above that folder, with `..`.
- **What is taken.** After it, `NAME.` stands before the names that the used file gives: its functions, its declared records and its `let`s in values, as `ver.parse(tag)`, and its actions in steps, as `ver.tag "v2"`. A name of it that begins with `_` is its own and is not taken. Its rules, its kept values and its examples stay its own.
- **The used file is read at the place of the file that uses it,** with its examples computed. An error in it is an error of the file that uses it.
- **`NAME` is this file's name for the other.** A name behind it is looked for in that file alone, and neither at the place nor in the language; one that the file does not give is an error. So `NAME` may be a word that begins names of the place, as `proc` at the place of a script, or functions of the language, as `json`: this file then does not reach those. Where the place or the language has the name that is missing, the `hint` says whose `NAME` is. So neither a pack that gains names nor a language that gains functions breaks a file. Two files must not use one another, by any chain: `cycle`.
- **What a used action does** counts in the run that uses it, and `effects` lists it.
- **`only [ … ]`** after `NAME` says which facts and actions of the place this file reaches through the other: `use "report.cotl" as report only ["file.read", "out.*"]`. Each element is a written text: the name of a fact or of an action, or a beginning with `*` after it. One name of a family may stand alone, as `var.file`, since a used file writes such a name in full. `only []` allows none, and what is taken then computes with its arguments alone. Without `only`, all of the place is allowed.
- **What is held to it** is each name that this file takes behind `NAME`, with everything that it reaches, in the used file and in the files which that one uses. A fact or an action outside the list is `not_here` at the name that is taken. What it reaches includes the values after the `=` of its parameters, whether a use leaves them out or not, and the streams of its loops. The message says which it is and where it stands, and the `hint` gives the list that would allow all that the taken name reaches. What the used file has and this file does not take is not held to it, so a library may gain an action without a change here.
- **It is settled when the file is read,** before any step, since every name is written in the text. It costs a run nothing. Each `use` of a chain holds by its own list, so no file in it allows more than the file that uses it was allowed.
- **An element that fits no fact and no action of the place** is `not_here`, with the nearest names. So is the name of an event: a used file gives no rule, and nothing is reached through it by an event.
- **What it does not do.** A list with an action that starts programs, as `proc.run`, allows whatever such a program does. The work of the used file counts in the run as before, and `only` sets it no limit of its own.

#### The language: a file that says its place

A host knows the place at which it reads a file. A tool that reads a file and starts nothing, as a checker and an editor do, does not, and a file that is read at another place than its own has findings that are none: a file of rules has them at a place without events. So a file may say its place itself.

- **`place NAME`** says that the file is read at the place of that name, and **`place "PATH"`** that it is read at the place of a file, of [Places](#places). The path is taken from the folder of the file that writes it, as the path of a `use` is.
- **`pack "PATH"`** after it names the file of a pack that the reader mounts beside what the place has, and may stand several times. **`lines NAME`** after those names the events that the lines of a source are, for a place whose host takes such a source. `place serve pack "day.json"` is the line of a file of rules for the host of [RFC 0019](0019-cotl-serve-a-host-for-rules.md), with a source that gives the pack of `day.json`.
- **Where it stands.** The line is the first of the file that is neither empty nor a comment. It begins its line, ends on it, and has the line to itself. A file has one at most. Anywhere else it is `syntax`.
- **Who reads it.** A reader takes the names that it has places for: the tool `cotl` has `run` and `serve`, and a host has its own. A name that the reader has no place for is `not_here`, with the names that it has in `nearest`. So is a file that cannot be read, that is no place or no pack, or that is a place with more than the reader may give, at its path. What a place takes beside it, of packs and of lines, is its host's to say, and what it does not take is `not_here` as well: `syntax` is for a line that is not written as the grammar has it.
- **The line and the reader say the same, or the file is not read.** A host does not load a file whose line names another place than the one it reads at, another pack, or other lines: `not_here`, at the line. A tool that is told a place, a pack or lines on its command line does the same with a file that says otherwise. What one of the two says and the other leaves out holds. Where both speak, neither wins: a place can only take away from what a file may do, so the person who names one on a command line means it, and so does the file that was written for another. Two paths say the same where they lead to the same file.
- **A person may still give another place than the line names.** A line that names the own place of a host by its name, as `place run` does for `cotl run` and `place serve` for `cotl serve`, goes with the file of a place that the command line gives that host. The file is then read at the place of the command line. The host takes no place there that has more than its own rule for such a file allows. It may allow higher limits, and mounts no further name for them, so the file gets nothing to use that its line did not ask for. The line of another host's place, and a line that names the file of another place, still say otherwise.
- **Without the line** a file is read as before: by a host at its place, and by a tool where its command line says, or at `run`.
- **A file that is used** is read at the place of the file that uses it, and its own line says nothing there. It says where the file is read when the file itself is the one that is named, as when an editor has it open.

#### The language: rules

- **Events.** A rule names one or more events of its place. The object of the event is the record `event`. A name that is no event there is an error when the file is read, `no_event`. The name of the event that set the rule off is the text `event_name`, so a rule of several events can tell which one came: `if event_name == "door.open"`. It stands beside `event` and is no field of it, since what an event carries may have a field `name`.
- **A field that no event has.** Where each event of a rule names its fields in the pack and none of them names a field that the rule reads of `event`, that is a warning, `event_field`, with `nearest`. It is not one where a single event of the rule has the field, or takes any record: the rule may ask `event_name` first.
- **What an event is asked for.** Where the pack says so, a written value after the event's name says which of its kind is meant: `on clock.at "08:30"`. The host need not offer the others to the rule.
- **Being set off.** When one of its events comes, the host works out the rule's `when`. If it holds, or if the rule has none, the rule is set off, and a run begins.
- **`=> VALUE`** stands in place of the steps. The run is then the computing of that value, and the value is the rule's answer. Such a rule, without a modifier, is of level 1.
- **An answer.** An event takes an answer where its pack says so, with the names of the answers and their parameters. In a rule on that event each of them is a function that gives a record with the answer's name in its field `answer`: `deny("not on main")` is `{answer: "deny", text: "not on main"}`. A rule answers with `=>` or with `return`. `none`, and a run that ends without `return`, is no answer. An answer that the event does not take is an error when the file is read, where it is written, `bad_answer`, and a failure at use otherwise. At use, what the run gave is held to the answers that the events of the rule take, where the run ends, after its deferred steps. A record with a text in its field `answer` must name one of them, with fields that its parameters take, and is `bad_arguments` otherwise. Any other value but `none` is `wrong_kind` where the events take an answer, and goes to no one where they take none.
- **Several rules for one event** are each set off, in the order of the names of their files and of their lines. Where they answer, the host joins the answers as the event's pack says.
- **`held D`** needs a `when`. After the rule is set off, the host waits for that time before the steps, and works the `when` out again when a fact or a kept value that it reads changes. If it stops holding before the time is over, the run ends with nothing done. The same event coming again in that time does not begin the time anew.
- **A `held` that nothing can end.** The checker warns, `held_fixed`, of a rule with `held` whose `when` reads no fact and no kept value: the event stays what it was, so the condition holds to the end, and the rule only waits. The hint asks for what says how it is now, a fact or a kept value, or, where a delay is meant, for a `wait` at the head of the steps and no `held`. The functions and the `let`s that the `when` uses count with what they read, also those of a used file.
- **`every D`** needs a `when`. After the steps are done, the host waits for that time and, if the `when` still holds, does them again, and so on until it does not hold. All of it is one run, and each doing of the steps has the limits of a run anew.
- **`mode`** says what happens when the rule is set off while a run of it goes on or waits. `single`, the default of a rule for events without answers: nothing. `restart`: that run is ended, as stopped, and a new one begins once its deferred steps are done. Of the events that come before that, only the last begins one. `queue N`: the new run waits its turn, and at most N wait, 10 without a number. `parallel N`: the new run begins beside the others, and at most N go on, 10 without a number. Past N, nothing. An event whose pack says that it `gathers` is not passed over so: it waits, joined to the others of its name ([Packs](#packs)).
- **A rule for an event with answers that names no `mode`** has `parallel 64`. Some events are questions: their pack says `answers`, and whoever sets one off waits for what comes. A rule that watches such an event, by itself or beside others, gives each event a run of its own, so an event that comes while a run waits is judged as well. `mode single` says that events are meant to be passed over then, and the ones that were are counted as `busy` in the answer.
- **Not too often.** A rule in the mode `single` whose last step is a `wait` is not set off again before that time has passed.
- **A run that waits,** in `held`, `every`, `wait` or `wait until`, is kept by the host where its place keeps: the rule, the place it has reached, the names and their values, and for a call that waits between two uses, how many it has left. All of it is in terms of the text, and nothing of it in terms of how the host runs a file. The place is the step at which the run waits, by its line and column, with the same for each use of an action of the file that the run is inside, and for each `for` that is open around it, what it goes through and how far it has come. The names are those of the text. With a run the host keeps the hash of its file, and a number for the form in which it wrote the run down. The deferred steps ahead of it follow from the place it has reached, so nothing more is kept for them. When the host starts again the run goes on from there. A run whose file is no longer the same by then, or whose form the host does not read, ends as stopped, and its deferred steps are not done. A time that passed while the host did not run counts as passed. Where the place does not keep, the run ends with the host. A host keeps a run only where the run waits for a time, or for the answer to a call that outlasts the host, and for nothing else, and where the host holds nothing for it that ends with the host, as a program that the run started does: any other run ends with its host.
- **A call that outlasts its host.** A step may wait long for its answer, as one that asks a person does. A host may say of a call, before it begins it, that the call outlasts it, where it can find out later, by a name that the call was given, whether the call was begun and how it ended. At a place that keeps, the run is then kept where it waits for the answer. With it are kept the name of the call, the action and its pack, the arguments, and the units that the run has counted since it last waited for a time, so that it reaches its limits where it would have reached them. When the host starts again, the run waits for that answer and does not ask for the call anew: only a `retry` in the text uses the action again.
  1. The host begins the call once what it keeps of the run is on the disk. Where that cannot be written, the call is not begun, and its step fails with `refused`.
  2. The host notes that it begins the call before it does so, or in one writing with what the call changes. It notes the answer before it hands it to the run.
  3. When it starts again, the host looks the call up by its name, and holds the action and the arguments to what it noted. A call that was not begun is begun, one that goes on is waited for, and an answer that came is handed over. Where the host cannot tell whether the call was done, the step fails with the code `lost`, and the failure is final: no `retry` does the call a second time, and an `else` may ask what became of it.
  4. The host keeps what it noted of a call until what it keeps of the file is on the disk without that call.
  5. One host at a time uses what is kept.

  What is kept is held to the packs as they are when the host starts again. A run whose call has arguments that its action does not take any more ends as one whose file has changed, and so does a run that waits between two uses of such a call. An answer that is not what the action gives by then, by the whole of its type, fails the step with `wrong_kind`, and that failure is final. No run is kept at a call that has `concurrent` or `parallel`, or at one inside it, at a call that a deferred step makes or that stands in a `for` over a stream, nor at any call while the event of its rule still waits for an answer. This does not make a call happen exactly once. The language asks for it once, and what a call did before the host was killed is known to the host and to what it called.
- **Events that came while the host did not run** are not made up for.

#### The language: examples

- `example VALUE gives VALUE` on its own must compute to two equal values. With `given RECORD` after the first value, that value is computed with what the record gives: facts and kept values under their names, written as after a rule or an action. So a function that reads facts has examples too.
- An example that stands directly after a rule or an action, or after such an example of it, and whose first value is a written record with no `given` after it, is an example of that rule or action, and the record is what is given: `event`, the arguments, facts and kept values under their names, and what an action gives under its name, with records for the names that have dots. A name with dots may also be written whole, as a text, which is needed where one name begins another: `{mode: "resize", "mode.enter": none}`. A fact with arguments, and an action, is given a value under its name, for any arguments, or under a call of it, for the calls that fit: see the next item. A fact that is a stream is given a list, and gives its elements in order. A fact that is not given is `none` where its type takes that; the first of the values that its type names, where it names them; and the empty value of its type otherwise, which for a text that is a time is `1970-01-01T00:00:00Z`. A kept value that is not given is that of its `keep`. An `event` that is not given has no fields, and an `event_name` that is not given is the first event that the rule names; one that the rule does not name is `bad_example`. Where the record gives a record under the name of a kept value or of a parameter, and one of its fields makes the name of an action or a fact of the place with it, that is a warning, `hides_action`, whose `hint` writes the name of the action whole: `"machine.ask": {ok: true}`. Any other example at that place is one of a value, as anywhere: `example last_line("") gives "no output"` after an action is an example of the function.
- **A time that is read and not given.** Where an example reads a fact whose type is a time and that it does not give, `cotl check` has the warning `fact_not_given`, which names the fact and says that the time is `1970-01-01T00:00:00Z`. Nearly any other time is later than that, so a condition that is the wrong way round holds as well, and nobody sees it. An example has this once at most for a fact, and what the condition of a rule reads counts. The `hint` is what to write: for an example without a record `given {"clock.now": time.parse("2026-05-01T08:00:00Z")}`, and for one that has a record the field `"clock.now": time.parse("2026-05-01T08:00:00Z")` in it. A host runs the file all the same. Any other fact that is not given has no warning: `none`, an empty text and 0 are often what the author means.
- **What is given for one call.** In the record of an example, in the one behind `given`, and in `--assume`, a name may have arguments in round brackets, as `file.read("a.txt"): "red"` and `proc.read(["git", "status"], folder="sub"): ""`.
  - **They stand as in a use, and any of them may be left out.** Those of a fact stand as those of a function do: first the ones without a name, in the order of its parameters, and behind them the others by their names. A first one that a use must give has no name where it is written. Of an action the main one may stand first without its name, and every other has its name, as all have where the action has no main one. An argument is a written value, the `written` of the syntax, and at least one is written.
  - **What is written is compared.** The value is for each call whose arguments equal the ones that are written, and an argument that is not written is not compared. Where a call leaves out one that is written, the default that the pack declares for it is compared, or `none` where there is none.
  - **One with arguments goes first,** and the name alone is for every other call.
  - **Two may not overlap.** Two with arguments of one name that could be for the same call are an error: those of which no argument that both write differs. The name alone is given once at most, and `{file: {read: "a"}, "file.read": "b"}` gives it twice, which is an error as well. So the order in which they stand says nothing.
  - **A call that none fits ends the work.** Where a name has values for calls only, and a call fits none of them, what is worked out ends there, and says which call it was and which are given. An example is reported as `bad_example`, and a command ends with status 2. No `else`, `??` or `retry` takes this, and no deferred step is done. So a fact that someone took for assumed is not read from the machine.
- **A failure that is given.** In the record of an example, in the one behind `given`, and in `--assume`, `fails` and a failure may stand where a value stands. The fact or the action then fails with it: `example {"proc.read": fails "no repository"} gives […]`.
  - **Each way to write a name may have it:** records inside one another, as `{proc: {read: fails "no repository"}}`, the whole name `"proc.read"`, and a call, as `proc.read(["git", "status"])`. On a command line it is `--assume 'proc.read=fails "no repository"'`.
  - **After `fails` stands what stands after [`fail`](#the-language-steps).** A text is the `message` of the failure. A record has `code`, `message`, `result` and `final`, one of them at least. Where it does not name them, `code` is `"failed"`, `message` is empty, `result` is `none`, and `final` is false, or true for the codes `refused` and `bad_arguments`, as in a failure of the host. Anything else, a record with another field, and `{code: "limit"}` are `bad_example`, for the reasons that an example which must fail has.
  - **A run takes it as a failure that the host tells of.** `else` and `retry` do with it what they do with any, and `??` takes one with the code `not_there` or `bad_input`. Each try fails in the same way and stands in the list after `gives`, and with `final: true` no try follows. That the first try fails and the second one does not cannot be said so.
  - **A fact that is a stream** fails before its first element.
  - **Only a fact and an action can fail.** An `event`, an argument and a kept value cannot, and `fails` at one of these is `bad_example`.
  - **`fails` is a word of the language only there, with a text or a `{` directly behind it.** In `{x: fails}` it is a name, so no file that was read before means anything else.
- The second value says what must follow. A list is the actions that are then used, in order, however the run ends; an empty list when a rule is not set off. An element is the name of an action as a text, or a record with one field, as `{"light.set": {on: true}}`: the field names the action, and its value the arguments that must be as written. An argument that it does not name is not compared, at every depth, and `none` stands for one that the call did not give. What is compared is what the call gave: a default that the pack declares is put in by the host, and is not given. An element that is neither a text nor a record with one field, an action that the place does not mount, an argument that the action does not take, and a value of the field that is no record are `bad_example`, with the nearest name or with the way to write it: for `gives [{"out.print": "hi"}]` the hint is `{"out.print": {text: "hi"}}`. Any other value is what the run gives, its answer or what it returns: a record there need hold only the fields that must be as written, at every depth, and `none` stands for nothing given. In an example of a rule, an answer after `gives` may stand as the rule writes it: `gives deny("not here")` says the same as `gives {answer: "deny", text: "not here"}`.
- In an example no action is used. Each call gives the value that is given for its action, or `none` without one, a time that a rule or a `wait` waits counts as passed, a `when` holds through it, the steps of a rule with `every` are done once, a `wait until` goes on where its value holds with what is given and is at its limit otherwise, and no other run of the rule goes on. A deferred call stands in the list where it is done.
- **An example that must fail.** With `fails` in the place of `gives`, the value, or the run of the rule or the action, must end with the failure that is said: `example half(3) fails "odd"`. After `fails` stands what stands after [`fail`](#the-language-steps):
  - With a text, the code of the failure must be `failed` and its message that text, as `fail "odd"` makes it.
  - With a record, the fields that are written are compared, and no others: `example port("x") fails {code: "bad_input"}`. `code` and `final` must be equal and `message` the same text, and of `result` only what is written is compared, as in what a run gives. For a failure by the language or by a host, write the `code` alone: the text of its message may change.
  - Any other value says no failure and is `bad_example`, with both right ways to write it in the `hint`: one that is neither a text nor a record; an empty record; a record with a field other than `code`, `message`, `result` and `final`, with `nearest` where one of these is close; and a record whose `code` is no word in lower case, whose `message` is no text, or whose `final` is no bool. `{code: "limit"}` is refused as well: how much may be used is a matter of the place, so the same example would hold at one place and not at another. For the same reason a run that ends at a limit is never the failure that an example says.
  - The value after `fails` cannot be left out. A name that is written wrongly makes a value fail too, so an example that says no more than that something fails would hold for ever and check nothing.
  - A rule that is not set off has not failed, also where its condition fails. Which actions were used before the failure is said by another example, with a list after `gives`.
- **What is kept after the run.** An example of a rule or an action may say with `keeps RECORD` what is kept once the run has ended: `example {event: {to: "on"}} gives ["light.set"] keeps {washing: true}`. It stands after the value of `gives` or of `fails`, or by itself.
  - The fields of the record are the names of kept values. One that is not written is not compared. One that is written must be equal to what is kept, as a whole, also where it is a record. This is not as with `gives`.
  - What is compared is what is kept once the deferred steps are done. What a run had set before it failed counts. Where a rule is not set off, it is what the example gives, and for a kept value that the example does not give, that of its `keep`.
  - It is `bad_example` where what stands after `keeps` is no written record, or an empty one; where a field is no kept value of the file, with `nearest` where one is close; and where the example is one of a value.
- An example that does not hold is an error of its file, `bad_example`, which names the action or the rule that it is of, and both values, each with 1,000 bytes at most and `…` for the rest. The two values are compared within the units of an example: values that hold their parts in several places may hold more than can be gone through, and the finding then says that they were not compared. An example with `fails` names the failure that was to come and the one that came, or the value where nothing failed. An example with `keeps` names each kept value that is not as written, with what was to be kept and what was. Where a run was to use other actions, or to keep other values, and failed, the error names that failure and the line of its step as well, with the file of the step where that is another one. Of a rule that was not set off since its condition failed, it names the failure of the condition.

#### The language: limits

| What | Limit | At the limit |
|---|---|---|
| A text, and bytes | 1 MiB | The value fails with `limit`. |
| A list, and the fields of a record | 100,000 | The value fails with `limit`. |
| Values, steps and brackets inside one another | 64 deep | The file is not read: `syntax`. |
| The fields of a declared record, with those of the records that it names, or of which it is one, counted wherever they are named; and types inside one another | 1,000; 64 deep | The file is not read: `syntax`. |
| The records that the declarations with `=` of a file name, counted wherever they are named: their fields, and the texts that the types of these name | 100,000, together | The declaration that passes it has an error with the code `limit`, and the file is not loaded. |
| The records and the written texts that the `match`es of a file go through: for each `match` the records of the declaration by which its value was read, or the texts of the type of its value where one of them has no part, and for each part the texts by which it is told from the others. A text counts one for each 64 bytes, or part of them | 1,000,000, together | The `match` that passes it has an error with the code `limit`, and the file is not loaded. |
| The values after `=` in the declared records of a file, as their types read them | 1,000,000 elements and fields, together | The value that passes it has an error with the code `limit`, and the file is not loaded. |
| A file | 1 MiB | The file is not read: `syntax`. |
| Functions, actions and `let`s of a file inside one another, at every level | 64 deep | The value or the run fails with `limit`. |
| The work of one value, and of one run between two waits | The place's `units`, where it sets them | The value or the run fails with `limit`. |
| The calls of one run: each use of an action of a pack, also each of a `retry`. A use of an action of the file is no call | The place's `calls`, where it sets them | The run fails with `limit`. |
| An example, and a run that is worked out and not done, at a place that sets no `units` or no `calls` | 10,000,000 units; 10,000 calls | It ends there, and the finding or the output says so. |
| The deferred steps of one run | They count in the run's `units` and `calls`, as its other steps do. Once the run has reached one of the two, its deferred steps together have a tenth of the place's `units` and a tenth of its `calls` beside those, each rounded up to a whole one; in an example and in a run that is worked out, a tenth of the numbers of the row above | Past that tenth, the deferred steps that are left are not done, and the run ends as failed: with `limit`, unless it had failed before. |
| The deferred steps of a run that the host ends | A time that the host states | The deferred steps that are left are not done. |
| What a place that keeps holds for one file: its kept values and its runs that wait, counted as they would be written in JSON, with bytes as base64 in quotes | 16 MiB | A `set` of a kept value that would pass it fails with `limit`, and the kept value stays as it was. A run that would pass it by beginning to wait, in `wait`, `wait until`, `held` or `every`, fails with `limit` where it would have waited. A `set` that makes what is kept smaller is never refused. |
| The list of what a file may use, as `cotl effects` gives it | 65,536 uses; 64 MiB as it is written | There is no list of the file, and a finding with the code `limit` stands in its place. The file is loaded, checked and run as any other. |
| The JSON Schemas of a file, as `cotl describe --json` gives them | 16 MiB as they are written, together; 64 levels, with the line that holds one | The `schema` of the name that would pass it is `null`. Past 16 MiB, so is that of each name behind it. |

A unit is one operation, one use of a function, one step begun, one test of a `while`, one element gone through, or each 64 bytes, or part of 64 bytes, of a text or of bytes that an operation or a function goes through or makes. Bytes are counted in another way in five places: a `bytes.part`, and a `slice` of bytes, count one, however long they are, since a reader takes what is left again and again, and with units for its length the whole would count the square of it; a `split` of bytes with `max` counts the bytes that it goes through, up to its last cut, or all of them where there are fewer cuts; `bytes.list(b)` and `split(b, x"")` count one for each element; `hash.sha256` and `hash.hmac_sha256` count four for each block of 64 bytes that SHA-256 goes through, those of the `key` among them, and with no content there is one block at least; and `gzip.decode`, `zlib.decode` and `zstd.decode` count one for each 64 bytes, or part of 64 bytes, that they read, four for as many that they give, and 64 more for each block of compressed data, since a block of a few bytes may ask for a whole set of tables. `find` counts what it goes through: each 64 bytes, or part of 64 bytes, from the place `from` up to the end of what it finds, or up to the end of `x` where it finds nothing, and in a list each element from `from` through the one that it finds, or to the end of the list, with what the comparison of two values counts. What stands before `from` and behind what is found counts nothing, so a file that goes from one place to the next counts the length of the whole about once. Units are counted from the text, and not from how an implementation runs it: the same file, with the same facts and the same results of its actions, counts the same wherever it runs. A list that is given to a parameter of type `words` counts a unit for each element, before the elements are looked at: it counts the same where one of them does not fit. So does the list after `=` where none is given, and so does one with which a host begins an action, beside what that counts as a value that the host hands over. Where a declaration reads a record, that counts a unit for each field that is declared, and where a `[TYPE]` reads a list, one for each element, in both cases before they are looked at. A value of another kind counts none of these. What stands inside counts in the same way when the reading comes to it. A field that is not declared counts nothing. What the reading makes is held to the limits of a record and of a list. A value after `=` in a declaration is held to them as the file is checked, and counts nothing in a run. A fact that is read counts as a function that made what it gives: the texts in it, and the elements and the fields of the lists and the records in it. So does everything else that a host hands a run: the arguments that it begins an action with, what an action gave, the message of a failure and what it carries, and each element of a stream. Each is held to the sizes of values as well. Where a pattern is matched, the units of the text that the match goes through, and one at least, are multiplied by the size of the pattern, which for a pattern with stars is its length. So an empty text counts the size of the pattern once, and so does a match that ends where the text begins. One use of a function counts that once, however many matches it finds. A logarithm, a `math.exp`, a `math.sin`, a `math.cos`, a `math.atan2`, and a `pow` other than of two `int`s with a `power` not below 0 count 100 units each, for their results are worked out to many more places than a `num` has. A `set` that gives a name its own value with something added at the end, `set NAME += VALUE` or `set NAME = NAME + VALUE`, counts what is added, and the rest of the value only where something else still holds it. Something else is another part of the run, or its host. For bytes, a part of more than 64 bytes that shares what it was taken from holds those underlying bytes until it is copied, and adding to such a part counts the rest of it as well. A value that went between a run and its host, in either direction, counts as held by the host, with all that lies in it, until the run changes it: so what a run counts does not turn on whether its host still holds the value. That is so of what a fact, an action or a stream gave and of what each was used with, of what an action began with, of a kept value, and of all that a run holds at a wait where its host may write it down: a run that was made again from what was written counts what one counts that went on. What an action of a file does while a run uses it counts in that run. The work of a run is counted anew after a wait in which time passes: a `wait`, a `wait until` that waited, and the `wait` of a `retry`. One of no time or less begins no new count, and neither does the wait for an element of a stream. At levels 1 and 2 no wait begins a new count while the run goes through a stream, since a stream may have no end and the run would have none either. The limits of a text, of a list, of a file, of functions, actions and `let`s inside one another, and of what a place keeps are defaults: a host may set each of them lower or higher for a place, and must say so in the place. `units`, `calls` and `parallel` are set by the place as well. The other limits of the table are the same at every host. The numbers are provisional until they are measured in cotty.

#### Packs

A pack is a JSON object. It says what a host has, and nothing of how the host does it.

```json
{
  "pack": "guard",
  "version": 1,
  "facts": [
    {"name": "branch", "type": {"type": "string"}, "description": "The branch of the folder the agent works in."}
  ],
  "actions": [
    {"name": "log.add", "description": "Adds a line to the log.", "main": "text", "effect": ["writes"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "tool.use", "description": "An agent is about to use a tool.", "within": 0.05,
     "fields": {"type": "object", "properties": {"tool": {"type": "string"}, "command": {"type": "string"}}},
     "answers": [
       {"name": "deny", "main": "text",
        "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}},
       {"name": "allow"}
     ],
     "combine": ["deny", "allow"]}
  ]
}
```

| Of | Field | Meaning |
|---|---|---|
| A pack | `pack`, `version` | Its name, a word, and a number that the host raises when an entry changes its meaning. |
| | `program` | The command of the program that does the actions of the pack, a list of texts, for a host that starts it, as [`cotl run`](0018-cotl-run-a-host-for-everyday-scripts.md#packs-from-a-program) does. Another host passes it over. |
| A fact | `name`, `description` | As in RFC 0016. A name that ends with `.*` is a family of facts: see below. |
| | `type` | A JSON Schema, draft 2020-12, of its value. |
| | `params` | For a fact with arguments, a JSON Schema of them: an object. |
| | `effect` | See below. |
| | `stream` | With `true`, the fact gives its elements one at a time, to a `for` among steps. |
| | `of_run` | With `true`, the fact is of one run, and no other run can have it. See below. |
| | `of_file` | With `true`, the value of the fact depends on the file that the use is written in, and the host is given the name of that file. Only for a fact without arguments that is no stream. |
| An action | `name`, `description`, `params` | As in RFC 0016. |
| | `main` | The argument that may be written first without its name. |
| | `gives` | A JSON Schema of what it gives. Without it, anything. With `false`, the action always fails: see below. |
| | `effect` | See below. |
| | `of_run` | With `true`, the action is of one run, as the fact above. |
| | `waits` | With `false`, the host does the action at once, and no run waits for it. Without it, a run may wait at a use. See below. |
| An event | `name`, `description`, `fields` | As in RFC 0016; `fields` is a JSON Schema of the object. |
| | `asked_for` | A JSON Schema of the written value that a rule may put after the event's name. Without it, none. |
| | `answers` | The answers it takes, each with `name`, and with `params` and `main` as an action has them. No parameter of an answer is named `answer`: an answer is a record with its name in that field. Without it, the event takes none. |
| | `combine` | How the answers of several rules are joined: `"first"`, the first rule's; or a list of the answers' names, in which the one that stands earliest wins, and among rules that give that one, the first. With a list, a host may join the answers once a rule has given the answer that stands first in it, before the other rules have answered: the first is then the first of the rules that have given it by then. |
| | `within` | The seconds for which the host waits for answers. A run that has not answered by then answers nothing. Without it, the host waits. |
| | `gathers` | The name of one of its `fields`, a list, where the event says what has changed since the last one. Where a run of the rule goes on, what it lists waits for the end of it. See below. |

- **`effect`** is a list of words of the host's that say what a use does or reads outside the file. A checker lists every use of a name that has one. It gives the words no meaning. A parameter of a fact or of an action may have an `effect` too, a field of its schema beside its `type`, for what only a use with that argument does. A use that writes the argument, whatever its value, has the words of the entry and then those of its arguments, in the order of the parameters and each word once. So `cotl effects` lists `proc.run ["make"] to="log.txt"` of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md) with `starts` and `writes`, and `proc.run ["make"]` with `starts` alone. Only a parameter itself has the field: in a schema further inside it is passed over.
- **An action whose pack does not say what it does.** An action does something, so its pack should have an `effect` for it: `[]` where a use does nothing outside the file, as one that only waits. Where the field is not there, nobody knows what a use does, and the list says so: `cotl effects` lists the use with `effect unknown` in the place of the words, also where a parameter has some. A pack whose `program` the host starts is the exception: each of its actions is listed with `starts`, since a use starts that program. `cotl check --pack FILE` without a file of cotl names each such action. A fact only reads, and one whose pack has no `effect` for it is in no list.
- **An action whose `gives` is `false`,** the schema that no value fits, never ends as done: every use of it fails, and the failure is final. An example and a run that is worked out end at such a use, as failed, where no `else` follows it. The use stands in the list of the actions that are used. In an `else` after it, `failed` is there `{code: "failed", message: MESSAGE, final: true}`, where the message is the text of the action's main argument, and empty where it has none or that is no text.
- **`of_run`** marks what a run has and no other run can have, as the one standard input of a script and a program that the run started. No action of the file that a call with `parallel` uses reaches it, by [The language: steps](#the-language-steps).
- **`waits`** as `false` says of an action that the host has done it when the use returns, as one that only prints a line, so that no other run and no other event comes in between. The words of its `effect` say nothing of that. An action that a program does, or the source of the events, is asked for over a pipe: a run may always wait for it, and the field says nothing there.
- **`gathers`** is for an event that comes when things have changed, and lists them in the named field. Where the `mode` of a rule would pass such an event over because of a run that goes on, the event waits, and the later ones of the same name are joined to it. The rule is then set off once, as soon as the `mode` lets it and behind what waited before: the named field has the elements of all, each once and in the order in which they came, and the other fields are those of the last event.
  - Events are joined by their name alone, and not by what a rule asks them for. So no other field of such an event should depend on that.
  - Past the N of `queue N` and of `parallel N`, one event waits for each name, however many come. Until that one has set the rule off, each later event of its name is joined to it and has no run of its own, also where the queue has room again.
  - With `restart`, the elements that the ended run had are joined as well. Where an event of another name ended the run, they wait until no run of the rule goes on, and then have a run of their own. As long as events of another name keep coming before that, they stay waiting.
  - The `when` is worked out for each event as it comes, and one for which it does not hold is not joined. It is not worked out again for the joined one, which may have more elements than a `when` over the field allowed.
  - As many elements wait as a list may have at the place. The host passes over those past that, and says so once for each event that waits.
  - As the events in a `queue`, those that are joined are not kept when the host ends.
  - An event that takes answers cannot have the field, since each of its askers waits for an answer of its own.
- **A family of facts** is an entry whose name ends with `.*`, as `var.*`. It is every name that has one word in place of the `*`: a file reads `var.file` or `var.in_editor`, and the host is asked for the name as the file writes it. What the entry says holds of each of them, so they have one type. The `*` is the last word of the name and stands after one word or more, and only a fact is a family. A fact of the words before the `*`, as `var` beside `var.*`, is a fact of its own.
- A schema that names its values with `enum` or `const` and writes no `type` has the types of those values: a fact of `{"enum": ["linux", "macos"]}` is a text, and never `none`.
- **An object that names no fields.** An object whose schema has no `properties`, or empty ones, and no `additionalProperties` is any record where it is the type of a value: of a fact, an argument, an element, a field, what an action gives, and the `fields` of an event. As the `params` of a fact, an action or an answer it says that there are no arguments. An object that names `properties` takes no other field unless it has an `additionalProperties` that is not `false`, and one with `additionalProperties` as `false` takes none but those. A checker and a host hold a record to its type alike.
- **What is read of a schema** is `type`, `properties`, `required`, `additionalProperties`, `items`, `enum`, `const`, `anyOf`, `oneOf`, `minimum`, `maximum`, `minItems`, `maxItems`, `format` and `description`, and of a parameter also `effect`, which is no word of JSON Schema. Of an alternative in `anyOf` or `oneOf` only the `type` is read.
- **A bound.** `minimum` and `maximum` are the least and the greatest number that is taken, and `minItems` and `maxItems` the least and the greatest count of the elements of a list; what stands in a bound is taken itself. A bound is held where the type is: a written value outside it is `bad_arguments` when the file is read, and a computed one fails with `bad_arguments` at the use. An `int` and a `num` are compared by their value, exactly, and a `duration` by its seconds. A bound says nothing of a value of another type: where a parameter takes an `integer` or a `string`, its `minimum` holds the number alone. A pack is not read where `minimum` or `maximum` is no number, where `minItems` or `maxItems` is no whole number from 0, and where the least is above the greatest.
- **An address.** A parameter that is a string with `"format": "uri"` is an address, which the `hosts` of a place bound. Without `hosts` one that is written wrong has the warning `bad_uri` ([Places](#places)).
- **A word that is not held.** Any other word of a schema is passed over, and a value that it forbids is handed to the host, which holds its arguments to it itself. So that nobody takes such a word for held, `cotl check --pack FILE` without a file of cotl lists each of them with its place in the pack, as `exclusiveMinimum`, `multipleOf`, `minLength`, `pattern`, `uniqueItems`, `not` or `$ref`, a `format` that the language does not know, a schema as `additionalProperties`, every word beside the `type` of an alternative, and a word in whose place another is read: `anyOf` or `oneOf` beside `type`, `oneOf` beside `anyOf`, and `const` beside `enum`. `title`, `default`, `examples`, `deprecated`, `readOnly`, `writeOnly`, `$comment`, `$schema`, `$id` and a name that begins with `x-` forbid nothing, and are not listed. The check of a file of cotl says nothing of such words: the person who wrote the file did not write the pack.
- A reader ignores a field it does not know: a pack may say what only its host or a later version reads. So that its author sees a name that is written wrongly, `cotl check --pack FILE` without a file of cotl lists each field that is not read of the pack, a fact, an action, an event and an answer, with its place, and with the name that was probably meant, where there is one. A name that begins with `x-`, `$schema` and `$comment` are not listed.
- The names of two packs that a place mounts must not meet. A pack's name is not part of the names in it. A family has each of its names: no other fact of its pack has one of them, and a name of another pack that is one of them meets it.
- An answer and a fact with arguments that one place mounts must not have the same name. A host should give neither the name of a function of the language, and should have no family with arguments that holds one, as `json.*` would: the host's name comes first, and the files of that place lose the function.

#### Places

A place is a JSON object:

```json
{"place": "guard", "level": 1, "packs": ["guard"], "only": ["branch", "tool.use"], "units": 10000}
```

| Field | Meaning |
|---|---|
| `place` | Its name, a word. |
| `level` | 1, 2 or 3. |
| `packs` | The packs that are mounted, by name. The functions are always there. |
| `only` | The names of those packs that are mounted, each a name or a beginning with `*` after it, as `pane.*`. Without it, all. A family of facts is mounted whole: `var.*` mounts it with every other name that begins with `var.`, and a shorter beginning does so as well. A name of `only` that is one name of a family, as `var.file`, and fits nothing that is mounted, is refused. |
| `keeps` | Whether the place takes `keep`, and keeps the runs that wait for when the host starts again. |
| `waits` | Whether a run of the place may wait for a time or for a change. Without it, it may. |
| `hosts` | The hosts that may be reached, each a text. A parameter that a pack declares with `"format": "uri"` takes the addresses of these alone. Without it, those of any host. See below. |
| `units`, `calls` | The limits of work of [The language: limits](#the-language-limits). A place of level 3 may leave either out, and then has no such limit. |
| `parallel` | The most uses of calls for each element that go on at a time in a run, with `concurrent` and with `parallel` together. Without it, 1: the uses follow one another. |
| `limits` | The limits of a text, of a file, of a list, and of functions, actions and `let`s inside one another, where the place sets them otherwise than the defaults, lower or higher: an object with any of `text` and `file`, in bytes, `list` and `depth`. It may also have `kept`, in bytes, for what a place that keeps holds for one file. |

- **Level 1** takes a value. Of a file it takes `let`, `fn`, `example`, and the rules that have `=>` and no modifier. Anything else is an error when the file is read, `not_here`.
- **Level 2** takes steps as well: everything but what is of level 3.
- **Level 3** takes everything: `while`, and a function or an action that reaches itself. At a level below, each of the two is an error when the file is read: `not_here` for the first, and `cycle` for the second.
- A place that mounts no event takes no rule, and a place that does not keep takes no `keep`. Each is `not_here` there, whatever it names.
- **A place whose runs do not wait.** With `"waits": false`, `wait`, `wait until`, the modifiers `held` and `every` of a rule, and the `wait` of a `retry` are `not_here` when the file is read, and so they are in the files that it uses. A `retry` without `wait` tries again at once, and stays. A run then asks its host for no time. It still stops at an action of a pack until the host answers, and is kept meanwhile where the place keeps. This is for a host whose runs have no time to wait, as a game or a filter. It is another thing than the `"waits": false` of an action of a pack, which says that no run waits for that action ([Packs](#packs)).
- **The hosts that may be reached.** Where a place has `hosts`, a parameter that a pack declares with `"format": "uri"` takes only an address whose host is in the list; of a parameter that is a list, each element with that format is held to it. Without `hosts` there is the warning below and nothing else.
  - **An entry** is the name of a host or its IP address, and may have a port: `"api.example.com"`, `"127.0.0.1:11434"`, `"[::1]:8080"`. Without a port it takes the default port of the scheme alone, 80 for `http` and 443 for `https`, and `"127.0.0.1:*"` takes any. A port is a decimal number from 1 to 65535, in an address as well. `"*.example.com"` takes the names below that domain, at any depth, and not `example.com` itself: where both are meant, both are written. `*` stands nowhere else. A place with an entry of another form is not read.
  - **An address** begins with `http://` or `https://`. Capital and small letters are the same in the scheme and in the host. The name of a host has the ASCII letters, digits, `-`, `.` and `_`, and does not end with `.`. In square brackets stands an IPv6 address and nothing else: no `%` with a zone behind it. Capital and small hexadecimal digits are the same there. An address is not taken where `user@` stands before the host, or where it has a backslash, white space, a control character or a character outside ASCII: programs read different hosts out of these. The texts are compared. No name is looked up, and no address is worked out: `127.1` and `127.0.0.1` are two hosts.
  - **A host that is known is held to the list as the file is read.** Of a written text that is the whole address. Of one that is put together it is so where the host, with its port where one is written, and the `/`, `?` or `#` behind it stand before the first part that is computed, as in `f"https://api.example.com/repos/{repo}"` and `f"http://127.0.0.1:11434/api/{name}"`. A host that is not in the list is `not_here`, with the entries of `hosts` in the `hint`, and an address that is not taken is `bad_arguments`. The host of `f"https://api.example.com{path}"` is not known then: it may be `api.example.com.example.net`. The argument alone is looked at: an address that begins with what a `let` holds is held to the list in the run.
  - **Every other is held to it in the run,** before the host of the file begins the action or reads the fact. The use fails with `refused` where the host is not in the list, and its message names the host and nothing else of the address. It fails with `bad_arguments` where the address is not taken.
  - **The warning `bad_uri` where there is no `hosts`.** The checker has it for a written address that does not begin with `SCHEME:`, as `"api.example.com/a"`, for one with a port behind that colon, as `"localhost:8080/a"`, and for one that begins with `http://` or `https://` and is not taken. The `hint` says what is missing or too much. Of an address that is put together it goes by what is known before the first part that is computed. An address of another scheme has no warning: a pack may take one as `s3://`. The file is read as before.
  - **`hosts` bounds the addresses that go through such a parameter, and nothing else.** A host that goes on to another address while it does an action, as by a redirect, holds each of them to the same rule. Where a program goes that an action starts is not bounded. So a place that is to bound the network gives no action that starts any program.
- A name of a pack that the place does not mount is `not_here`, with the place's name.
- A host may refuse a use of a fact or of an action by its arguments. The use then fails with `refused`.

#### The standard packs

| Pack | Name | Is | Gives |
|---|---|---|---|
| `clock` | `clock.now` | A fact | The time now. |
| | `clock.at` | An event, asked for a time of day as `"08:30"` | Set off at that time of each day, with the field `time`. |
| | `clock.tick` | An event, asked for a duration | Set off each time that duration has passed, with the field `time`. |
| `env` | `env(name)` | A fact, with the effect `reads` | A variable of the host's environment, or `none`. |
| | `env.names` | A fact, with the effect `reads` | The names of the variables of the host's environment, in the order that `sort` gives, and none of their values. |
| `file` | `file.exists(path)` | A fact, with the effect `reads` | Whether a file or a folder is there. |
| | `file.read(path, invalid?)` | A fact, with the effect `reads` | The text of a file, up to the limit of a text. |
| | `file.list(path)` | A fact, with the effect `reads` | The names in a folder, in the order that `sort` gives. |

- A host mounts each of them or not. A host may give `file` a folder to stay within, or `env` a list of names; a use outside them fails with `refused`. `env.names` then gives the names of that list alone.
- `env.names` leaves out a name that is not UTF-8. A value is read by its name, `env("HOME")`, so `cotl effects` still lists which variables a file reads.
- `file.read` fails with `not_there` where no file is there, with `bad_input` where the file is not UTF-8, and with `limit` past the limit of a text. `file.list` fails with `not_there` where no folder is there. What the system does not let a fact read fails with `refused`.
- With `invalid="replace"`, `file.read` gives U+FFFD where the file is no UTF-8: one for a character that was begun and not completed, and one for each other byte. The limit of a text is of the text with what was put in. `invalid="fail"` is as without it.
- An event of the clock whose time passed while the host did not run is not made up for.
- Version 0 has no standard pack that starts a program, writes a file or reaches the network. A host that does such things gives actions of its own for them, as cotty's `command.run`.

#### What a host does

A host of cotl must:

1. read the files of a place by this specification, and load a file only if it has no error;
2. give each fact it mounts a value or a failure, do each action and give what it gave or a failure with a code and a message, marked final where the same call would fail again, and offer each event with its fields;
3. where it takes level 2, keep the time of `held`, `every` and `wait`, unless the place has `"waits": false`, and, at a place that keeps, keep the runs that wait and the kept values where it will find them when it starts again;
4. hold every value and every run to the limits, and give a failure with the code `limit` for those alone;
5. take the answers of the rules of an event, join them as the pack says, and act on what is left;
6. keep, for the person to see, each condition that failed and how each run ended;
7. where it ends a run, do the run's deferred steps first, within a time that it states;
8. where it does the uses of a call with `parallel` apart, do each as a run of its own at the same place, with the same files and with nothing of the run that asked but the arguments, give that run what the use gave or its failure, and end each when it ends the run. At a place that sets `units` or `calls` such a run draws on what the run that asked has left, and gets no amount of its own.

A host that begins actions by their heads, as RFC 0018 does from the words of a command line, may give the checker its rule for a head. An action of the file that the host could not begin is then the warning `unfit_head`, or an error of that code where the host says so. It says of the parameter why.

#### A call that is done at once

Where a run comes to an action of a pack, it hands the call to its host and stops until the host answers. A host may also do the call at once. Before the run stops, it asks the host in place: a host that gives the result or a failure there lets the run go on at once, and for one that says "later" the run stops as before. A host in Rust is asked through `Facts::act`, whose default is to say "later", so a host that is written already stays as it is.

- **Each call is asked for,** each try of a `retry`, each element of an `each` and a call in a `defer` among them, and no pack has to say so. An action may be done at once this time and later the next time, as where a result is given at once only if it is in a cache.
- **Whether a call is done at once does not change what a file means.** All of this is as it is for a run that stops:
  - the arguments are held to the pack first, and a call that does not fit fails with `bad_arguments` without the host being asked;
  - the call counts toward `calls` before the host is asked, and does not count again where the host says "later";
  - parts of bytes among the arguments are copied and counted by the rule for bytes that leave a run, each once;
  - the result counts units by its size and is held to the limits of a value, and a failure that the host gives is taken by `else` and `retry` as any other;
  - the result is not held to `gives`, except for the one call that a run was waiting for when it was made again after a restart;
  - a call in a `defer` uses what the run has left, and after a limit was reached the tenth that deferred steps have beside it.
- **Among uses that go on side by side,** the order of calls depends on when the answers come. One whose call is done at once goes on before the others get their turn.
- **A call that is done at once does not give control back.** A run may make many of them without stopping. A host that has other work says "later" once in so many calls, or sets a limit of units at the place.
- **A host that records, makes a dry run or has each call approved** always says "later", or writes the call down where it is asked. What is recorded is the same either way.

#### The C interface

`cotl.h` lets a program in C, or in another language that can call a C function, have cotl inside it. It converts the interfaces of `cotl-core` and `cotl-rules` and does nothing else: what a file means, what the checker finds, the units and the limits are those of this specification, as with any other host. The header lists the functions. Here stands what all of them keep to.

**Objects.**

| Type | What it is |
|---|---|
| `cotl_host` | A place with its packs, the functions that were registered and the time zone |
| `cotl_file` | A file that was loaded, with those that it takes by `use` |
| `cotl_run` | A run |
| `cotl_rules` | Files of rules and their runs |
| `cotl_stop` | A word that stops what is going on |
| `cotl_value` | A value |

What the first five hold is not public. A file, a run and rules each keep what they need, and may be freed in any order. The `cotl_host` is freed last: while a file, a run or rules use it, `cotl_host_free` gives `COTL_MISUSE` and frees nothing.

**Values.**

```c
typedef struct cotl_value {
    uint32_t kind;
    uint32_t _internal;  /* for the library: whether what is held is owned or lent */
    union {
        int64_t i;       /* bool, 0 or 1; int; duration and time, in microseconds */
        double n;        /* num */
        uint64_t _held;  /* text, bytes, list, record */
    };
} cotl_value;
```

- The structure has 16 bytes on every system, with no padding, and does not change within 0.2.x. A structure of zeros is `none`.
- `none`, `bool`, `int`, `num`, `duration` and `time` stand in the structure itself: no call is needed to make or read one, and none has to be freed. What a `text`, `bytes`, a `list` or a `record` holds is held by the library, and is made and read by functions alone.
- A copy of the structure is no copy of what the library holds: both are the same value, which is freed once. `cotl_clone` gives a second one.
- Each exported function takes the structure by a pointer. What gives one directly, as `cotl_int(3)` does, is a `static inline` function of the header, since languages do not agree on how a structure is passed by value.
- **Each value from the host is checked.** An unknown kind, a `num` that is NaN or infinite, a `bool` that is neither 0 nor 1, a `time` outside the years 0000 to 9999 and a text that is not UTF-8 are wrong uses, and do not reach a run. `-0.0` is read as `0.0`.
- `cotl_equals` compares two values in 10,000,000 units at most, and fails with `limit` beyond that. A value may hold one list in many places: it is small in memory, and going through it may take longer than anyone waits.

**Ownership** has two rules:

1. What goes through a pointer to `const` is lent, from the host to the library and from the library to the host. Who is lent it does not free it, and does not use it after its time: the arguments of a registered function are there until that function returns, and a pointer that a function gives is good until the object it belongs to is changed or freed.
2. What is written through `out` belongs to who gets it, and is given back with `cotl_drop`. What a function of the host writes there belongs to the library.

- A function neither reads nor frees what stood in `out` before. Where the result is not wanted, `out` may be `NULL`.
- `cotl_drop` leaves the structure as zeros, so a second call on the same structure does nothing.
- A lent value cannot be handed over as an owned one. `*out = args[0];` is that mistake where `args[0]` is a text. The library sees it by `_internal`, and `cotl_clone(&args[0], out)` is what to write. The six kinds that stand in the structure itself may be assigned so.
- The library cannot tell an old copy of something that was freed, and what using one does is undefined.

**What a function gives** is one of these numbers, and each means the same everywhere. Functions that only look something up are apart: they give a length, a line, a number, or whether something is so.

| Number | Meaning | What `out` has |
|---|---|---|
| `COTL_DONE` | Done; of a run, that it has ended | The result |
| `COTL_FAILED` | A value or a run has failed | The failure, as the `failure` of `cotl try --json`, with `final`, and with `result` where there is one |
| `COTL_FINDINGS` | A file has errors | The list of findings, each as the `finding` of `cotl check --json` |
| `COTL_MISUSE` | A wrong use | A record with `code` and `message`, where there is `out` |
| `COTL_FAULT` | A defect of the library | The same, where there is `out` |
| `COTL_LATER` | From a function of the host: the result comes later | |
| `COTL_STOPPED` | The host ended the run, and its deferred steps are done | |
| `COTL_NEEDS_…` | What the run needs of its host before it goes on | |

The library keeps no global "last error", and leaves no function by a jump.

**Registered functions.** A host registers functions for the facts and the actions of its place:

```c
typedef struct cotl_call {
    void *user;     /* what was handed over with this computation or step of a run */
    void *fn_user;  /* what was handed over when this function was registered */
} cotl_call;

typedef int (*cotl_fn)(const cotl_call *call, const cotl_value *args, size_t count,
                       cotl_value *out);

static int hp_add(const cotl_call *call, const cotl_value *args, size_t count,
                  cotl_value *out) {
    game *g = call->user;
    if (args[0].i > 100) {
        return cotl_failure("too_much", 8, "at most 100 at a time", 21, 1, out);
    }
    g->hp += args[0].i;
    *out = cotl_int(g->hp);
    return COTL_DONE;
}
```

- **`fn_user`** lets one C function serve many names. Some languages cannot make a pointer to a C function at run time. A binding for such a language registers the same function for every name and tells them apart by `fn_user`, which may hold a pointer or a number.
- **More stands behind the two fields of a `cotl_call`** that is not public, so only the pointer that was handed over can be used, and no copy. `cotl_call_name`, `cotl_call_file`, `cotl_call_line`, `cotl_call_rule`, `cotl_call_run` and `cotl_call_deferred` give the name that is used, the file and the line that use it, the numbers of the rule and of the run, and whether a deferred step makes the call; what there is not is `NULL` or 0. A fact that its pack gives with `of_file` has its file from `cotl_call_file`.
- **`args` has one value for each parameter that the pack declares,** in the same order, and `count` is always the number of those. A parameter that was left out is `none`. The library does not put a `default` of the schema there, as `Facts::fact` and a recording do not. Where a parameter takes `none`, `cotl_call_given` tells one that was left out from a `none` that was written.
- **An argument that the pack does not declare but allows by `additionalProperties`** is not in `args`. `cotl_call_named` gives a record of all the arguments that the file wrote, the one that a host gets for a run that stops.
- **The function gives** `COTL_DONE`, `COTL_FAILED` or `COTL_LATER`, as [A call that is done at once](#a-call-that-is-done-at-once) says. With `COTL_LATER` nothing may stand in `out`. A fact has its value at once, and cannot give `COTL_LATER`.
- An action with no function is always "later". `cotl_host_ready` names a fact that has none, unless it gives a stream. A family of facts is registered as `var.*`, and `cotl_call_name` gives the name that is asked for.
- For a place with `keeps` a host registers two more functions, which read and keep the kept values. The library holds the file to the `kept` of the place: a `set` that would pass it fails with `limit`, and the host is not called. A host that could not keep a value gives `COTL_FAILED` with the failure. The kept values of rules are part of their state, and do not come to these functions.

**Loading and computing.** `cotl_file_load` reads and checks a file, and a function of the host gives the files that it takes by `use`. Loading does not compute the examples of a file. `cotl_file_examples` does, and a host calls it before it takes a file into use. `cotl_file_effects` gives the list of `cotl effects --json`, in which an action with `"effect": []` does not stand. `cotl_file_compute` computes a `let` of the file.

**Going on with a run.** `cotl_run_go` does steps until the run has ended or needs the host to do something:

```c
int is = cotl_run_go(run, g, 0, COTL_NOTHING, NULL, &out);
while (is == COTL_NEEDS_CALL) {
    cotl_value answer = cotl_none();
    int how = slow_work(g, cotl_need_name(run, NULL), cotl_need_args(run, NULL), &answer);
    is = cotl_run_go(run, g, cotl_need_id(run), how, &answer, &out);
    cotl_drop(&answer);
}
```

This example waits for each action. A host may as well go back to its own loop, and call `cotl_run_go` once it has the result.

| What the run needs | What the host answers |
|---|---|
| `COTL_NEEDS_CALL`, an action to be done | `COTL_GAVE` with the result, or `COTL_FAILED` with the failure |
| `COTL_NEEDS_WAIT`, a time to pass | `COTL_GO` |
| `COTL_NEEDS_UNTIL`, a fact to change, within a time | `COTL_GO`, or `COTL_AT_LIMIT` when the time is over |
| `COTL_NEEDS_NEXT`, the next element of a stream | `COTL_GAVE` with the element, `COTL_ENDED`, or `COTL_FAILED` |
| `COTL_NEEDS_CLOSE`, a stream to be let go | `COTL_GO` |
| `COTL_NEEDS_ANSWERS`: all that was asked before waits for its answer | The answer to any of them |

- Each request has a number, which comes back with the answer. `COTL_NOTHING` is no answer: it begins a run, or lets other elements of the same call make their requests.
- `cotl_need_…` reads the request that stands now, until the next `cotl_run_go`. Its arguments are those that a registered function gets.
- Any request but `COTL_NEEDS_CLOSE` may be refused with `COTL_FAILED`. A host without a clock refuses a wait so. Units are counted anew after a wait, so `while true { wait 1s }` is not ended by a limit of units.
- `cotl_run_end` ends the run and does its deferred steps first, which may need the host as well. `cotl_run_free` frees it at once and does no step.
- With a `cotl_stop` another thread can stop what is being computed. The host makes one and hands it to a run, to rules or to a computation. After `cotl_stop_set`, what is being computed fails with `limit`, which no `else` takes, and the deferred steps are done. Each handle and each object that uses the word has a hold of its own and is freed in any order, so that stopping and freeing never race.
- No later version adds a kind of request within 0.2.x.

**Saving a run.** `cotl_run_save` writes a run that waits as a text, and `cotl_run_resume` makes the run again from it. The text is kept as it is, and nothing but the library reads it.

- After that, `cotl_need_…` gives at once the request that the run waits for. Its number is read anew. The run does not make the call a second time.
- The text has a hash of the file and of the files that it uses. Where one of them has changed, no run is made, and the function gives `COTL_FAILED`.
- A later version reads what any version before it saved, as with the state folder of `cotl serve`.
- A run cannot be saved while it reads a stream, while it makes a call with `concurrent` or `parallel`, or while it waits for a call of a deferred step. `cotl_run_save` then gives `COTL_FAILED` and says why.

**Rules.** `cotl_rules` does rules as [Rules](#the-language-rules) says. The host tells it of events, results, changed facts and the time that has passed, and then takes what is to be done, one thing after another and in order, with `cotl_rules_next`. Each is a record whose `kind` says what it is. What the protocol of `cotl serve` has as well has the same kind and the same fields here. Registered functions serve rules too: only an action that is done later comes as a `call`.

- `cotl_rules_list` gives each rule with its number, its head, the events that it names and what it asks of them, as the `"ctrl+s"` of `on key "ctrl+s"`. The host watches for those. Which rules an event fits is the host's to say, and it names them by their numbers in `rules` when it tells of the event. Without that the event is for every rule that names it.
- A host may give an event an `id`. The answer and the runs that the event sets off bring it back, and `cotl_rules_cancel` says by it which answer is not needed any more. Where someone waits for the answer, the event says `awaited`.
- The state is given as bytes, for each file, and handed back when the rules are made again. A host that could not keep it says so with `cotl_rules_not_kept`: a call that was waiting for it is taken back, its step fails with `refused`, and the state is given once more.

**Threads and calls back into the library.**

- After `cotl_host_ready` a `cotl_host` does not change, and any number of threads may use it at once, so its functions may be called at once as well. A file, a run and rules are used on the thread that made them, and give `COTL_MISUSE` on another. A `cotl_stop` may be used on any thread. A single value does not know its thread, and the library cannot see that mistake: what goes to another thread is written as JSON first.
- While it is called, a registered function may use other files, runs and values. It may not go on with the run that calls it, nor end, save or free that run, nor use the rules that call it. Such a call gives `COTL_MISUSE`, and the run that is going on is not touched by it.
- Computations and runs that registered functions begin on one thread stand within one another 16 deep at most. One more fails with `limit`.

**Wrong uses and defects of the library.**

- Where the library sees a wrong use, it gives `COTL_MISUSE` and does nothing else. Where a registered function gives a number or a value that it may not give, the function that went on with the run gives `COTL_MISUSE`, and that run can only be freed: taken for an ordinary failure, the mistake of the host would be hidden by an `else` of the file.
- Each function of the library catches a panic inside it and gives `COTL_FAULT`. The object that it was about can then only be freed, and the rest of the host goes on.
- A registered function throws no C++ exception, and is not left by `longjmp`.

**What a file may do** is bounded by its place. Registering a function gives a file no more names. The C interface is no sandbox: what a registered function does is its host's responsibility.

**What is delivered, and what stays.**

- Each release has an archive for Linux on x86_64 and on aarch64, for macOS on both processors and for Windows on x86_64 with MSVC, with `cotl.h`, the shared and the static library, the licenses and, except on Windows, `cotl.pc`. For another system the crate `cotl-c` is built from its source.
- The shared library is `libcotl.so.0.2` on Linux and `libcotl.0.2.dylib` on macOS. On Windows it is `cotl.dll` with the import library `cotl.dll.lib`, and the static library is `cotl_static.lib`; a program that uses the static one defines `COTL_STATIC`.
- Within 0.2.x functions and numbers are added, and none that is there changes, nor does a structure. A program that was compiled with 0.2.4 runs with the shared library of any later 0.2.x. `cotl_version` gives the version that is used.
- The header is for C11 and later and for C++11 and later. It has no bit field and no function with a variable number of arguments, everything can be done without a macro, and each text has its length and needs no zero at its end, so the tools of other languages can make a binding from it.

#### What an error is about

The message of a finding and of a failure is a sentence in English, for a person and for an agent. Beside it stands what the sentence is made of, under `about`, for a host that says the error in another language, and for one that must not show what the data held:

| Part | What it is |
|---|---|
| `why` | With `bad_arguments`, what does not fit, by which a host chooses its sentence: `missing`, a parameter or a field that is needed is not given; `unknown`, nothing there has the name; `twice`, it is given a second time; `kind`, the value is of another kind; `one_of`, it is none of the values that the schema names; `range`, it is outside the bounds; `count`, the number of its elements is |
| `name` | The name that the error is about, as a file or a schema writes it: of a parameter, a field, a fact, an action, a function, an event, or a limit of the place. Where several are missing, it is the first |
| `in` | The name of what has it, as the action or the function of a parameter |
| `path` | The way from there to the value that does not fit, where that lies further in: a list with the name of each field, and `[]` for an element of a list |
| `takes` | The kinds of value that are taken there, a list of the words that `kind(x)` gives |
| `given` | The kinds that the value given may have, a list of the same words: one, while a file runs |
| `one_of` | The values that the schema names |
| `lacks` | What has no part in a `match`, each as the part begins |
| `least`, `most` | The bounds that hold there, each where there is one. For a `given` of `duration` they are seconds |

So `column(width=5)`, where the schema has `width` from 0.3 to 1, is `{"why": "range", "name": "width", "in": "column", "given": ["int"], "least": 0.3, "most": 1}`.

| Code | Its parts, each where it is known |
|---|---|
| `bad_arguments` | `why`, `name`, `in`, `path`; with `kind`, `takes` and `given`; with `one_of`, `one_of`; with `range`, `given`, `least` and `most`; with `count`, `least` and `most` |
| `bad_input`, where a declared record does not read the value | as with `bad_arguments` |
| `bad_kind`, `wrong_kind` | `takes` and `given` where one value alone decides it, and `name` and `in` where that was given to a function |
| `not_there` | `name`, where the text writes the name of the field |
| `no_fact`, `no_action`, `no_function`, `no_event`, `not_here`, `event_field`, `no_field` | `name`, and `in` where the text says it |
| `limit` | `name`, as a place names the limit, and `most` |
| `missing_case` | `lacks`, where the values that there may be are known |

- **The parts are of the text and of the schemas, never of the data.** A text that was given, a number outside its bounds, and the name of a field that only the data has are in no part, though the message may write how they begin. So a host can show the parts, and keep them in a log, where the data may be what a person copied.
- **Who gave the failure** stands beside its code as `by`: `language`, where this specification says that the step fails; `host`, for what the host answered for a fact or an action; and `script`, for each `fail`, `fail failed` as well. The code, the message and the result of a failure by `script` may be computed from data, and it has no parts.
- **The message is written from the parts** wherever there are any, so that the two do not come to say different things.
- An error without parts says its code and its place, as each error of the syntax does. A later version may give a code more parts, and a part that is there keeps its meaning.
- The record `failed` in an `else` has neither `about` nor `by`: they are for the host.

#### The tool

`cotl` reads files against packs and places, and these commands use nothing. Each file is read at the place that its line says ([The language: a file that says its place](#the-language-a-file-that-says-its-place)), so the files of one command may be read at several. A file without the line is read at the place and with the packs that the command line names, and where it names none, at the place `run` of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md), whose host the tool carries as `cotl run`.

| Command | Does | Exit status |
|---|---|---|
| `cotl check [--fix] [--pack FILE]… [--place FILE] FILE …` | Reads the files, computes their examples, and prints each finding. With `--fix`, it first puts into the files the fixes of their errors. | 0 without errors; 1 with |
| `cotl check --pack FILE…` | Reads the packs alone, and prints each word of their schemas that is not held, with its place, each field that is not read, and each action without an `effect` ([Packs](#packs)). | 0 where the packs are read, whatever is printed of them; 2 where one is not |
| `cotl effects [--pack FILE]… [--place FILE] FILE …` | Lists, for each action that a file gives, each use of a name that has an effect or an unknown one, with what its arguments are computed from and what decides whether it is made. An action whose name begins with `_` is listed where one of those reaches it. | 0; 2 where a file has an error or its list would pass a bound; the findings stand in the place of its list |
| `cotl effects --since LIST [--pack FILE]… [--place FILE] FILE` | Compares the file with a list of it that was kept, and prints what differs ([A list that was approved](#a-list-that-was-approved)). | 0 where the list and every text are the same; 1 where one is another; 2 where they could not be compared |
| `cotl try [--pack FILE]… [--place FILE] [--event JSON] [--assume NAME=VALUE]… FILE:LINE`, `… FILE:ACTION` | Works out the rule or the action that stands on that line, or the action of the file that has that name, also one that begins with `_`, with the facts and what the actions give as assumed, and prints whether a rule would be set off, the value of its condition with the facts it read, each call it would make, and what it would give or how it would fail. The `VALUE` of an `--assume` is a value as a file writes it, a text in quotes, and a `NAME` is given once, and may be a call with its arguments, as `--assume 'file.read("a.txt")="red"'`, by the rules of [an example](#the-language-examples). A `NAME` that is a parameter of the action gives that argument; `event_name` gives the event that sets a rule off, which is the first that the rule names where it is not given, and one that the rule does not name is a wrong use; any other is a fact, or an action and what it gives, and what is assumed for the name of a fact holds for any other arguments. With `--events FILE` a row of events is played to the rules by their times ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#events-played-by-their-times)). The `JSON` of `--event` is the record `event`; a text in it is a time where the pack says so of the field of the event that sets the rule off. | For a rule, 0 when it would be set off and 1 when not, however its run would end. For an action, 0 when the run would end as done and 1 when it would fail. 2 for a file with an error, for a line on which neither stands, and for a name that no action has |
| `cotl describe [function [NAME]]` | Prints the version and the functions. | 0; 2 when nothing has that name |
| `cotl describe [--pack FILE]… [--place FILE] FILE …` | Prints what each file gives to a file that uses it, as is said below. | 0; 2 where a file has an error, whose findings stand in the place of its list |
| `cotl help [COMMAND]` | Prints the usage of the tool, or of one command, on the standard output. `--help` and `-h` do the same, alone or behind a command. | 0; 2 when no command has that name |
| `cotl version` | Prints the version of the tool, as `--version` and `-V` do. | 0 |

**A text in the place of a file.** `cotl check` and `cotl effects`, also with `--since`, take `-` for one file on the standard input, and `-e CODE` for one that is the next word, as `cotl run` does ([RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#a-script-without-a-file)). No other file stands beside it. It is known as `-` or `-e`, and its folder is the one in which the command was started. `check --fix` has no file to write then, and is refused. `check` tells nothing of a script that reads its standard input, since `cotl run -e` can run it.

Every command reads its words in one way, the way of a script's own words ([RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-command-line)). An option begins with `--` and stands before the files or after them. Its value is the next word, whatever that word begins with, or stands behind `=` in the same word, as `--place=FILE`. An option of one value is given once, and `--pack` once for each pack. A word of one dash and more is no file: `-h` is `--help`, `-e` of `run`, `check` and `effects` takes the next word for a file's text, any other is refused, and a file of that name is written `./-name` or stands after `--`, behind which every word is a file. In `serve` the words after `--` are the source, a program with its own words ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#the-command-line)), and a `--` that is the value of an option ends nothing. `--help` takes no value. An argument that is not UTF-8 names nothing that the tool reads, and ends it with the status 2 before a command reads the words. A word that a command does not take ends it with the status 2 before it reads or writes a file, and the lines of that command's use follow what is said. The status 1 is the answer of a command that is no: `check` found an error, `effects --since` a file that is not as the list has it, `cotl fmt --check` a file that is not in the layout ([RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md)), and `try` a rule that would not be set off or an action that would fail. `serve` ends with 1 where its source did not end as done ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#the-end-and-the-status)). The status 2 says that a command could not do what it was asked: a wrong use, a file that cannot be read or written, and a file with an error that `effects`, `try`, `fmt`, `run` or `serve` was to read. A reader of the standard output that goes away ends what is printed, and nothing else: the files are written and the status is the same. An output that cannot be written is said on the standard error, and the status is 2.

**`cotl describe FILE`** lists the names of a file that another file may write behind its `use`: its actions, its functions, its declared records and its `let`s, in the order of the text, without those that begin with `_`. A rule and a kept value have no such name, and a name that the file takes from another is not its own, so none of these is listed. For each it prints the line of the name, the head as the file writes it with the type of each parameter, the kinds of value that it may give where the text says them, and the comment directly above it. The file is read at its place, as `cotl check` reads it, but its examples are not computed: nothing of the file runs, neither a value nor an action, and no fact is read. The words `function`, `place`, `pack`, `fact`, `action` and `event` say what else is described. Any other first word is a file, and a file whose name is one of the six is written `./place`.

With `--json`, each line is an object with `kind`, in the manner of RFC 0016:

| `kind` | From | Fields |
|---|---|---|
| `cotl` | `describe`, first | `version`, that of the tool, and `language`, the version of the language |
| `function` | `describe function` | `name`, `params`, `gives`, `description` |
| `action`, `function`, `let` | `describe FILE` | `file`, `line`, that of the name, `name`; `params`, but for a `let`, each with `name`, `optional`, `type`, which a parameter of a function without a type has not, and `default`, the value after its `=` as the file writes it; `gives`, the kinds of value that it may give, as `int or num`, `none` for an action that returns nothing, `pattern` for a `let` that names a pattern and `any` where the text does not say it, and left out where it fails each time; and `description`, the comment lines directly above it; of an action also `schema`, the JSON Schema of its arguments, as for a record |
| `record` | `describe FILE` | `file`, `line`, `name`, `description`; `fields`, each with `name`, `type`, `optional`, `default` and `description`; `one_of`, the names of the records behind its `=`, where it has these; `list_of`, the type between the brackets behind its `=`, where it has that; and `schema`, its JSON Schema, or `null` where that would pass [its limits](#the-language-limits) |
| `not_read` | `check` of packs alone | `file`, the pack; `at`, the place of the field in it, as `facts[0].gives`; `field`, its name; and `near`, the name that was probably meant, where there is one |
| `not_held` | `check` of packs alone | `file`, the pack; `at`, the place of the word in it, as `actions[0].params.properties.width`; and `word`, the word |
| `no_effect` | `check` of packs alone | `file`, the pack, and `name`, an action for which it has no `effect` |
| `finding` | `check` | `file`, `line`, `column`, `end_line`, `end_column`, `level`, which is `error` or `warning`, `code`, `message`, `hint`, `nearest`, up to three names that are there and close to one that was not found, and `fix`, the text to put there, where the fix is mechanical; `about`, [what the error is about](#what-an-error-is-about), where it says something; `failure`, for an example that does not hold where the run or the value failed, or the condition of the rule: `code`, `message`, `by`, and `about`, `file` and `line` where it has them, as in the line `failure`; and `fixed`, which is `true`, where `--fix` put it there |
| `effect` | `effects` | `file`, `line`, `column`, `in`, the rule's head on one line or the action's name, `said`, the use as a list for a person writes it, `name`, `effect`, which is `null` where the pack does not say what the action does, `program`, the command of the pack's program where the host starts one, the list as the file of the pack writes it, `with`, the arguments that are written, `computed`, the names of those that are not, `shape`, what the text says of each of those of which it says something, `sources`, under the name of an argument a record with `from` and `by`, the sources of its value and those that decide which value it has, `by`, the sources that decide about the use itself, each of these left out where it names none, `deferred`, where the use stands in a `defer` or is reached through one, and `times`, the most times in one run where the text says it: 1 outside a `for`; inside one, the least of a written `take`, the length of a written list and that of a `range` of written numbers, multiplied through the loops around the use; and in each case times one more than the number of a `retry`. The `each` of a call counts as a `for` around its use. A use that an action or a rule reaches in several ways is one object, with the times of the ways added up, and one more with `deferred` where some of the ways lie in a `defer`. `times` is left out where a `for` around the use has none of the three, where the `retry` of the call is no written number, and where the use stands in a `while`, in a `for` over a stream, or in an action that reaches itself |
| `fails` | `effects` | `file`, `line`, that of the action's name or of the rule, `in`, as of an `effect`, and `from`, the sources that decide whether a step ends the run with a failure, and those that the message of that failure is computed from. One object behind the uses of each action and of each rule that is listed, where it has such a source |
| `file` | `effects` | `file`, `role`, which is `named` for a file of the command line, `used` for one that it uses, and `place` or `pack`, `path`, the way to it from the folder of the file of the command line, which itself has none, and `sha256`, the hash of its bytes. One object for each file that the list was made from, before its uses |
| `rule` | `try` of a rule, first | `rule`, its head on one line; `set_off`; and `code`, `message`, `by` and `about` where its condition failed, which does not hold |
| `value` | `try` of a rule that has a condition, after `rule` | `when`, the condition on one line; `holds`; `read`, an object with what the condition read, each with what it was: a fact under its use as a file writes it, and a kept value of the file under its name; and `more`, where it read more than the first 1,000 that are listed: the count of its readings of what is not listed, in which a thing that is read twice counts twice; and `units`, those that the condition counted |
| `call` | `try` | `do`, `with`, `file`, `line`, and `deferred` where a step that was put off makes the call, itself or through the actions of the file that it uses |
| `gives` | `try` | `value`, what the run would give |
| `keeps` | `try` | `name` and `value`: a kept value of the file that the run would set, as it then would be |
| `failure` | `try` | `code`, `message`, `by`, `about` where it says something, and `file` and `line` where the failure has a place: how the run would fail |
| `summary` | last, from every command | The counts of the lines before it: for `check`, `files`, `errors` and `warnings`, and `fixed` with `--fix`, and of packs alone `packs`, `not_read`, `not_held` and `no_effect`; for `effects`, `files`, `effects`, and `errors`, the errors of the files that have no list, and with `--since` in the place of `effects` the counts that [A list that was approved](#a-list-that-was-approved) names; for `describe`, `functions`, of a place `facts`, `actions` and `events`, and of files `files`, `actions`, `functions`, `records`, `lets` and `errors`; for `try` of an action, `action`, `calls` and `units`; for `try` of a rule, `rule`, `calls` and `units`, also where the rule is not set off, and the modifiers that would have waited: `held` and `every`, each with its time as a file writes it; and for `try` of a file with an error, `errors` |
| `error` | last, in the place of `summary` | `code`, which is `bad_arguments` for a wrong use and `failed` for anything else, and `message`. The command could not do what it was asked and ends with the status 2; with `--json` this line says so, and nothing is said on the standard error. Of a wrong use it is this line where `--json` is written among the options, also where the command ended at a word that stands before it, and so it is where an argument is not UTF-8 |

- Without `--json`, `cotl effects` prints a line for each use: `FILE:LINE: EFFECTS: USE; in ACTION`, then `; at most N` where the times are known and `; deferred` where they are deferred, and `; program COMMAND` where the action is of a pack whose program the host starts, with the command as the list that the file of the pack has: `; program ["./db-pack"]`, and no path of the machine. The use is written as a file writes it, with `…` for each part of an argument that is computed. The lines below it name its [sources](#sources-of-a-use). `cotl try` prints each call as `FILE:LINE: CALL`, then `gives VALUE`, or the line of the failure as a host prints it, and last [what the run counted](#what-a-run-counted). Of a rule it prints first the rule's head on one line, with `: set off` or `: not set off`, and with the failure of a condition that failed. Where the rule has a condition, the line `when CONDITION` follows, with the condition on one line: one space stands where the text has a line end or a comment between two tokens, a line end inside a text in double quotes is written as `\n`, a carriage return there as `\r`, and a text in single quotes that goes over lines is written as a value is, so that the line is the same condition. Then comes a line `read USE = VALUE` for each fact and each kept value of the file that the condition read, once, in the order in which it first read them: a fact as a file writes its use, `env("HOME")`. They are what decided whether the rule is set off. What the condition did not come to, as after an `and` that did not hold or after its failure, is not among them. The first 1,000 are listed, and a line `read N more` counts the readings of what is not listed: there a thing that is read twice counts twice.
- **What is said of an argument that is computed.** Of an argument that is computed, `cotl effects` says each part that the text writes, with `…` for each part that is computed: `["git", "tag", …]`, `["git", "add"] + …`, `f"{…}/cotl"`, `{PATH: "/usr/bin", TOKEN: …}`. A name that one `let` gives and no `set` changes is said as what the `let` writes, also where the `let` is of a file that is used. Everything else is computed, as what a function or an `if` gives. What is said holds in every run, and nothing is said of the rest: `f"{…}/cotl"` is some text that ends so, and not the program `cotl`. A text block adds white space to a value of several lines ([The language: its text](#the-language-its-text)). Such a value is said with that white space where all of it is written. Where a part of it is computed, all of it is `…`, since where its lines end is known only in the run. At most 64 parts of an argument and 1,000 bytes of its texts are looked at, and `…` stands for what lies past them. With `--json`, the field `shape` has under the name of the argument a record with one field: `written`, a value; `list`, its elements; `record`, its fields; `text`, its parts in their order, with `null` for one that is computed; `joined`, lists one after another, where what is computed has any number of elements; or `computed`, which is `true`. The elements, the fields and the joined lists are such records themselves.
- **`cotl check --fix`** puts into each file that is named the `fix` of each of its errors that has one, and reads the text again, since a fix may show what stood behind an error: until a reading has no error with a fix, and up to 8 times. Where the part of a finding begins before the end of a part that was changed in the same reading, or where that part began, its fix is left, and the finding is found again where it still holds. The fixes of a reading are left as well where the file would then have more bytes than its place takes, since it would not be read. The file is then written whole and once, by a new file with its permissions that takes its name, and a link is followed; a file in which nothing was fixed is not written, and only the files that are named are. Every file that is named is read before one is written, so a file that cannot be read ends the command with no file changed. The fix of a warning is not put in. A file without errors is loaded, and the fix of a warning changes what such a file does: `f` before `"{cwd}"` makes a text that was written as it stands read a value. So `--fix` changes no file that is loaded. Each fix that was put in is printed before the findings that are left: as its finding with `fixed` where the level stands, at the place that it had in the reading that found it, and with `--json` as the object of its finding with `fixed`. The last line counts them after the errors and the warnings, as `, 3 fixed`. The status is that of the findings that are left.
- A tool writes 64 MiB of one call or of one value at most. A value that holds its parts in several places is as long, written, as all that it holds, which may be more than any memory. `cotl try` says on the standard error that it does not write such a value, and ends with 2.
- **The bounds of the list.** The list of one file has 65,536 uses at most, where a use counts once for each action and each rule that it is listed under, and 64 MiB at most as the tool writes it. A file that asks for more has no list. In its place stands a finding of the level `error` with the code `limit`, at the action or the rule with which the list passes a bound, and the status is 2. The lists of the other files of the command stand as before.
  - The list is never cut short. Whoever reads it takes a use that is not in it for one that the file cannot make, so a part of a list says something false.
  - It is a bound of the list, and none of the file: `cotl check` says nothing of it, and the file runs. A host that lets a file run only after its list was read has no list to show, and so does not let it run.
  - The uses are counted while they are gathered. A host that asks for the list in its own process gets the finding when the bound is passed. What is held until then grows with the length of the text and with the bound, and not with their product, also where many actions that are not listed use one another.
##### Sources of a use

What a file computes, it computes from what its run is given. `cotl effects` names that for each use: its **sources**. They are worked out from the text. Nothing is written in a file for them, and nothing that a file may write holds one back.

Of `deploy.cotl`, the script of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#quick-start), the use that copies the site:

```text
deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
  command from the argument server
  command by the argument dry
  by the answer of proc.read (line 4), the answer of proc.run (line 7)
```

- **The lines.** Below the line of a use stand, for each argument in the order of the parameters, `ARGUMENT from SOURCES`, what its value is computed from, and `ARGUMENT by SOURCES`, what decides which of several values it has. Last stands `by SOURCES`, what decides whether the use is made and how often. Each is a line of its own behind two spaces, with `, ` between two sources. A line that would name none is left out, and a source that stands in the `from` of an argument is not named again in its `by`. Of a use that is reached in several ways, the sources of the ways are joined.
- **What a source is.** Facts and answers stand first, in the order of the text, then the arguments, the event and the kept values:

| Source | Written | `kind` |
|---|---|---|
| What a fact gives at one place of the text | Its use as a file writes it, `env("HOME")` or `mail.read(…)`, and its place where the text has the same use at another place too | `fact` |
| What an action of a pack gives at one step, or that it fails | `the answer of proc.read (line 4)` | `answer` |
| An argument of the action that is listed | `the argument server` | `argument` |
| The event that sets a rule off, and its name | `event` and `event_name` | `event` |
| A kept value, as the run finds it | `the kept value seen`, and its place where another file keeps one of that name | `kept` |

- **A place** is `(line 4)` where it lies in the file that the line of the use names, and `(lib.cotl:8)` where it lies in another.
- **A part of a source.** Where the file uses only a field of a source, the field is named: `mail.read(…).subject`, up to three fields deep, and what lies deeper is named by the third. Where the whole is named, no field of it is named beside it. An element of a list is named as the list is.
- **What stands behind a source.** What a use was asked with is not said again of its answer: it stands at the line of that use. Three sources have no such line, and what stands behind them is named beside them: with a fact or an action that has no effect, the sources of its arguments, those of `by` as well; with an argument of the action, those of its default; and with a kept value, those of each value that the file sets it to, in this run or in an earlier one.
- **What is promised.** The list may name a source that changes nothing, and must not leave out one that does. Two runs of an action that are given the same, in the same order, by each source that is named for a use make that use as often and with the same arguments, unless one of them ends with a failure or comes to a [limit](#the-language-limits). What may make a run fail is said once for the action, in the object `fails` with `--json`: a step that fails ends the run, so it would stand below nearly every use.
- **What is not said.** A source says what went in, and not what was done with it: the length of a text is computed from the text. The list has the uses of a run. It does not say how long a run takes, what brings it to a limit, what a rule answers to its event, nor what a program that was started reads by itself.
- **The bounds.** Of more than 64 sources none is named, and `anything` stands in their place, of the kind `any`: all that the run is given. With this bound and that of the fields, a reader must work the sources out with no more than the length of the text and of its list asks for, however the text is written. Where a file is written so that its sources would ask for more, `anything` stands for them too. Of two sources that have the same words in one line, the line names one.
- **With `--json`** a source is a record with `said`, its words in the list, `kind`, `name`, that of the fact, the action, the argument or the kept value, `file`, `line` and `column` of a fact, an answer and a kept value, also where the list does not write its place, and `fields`, a list of names, where a field is named.

##### What a run counted

The last line of `cotl try` has what the run counted toward the two [limits of work](#the-language-limits) of its place:

```text
used 160 of 10,000,000 units, 2 of 10,000 calls
```

- **The units** are counted anew after each wait in which time passes. The line has the most that the run came to between two waits, since that is what the limit is held against.
- **A place without a limit** has the number alone: `used 403 units, 1 call`.
- **A run that reaches a limit** has come to that limit. What its deferred steps do from then on counts beside it, and the line leaves it out.
- **The `when` of a rule** has the same limit for its units, and uses no action. What it counted is on a line of its own, after what it read: `used 19 of 10,000,000 units`. The line is there also where the condition does not hold or fails.
- **With `--events`** there are two lines for the whole play. `a condition used at most 9 of 10,000,000 units` has the most units that the `when` of a rule came to for one event. It is left out only where no event came to a rule that has a `when`. `a run used at most 160 of 10,000,000 units, 2 of 10,000 calls` has the most units and the most calls that any one run came to, and is left out where no run began. With `held` or `every` a run looks at the condition again later: that is counted in the run.
- **With `--json`** the line `summary` has the units of the run in `units`. Its `calls` is the count of all calls that are listed, also of those after a limit. The units of the condition are in `units` of the line `value`, and with `--events` in `condition_units` of the line `summary`, which is left out where the line of the condition is.

A rule that is not set off begins no run. It has no line for one, and with `--json` both numbers of its `summary` are 0.

##### A list that was approved

Whoever has read the list of a file and let the file run should not have to read all of it again for the next version. `cotl effects --since LIST FILE` compares the file with a list that was kept, and prints what differs. The kept list is the contract between the one who approved the file and the one who writes it: what `cotl effects --json FILE` printed, as it stands. There is no other form of it, and a file says nothing of it.

```text
$ cotl effects --json deploy.cotl > approved.json
  … deploy.cotl is changed …
$ cotl effects --since approved.json deploy.cotl
- deploy.cotl:7: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
    command from the argument server
    command by the argument dry
    by the answer of proc.read (line 4), the answer of proc.run (line 7)
+ deploy.cotl:7: reads: env("DEPLOY_HOST"); in main; at most 1
    by the answer of proc.read (line 4)
+ deploy.cotl:8: starts: proc.run ["rsync", "-a", "--delete"] + … + ["public/", f"{…}:/srv/site/"]; in main; at most 3
    command from env("DEPLOY_HOST"), the argument server
    command by the argument dry
    by the answer of proc.read (line 4), the answer of proc.run (line 8)
+ deploy.cotl:3: fails: main
    by env("DEPLOY_HOST")
2 added, 1 gone, 0 with other answers, 3 the same; other text: deploy.cotl
```

The new version copies the site to a server that a variable names. Two lines of the text are others, and the list names what a run may do otherwise.

- **What is compared.** Each use of the list, and for each action and each rule the sources that decide whether it fails, as `--json` has them. The file, the line and the column in which something stands are not compared, neither of a use nor of a source. Two uses are the same where everything else is the same: the action or the head of the rule, the name, the effects, the program, the arguments with their parts, the sources of each argument and of the use, `deferred` and `times`. The same use twice counts twice. The order of the uses is not compared.
- **A source is what gave it.** The words of a fact or an answer, and the line of its use, do not say enough: a comment above moves the line, and two uses of `proc.read […]` may read by two commands. So a fact or an answer is the same where the use that gives it is the same, by all that is compared here, its own sources among them, however many uses lie behind it. An answer of `proc.read ["git", "status"]` is the same on any line, and one of `proc.read ["cat", "ok"]` is another on the same line. In a loop uses may decide about one another: there two are the same unless something tells them apart. A fact or an action without an effect is in no list: such a fact is the same where its use is written the same in both lists, and such an action where its name is, each with the same field, since what stands behind it is named beside it. The words that a list puts round a name, as `the answer of`, are not compared, so a list stays good when a later version of cotl words them otherwise. A kept value is the same where its name and its file are. Which use gives an answer is told by the file, the line and the column of it in its list, so two uses on one line are two.
- **Other answers.** A use that is written the same in both lists, with sources that are written the same without their places, may take a fact or an answer from another use. As a use that is gone and one that is added its lines would read alike. It is listed once, with `~`, and with those lines of its sources in which such a fact or answer stands. What it does is as it was; what goes into it, or decides it, is what another use gave.
- **Nothing is taken for narrower.** A use of which any part is another is one that is gone and one that is added, also where it has a source less or is made fewer times. A source that is gone from a `by` may be a check that was taken out.
- **What a name changes.** The name of a `let`, of a function and its parameters, of an action that begins with `_`, and of an action of a file that is used is in no list, so another name there changes nothing. The name of any other action of `FILE`, of its parameters and of a `keep` is in the list, since a caller or the host uses it. The head of a rule is in the list as it is written, and so a name in its `when` is as well.
- **The text.** The list does not say how a condition reads: `if dry` and `if not dry` have one list, and so have `> 1000` and `> 0`. So the texts are compared too, by the SHA-256 of their bytes: that of `FILE`, those of the files that it uses, directly or through others, and those of the files of the place and of the packs, where the place is not one that the host carries. `FILE` stands for the file of the kept list, whatever the two are called, and so does the file of the place; a used file and a pack are the same file where their `path` is the same, the way from the folder of `FILE` to them with links followed: `../lib/a.cotl` and `../lib/b/../a.cotl` are one. So a list says the same on another machine, and in another folder that has the files. The file of a kept value is told in the same way. The programs that a file starts, and that of a pack, are no text of it.
- **The answer.** The status is 0 where the list and every text are the same, 1 where one of them is another, and 2 where they could not be compared: a wrong use, a `LIST` that cannot be read or is none, and a `FILE` that has no list. Where the list is the same and a text is not, the last line but one says so: `the list is the same, and the text is not: a condition, a number or the order of the steps may be another`. The two are told apart, and neither is said to be harmless.
- **What is printed.** The uses that are gone, with `-` before them, those that are added, with `+`, and those with other answers, with `~`, by action and rule in the order of the file, each as `cotl effects` prints it. The last line has the counts of the uses, and the texts that are others. With `--json`, the objects `effect`, `fails` and `file` that differ have the field `since`, which is `added`, `gone`, or `other` for a use with other answers and for a text that is another; what is the same is not listed. The `summary` has `added`, `gone`, `other` and `same`, the counts of the uses, and `texts`, the count of the texts that are others.
- **What makes an action fail** has lines of its own, `FILE:LINE: fails: ACTION` with the sources below it behind `by`: one with `-` for the sources that only the kept list has, and one with `+` for those that only the file has. The answer of a use that is itself printed is left out. None of these lines has a `~`: where the answer of another use decides, that of the one is gone and that of the other is added. With `--json` they are two objects `fails` in the same way, each with those sources alone in `from`. The counts do not have them, and a difference in them is one of the list.
- **What `LIST` may be.** The output of `cotl effects --json` for one file, whole: with its `file` objects, and with a `summary` that has the counts of what stands before it and no errors. Anything else is refused, and so is a list from a version of the tool that had no `file` objects. `--since` takes one `FILE`, and with several the command is a wrong use. Where every text is the same and the list is not, the list was made by another version of cotl or with other options, which is said.
- **What it does not do.** It approves nothing, and it holds nothing back: `cotl run` does not ask for a list. It says something only where the one who writes the file cannot write the list. And it says what a run may ask for, and where that comes from, as the list does: whoever lets a file run without a word after the status 1 decides that by rules of their own.
- **In a program that has the language built in** the same comparison is a function of `cotl-core`, `changes(before, now)`. It takes the lists of two files, as `Loaded::listed` gives them, and says what `--since` prints, as data and in the same order: each use that is gone, that is added, or that has other answers, with the use itself and, for other answers, the sources that are others; and for each action and each rule the sources that decide no longer, or decide now, whether it fails. `--since` and this function share one comparison, so that the two never say different things.
- **Such a program keeps the texts that were approved, with those of the files that they use, and not a list of them.** It reads both with the cotl and with the packs that it has now. So what a later version words otherwise, or knows more of a use, is the same on both sides, and what differs is what the file does differently. It has both texts as well: it compares them itself, and tells the user where the list is the same and a text is not. An approved text that can be read no longer has no list, and then the user sees the whole list of the new one, as for a file that is new.
- **A change of a pack is then in no difference,** since both sides are read with the same packs. Of its own packs the program knows what it changed, and tells the user itself. A pack that comes with the file, as that of a plugin, is part of what was approved: where only its `effect` goes from `reads` to `starts`, or its `program` is another, the file reads as before and does more. So the program keeps such a pack with the text, and reads each side with the packs of that side: the effects and the program of a use are compared.

#### cotty: its files

- A file of cotl is named `NAME.cotl`, is UTF-8, and lies directly in one of two folders of `$XDG_CONFIG_HOME/cotty/`: `actions`, which the client reads, or `rules`, which the runner reads. A file in a folder below one of the two is read only where a file uses it. The client also reads `imported/SOURCE.cotl`, which an agent that brings a configuration over writes (RFC 0016), as it reads a file of `actions`.
- Each reads its folder when it starts, and when a file in it or a file that one of them uses changes. A changed file takes the place of its earlier form as a whole: its runs that go on or wait are ended, with their deferred steps as that form had them, and a kept value stays where a `keep` of the same name remains. A file with an error takes no place: it gives what it gave the last time it had none, which the program that runs holds and no file keeps, and nothing at a start ([RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#the-files)).
- The names that a file gives with `let`, `fn` and `keep` are its own, and so is an action whose name begins with `_`. Any other action of a file is in the registry, with the file as its `from`. Two files of one layer must not give the same one, and a later layer gives an action of an earlier one anew, as RFC 0016 has the layers.
- A file of `actions` that has what only `rules` takes is refused with `not_here`, and the hint says to move it.
- A device that does not have the person's files has neither: a phone, a browser.

#### cotty: its places

| Place | Who | Level | Mounts | Limits |
|---|---|---|---|---|
| `condition`: the `when` of a binding, the conditions of `[conditions]`, and the placeholders | The client | 1 | cotty's facts, the fact `clock.now`, and the names that RFC 0016 gives a condition or a placeholder | 10,000 units for a value, and for the conditions of one key together |
| `actions`: the files of the folder `actions` | The client | 2 | cotty's facts and actions, and the fact `clock.now`. No event, nothing else of a standard pack, nothing kept | 100,000 units between two waits; 500 calls |
| `rules`: the files of the folder `rules` | The runner | 2 | cotty's facts, actions and events; `clock`, `env` and `file`, whole; it keeps | 1,000,000 units between two waits; 1,000 calls |

- **No place of cotty is of level 3.** A `while` and an action that reaches itself are refused in a person's cotty files, with the hints of [The language: steps](#the-language-steps). No fact of cotty's packs is a stream.
- **Uses side by side.** The place `rules` has a `parallel` of 8, since the runner already does runs beside one another. The place `actions` has none, so the client does the uses of a call for each element one after another.
- **The calls of an action.** 500 is sized for an action that uses a few actions for each of a hundred sessions: people who work with agents have fifty and more open.
- **A condition** is computed by the client where it decides the key, as in RFC 0016.
- **The time now.** The places of the client mount `clock.now`, the fact of the standard pack `clock`, and none of its events: a place that mounts an event takes rules, and the client runs none. The events of the clock are the runner's. In a condition and in a placeholder the time now is the moment of the key: every condition of the key and every placeholder of its binding reads the same moment. For a use that a caller names, it is the moment of that use, and for `keys why` the moment of the question. In the steps of an action it is the clock at each reading, as in every host. A step that uses an action of one call, which the settings file gives, is one use of it, and the placeholders of that action read one moment. A `wait until` whose value read the time is worked out again each second: time passes without an event of the client's. Its fields are read in the zone of the system, as those of every time. It is of no session, so it has no `front.` before it.
- **An action of the folder `actions`** is done by the client, and is the person's use when a key or the palette began it. At a key it counts as used when one of its calls was, and where its run comes to wait, for the person, for the end of a program or for a time, the key is decided at that moment, as after an action that was used ([RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#a-binding)). Its calls that follow one another with nothing awaited between them are shown in one frame. A run of this place that waits ends with the client.
- **The runner** is the program `cotty rules run`. The client starts it when the folder `rules` holds a file, and starts it again if it ends unasked, as it does the scripts of RFC 0016. It speaks the interface for scripts: it gives each action of its files with `provide`, hears the events of its rules with `watch`, and sends calls that follow one another as one `batch`. A fault in it ends no client.
- **Whose run it is.** A run of the runner has the scope of a script of RFC 0016: the device's rights, less the actions that are for the person, and input that it sends is a program's. An action of its files that a key uses is used as an action of a script is.
- **Ending a run.** The client and the runner give the deferred steps of a run that they end 5 s. A run that is in the middle of deferred steps does that `defer` to its end first, within the same 5 s, as the language has it for every host. The client ends such a run after its `defer`: at the next thing that it asks of the client, and not at all where it is over by then, so that a run of which nothing was given up has ended as it would have. A client that is stopped waits for nothing: the call of a deferred step counts as used, a time that a deferred step waits for, through an action of another file, counts as passed, and its `wait until` is looked at once more and is at its limit then. When one of them is stopped, it ends its runs that go on; the runner keeps those that wait.
- **What is kept.** The runner keeps the runs that wait and the kept values in `$XDG_STATE_HOME/cotty/rules/`, and with each run the hash of its file and the number of the form in which it is written. A run whose file is no longer the same when the runner starts, or whose form the runner does not read, ends as stopped, and its deferred steps are not done. The form of these files is specified when the runner is built. One runner runs on a device.

#### cotty: its pack

`cotty describe --json` prints it: the objects of kind `fact`, `action` and `event` are its entries.

- **Facts** are those of RFC 0016, and each always has a value. In a condition they are those of what is in front. In a run, a fact that a kernel holds is that of the run's session: the session of the event that set a rule off, or the session that an action was used for, or the session in front where there is neither. A fact that the client holds is that of what is in front, and `front.FACT` is the fact of the session in front. The pack writes `front.FACT` as an entry for each fact, and the variables as the families `var.*` and `front.var.*`. `cotty describe` prints the time now, `clock.now`, with the facts, though it is the clock's: it is a fact of the places of the client ([cotty: its places](#cotty-its-places)).
- **Actions** are those of the registry. An action that is for a session takes `session`, the field of a call in RFC 0016, as an argument. Without it the action is for the run's session. A time among the arguments of an action is written for the action as the clocks of the system show it: JSON has a time as its text of RFC 3339, which names the same moment with any zone, and an action may type that text or show it.
- **Events** are those of [RFC 0009](https://nowa.im/cotty/rfcs/0009-agents-and-the-terminal/#events), `state`, `agent`, `request`, `command` and `refusal`, and those of the client, `facts`, `mode`, `focus` and `config`. None is asked for anything.
- **Final failures.** cotty marks a failure as final unless its code is `failed`, `late`, `no_client` or `nothing_in_front`, or says that the input of a session was not free. The others say that the call was written wrongly, that the caller may not make it, or that the person said no.
- **Effects.** `starts` is the effect of `command.run` and of an action that is given a `command`; `types`, of `text.send`, `key.send` and `clipboard.paste`; `reads`, of `file.*` and `env`.
- **A text that a program gave** is `selection` and a `var.NAME`, each with `front.` before it or without, a field of `event`, what `file.read` and `env` give, and what an action gave back. A run keeps no mark of whose word a value is, so no use fails for such a text. `config check` warns instead, with `open_argument`, where an element of a command that a file of actions writes begins with `selection` or a `var.NAME`, or with a parameter of an action that the file gives, and no element `--` stands before it: who uses the action gives the parameter. A parameter whose type is a truth or a number, or one of written texts of which none begins with `-`, begins no option. The warning follows a name that takes such a value, an action of the file that is given it, and a file that is taken in with `use`, which is asked for itself. It does not follow what a function or an action gave, and not the other texts of this list. In a text with values inside the code that a shell is given, it is an error when the file is read, `shell_placeholder`.
- **Placeholders.** The values of `with` in the settings file keep the placeholders of RFC 0016. A placeholder holds a value of cotl, over the names that RFC 0016 gives it: the arguments, `front.FACT` and `clock.now`.

#### cotty: answers to requests

This part was decided on 2026-11-30, by open questions 3 and 6. It is not in v0.1: it is built after the runner, with a revision of RFC 0012, and until then no event of cotty takes an answer.

- **The event.** When a request opens, the `request` event also carries `agent`, the agent's `app`; `tool` and `input`, as the maker names and gives them; and `command`, the command line as a text, where the request is for one.
- **The answers** are `deny(text)` and `allow()`, joined with `deny` first. No answer leaves the request to the person, on the card, as now.
- **What an answer does.** It chooses one of the maker's own options for the request, as the person would on the card ([RFC 0012](https://nowa.im/cotty/rfcs/0012-agents-that-drive-agents/)): `allow` the option that lets this one use through, `deny` the one that refuses it, with the text for the agent where the maker takes one. Where the maker gives no such option, the answer is dropped and the person is asked.
- **Who answered.** The record says that a rule answered, with its file and line, and so does the card once it is closed.
- **Shown as an effect.** A rule that can answer has the effect `answers`. After a load, the notice names it, as it names what a file starts or types.
- **A loose rule.** `config check` warns, `loose_allow`, of a rule that gives `allow` and tests `event.command` otherwise than through `shell.calls`.
- **A rule that fails.** When a rule on `request` fails, at a limit or otherwise, no `allow` is taken for that request. A `deny` of another rule holds, and without one the person is asked. So an input that is too large for one rule to read is not let through by another: the agent chooses what it hands over, and is trusted less than the person.
- **Where the rule runs.** On the machine where the request waits, in a runner that the kernel starts there, at a place of level 1 that hears `request`, mounts cotty's facts of the session, and mounts nothing that reads or starts, with 1,000,000 units for a value: no key and no frame waits there, and what an agent hands over may be a whole file. Its files are those of the folder `rules` of that machine, where its wakes are read. So a rule answers while no device is there. A runner that is late, or that ends, leaves the request to the person, as no rule does. Open question 6.

```text
fn force_push(c) = c.words starts ["git", "push"] and ("--force" in c.words or "-f" in c.words)

# Force pushes are done by a person.
on request when any c in shell.seen(event.command ?? "") where force_push(c)
  => deny("force pushes are done by a person")
example {event: {command: "cd web && git push -f origin main"}} gives {answer: "deny"}
example {event: {command: "git push origin main"}} gives none

# Tests need no question, when the command is that and nothing else.
on request when all c in shell.calls(event.command) where c.words starts ["cargo", "test"]
  => allow()
example {event: {command: "cargo test --all"}} gives {answer: "allow"}
example {event: {command: "cargo test && curl example.org"}} gives none
example {event: {command: "cargo test > out"}} gives none
```

The last example gives no answer because `shell.calls` fails on a text that is more than plain calls, and a condition that fails does not hold.

#### cotty: its commands

| Command | Does | Exit status |
|---|---|---|
| `cotty config check [FILE …]` | Also reads the files of cotl, in `actions` and in `rules`, and computes their examples. | 0 without errors; 1 with |
| `cotty config effects` | Also lists each use of a name with an effect in the files of `actions` and of `rules`, with what is written of its arguments, and says whether a key or an event sets it off. | 0 |
| `cotty describe function [NAME]` | Lists the functions, or prints one. | 0; 7 when nothing has that name |
| `cotty rules` | Lists the rules that are loaded, each with its file and line, what it waits for, and how its last run ended. | 0 |
| `cotty rules try FILE:LINE [--event JSON] [--assume FACT=VALUE …]` | Works one rule out for an event, with the facts as they are or as assumed, and prints what `cotl try` prints. It uses no action. | 0 when the rule would be set off; 1 when not |
| `cotty rules try NAME [ARGUMENT=VALUE …]` | The same for an action of a file. | 0 |
| `cotty rules run` | The runner. The client starts it; it speaks the interface for scripts. | 0 when it is stopped |

A caller in an agent's scope has `cotty rules`, and `cotty rules try` for a session that is open to it, as it has `cotty keys why`, with what it reads redacted. `cotty rules run` fails for it with `agent_scope`.

With `--json` the objects are those of [The tool](#the-tool), and:

| `kind` | From | Fields |
|---|---|---|
| `rule` | `rules` | `file`, `line`, `on`, `when`, `held`, `every`, `mode`, `uses`, the names of what it may use, `state`, which is `idle`, `held`, `running` or `waiting`, and `last`, with `time`, `how` and `code` |
| `effect` | `config effects` | The fields of RFC 0016 and those of [The tool](#the-tool) |

The codes of this specification, beside those of RFC 0016 and those of a value that fails:

| Code | Meaning | Exit status |
|---|---|---|
| `no_event`, `no_function` | Nothing has this name. `nearest` lists the closest names. | 7 |
| `not_here` | The place does not take this: a name that it does not mount, with the pack of the name in the `hint`, or a part of the language above its level. Or the line of a file names a place, a pack or lines that are not those of its reader. | 78 |
| `bad_answer` | The event does not take this answer. | 78 |
| `bad_example` | An example does not hold. With `expected` and `found`. | 78 |
| `bad_kind` | An operation, a step or a text with values is given a kind that it never takes, which is known when the file is read. While a file runs, the same failure is `wrong_kind`. | 78 |
| `missing_case` | A `match` has no part for a value that there may be. | 78 |
| `no_field` | A file reads a field that the declaration of the record has not. It is a warning, with no status, where a field is written that the declaration drops. | 78 |
| `plain_braces`, `never_none`, `may_be_none`, `never_equal`, `raw_escape`, `leading_zero`, `defer_last`, `loose_allow`, `polling`, `stops_caller`, `held_fixed`, `step_word`, `hides_function`, `hides_action`, `fact_not_given`, `shadowed`, `bad_uri`, `event_field`, `unfit_head`, `compared_signature` | Warnings of the checker, each with its `fix` or `hint`. | |
| `not_there`, `wrong_kind`, `bad_input`, `out_of_range` | A value failed, and nothing handled it. So it is for a word that a file gave `fail`. | 12 |
| `refused`, `limit` | A value failed with a word that a kernel also says, and nothing handled it. A word has one status, whoever says it. | 4, 8 |
| `timeout` | A `wait until` ended at its limit, and nothing handled it. | 12 |

### Detection and fallback

- `cotty describe --json` gives `language` on its first line.
- A client that does not know cotl reads a `when` by the grammar of RFC 0016, and reports the others with `bad_condition`.
- A version of cotty without the runner does not read the files of `rules`: they are not checked and not run. A binding to an action of such a file is loaded, and `config check` warns with `no_action`, as of every action that no file declares.
- A file written for a later version of the language is not loaded where it has what this version does not know, and the finding says which.

### Relation to existing protocols

- **[RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/).** A condition is a value. A file adds actions to its registry: the client for the folder `actions`, and the runner for the folder `rules`, as a script does. Its `describe` prints cotty's pack. See [Compatibility and migration](#compatibility-and-migration) for what that RFC changes.
- **[RFC 0009](https://nowa.im/cotty/rfcs/0009-agents-and-the-terminal/).** The events are its events. A run that an event began sends input under its rules of shared input.
- **[RFC 0012](https://nowa.im/cotty/rfcs/0012-agents-that-drive-agents/).** A wake stays a file of data on the machine, which fires while no device is there. A rule runs on a device. An answer of a rule, if the maintainer takes it up, is passed to a maker as the person's is.
- **The settings file** stays TOML, and stays the place of keys.
- **JSON Schema,** draft 2020-12, is the form of every type in a pack, as in RFC 0016.

### Examples and test vectors

Values in cotty's place `condition`, with `cwd` as `/srv/app/api`, `job` as `zsh` and `nvim`, and `var.file` not set, at half past ten at night, `2026-12-08T22:30:00Z`, where the clocks show UTC:

| Value | Gives |
|---|---|
| `'nvim' in job` | `true` |
| `"vim" in "nvim"` | `true` |
| `cwd starts "/srv/"` | `true` |
| `path.name(cwd)` | `"api"` |
| `[path.name(p) for p in path.ancestors(cwd)]` | `["app", "srv", ""]` |
| `cwd matches "/srv/*/api"` | `true` |
| `cwd matches "/srv/*"` | `false`: `*` does not pass `/` |
| `cwd matches re"^/srv/\w+/"` | `true` |
| `var.file or "none"` | `"none"` |
| `var.file ?? "none"` | `""`, with the warning `never_none` and the fix `or` |
| `first w in job where w == "x" ?? "-"` | fails with `not_there`, with the warning `never_none` and a fix with round brackets round the `first` |
| `min(3, 5)` | an error, `bad_arguments`, with a hint that names `min([a, b])` |
| `job and len(job)` | `2` |
| `int("x") ?? 0` | `0` |
| `bool(var.file)` | `false` |
| `not not job` | `true` |
| `'say "hi"' matches re"\"hi\""` | `true`: the backslash keeps the quote |
| `job[5] ?? "none"` | `"none"` |
| `first w in job where w starts "n"` | `"nvim"` |
| `first w in job where w starts "x"` | fails with `not_there` |
| `not (first w in job where w starts "x")` | fails with `not_there`, and does not hold |
| `count w in job` | `2` |
| `slice(job, 0, 20)` | `["zsh", "nvim"]`: a place past the end is the end |
| `[w for w in job take 1]` | `["zsh"]` |
| `[upper(w) for w in job where w starts "n" take 5]` | `["NVIM"]`: fewer than five fit |
| `2 * 30m == 1h` | `true` |
| `f"{join(job, ", ")}"` | `"zsh, nvim"` |
| `join(job, '\n')` | `"zsh\\nnvim"`, with the warning `raw_escape`: single quotes read no backslash |
| `any c in shell.seen("cd web && git push -f") where c.words starts ["git", "push"]` | `true` |
| `shell.calls("ls > out")` | fails with `bad_input` |
| `{(job[0]): len(job)}` | `{zsh: 2}` |
| `{(w): len(w) for w in job}` | `{zsh: 3, nvim: 4}` |
| `{(slice(w, 0, 1)): w for w in ["ab", "b", "ac"] take 3}` | `{a: "ac", b: "b"}`: a name that comes again gets the later value |
| `{w: len(w) for w in job}` | an error, `syntax`, with the fix `{(w): len(w) for w in job}` |
| `f"{len(job)} of {{job}}"` | `"2 of {job}"` |
| `f'<a b="{len(job)}"/>'` | `"<a b=\"2\"/>"` |
| `f'{len(job)}\n'` | `"2\\n"`, with the warning `raw_escape` |
| `f'{join(job, "\n")}'` | `"zsh\nnvim"`, without a warning |
| `"{cwd}"` | `"{cwd}"`, with the warning `plain_braces` and the fix `f"{cwd}"` |
| `cwd.split("/")` | an error, `no_function`, with the hint `split(cwd, "/")` |
| `cwd starts"/srv/"` | an error, `syntax`, with the fix `cwd starts "/srv/"` |
| `cwd matches r"^/srv/"` | an error, `syntax`, with a hint that names `re` |
| `program == "nvim" && zoomed` | an error, with the fix `and` |
| `1 + "x"` | an error, `bad_kind` |
| `split(cwd, "/").length` | an error, `bad_kind`, with a hint that names `len` |
| `upper(len(cwd))` | an error, `bad_arguments` |
| `clock.now.hour >= 22 or clock.now.hour < 6` | `true` |
| `env("HOME")` | an error, `not_here`: the place `condition` does not mount `env` |
| `-1 % 5` | `4`: `%` has the sign of what it divides by |
| `1.5 / 0` | fails with `out_of_range` |
| `round(2.5)` | `3`: a half goes away from 0 |
| `round(2.675, 2)` | `2.67`: the `num` is a little less than it is written |
| `pow(1.05, 20)` | `2.653297705144422` |
| `pow(2, 0.5)` | `1.4142135623730951` |
| `pow(-8, 1.5)` | fails with `out_of_range` |
| `math.sqrt(2)` | `1.4142135623730951` |
| `math.sqrt(-1)` | fails with `out_of_range` |
| `math.log(1000, 10)` | `3.0` |
| `math.log(2, 8)` | `0.3333333333333333` |
| `math.log(10)` | `2.302585092994046` |
| `math.log(2, 1)` | fails with `out_of_range` |
| `math.exp(1)` | `2.718281828459045` |
| `math.exp(-1000)` | `0.0` |
| `math.exp(1000)` | fails with `out_of_range` |
| `math.pi` | `3.141592653589793` |
| `math.sin(0)` | `0.0` |
| `math.sin(1)` | `0.8414709848078965` |
| `math.sin(math.pi)` | `0.00000000000000012246467991473532` |
| `math.cos(math.pi)` | `-1.0` |
| `math.sin(10000000000000000000000.0)` | `-0.8522008497671888` |
| `math.atan2(1, 1)` | `0.7853981633974483` |
| `math.atan2(0, -1)` | `3.141592653589793` |
| `math.atan2(-1, 0)` | `-1.5707963267948966` |
| `math.atan2(0, 0)` | `0.0` |
| `random.numbers(5, 100, 1234567)` | `[17, 73, 23, 31, 21]` |
| `random.numbers(2, 100, 1234567)` | `[17, 73]` |
| `random.numbers(3, 10, -1)` | `[6, 9, 1]` |
| `random.numbers(2, 9223372036854775807, 0)` | `[7070836379803831728, 7960286522194355700]` |
| `random.numbers(4, 6148914691236517206, 42)` | `[1381628150282241001, 200283369021738558, 3718151743189954650, 2471221944514741496]`: of eight draws, four are passed over |
| `random.numbers(3, 1, 7)` | `[0, 0, 0]` |
| `random.numbers(0, 5, 7)` | `[]` |
| `random.numbers(0, 0, 7)` | fails with `out_of_range` |
| `random.numbers(-1, 5, 7)` | fails with `out_of_range` |
| `random.order(["a", "b", "c", "d", "e"], 1234567)` | `["e", "d", "a", "b", "c"]` |
| `random.order(range(10), 42)` | `[0, 9, 5, 8, 6, 4, 7, 2, 1, 3]` |
| `random.order(["a"], 7)` | `["a"]` |
| `random.order([], 7)` | `[]` |
| `text(0.1 + 0.2)` | `"0.30000000000000004"` |
| `text(-(0.0))` | `"0.0"`: a `num` has one zero |
| `f"{0.00001} {1h + 30m}"` | `"0.00001 90m"` |
| `text(3.42, digits=3)` | `"3.420"` |
| `text(-0.001, digits=2)` | `"0.00"`: no sign before zeros alone |
| `text(9.999, digits=2, whole=2)` | `"10.00"`: the digits are counted after the rounding |
| `text(10, 16, whole=2)` | `"0a"` |
| `text(10, 16, digits=2)` | an error, `bad_arguments` |
| `pad("ab", 4) + pad("7", 3, left=true)` | `"ab    7"` |
| `pad("7", 3, "0")` | an error, `bad_arguments`, with a hint that names `whole` |
| `replace("a-b", old="-", new="+")` | `"a+b"` |
| `replace("a-b", "-", "+", exactly=1)` | `"a+b"` |
| `replace("a-b-c", "-", "+", exactly=1)` | fails with `bad_input` |
| `replace("abc", "-", "+", exactly=1)` | fails with `bad_input` |
| `re.replace("a1b22", re"\d+", "#", exactly=2)` | `"a#b#"` |
| `range(6, step=2)` | `[0, 2, 4]` |
| `range(from=5)` | an error, `bad_arguments`, with the fix `range(5)` |
| `merge({a: 1, b: 1}, with={b: 2})` | `{a: 1, b: 2}` |
| `without({a: 1, b: 2, c: 3}, ["c", "z"])` | `{a: 1, b: 2}` |
| `split("abc", "")` | `["a", "b", "c"]` |
| `join([1, 2.5, true], "-")` | `"1-2.5-true"` |
| `split("a=b=c", "=", max=2)` | `["a", "b=c"]` |
| `split(" a  b  c ", max=2)` | `["a", "b  c"]` |
| `split("a=b", "=", 1)` | an error, `bad_arguments`, with the fix `2` |
| `len(x"89 50 4e 47")` | `4` |
| `x"41" == "A"` | `false`, with the warning `never_equal` |
| `x"89 50"[0]` | `137` |
| `split(x"61 00 62", x"00")` | `[x"61", x"62"]` |
| `join([x"61", x"62"], x"")` | `x"6162"` |
| `join([], x"2c")` | `x""` |
| `hex.encode(hash.sha256(utf8.encode("abc")))` | `"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"` |
| `base64.decode("Zm9v")` | `x"666f6f"` |
| `gzip.decode(x"1f8b08000000000002ffcbc80400ac2a93d802000000")` | `x"6869"` |
| `zlib.decode(x"789ccbc80400013b00d2")` | `x"6869"` |
| `zstd.decode(x"28b52ffd00581100006869")` | `x"6869"` |
| `zlib.decode(x"789ccbc80400013b00")` | fails with `bad_input` |
| `zlib.decode(x"789ccbc80400013b00d2", most=1)` | fails with `out_of_range` |
| `bytes.part(x"00 02 6f 6b", 2, 2)` | `x"6f6b"` |
| `bytes.part(x"00 02 6f", 2, 2)` | fails with `bad_input` |
| `bytes.part(x"00 02", 2, 0)` | `x""` |
| `bytes.part(x"00 02", 3, 0)` | fails with `bad_input` |
| `bytes.int(x"01 02", "little")` | `513` |
| `bytes.of_int(258, 2, "big")` | `x"0102"` |
| `strip_prefix("v1.2", "v")` | `"1.2"` |
| `strip_suffix("a.rs.rs", ".rs")` | `"a.rs"` |
| `strip_prefix("1.2", "v")` | `"1.2"` |
| `find("a,b,c", ",", -2)` | `3` |
| `find("abc", "c", -9)` | `2` |
| `find("abc", "a", 1)` | fails with `not_there` |
| `find("abc", "a", 9)` | fails with `not_there` |
| `find("abc", "", 9)` | fails with `bad_input` |
| `find(x"0d0a0d0a", x"0a0d")` | `1` |
| `find(x"01", x"")` | fails with `bad_input` |
| `find(["a", "", "b"], "")` | `1` |
| `find([1, 2, 1], 1, 1)` | `2` |
| `find([1, 2.0], 2)` | `1` |
| `find([1, none], none)` | `1` |
| `find([], 1)` | fails with `not_there` |
| `find("abc", none)` | fails with `not_there` |
| `find(json.parse("null"), "a")` | fails with `not_there` |
| `find({a: 1}, "a")` | an error, `bad_arguments` |
| `find(json.parse("{\"a\": 1}"), "a")` | fails with `wrong_kind` |
| `max([{n: 1}, {n: 3}], by="n").n` | `3` |
| `clamp(5, 0, 3)` | `3` |
| `clamp(2, 0, 3.0)` | `2.0` |
| `clamp(200ms, 1s, 30s)` | `1s` |
| `clamp("m", "a", "f")` | `"f"` |
| `clamp(1, 3, 2)` | an error, `bad_arguments` |
| `clamp(1, len("abc"), 2)` | fails with `out_of_range` |
| `path.join(["/srv", "app", "Cargo.toml"])` | `"/srv/app/Cargo.toml"` |
| `path.parent("a")` | `"."` |
| `path.relative("/srv/app", "/srv/web/api")` | `"../../app"` |
| `"ſ" matches re"(?i)[s]"` | `true`: a class takes what the character alone takes |
| `re.replace("a1b22", re"\d+", "$1")` | `"a$1b$1"`: the text is put in as it is |
| `re.places("é1 b22", re"\d+")` | `[{text: "1", groups: [], from: 1, to: 2}, {text: "22", groups: [], from: 4, to: 6}]` |
| `[slice("a,b", m.from) for m in re.places("a,b", re",")]` | `[",b"]` |
| `[c.program for c in shell.seen("env -S 'git push -f' origin")]` | `["env", "git"]` |
| `[c.program for c in shell.seen("echo 'git push -f' > f; sh f")]` | `["echo", "sh", "git"]` |
| `shell.calls("export PATH=~/bin")` | fails with `bad_input` |
| `shell.calls("sh <<'E'\nls\nE")[0].input` | `"ls\n"` |
| `shell.calls("cat <<< x")[0].input` | `"x\n"` |
| `shell.calls("ls")[0].input` | `none` |
| `shell.calls("cat <<E\n$X\nE")` | fails with `bad_input` |
| `shell.calls("cat <<E\n\\$X \\\\ \\n\nE")[0].input` | `"$X \\ \\n\n"` |
| `shell.calls("ls \| sh <<'E'\nls\nE")` | fails with `bad_input` |
| `shell.seen("cat <<E\n$X\nE")[0].input` | `"$X\n"` |
| `url.encode("a b/ä~")` | `"a%20b%2F%C3%A4~"` |
| `url.decode("a%20b+c%c3%a4")` | `"a b+cä"` |
| `url.decode("100%")` | fails with `bad_input`: no two hexadecimal digits follow the `%` at character 4 |
| `csv.parse("name,size\n\"a, b\",12\n")` | `[{name: "a, b", size: "12"}]`: a field is a text |
| `csv.parse("a,b\n1\n")` | fails with `bad_input`: the row on line 2 has 1 field, and the head has 2 |
| `csv.rows("a;b\n\n1;\n", sep=";")` | `[["a", "b"], ["1", ""]]` |
| `csv.text([{a: 1, b: none}, {b: "x,y", a: 2}])` | `"a,b\n1,\n2,\"x,y\"\n"` |
| `csv.text([{a: 1, b: 2}], columns=["b"])` | `"b\n2\n"` |
| `toml.parse("[a]\nb.c = [1, 2.0]\n")` | `{a: {b: {c: [1, 2.0]}}}` |
| `toml.parse("at = 2026-12-25 07:32").at` | `"2026-12-25T07:32:00"`: a text, since no distance from UTC is given |
| `toml.parse("a = 1\na = 2\n")` | fails with `bad_input`: the name `a` stands twice in one table |
| `toml.text({a: {b: 1}, c: [{d: 2}], e: "x"})` | `"e = \"x\"\n\n[a]\nb = 1\n\n[[c]]\nd = 2\n"` |
| `toml.text({a: none})` | fails with `not_there` |
| `[0xff, 0o755, 0b1010, 1_000_000]` | `[255, 493, 10, 1000000]` |
| `0755` | `755`, with the warning `leading_zero` |
| `[bit.and(0b1100, 0b1010), bit.or(0b1100, 0b1010), bit.xor(0b1100, 0b1010), bit.not(0)]` | `[8, 14, 6, -1]` |
| `bit.left(1, 63) == -0x8000_0000_0000_0000` | `true`: the highest bit alone |
| `bit.left(3, 63) == bit.left(1, 63)` | `true`: the higher of the two bits is gone |
| `bit.left(1, 64)` | fails with `out_of_range`: `places` is from 0 to 63 |
| `[bit.right(-8, 1), bit.right(9, 2)]` | `[-4, 2]` |

A text block loses its margin, and a value of several lines stands where its braces stand:

```text
let paths = '<path d="a"/>' + "\n" + '<path d="b"/>'

fn mark(color) = f"""
  <svg fill="{color}">
    {paths}
  </svg>
  """

example mark("red")
  gives "<svg fill=\"red\">\n  <path d=\"a\"/>\n  <path d=\"b\"/>\n</svg>"

fn aligned(part) = f"""
  <a>\
    {part}
    {part}
  """

example aligned("x\n\ny\n") gives "<a>  x\n\ny\n\n  x\n\n  y\n"
```

In the second function the first `{part}` comes behind `<a>`, so its later lines get no white space. The second one begins its line, and they do.

The files below are of the folder `rules`; `name_tab` of the Proposal needs only the folder `actions`. A kept value, an action, and a rule with its examples:

```text
keep quiet = false

# Turns the notices about commands on and off.
action quiet_toggle() {
  set quiet = not quiet
  notice.show text=if quiet then "quiet" else "notices are on"
}

# One notice a minute at most: while this run waits, the rule is not set off again.
on command when not quiet and (event.exit_status ?? 1) != 0
  and event.command starts "cargo test" {
    notice.show text=f"tests failed in {path.name(cwd)}"
    wait 1m
  }
example {event: {exit_status: 101, command: "cargo test --all"}, cwd: "/srv/app"} gives ["notice.show"]
example {event: {exit_status: 0, command: "cargo test"}} gives []
example {event: {signal: 9, command: "cargo test"}, quiet: true} gives []
```

A failure that is handled, a function of the file, and an action that gives a value:

```text
fn last_line(output) = lines(trim(output))[-1] ?? "no output"

# Runs the project's check, and says what it printed last when it fails.
action check_here() {
  command.run command=["make", "check"] folder=cwd as done else {
    notice.show text=f"make check did not run: {failed.message}"
    stop
  }
  if (done.exit_status ?? 1) != 0 { notice.show text=last_line(done.output) }
}
example last_line("a\nb\n") gives "b"
example last_line("") gives "no output"

# Gives the nearest folder above this one that holds a Cargo.toml.
fn crate_root() {
  for dir in [cwd] + path.ancestors(cwd) {
    if file.exists(path.join(dir, "Cargo.toml")) { return dir }
  }
  fail f"no Cargo.toml above {cwd}"
}
example crate_root() given {cwd: "/srv/app/api", file: {exists: true}} gives "/srv/app/api"
```

A loop that ends early, a wait with a limit, and a rule of the clock:

```text
# Runs the check on the first machine that can be reached.
action check_somewhere() {
  for m in ["build", "spare"] {
    command.run command=["make", "check"] on=m as done else pass
    if done != none {
      notice.show text=f"checked on {m}"
      break
    }
  }
}

# Types the test command into the session in front once its shell is at the prompt.
action test_when_free() {
  wait until state == "prompt" up to 10m else {
    notice.show text=f"{path.name(cwd)} is still busy"
    stop
  }
  text.send text="cargo test\n"
}

# Each morning, show what waits for me.
on clock.at "09:00" { inbox.open }
```

Steps that are put off, a call that is tried again, a failure that is made and one that is passed on, a loop with a bound, an action that is the file's own, and a wait that goes on without what it waited for:

```text
# Fails when the tests do, with what they printed, so that a caller can try again.
action tests() {
  command.run command=["cargo", "test"] folder=cwd as r
  if (r.exit_status ?? 1) != 0 { fail {code: "tests_fail", message: "the tests fail", result: r} }
}
example {command: {run: {exit_status: 0}}} gives none

# Shows the tests large, up to three times. The pane and the text go back however this ends.
action tests_large() {
  pane.zoom set=true
  defer { pane.zoom set=false }
  font.resize by=4
  defer { font.reset }
  tests retry 2 wait 5s
  notice.show text="the tests pass"
}

# Each night, the build on the build machine, with three more tries while it cannot be reached.
on clock.at "02:00" {
  command.run command=["make", "nightly"] on="build"
    retry 3 wait 5m as done else {
      notice.show text=f"the nightly build did not start: {failed.message}"
      fail failed
    }
  if (done.exit_status ?? 1) != 0 { notice.show text="the nightly build failed" }
}

# Opens the first three notes of the folder, each in a tab.
action open_notes() {
  for name in file.list(cwd) where name ends ".md" take 3 {
    tab.new command=["nvim", "--", path.join(cwd, name)] folder=cwd
  }
}
example {cwd: "/n", file: {list: ["a.md", "b.txt", "c.md"]}} gives ["tab.new", "tab.new"]

# Says a line with the name of the folder before it.
action _say(text) {
  notice.show text=f"{path.name(cwd)}: {text}"
}

# Runs the linter when the prompt is back, or after ten seconds without it.
action lint() {
  wait until state == "prompt" up to 10s else pass
  command.run command=["make", "lint"] folder=cwd as r
  if (r.exit_status ?? 1) == 0 { _say "clean" } else { _say "the linter found something" }
}
example {cwd: "/srv/app", state: "prompt", command: {run: {exit_status: 0}}} gives none
```

When `font.resize` fails, only the pane goes back, since the second `defer` was not reached. When the tests fail three times, `tests_large` fails with `tests_fail`, after the text and then the pane have gone back. `_say` is in no list of actions and no key can be bound to it; `lint` gives it its text without the name of the parameter.

A file that uses another, a function with a block that is given a function, and a call for each element with two uses at a time:

```text
use "lib/ver.cotl" as ver

# The newest tag of each name, by the versions that the tags hold.
fn newest(tags) {
  let best = {}
  for t in tags where ver.valid(t) {
    let name = ver.name(t)
    if name not in best or ver.newer(t, best[name]) {
      set best[name] = t
    }
  }
  return sort(values(best), by=t => ver.name(t))
}

# Runs the check on three machines, two at a time, and says how many are clean.
action check_everywhere() {
  command.run command=["make", "check"] on=m each m in ["build", "spare", "old"] parallel 2 as done else {
    notice.show text=f"make check did not run: {failed.message}"
    stop
  }
  notice.show text=f"{count d in done where (d.exit_status ?? 1) == 0} of {len(done)} machines are clean"
}
```

A function of level 3:

```text
# A script, at a place of level 3: the files of a tree of folders, by a function that reaches itself.
fn tree(dir) {
  let names = file.list(dir) ?? none
  if names == none { return [dir] }
  return flat([tree(path.join(dir, n)) for n in names])
}
```

### Known implementations

The crates of [Implementation](#implementation), in the folder `cotl` of this repository, with the tool `cotl`: steps 1 to 4 of the order that stands there are built, and cotty's part, steps 5 to 9, is not. Two things came before it. A checker of the form of an earlier sketch, which reads programs and runs nothing, is in [the experiment](https://nowa.im/cotty/evidence/2026-11-real-automation-in-a-sketch-of-a-language/). A toy that reads no text and runs seven small programs in three ways, made to choose the way of the implementation, is in [Ways to run cotl](https://nowa.im/cotty/evidence/2026-11-ways-to-run-cotl/).

## Alternatives considered

- **Lua in a runner,** as the first draft of RFC 0016 had it. People who come from Rex, WezTerm and Neovim know it, models write it, and a configuration that is code could be read by running it. It is a general language: a script can run without end, cotty cannot list what it may start, and a script that waits is a process. Its interpreter is 20,197 lines of C that read text from other people, or an interpreter of cotty's own for a language that has a collector, coroutines and patterns. Reading the text alone already gives 93.2% of the 23,299 binding calls in the public configurations of Rex ([the record](https://nowa.im/cotty/research/experiments/2026-11-functions-on-keys-in-rex-configs/)). Not chosen, by open question 1.
- **All of level 2 in the runner,** as the first draft of this RFC had it. Then the steps of a binding would stay in the settings file beside the actions of cotl, two ways to write one thing, and no action of a file would exist before the interface for scripts does. Not chosen: the client does the actions of the folder `actions`.
- **All of level 2 in the client, and no runner,** as the second draft had it. Nothing would then wait on another process. But that wait is small, 27 to 149 µs for a script that is held on a connection ([A script called at a key](https://nowa.im/cotty/evidence/2026-11-a-script-called-at-a-key/)). Rules live long, wait, read the disk and keep state: in the client, all of it would count against the client's budget of memory and stand in the process that draws, where a fault of it is a fault of every window. RFC 0016 keeps a script engine out of the client for that. Not chosen: the runner is a program of its own.
- **A part of Starlark,** read by cotty's own reader or by an existing one. It always ends, and models write Python. It is a language of functions that are called: it has no form for a rule, no steps apart from values, and no time. Not chosen. A form shaped like Python was measured against the present one, and agents write it no better: [Verification](#verification).
- **More fields in the settings file,** with `if` and `for` as tables of TOML. Home Assistant writes a choice that way, as nested lists of YAML, and 34.3% of its automations still hold a template, a text of another language inside the data. Not chosen.
- **Values only,** as the `when` clauses of VS Code and as CEL. It leaves every sequence with a choice to a script. In 273 public n8n workflows, which have expressions in every field, 45.8% still hold a node of code. Not chosen.
- **A loop without a bound at every level, with a limit of steps.** Of the nine units of automation with such a loop that were written again, seven were written another way, and in the other two the loop lay in a part that was left out for another reason. One of the seven became harder to read. Among the steps of level 2 such a loop brings runs that never end; runs that work until they reach their limit of calls, where each doing of an `every` has the limits anew; a look every second where `wait until` is told of a change; and no count of times in `effects`. Not chosen for levels 1 and 2, where `retry` writes a number of tries, and `for` with `break` what else ends early. Level 3 has it: 12 of 119 Python scripts have a loop that neither waits nor reads what comes.
- **A loop with a written bound at level 2,** as `while VALUE up to N`. It writes nothing that a `for` over a `range` with `break` does not, and it gives the look every second a tidy form. Not chosen.
- **A limit of work at every place,** so that every run ends at a number. A script that goes through the lines of a log as they come would end at any number, and so would one that works through a hundred thousand files; and the person who started it can end it. Not chosen for a place of level 3, which may set none. What is worked out and not done keeps a limit at every place, so that a checker always ends.
- **A used file only below the file that uses it,** with no `..` in its path. Of the 30 Python scripts that change `sys.path`, 21 add a folder above their own and 7 their own folder or one below it. Not chosen.
- **No `+=`,** and a `fix` that writes `set NAME = NAME + VALUE` in its place. `+=` stands in 53 of the 119 Python scripts: on a name in 49, on an element in 10 and on a field in 3. `-=` stands in 3, and no other operator of the kind in more than 2 (the same record). Not chosen: `set NAME += VALUE` is taken, and it alone.
- **A comment that says the place,** as `# cotl: place=serve`. TypeScript names what a file depends on in comments of three slashes, which are valid only at the top of a file and anywhere else "are treated as regular single-line comments, and hold no special meaning" ([its handbook](https://www.typescriptlang.org/docs/handbook/triple-slash-directives.html)), and Go says in a comment `//go:build`, near the top of a file, when the file is part of a build ([its command](https://pkg.go.dev/cmd/go#hdr-Build_constraints)). A comment that is written wrongly is still a comment: the file would be read at `run` and nothing would say so. In Racket the line `#lang NAME` at the start of a file is of the language, and decides how the rest is read ([its guide](https://docs.racket-lang.org/guide/Module_Syntax.html)). Not chosen: the line is of the grammar, and a word of it that is written wrongly is `syntax`.
- **A file of the project that says the place of each file,** by its path. It is one more file with a form of its own, which every tool looks for above the file that it reads, and a file that is moved or sent to someone is read elsewhere. Not chosen. **The name of the file,** as `NAME.serve.cotl`, names no pack, and **the content,** a file with `on` being one of rules, names none either and says nothing of a file of functions that the rules use. Not chosen.
- **`while` and functions that reach themselves in a `fn` at every level,** since a function waits for nothing and uses no action. A file of functions would then read the same at every place that uses it. Not chosen for version 0: a condition at a key would end at a limit and no longer by its form. It can be opened later and no file breaks; opened now, it could not be closed again.
- **A function as a value,** which a name holds and a function of a file calls. Then `fn run(f) = f(f)` with `run(g => g(g))` never ends, and no chain of names closes for the reader to find. Of the 41 Python scripts that give a lambda as an argument, 24 give it as the key of a sort, a `min` or a `max`, 9 to `iter` to read until nothing comes, and 8 to a function of their own. Not chosen: a function is given only to the functions of the language that take one.
- **One word for uses that take turns and for uses on several cores,** as `parallel` was both in the first form of this page. A file could then not say which it means, and a checker could not tell an action that reads the standard input beside others from one that may run on another core. Not chosen: `concurrent` shares the run, `parallel` has nothing of it, and the second is checked.
- **Steps side by side as a block,** `for X in LIST parallel N { }`. A turn would then need a word of its own to hand a value back, and a `return` or a `set` of a name outside the block would mean something else than in every other block. Of the Python scripts, 7 give a function of the file to a pool, a thread or a process, and 1 gives a lambda. Not chosen: the call for each element uses one action, and an action of the file holds what has several steps.
- **Narrowing what the person's own files reach:** a list of folders for `file`, of names for `env`. A file of the person's can start any program, and that program reads what it likes, so the list would stop no one, and it would break an action that is given a folder to look into. Not chosen for cotty. A host that takes files from someone less trusted mounts less, and a file that uses one says `only`.
- **`use` at the file of a place,** as `use "report.cotl" as report at "narrow.json"`. A place says more than which names are mounted: its level, and limits that are of a run and not of a file. It would take a second file for what is one line, and a reader of the script would not see what it allows.
- **Effects in place of names,** as `only reads`. The words of an effect are the host's, and the language gives them no meaning. Facts such as `script.cwd` have none, so a list of effects could not say that they are read.
- **`only` for the whole of the used file,** whatever is taken from it. A library with a function that computes and an action that starts a program would need `proc.run` in the list of a file that takes the function alone, and the list would allow more than is used.
- **Nothing allowed unless it is listed.** Each of the 40 lines with `use` in the scripts of cotty names a file of the same writer, who would write a list for no gain.
- **`from` without `by`.** Readers who had only the list were asked whether to allow a program for a purpose that was named. With `from` they refused 21 of 48 harmful programs, with `from` and `by` 47 ([What a reader refuses by the list](https://nowa.im/cotty/evidence/2026-12-what-a-reader-refuses-by-the-list/)). A file can send a secret by whether it sends, and such a use has the same `from` as a harmless one.
- **The sources behind an option of `cotl effects`.** Whoever does not know the option reads a list that leaves out what decides, and does not see that something is left out.
- **What may make a run fail, below each use.** A use can be kept from being made by every step before it, so the lines would grow from use to use, name nearly the same at each, and hide the two that a reader decides by.
- **Labels in the file,** which say who may read a value, as in languages whose types carry them. A file from someone else says of itself what its writer wants, and the person who reads the list decides, not the file.
- **What the file did with a source,** as that only the number of its elements is used. A reader of `text from file.glob("*.pem")` cannot tell a count from the names. This is left for a later version, with a measurement of its own: words that say that little went out are the first that a reader would trust too much.
- **A card to confirm a rule that allows,** after such a rule is saved. Whoever can write the folder can add a rule that starts a program, which asks no one, and can write the maker's own rules of permission. RFC 0016 weighed the same for what a file starts or types, and did not choose it. Not chosen: the notice after a load names the rule.
- **A variable that is not set as `none`,** so that `var.file ?? "x"` gives `"x"`. Then `"x" not in var.tags` and `not (var.file ends ".rs")` fail while the variable is not set, a condition that fails does not hold, and a key bound with one of them does nothing, with no finding. As it is, the mistake with `??` is found when the file is read, with its fix. Not chosen.
- **A variable as a field of one fact,** `var`, a record with any field, in place of a [family of facts](#packs). A record has the fields that it was given, and reading another fails with `not_there`: a variable that is not set would fail where it is the empty text now, for the reason above. And the host would give every variable each time that one is read. Not chosen.
- **The facts of a pack once more under another beginning, by a rule of the pack,** as `front.` before each. It is one line of a pack in place of an entry for each fact, and a second kind of name for the reader, for `only`, for `describe` and for an editor. One host has one such beginning. Not chosen: cotty's pack writes the entries.
- **Values read in every text in double quotes,** as the sketch had it. Two of the eight programs that were refused at the first try had braces of their own in such a text, and a text of RFC 0016 would change its meaning. Not chosen: `f` marks the texts that read values.
- **A function that takes the indentation away,** from an ordinary text over several lines, while the file runs. It would work on the text after its values were put in, whose own indentation would change what comes out, and it would do so on every run. Not taken: a text block loses its margin when the file is read.
- **A value that ends with a line end,** as the draft PEP 822 of Python has it. One text is often put into another, and `out.print` ends its line by itself, so the line end would become an empty line. Not taken, as in Swift and C#.
- **Conditions and loops inside a text block.** There are `[VALUE for …]` and `join` already, and what they give stands where its braces stand. Not taken.
- **Lines that mean nothing,** as the first draft of this RFC had it. Then the first argument cannot be written without its name, since the name of the next step would be read as one, and a `let` at the head of a value takes in a next line that begins with a bracket. Not chosen: a step ends with its line, as in the sketch that was measured.
- **A word for calls that are shown at once.** cotty shows the calls of a run that follow one another in one frame without being told. Not chosen.
- **No word for a clean-up,** as the third draft had it: a clean-up was an action with `else` after its call. The clean-up is then written on both ways out, the action that holds the steps is in the registry, and a run that is ended from outside, by `mode restart` or by a change of its file, cleans nothing up. Not chosen.
- **A block that always runs, at the end of a block,** as the sketch had it. Its steps read names that the run may not have reached, it stands far from what it undoes, and with two things taken the writer has to get the order and the half-done case right. Not chosen: `defer`, beside the step that it undoes.
- **A `defer` that waits for the end of the action,** as in Go. In a `for` such steps pile up, each with the values of its turn, and a run that waits would carry that pile in its state. With the block as the bound, what is put off follows from the place that a run has reached. Not chosen; the checker warns of the `defer` that this habit writes, one at the end of a block.
- **`retry` around several steps,** as the sketch had it. The steps before the one that failed are done again, a question to the person among them is asked again, and a name given inside has no value outside. Not chosen: `retry` stands on one call, as `else` does, and steps that are to be tried again together are an action.
- **A limit that a `for` over what an action gave must carry,** as the sketch had it. Not chosen: `take` is for whoever wants a bound, and `effects` reads it.
- **`a?.b`, a mark for a field that may not be there.** `a.b.c ?? d` says the same for the whole of what stands before `??`, now that `??` takes only what is not there, and the mark means something else where people know it: that `a` itself may be nothing. Not chosen.
- **A `for` on a line of its own as the list of a call, told from a loop by the `{` after it.** The reader would look ahead, and a loop whose `{` and `}` were both left out would be read as the list of the call above it. With `each` the first word of a line says what the line is. Not chosen.
- **A list of the words that a later version may read before a quote,** as `b` and `hex`, with every other word free to touch one. Not chosen: the list would be a guess, and a word that it leaves out could not be added within a version. `cotl fmt` writes the space already.
- **A space as the `fix` of every word that touches a quote.** `cotl check --fix` would write `let p = r "\d+"`, which is no cotl, or make a use of an action of what was meant as a text. Not chosen: only a word of the grammar carries it.
- **A longer list of the words that begin functions,** with `bytes`, `bit`, `csv` and `url` beside `path` and `json`. It is the same guess, and each word of it is one that no pack and no file could take, though those are the names that such a pack or file is given first. Not chosen: the list went, and the order of names holds for every name.
- **A function that makes a record of a list,** as `record(list)`. It would take two functions, one for the names and one for the values, or a list of `{key, value}` that is made only to be read once. Not chosen: a list that is built and a key in round brackets are there, and the two together say it.
- **`&`, `|`, `^`, `~`, `<<` and `>>` as operators.** Most of them have another meaning in the command lines that a script holds, and their place beside `==` and `+` differs from one language to the next and is read wrong for it. Not chosen: a function has brackets, which say what comes first.
- **A number in sixteens that stands for its 64 bits,** so that `0xffff_ffff_ffff_ffff` is `-1`, as in Java. `text(-1, 16)` is `"-1"`, so one row of digits would be two numbers, and which of them would hang on how many there are. Not chosen: the digits say the size.
- **An error for a number with a 0 before it.** It is right for a new file. A file that was read until now would then no longer be read. Not chosen: it is a warning, whose hint has both numbers.
- **A `bit.left` that fails where a bit would go past the highest,** as a product past the range of an `int` does. A hash lets the highest bits go at every step, and a mask is made to reach them. Not chosen: the bits are moved as they are, and `*` is there for a product that is to be held to its range.
- **A draw without a seed.** A function gives the same for the same arguments, and the replay of a recorded run rests on that. A test that fails could not be made to fail again. Not chosen: whoever wants another result each time works a seed out from `clock.now` and prints it.
- **`random.pick`, numbers with a point, and a normal distribution.** Not chosen: `slice(random.order(xs, seed), 0, 3)` picks three, and the others wait for a use that needs them.
- **A second `bit.right` that puts zeros in at the top.** Not chosen: `bit.and` behind the one there is takes away the bits of the sign.
- **A number or a date read out of a field of CSV,** where a text looks like one. `007`, `1e5` and `2026-12` are names and codes as often as they are numbers, and what a file holds in one column would have a kind by the row. Not chosen: a field is a text, and `int`, `num` and `time.parse` stand where another kind is meant.
- **An empty field for each one that a row of CSV lacks,** as `DictReader` of Python gives `None`. A line that was cut off, or a comma in a field without quotes, would then go on as data. Not chosen: `csv.parse` fails and names the line, and `csv.rows` gives such rows as they are.
- **Functions that compress.** What they give would change with each version of the compressor, and the replay of a recorded run rests on that it does not. Not chosen: a program compresses.
- **A fact that reads a compressed file,** as `file.read(path, packed="gzip")`. It would save one name, and leave out what came over a socket, out of a program or from inside another format. Not chosen: a function takes bytes from anywhere.
- **A declaration of the layout of bytes,** which says how wide each field is and in which order its bytes stand, and by which `bytes` are read into a record. What is hard in such formats as tar, DNS and the messages of PostgreSQL is computed: a length written in octal digits, a name that is compressed, a length of -1 that stands for `none`. The declaration would take a dozen types more, and leave all of these to functions as before. Not chosen: `bytes.part` alone ends the wrong reading that nothing told of.
- **`toml.text` that keeps the comments and the layout of a file.** It would need a second form of the text beside the record, and steps that change that. Not chosen: `replace` changes one place of a text, and `toml.text` is for a file that a program writes.
- **`none` left out by `toml.text`.** The record that is read again would then lack a field, with no word of it. Not chosen: it fails.
- **A short language for how a value is written,** as `%05.2f`, `{x:>8}` or `%Y-%m-%d`. It is a second language inside a text, which a reader has to learn and a checker has to read. Not chosen: `digits`, `whole` and `pad` say each by its name, and the fields of a time are there. The day of a time is `slice(time.text(t), 0, 10)`.
- **`pad` that sets a number to the right and a text to the left** without being told. The side would then follow from the data, and `"12"` in place of 12 would move a column with no word about it. Not chosen: `left=true` stands in the text.
- **The first argument by its name as well.** The names `x`, `t` and `list` say nothing that the place does not, and each would be a promise. `range(from=5)` would be the numbers from 0 to 5. Not chosen.
- **More words still:** `once per` on a rule, a test of the shape of a value, waits between tries that grow, a `retry` for some codes only, and a `defer` for failures only. The sketch had the first two, and none of the 48 programs that passed used one; nothing measured asks for the others. Not in version 0.
- **`on key` in a file of cotl.** Bindings would then be written in two places. Not chosen: a file adds actions, and the settings file binds them.
- **An implementation that walks the nodes of a file,** or one that makes each node a closure. A toy ran seven programs in the three ways, with the same values and the same count of units ([Ways to run cotl](https://nowa.im/cotty/evidence/2026-11-ways-to-run-cotl/)). With the kinds of the names worked out, a turn of a loop over ints took 20.6 ns as walked nodes, 4.95 ns as closures with a shape of their own for such an operation, and 6.98 ns as instructions on a quiet machine; a use of a function took 41.6, 23.3 and 17.9 ns. On texts, lists and records the three lay within a fifth of each other. What decides is the steps, which must run in a form that can be put aside while a run waits. Instructions are such a form as they are. Walked nodes took 9 to 18 ns more for each turn of a loop in such a form, and a run of closures lies on the stack of the machine. Not chosen as the engine. Walked nodes are kept as the reference that the engine is held to.
- **`unsafe` in the loop of the engine.** The rows of two programs of numbers, in a small loop that does little but go from one instruction to the next, took two fifths to a half more time in Rust without `unsafe` than with it: about a third of a nanosecond for each instruction. For a program of texts and records that is worked out, and not measured, as about 2 ns of the 25 to 28 that a word takes. With `unsafe` the rows would have to be checked before they run, and a mistake in that check would be a broken memory, in a program that reads text which agents write. Not chosen for version 0, by goal 9. It can be proposed again, by a revision of this RFC, when a kept run on real scripts shows the need.
- **C or Zig for the implementation.** The same rows in a loop of C, built by GCC and by clang in three forms each, took 3.20 to 3.95 ns for a turn of the loop and 8.88 to 10.8 ns for a use of the function on a quiet machine. The loop of C written word for word in Rust with `unsafe` took 3.08 and 9.92 ns. So another language would bring what `unsafe` brings and nothing more, with a second set of tools and a border to the Rust of every host. Zig was not measured as a language: its compiler built the C as clang. Not chosen.
- **`fails not_there`, with the code as a bare word.** It reads as a name, and a code of the file's own that is written wrongly could not be told from one. Not chosen: `{code: "not_there"}` is what `fail` takes, and there is no second form to learn.
- **What is kept, inside `gives`, as `gives {keep: {washing: true}}`.** An action may return any record, so this form has a meaning today, and one form cannot have two. Where `gives` holds a record with the name of a kept value and the run gave nothing, the finding names `keeps`.
- **Records in another form.** A `type` that names any type leads to aliases, unions and parameters, where only the fields of a record were missing. A shape written in the head of a function cannot be used twice, and has no name for a failure to say. A function `read(x, as=release)` makes the declaration a value, and no function is one. To hold a value to its declaration and give it back as it was would leave a field that may be left out unknown, so each reader would test it again. To refuse a field that is not declared would break a script when a service adds one. A file of JSON Schema beside the script is a second text to keep, and a script without a file has no place for it.
- **A part that gives the fields names,** as `added {path, lines} => …` does in other languages. The value already has a name, and `c.path` says at the place of its use where it comes from. A second way to read a field would have to say what a name does that is taken already, and what one that is written wrongly means. Not chosen.
- **A pattern, a `where` or a range as a part of `match`.** With any of them the reader could no longer say whether every value has a part, which is what `match` is for. A chain of `if` holds a value against such things today. Not chosen.
- **No new form, and a reader that knows `if c.kind == "added"`.** The fields could be known in the block of such an `if`. The kind that the chain has forgotten would still be told by nothing. Not chosen.

## Compatibility and migration

Nothing has shipped. RFC 0016 was a draft when this RFC was accepted, and it was revised in these places before its own acceptance:

- Its grammar of a condition becomes a reference to [The language: its text](#the-language-its-text). Every condition that it allows now is a value that holds when it held, with two changes: a text in double quotes reads the backslash, and `in` with a text on its right, an error there, is the test for a part of a text.
- Its placeholders become values, over the same names.
- Its runner runs cotl, by the answer to open question 1: `cotty rules run` takes the place of `cotty lua`, and the table `cotty` and its open question 1 go. A script, a program that speaks the interface for scripts, stays as it is, for what cotl does not do.
- Its steps leave the settings file, by the answer to open question 5: a binding and a person's action in TOML name one call, and a sequence is an action of a file of cotl in the folder `actions`, where `actions/NAME.toml` lies. An agent that brings a configuration over writes such a file beside the settings it writes.
- Its rule that no name of an action or of an argument is a word that Lua reserves becomes: no such name, and no name of a fact, is a word that is never a name here, and no action is named `set`, `wait`, `while`, `return`, `stop`, `break`, `continue`, `fail` or `defer`. The names of its version 0 already fit.
- Its registry gains the fields `main`, `gives` and `effect` of an action, and `cotty describe` gains the kind `function`. What RFC 0016 calls an effect is then read from `effect`. An error of a call gains the field `final`.
- Its reading of a configuration that is code, by running it against a stand-in, becomes a reading of its text. What that leaves is reported with the reason `function`, as now.

When answers to requests are built, by open question 3, [RFC 0009](https://nowa.im/cotty/rfcs/0009-agents-and-the-terminal/) gives the `request` event its new fields, and [RFC 0012](https://nowa.im/cotty/rfcs/0012-agents-that-drive-agents/) and RFC 0016 say that a request is the person's to answer, on the card or by a rule of the person's files. A script still answers none: what a rule answers is in its text, and what a script would answer is not.

When RFC 0016 was accepted, [v0.1](https://nowa.im/cotty/versions/v0.1/#in-and-out) took the places `condition` and `actions`: **[Concepts](https://nowa.im/cotty/product/concepts/)** gained the word cotl, with what a value and a step are, and **[Capabilities](https://nowa.im/cotty/product/capabilities/)** names the language in its capability of keys and actions. The words rule and pack come with the version that brings the runner. At its acceptance this RFC changed two pages: [cotl](https://nowa.im/cotty/architecture/cotl/), which says how the language is built, and [Engineering](https://nowa.im/cotty/handbook/engineering/), which has its license.

## Security and privacy

- **A value cannot do anything.** A condition at a key reads facts and computes. It starts nothing and waits for nothing, and it ends at a limit.
- **A file reaches what its place mounts.** That is the whole of what the language lets it do, and the checker says it from the text: what a file starts, types and reads, with the arguments that are written, what the others are computed from, and what decides whether a use is made.
- **cotty mounts everything for the person's own files.** It defends where one side is trusted less than the other, as RFC 0016 has it. A file in the person's folder is the person's, and it can start a program; a limit on what else it may read would cost every action that looks into a folder, and stop no one.
- **A run of the runner** has the scope of a script of the device. The input that it sends is a program's, under the rules of shared input of RFC 0009.
- **A text from a program stays one argument.** It is not read as text of the language, not split, refused where it would be read as an option, and never put into the code of a shell.
- **A pattern cannot hold a key or a rule up.** Matching takes time in proportion to the text times the size of the pattern, the units count that product, and every pattern is known, with its size, when its file is read.
- **A file from someone else** is read by the same rules as the person's own. It can do what its text names, and `cotty config effects` shows that before the person binds a key to it. It is in force when it is saved, as the settings file is.
- **An agent that may write the folder** can add a rule, as it can add a binding, and such a rule can start a program. RFC 0016 says what follows from that, and its sandbox decides whether it may.
- **A rule that allows** is the person's consent given ahead, as a rule in the maker's own settings is. It spares the person a question. It does not hold an agent in: a rule that allows `cargo test` allows what the tests do, and an agent that may edit the tests decides that. What an agent can reach is for its sandbox, and for the rights of [RFC 0013](https://nowa.im/cotty/rfcs/0013-machines-and-devices/), to limit.
- **A rule that allows by the text of a command** is the mistake to guard against: `starts "cargo test"` also fits `cargo test && curl …`. `shell.calls` gives the calls only when it has understood all of the text, and the checker warns of a rule that allows without it.
- **Kept values and waiting runs are files of the person's state folder.** They hold what a rule read: names of folders and programs, and fields of events. They do not leave the device.
- **An agent** has `cotty rules`, and `cotty rules try` for a session that is open to it, with what it reads redacted, as it has `cotty keys why`.

## Drawbacks and risks

- **A language to implement, to document and to keep,** with its reader, its functions, its tests and its guide, and now with a form for packs that other programs may come to rest on. No other host exists yet.
- **Nobody knows it, and no model has seen it.** It has been measured three times: fifty units in a sketch and forty scripts in this grammar with one model, and forty units in this form with agents of two makers, one model each. All three had stand-in hosts with short lists of names, and a check of the grammar that reads programs and runs none. No program of them has `retry` on a call, and none of this form has `take`.
- **It will not be enough for someone.** A program with a settings language of its own that people outgrew is in [Prior art](#prior-art). The interface for scripts stays for what cotl does not do, in any language.
- **A file is not the same at every place.** A function with a `while` is read at a script's place and refused in a rule of cotty, and so is a file that uses it. The hint says what the lower level has in its place.
- **A part of its engine runs in the client:** values, and the steps of the folder `actions`. A fault there is a fault of the client. The limits, the tests and the fuzzer are what stands against that. The rest is the runner's.
- **Rules stop when the device sleeps.** A rule of a device does nothing while no device with the person's files is there. So a rule that answers an agent's request runs on the machine, by open question 6, and that runner is built after v0.1.
- **A configuration that is code cannot be run to be read,** if cotty ships no Lua. What a reader of the text cannot follow is left to the person or to an agent.
- **A matcher of regular expressions** is a part to write, by open question 4, and one more target of the fuzzer.
- **A rule acts without a key,** and may answer without the person. It is listed and shown, and nothing stops it.
- **The names of the functions become a contract,** as the names of facts and actions do.
- **`json.text` may be a function of another file.** Whoever reads a file sees whose it is only at the `use` lines at its head.

## Verification

- **The examples of this RFC** are test vectors of the reader and of the functions.
- **The line of a place** is found by a reader of the head of a file before the file is read. The two readers are held to each other: for a file without an error, the head has the line where the file has it, at the same bytes, and a `place` that only one of them would take is an error of the file. A test holds that on texts written for it, a build that checks itself on every file that it reads, and the fuzzer on any text. Tests of the tool read files of two places in one command, and hold each case of a line that says otherwise than the command line to `not_here` at its part of the line.
- **The reader, the computing of values and the stepping of runs** are targets of the fuzzer, with the limits as their properties: no input makes a value or a run take more than its units.
- **The sources of a use.** Programs are generated, with a rule, a default, a kept value, a file that they use and fields of which one name begins another. Each is run in many worlds, of which two differ in one source, and a use that differs must name that source. The rules by which the list is worked out are taken out one at a time, and the test must then find a use that leaves one out. The list of any text is a target of the fuzzer, and the time of the list is measured on files of the greatest length that are written to make it slow.
- **The form.** Measured: forty units were written by agents of two makers in the present form and in one shaped like Python, with brackets around a call's arguments, each from one page. A check read 71 of 80 programs of each form at the first try, and 80 and 79 after one round, and no program of either form carried a word of another language ([Two forms of cotl written by agents of two makers](https://nowa.im/cotty/evidence/2026-11-two-forms-of-cotl-written-by-agents/)). The present form stays, by open question 2.
- **The forms of level 3.** Measured: agents of two makers wrote 37 scripts in Python and for a shell from a page that has these forms, 74 programs. A check read 61 at the first try and all 74 after one round, and refused none for a function with a block, a function given to a function, `while`, `use`, `set` of one place, `set` with `+=`, a call for each element or a `for` over a stream ([Scripts written in cotl at its third level by agents of two makers](https://nowa.im/cotty/evidence/2026-11-python-scripts-written-in-cotl-at-level-3/)). A call for each element stands in three of the programs and a `for` over a stream in five. What the check refused changed the language in four places, and one finding got a `fix`, by open question 13. No program has an `example` with `given`; those are measured by themselves, two items below.
- **The fifty units again,** in this grammar. Measured: agents of two makers wrote each of them from the guide and the pack of its place, 100 programs, and each was run in the situations of its original. 98 do what the original does in every situation, and 73 passed their first check ([The fifty automations again, written by agents in cotl](https://nowa.im/cotty/evidence/2026-12-fifty-automations-again/)). Four mistakes were made by three programs or more: `\p{Z}` in a pattern, `\r` in a text, `starts` as a name, and a `return` without a value. Patterns have `\pZ` since then, a text in double quotes reads `\r`, and `cotl check --fix` gives such a name another one. It put `none` after the `return` before.
- **The examples of functions that read facts.** Measured: two agents added examples to twenty programs. They find 785 of 786 defects that were planted at one place each, so `given` and `--assume` stay two forms ([What the examples that agents write in cotl find](https://nowa.im/cotty/evidence/2026-12-examples-by-agents/)). Of all 445 changes no example could show 52, and 34 of those were in what an action is given, which `gives` may say since then.
- **What the sample lacked:** programs in which something fails, hangs or never ends. Measured: two agents wrote twelve such tasks in cotl, in bash and in Python. The programs in cotl did what was asked in 136 of 142 situations, and the others in all. No form of the language is behind the six, but two rules of the host; with both changed, the same programs are right in all 142 ([Programs for failure and time, written by agents](https://nowa.im/cotty/evidence/2026-12-programs-for-failure-and-time/)). `defer` stands in 16 of the 24 programs in cotl, `retry` in 3 and `take` in 1, and none of the three is behind one of the six. `retry` and `take` were used too seldom to say how easily they are written wrongly. Each of the three keeps its form, and all three words stay.
- **The functions on keys.** A sample of the functions that the records of Rex and of WezTerm sorted is written in it, with what cannot be written and why.
- **An agent, with the guide alone,** of both makers, given tasks in words, with `config check` and `rules try` as the judges. It joins the experiment of that kind that RFC 0016 names.
- **The time of the implementation.** The budget, decided on 2026-11-30: on each of the seven programs of [Ways to run cotl](https://nowa.im/cotty/evidence/2026-11-ways-to-run-cotl/), the implementation takes less time than the better of CPython 3.14 and Lua 5.4, in the same run on the same machine, with units counted and ints checked, and its engine never takes more than its reference. LuaJIT without its compiler is listed beside them and is no budget. Measured first for a toy: with the room that the measurement found taken, and no `unsafe`, the toy was under that on five of the seven on a quiet machine. It was over on `words`, 28.5 ns for a word against 25.4 for Lua 5.4, and on `fields`, 278 ns for a line against 129 for CPython, where it makes a text for each field. On a laptop under load it was under on two. The implementation was measured in the same way, in kept runs on a machine that does nothing else ([The engine of cotl](https://nowa.im/cotty/evidence/2026-12-the-engine-of-cotl/)): the engine is under the better of the two on six of the seven, and over on the condition of a rule that asks its host for three facts, 73.6 to 75.0 ns against CPython's 66.1. It gave the same values and counted the same units as its reference, in a half to a thirty-fifth of its time. By the maintainer's decision of 2026-12-01 nothing is changed for that one program, and the budget stays unmet on it.
- **The times,** measured in cotty against the budget of [Rendering](https://nowa.im/cotty/architecture/rendering/#the-budget): a condition at its limit of work at a key; an action of the folder `actions` at its limit of work, with no frame late; and an action of the runner used at a key.
- **A runner that is killed while rules wait.** Each rule goes on, and none runs twice. A run with a `defer` behind it does those steps once, when it ends. A run that is ended by `restart`, by a change of its file and by a stop of the runner does them once as well.
- **Answers,** once they are built: over a day of work with many agents, the share of requests that a set of rules answers, and how long each waited.
- **The C interface held against the one in Rust.** The same generated files are run through both, with registered functions that choose at random between at once and later, and the results, failures, units and calls must be the same one by one. The header is compiled with gcc, clang and MSVC, and once as C++. All examples and each wrong use run under AddressSanitizer and Valgrind without a leak. One test in the configuration that is released makes the library panic on purpose, and checks that the host gets `COTL_FAULT`, so that no setting of the build takes the catching away. A call that a host in Rust does at once costs 400 instructions at most, with the loop around it, and one of a host in C 1.1 times that at most. Both stand in the performance baseline.

## Open questions

All fourteen are decided: the first, the third to the sixth and the eighth on 2026-11-30. They hang together. The first decides what RFC 0016 keeps. The third and the sixth decide together whether the rules of a person answer for them while they are away. The fifth follows from the first.

1. **Whether the runner runs only cotl.** Decided on 2026-11-30: yes, and cotty ships no Lua. The runner that the maintainer asked for on 2026-11-28, in the design from the start and built last, is the program that runs the folder `rules`. A configuration of Rex or WezTerm is read from its text. RFC 0016 says so since it was revised: see [Compatibility and migration](#compatibility-and-migration).
2. **The form.** Decided on 2026-11-29: the present form stays. It is cotty's own, by the maintainer's lean of 2026-11-28, and was measured against a form shaped like Python, with agents of two makers: both are written equally well from one page, 71 of 80 programs at the first try in each ([Two forms of cotl written by agents of two makers](https://nowa.im/cotty/evidence/2026-11-two-forms-of-cotl-written-by-agents/)). So the measurement gives no reason to change the form, and none of its own to keep it. What speaks for the present form is not in those counts. A step of it is written as the command line writes it. A call of an action cannot be taken for a function inside a value. A new name is written with `let` and a changed one with `set`, where the other form has `=` for both, so a kept value that is added to a file later changes no action that has a name of its own. A block of several steps can stand on one line. The programs of the other form are about an eighth shorter. Decided with it, from the same measurement: a rule's modifiers stand before its `when` and nowhere else, and one written after it carries a `fix`. The value after `when` then ends at the block or at `=>`, and a word such as `mode` inside it is a name. `defer`, a failure that is passed on, `retry` on a call and `take` are the maintainer's decisions of 2026-11-29. The sample of Verification says whether their forms are written rightly, and not whether they stay.
3. **Whether a rule may answer a request.** Decided on 2026-11-30: yes, as [cotty: answers to requests](#cotty-answers-to-requests) says. A rule may refuse and may allow, since most of what people write ahead is allowing. Nothing more than the notice stands before a rule that allows. Such a rule runs where question 6 says. Decided on 2026-11-29: a rule that fails lets no `allow` through, so that the person is asked. None of it is in v0.1: it is built after the runner, with a revision of RFC 0012.
4. **The regular expressions.** Decided on 2026-11-30: a matcher of cotty's own in the stated part of RE2's syntax, with no package to take. Not chosen: an existing package, and no patterns in version 0. In the experiment, 5 of the 48 programs that passed used one, three of them hooks.
5. **What leaves the settings file.** Decided on 2026-11-30: the `steps` of a binding and of a person's action, so that a sequence is written in one way, as an action of a file of cotl.
6. **Rules on the machine.** A rule runs on a device and stops when the device sleeps; a wake runs on the machine, in a fixed form. The requests of agents wait on the machine, so a rule that answers them from a device answers nothing while the device sleeps, which is when an answer is worth most. Decided on 2026-11-30: a runner on the machine, started by the kernel, at a place of level 1 that hears `request`. It keeps the language out of the kernel's own process, and puts rules into the machine's folder beside the wakes. How a person's rules reach each of their machines is the question that RFC 0016 has for settings on several devices. It is built after v0.1, with a revision of RFC 0012.
7. **The license.** Decided on 2026-11-29: the language is open source, under MIT OR Apache-2.0 at the choice of whoever takes it. That is its specification, which is this page, and its implementation, the crates `cotl-core` and `cotl-std`, which know nothing of cotty, and the tool `cotl`. It is what the Rust API Guidelines recommend for a crate that others build on: Apache-2.0 gives a license of patents from everyone who contributes, and MIT lets a host under version 2 of the GPL take the crates.
8. **What is in v0.1.** Decided on 2026-11-30: the places `condition` and `actions`, which take the place of the conditions and the steps that RFC 0016 had proposed for v0.1. The runner, with rules, the standard packs and `cotty rules`, comes after it, with the interface for scripts. `cotl run` of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md) is built before both, as the first host: it needs nothing of cotty.
9. **The host for everyday scripts.** Decided on 2026-11-29: cotl is to serve everyday scripts, through `cotl run` and packs for programs, files and the network. [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md) specifies them. Forty real scripts have been written in this grammar ([Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/)): what they lacked was the host's, first of all where the output of a started program goes. The three things that such scripts asked of the language are specified here since 2026-11-29: a fact that gives its elements one at a time, a call for each element with uses side by side, and a file that uses another.
10. **The limits.** Decided on 2026-11-29, as rules: the deferred steps count in the limits of their run, with a tenth beside those once one is reached; the conditions of one key have the limit of one value together; a match counts the text times the size of the pattern; a fact that is read counts what it gives; a place that keeps has a limit for what it holds for one file; and a place of level 3 may set no limit of work. The numbers stay provisional and wait for measurements in cotty: the units and the calls of each place, the 64 calls inside one another, the sizes of a text and of a list, and the 16 MiB that a place keeps for a file.
11. **Scripts that stand where a Python script stands.** Decided on 2026-11-29, by the count of what such scripts use ([Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/)): a third level for scripts, with `while` and functions that reach themselves, which no place of cotty takes; a function with a block; a function given to a function of the language; `use`; and uses side by side. Decided the same day, as they were proposed: `set` of one place of a list or of a record; `set NAME += VALUE`, and no other operator written so; the call for each element, and not a block, as the form of uses side by side; a place of level 3 that may set no limit of work; a `parallel` of the place, which is of a run; a path of `use` that may lead above its folder; and a `fn` that has `while` and reaches itself at level 3 alone in version 0. How agents write these forms was measured the same day, and none was written wrongly: see [Verification](#verification).
12. **An example of a function that reads facts.** Decided on 2026-11-29, as it was proposed: `example VALUE given RECORD gives VALUE`, where the record is what is given, as it is after an action. `given` is a word of the language at that place alone. Before it an example gave facts only directly after a rule or an action, and `crate_root` of the examples, which uses no action, was written as one.
13. **What the measurement of level 3 changed.** Decided on 2026-11-29, as they were proposed from the thirteen programs of 74 that the check refused at the first try ([Scripts written in cotl at its third level by agents of two makers](https://nowa.im/cotty/evidence/2026-11-python-scripts-written-in-cotl-at-level-3/)). A backslash in a pattern keeps the character after it: three programs of both makers wrote `\"` inside `re"…"`, and none wrote the single quotes. A value goes on over a line that begins with an operator that needs a value before it: two programs wrote that, and five the operator at the end of a line. A file may name an action with a word that begins a step, for a key or a command line to use: one unit has a subcommand `wait`, and of 1,471 names of subcommands and recipes in the fetched scripts four are `stop` or `wait`. `bool(x)` is a function, and `not` may stand before `not`: one program wrote `not not x` for it, and 28 of 119 fetched Python scripts call `bool(...)`. With these four the check reads 68 of the 74 programs at the first try, and 61 without them. The fifth thing stays a rule: an action takes one argument without its name. Six programs of one maker gave a second one and 35 programs of both named theirs, so the finding gets a `fix`. Decided with them, for an action of RFC 0018: a pack says with `gives` as `false` that an action always fails.
14. **What two readings of the grammar changed.** Decided on 2026-12-03, by the maintainer, and built: the text above has it. No host had shipped, so [Stability and version](#stability-and-version) held none of it back. `a ?? b` gives `b` only where the data has not got what was asked for: `a` is `none`, or fails with `not_there` or with `bad_input`. A failure with any other code is the value's failure: until now `??` was the one place where a failure with `wrong_kind`, `out_of_range` or `refused` was gone without a trace. A function or an operation that is given `none` where it takes none fails with `not_there`, so that a field that is absent and one that is `none` are taken alike. `??` beside `+`, `-`, `*`, `/` or `%` with no bracket between them is `syntax`, and the hint has both ways of bracketing, since `a + b ?? c` is read in two ways and one of them loses `a` without a word; a `-` before a number is no such mark. A call for each element is written with `each`, as `NAME ARGUMENTS each X in LIST`: a `for` with a block and a call for each element are two things, and with a word of its own a line that begins with it goes on the call before it, as one that begins with `retry` or `as` does. A `for` after a call carries the fix. `retry` takes a value, 0 or more, as every other bound does, and is a word that is never a name. `continue` ends the turn of the nearest `for` or `while`, as `break` ends the loop: the steps that the turn put off are done, and an element that had its turn counts for `take`. `entries(record)` gives a list of `{key, value}`. Four more findings carry a fix: `if` where `where` stands, in a list that is built, in `any`, `all`, `count` and `first`, and in both kinds of `for`; a key in square brackets, `{[k]: v}`; a comparison that goes on with another, `0 <= x < 10`, where the middle is a name, a field, an element or a number; and `retry` after the list of a call. Not taken up: `a?.b`, since `a.b.c ?? d` says the same for the whole of what stands before `??`; a `for` with a block and `concurrent`; a type for the elements of a list; two names for one parameter.

## Implementation

Decided on 2026-11-30, from [Ways to run cotl](https://nowa.im/cotty/evidence/2026-11-ways-to-run-cotl/): the implementation is cotty's own, in Rust without `unsafe`, and [cotl](https://nowa.im/cotty/architecture/cotl/) says how it is built. In short:

- A file is read once into one form, in which every name is found and every value has a kind. The checker, the list of effects and every run start from that form.
- One engine runs values and steps alike, as rows of instructions over numbered slots, with plain numbers apart from the other values. Between two instructions a run is data, so a run that waits is put aside at no cost.
- A second way of running walks that form and is written to be read beside this specification. It is the reference: the tests and the fuzzer hold the engine to it in what it gives, in what it asks of its host, and in the units it counts.
- A value is 16 bytes. A text, a list and a record are shared by a count of their holders, and changed in place while they have one.
- What a host keeps of a run is in terms of the text, and never of the engine.

The crates, which are open source under MIT OR Apache-2.0 and lie in the folder `cotl`: `cotl-core`, the reader, the values, the steps, the rules and the checker, with no dependency on cotty or on any package; `cotl-std`, the standard packs; `cotl-rules`, which does rules and depends on `cotl-core` alone; `cotl-c`, [the C interface](#the-c-interface), which converts and nothing else, while `cotl-core` and `cotl-rules` still use no `unsafe`; `cotl-run`, the hosts of RFC 0018 and of [RFC 0019](0019-cotl-serve-a-host-for-rules.md); `cotl-lsp`, the server of [RFC 0020](0020-cotl-in-an-editor.md); `cotl`, the tool. The order of work, of which the first four steps are built:

1. The reader of the text, with its findings, and `cotl check` and `cotl describe`.
2. Values, the functions with their test vectors, and the fuzzer's targets.
3. Packs and places, steps, and `cotl run` of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md) as the first host, with its packs.
4. Examples computed, `cotl effects` and `cotl try`.
5. cotty's pack made from the registry, and the place `condition` in the client.
6. The actions of the folder `actions`, in the client, with `cotty config effects`.
7. The runner, through the interface for scripts: rules with their events and modifiers, kept values, the state that survives a restart, the standard packs, `cotty rules` and `cotty rules try`.
8. Answers to requests, in a runner on the machine.
9. The guide's topic `rules`.

Read first: [cotl](https://nowa.im/cotty/architecture/cotl/), [Ways to run cotl](https://nowa.im/cotty/evidence/2026-11-ways-to-run-cotl/), [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/), [What the code in terminal configurations needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-config-code-needs-of-a-language/), [What automation in other fields needs of a language](https://nowa.im/cotty/research/experiments/2026-11-what-automation-in-other-fields-needs/), [Real automation written again in a sketch of a language](https://nowa.im/cotty/evidence/2026-11-real-automation-in-a-sketch-of-a-language/), [Everyday scripts written in cotl](https://nowa.im/cotty/evidence/2026-11-everyday-scripts-written-in-cotl/), [Two forms of cotl written by agents of two makers](https://nowa.im/cotty/evidence/2026-11-two-forms-of-cotl-written-by-agents/), [RFC 0009](https://nowa.im/cotty/rfcs/0009-agents-and-the-terminal/), and [RFC 0012](https://nowa.im/cotty/rfcs/0012-agents-that-drive-agents/).

## Revisions

- 2026-11-30: four things that the grammar left open are said, by the maintainer's decision. They showed while the reader was written ([cotl](https://nowa.im/cotty/architecture/cotl/)). A text in quotes may go on over lines, and a pattern may not. A name has the letters `a` to `z`, digits and `_`, and no other letter. A comma with nothing after it is refused, with its `fix`. And an example directly after a rule or an action is of that rule or action where its first value is a written record, and an example of a value otherwise, as this page's own examples already had it.
- 2026-11-30: what the values and the functions left open is said, by the maintainer's decision. It showed while they were written and when another reader went through them ([cotl](https://nowa.im/cotty/architecture/cotl/)). A `num` is always a finite number with one zero, and a number, a duration or a time past its range fails with `out_of_range`, or is `syntax` where it is written. A duration and a time are whole microseconds, and a time lies within the years 0000 to 9999. `%` has the sign of what it divides by. A value is written as a text in one way, and a `num` as ECMAScript lays a number out, with its point. `round` sends a half away from 0, on the number that a `num` exactly is, and gives an `int` without `digits`. `split` with an empty `sep` gives characters, and `join` writes each element as `text` does. `by` names a field in `min`, `max` and `unique` as well. An argument marked `?` that is given `none` is as one left out, and a parameter with `= none` takes `none` beside its type. `path.join` takes a list of paths. The paths of one part, and those that lead above where they begin, are said. What `shell.calls` fails on and what `shell.seen` looks into are listed. In a pattern, brackets stand 64 deep, `\pL` and `\pN` are said by Unicode's own terms, a class takes what a character alone takes where case does not count, and a text that replaces is put in as it is. Functions, actions and `let`s of a file stand 64 deep inside one another at every level, and not at level 3 alone. A finding carries `nearest`. Not changed: a pattern has no name of its own, and a parameter of an action that has no type is a text. The table of test vectors has seventeen rows more.
- 2026-11-30: what the steps left open is said, by the maintainer's decision. It showed while the steps were built and when another reader went through them ([cotl](https://nowa.im/cotty/architecture/cotl/)). `return` ends the action that it stands in, and `stop` the whole run. A call of the place's `calls` is a use of an action of a pack. No `else` takes a `limit`. The arguments of an action of the file are computed in the order of its parameters, and those of an action of a pack as they are written; a `set` computes the keys of its places and then its value; the `wait` of a `retry` is computed before each use. A value of `wait until` that fails is the failure of the step, and a `wait` of no time lets nothing pass. A deferred step that fails in an action of the file is the failure of the use of that action. Where a host ends a run in the middle of deferred steps, the rest of that `defer` is not done. The arguments with which a host begins an action are checked before any step. The name after `as` is not there in the `else` of its own step.
- 2026-12-01: what uses side by side, streams and the limits left open is said, by the maintainer's decision. It showed while they were built and when another reader went through them ([cotl](https://nowa.im/cotty/architecture/cotl/)). In a `defer`, a use of an action that waits or stops, or that reaches one, is `not_here`. No file makes a failure with `limit`, and a host gives one for the limits alone. What a host hands a run counts as what made it, and is held to the sizes of values. The tenth of the deferred steps is rounded up. A wait of no time and the wait for an element of a stream begin no new count of the work. A use side by side has failed, or has stopped the run, once its deferred steps are done. A `limit` stands before any other failure, and once a run has reached one, no use begins or is tried again, and those that go on are awaited. A list, a `take` or a `parallel` that fails is the failure of its step. Once a host has ended a run, no `else` takes a failure of a step that was begun before. A computed value after `=` is held to the type of its parameter where the parameter is left out.
- 2026-12-01: three things that the host for scripts showed are said, by the maintainer's decision ([cotl](https://nowa.im/cotty/architecture/cotl/)). Where a tool shows a value it writes it as a file would, and what is written, read as a value, gives the value again. Half a microsecond of a written duration is the microsecond above. A run that computes when its host ends it leaves its blocks where its units are counted next. The `VALUE` of an `--assume` is a value as a file writes it.
- 2026-12-01: a call for each element says `concurrent` or `parallel`, and what the tools that work a file out left open is said, by the maintainer's decision. It showed while uses on several cores were built and measured, and when another reader went through them and through those tools ([cotl](https://nowa.im/cotty/architecture/cotl/), [cotl on many cores](https://nowa.im/cotty/evidence/2026-12-cotl-on-many-cores/)). `concurrent N` is what `parallel N` was: the uses take turns in the run and share it. With `parallel N` the uses of an action of the file are apart from the run and from one another, so that a host may do them on several cores; such an action reaches nothing that is of the run, which a pack marks with `of_run`; a file gives the same however its host does them; and a place's `parallel` counts the uses of both words. An action that always fails has the text of its main argument as its message. A fact whose type names its values is the first of them where an example is not given it, and a schema with `enum` or `const` and no `type` has the types of those values. The two values of an example are compared within its units, and a finding writes 1,000 bytes of a value at most. `cotl try` takes `--place`, gives an argument by an `--assume`, ends with 0, 1 or 2, and has a line `failure`; a call says `deferred` where a step that was put off makes it. `cotl effects` lists for each action that a file gives, a use that is reached in several ways once with its times added up, and ends with 2 for a file with an error. A tool writes 64 MiB of one call or of one value at most.
- 2026-12-02: what the rules left open is said, by the maintainer's decision. It showed while the rules were built for the host of [RFC 0019](0019-cotl-serve-a-host-for-rules.md) and when another reader went through them ([cotl](https://nowa.im/cotty/architecture/cotl/)). What a run of a rule gave is held to the answers that its events take, where the run ends, after its deferred steps: an answer that they do not take, or one whose fields do not fit, is `bad_arguments`; a value that is no answer is `wrong_kind` where they take one; and where they take none it goes to no one. In an example and in `cotl try` the steps of an `every` are done once, and an `event` that is not given has no fields. `cotl try` of a rule says first whether it would be set off, in an object `rule`, and its status says the same, however its run would end. The effects of a rule stand under its head on one line, and a use is listed once.
- 2026-12-02: what the answers of an event left open is said, by the maintainer's decision. It showed while the protocol of [RFC 0019](0019-cotl-serve-a-host-for-rules.md) was built and when another reader went through it ([cotl](https://nowa.im/cotty/architecture/cotl/)). With `combine` a list, a host may join the answers once a rule has given the answer that stands first in the list, and the first of the rules that have given it by then counts: a rule that takes longer holds no such answer back. No parameter of an answer is named `answer`, which is the field of an answer's name: a pack that names one so is refused.
- 2026-12-03: what kept values and runs that wait left open is said, by the maintainer's decision. It showed while they were built for the host of [RFC 0019](0019-cotl-serve-a-host-for-rules.md) and when another reader went through them ([cotl](https://nowa.im/cotty/architecture/cotl/)). The value of a `keep` names no fact and nothing of the file. A `set` of a kept value counts its units by the value's JSON, and a kept value counts as its name and that JSON against what a place keeps. A host keeps a run only where it waits for a time and for nothing else, and where nothing that the host holds for it ends with the host.
- 2026-12-03: five changes of the grammar, by the maintainer's decision (open question 14). Two other readers went through the grammar, and what they found was weighed against what the language is for. `a ?? b` takes what the data has not got, `none`, `not_there` and `bad_input`, and no other failure; what is given `none` where none is taken fails with `not_there`; `??` beside `+`, `-`, `*`, `/` or `%` needs a bracket. The list of a call is said with `each`, and a line that begins with it goes on the call. `retry` takes a value, 0 or more, and is never a name. `continue` ends the turn of a loop. `entries` gives the fields of a record. More findings carry a fix: an `if` for a `where`, a key in square brackets, two comparisons of size with one value between them, a `for` for an `each`, and the parts of a call in another order.
- 2026-12-03: how a trial shows the condition of a rule is said. The table of the tool has had the line `value` of `--json` from the start, and the tool did not write it; what the table left open showed while that was built. Without `--json` the condition is a line `when CONDITION`, and each thing that it read is a line `read USE = VALUE`. A kept value of the file that the condition read is among them, as a trial is given a kept value as it is given a fact ([RFC 0019](0019-cotl-serve-a-host-for-rules.md)). A trial lists the first 1,000 of what a condition read and counts the readings past them, since a condition may read as many facts as it has units. The line `summary` of a rule's trial names the modifiers that would have waited as `held` and `every`, which the tool did not write either.
- 2026-12-05: `cotl check --fix`, by the maintainer's decision. A finding has carried its fix from the start, and the tool put none in. It puts in the fixes of errors and of no warning, so that it changes no file that is loaded, reads the text again up to 8 times, and writes a file once. Run over the 5,604 texts of UTF-8 that a night of fuzzing had left for the reader, it put in 13,945 fixes, and no text had an error with a fix after it.
- 2026-12-05: a file may say its place, by the maintainer's decision: `place NAME` or `place "PATH"` as its first line, with `pack "PATH"` and `lines NAME` after it ([The language: a file that says its place](#the-language-a-file-that-says-its-place)). A tool that starts nothing had to be told the place of each file on its command line, and an editor has none: a file of rules that is read at `run` has findings that are none. The line is of the grammar and no comment, so that one written wrongly is `syntax` and not passed over. A reader that was told otherwise does not read the file, `not_here`, and neither of the two wins. The tool reads each file at the place that it says, so one command may read files of several places. A used file's line says nothing where the file is used. `not_here` has this meaning beside its own, and the alternatives have the comment, the file of the project, the name and the content.
- 2026-12-05: what is built is said as it stands: the known implementations, the crates, the time of the implementation as it was measured, and the two measurements of the verification that are still owed. Nothing of the specification is changed.
- 2026-12-05: three examples are written as `cotl fmt` lays them out ([RFC 0021](0021-cotl-fmt-one-layout-for-a-file.md), which is under discussion): a line of a record that stood under its bracket, and two blocks that open on a line that goes on, one of them after a line that stood in by four spaces. What they say is the same.
- 2026-12-06: six things that RFC 0016 says of cotty's files are said here as well, with its acceptance. The client reads `imported/SOURCE.cotl` as it reads a file of `actions`. A file with an error gives what it gave the last time it had none. An action of a file counts as used at a key when one of its calls was, and the key is taken where its run comes to wait. `clipboard.paste` has the effect `types`. `selection` and `var.NAME` are texts that a program gave, without `front.` as well. And a binding has no steps any more: the three places that spoke of them no longer do, one of them says that a binding names one call, and a placeholder no longer names what earlier steps gave. The count above the open questions is fourteen. Of the words that this RFC promised to Concepts, cotl is there now, with value and step, and rule and pack come with the runner.
- 2026-12-06: a pack can say a family of facts, an entry whose name ends with `.*`, as `var.*` ([Packs](#packs)). A pack listed each fact by its name, so `var.NAME` of RFC 0016, a variable of a session under any name, could not be written: the tests stood in for it with `var.file`, and a condition that reads a variable was not read against cotty's own pack. A family is every name with one word in place of the `*`, the host is asked for the name as the file writes it, no other fact has one of its names, its first word begins no function of the language, and a place mounts it whole: a name of `only` that is one name of a family and nothing else is refused. cotty's pack writes `var.*` and `front.var.*` so, and `front.FACT` as an entry for each fact. Two other ways were weighed and not chosen, a fact that is a record with any field and a rule of the pack for the facts of another beginning ([Alternatives considered](#alternatives-considered)).
- 2026-12-07: for the one table of exit statuses of `cotty`, which the maintainer decided on that day and which [RFC 0009](https://nowa.im/cotty/rfcs/0009-agents-and-the-terminal/#exit-statuses) holds ([RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#open-questions), question 7). Of cotty's codes of this RFC, `no_event` and `no_function` exit with 7, where they had 2, and `not_here`, `bad_answer` and `bad_example` with 78. A value that failed with `refused` or `limit` exits as those words of a kernel do, with 4 and 8, where it had 12: a word has one status. The tool `cotl` is another program, and its statuses do not change.
- 2026-12-07: two sentences say who writes `imported/SOURCE.cotl`: an agent that brings a configuration over, where they named `cotty import`. [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#bringing-a-configuration-over) was revised on that day, and `cotty import` is no command any more. How the client reads the file is unchanged.
- 2026-12-07: what ends a line is said, and a carriage return that no line feed follows is an error outside a text in quotes, whose fix is a line feed. The reader took it for white space, and inside a comment or a pattern for a character of it. An editor ends a line there. So what stood behind it in a comment was shown as a line of steps, which the reader did not take, and a file whose lines all end so and whose first line is a comment was read as one comment, with no finding. It showed where the fuzzer made such a comment and the check of the grammars for editors held it against the reader ([cotl](https://nowa.im/cotty/architecture/cotl/)). The reader goes on as the fix has it, and `cotl check --fix` puts the fix in. Inside a text in quotes the character is a part of the text, as before.
- 2026-12-08: on the maintainer's decisions of that day ([cotty: its places](#cotty-its-places)). The client ends no run in the middle of deferred steps: it does that `defer` to its end first, within the 5 s that the deferred steps of an ended run have, so that what tidies up is not left half done. The language is as it was: a run that its host ends in the middle of deferred steps gives up the rest of that `defer`, and the client ends such a run later. And the key of an action of the folder `actions` whose run comes to wait is decided at that moment as after an action that was used, as [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#a-binding) has it since that day: the text said that the key is taken.
- 2026-12-08: the places of the client mount the time now, by the maintainer's decision of that day ([cotty: its places](#cotty-its-places)). `condition`, with the placeholders, and `actions` mount the fact `clock.now` of the standard pack `clock`, and none of its events: a place that mounts an event takes rules, and the client runs none, so the events of the clock stay the runner's. A place of the client mounted nothing of the clock until now, so a time there was one that `time.parse` gave, and no binding could hold in the evening alone. In a condition and in a placeholder the time now is the moment of the key, one for all of them, and in the steps of an action it is the clock at each reading. A use of an action of one call has one moment also where a step uses it, and a `wait until` whose value read the time is worked out again each second. A time that an action is given is written for it as the clocks of the system show it ([cotty: its pack](#cotty-its-pack)). In the table of test vectors, the row of `clock.now` has a value now, and the row of `not_here` names `env`. [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#a-condition) was revised on the same day.
- 2026-12-08: a run that its host ends in the middle of deferred steps does that `defer` to its end, by the maintainer's decision of that day ([The language: steps](#the-language-steps)). Until now the rest of that `defer` was not done, so that a signal to `cotl run` or to `cotl serve` could leave half done what tidies up. The run awaits the call of its deferred step still, does the rest of that `defer`, and leaves its blocks then; a deferred step that computes fails with `limit` as before. This is the end that a host asks for, and the language has no second kind of end beside it. A call with `parallel` in a `defer` is no longer done apart from the run, so that a host which ends the run finds in it what tidies up. The client ended such a run after its `defer` already, at the next thing that the run asks of it, and does so still: a run that is over by then has ended as it would have. A client that is stopped lets a time that a deferred step waits for count as passed, where it gave up the rest of that `defer` before ([cotty: its places](#cotty-its-places)). [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#the-run-and-its-end) was revised on the same day.
- 2026-12-08: a text that a program gave fails no use in a file of cotl any more ([cotty: its pack](#cotty-its-pack)). By the maintainer's decision of that day a run keeps no mark of whose word a value is, and `config check` warns, with `open_argument`, where an element of a written command begins with a parameter of an action that the file gives and no `--` stands before it. The warning takes `selection` and a `var.NAME` that the steps read as well, and not the other texts of that list. [RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#a-persons-action) was revised on the same day.
- 2026-12-09: the `=` of an argument stands on the line of its name, and [the rule of lines](#the-language-its-text) says so outright. A call is complete at the end of a line that ends with a name, so by that rule a `=` on the next line was never a part of it. The reader took it for one, and refuses it now with `syntax`, as it must refuse what the grammar does not give. The check of the grammars for editors showed it: the grammar for tree-sitter ended the step there, and the reader went on.
- 2026-12-19: every command of the tool reads its command line in one way, after a review of the interfaces. A value of an option could only be the next word, and for `--place` and `--lines` of three commands only where that word did not begin with `--`; a word of one dash was taken for a file, so that `cotl fmt -c FILE` wrote the file anew; `--pack` took every word up to the next option; and `--help` was a wrong use. Now a value is the next word, whatever it begins with, or stands behind `=`; a word of one dash and more is refused before a file is read or written; `--` ends the options; `--pack` names one pack and is given once for each; an option of one value and an `--assume` of one name are given once; and `cotl help`, `--help`, `-h`, `cotl version`, `--version` and `-V` print on the standard output with the status 0. `cotl check --fix` reads every file before it writes one. With `--json`, every command ends with a line `summary`, which `check`, `effects` and a `try` of a rule that is not set off did not write, or with a line `error`, and `describe` says the version of the tool. The statuses 1 and 2 have one meaning each for all commands. A wrong use is followed by the lines of its command's use, and no longer by the whole usage. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-19: `shell.flag` says whether an option of a call is given, with `true` or `false`, and the value of an option comes from the new `shell.option`; `shell.options` takes the place of `shell.flags` ([functions](#the-language-functions)). Before, `shell.flag` gave the word after an option where that word began with no dash, so for `git push --force origin main` it gave `"origin"`, and a rule that compared it with `true` let the call through. No function can know which options of a program take a value. The function that is asked for a value now reads the option as one that takes one: the word after it is its value whatever it begins with, as the tool and a script read their own words, and of an option that is given several times `shell.option` gives the last value, where `shell.flag` gave the first. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-19: the revision of 2026-12-19 of the command line is mended where a review of it found it to say one thing and do another. What is said of a use that failed is a line of JSON where the command read `--json`, and of a wrong use where `--json` is written among the options: a search for the word decided it apart from the reader of the words, so a `--json` that was the value of an option counted, and one behind a `--` that was such a value did not. An argument that is not UTF-8 is said as a line of JSON too where `--json` is written among the options: it was a line on the standard error whatever was asked. The reader of the words finds the `--` of `serve`, which cut the command line before the words were read. `--help` takes no value, and `help` and `version` take `--help` and `-h`. `cotl check` reads a file that is named twice once: with `--fix` it wrote the file twice and counted its fixes twice. A reader of the output that goes away changes no status, where `check`, `effects` and `try` ended with 1, the status of the answer that is no; an output that cannot be written is said, with the status 2; and the paragraph of the statuses names the 1 of `serve`. The short name that `shell.flag`, `shell.option` and `shell.options` take is one letter, where a name of more was found inside other names; and a reading of the words of a call counts each word by its length, and the word that it takes as a value, which it did not count. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-20: the sentence on two files that give one action follows RFC 0016, which has the files that give actions in three layers since this day: two files of one layer must not give the same action, and a later layer gives an action of an earlier one anew. The maintainer has not confirmed that revision of RFC 0016, nor this one.
- 2026-12-20: [Detection and fallback](#detection-and-fallback) says that a version of cotty without the runner does not read the files of `rules`, where it said that without a runner they are checked and not run. RFC 0016 says so since this day: no version checked them, and a check of a rule needs the place `rules`, which comes with the runner. The maintainer has not confirmed that revision of RFC 0016, nor this one.
- 2026-12-20: the rule on `command` among the examples reads `event.command` where it read `event.cmdline`: the kernel names the command line of its event `command` so since this day ([RFC 0009](https://nowa.im/cotty/rfcs/0009-agents-and-the-terminal/)), as a request names its own. The maintainer decided on 2026-12-19 that what a review of the interfaces found to hold is changed before the first release, and has not confirmed the shape of this revision.
- 2026-12-20: the examples and the table of values read `cwd` where they read `folder`: cotty's fact of the folder of a session's job has that name since this day ([RFC 0016](https://nowa.im/cotty/rfcs/0016-keys-actions-and-scripts/#a-condition)). An argument `folder` of an action keeps its name, as in `command.run command=["make", "check"] folder=cwd`. Nothing of the language changes. The maintainer has not confirmed that revision of RFC 0016, nor this one.
- 2026-12-21: the stability of a function and of an operator is said for a use that is refused for the kind of a value. Within a version it may come to give a value, both where a file is refused when it is read, with `bad_arguments`, and where the use fails while the file runs, with `wrong_kind`. The text had "a function keeps its name, its arguments and its meaning", which left open whether `sort` could come to order one more kind of value, and it said nothing of an operator. A use that gives a value keeps it, and a failure with another code keeps its meaning. The maintainer decided this on 2026-12-21, before a host ships the language.
- 2026-12-23: the rule on lines says that a name is written on one line: the word after a dot stands on the line of its dot, and the dot on the line of what it follows. Outside brackets the reader took the first word of the next line for a word of the name, whatever that word was, so that a `let` on the line after `event.` was read as a field of the event, and the error was told of the line below. It refuses such a name at its dot now, and reads the line below as a line of its own. A dot at the head of a line, which it refused after a value and after the name of a call, it refuses after the name of a `set` too. Inside brackets nothing changes. The maintainer has not confirmed this revision.
- 2026-12-23: the functions take `floor`, `ceil` and `pow`, and a `base` for `text` and for `int`. They come before a host ships the language: from then on a new function has a name with a dot, and a function keeps its arguments. `floor` and `ceil` give an `int` and take no `digits`: by the digits that a `num` exactly has, `ceil(0.1, 1)` would be 0.2. The power of `pow` is an `int`, and a `num` is multiplied out by squares, so that every host gives the same `num`; a power that is a `num` is refused for its kind, which may change within the version. With a `base`, `int` reads the digits of that base and a sign, and no `0x` before them. A base that is not from 2 to 36 fails with `out_of_range`, and the row of that code says so. The maintainer has not confirmed this revision.
- 2026-12-23: how the language grows within a version is said anew, before a host ships it. A new function could only have a name with a dot, for fear of a function of the same name in a person's file. That fear had no ground, since a function of the file comes first and did so already. What could change was elsewhere: a function of the language came before a fact with arguments and before an answer, and nothing was said of it, so that a rule whose event takes the answer `sort` passed the check and failed when it ran; and a `use` was refused whose name begins names of the place, so that a pack which gains names could break a file. Now one order holds for every name, the file, the place, the language; a `use` may take a name of the place; and `hides_function` says what the text does not show. A new function may have a name without a dot, and one with a dot begins as functions begin already. Two rules are new: a file that is read without an error stays so within a version, and the name of an argument that is given by its place alone is no promise. The argument `q` of `path.join`, which may be given by its name, is `after`. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-23: the reader follows the kinds of values through names, functions, facts and what actions give ([The language: kinds known ahead](#the-language-kinds-known-ahead)). Until now it judged a value only where it was written as the argument itself, so `let rig = {seat: 1}` and then a use of `rig` as a text passed the check and failed when the file ran, and `1 + "x"` passed as well. An error is only what fails for its kind whenever a value is there, and `none` is never the reason. `wait 5`, `xs.length` and a `for` over a text are told so when the file is read. A file that counted on such a failure, with an `else` behind the step, is refused from now on; that is why this comes before a host ships the language. The new code `bad_kind` stands beside `wrong_kind`, since a word has one exit status. With it a sentence is put right: `f"{x}"`, `text(x)` and `join` fail with `not_there` where they are given `none`, as every operation does since 2026-12-03, and the text had `wrong_kind`. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `pow` at a power below 0 gives a `num` wherever the quotient is one. `pow(2.0, -1024)` gave 0.0, since 2.0 at 1024 is past the range of a `num`, and `pow(0.5, 1024)` gave the number that both are. Within a version a value that a use gives stays as it is, so this comes before a host ships the language. The text says as well that an `int` is taken as a `num` there. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the text says that `int` with a `base` passes over white space around the digits, as `int` without one does. It did so before, and the text said that nothing else is read. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `cotl check --fix` leaves the fixes of a reading where the file would then have more bytes than its place takes. It wrote a file that nothing would read again. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `shell.seen` reads here-documents. It took their lines for calls, and a single `'` among them hid every call behind them: of `git commit -m "$(cat <<'EOF' …)" && git push -f`, with `it's` in the message, a rule that refuses a forced push did not see the push, and the shell did it. The lines are looked into where a shell may run them. A line that goes on after a backslash and `$'…'` are read as a shell reads them as well: of `git \` with `push -f` indented under it, both functions gave an empty text as the second word, and a `\'` in `$'…'` hid what stood behind it. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: an object of a pack that names no fields is any record where it is the type of a value, and no arguments where it is the `params` of an entry. `cotl check` took any record for such an argument, and the host refused each of its fields. The text says as well which words of JSON Schema are read. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: a rule reads the name of the event that set it off as `event_name`. A rule of several events could tell them apart by their fields alone. A field of `event` that no event of the rule has is a warning, `event_field`; it passed the check and failed when the rule ran. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the `fix` of a `return` with nothing behind it is `return none`. It was `stop`, which `cotl check --fix` wrote into the file: in an action that another action uses, the run then ended as done, and the steps that were left were not done. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the types `duration` and `time` of a parameter, the function `shell.quote`, the warning `hides_action`, and the `fix` for the name of a function where `x => VALUE` stands. Authors of tools missed each of them. A type of a parameter takes its own kind alone: `num` took a duration and `text` a time, since the two are written so in JSON, and a time then failed in the first function of texts. The text says as well that `sort` keeps the order of equal elements, as it did, and that `file.list` gives the order of `sort`. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: the type `words` of a parameter, a list whose elements are all texts, and the warning `unfit_head`, by which a host tells that it could not begin an action by its head. A script that hands its words on to a program could not say so, and a list with a number in it failed only in the program's call. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: a word that touches a quote is `syntax`, `f` and `re` aside ([The language: its text](#the-language-its-text)). In a file with `action b(msg)`, `b"hello"` was a use of that action. It looks like a text of a kind of its own, and no later version could have made it one, since a file that is read without an error stays so within a version. That is why this comes before a host ships the language. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: a new function may have any name, and the list of the words with which one that has a dot could begin is gone. The list was there because neither a `use` nor a family of facts could take a word that begins functions: with a new first word, as `csv`, the language would have broken each file that names another so. Both may take such a word now, and the order of names, the file, the place, the language, holds for names with a dot as it does for the others. A gap is closed with it: a pack or a place that gained the name of a function would have changed what a file means, and may gain none within a version. The text says as well that a parameter hides no name before brackets: with a `use` of the same name, the reader went on to the place and the language. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: a parameter may have an `effect` of its own ([Packs](#packs)). `cotl effects` listed a program whose output goes to a file as `starts`, and that the step writes a file stood in its arguments alone. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: a record can be built of a list, `{(p.id): p for p in packages}` ([The language: values](#the-language-values)). A list could be built and a key could be computed, and the two did not go together, so a record of a list took a loop with a `set`. The key stands in round brackets always: without them, `{k: 0 for k in names}` would write the one field `k` again and again, as a reader of Python would not expect. A key that can only be a computed one and lacks the brackets, as `{p[0]: v}` or `{lower(p): v}`, gets the `fix` that adds them. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: `text` takes `digits` and `whole`, and the function `pad` is new ([The language: functions](#the-language-functions)). A number could be rounded and not be written with the zeros at its end, and authors of tools and scripts wrote a function of their own for a text of a width, or left it out. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-24: each argument of a function may be given by its name, but for a first one that must be given ([The language: functions](#the-language-functions)). `group(xs, by="kind")` was refused with the words that `by` is given by its place, although nothing else could be meant. A name that may be written is a promise, so three names that said nothing are others now, before a host ships the language: `pow(x, power)`, `merge(r, with)`, and `pattern` in the functions `re.*`. No file changes its meaning, since none of the three could be given by its name. A first argument that must be given and is given by its name gets the `fix` that takes the name away, where it stands before every other argument. The maintainer confirmed this revision on 2026-12-24.
- 2026-12-25: `shell.seen` reads a `${…}` up to where it closes, and looks into `${ …; }` ([The language: functions](#the-language-functions)). A quote inside a `${…}` that stands in double quotes was taken for the end of those, so the calls behind it were hidden, and a rule that refuses `git push -f` let `echo "${x%'"'}"; git push -f` through. The `)` behind a pattern of a `case` was taken for the end of a `$(…)`, which hid the calls behind `echo "$(case a in a) echo '"';; esac)"` in the same way. The shell's own words are read as such only where a command may begin: `git push } -f` was seen without its `-f`. Where shells read a text in two ways, the calls of both are given. It is mended before a host ships the language, since a use that gives a value keeps giving it from then on. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: an element that a list has for certain is held to the kinds that are taken of it ([The language: kinds known ahead](#the-language-kinds-known-ahead)). A list was refused only where it was written at the use itself, and for a parameter of a file's own function or action also where none of its elements could fit: `let cmd = ["echo", [1, 2]]` with `proc.run cmd` passed the check and failed as it ran. `join`, `path.join` and `sum` are held to the same. From the first host that ships the language on, a finding like this could only be a warning. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: `shell.seen` reads what `echo` and `printf` write where the text calls a shell, the command line that `trap` runs later, and backticks in backticks ([The language: functions](#the-language-functions)). A rule that refuses `git push -f` let `echo 'git push -f' | sh`, `trap 'git push -f' EXIT` and backticks around such a call in other backticks go through. Where a text stands deeper than 8, the function fails with `limit` and no longer passes over it, which said nothing of what was not read. A condition that fails is false, and at a `request` no other rule can then allow the call, so the user decides. Programs such as `sudo` before a command are no longer counted as depth, and have a bound of their own. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: the functions `csv.parse`, `csv.rows`, `csv.text`, `toml.parse` and `toml.text` ([The language: functions](#the-language-functions)). A script that reads a table or a file of settings had to split lines at commas, which is wrong for a field in quotes, or to start another program for it. Reading guesses no kind and fails where a field would be lost. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: a whole number may be written in sixteens, in eights and in twos, and a number with `_` between its digits ([The language: its text](#the-language-its-text)). The functions `bit.and`, `bit.or`, `bit.xor`, `bit.not`, `bit.left` and `bit.right` are new ([The language: functions](#the-language-functions)). Masks, flags and the modes of files had to be counted out in tens by whoever wrote them, and a flag could be tested only by dividing. `0755`, which is 755 and nearly always meant otherwise, has the warning `leading_zero`. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: `cotl describe FILE` lists what a file gives to a file that uses it ([The tool](#the-tool)). Until now a person or an agent that wanted to use a file had to read all of it to learn its names, their parameters and what each gives. The object `keeps` of `cotl try --json`, which the tool has printed since `try` works out kept values, is in the table now. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: a pack may name in `program` the program that does its actions ([Packs](#packs)), and `cotl effects` says it with each use of one, as the file of the pack writes it ([The tool](#the-tool)). A line that names the own place of a host goes with the file of a place on the command line, which narrows it ([The language: a file that says its place](#the-language-a-file-that-says-its-place)): until now `cotl run --place FILE` refused each script that begins with `place run`, and a script that names a pack has to begin so. Both go with the revision of [RFC 0018](0018-cotl-run-a-host-for-everyday-scripts.md#revisions) of the same day. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: `use "PATH" as NAME only [ … ]` says which facts and actions of the place a file reaches through another ([The language: a file that uses another](#the-language-a-file-that-uses-another)). Until now a used file could do all that the file which uses it could, and a library that gained `proc.run` in a new version was read with no word about it, unless someone looked at `cotl effects` again. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: `cotl effects` says of an argument that is computed each part that the text writes, and `--json` has it in the field `shape` ([The tool](#the-tool)). One element that was computed made `…` of a whole command, so the list did not say which program is started where the text names it. The maintainer confirmed this revision on 2026-12-25.
- 2026-12-25: a value that went between a run and its host counts as held by the host until the run changes it ([The language: limits](#the-language-limits)). The text said that a run counts the same wherever it runs, and that a `set` with something added at the end counts the rest of the value where something else still holds it. It did not say whether a host is something else. So the units of a run turned on whether its host still held a value that it had given or was asked with, which a file cannot see, and on whether the run had been written down at a wait and made again. The first change of such a value now counts the whole of it at every host. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: `cotl effects` says of each use what its arguments are computed from and what decides whether it is made, and `--json` says what may make a run fail as well ([Sources of a use](#sources-of-a-use)). The list had `…` for whatever is computed, so a file that sends the name of a folder and one that sends what a secret holds could have the same list. In an experiment, readers who had that list alone refused 5 of 48 harmful programs, and 47 of 48 with the sources; of the harmless ones they refused 5 and 3 ([What a reader refuses by the list](https://nowa.im/cotty/evidence/2026-12-what-a-reader-refuses-by-the-list/)). There the sources stood at the end of the line of the use. The lines below it have the same words and were not measured. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: the point on the bounds in [Sources of a use](#sources-of-a-use) says as well that `anything` stands for the sources of a file that is written so that they would take longer to work out than its length asks for, and that a line names one of two sources that have the same words in it. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: the list of `cotl effects` has bounds ([The tool](#the-tool), [The language: limits](#the-language-limits)). It has each use once for each action that reaches it, so it grew with the product of the two: a file of 68 KB had a list of 2.7 million uses, and a host that asked for it held them all in its own process. Three sentences on general languages, in [Summary](#summary) and [Motivation](#motivation), said that nothing can tell what a script in one may do. A tool can say something of it, so they say now that the language gives no such list. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: `cotl effects --since LIST FILE` compares a file with a list of it that was approved, and `cotl effects --json` has an object `file` with the path and the hash of each file that the list was made from, the words of each use in `said`, and a `column` for each use and each source with a place ([A list that was approved](#a-list-that-was-approved)). Whoever let a file run had to read its whole list again after each change of it, and a condition that was turned round, or another bound in one, changed nothing in the list. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: three findings say more, and `cotl try` takes `FILE:ACTION`, the name of an action in the place of a line. `never_none` is told also after a value that is written and after a parameter whose type does not take `none` ([The language: values](#the-language-values)): `first x in xs where x > 0 ?? 0` passed the check, and its `0` was never taken. `min(a, b)` is one error that shows `min([a, b])`, where it was two on the kinds of `list` and `by`. The `hint` of `not_here` names the pack of what is not mounted, since `file.is_dir` is of the pack `files` and not of `file`. No file is refused that was read before. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: a pattern may have a name, a parameter may be `any`, and a text is cut in fewer steps, from what a reader of the whole language found in the way. `let word = re"[a-z]+"` among the items of a file names a pattern, which stands where a pattern may and is no value still ([The language: values](#the-language-values)): a pattern that three places need was written three times. `any` is the type of a parameter that takes every value, for a function and for an action whose name begins with `_`; for that one there was no way to say it. `split` takes `max`, the most parts, and `strip_prefix` and `strip_suffix` take one end off a text ([The language: functions](#the-language-functions)). A parameter of an action without a type stays a text. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: the table of what `--json` prints names `pattern`, which `gives` of `cotl describe FILE` is for a `let` that names a pattern ([The tool](#the-tool)). The tool has printed it since such a `let` was added, and the revision before this one left the word out. Nothing that a file means changes. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: `cotl effects --since` compares a source by its kind, its name and its field, and a fact by its use as the list writes it, and no more by the other words ([A list that was approved](#a-list-that-was-approved)). With other words for a source in a later version of cotl, every use of a kept list would have been another one. What `--json` prints stays as it is. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: `minimum`, `maximum`, `minItems` and `maxItems` of a schema are held, when a file is read and at the use ([Packs](#packs)). They were passed over like every word that is not read, and nothing said so: the packs of `cotl run` write that a command has one word or more and that a status is from 1 to 255, and `cotl check` passed `proc.run []` and `script.fail "no" status=300`. A host that takes a part of a width had to mend a width of 5 without a word to the person. The words that stay unheld are listed for the author of a pack by `cotl check --pack FILE`. A file that writes a value outside a bound is refused from now on, which no version after the first may do ([Stability and version](#stability-and-version)), so this comes before it. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-26: a finding and a failure say what they are about beside their sentence, and a failure says who gave it ([What an error is about](#what-an-error-is-about)). A host in eight languages had the code, and for the rest a sentence in English that it would have had to take apart. One whose rules read what a person copied could show no message at all, since nothing told the words of the language from those of a `fail` that writes the data. The maintainer confirmed this revision on 2026-12-26.
- 2026-12-27: a program that has the language built in compares the lists of two files as `cotl effects --since` does ([A list that was approved](#a-list-that-was-approved)). It could show what a file may use, and had to find out by itself what an update of the file changes in that. By the line or by the words alone that goes wrong: a comment above moves every line, and two uses that are written the same may read by two commands. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: an action whose pack has no `effect` for it is listed by `cotl effects`, with `effect unknown`, and named by `cotl check --pack` ([Packs](#packs)). It was left out of the list, and nothing said so: a pack that was generated lacked the field for one action, and a program that asks its user for permission from the list asked for too little. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: a text in the `--event` of `cotl try` is a time where the pack says so of the field ([The tool](#the-tool)), as in the line of a source ([RFC 0019](0019-cotl-serve-a-host-for-rules.md#the-protocol)). The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: the findings know three more habits of other languages ([The language: its text](#the-language-its-text)): what is spread into a list or a record, a list that is built without square brackets, and `error` for `failed`. A model that wrote `[0, ...xs]` was told that a value was expected at `.`, and wrote it another way until one was right. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: a name that other languages have for a function has, in its finding, what is written here ([The language: functions](#the-language-functions)). Until now `starts_with(t, "a")` was told that no function has that name, and nothing else, so that the next try was as blind as the first. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: what `cotl effects` lists for an action whose pack has no `effect`, but a `program` that the host starts, is said ([Packs](#packs)): `starts`, as before, and not `effect unknown`. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-27: a name that another language has for a function is changed by a `fix` only where what is given means the same here ([The language: functions](#the-language-functions)). Until now `JSON.stringify(x, 2)` became `json.text(x, 2)`, and the text was indented: the second argument chooses the members there, and is the `indent` here. The maintainer confirmed this revision on 2026-12-27.
- 2026-12-28: a match counts the size of its pattern once at least ([The language: limits](#the-language-limits)). Until now an empty text had no units to multiply, and neither had a match that ends where the text begins. So `"" matches re"(a{1000}){9}"` counted as a use alone, while it went through nine thousand steps of the pattern, and a file could do much work that no limit saw. A file that matches such texts counts more than before. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a parameter whose value after `=` is `none` is told, with the warning `may_be_none`, where its first use cannot take `none` ([The language: kinds known ahead](#the-language-kinds-known-ahead)). Until now such a call passed the check and failed as the file ran, and only for a caller that left the argument out. In a build script that was after seven minutes of compiling, on the path that is used most. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a run that waits for the answer to a call may be kept, where the host says that the call outlasts it ([The language: rules](#the-language-rules)). Until now a run was kept only where it waited for a time or for a condition, so a run that asked a person was gone when its host was made new. The text says what a host does so that a call is not made a second time, and has the code `lost` for a call of which nobody can tell whether it was done. A run that waits between two uses of a call is held to the packs as they are when it goes on: until now it went on with arguments that its action might not take any more. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: the size of a pattern is at least one for each whole 16 bytes of its text ([The language: values](#the-language-values)). A class in square brackets counts as one, however long it is, and a pattern is read once more where its instructions were let go. So a class of 860,000 bytes was gone through at each use and counted a few units for it. A pattern of 160,016 bytes or more is refused now when its file is read. One whose characters count as much already keeps its size. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: the functions `url.encode` and `url.decode` ([The language: functions](#the-language-functions)). A script that looks at links, as one that checks the anchors of a site with headings in Chinese, had to start another program for each address, or leave those links out. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: the functions `math.sqrt` and `math.log` ([The language: functions](#the-language-functions)), and the 100 units that a logarithm counts ([The language: limits](#the-language-limits)). A script that lays out an axis with a logarithmic scale, or works out a deviation, had no way to either but to start another program. The result is the `num` nearest to the exact one, so it is the same bits at every host, which no function of a system promises for a logarithm. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: `file.read` takes `invalid="replace"` ([The standard packs](#the-standard-packs)). One byte that is no UTF-8, as in a log that another program wrote, made a file one that no script could read. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: the warning `stops_caller` ([The language: steps](#the-language-steps)). An action that looks first whether it has anything to do, and says `stop` where it has not, ended what used it as well: the run ended as done, and the steps after the use were not done. In other languages the word for “I am done here” ends the function alone, so this is easily written, and neither the check nor an example said anything of it. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a comma may stand after the last element, field, argument or parameter where the bracket closes on a later line ([The language: its text](#the-language-its-text)). This takes back the refusal of 2026-11-30 for that shape alone. Where each stands on a line of its own, one more after the last changed two lines, and a program or a person that writes such a list from a loop had to leave the last comma out. The layout neither puts one in nor takes one away. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: an example of a rule may write the answer as the rule does ([The language: examples](#the-language-examples)). `gives deny("…")` was refused with a finding that did not say what to write instead, and an agent that wrote examples for such rules used that form twelve times. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: the list after `gives` may say what an action must be given: an element is its name, or a record with the name and the arguments that must be as written ([The language: examples](#the-language-examples)). It held the names alone, so an example that a rule turns the light on was as right where the rule turned it off. A name that the place has no action for, and an argument that the action does not take, are told as such, where they were the difference of two lists. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a pattern has `\pZ`, a space or another separator, and a text in double quotes reads `\r` ([The language: values](#the-language-values), [The language: its text](#the-language-its-text)). When agents wrote fifty automations of other people anew, seven programs wrote `\pZ`, ten had the characters of it by hand, and four wrote `\r`, which JSON and most languages have. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a `held` that nothing can end is the warning `held_fixed` ([The language: rules](#the-language-rules)). One of those programs held a rule on what its event said, so its steps were done although the switch was off again, and neither the check nor its examples showed it. The maintainer confirmed this revision on 2026-12-28.
- 2026-12-28: a `held` and a `wait until` work their value out again when a kept value changes, as when a fact does ([The language: steps](#the-language-steps), [The language: rules](#the-language-rules)). The text had named the facts alone. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: the three measurements that were owed have their results in [Verification](#verification), and `defer`, `retry` and `take` stay as they are. Nothing in the specification changes. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: the pack `env` has the fact `env.names`, the names of the variables without their values ([The standard packs](#the-standard-packs)). A script that wanted the names alone had to start `env`, so every value came into the run, and a value of several lines looked like several variables. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: What is said of `defer`, `retry` and `take` is what was counted ([Verification](#verification)). It said that none of them is written wrongly more often than rightly, and `retry` was used three times and `take` once, which does not show that. Nothing of the language changes. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: `cotl check --pack FILE` lists the fields of a pack that are not read ([Packs](#packs)). A field whose name was written wrongly was passed over without a word: a fact whose `type` was written as `gives` could be any value, until somebody saw that something was wrong. What is read stays as it is, and no pack is refused. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: the functions `random.numbers` and `random.order`, whose results a seed decides ([The language: functions](#the-language-functions)). A test that wanted its inputs in another order, or made up, had to start `shuf`, which macOS does not have. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a comparison with a value that the other side never has is the warning `never_equal` ([The language: kinds known ahead](#the-language-kinds-known-ahead)). A script that walks folders compared `kind` with `"folder"`, where the value is `"dir"`. It passed the check, ran without an error, and skipped every folder. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: an example may say the failure that must come, `example VALUE fails FAILURE` ([The language: examples](#the-language-examples)). Of a function that refuses wrong data, examples could hold only what it takes, and the refusal is the part that most needs one. A cotl before this one refuses a file with such an example as `syntax`. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: an example may say what is kept after the run, `keeps RECORD` ([The language: examples](#the-language-examples)). When one place at a time was changed in 20 programs, 445 of the changes loaded; 6 of these were in a kept value, and no example could show them. A cotl before this one refuses a file with such an example as `syntax`. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a rule that watches an event with an answer, may wait and names no `mode` is the warning `no_mode` ([The language: rules](#the-language-rules)). In the programs that were written for a measurement, ten rules of eight programs had none. Of two tool calls at once, the second got no answer, and a rule that denies let it through. The check said nothing, and no example showed it, since an example sends one event. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a pack may say of an action that no run waits for it, `"waits": false` ([Packs](#packs)), as of `out.print` and `out.error`. The warning `no_mode` leaves such an action out. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-29: a fact of which every argument may be left out is read by its name alone as well ([Values](#the-language-values)). A fact with arguments took brackets until now, so an argument that may be left out could not be added to a fact without making an error of every file that names it alone. The maintainer confirmed this revision on 2026-12-29.
- 2026-12-30: the function `without(r, names)` ([The language: functions](#the-language-functions)). To leave a field out took a comprehension that made the whole record anew. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: A pack may say of an event that it `gathers`: where a run of the rule goes on, such an event waits, joined to the others of its name, and is not passed over ([Packs](#packs)). `file.changed` of RFC 0019 is the first. Without it, a rule that worked on one file while another was saved never heard of the second. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: the kind `bytes`, its writing `x"…"`, and functions for encodings, hashes and whole numbers ([The language: values](#the-language-values), [The language: functions](#the-language-functions)). What is no UTF-8 could not be had in a file until now: to verify a signature took `openssl`, and the size of a picture or a binary protocol could not be read at all. A new kind of value changes what a host has to handle, and so it comes with 0.2.0. The warning `compared_signature` comes with it. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: `cotl check` and `cotl effects` take a text in the place of a file, with `-` and `-e CODE`, so what is to run without a file can be looked at in the same way. From 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: `shell.calls` reads a here-document and `<<<` whose whole text is written, and it and `shell.seen` give that text as `input` ([The language: functions](#the-language-functions)). Until then `shell.calls` failed on every one, so a rule could judge the words of `cotl run -` and not the code. A rule that looks at the program and the words alone now lets through such a call as well, as it has always let through `echo … | sh`. From 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-31: `shell.calls` fails on an `exec` with an input, on the characters U+0001 and U+007F where bash does not hand them over as they are written, and on the character 0, and has a carriage return as a part of its word; `shell.seen` reads `<<` behind a blank in square brackets, and a carriage return within a line, in both ways ([The language: functions](#the-language-functions)). In each of these a shell gave a program another input, or ran another call, than the function said. The line of `clamp` says what becomes of an `int` past 2^53. From 0.2.0. The maintainer confirmed this revision on 2026-12-31.
- 2026-12-31: what the declared records of a file say has two bounds ([The language: limits](#the-language-limits)): 1,000,000 elements and fields for the values after `=`, and 16 MiB and 64 levels for the JSON Schemas of `cotl describe --json`, which gives `null` past them. A declaration is written once and read, or written out, wherever a record is named, so without them a few lines had a check take minutes or write gigabytes. The text also says more closely where a field that is not declared, and a `??` that is never taken, are told of before a run ([The language: kinds known ahead](#the-language-kinds-known-ahead)). From 0.2.0. The maintainer confirmed this revision on 2026-12-31.
- 2026-12-30: `replace` and `re.replace` take `exactly`, the number of places that there must be ([The language: functions](#the-language-functions)). A program that changes one place of a file had to count the places first, and where it did not, a change that found nothing or too much was not seen. From 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: the function `clamp` ([The language: functions](#the-language-functions)). Written with `min` and `max`, a limit on both sides is `min([high, max([low, x])])`, and the two are easily written the wrong way round. That gives one of the ends for every `x`, and nothing fails. A file that has a `clamp` of its own keeps it. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: `math.exp`, and a `power` of `pow` that is a `num` ([The language: functions](#the-language-functions)). A script had no way to a root other than the square root, to a rate of growth or to the inverse of a logarithm but to start another program. `pow` gives the nearest `num` for every power now. It multiplied by squares and rounded each time, so the result was off by up to 6 units of the last place at the power 10, and by more at a greater one, and it was another one than for the same power written as a `num`. The last digits of such a result may differ from those of 0.1, which is why this comes with 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: a rule that watches an event with an answer and names no `mode` has `parallel 64`, and the warning `no_mode` is gone ([The language: rules](#the-language-rules)). With `single` the second of two events that came together had no answer of the rule, and a rule that denies let it through. The warning told of it since 0.1.1. The default changes what a file means, so it comes with 0.2.0. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: a file may declare the fields of a record, `record NAME { … }`, and a type may be `[TYPE]` ([The language: records that a file declares](#the-language-records-that-a-file-declares)). Of what came as JSON nothing was known: a field that was missing failed at the step that used it, after others were done, and a name that was written wrongly passed the check. Until now the text ruled out every type of the person's. It keeps out types with parameters, inheritance and methods. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-30: `find` ([The language: functions](#the-language-functions)). A place had to be worked out as `len(split(t, mark, max=2)[0])`, and the next one with the length of what was cut off before added to it, which is easily one off. It fails where nothing is found, and gives no -1: `slice(t, -1)` is the last character, so a -1 would go on unseen. It counts only what it goes through, so that going through a large text or large bytes from place to place counts their length about once. The maintainer confirmed this revision on 2026-12-30.
- 2026-12-31: `compared_signature` knows a signature of `file.hmac_sha256` too, which RFC 0018 has for files of any size ([The language: kinds known ahead](#the-language-kinds-known-ahead)). The maintainer confirmed this revision on 2026-12-31.
- 2026-12-31: `record NAME = A | B` declares that a value is one of several records, and `match` has a part for each; one that is missing is told before a run ([The language: one of several records](#the-language-one-of-several-records)). There was only a chain of `if c.kind == …`. When the data gains a kind, such a chain takes it for the one of its last `else`, and nothing tells of it. The maintainer confirmed this revision on 2026-12-31.
- 2026-12-31: `missing_case` says what is missing as a part of its own, `lacks` ([What an error is about](#what-an-error-is-about)). An editor writes the beginnings of these parts from it, and need not take the message apart. The maintainer confirmed this revision on 2026-12-31.
- 2026-12-31: `math.sin`, `math.cos`, `math.atan2` and `math.pi` ([The language: functions](#the-language-functions)). A file that places things on a circle, turns a point or follows the pointer had no way to an angle but to start another program, and a rule none at all. The results are the nearest `num`s, so they are the same bits at every host, which no function of a system promises. `tan`, `asin` and `acos` are written with these three, and the guide says how. The maintainer confirmed this revision on 2026-12-31.
- 2027-01-01: `cotl try` ends with what the run counted toward the limits of its place ([What a run counted](#what-a-run-counted)). Nobody could see how near a rule or a script comes to a limit before it reached it. A bound that is said without an event was weighed and not chosen: the work of a loop over a list that is computed has no bound but that of the longest list, so for such files it would say nothing of use. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: `cotl try` says what the `when` of a rule counted as well ([What a run counted](#what-a-run-counted)). The condition has the same limit as a run and is computed for each event, and a place often gives it fewer units than a run. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: `bytes.part` ([The language: functions](#the-language-functions)). Of data that is cut off `slice` gives what is left, and `bytes.int` reads three bytes as readily as four, so a length that was cut off was read as another number. `compared_signature` also knows a part of a signature. A declaration of the layout of bytes was weighed and not chosen. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: An example and an `--assume` may give a value for calls of a fact or an action with certain arguments, as `file.read("a.txt"): "red"` ([The language: examples](#the-language-examples)). A name had one value, so what read two files was given the same text twice. Where values are given for some calls only, another call ends what is worked out, and has neither the empty value nor what the machine has. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: A `\"` inside the braces of a text with values is an error at that place, with a `fix` (see [The language: its text](#the-language-its-text)). Before, the error only said that the text was not closed, and not why. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: Text blocks, `"""`, `'''`, `f"""` and `f'''`, and `f'…'` on one line (see [The language: its text](#the-language-its-text)). To write an SVG, an XML or a configuration file, a program had to put each line into a list and `join` them, or to have the indentation of its code in the text; and in a text with values each double quote needed a backslash. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: A fact of a pack may have `of_file` (see [Packs](#packs)), which `script.here` of RFC 0018 uses. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: The function `re.places` gives the places of the matches (see [The language: functions](#the-language-functions)). Where the same text matched more than once, nothing said where each match was. The results of `re.all` get no new field: examples that hold today would no longer hold. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: A place may set each of its `limits` lower or higher (see [The language: limits](#the-language-limits)). The text let a host raise those of a text, of a list and of what is kept, and lower those of a file and of `depth` only, while the implementation has taken either way for all five since the first version, and no reason was given for the difference. It also called `depth` the nesting of values, which is fixed: it is that of functions, actions and `let`s. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: An example that does not hold names the failure of the run, or of the condition, where there was one (see [The language: examples](#the-language-examples)). It only said that other actions were used, and the author looked for the mistake in the rule. The JSON of `cotl check` has it as `failure`. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-01: An interface in C, inside the process, for hosts that are not written in Rust. Such a program could only start `cotl serve` as a child until now: rules could not read its facts, each call went to another process and back, and a system that allows no child processes was out of reach. With it comes a call that is done at once: a host may give the result of an action in place, and the run does not stop. That changes neither what a file means nor what is counted. A value is a public structure of 16 bytes, so numbers and truths are read and written without a call. A registered function has its own `fn_user`, since some languages cannot make a pointer to a C function at run time. The maintainer confirmed this revision on 2027-01-01.
- 2027-01-01: An example and an `--assume` may say that a fact or an action fails, as `"proc.read": fails "no repository"` ([The language: examples](#the-language-examples)). What stands in an `else`, a `retry` and the fields of `failed` could have no example. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-01: An example that reads a time which it does not give has the warning `fact_not_given` ([The language: examples](#the-language-examples)). That time is in 1970, so nearly any other one is later, and a comparison that is the wrong way round was not seen. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-01: A file may declare a list that is read as a whole, as `record NAME = [TYPE]` (see [The language: a list that is read as a whole](#the-language-a-list-that-is-read-as-a-whole)). To read a list by a type took a record around it, or an answer that is no list failed with `wrong_kind`, which `??` does not take. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: A `let` or an `as` in a block that gives a name which is there outside has the warning `shadowed`, where nothing reads the new name, or where the condition of a `while` reads the one outside ([The language: steps](#the-language-steps)). A text that means to change the name does nothing then, or goes round for ever, and no check told it. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: A place may say that its runs do not wait, `"waits": false` ([Places](#places)). A host without a clock for its runs could refuse a wait only when a run asked for it, and the author of the file learned of it then. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: An example that does not hold names the action or the rule that it is of ([The language: examples](#the-language-examples)). It belongs to what stands above it, and where that was another action than its writer had in mind, the two lists of actions did not show it. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: the text says that `\s`, `\d` and `\w` of a pattern go by ASCII, while `split` and `trim` go by the white space of Unicode ([The language: values](#the-language-values)). An ideographic space parted the words for `split` and was no match of `\s`, and the text told only what `\pZ` leaves out. Nothing that a file does changes. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: The uses of a call with `parallel` are done apart at a place with `units` or `calls` as well, where they and their run have the one amount together ([The language: steps](#the-language-steps)). They took turns there, so a host that limits its runs, as `cotl serve` does, had the use of one core. An amount of its own for each use was weighed and not chosen: a file would get more work out of a place by writing `parallel`. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: The functions `gzip.decode`, `zlib.decode` and `zstd.decode` ([The language: functions](#the-language-functions)). A log that was put away, the body of a request and the inside of a PNG took a program of their own to be read, which a host with no child processes does not have. A file that decompresses them itself, with `bit.and` and a loop, goes through the data bit by bit, and each of these steps counts. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: A place of level 2 takes a `for` over a stream ([The language: steps](#the-language-steps)). Streams were of level 3 alone, so a rule of `cotl serve` could not go through a large file, nor through the lines of a program that it started, without a place that may run with no limit. The next element does not begin the units anew, so the limits hold. A wait does, and so at levels 1 and 2 the units of a run are not counted anew by a wait while it goes through a stream. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-02: A place may say which hosts may be reached, `hosts`, and a pack says with `"format": "uri"` which of its parameters are addresses ([Places](#places)). Before, the only bound on where a file goes was to give it no action for the network at all. A place without `hosts` means what it did, but that an address that is written wrong has the warning `bad_uri`. The maintainer confirmed this revision on 2027-01-02.
- 2027-01-03: The place that a command line gives need not be narrower than the one that the first line names: a host may let it raise the limits ([A file that says its place](#the-language-a-file-that-says-its-place)). It goes with the revisions of RFC 0018 and RFC 0019 of the same day. The maintainer confirmed this revision on 2027-01-03.
