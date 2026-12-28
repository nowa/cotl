---
title: "Files, places and examples"
weight: 60
description: "How a file uses another, says where it runs, and holds its own examples."
---

## A file that uses another

- **`use "PATH" as NAME`** stands at the head of a file, before its other items. The path is that of another file of cotl, taken from the folder of the file that writes it. It may lead above that folder, with `..`.
- **What is taken.** After it, `NAME.` stands before the names that the used file gives: its functions and its `let`s in values, as `ver.parse(tag)`, and its actions in steps, as `ver.tag "v2"`. A name of it that begins with `_` is its own and is not taken. Its rules, its kept values and its examples stay its own.
- **What a file gives** is printed by [`cotl describe FILE`](cli.md#cotl-describe): each name that may be taken, with its parameters and the comment above it.
- **The used file is read at the place of the file that uses it,** with its examples computed. An error in it is an error of the file that uses it.
- **`NAME` is this file's name for the other.** A name behind it is looked for in that file alone, and neither at the place nor in the language; one that the file does not give is an error. So `NAME` may be a word that begins names of the place, as `proc` at the place of a script, or functions of the language, as `json`: this file then does not reach those. Where the place or the language has the name that is missing, the `hint` says whose `NAME` is. So neither a pack that gains names nor a language that gains functions breaks a file. Two files must not use one another, by any chain: `cycle`.
- **What a used action does** counts in the run that uses it, and `effects` lists it.

### What a used file may reach: `only` {#only}

```text
use "report.cotl" as report only ["file.read", "out.*"]
```

- **The list** says which facts and actions of the place this file reaches through the other. Each element is a written text: the name of a fact or of an action, or a beginning with `*` after it. One name of a family may stand alone, as `var.file`. `only []` allows none, and what is taken then computes with its arguments alone. Without `only`, all of the place is allowed.
- **What is held to it** is each name that this file takes behind `NAME`, with everything that it reaches, in the used file and in the files which that one uses. That includes the values after the `=` of its parameters, whether a use leaves them out or not, and the streams of its loops. What the used file has and this file does not take is not held to it, so a library may gain an action without a change here.
- **A fact or an action outside the list** is `not_here` at the name that is taken, before any step:

  ```text
  release.cotl:4:3: error not_here: `report.send` reaches the action `proc.run`, at report.cotl:12, which the `only` of its file does not allow
      hint: `only ["file.read", "out.*", "proc.run"]` allows all that it reaches
  ```

- **Each `use` of a chain holds by its own list,** so no file in it allows more than the file that uses it was allowed.
- **An element that fits no fact and no action of the place** is `not_here`, and so is the name of an event.
- **What it does not do.** A list with an action that starts programs, as `proc.run`, allows whatever such a program does. The work of the used file counts in the run as before, and `only` sets it no limit of its own.

## A file that says its place

A host knows the place at which it reads a file. A tool that reads a file and starts nothing, as a checker and an editor do, does not, and a file that is read at another place than its own has findings that are none: a file of rules has them at a place without events. So a file may say its place itself.

- **`place NAME`** says that the file is read at the place of that name, and **`place "PATH"`** that it is read at the place of a file, of [Places](packs.md#places). The path is taken from the folder of the file that writes it, as the path of a `use` is.
- **`pack "PATH"`** after it names the file of a pack that the reader mounts beside what the place has, and may stand several times. **`lines NAME`** after those names the events that the lines of a source are, for a place whose host takes such a source. `place serve pack "day.json"` is the line of a file of rules for [`cotl serve`](serve.md), with a source that gives the pack of `day.json`.
- **Where it stands.** The line is the first of the file that is neither empty nor a comment. It begins its line, ends on it, and has the line to itself. A file has one at most. Anywhere else it is `syntax`.
- **Who reads it.** A reader takes the names that it has places for: the tool `cotl` has `run` and `serve`, and a host has its own. A name that the reader has no place for is `not_here`, with the names that it has in `nearest`. So is a file that cannot be read, that is no place or no pack, or that is a place with more than the reader may give, at its path. What a place takes beside it, of packs and of lines, is its host's to say, and what it does not take is `not_here` as well: `syntax` is for a line that is not written as the grammar has it.
- **The line and the reader say the same, or the file is not read.** A host does not load a file whose line names another place than the one it reads at, another pack, or other lines: `not_here`, at the line. A tool that is told a place, a pack or lines on its command line does the same with a file that says otherwise. What one of the two says and the other leaves out holds. Where both speak, neither wins: a place can only take away from what a file may do, so the person who names one on a command line means it, and so does the file that was written for another. Two paths say the same where they lead to the same file.
- **A person may still narrow the place that a line names.** A line that names the own place of a host by its name, as `place run` does for `cotl run` and `place serve` for `cotl serve`, goes with the file of a place that the command line gives that host. The file is then read at the narrower place, and gets nothing that its line did not ask for. The line of another host's place, and a line that names the file of another place, still say otherwise.
- **Without the line** a file is read as before: by a host at its place, and by a tool where its command line says, or at `run`.
- **A file that is used** is read at the place of the file that uses it, and its own line says nothing there. It says where the file is read when the file itself is the one that is named, as when an editor has it open.

## Examples

- `example VALUE gives VALUE` on its own must compute to two equal values. With `given RECORD` after the first value, that value is computed with what the record gives: facts and kept values under their names, written as after a rule or an action. So a function that reads facts has examples too.
- An example that stands directly after a rule or an action, or after such an example of it, and whose first value is a written record with no `given` after it, is an example of that rule or action, and the record is what is given: `event`, the arguments, facts and kept values under their names, and what an action gives under its name, with records for the names that have dots. A name with dots may also be written whole, as a text, which is needed where one name begins another: `{mode: "resize", "mode.enter": none}`. A fact with arguments, and an action, is given one value, for any arguments. A fact that is a stream is given a list, and gives its elements in order. A fact that is not given is `none` where its type takes that; the first of the values that its type names, where it names them; and the empty value of its type otherwise, which for a text that is a time is `1970-01-01T00:00:00Z`. A kept value that is not given is that of its `keep`. An `event` that is not given has no fields, and an `event_name` that is not given is the first event that the rule names; one that the rule does not name is `bad_example`. Where the record gives a record under the name of a kept value or of a parameter, and one of its fields makes the name of an action or a fact of the place with it, that is a warning, `hides_action`, whose `hint` writes the name of the action whole: `"machine.ask": {ok: true}`. Any other example at that place is one of a value, as anywhere: `example last_line("") gives "no output"` after an action is an example of the function.
- The second value says what must follow. A list is the actions that are then used, in order, however the run ends; an empty list when a rule is not set off. An element is the name of an action as a text, or a record with one field, as `{"light.set": {on: true}}`: the field names the action, and its value the arguments that must be as written. An argument that it does not name is not compared, at every depth, and `none` stands for one that the call did not give. What is compared is what the call gave: a default that the pack declares is put in by the host, and is not given. An element that is neither a text nor a record with one field, an action that the place does not mount, an argument that the action does not take, and a value of the field that is no record are `bad_example`, with the nearest name or with the way to write it: for `gives [{"out.print": "hi"}]` the hint is `{"out.print": {text: "hi"}}`. Any other value is what the run gives, its answer or what it returns: a record there need hold only the fields that must be as written, at every depth, and `none` stands for nothing given. In an example of a rule, an answer after `gives` may stand as the rule writes it: `gives deny("not here")` says the same as `gives {answer: "deny", text: "not here"}`.
- In an example no action is used. Each call gives the value that is given for its action, or `none` without one, a time that a rule or a `wait` waits counts as passed, a `when` holds through it, the steps of a rule with `every` are done once, a `wait until` goes on where its value holds with what is given and is at its limit otherwise, and no other run of the rule goes on. A deferred call stands in the list where it is done.
- An example that does not hold is an error of its file, `bad_example`, which names both values, each with 1,000 bytes at most and `…` for the rest. The two values are compared within the units of an example: values that hold their parts in several places may hold more than can be gone through, and the finding then says that they were not compared.
