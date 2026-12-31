---
title: "Handle data of several kinds"
linkTitle: "Data of several kinds"
weight: 46
description: "How a file of cotl reads data that is one of several things, gives each its part with match, and is told when a new kind has none."
---

What a service sends is often one of several things under one name: a message is a push, a release or a comment, and each has fields that the others have not. This page declares the kinds, gives each its own steps, and says what happens when the service adds one.

## Name the kinds

Declare what you need of each, with the text that tells it apart, and give all of them a name:

```cotl
record push { event: "push", branch: text, commits: int }
record release { event: "release", tag: text, draft: bool = false }
record comment { event: "comment", author: text, body: text = "" }
record message = push | release | comment

example message(json.parse('{"event": "push", "branch": "main", "commits": 2, "id": 7}')) gives {event: "push", branch: "main", commits: 2}
example message(json.parse('{"event": "push", "branch": "main"}')) fails {code: "bad_input"}
```

`message(x)` looks at `event`, reads `x` as the record that has this text, and fails where nothing fits. After it, no step has to ask whether a field is there.

## Give each its part

```cotl
record push { event: "push", branch: text, commits: int }
record release { event: "release", tag: text, draft: bool = false }
record comment { event: "comment", author: text, body: text = "" }
record message = push | release | comment

# One line for a log.
fn line_of(m: message) = match m {
  push => f"{m.commits} new on {m.branch}"
  release => f"{m.tag} is out"
  comment => f"{m.author} says: {m.body}"
}

example line_of({event: "release", tag: "v2"}) gives "v2 is out"

# Tells of each message that stands on a line of the input.
action main() {
  for line in lines(script.input) {
    let m = message(json.parse(line))
    match m {
      push { if m.branch == "main" { out.print line_of(m) } }
      release { if not m.draft { out.print line_of(m) } }
      comment pass
    }
  }
}
```

- In the part `push`, `m` has the fields of a push. `m.tag` there is an error before anything runs.
- A part among steps has a block, or `pass` where nothing is to be done.
- Two kinds that are handled alike share a part: `push | release => …`.

## When a kind is added

Add the record to the declaration, and run `cotl check`:

```text
report.cotl:9:25: error missing_case: no part of this `match` has `fork`
    hint: its part is written `fork => VALUE`
```

Each `match` that has forgotten it is named. With an `else` as the last part nothing is told, since the `else` takes the new kind as well. So name the kinds, and write `else` only where every other kind is to be handled the same, whatever it is.

A service may send a kind before you know of it. Then `message(x)` fails, and an `else` after the step, or `??`, handles that. Where such a message is to be passed over, let the last record take every other text:

```cotl
record push { event: "push", branch: text }
record other { event: text }
record message = push | other

fn branch_of(m: message) = match m { push => m.branch; other => none }

example branch_of(message(json.parse('{"event": "star", "by": "x"}'))) gives none
```

## Values other than records

A part may also have written values, which are held against the value as with `==`:

```cotl
fn said_of(code: int) = match code {
  0 => "done"
  1 | 2 => "wrong use"
  130 => "stopped by a key"
  else => f"failed with {code}"
}

fn mark(state: "open" | "closed") = match state { "open" => "[ ]"; "closed" => "[x]" }

example said_of(2) gives "wrong use"
example mark("closed") gives "[x]"
```

An `int` may be any number, so `said_of` needs its `else`. The type of `state` names its texts, so `mark` needs none, and a third text in the type is told here.

For a pattern, a range or a comparison write `if`: `match` is for a choice whose values can be listed.

What exactly is held and told: [One of several records](../reference/records.md#one-of-several-records).
