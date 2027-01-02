---
title: "Limits"
weight: 80
group: language
description: "How much a file, a value and a run may take at each level."
---

The numbers below are **defaults**. A program that has cotl inside sets most of them for each of its [places](packs.md#places), lower or higher, and the third column names the field. Those with "No" are the same for every host.

| What | Default | May a host set it? | At the limit |
|---|---|---|---|
| A text, and bytes | 1 MiB | `limits.text` | The value fails with `limit`. |
| A list, and the fields of a record | 100,000 | `limits.list` | The value fails with `limit`. |
| Values, steps and brackets inside one another | 64 deep | No | The file is not read: `syntax`. |
| The fields of a declared record, with those of the records that it names, or of which it is one, counted wherever they are named; and types inside one another | 1,000; 64 deep | No | The file is not read: `syntax`. |
| The records that the declarations with `=` of a file name, counted wherever they are named: their fields, and the texts that the types of these name | 100,000, together | No | The declaration that passes it has an error with the code `limit`, and the file is not loaded. |
| The records and the written texts that the `match`es of a file go through: for each `match` the records of the declaration by which its value was read, or the texts of the type of its value where one of them has no part, and for each part the texts by which it is told from the others. A text counts one for each 64 bytes, or part of them | 1,000,000, together | No | The `match` that passes it has an error with the code `limit`, and the file is not loaded. |
| The values after `=` in the declared records of a file, as their types read them | 1,000,000 elements and fields, together | No | The value that passes it has an error with the code `limit`, and the file is not loaded. |
| A file | 1 MiB | `limits.file` | The file is not read: `syntax`. |
| Functions, actions and `let`s of a file inside one another, at every level | 64 deep | `limits.depth` | The value or the run fails with `limit`. |
| The work of one value, and of one run between two waits | The place's `units`, where it sets them | `units` | The value or the run fails with `limit`. |
| The calls of one run: each use of an action of a pack, also each of a `retry`. A use of an action of the file is no call | The place's `calls`, where it sets them | `calls` | The run fails with `limit`. |
| An example, and a run that is worked out and not done, at a place that sets no `units` or no `calls` | 10,000,000 units; 10,000 calls | By setting `units` and `calls` | It ends there, and the finding or the output says so. |
| The deferred steps of one run | They count in the run's `units` and `calls`, as its other steps do. Once the run has reached one of the two, its deferred steps together have a tenth of the place's `units` and a tenth of its `calls` beside those, each rounded up to a whole one; in an example and in a run that is worked out, a tenth of the numbers of the row above | With `units` and `calls`; the tenth is fixed | Past that tenth, the deferred steps that are left are not done, and the run ends as failed: with `limit`, unless it had failed before. |
| The deferred steps of a run that the host ends | A time that the host states | Yes, the host states it | The deferred steps that are left are not done. |
| What a place that keeps holds for one file: its kept values and its runs that wait, counted as they would be written in JSON, with bytes as base64 in quotes | 16 MiB | `limits.kept` | A `set` of a kept value that would pass it fails with `limit`, and the kept value stays as it was. A run that would pass it by beginning to wait, in `wait`, `wait until`, `held` or `every`, fails with `limit` where it would have waited. A `set` that makes what is kept smaller is never refused. |
| The list of what a file may use, as `cotl effects` gives it | 65,536 uses; 64 MiB as it is written | No | There is no list of the file, and a finding with the code `limit` stands in its place. The file is loaded, checked and run as any other. |
| The JSON Schemas of a file, as `cotl describe --json` gives them | 16 MiB as they are written, together; 64 levels, with the line that holds one | No | The `schema` of the name that would pass it is `null`. Past 16 MiB, so is that of each name behind it. |

## Setting the limits

A host writes what it sets into the definition of the place. What does not stand there keeps its default:

```json
{"place": "report", "level": 2, "packs": ["report"], "units": 5000000, "calls": 200,
 "limits": {"text": 8388608, "list": 500000}}
```

- **`units` and `calls` have no default.** A place of level 1 sets `units`, and one of level 2 sets both. A place of level 3 may leave out either, and then has no such limit. `parallel`, the most calls that go on beside one another in a run, is 1 where it is left out.
- **Each place has its own.** A program may read its own files at a place with much room, and those of others at one with little.
- **A file cannot change them,** and no `else` takes a failure with the code `limit`.
- **A higher limit is paid for by the host.** `limits.text` and `limits.list` bound how large one text and one list may be, and so how much memory a file can use, and `units` bounds how long a run may compute. So raise them only as far as the data needs.
- **The checks use the same place.** `cotl check --place FILE` works out the examples with the limits of that file, and `cotl describe place --place FILE` prints those that hold there.

The places of the tool itself:

| | `cotl run` | `cotl serve` |
|---|---|---|
| A text, and bytes | 64 MiB | 64 MiB |
| A list, and the fields of a record | 1,000,000 | 1,000,000 |
| `units` | No limit | 10,000,000 |
| `calls` | No limit | 10,000 |
| `parallel` | 64 | 64 |

The others are the defaults above.

### From the command line

The `--place FILE` of a command line may lower or raise each number of `limits`, and no number is the most. Write the whole place out first, and change a number in it:

```sh
cotl describe place run --json | head -1 > big.json
# in big.json, set text in limits to 1073741824
cotl run --place big.json script.cotl
```

- **Begin with the whole place.** A limit that is left out of `limits` is the default above, and not that of `cotl run`. With `{"text": 1073741824}` alone, a list takes 100,000 elements at most.
- **For rules, raise `units` as well.** Their place is the one that `cotl describe place serve --json` writes. What a rule takes in and goes through counts units. `units` and `calls` may be any number too, and a place of level 3 may leave them out.
- **Name the file on the command line, and not in the first line of a file.** There, `place "FILE"` raises no number of `limits` past that of `cotl run` or `cotl serve`. Leave the line out, or write `place run` or `place serve`, and give `--place big.json` when the file is run. An editor and `cotl check` then need no such file.
- **`parallel` is not raised,** and no further name is mounted. Who needs that builds a host of their own, as [Embedding](../design/embedding.md) shows.

What the tool itself holds does not change with a place. It reads 64 MiB of one file at most, be it a file of cotl, of a pack or of a place, so `limits.file` does nothing past 64 MiB. A line of a [recording](run.md#a-recording-and-its-replay) takes 256 MiB at most.

## What a unit is

A unit is one operation, one use of a function, one step begun, one test of a `while`, one element gone through, or each 64 bytes, or part of 64 bytes, of a text or of bytes that an operation or a function goes through or makes. Bytes are counted in another way in five places: a `bytes.part`, and a `slice` of bytes, count one, however long they are, since a reader takes what is left again and again, and with units for its length the whole would count the square of it; a `split` of bytes with `max` counts the bytes that it goes through, up to its last cut, or all of them where there are fewer cuts; `bytes.list(b)` and `split(b, x"")` count one for each element; `hash.sha256` and `hash.hmac_sha256` count four for each block of 64 bytes that SHA-256 goes through, those of the `key` among them, and with no content there is one block at least; and `gzip.decode`, `zlib.decode` and `zstd.decode` count one for each 64 bytes, or part of 64 bytes, that they read, four for as many that they give, and 64 more for each block of compressed data, since a block of a few bytes may ask for a whole set of tables. `find` counts what it goes through: each 64 bytes, or part of 64 bytes, from the place `from` up to the end of what it finds, or up to the end of `x` where it finds nothing, and in a list each element from `from` through the one that it finds, or to the end of the list, with what the comparison of two values counts. What stands before `from` and behind what is found counts nothing, so a file that goes from one place to the next counts the length of the whole about once. Units are counted from the text, and not from how an implementation runs it: the same file, with the same facts and the same results of its actions, counts the same wherever it runs. A list that is given to a parameter of type `words` counts a unit for each element, before the elements are looked at: it counts the same where one of them does not fit. So does the list after `=` where none is given, and so does one with which a host begins an action, beside what that counts as a value that the host hands over. Where a declaration reads a record, that counts a unit for each field that is declared, and where a `[TYPE]` reads a list, one for each element, in both cases before they are looked at. A value of another kind counts none of these. What stands inside counts in the same way when the reading comes to it. A field that is not declared counts nothing. What the reading makes is held to the limits of a record and of a list. A value after `=` in a declaration is held to them as the file is checked, and counts nothing in a run. A fact that is read counts as a function that made what it gives: the texts in it, and the elements and the fields of the lists and the records in it. So does everything else that a host hands a run: the arguments that it begins an action with, what an action gave, the message of a failure and what it carries, and each element of a stream. Each is held to the sizes of values as well. Where a pattern is matched, the units of the text that the match goes through, and one at least, are multiplied by the size of the pattern, which for a pattern with stars is its length. So an empty text counts the size of the pattern once, and so does a match that ends where the text begins. One use of a function counts that once, however many matches it finds. A logarithm, a `math.exp`, a `math.sin`, a `math.cos`, a `math.atan2`, and a `pow` other than of two `int`s with a `power` not below 0 count 100 units each, for their results are worked out to many more places than a `num` has. A `set` that gives a name its own value with something added at the end, `set NAME += VALUE` or `set NAME = NAME + VALUE`, counts what is added, and the rest of the value only where something else still holds it. Something else is another part of the run, or its host. For bytes, a part of more than 64 bytes that shares what it was taken from holds those underlying bytes until it is copied, and adding to such a part counts the rest of it as well. A value that went between a run and its host, in either direction, counts as held by the host, with all that lies in it, until the run changes it: so what a run counts does not turn on whether its host still holds the value. That is so of what a fact, an action or a stream gave and of what each was used with, of what an action began with, of a kept value, and of all that a run holds at a wait where its host may write it down: a run that was made again from what was written counts what one counts that went on. What an action of a file does while a run uses it counts in that run. The work of a run is counted anew after a wait in which time passes: a `wait`, a `wait until` that waited, and the `wait` of a `retry`. One of no time or less begins no new count, and neither does the wait for an element of a stream. At levels 1 and 2 no wait begins a new count while the run goes through a stream, since a stream may have no end and the run would have none either.
