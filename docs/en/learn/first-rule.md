---
title: "Your first rule"
linkTitle: "First rule"
weight: 20
description: "Write a rule that reacts to lines of another program, test it without that program, and leave it running."
---

A script runs once and ends. A rule stays: it names an event, and its steps run each time the event comes. This page writes one for a program that prints the temperature of machines.

## 1. Write the rule

Save this as `heat.cotl`:

```cotl
place serve lines temperature

# Says it once when a machine has been hot for five minutes.
on temperature held 5m when event.celsius > 80 {
  out.print f"{event.host} is at {event.celsius} degrees"
}
example {event: {host: "web-1", celsius: 84}} gives ["out.print"]
example {event: {host: "web-1", celsius: 61}} gives []
```

- `place serve lines temperature` says where the file runs: in `cotl serve`, where each line of another program is an event named `temperature`.
- `held 5m` waits until the condition has held for five minutes. No timer and no variable is written for it.
- The two `example` lines say what must happen for two events. They are checked each time the file is read.

## 2. Check it without the other program

```sh
cotl check heat.cotl
cotl try --event '{"host": "web-1", "celsius": 84}' heat.cotl:4
```

`cotl check` reads the file and checks both examples. `cotl try` works the rule out for one event and prints what it would do:

```text
on temperature: set off
when event.celsius > 80
heat.cotl:5: out.print "web-1 is at 84 degrees"
gives none
```

Nothing was printed for real, and no time was waited.

## 3. Run it

The program after `--` prints one JSON object on each line, for example `{"host": "web-1", "celsius": 84}`:

```sh
cotl serve heat.cotl -- ./temperatures
```

To keep the five minutes over a restart, give a folder for the state: `cotl serve --state ~/.local/state/heat heat.cotl -- ./temperatures`.

## Where to go from here

- [Write rules](../guide/rules.md): clocks, kept values, and sources that take answers.
- [Test and dry-run](../guide/testing.md): examples, `cotl try` and `cotl effects`.
- [Rules and events](../reference/rules.md): what each word of a rule does.
