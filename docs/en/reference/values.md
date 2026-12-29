---
title: "Values and operators"
weight: 20
description: "The kinds of value, every operator, how names are found, and the codes with which a value fails."
---

| Kind | Written | Notes |
|---|---|---|
| `none` | `none` | Nothing. |
| `bool` | `true`, `false` | |
| `int`, `num` | `12`, `0.5` | An `int` is a whole number of 64 bits with a sign. A `num` is a number of 64 bits with a point: it is always a finite number, and it has one zero, so `-0.0` is `0.0`. The two compare by their size, whichever each is. |
| `text` | `"a"`, `'a'`, `f"a {b}"` | A sequence of Unicode characters. |
| `duration` | `200ms`, `30s`, `10m`, `2h`, `1d` | Whole microseconds, of 64 bits with a sign. One that is written with a point, as `1.5h`, is the nearest microsecond, and half of one is the microsecond above. |
| `time` | from a host, and from `time.parse` | A moment, in whole microseconds, within the years 0000 to 9999. It has the fields `year`, `month`, `day`, `hour`, `minute`, `second` and `weekday`, 1 for Monday, in the time zone of the host. |
| `list` | `[1, 2]` | |
| `record` | `{name: "a", (key): 2}` | Fields with names, in the order in which they were written. A key in round brackets is computed, and must be a text. |

A pattern is not a value. It stands only on the right of `matches` and as an argument of a function `re.*`, so every pattern of a file is known when the file is read. A `let` of the file may give a pattern a name, `let word = re"[a-z]+"`. The name stands where the pattern may, and in a file that uses this one it is `lib.word`. It is no value either: anywhere else it is `syntax`, and a `let` among the steps or at the head of a value names no pattern.

| Written | Gives | Fails when |
|---|---|---|
| `a.name`, `a["name"]`, `a[2]` | The field of a record, or the element of a list or the character of a text at that place, from 0, and from the end when negative. | `a` is `none`; the field or the place is not there. |
| `a ?? b` | `a`, or `b` when `a` is `none` or fails with `not_there` or with `bad_input`: the data has not got what was asked for. | `a` fails with another code; `b` fails. |
| `a or b`, `a and b` | `a or b` is `a` when `a` holds, else `b`. `a and b` is `b` when `a` holds, else `a`. The right side is computed only when it is needed. | |
| `not a` | `true` or `false`, by whether `a` holds. | |
| `a == b`, `a != b` | Whether they are equal. Values of two kinds are not equal, except an `int` and a `num` of the same size. | |
| `a < b`, `<=`, `>`, `>=` | The order of two numbers, two texts by their characters, two durations or two times. | The kinds differ. |
| `a in b`, `a not in b` | Whether `a` is an element of the list, a key of the record, or a part of the text. | `b` is none of the three. |
| `a starts b`, `a ends b` | Whether the text begins or ends with the text, or the list with the list. | The kinds differ. |
| `a matches b` | With a text on the right, a pattern with stars that the whole of `a` must fit: `*` is any run of characters other than `/`, `**` any run, `?` one character other than `/`. With a pattern, whether it is found anywhere in `a`. | `a` is not a text. |
| `a + b` | The sum of two numbers; two texts or two lists joined; a time or a duration moved by a duration. | Other kinds; a result past the range of its kind. |
| `a - b`, `a * b`, `a / b`, `a % b` | As in arithmetic. `/` gives a `num`. Two times give a duration, and a time or a duration less a duration is moved back by it. A duration times a number, or divided by one, is a duration; a duration divided by a duration is a `num`. `%` has the sign of what it divides by: `-1 % 5` is 4. | Division by 0; other kinds; a result past the range of its kind. |
| `if c then a else b` | `a` when `c` holds, else `b`. Only that one is computed. | |
| `any x in xs where c` | Whether `c` holds for an element. `all`: for every element. `count`: for how many. `first`: the first such element. Without `where`: whether there is one, `true`, how many there are, and the first. | `xs` is not a list; `first` finds none. |
| `[v for x in xs where c]` | A new list, of `v` for each element for which `c` holds. | `xs` is not a list. |
| `[v for x in xs where c take n]` | The same, for the first `n` elements for which `c` holds. The elements after them are not looked at. With or without `where`. | `n` is not an `int`. |
| `{(k): v for x in xs where c}` | A new record, with a field for each element for which `c` holds: `k` is its name and `v` its value. A name that comes again keeps its place and gets the later value, as with `set`. With `take n`, it is made of the first `n` elements for which `c` holds, however many fields they give. | `xs` is not a list; `k` is not a text; `n` is not an `int`. |

## Names

- **A name** is looked for in this order: a name given inside the value or the steps, with `let`, `for`, `as`, or as a parameter; a name of the file; `event`, `event_name` and `failed`, where they are; a fact of the place. A name that is none of them is an error when the file is read: `not_here` when a pack of the host has it and the place does not mount it, and `no_fact` otherwise, with `nearest`.
- **A name before brackets,** as in `pad(t)`, is a function, a fact with arguments or an answer. It is looked for in this order: a function of the file; a function of another file, behind the name that a `use` of the file gave it; an answer of the events of the rule, or a fact with arguments that the place mounts; a function of the language. So for these names too, what the file writes comes first, what its place gives comes next, and the language comes last. A name that is given inside the value or the steps hides none of them, since no value is called: after `use "my.cotl" as json`, the function `fn decode(json: text) = json.parse(json)` uses the `parse` of `my.cotl`. A fact without arguments, and one that the place does not mount, hide nothing either, since brackets cannot mean them: at a place with a fact `lines`, `lines(t)` is the function. A name of the file that hides another is not reported, since the file shows it. An answer or a fact that hides a function of the language does not show in the file, so each use of it is a warning, `hides_function`, whose hint names the pack, or each of the packs where the events of the rule are of several.
- **A name with dots** is read from its left: the longest beginning that is a name, and the words after it as fields. `clock.now` is a fact, `clock.now.hour` the field `hour` of its time, and `event.path` the field `path` of `event`. A name of a [family of facts](packs.md#packs), as `var.file`, is a name as the others are.

## Facts

- **A fact** has the type that its pack gives it, and is read from the host when the value is computed. A fact whose type does not take `none` always has a value, and `??` after it is a warning, `never_none`, whose fix is `or`. A value that is written and a parameter whose type does not take `none` always have one too, and `??` after them is the same warning. `??` is read before a comparison, so `first x in xs where x > 0 ?? 0` has its `??` after the `0`, and fails where no element fits: there the fix puts round brackets round the `first`.
- **A fact with arguments** is written as a function is: `env("HOME")`. Where every argument may be left out, the name alone reads it as well, and means what empty brackets do: `script.lines` is `script.lines()`.

## Functions of a file

- **A `let` at the head of a value** names a part of it for what follows. A `let` of a file is computed again in each value or run that reads it.
- **A function given to a function.** `NAME => VALUE` stands as an argument where the table of [The language: functions](functions.md) says that a function is taken, and is the value for each thing that the function hands it under that name. It reads the names around it. It is no value: it is not named, not kept, not given to a function or an action of a file, and no parameter is called. Anywhere else it is `syntax`.
- **A function of a file** computes a value from its parameters, which are written as those of an action are, with a type and with a value after `=` where wanted. A parameter of a function that has no type takes any value, where that of an action is a text. A parameter whose value after `=` is `none` takes `none` beside its type, in a function and in an action. A value after `=` is held to the type of its parameter as an argument is: a written one when the file is read, and a computed one where the parameter is left out, as `bad_arguments`. After `=` it is one value. With a block, it is the steps that only compute: `let`, `set`, `if`, `for`, `break`, `continue`, `return`, `fail`, and `while` at level 3. A `set` in it gives a new value to a name of the block and to nothing else. A use of an action, `wait`, `defer`, `stop`, a `for` over a stream and a `set` of a kept value are errors there when the file is read, `not_here`, with the hint to write an action. The function gives what its `return` gives, and `none` at the end of its block; a `fail` fails the value with that failure. At levels 1 and 2 it must not reach itself, by any chain of the functions of the file. The reader follows the calls, and a chain that closes is an error of each function in it, `cycle`.

## Types of parameters

- **A type of a parameter** takes the kind of its name and no other, but for `num`, which takes an `int` too. A duration is no `num` and a time is no `text`, though JSON writes them as a number and as a text. An action whose parameter has a duration after `=` and no type has a text there, `limit = 5m`, and that is an error with the `hint` to write `limit: duration = 5m`.
- **`any`,** as the type of a parameter, takes every value, `none` as well. It is for a function, where it says what a parameter without a type takes, and for an action whose name begins with `_`. For any other action it is `syntax`: such an action is called from outside the file, as from a command line, whose word `3` may be meant as a text or as an int, and only a type says which.
- **`words`,** as the type of a parameter, is a list whose elements are all texts, as `shell.words` gives one and as a command is written. A list with any other element is `bad_arguments`, when the file is read where the elements are known, and else at the use. In every other way it is a list: `args: words = []` may be left out, `args: words` may not, and an empty list is one of texts. What a command line gives it is the host's to say, as [`cotl run`](run.md#the-command-line) does.

## Patterns

- **A pattern** has the syntax of RE2 without `\C`, without named classes of Unicode other than `\pL`, a letter, `\pN`, a number, and `\pZ`, a space or another separator, and with the flags `i`, `m` and `s`. A repetition with a count, as `{3}` and `{2,5}`, takes a count of 1,000 at most, as in RE2. The size of a pattern is the number of its characters, where an escape and a class in square brackets count as one, and where each repetition with a count is written out as copies of what it repeats: as many as its largest count, or as its least where it has no largest. It is at least one for each whole 16 bytes of the text of the pattern. A pattern of a size over 10,000 is `syntax` when the file is read. An implementation must match in time that is at most in proportion to the length of the text times the size of the pattern. Brackets stand 64 deep at most in a pattern. `\pL` is a character that Unicode calls alphabetic and that is no number, `\pN` is a character of its categories Nd, Nl and No, and `\pZ` is one of Zs, Zl and Zp. Each may be written with braces, as `\p{Z}`, and turned, as `\PZ` and `\p{^Z}`. The ends of a line and the tab are none of `\pZ`, and `[\s\pZ]` takes them too. Where case does not count, two characters are the same where the lower case of their upper case is the same, each taken from the mapping of Unicode where that is one character, and as the character itself where it is several; a class takes a character where it holds one that is the same as it, so `(?i)[s]` takes what `(?i)s` takes. A match is the one that RE2 finds: the first in the text, and there the one that the pattern prefers. Of the matches of `re.all` and `re.replace`, an empty one that stands directly after the match before it is left out.

## Ranges, texts and JSON

- **A number past its range.** An `int`, a `num`, a duration or a time that an operation or a function would give past its range fails with `out_of_range`, and so does a `num` that would be no number. A number or a duration that is written past its range is `syntax` when the file is read.
- **A value as a text.** `f"{x}"`, `text(x)` and `join` write a value in one way. A text is itself, a `bool` is `true` or `false`, and an `int` is its digits. A `num` is the fewest digits that are read back as the same `num`; of those the nearest to it; and of two that are as near, the one whose last digit is even. They are laid out as ECMAScript lays a number out, and with a point where the `num` is whole: all of the digits from 0.000001 up to 1e21, as `3.0` and `0.00001`, and an exponent outside that, as `1e+21` and `1.5e-7`. A duration is as the language writes one, in the largest of its units of which it is a whole number, as `90m` and `1500ms`, and in milliseconds with a point where it has a part of one. A time is as RFC 3339 writes it, in the zone of the host, with `Z` for UTC. A list and a record are not written so, and fail with `wrong_kind`: `json.text` writes them. `none` is not either, and fails with `not_there`, as where any operation is given `none` and does not take it.
- **A value as a file writes it.** Where a tool shows a value, as in a call that it prints, it writes the value as a file would: `none`, `true` and `false`, an `int`, a `num` and a duration as above, a text in double quotes with its escapes, a list in square brackets, and a record in braces with a name in quotes where it is no plain name. A control character of a text is written as `\u{…}`, so what is written is one line. A time is the use of `time.parse` that gives it, in UTC, and a `num` that is laid out with an exponent is the use of `num` on its text. Read as a value, what is written gives the value again.
- **Between a value and JSON,** in the arguments of an action, in what it gives and in the fields of an event: a record is an object, a list an array, `none` is `null`, a duration is its seconds as a number, and a time is its text of RFC 3339.

A value that fails has one of these codes, or the code that a `fail` in a function of the file gives:

| Code | When |
|---|---|
| `not_there` | A field, a place or an element that was asked for is not there, or a part of `none` was asked for, or an operation or a function was given `none` where it takes none, or a file that a fact was to read is not there. |
| `wrong_kind` | An operation or a function got a kind of value that it does not take, and that is not `none`. |
| `bad_input` | A function could not read its text: as a number, as JSON, CSV or TOML, as a time or as a command line. A text whose number is past the range of an `int` is no `int`. Or what a fact read is not UTF-8. |
| `out_of_range` | A division by 0; an `int`, a `num`, a duration or a time past its range; a `concurrent` or a `parallel` of less than 1; a `retry` of less than 0; a base that is not from 2 to 36; or a `digits` of less than 0 or a `whole` of less than 1, for `text`. |
| `refused` | The host refused this use of a fact, or the system refused it to the host. |
| `limit` | A limit of [The language: limits](limits.md) was reached. |

A condition that fails does not hold, whatever `not` stands before it, and the host keeps the failure for the person to see.
