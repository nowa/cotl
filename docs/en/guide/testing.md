---
title: "Test and dry-run"
linkTitle: "Testing"
weight: 40
description: "Examples inside a file, the list of what a file may do, and runs that do nothing."
---

A file of cotl can be tested before anything runs, in three steps: examples that stand in the file, the list of what it may do, and a dry run with the values that you choose. This page uses one script, `release.cotl`:

```cotl
# Puts the tag of a version on the commit that is checked out.
action main(version: text) {
  if not (version matches re"^\d+\.\d+\.\d+$") {
    script.fail f"{version} is no version"
  }
  proc.read ["git", "status", "--porcelain"] as changed
  if changed != "" { script.fail "there are changes that are not committed" }
  proc.run ["git", "tag", tag(version)]
  out.print f"tagged {tag(version)}"
}
example {version: "1.4.0", proc: {read: ""}} gives ["proc.read", "proc.run", "out.print"]
example {version: "1.4.0", proc: {read: " M a.md"}} gives ["proc.read", "script.fail"]

# The name of the tag of a version.
fn tag(version) = f"v{version}"

example tag("1.4.0") gives "v1.4.0"
```

## Examples in the file

An `example` is a test that stands beside what it tests. There are two forms:

- **Of a function:** `example VALUE gives VALUE`. Both are computed, and must be equal.
- **Of an action or a rule:** `example RECORD gives …`, directly below it. The record gives the arguments, the event, and what facts and actions give: `proc: {read: ""}` is what `proc.read` gives. A list after `gives` is the actions that are used, in order: each by its name, or with the arguments that must be as written, as `{"proc.run": {folder: "/srv/app"}}`. Any other value is what the action returns. After it, `keeps {failures: 0}` says what the run leaves in the [kept values](../reference/files.md#examples) of the file.

No action is used in an example, and no time passes. A file with an example that does not hold is not run, so an example cannot fall behind the code. `cotl check release.cotl` names both values:

```text
release.cotl:17:1: error bad_example: the example gives "v1.4.0", and not "1.4.0"
```

### Two reads with two values

Where a fact or an action is used more than once and each use is to have a value of its own, write the arguments behind the name:

```cotl
# The greeting of a language, and the one of English where the language has none.
fn greeting(language) =
  let own = file.read(f"text/{language}.txt") ?? ""
  if own == "" then file.read("text/en.txt") else own

example greeting("fr") given {
  file.read("text/fr.txt"): "",
  file.read("text/en.txt"): "Hello",
} gives "Hello"
```

The name alone gives a value for every other call, so `{"file.read": "", file.read("text/en.txt"): "Hello"}` does as well. An argument that is not written is not compared: `proc.read(["git", "status"]): ""` is for that command in any folder.

Where values are given for some calls only and another one comes, the example does not hold, and the finding names that call. Neither `??` nor `else` takes this, so a value that was forgotten is not mistaken for a file that is not there. The rules are in [what is given for one call](../reference/files.md#examples).

### What happens when something fails

What stands in an `else`, and how often a `retry` tries, is code like any other, and mostly the code that nobody ran. Write `fails` and a failure in the place of the value:

```cotl
# Pushes a tag, three times at most, and says why it did not arrive.
action push(name) {
  proc.run ["git", "push", "origin", name] retry 2 wait 5s else {
    out.print f"{name}: {failed.message}"
    return false
  }
  return true
}
example {name: "v1", "proc.run": fails "no network"} gives ["proc.run", "proc.run", "proc.run", "out.print"]
example {name: "v1", "proc.run": fails {code: "exit", final: true}} gives false
```

After `fails` stands what stands after `fail`: a text, or a record with `code`, `message`, `result` and `final`, as many of them as you need. `"file.read": fails {code: "not_there"}` is a file that is not there, which a `??` takes. Each try fails in the same way. For one call alone, write its arguments behind the name: `file.read("a.txt"): fails {code: "not_there"}`.

## What a file may do

`cotl effects` lists each use of an action that changes or reads something outside the file, without running it:

```text
release.cotl:6: starts: proc.read ["git", "status", "--porcelain"]; in main; at most 1
release.cotl:8: starts: proc.run ["git", "tag", …]; in main; at most 1
  command from the argument version
release.cotl:9: prints: out.print f"tagged {…}"; in main; at most 1
  text from the argument version
```

What is written in the file is shown as it is, and `…` stands for each part that is computed: here the program is `git`, and the tag is not known before the run. The lines below a use name [what it comes from](../reference/cli.md#where-a-use-comes-from): `from` says what an argument is computed from, and `by` what decides which value it has or whether the use is made. So a file that sends the name of a folder and one that sends what `env("TOKEN")` gave have different lists. Read this list before you run a file that someone else wrote, or that an agent wrote.

Once you have read it, keep it, and read only what differs in the next version:

```sh
cotl effects --json release.cotl > release.approved.json
cotl effects --since release.approved.json release.cotl
```

The status of the second is 0 where the list and every text are the same, and 1 where one of them is another. See [A list that was approved](../reference/cli.md#a-list-that-was-approved).

## A dry run

`cotl run --dry-run` goes through the script with real arguments and prints each call in place of making it. An `--assume` says what an action or a fact gives:

```sh
cotl run --dry-run --assume proc.read='" M a.md"' release.cotl 1.4.0
```

```text
release.cotl:6: proc.read ["git", "status", "--porcelain"]
release.cotl:7: script.fail "there are changes that are not committed"
release.cotl:7: failed: there are changes that are not committed
```

The status is that of a real run, here 1. An `--assume` may be for one call, as `--assume 'file.read("a.txt")="red"'`; where the run comes to another `file.read` and nothing is assumed for it, the dry run ends there with status 2. A failure is assumed as an example gives one: `--assume 'proc.read=fails "no repository"'`. For one action of a file, `cotl try release.cotl:main` does the same, and `cotl try FILE:LINE` for the action or the rule on a line, and `--event JSON` gives the event of a rule. `cotl serve --dry-run` listens to real events and prints the calls that its rules would make.

## Rules and time

Two events that come close together, a `held` that is a second short, a call that is still going on when the next event comes: what goes wrong in rules is mostly a matter of time and order. `cotl try --events` plays a row of events to the rules of a file by a clock of its own, so three minutes take no time:

```sh
cotl try --events hall.jsonl hall.cotl
```

Each line of `hall.jsonl` says when it counts, and an event, the value of a fact, or how long a call takes and what it gives:

```json
{"at": "0s", "action": "proc.run", "takes": "15s"}
{"at": "10s", "event": "motion", "fields": {"room": "hall"}}
{"at": "5m"}
```

The output has a line for each run that begins or ends, each call and each kept value that is set, with its time, and says why an event did not set off a rule. [Events played by their times](../reference/cli.md#events-played-by-their-times) has the whole of it.

## The same run once more

A script that fails on another machine, or one night in thirty, is hard to look at: by the morning the disk has room again. Let it write down what it was answered:

```sh
cotl run --record last.rec release.cotl 1.4.0
```

`cotl run --replay last.rec release.cotl` then does that run again, on your machine: each program and each file answers as it did then, nothing is done outside, and no time is waited. It ends at the same line with the same status. Put an `out.print` where you want to see a value, or write the repair, and replay the changed script: it goes along the recording as long as it asks for the same, and ends with status 2 where it asks for something else, with a line that says what:

```text
release.cotl:6: not_recorded: the script calls proc.read ["git", "status", "--porcelain", "--untracked-files=no"], and the recording has proc.read ["git", "status", "--porcelain"] here (release.cotl:6)
```

So a repair is seen to go another way, and it is not seen whether that way holds: this takes a run. The recording holds all that the script read, passwords as well, and only you can open the file. [A recording and its replay](../reference/run.md#a-recording-and-its-replay) has the rules.

Rules that did something wrong while nobody watched are looked at in the same way. The host writes down all that they go by, and `cotl try --events` plays it:

```sh
cotl serve --record night.jsonl hall.cotl -- ./motion
cotl try --events night.jsonl hall.cotl
```

With the same rules each run and each call comes as it did, with its time and why an event did not set off a rule. With rules that you have changed the play shows what they do in the same situation, and marks each call that the recording does not have. A play goes on after a difference, since the other rules still tell something. The file is a row of events like the one above: cut it down to the lines that matter, take `files` out of the first line, and keep it beside the rules as a test. [Recording](../reference/serve.md#recording) has the rules.

## How near the limits are

Each place limits the [units and the calls](../reference/limits.md) of a run, and its host sets how many. Short data never comes near a limit, and the data of a real day may, so test with the largest that you expect.

The place in `place.json` gives a run 100,000 units. The second example of this `build.cotl` is the longest output that is expected. An expression makes it, so it need not be written out:

```cotl
place "place.json" pack "build.json"

# Says how many errors a build has printed.
on build.ended {
  let wrong = [line for line in lines(event.output) where line starts "error"]
  if len(wrong) > 0 { out.print f"{len(wrong)} errors, the first: {wrong[0]}" }
}

example {event: {output: "ok\nerror: no file"}} gives ["out.print"]
# The longest output that a build is to have.
example {event: {output: join(["ok" for _n in range(10000)], "\n")}} gives none
```

An example is worked out with the limits of this place, and does not hold where it passes one. When someone changes the rule later, or the host lowers a limit, `cotl check` says so before the file is loaded. With 30000 in the place of 10000:

```text
build.cotl:11:1: error bad_example: the example of the rule `on build.ended` fails with `limit`: the work passed the limit of 100000 units, and was to give none
```

It is `gives none` here, and not `gives []`: a list only says which actions were used, and may hold for a run that fails on the way.

For a rule with a `when` neither of the two finds a limit that the condition passes. A condition that fails sets the rule off as little as one that does not hold, and the rule gives `none` then too. Let the largest event be one for which the condition holds, and write what the rule is to do, as in this `errors.cotl`:

```cotl
place "place.json" pack "build.json"

on build.ended when len([line for line in lines(event.output) where line starts "error"]) > 0 {
  out.print "the build has errors"
}
example {event: {output: f"{join(["ok" for _n in range(10000)], "\n")}\nerror: no file"}} gives ["out.print"]
```

Or write the condition as a function, and give that an example of its own.

`cotl try` says how much is used. Record the events of a day with `cotl serve --record` and play them, and the last lines have the most that a condition and a run of that day came to:

```sh
cotl try --events day.jsonl errors.cotl | tail -n 2
```

```text
10m: a condition used at most 40,950 of 100,000 units
10m: a run used at most 472 of 100,000 units, 1 of 50 calls
```

Units do not depend on how fast the machine is: the numbers from yours hold everywhere. Where they come too near the limit:

- **Shorten first, and then loop.** Where the beginning is enough, cut the text with `slice(event.output, 0, 4000)` before it is split into lines.
- **Do not search a list in a loop.** `x in list` looks from the beginning. To compare two lists of 1,000 elements in this way takes about 500,000 units.
- **Ask what is cheap first.** Where the left of an `and` does not hold, the right is not computed.

## In continuous integration

```sh
cotl fmt --check *.cotl
cotl check *.cotl
```

Both end with status 1 where a file has to be changed. `cotl check --json` prints each finding as one JSON object on a line.
