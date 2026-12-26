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
- **Of an action or a rule:** `example RECORD gives …`, directly below it. The record gives the arguments, the event, and what facts and actions give: `proc: {read: ""}` is what `proc.read` gives. A list after `gives` is the names of the actions that are used, in order. Any other value is what the action returns.

No action is used in an example, and no time passes. A file with an example that does not hold is not run, so an example cannot fall behind the code. `cotl check release.cotl` names both values:

```text
release.cotl:17:1: error bad_example: the example gives "v1.4.0", and not "1.4.0"
```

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

The status is that of a real run, here 1. For one action of a file, `cotl try release.cotl:main` does the same, and `cotl try FILE:LINE` for the action or the rule on a line, and `--event JSON` gives the event of a rule. `cotl serve --dry-run` listens to real events and prints the calls that its rules would make.

## In continuous integration

```sh
cotl fmt --check *.cotl
cotl check *.cotl
```

Both end with status 1 where a file has to be changed. `cotl check --json` prints each finding as one JSON object on a line.
