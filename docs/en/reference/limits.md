---
title: "Limits"
weight: 80
description: "How much a file, a value and a run may take at each level."
---

| What | Limit | At the limit |
|---|---|---|
| A text | 1 MiB | The value fails with `limit`. |
| A list, and the fields of a record | 100,000 | The value fails with `limit`. |
| Values, steps and brackets inside one another | 64 deep | The file is not read: `syntax`. |
| A file | 1 MiB | The file is not read: `syntax`. |
| Functions, actions and `let`s of a file inside one another, at every level | 64 deep | The value or the run fails with `limit`. |
| The work of one value, and of one run between two waits | The place's `units`, where it sets them | The value or the run fails with `limit`. |
| The calls of one run: each use of an action of a pack, also each of a `retry`. A use of an action of the file is no call | The place's `calls`, where it sets them | The run fails with `limit`. |
| An example, and a run that is worked out and not done, at a place that sets no `units` or no `calls` | 10,000,000 units; 10,000 calls | It ends there, and the finding or the output says so. |
| The deferred steps of one run | They count in the run's `units` and `calls`, as its other steps do. Once the run has reached one of the two, its deferred steps together have a tenth of the place's `units` and a tenth of its `calls` beside those, each rounded up to a whole one; in an example and in a run that is worked out, a tenth of the numbers of the row above | Past that tenth, the deferred steps that are left are not done, and the run ends as failed: with `limit`, unless it had failed before. |
| The deferred steps of a run that the host ends | A time that the host states | The deferred steps that are left are not done. |
| What a place that keeps holds for one file: its kept values and its runs that wait, counted as they would be written in JSON | 16 MiB | A `set` of a kept value that would pass it fails with `limit`, and the kept value stays as it was. A run that would pass it by beginning to wait, in `wait`, `wait until`, `held` or `every`, fails with `limit` where it would have waited. A `set` that makes what is kept smaller is never refused. |

A unit is one operation, one use of a function, one step begun, one test of a `while`, one element gone through, or each 64 bytes, or part of 64 bytes, of a text that an operation or a function goes through or makes. Units are counted from the text, and not from how an implementation runs it: the same file, with the same facts and the same results of its actions, counts the same wherever it runs. A list that is given to a parameter of type `words` counts a unit for each element, before the elements are looked at: it counts the same where one of them does not fit. So does the list after `=` where none is given, and so does one with which a host begins an action, beside what that counts as a value that the host hands over. A fact that is read counts as a function that made what it gives: the texts in it, and the elements and the fields of the lists and the records in it. So does everything else that a host hands a run: the arguments that it begins an action with, what an action gave, the message of a failure and what it carries, and each element of a stream. Each is held to the sizes of values as well. Where a pattern is matched, the units of the text are multiplied by the size of the pattern, which for a pattern with stars is its length. A `set` that gives a name its own value with something added at the end, `set NAME += VALUE` or `set NAME = NAME + VALUE`, counts what is added, and the rest of the value only where something else still holds it. What an action of a file does while a run uses it counts in that run. The work of a run is counted anew after a wait in which time passes: a `wait`, a `wait until` that waited, and the `wait` of a `retry`. One of no time or less begins no new count, and neither does the wait for an element of a stream. A host may set the first four lower for a place, the first two higher and the last either way, and must say so in the place. The numbers may still change before version 1.
