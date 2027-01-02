---
title: "Records that a file declares"
linkTitle: "Declared records"
weight: 35
group: language
description: "How a file says which fields a value has, and how a value is read by that."
---

A file reads much that others wrote: the answer of a service, settings, what an event brings. A `record` among the items of a file says which fields such a value has. It is held to that once, where it comes in and before anything is done with it.

```cotl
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
- **`[TYPE]`,** for a parameter or a field, is a list whose elements each fit the type: `[int]`, `["open" | "closed"]`, `[release]`. Each element is read as a value alone is. `list` is a list of any elements, so `[any]` is `syntax`, with the `fix` `list`. `[text]` takes what `words` takes, and a command line fills the two in different ways ([The command line](run.md#the-command-line)).
- **What fails.** `release(none)` fails with `not_there`. Anything else that does not fit fails with `bad_input`: a value that is no record, a field that is missing, and a field or an element of another kind. So `release(json.parse(t)) ?? none` is `none` for every text that holds no release. The fields are looked at in the order of the declaration, and the first that does not fit is told with its place: `` `release`: `assets[3].size` is a text, and takes an int ``.
- **Times, durations and bytes.** JSON has none of the three, so nothing that `json.parse` gives fits a field of the type `time`, `duration` or `bytes`. Declare `published_at: text`, and read it with `time.parse(r.published_at)`. The finding and the failure say so. It is another matter where a host begins an action with arguments: they are read by their types, at any depth, as [JSON is between a host and a file](values.md#ranges-texts-and-json). So a text of RFC 3339 is a time there, a number of seconds a duration and a text in base64 bytes, for a field as for a parameter.
- **What a declaration does not say.** It says no range, no length and no pattern: `if r.size < 0 { fail "…" }` does. It takes no type as a parameter and takes over no fields of another. It cannot hold itself, by any chain, which is `cycle`: a tree has a field of the type `record` or `list` where it goes on.
- **Its name** is one of the names of the file, as that of a function is, and may be used before the declaration stands. Another file uses it behind its `use`, as `lib.release(x)` and as `r: lib.release`. One that begins with `_` is the file's own. It is none of the words that are types. A word with a dot behind it is no such word: after `use "time.cotl" as time`, `time.window` is the record of that file. It may be the name of a function of the language, which the file then does not reach, as with a function of the file, so a function that the language gains breaks no file. A type that the language gains later is looked for after the names of the file, for the same reason.
- **Its description** is the comment directly above it, and that of a field the comment directly above the field.

## One of several records

Data from outside is often one of several things: a change adds, removes or renames a file. A `record` with `=` names the kinds that there are, and `match` has a part for each.

```cotl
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

## A list that is read as a whole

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
- **As a type** the name stands wherever another type does: `all: reviews`, the type of a field, an element of another list. A command line fills such a parameter as it fills one of `[TYPE]` ([The command line](run.md#the-command-line)).
- **What is known before a run** is what is known of a `[TYPE]`: with the declaration above, `reviews(x)[0].usr` is `no_field`.
- **It stands in no `a | b`,** and is no part of a `match`: these hold the tag of a record, and a list has none. That is `syntax`.
- **It cannot hold itself,** by any chain, as no record can, which is `cycle`.
