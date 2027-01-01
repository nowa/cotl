Sets off rules of the language [cotl](https://cotl.dev) inside your own program: events, `held`, `every`, `wait`, `wait until`, `mode`, answers to events, and a state that outlasts a restart. `cotl serve` does the same for programs that speak a protocol; this crate is for a program that has the language built in with [`cotl-core`](https://crates.io/crates/cotl-core).

The crate reads no clock, opens no file, and starts no thread. Your program tells it what came, each time with the time, and then does what it says until it says nothing more:

```rust
use cotl_core::{
    Ahead, Duration, Facts, Failure, FailureCode, Fallible, Files, Host, Pack, Place, Record,
    Time, UseError, Used, Value,
};
use cotl_rules::{Now, Occurrence, Output, Rules, Setup, Source};

const PACK: &str = r#"{
  "pack": "door", "version": 0,
  "events": [{"name": "door.opened", "fields": {
    "type": "object", "properties": {"by": {"type": "string"}}}}],
  "actions": [{"name": "door.greet", "main": "who", "effect": ["writes"], "params": {
    "type": "object", "properties": {"who": {"type": "string"}}, "required": ["who"]}}]
}"#;
const PLACE: &str = r#"{"place": "house", "level": 2, "packs": ["door"], "units": 100000, "calls": 1000}"#;
const RULES: &str = r#"
on door.opened {
    wait 2s
    door.greet event.by
}
"#;

// The facts and the files of a host that has none.
struct Nothing;

impl Facts for Nothing {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(FailureCode::NotThere, format!("there is no fact `{name}`")))
    }
}

impl Files for Nothing {
    fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
        Err(UseError::new("this host has no other files"))
    }
}

// In a program: `CLOCK_BOOTTIME` on Linux, `mach_continuous_time` on macOS, and the time
// of the wall.
let now = |seconds: i64| Now {
    passed: Duration(seconds * Duration::SECOND),
    wall: Time::at(seconds * Duration::SECOND).expect("a moment"),
};

let place = Place::from_json(PLACE).expect("a place");
let pack = Pack::from_json(PACK).expect("a pack");
let mut rules = Rules::new(
    &[Source { name: "house.cotl", text: RULES }],
    Setup::new(
        Host::new(place, vec![pack]).expect("a host"),
        Ahead(0),
        &mut Nothing,
        &mut |_| Ok(None),
    ),
    now(0),
)
.expect("rules without an error");

let mut fields = Record::default();
fields.set("by".into(), Value::text("Ada"));
rules.event(Occurrence::new("door.opened", fields), now(10)).expect("an event of the place");

// The run waits, and says when it is to be told the time.
assert!(matches!(rules.next_output(&mut Nothing), Some(Output::Began { .. })));
assert!(rules.next_output(&mut Nothing).is_none());
assert_eq!(rules.wake_at(), Some(Duration(12 * Duration::SECOND)));
rules.time_passed(now(12));

let mut greeted = Vec::new();
while let Some(output) = rules.next_output(&mut Nothing) {
    if let Output::Call { number, action, args, .. } = output {
        let Some(Value::Text(who)) = args.get_str("who") else { continue };
        greeted.push(format!("{action} {}", who.as_str()));
        rules.call_ended(number, Ok(Value::None), now(12));
    }
}
assert_eq!(greeted, ["door.greet Ada"]);
```

- **State.** At a place that keeps, `Output::Keep` hands over what is to be kept for a file, before anything that builds on it. Put its bytes in the place of those you have, as a whole, and give them back through the `states` of `Setup::new` when the program starts again: the kept values are there, and the runs that waited go on. Where you have a state and cannot read it, give the reason: the rules do not start then, since they would begin with nothing. From version 0.1.0 on, each version reads the kept values that any version before it wrote.
- **The clock.** `clock.tick` and `clock.at` are set off here, at a place that mounts the pack `cotl_rules::clock()`. The one of [`cotl-std`](https://crates.io/crates/cotl-std) has the fact `clock.now` beside them, which your `Facts` has to give. `cotl_rules::CLOCK` is the pack as JSON, for a file beside your own packs that `cotl check --pack` reads. The zone that `Setup::new` takes says how far the clocks of a day are ahead of UTC: `Ahead(0)` in the example above is UTC itself.
- **Sleep.** Every wait goes by the time that has passed, and that counts the time that the machine slept. What was due several times meanwhile comes once. A wait that came back with a state ends by the time of the wall, so tell the time anew where the clock of the system may have been set: `cotl serve` does so at least once a minute.
- **Why nothing began.** With `Setup::says_why_not`, `Output::NotSetOff` says which rule an event did not set off, and why.
- **An action that you do at once.** `RuleFacts::act` is asked for each use of an action, with the rule and the run that make it. Where it gives a result, no `Output::Call` comes. A state that has changed by then is given to you first.
- **An action that you start.** `Rules::start` begins a run of an action that one of the files gives, and `Output::Ended` has what it gave. You give the run a name of your own, by which you know it again after a start of your program. `Rules::stop` ends one run, also that of a rule.
- **The end.** `Rules::end` ends the runs with their deferred steps, whose calls you still do, or lets those that are kept stand for the next start.
- **A call that outlasts your program,** as a question to a person that stands in a store of your own: say so with `RuleFacts::outlasts`. The run is kept where it waits for the answer, and the call has a ticket, by which you find it again. After a start, `Output::Awaits` says which calls are still waited for.
- **What you hold for a run,** as a program that you started for it: say so with `Rules::holds`, and the run is not kept while it waits. Nothing in its text could make that thing again.

[The language in your own program](https://cotl.dev/design/embedding/) describes the engine, the packs and the place.

The interface stays while versions begin with 0.2: [Compatibility](https://cotl.dev/releases/compatibility/) says what that covers.
