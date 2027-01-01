---
title: "Concurrency and several cores"
linkTitle: "Concurrency"
weight: 45
description: "What a script or a service does side by side, what runs on several cores, and how to split a service across them."
---

A run does one step at a time, and two runs never touch the same value at the same moment. So cotl has no threads and no locks to write. A file says what may go on side by side, and the program that runs it does the rest:

| What you have | What to write | What happens |
|---|---|---|
| A script that waits for programs, files or times | A call with `each X in LIST concurrent N` | The uses take turns in the run, and what they wait for goes on side by side. |
| A script that computes much itself | An action of the file, called with `each X in LIST parallel N` | Each use is a run of its own, on a core of its own. |
| Rules that wait for programs or calls | `mode parallel N` or `mode queue N` | The runs take turns on one thread, and what they wait for goes on side by side. |
| A rule with a long computation | An action of the file, called with `each X in LIST parallel N` | The uses are done on other cores, and the other runs go on meanwhile. |
| A computation above the step limit of a rule | A script that the rule starts | The rule waits, and the script has no such limit. |
| Rules that together fill one core | Several `cotl serve`, each with its part of the events | Each has a core of its own. |

## In a script

```cotl
# Counts the errors in each log of a folder, and packs the logs that have any.

action _errors(log: text) {
  let found = 0
  for line in file.lines(log) where "ERROR" in line { set found += 1 }
  return {log: log, found: found}
}

action main(folder: text, cores: int = 4) {
  _errors f each f in file.glob(path.join(folder, "*.log")) parallel cores as counts
  let bad = [c.log for c in counts where c.found > 0]
  proc.run ["gzip", "-k", f] each f in bad concurrent 8
  out.print f"{len(bad)} of {len(counts)} logs have errors"
}
```

- **Choose by what a use does.** One that waits is for `concurrent`, and one that computes in cotl is for `parallel`. For an action of a pack, as `proc.run`, the two do the same: the program that it starts is a process of its own in any case.
- **A use with `parallel` shares nothing.** It gets its arguments, and gives back a value or a failure. It reads no standard input and reaches no program that another step started; `cotl check` finds such a use before the script runs. Let each use return what it found, and put the parts together after the call, as `main` does above.
- **The result does not depend on which use was first.** The list has the order of the elements. Where several uses fail, the step fails with the failure of the earliest element.
- **Make the pieces large.** To hand a use to a core takes about a microsecond, so a piece should take much longer than that: a file and not a line, a thousand numbers and not one.
- **Take N from the work.** For computation, the number of cores is the most that helps. For programs and requests, it is what the other side can bear. A script has at most 64 uses going on at a time.

## Rules that answer

`cotl serve` takes the events and does the steps of all rules on one thread. While a run waits for a program, for an action of the source or for a time, the others go on, so one host can wait for hundreds of things at once. Three habits keep a service right and quick. The examples use the pack `hooks.json` of [Write rules](rules.md).

**A rule that answers takes 64 requests side by side.** That is so where its head names no `mode`, so that a request which comes while a run of the rule still waits has an answer too. `mode parallel N` says another number. With `mode single` such a request sets off nothing, and is answered with nothing. For a rule that refuses something, that is a way past it: of two edits at once, a rule that first asks `git` for the branch would refuse one and let the other through. A request beyond the 64 is passed over in the same way. The answer counts the rules that passed it over as `busy`, and a program that asks before it acts takes any count but 0 as undecided, not as leave.

```cotl
place serve pack "hooks.json"

# At most 64 reports are made at a time.
on http.get "/report" mode parallel 64 {
  proc.read ["make-report", "--", event.id] within=8s as report else {
    return respond(503, text="the report is not ready")
  }
  return respond(200, text=report)
}
```

**Read and change a kept value in one `set`, after the wait.** While a run waits, another may change the value. A run that keeps the old one in a `let` and writes it back afterwards undoes what the others did:

```cotl
place serve pack "hooks.json"

keep sent = 0

on http.get "/send" mode parallel 64 {
  # Not `let before = sent` here and `set sent = before + 1` below: of five requests at once,
  # that would count one.
  proc.run ["send-mail", "--", event.to]
  set sent += 1
  return respond(200, text=f"{sent} sent")
}
```

**Keep long computations off the thread.** A run that computes holds up every other run until it waits or ends. The step limit of the place bounds how long that is. Write what computes much as an action of the file and call it with `parallel`, also for a single element. Its uses are done on other threads, and the other runs go on meanwhile:

```cotl
place serve pack "hooks.json"

on http.get "/sizes" mode parallel 4 {
  _lines f each f in file.glob(path.join(event.folder, "*.log")) parallel 8 as counts
  return respond(200, text=f"{sum(counts)} lines")
}

action _lines(f: text) {
  return len(lines(file.read(f)))
}
```

The uses and their run have the one step limit together, so this makes an answer come sooner and allows no longer computation. What takes more than the limit belongs in a script that the rule starts:

```cotl
place serve pack "hooks.json"

on http.get "/errors" mode parallel 4 {
  proc.read [script.tool, "run", f"{script.dir}/errors.cotl", event.folder] within=8s as said
  return respond(200, text=said)
}
```

## A service on several cores

First look at what is busy. Where the host is far below one core, the time goes to what the rules wait for, and more hosts do not help. Where the host fills one core, start several and divide the events among them. Each is a process of its own, shares nothing with the others, and needs no lock.

How to divide depends on what the rules keep:

- **Nothing kept, or nothing that matters between requests:** any division is right. A load balancer may hand out the requests, or each source opens the same port with `SO_REUSEPORT`, and the system hands out the connections.
- **Something kept for each user, room or connection:** all events of one key must go to the same host. A program in front takes the requests, computes a hash of the key and passes the event on. Handed out in turn instead, four hosts would each count a part of what a user did.

The program in front can listen on one socket for each host, and speak [the protocol of a source](../reference/serve.md#the-protocol) on it. The source of each host is then only the line to that socket:

```sh
for k in 0 1 2 3; do
  cotl serve --state "state/$k" rules.cotl -- nc -U "run/$k.sock" &
done
```

What was one host is now several, and that shows in these places:

| Part | With several hosts |
|---|---|
| `--state` | Each host has a folder of its own. A second host with the same folder ends with status 2. |
| `on clock.tick`, `on clock.at` | The rule runs once in every host. Put such rules in a file of their own, for one host alone. |
| `mode queue 20`, `mode parallel 8` | The number is that of one host. Four hosts may have 32 runs going on. |
| Order | One host takes its events in the order in which they came. Between hosts there is no order. |
| `--record` | Each host writes a recording of its own, which plays by itself. What went on between two hosts is in neither. |
| The number of hosts | It decides which host has a key. With another number, keys go to hosts that do not have what was kept for them. Begin with more hosts than you need now: one that has nothing to do takes less than a megabyte of its own and no processor time. |

## In your own program

A Rust program that sets off rules with `cotl-rules` divides them in the same way: one `Rules` on each thread, each with its part of the events and its own state. The `Host`, which holds the place and the packs, is made once and cloned for each thread. A `Rules`, its runs and its values stay on the thread that made them. See [Embedding](../design/embedding.md).

## What stays on one core

Two things are not made faster by more cores: the steps of one run, but for the uses of a call with `parallel`, and all events that read and change the same kept value. That is what makes a rule simple to reason about, and what lets a recording play again exactly.

Where one value has to take more changes than one core can make, as a limit on all requests together or the order book of an exchange, do not keep it in a rule. Give it to a database, or to a program of your own behind a [pack](../reference/packs.md), and let the rules ask it with an action. The rules then say what is allowed and in which order things happen, and that program does the one thing that needs every core.
