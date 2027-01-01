# The performance baseline of cotl

This folder measures what the language costs, and holds each change against a recorded baseline. It is not published as a crate.

## What is measured

| Group | Measures | One unit |
|---|---|---|
| Start | `start_empty`, `start_ten`, `start_lines`: `cotl run` on a script without a step, on one that starts ten programs, and on one that goes through a file of 20,000 lines | The process |
| Programs | `cond`, `sum_of`, `fib`, `words`, `append`, `join_of`, `fields`, `records`, `order`, `pattern`, `texts`, `json_read`, `json_write`, `shell_seen`, `times`: the `let`s of [programs.cotl](src/programs.cotl); `axis`, `halved`, `circle`: the `let`s of [numbers.cotl](src/numbers.cotl); `ranged`: a loop over a `range`, the `let` of [loops.cotl](src/loops.cotl); `untyped`: a loop that uses functions whose heads name no type, the `let` of [functions.cotl](src/functions.cotl); `kinds`: records of three kinds, each read as its own and given its part of a `match`, the `let` of [kinds.cotl](src/kinds.cotl) | A turn, a call or an element |
| Bytes | `frames`, `digest`, `base64_both`, `gzip_decode`, `zstd_decode`: the `let`s of [bytes.cotl](src/bytes.cotl), on a stream of 512 KiB, and for the last two on a page of 64 KiB that zlib and zstd compressed | For `frames` a frame; for the others a KiB, of the page as it was before |
| Actions | `action`: a loop whose body uses an action of the host, for which the run stops; `action_at_once`: the same where the host does it at once; `action_in_c`: that again, with the host in C and the library `libcotl.so`; and `own_action`: one that uses an action of the file which never waits | A turn |
| Reading | `load`, `format`, `effects`, `examples` on a file of 1,800 lines, and `host`, which builds the place of `cotl run` | A line; for `examples` an example; for `host` the place |
| Rules | `rules_1`, `rules_100`, `rules_1000`: an event that sets off one rule among so many, `rules_load`, which reads 1,000 rules, and `kept`, an event that changes one record of a table of 1,000 that is kept, up to the bytes that a host writes | An event; for `rules_load` a rule |
| Editor | `edit`: a change in the middle of a file of 1,800 lines, up to its diagnostics, and `complete`, the same with a completion | A change |

Each measure has two figures:

- **`instructions`** is the number of instructions in user space for one unit, counted by Cachegrind. A measure runs once with its rounds and once with none, and the difference is divided by the units. So the preparation is not in the figure. For the start it is the whole process, counted by Callgrind, but for one function of the C library, as told below.
- **`heap`** is the largest number of bytes that the heap of the process holds with one round, counted by DHAT, with the data that the measure works on.

Both are the same on an idle machine and on a busy one. That is why the check uses them, and not times.

## The check

`cotl run tasks.cotl bench` builds the binaries into `target/bench`, counts every measure and holds it against [baseline.json](baseline.json). It needs Valgrind and `getconf`. With the folder of another such build, it also holds each count against that one. GitHub gives it the version that a change begins at: for a pull request the branch that it goes into, and for a push the commit that the branch was at.

The file has a **floor** for each count: the least that it was in any version. Four things fail the check:

- **A count more than 2% over its floor.** However many versions a loss is spread over, 2% is all there is.
- **A count that one change raises by more than 0.5%,** where the change does not say so. Two builds of one source differ by less than half of that, and by no more than 0.05% where their checkouts have paths of one length. A measure that takes and gives back many small pieces of memory may move further with the state of the heap, though the code does the same: `shell_seen` did by 0.64%. Whether it is that shows in a count with `glibc.malloc.mxfast=0` in `GLIBC_TUNABLES`, which leaves out the fast bins of the C library. The change says so in `said`: `{"version": "0.1.0-alpha.95", "count": "format instructions", "why": "…"}`. A change of several commits is held as one, and each of its versions may say it. The floor stays where it was.
- **The mean of the instructions, or of the heap, more than 0.5% over the floors.** That finds a loss that is small everywhere.
- **A count more than 10% under its floor.** Either a change made something faster and has not run `keep`, or part of the program is counted no longer. So this check cannot pass because it counts less than it did.

The job prints its counts at the end. Four actions of [bench.cotl](bench.cotl) write them into the file, each from a file with such a line:

- **`keep COUNTS`** takes each count that is under its floor. A change that makes something faster runs it, or a later loss of the same size goes unnoticed. It raises nothing.
- **`raise COUNT --counts COUNTS --version VERSION --why …`** raises the floor of one count. The maintainer decides whether the reason holds, and `raised` keeps it.
- **`measures COUNTS`** is for a measure that is new or gone. A new one gets its counts for a floor, and the floor of one that is gone is let go. The others stay.
- **`move OLD --new NEW --why …`** is for another compiler, C library or Valgrind, or another way of counting, which change the counts too. The check fails where `by` names others than the job has. `OLD` and `NEW` are the counts of one source, with the tools that the floors were counted with and with the others. Each floor keeps its distance to what that source takes, and `moved` says from what to what.

What does not belong to the source is held still:

- **The keys of the hash tables** are fixed in this build (`--cfg fuzzing`). A program for people draws them anew at each start, and `cond` then takes 0.3% more or less from one run to the next.
- **The functions of the C library** are the plain ones, whatever the processor has. Those for AVX2 take more instructions where a text lies near the end of a page, and each build lays its texts out anew.
- **The list of the mappings of the process** is left out of a start. Rust asks the C library where the stack lies, and `pthread_getattr_np` reads that list: a fifth of what an empty script takes, with some 4,300 instructions for each line. Whether the data of a program makes one line more depends on where its last page begins, so a change that has nothing to do with the start could raise its count by 1%.
- **The folder, the names and the environment** are the same: the programs are copied into one folder under names of one length and started from there.

On another machine, compare two builds instead. Build each with `RUSTFLAGS="--cfg fuzzing"`. Each argument is a folder with the binaries `cotl` and `cotl-bench`:

```sh
cotl run bench/bench.cotl compare OLD/target/bench/release target/bench/release
```

## Times

```sh
cotl run bench/bench.cotl times target/release
cotl run bench/bench.cotl times OLD/target/release target/release
```

This times every measure on one processor and takes the builds in turns. It times the same programs in Python ([reference.py](reference.py)) and Lua ([reference.lua](reference.lua)), and the start beside `bash` and `dash`, where they are installed. Run it on a machine that does nothing else: the first line shows its load.

The goal for a program is to be no slower than the faster of Python and Lua.

[中文说明](README.zh.md)
