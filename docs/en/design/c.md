---
title: "cotl in a C program"
linkTitle: "C"
weight: 45
description: "The C interface: a header and a library that give a program in C, or in any language that calls C, a host with its functions, files, runs and rules."
---

`cotl.h` and its library put cotl into a program that is not written in Rust. The program registers a function for each fact and each action of its [place](embedding.md), loads files, and does runs in its own process. A file means the same as everywhere: what it may use, what is checked, and what is counted and limited is that of the language.

Where your program can start a child process and its rules need no facts, [`cotl serve`](../reference/serve.md) takes less work, and a defect there cannot reach your program.

## The library

Each [release](https://github.com/nowa/cotl/releases) from 0.2.4 on has an archive for Linux, macOS and Windows, `cotl-c-VERSION-TARGET`, with `cotl.h`, the shared and the static library, and the licenses. It may be unpacked anywhere. A compiler finds the library there by `pkg-config`, and the program by the `rpath`:

```sh
export PKG_CONFIG_PATH=FOLDER/lib/pkgconfig
cc program.c $(pkg-config --cflags --libs cotl) -Wl,-rpath,FOLDER/lib
```

The shared library is `libcotl.so.0.2` on Linux and `libcotl.0.2.dylib` on macOS, so a program takes any version of its line, and no other. With Visual Studio, `FOLDER\include` has the header, `FOLDER\lib\cotl.dll.lib` is what is linked, and `FOLDER\bin\cotl.dll` stands beside the program. A program that links the static library, `libcotl.a` or `cotl_static.lib`, defines `COTL_STATIC`.

For another system, `cargo build --release -p cotl-c` makes the library from the source.

The header is for C11 and C++11 and later. Each function stands there with what it does.

## A first program

A game has hit points. Its scripts read them as a fact and change them with an action:

```c
#include "cotl.h"
#include <stdio.h>

typedef struct { int64_t hp; } game;

static int hp(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    (void)args, (void)count;
    *out = cotl_int(((game *)call->user)->hp);
    return COTL_DONE;
}

static int hp_add(const cotl_call *call, const cotl_value *args, size_t count, cotl_value *out) {
    game *g = (game *)call->user;
    (void)count;
    if (args[0].i > 100) {
        return cotl_failure("too_much", 8, "at most 100 at a time", 21, 1, out);
    }
    g->hp += args[0].i;
    *out = cotl_int(g->hp);
    return COTL_DONE;
}

static const char PLACE[] =
    "{\"place\": \"card\", \"level\": 2, \"packs\": [\"game\"], \"units\": 100000, \"calls\": 100}";
static const char PACK[] =
    "{\"pack\": \"game\", \"version\": 1,"
    " \"facts\": [{\"name\": \"hp\", \"type\": {\"type\": \"integer\"}}],"
    " \"actions\": [{\"name\": \"hp.add\", \"main\": \"n\", \"effect\": [\"writes\"],"
    "   \"params\": {\"type\": \"object\", \"properties\": {\"n\": {\"type\": \"integer\"}},"
    "     \"required\": [\"n\"]}}]}";
static const char CARD[] = "action play() {\n  hp.add 3\n  if hp < 10 { hp.add 2 }\n  return hp\n}\n";

int main(void) {
    cotl_host *host = NULL;
    cotl_file *file = NULL;
    cotl_run *run = NULL;
    cotl_value out = cotl_none();
    game g = {4};

    int is = cotl_host_new(PLACE, sizeof(PLACE) - 1, &host, &out);
    if (is == COTL_DONE) is = cotl_host_pack(host, PACK, sizeof(PACK) - 1, &out);
    if (is == COTL_DONE) is = cotl_host_fn(host, "hp", 2, hp, NULL, &out);
    if (is == COTL_DONE) is = cotl_host_fn(host, "hp.add", 6, hp_add, NULL, &out);
    if (is == COTL_DONE) is = cotl_host_ready(host, &out);
    if (is == COTL_DONE) {
        is = cotl_file_load(host, "card.cotl", 9, CARD, sizeof(CARD) - 1, NULL, NULL, &file, &out);
    }
    if (is == COTL_DONE) {
        cotl_drop(&out);
        is = cotl_run_start(file, "play", 4, NULL, &run, &out);
    }
    if (is == COTL_DONE) is = cotl_run_go(run, &g, 0, COTL_NOTHING, NULL, &out);
    if (is == COTL_DONE) {
        printf("%d\n", (int)out.i);
    } else {
        cotl_value json = cotl_none();
        size_t len = 0;
        const char *said;
        cotl_to_json(host, &out, &json);
        said = cotl_text_of(&json, &len);
        fprintf(stderr, "%.*s\n", (int)len, said ? said : "");
        cotl_drop(&json);
    }
    cotl_drop(&out);
    cotl_run_free(run);
    cotl_file_free(file);
    cotl_host_free(host);
    return is;
}
```

It prints `9`. The place and the pack are the [same data](../reference/packs.md) that `cotl check --place place.json --pack pack.json` and an editor read, so keep them as files and give their text.

## What a function gives

Each function gives a number, and writes what belongs to it into `out`. The same number means the same everywhere:

| Number | `out` |
|---|---|
| `COTL_DONE` | What the function gives |
| `COTL_FAILED` | The failure, with `code`, `message`, `by`, `file` and `line` |
| `COTL_FINDINGS` | The errors of a file, as `cotl check --json` lists them |
| `COTL_MISUSE` | The use of the library that is wrong: nothing was done |
| `COTL_FAULT` | A defect of the library: what it was given can only be freed |

Show the findings of a file to whoever wrote it, and log a misuse: it is a defect of your program.

## Values

A `cotl_value` is a structure of 16 bytes. `none`, a bool, an int, a num, a duration and a time stand in it and need no call. A text, bytes, a list and a record are held by the library, and two rules say whose they are:

1. **What a `const` pointer gives is lent.** The arguments of your function are lent until it returns.
2. **What is written into `out` belongs to whoever gets it,** and is given back with `cotl_drop`.

A lent text is no value to hand on: `cotl_clone(&args[0], out)` makes one. The library sees the mistake `*out = args[0]` and says it.

## Functions for facts and actions

- **The arguments** stand in the order of the pack, one for each parameter, with `none` for one that was left out. `cotl_call_given` tells that from a `none` that was written. `cotl_call_named` has all of them as a record.
- **A fact** has its value at once. An action may give `COTL_LATER`: the run then stops with `COTL_NEEDS_CALL`, and goes on when `cotl_run_go` brings the answer. An action without a function is always done later.
- **A failure** is `cotl_failure`, with a code of your own. The file takes it with `else`, or tries again with `retry` where it is not final.
- **Data of your own** comes twice: `call->user` is that of this run, and `call->fn_user` that of the function.
- **No exception and no `longjmp`** leaves a function of yours.

## A run that waits

`cotl_run_go` works until the run ends or needs something, and says what: an action that is done later, a time, a fact that has to change, the next element of a stream. Each request has a number, `cotl_need_id`, which the answer brings back. So a run waits in your event loop like anything else, and no thread stands still for it.

`cotl_run_save` writes a run that waits as a text, and `cotl_run_resume` takes it up from there, also in another process and with a later version of the library. It refuses where the file has changed. A run in the middle of a stream, or of calls side by side, cannot be saved, and the reason is given.

## Rules

`cotl_rules` does the [rules](../reference/rules.md) of some files: when a run begins, waits, ends and is taken up again. Your program tells it what came, with the time, and takes what is to be done with `cotl_rules_next`, a record with its `kind`:

| `kind` | What to do |
|---|---|
| `keep` | Put the `state` of the `file` away, before the next one is taken |
| `call` | Do the action `do` with the arguments `with`, and say how it ended with `cotl_rules_answer` under the number `call` |
| `answer` | Hand the answer to whoever asked with the event `event` |
| `open`, `next`, `close` | Begin a stream, give its next element under the number `call`, let it go |
| `give_up` | Nobody waits for the answer to this `call` any more |
| `began`, `ended`, `condition_failed`, `not_set_off`, `circles`, `overfull`, `let_go` | Tell whoever looks after the rules |

Your registered functions serve the rules too, so only an action that is done later comes as a `call`. Come back when something else happens, and at the time that `cotl_rules_wake` gives.

For rules of the [clock](../reference/rules.md), give the host the pack that `cotl_clock_pack` lends. It has the two events that `cotl_rules` sets off itself, `clock.at` and `clock.tick`, and nothing else. Where rules are to read `clock.now` too, give the pack that `cotl describe pack clock` prints in its place, and register a function for that fact.

`cotl_rules_end` ends the runs, or leaves those that are kept for the next start. A deferred step may still wait for an action then. Take what is to be done and answer as before, until `cotl_rules_over` says that nothing is left.

## Threads and limits

A host that is ready may be used by several threads at once. A file, a run and rules stay in the thread that made them, and say so where another one uses them. A single value does not know its thread, so the library cannot see that mistake: write as JSON what goes to another one. A `cotl_stop` ends from any thread what is being computed, as where a person presses a key. How much a run may do is set by the [`units` and `calls`](../reference/limits.md#setting-the-limits) of the place.

A function of yours may load files and do other runs. It may not go on with the run that called it, or free it.

## Other languages

Every function passes values by pointer, every text has its length, and nothing needs a macro, so a tool that reads headers makes the binding. Where functions of C cannot be made while the program runs, register one for all names and tell them apart by `fn_user`.
