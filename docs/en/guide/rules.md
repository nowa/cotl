---
title: "Write rules"
linkTitle: "Write rules"
weight: 30
description: "Run Level 2 structurally terminating rules over clock timers, line-emitting commands, or bidirectional JSON-lines sources with persisted state."
---

`cotl serve FILE … [-- PROGRAM …]` runs as a long-lived Level 2 rule daemon. Every rule run terminates by form and within `10,000,000` units and `10,000` calls, and an unhandled failure in one run never terminates the daemon or sibling runs.

## 1. Plain line sources (`place serve lines NAME`)

Any program that prints lines—such as `journalctl -f -o json` or `inotifywait -m`—is an event source out of the box. JSON object lines become `event` fields directly; plain text lines become `{line: TEXT}`:

```cotl
place serve lines journal

# Shows desktop alerts for priority 0..3 journal entries (up to 20 queued).
on journal mode queue 20 when event.PRIORITY in ["0", "1", "2", "3"] {
  proc.run ["notify-send", "--", event.SYSLOG_IDENTIFIER ?? "journal", event.MESSAGE]
}

# Logs an hourly heartbeat.
on clock.tick 1h {
  out.print f"{clock.now}: watching the journal"
}
```

```sh
cotl check journal.cotl
cotl serve --state ~/.local/state/journal journal.cotl -- journalctl -f -o json
```

## 2. Clock triggers, file changes and persisted state (`--state FOLDER`)

- `on clock.tick 5m`: fires every `5m` starting one interval after launch.
- `on clock.at "08:30"`: fires daily at `08:30` in the system time zone.
- `on file.changed "src/**/*.rs"`: fires when files that fit the pattern are made, written, renamed or removed. `event.paths` lists them, and one save is one event. It needs no program after `--`: see [Files that change](../reference/serve.md#files-that-change).
- With `--state FOLDER`, `keep NAME = VALUE` variables and runs suspended at `wait`, `wait until`, `held`, or `every` are persisted atomically to disk and resumed on restart.

```cotl
place serve lines build

keep failures = 0

on build mode restart {
  proc.run ["make", "site"] within=5m else {
    set failures += 1
    if failures >= 3 { proc.run ["notify-send", f"the build failed {failures} times"] }
    fail failed
  }
  set failures = 0
}
example {event: {branch: "main"}, failures: 2} gives ["proc.run"] keeps {failures: 0}
```

## 3. Custom bidirectional sources (`--pack FILE`)

Requests of HTTP have a source already: see [Serve HTTP](http.md). To connect `cotl` to a message queue or to your own application, declare a JSON pack and speak a 6-message JSON-lines protocol over stdin/stdout:

```json
{
  "pack": "hooks",
  "version": 1,
  "actions": [
    {"name": "http.send", "description": "Streams a status line.",
     "main": "text", "effect": ["sends"],
     "params": {"type": "object", "properties": {"text": {"type": "string"}}, "required": ["text"]}}
  ],
  "events": [
    {"name": "http.get", "description": "HTTP GET request.", "asked_for": {"type": "string"},
     "fields": {"type": "object"}, "within": 10,
     "answers": [{"name": "respond", "main": "status",
                  "params": {"type": "object", "properties": {"status": {"type": "integer"}, "text": {"type": "string"}}, "required": ["status"]}}],
     "combine": "first"}
  ]
}
```

Wire protocol between your source binary and `cotl serve`:

```text
source -> {"kind": "hello", "protocol": 0, "pack": "hooks", "version": 1}
host   -> {"kind": "watches", "watches": [{"watch": 1, "name": "http.get", "asked": "/health"}]}
source -> {"kind": "event", "event": 7, "name": "http.get", "watches": [1], "fields": {"path": "/health"}}
host   -> {"kind": "answer", "event": 7, "answer": "respond", "with": {"status": 200, "text": "ok"}}
```

## 4. Trying rules before they run

`cotl try FILE:LINE --event JSON` says whether an event sets off the rule on that line, and what the rule would do. `cotl try --events EVENTS FILE` plays a row of events by their times and needs no source and no waiting: see [Rules and time](testing.md#rules-and-time).

## 5. Several requests at once, and several cores

A rule that waits and answers needs a `mode`, and a service whose rules fill one core is split into several hosts. [Concurrency and several cores](concurrency.md) has both, with what to look out for.
