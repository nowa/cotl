---
title: "Reference"
linkTitle: "Reference"
weight: 30
description: "The exact behaviour of the language, of its functions and packs, and of every command of the tool."
---

The reference says exactly what each part of cotl does. To learn the language, begin with [Learn](../learn/_index.md) or with [the language on one page](../guide/language.md).

This page has the words that the other pages use, and what always holds.

## Terms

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
| Fact, action, event | What a host lets a file read, use and hear. |
| Pack | A list of facts, actions and events that a host declares in data. |
| Place | Where a host takes cotl, with the level and the packs it mounts there. |
| Answer | A value that a rule gives to an event that takes one. |

## What always holds

1. Computing a value uses no action, starts nothing, and changes nothing.
2. At levels 1 and 2, every value and every run ends by its form, and at the latest at a limit of [Limits](limits.md). A `for` over a stream ends with the stream, and at the latest at the limit of units: at levels 1 and 2 a `wait` does not begin the units anew while the run goes through a stream. At level 3 a run ends with its steps, at a limit where its place sets one, or when its host or the person ends it.
3. At levels 1 and 2, a function or an action of a file never reaches itself, by any chain.
4. The name of an action in a step, and the name of a function in a value, is written in the text and never computed. A function that is given to a function is written where it is given, and has no name.
5. A value becomes one argument. It is never read again as text of the language, and never split.
6. No word, function or rule of the language names something of one host.
7. A file reads, uses and hears only what its place mounts. What is not mounted is an error when the file is read, and never a failure at use.
8. A file with an error, or with an example that does not hold, is not loaded, and changes nothing that the other files give.
9. A rule that waits is data in the host's state, and no process or thread of its own.
10. A run does the deferred steps that it has reached at most once, and does them whenever it leaves their block while its host runs.
