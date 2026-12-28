---
title: "Rules and events"
weight: 70
description: "Rules with on: events, conditions, how time is kept, kept values and answers."
---

## Events

- **Events.** A rule names one or more events of its place. The object of the event is the record `event`. A name that is no event there is an error when the file is read, `no_event`. The name of the event that set the rule off is the text `event_name`, so a rule of several events can tell which one came: `if event_name == "door.open"`. It stands beside `event` and is no field of it, since what an event carries may have a field `name`.
- **A field that no event has.** Where each event of a rule names its fields in the pack and none of them names a field that the rule reads of `event`, that is a warning, `event_field`, with `nearest`. It is not one where a single event of the rule has the field, or takes any record: the rule may ask `event_name` first.
- **What an event is asked for.** Where the pack says so, a written value after the event's name says which of its kind is meant: `on clock.at "08:30"`. The host need not offer the others to the rule.

## How a rule is set off

- **Being set off.** When one of its events comes, the host works out the rule's `when`. If it holds, or if the rule has none, the rule is set off, and a run begins.
- **`=> VALUE`** stands in place of the steps. The run is then the computing of that value, and the value is the rule's answer. Such a rule, without a modifier, is of level 1.

## Answers

- **An answer.** An event takes an answer where its pack says so, with the names of the answers and their parameters. In a rule on that event each of them is a function that gives a record with the answer's name in its field `answer`: `deny("not on main")` is `{answer: "deny", text: "not on main"}`. A rule answers with `=>` or with `return`. `none`, and a run that ends without `return`, is no answer. An answer that the event does not take is an error when the file is read, where it is written, `bad_answer`, and a failure at use otherwise. At use, what the run gave is held to the answers that the events of the rule take, where the run ends, after its deferred steps. A record with a text in its field `answer` must name one of them, with fields that its parameters take, and is `bad_arguments` otherwise. Any other value but `none` is `wrong_kind` where the events take an answer, and goes to no one where they take none.
- **Several rules for one event** are each set off, in the order of the names of their files and of their lines. Where they answer, the host joins the answers as the event's pack says.

## Time and repeated runs

- **`held D`** needs a `when`. After the rule is set off, the host waits for that time before the steps, and works the `when` out again when a fact or a kept value that it reads changes. If it stops holding before the time is over, the run ends with nothing done. The same event coming again in that time does not begin the time anew.
- **A `held` that nothing can end.** The checker warns, `held_fixed`, of a rule with `held` whose `when` reads no fact and no kept value: the event stays what it was, so the condition holds to the end, and the rule only waits. The hint asks for what says how it is now, a fact or a kept value, or, where a delay is meant, for a `wait` at the head of the steps and no `held`. The functions and the `let`s that the `when` uses count with what they read, also those of a used file.
- **`every D`** needs a `when`. After the steps are done, the host waits for that time and, if the `when` still holds, does them again, and so on until it does not hold. All of it is one run, and each doing of the steps has the limits of a run anew.
- **`mode`** says what happens when the rule is set off while a run of it goes on or waits. `single`, the default: nothing. `restart`: that run is ended, as stopped, and a new one begins once its deferred steps are done. `queue N`: the new run waits its turn, and at most N wait, 10 without a number. `parallel N`: the new run begins beside the others, and at most N go on, 10 without a number. Past N, nothing.
- **Not too often.** A rule in the mode `single` whose last step is a `wait` is not set off again before that time has passed.

## Runs that wait

- **A run that waits,** in `held`, `every`, `wait` or `wait until`, is kept by the host where its place keeps: the rule, the place it has reached, the names and their values, and for a call that waits between two uses, how many it has left. All of it is in terms of the text, and nothing of it in terms of how the host runs a file. The place is the step at which the run waits, by its line and column, with the same for each use of an action of the file that the run is inside, and for each `for` that is open around it, what it goes through and how far it has come. The names are those of the text. With a run the host keeps the hash of its file, and a number for the form in which it wrote the run down. The deferred steps ahead of it follow from the place it has reached, so nothing more is kept for them. When the host starts again the run goes on from there. A run whose file is no longer the same by then, or whose form the host does not read, ends as stopped, and its deferred steps are not done. A time that passed while the host did not run counts as passed. Where the place does not keep, the run ends with the host. A host keeps a run only where the run waits for a time, or for the answer to a call that outlasts the host, and for nothing else, and where the host holds nothing for it that ends with the host, as a program that the run started does: any other run ends with its host.
- **A call that outlasts its host.** A step may wait long for its answer, as one that asks a person does. A host may say of a call, before it begins it, that the call outlasts it, where it can find out later, by a name that the call was given, whether the call was begun and how it ended. At a place that keeps, the run is then kept where it waits for the answer. With it are kept the name of the call, the action and its pack, the arguments, and the units that the run has counted since it last waited for a time, so that it reaches its limits where it would have reached them. When the host starts again, the run waits for that answer and does not ask for the call anew: only a `retry` in the text uses the action again.
  1. The host begins the call once what it keeps of the run is on the disk. Where that cannot be written, the call is not begun, and its step fails with `refused`.
  2. The host notes that it begins the call before it does so, or in one writing with what the call changes. It notes the answer before it hands it to the run.
  3. When it starts again, the host looks the call up by its name, and holds the action and the arguments to what it noted. A call that was not begun is begun, one that goes on is waited for, and an answer that came is handed over. Where the host cannot tell whether the call was done, the step fails with the code `lost`, and the failure is final: no `retry` does the call a second time, and an `else` may ask what became of it.
  4. The host keeps what it noted of a call until what it keeps of the file is on the disk without that call.
  5. One host at a time uses what is kept.

  What is kept is held to the packs as they are when the host starts again. A run whose call has arguments that its action does not take any more ends as one whose file has changed, and so does a run that waits between two uses of such a call. An answer that is not what the action gives by then, by the whole of its type, fails the step with `wrong_kind`, and that failure is final. No run is kept at a call that has `concurrent` or `parallel`, or at one inside it, at a call that a deferred step makes or that stands in a `for` over a stream, nor at any call while the event of its rule still waits for an answer. This does not make a call happen exactly once. The language asks for it once, and what a call did before the host was killed is known to the host and to what it called.
- **Events that came while the host did not run** are not made up for.
