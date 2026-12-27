# The performance baseline of cotl

This folder measures what the language costs, and holds each change against a recorded baseline. It is not published as a crate.

## What is measured

| Group | Measures | One unit |
|---|---|---|
| Start | `start_empty`, `start_ten`: `cotl run` on a script without a step, and on one that starts ten programs | The process |
| Programs | `cond`, `sum_of`, `fib`, `words`, `append`, `join_of`, `fields`, `records`, `order`, `pattern`, `texts`, `json_read`, `json_write`, `shell_seen`, `times`: the `let`s of [programs.cotl](src/programs.cotl) | A turn, a call or an element |
| Actions | `action`: a loop whose body uses an action of the host | A turn |
| Reading | `load`, `format`, `effects`, `examples` on a file of 1,800 lines, and `host`, which builds the place of `cotl run` | A line; for `examples` an example; for `host` the place |
| Rules | `rules_1`, `rules_100`, `rules_1000`: an event that sets off one rule among so many, and `rules_load`, which reads 1,000 rules | An event; for `rules_load` a rule |
| Editor | `edit`: a change in the middle of a file of 1,800 lines, up to its diagnostics, and `complete`, the same with a completion | A change |

Each measure has two figures:

- **`instructions`** is the number of instructions in user space for one unit, counted by Cachegrind. A measure runs once with its rounds and once with none, and the difference is divided by the units. So the preparation is not in the figure. For the start it is the whole process.
- **`heap`** is the largest number of bytes that the heap of the process holds with one round, counted by DHAT, with the data that the measure works on.

Both are the same on an idle machine and on a busy one. That is why the check uses them, and not times.

## The check

`cotl run tasks.cotl bench` builds the release binaries, counts every measure and compares it with [baseline.json](baseline.json). It needs Valgrind and `getconf`. A figure more than 2% over its baseline fails the check. GitHub runs it for every pull request.

- **A figure that has to rise** is written into the baseline in the same pull request, which gives the reason. The maintainer decides whether the reason holds.
- **A figure that falls** passes, and the job prints the new baseline. Write it into the file as well, or a later loss of the same size goes unnoticed.
- **The compiler, the C library and Valgrind** change the figures too. The baseline names the versions with which it was counted, those of the job on GitHub, and the check fails where they differ. The job then prints the new baseline, ready to be committed.

On another machine, compare two builds instead. Each argument is a folder with the binaries `cotl` and `cotl-bench`:

```sh
cotl run bench/bench.cotl compare OLD/target/release target/release
```

## Times

```sh
cotl run bench/bench.cotl times target/release
cotl run bench/bench.cotl times OLD/target/release target/release
```

This times every measure on one processor and takes the builds in turns. It times the same programs in Python ([reference.py](reference.py)) and Lua ([reference.lua](reference.lua)), and the start beside `bash` and `dash`, where they are installed. Run it on a machine that does nothing else: the first line shows its load.

The goal for a program is to be no slower than the faster of Python and Lua.

[中文说明](README.zh.md)
