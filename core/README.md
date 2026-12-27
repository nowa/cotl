# cotl-core

[cotl](https://cotl.dev) is a language for scripts, rules and plugins whose text shows what a program may do before it runs. This crate is the language for a program that embeds it, its **host**: it reads a file, checks it, lists each use of an action with where its arguments come from, and runs the file step by step.

It has no dependencies and no `unsafe`, and it does nothing on its own. A file can use only what its host declares, and each action of a run is handed to the host, which does it and gives back the result.

```rust
use cotl_core::{Ahead, Facts, Fallible, Files, Host, Needs, Pack, Place, Record, Reply};
use cotl_core::{UseError, Used, Value, load};

/// A host without other files and without facts.
struct Desk;

impl Files for Desk {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("there is no file `{path}`").into())
    }
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        unreachable!("the pack declares no fact, and `{name}` was asked for")
    }
}

// What a file may use, and at which level of the language it is read.
let pack = Pack::from_json(r#"{
  "pack": "desk", "version": 1,
  "actions": [{"name": "desk.open", "main": "app", "effect": ["starts"],
    "params": {"type": "object", "properties": {"app": {"type": "string"}}, "required": ["app"]}}]
}"#).unwrap();
let place = r#"{"place": "plugin", "level": 2, "packs": ["desk"], "units": 100000, "calls": 100}"#;
let host = Host::new(Place::from_json(place).unwrap(), vec![pack]).unwrap();

let text = "action main(app: text) {\n  desk.open app\n  desk.open \"mail\"\n}\n";
let loaded = load("morning.cotl", text, &host, &mut Desk).unwrap();

// What it may do, before it runs.
let uses = loaded.effects(&host).unwrap();
let uses: Vec<String> = uses.iter().map(|of| host.use_of(of)).collect();
assert_eq!(uses, ["desk.open …", "desk.open \"mail\""]);

// The run asks for each action, and the host answers.
let mut arguments = Record::default();
arguments.set("app".into(), Value::text("calendar"));
let mut run = loaded.start("main", arguments).unwrap();
let mut opened = Vec::new();
let mut needs = run.go(None, &mut Desk, &Ahead(0));
while let Needs::Call { id, action, args, .. } = needs {
    assert_eq!(action, "desk.open");
    let Some(Value::Text(app)) = args.get_str("app") else { unreachable!() };
    opened.push(app.as_str().to_owned());
    needs = run.go(Some((id, Reply::Gave(Value::None))), &mut Desk, &Ahead(0));
}
assert!(matches!(needs, Needs::Done(_)));
assert_eq!(opened, ["calendar", "mail"]);
```

- [Embed cotl in your program](https://cotl.dev/design/embedding/)
- [Pack and place format](https://cotl.dev/reference/packs/)
- [The language](https://cotl.dev/reference/)

From version 0.1.0 on, the interface stays while versions begin with 0.1, apart from the module `tools`: [Compatibility](https://cotl.dev/releases/compatibility/) says what that covers. Until then it may change with each version, so ask for one exactly: `cotl-core = "=0.1.0-alpha.53"`.
