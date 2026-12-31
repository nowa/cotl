---
title: "Records that a file declares"
linkTitle: "Declared records"
weight: 35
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

Data from outside is often one of several things: a change adds, removes or renames a file. A `record` with `=` names the kinds that there are.

```cotl
record added { kind: "added", path: text, lines: int = 0 }
record removed { kind: "removed", path: text }
record renamed { kind: "renamed", from: text, to: text }
record change = added | removed | renamed

fn kinds(all: [change]) = [c.kind for c in all]

example change({kind: "added", path: "a.txt"}) gives {kind: "added", path: "a.txt", lines: 0}
example kinds(json.parse('[{"kind": "removed", "path": "a.txt", "id": 7}]')) gives ["removed"]
example change(json.parse('{"kind": "copied"}')) fails {code: "bad_input"}
```

- **What it may name** is two or more records that are declared with fields, of this file or of one that it uses. A name that is itself declared with `=` is `syntax`.
- **The tag** tells the kinds apart. It is a field that each of them has, whose type is one or more written texts, and no text stands in two of them. Where several fields are so, it is the first of these in the order of the first record. Without one the declaration is `syntax`, and the message says what each record lacks. A tag takes no value after `=`.
- **A kind for what is not known yet.** The last record may have `text` as the type of the tag: `record other { kind: text }`. Every value whose tag is none of the others is read as it, so a service may add a kind. Without it a new kind is refused. A record behind such a one is never read: that is the warning `never_equal`, at its name.
- **`change(x)`** looks at the tag and reads `x` as that record. It gives what `added(x)` gives, a record with nothing beside its fields. `change(none)` fails with `not_there`. A value that is no record, one without the tag, a tag that is not among them, and a field that does not fit fail with `bad_input`. The message is about that one kind: `` `change`: `kind` is "copied", and takes "added", "removed" or "renamed" ``.
- **As a type** the name stands wherever that of another record does: `c: change`, `[change]`, a field.
- **What is known of such a value** is that it is one of the kinds. A field that each of them has can be read. One that some have not is `no_field`, with a `hint` that reads the value as one that has it, `renamed(c).to`, and so is one that none has.
