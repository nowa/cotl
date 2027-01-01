---
title: "Your first rule"
linkTitle: "First rule"
weight: 20
description: "Write a rule that reacts to lines of another program, test it without that program, and leave it running."
---

A script runs once and ends. A rule stays: it names an event, and its steps run each time the event comes. This page writes one for a program that prints the temperature of a room.

## 1. Write the rule

Save this as `heat.cotl`:

```cotl
place serve lines temperature

# The newest temperature: it is still there when the event is over.
keep celsius = 0

on temperature { set celsius = event.celsius }

# Says it once when it has been hot for five minutes.
on temperature held 5m when celsius > 80 {
  out.print f"it is {celsius} degrees"
}
example {celsius: 84} gives [{"out.print": {text: "it is 84 degrees"}}]
example {celsius: 61} gives []
```

- `place serve lines temperature` says where the file runs: in `cotl serve`, where each line of another program is an event named `temperature`.
- `keep celsius = 0` is a value that lasts from one event to the next. The first rule sets it each time a temperature comes.
- `held 5m` waits until the condition has held for five minutes, and no timer is written for it. When a lower temperature comes in that time, the condition ends and nothing is printed.
- The condition reads the kept value, and not `event.celsius`. An event stays what it was, so a condition on the event alone could not end, and `cotl check` warns of one.
- The two `example` lines say what must happen for two temperatures. They are checked each time the file is read.

## 2. Check it without the other program

```sh
cotl check heat.cotl
cotl try --event '{"celsius": 84}' --assume celsius=84 heat.cotl:9
```

`cotl check` reads the file and checks both examples. `cotl try` works the rule on line 9 out for one event, with the value of `--assume` for `celsius`, and prints what it would do:

```text
on temperature: set off
when celsius > 80
read celsius = 84
used 4 of 10,000,000 units
heat.cotl:10: out.print "it is 84 degrees"
gives none
used 7 of 10,000,000 units, 1 of 10,000 calls
```

Nothing was printed for real, and no time was waited.

## 3. Run it

The program after `--` prints one JSON object on each line, for example `{"celsius": 84}`:

```sh
cotl serve --state ~/.local/state/heat heat.cotl -- ./temperatures
```

The folder after `--state` holds the kept value, and the five minutes as well: they go on after a restart.

## Where to go from here

- [Write rules](../guide/rules.md): clocks, kept values, and sources that take answers.
- [Test and dry-run](../guide/testing.md): examples, `cotl try` and `cotl effects`.
- [Rules and events](../reference/rules.md): what each word of a rule does.
