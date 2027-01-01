//! An action that the host does at once ([`Facts::act`]): a run goes on as one that stops for
//! each use, and comes to the same.

use cotl_core::{
    Act, Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place,
    Record, Reply, UseError, Used, Value, load,
};

const DESK: &str = r#"{"pack": "desk", "version": 1,
  "actions": [
    {"name": "say", "main": "text", "params": {"type": "object", "additionalProperties": false,
      "properties": {"text": {"type": "string"}, "loud": {"type": "boolean", "default": true}},
      "required": ["text"]}},
    {"name": "echo", "main": "value", "params": {"type": "object", "properties": {"value": {}}}},
    {"name": "boom", "main": "code", "params": {"type": "object",
      "properties": {"code": {"type": "string"}, "left": {}}}}
  ]}"#;

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

fn loaded(source: &str, limits: &str) -> Loaded {
    let place =
        format!(r#"{{"place": "run", "level": 3, "packs": ["desk"], "parallel": 4{limits}}}"#);
    let packs = vec![Pack::from_json(DESK).expect("the pack")];
    let host = Host::new(Place::from_json(&place).expect("the place"), packs).expect("the host");
    load("at_once.cotl", source, &host, &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"))
}

/// A value as these tests write it.
fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) => format!("{:?}", text.as_str()),
        Value::Int(int) => int.to_string(),
        Value::List(list) => {
            let all: Vec<String> = list.iter().map(shown).collect();
            format!("[{}]", all.join(", "))
        }
        Value::Record(record) => fields(record),
        Value::Bytes(bytes) => format!("b{:?}", String::from_utf8_lossy(bytes.as_slice())),
        other => format!("{other:?}"),
    }
}

fn fields(record: &Record) -> String {
    let all = record
        .iter()
        .map(|(name, value)| format!("{}: {}", name.as_str(), shown(value)));
    format!("{{{}}}", all.collect::<Vec<_>>().join(", "))
}

/// Which uses the host does at once.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Now {
    None,
    Every,
    Second,
    Named(&'static str),
}

/// A host that writes down each use.
struct Desk {
    now: Now,
    /// Whether it holds what it was given to the end, or lets it go at once.
    holds: bool,
    asked: Vec<String>,
    /// Each use that it was asked to do at once, whether it did or not.
    offered: usize,
    /// How often an action was used that it did not do at once.
    stopped: usize,
    held: Vec<(Record, String)>,
}

impl Facts for Desk {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        panic!("no fact `{name}`")
    }

    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        self.offered += 1;
        let does = match self.now {
            Now::None => false,
            Now::Every => true,
            Now::Second => self.offered.is_multiple_of(2),
            Now::Named(name) => act.action() == name,
        };
        does.then(|| self.does(act.action(), &act.args(), act.at().line, act.is_deferred()))
    }
}

impl Desk {
    fn new(now: Now) -> Self {
        Self {
            now,
            holds: true,
            asked: Vec::new(),
            offered: 0,
            stopped: 0,
            held: Vec::new(),
        }
    }

    fn does(&mut self, action: &str, args: &Record, line: u32, deferred: bool) -> Fallible<Value> {
        let shown = fields(args);
        let put_off = if deferred { " put off" } else { "" };
        self.asked.push(format!("{line} {action}{put_off} {shown}"));
        if self.holds {
            self.held.push((args.clone(), shown));
        }
        match action {
            "say" => Ok(Value::None),
            // A list is made anew, so that nobody holds it but the run.
            "echo" => Ok(match args.get_str("value") {
                Some(Value::List(list)) => Value::list(list.iter().cloned().collect()),
                other => other.cloned().unwrap_or(Value::None),
            }),
            _ => {
                let Some(Value::Text(code)) = args.get_str("code") else {
                    panic!("{args:?}")
                };
                let left = args.get_str("left").cloned().unwrap_or(Value::None);
                let mut failure = Failure::new(FailureCode::named(code.as_str()), "boom");
                failure.result = left;
                Err(failure)
            }
        }
    }
}

/// What a run asked, how it ended, what it counted, and how often it stopped.
fn ran(loaded: &Loaded, now: Now, holds: bool) -> (Vec<String>, String, u64, u64, usize) {
    let mut desk = Desk::new(now);
    desk.holds = holds;
    let mut run = loaded.start("main", Record::default()).expect("`main`");
    let mut needs = run.go(None, &mut desk, &Ahead(0));
    let how = loop {
        let answer = match needs {
            Needs::Call {
                id,
                action,
                args,
                at,
                deferred,
                ..
            } => {
                desk.stopped += 1;
                match desk.does(&action, &args, at.line, deferred) {
                    Ok(value) => (id, Reply::Gave(value)),
                    Err(failure) => (id, Reply::Failed(failure)),
                }
            }
            Needs::Wait { id, .. } => (id, Reply::Go),
            Needs::Done(value) => break format!("done {}", shown(&value)),
            Needs::Failed(failure) => {
                let (code, line) = (failure.code.as_str(), failure.at.as_ref().map(|at| at.line));
                break format!(
                    "failed {code} {line:?} {}: {}",
                    failure.message,
                    shown(&failure.result)
                );
            }
            other => panic!("{other:?}"),
        };
        needs = run.go(Some(answer), &mut desk, &Ahead(0));
    };
    // What the host holds stays as it was given, whatever the file did with it afterwards.
    for (args, shown) in &desk.held {
        assert_eq!(&fields(args), shown);
    }
    assert!(desk.offered >= desk.asked.len());
    (desk.asked, how, run.units(), run.calls(), desk.stopped)
}

/// Runs a file with a host that does none, every one and some of its actions at once, and with
/// one that holds nothing of what it was given: each run comes to the same. Gives what came of
/// it.
#[track_caller]
fn same(source: &str, limits: &str) -> (Vec<String>, String, u64, u64) {
    let loaded = loaded(source, limits);
    let plain = ran(&loaded, Now::None, true);
    assert_eq!(plain.4, plain.0.len(), "a run stops for each use");
    for (now, holds) in [
        (Now::Every, true),
        (Now::Every, false),
        (Now::Second, true),
        (Now::Named("echo"), true),
    ] {
        let other = ran(&loaded, now, holds);
        let told = |ran: &(Vec<String>, String, u64, u64, usize)| {
            (ran.0.clone(), ran.1.clone(), ran.2, ran.3)
        };
        assert_eq!(
            told(&other),
            told(&plain),
            "{now:?} {holds} {limits}\n{source}"
        );
        if now == Now::Every {
            assert_eq!(
                other.4, 0,
                "a run of which each use is done at once never stops"
            );
        }
    }
    (plain.0, plain.1, plain.2, plain.3)
}

/// One of everything that a use may be.
const WHOLE: &str = r#"
action _own(x: int) {
  defer { say f"out {x}" }
  echo x * 2 as got
  if x == 3 { boom "odd" left=x }
  return got
}

action main() {
  defer { say "last" loud=false }
  let kept = [1, 2]
  echo kept as again
  set kept += [3]
  say f"{len(again)} of {len(kept)}"
  for x in range(4) {
    echo {n: x, all: kept} as got
    set kept += [got.n]
    if x == 2 { continue }
    say f"{x}" loud=x == 1
  }
  for x in [1, 2, 3] where x > 1 {
    boom "busy" left=x retry 2 else { say failed.code }
    boom "gone" left=x retry 1 wait 1s else { say text(failed.result) }
  }
  echo x + 1 each x in range(5) where x != 2 take 3 as all
  _own x each x in [1, 2, 3] as own else { say f"{failed.message} {failed.result}" }
  _own x each x in [1, 2] concurrent 2 as beside
  echo x each x in kept concurrent 3 as more
  say bad.word else { say failed.code }
  let of = utf8.encode("a long text whose parts are taken out of it, each by itself")
  for n in range(3) {
    echo slice(of, n, n + 9) as part
    echo {twice: [part, slice(of, n, n + 9)], once: slice(of, 2)} as parts
    say text(len(parts.once))
  }
  return {all: all, own: own, beside: beside, more: more, kept: kept}
}
"#;

#[test]
fn a_run_comes_to_the_same() {
    let source = WHOLE.replace("bad.word", "main_of({})");
    let source = format!("fn main_of(x) = x\n{source}");
    let (asked, how, units, calls) = same(&source, "");
    assert!(how.starts_with("done "), "{how}");
    assert_eq!(calls, asked.len() as u64);
    // The use whose argument does not fit never comes to the host, and no default is put in.
    assert!(
        asked.iter().any(|line| line.contains("bad_arguments")),
        "{asked:#?}"
    );
    assert!(asked.iter().any(|line| line.contains("put off")));
    // Wherever a limit of the place ends it, it ends there. The units begin anew after a wait.
    let mut ended = 0;
    for most in (1..=units).step_by(5) {
        let (_, how, ..) = same(&source, &format!(", \"units\": {most}"));
        ended += usize::from(how.starts_with("failed limit"));
    }
    assert!(ended > 30, "{ended}");
    for most in 0..=calls {
        let (_, how, ..) = same(&source, &format!(", \"calls\": {most}"));
        assert!(
            most == calls || how.starts_with("failed limit"),
            "{most} {how}"
        );
    }
}

/// A use in a loop, which the engine does without leaving it: what the host was given and gave
/// counts as held by it, a part of bytes is copied for it, and it is told where each use stands
/// and whether it is of a deferred step.
#[test]
fn a_use_in_a_loop_comes_to_the_same() {
    let source = r#"
action main() {
  let list = range(1000)
  let of = bytes.repeat(utf8.encode("0123456789"), 1000)
  defer {
    for x in range(3) {
      say f"{x}"
      echo x as y
      say f"{y}"
    }
  }
  let sum = 0
  echo list retry 1 as alone
  set alone += [3]
  set sum += len(alone)
  for x in range(20) {
    echo list as again
    set list += [x]
    echo [x] as got
    let mine = got
    set mine += [x]
    set sum += len(again) + len(mine)
    echo slice(of, x, 9_000) as part
    set sum += len(part)
    echo list as part
    set part += [3]
    set sum += len(part)
  }
  return [sum, len(list)]
}
"#;
    let source = source.replace(
        r#"bytes.repeat(utf8.encode("0123456789"), 1000)"#,
        r#"utf8.encode(join(["0123456789" for n in range(1000)], ""))"#,
    );
    let (asked, how, units, _) = same(&source, "");
    assert!(how.starts_with("done "), "{how}");
    let put_off: Vec<&str> = (asked.iter().map(String::as_str))
        .filter(|line| line.contains("put off"))
        .collect();
    assert_eq!(
        put_off[..3],
        [
            r#"7 say put off {text: "0"}"#,
            "8 echo put off {value: 0}",
            r#"9 say put off {text: "0"}"#
        ]
    );
    assert_eq!(put_off.len(), 9);
    for most in (1..=units).step_by(units as usize / 50) {
        same(&source, &format!(", \"units\": {most}"));
    }
}

/// However many uses follow one another, a use takes no room that the one before it has: as
/// steps behind one another, in a loop, for each element, and as tries of one use.
#[test]
fn many_uses_take_no_more_room_than_one() {
    let steps = "  echo 1\n".repeat(10_000);
    same(&format!("action main() {{\n{steps}}}\n"), "");
    let many = [
        "for x in range(10_000) { echo x }",
        "echo x each x in range(10_000)",
        "echo x each x in range(10_000) concurrent 2",
        "boom \"busy\" retry 10_000 else pass",
        "boom \"busy\" retry 10_000 each x in [1, 2] else pass",
        "boom \"busy\" retry 10_000 each x in [1, 2] concurrent 2 else pass",
        "for x in [1] { boom \"busy\" retry 10_000 else pass }",
    ];
    for step in many {
        let (_, how, _, calls) = same(&format!("action main() {{\n  {step}\n}}\n"), "");
        assert!(how.starts_with("done "), "{how}");
        assert!(calls >= 10_000, "{step}");
    }
}

/// What a host gives at once is held to the sizes of values, and so is what it fails with.
#[test]
fn what_is_given_is_held_to_the_sizes_of_values() {
    for step in [
        "echo of as got",
        "for x in [1] { echo of as got }",
        "echo of each x in [1, 2] concurrent 2 as got",
        "boom \"big\" left=of else pass",
        "for x in [1] { boom \"big\" left=of else pass }",
    ] {
        let source = format!(
            "action main() {{\n  let of = join([\"{}\" for n in range(9)], \"\")\n  {step}\n}}\n",
            "x".repeat(1_000)
        );
        let (_, how, units, _) = same(&source, "");
        assert!(how.starts_with("done "), "{step}: {how}");
        // Each 64 bytes of what was given count as one unit, and nearly nothing comes behind it.
        let most = units - 100;
        let (_, how, ..) = same(&source, &format!(", \"units\": {most}"));
        assert!(how.starts_with("failed limit"), "{step}: {how}");
    }
}

/// Of uses that go on beside one another, one whose action is done at once goes on before the
/// others begin.
#[test]
fn a_use_that_is_done_at_once_goes_on_first() {
    let source = r#"
action _two(x: int) {
  echo x
  say f"{x}"
}
action main() { _two x each x in [1, 2] concurrent 2 }
"#;
    let loaded = loaded(source, "");
    let order = |now: Now| {
        let mut desk = Desk::new(now);
        let mut run = loaded.start("main", Record::default()).expect("`main`");
        let mut needs = run.go(None, &mut desk, &Ahead(0));
        let mut open = Vec::new();
        loop {
            needs = match needs {
                Needs::Call {
                    id,
                    action,
                    args,
                    at,
                    ..
                } => {
                    let gave = desk.does(&action, &args, at.line, false).expect("it gives");
                    open.push((id, Reply::Gave(gave)));
                    run.go(None, &mut desk, &Ahead(0))
                }
                Needs::Answers => run.go(Some(open.remove(0)), &mut desk, &Ahead(0)),
                Needs::Done(_) => break desk.asked,
                other => panic!("{other:?}"),
            };
        }
    };
    let (echo, say) = (
        |x| format!("3 echo {{value: {x}}}"),
        |x| format!("4 say {{text: \"{x}\"}}"),
    );
    assert_eq!(order(Now::None), [echo(1), echo(2), say(1), say(2)]);
    assert_eq!(order(Now::Every), [echo(1), say(1), echo(2), say(2)]);
    assert_eq!(order(Now::Named("say")), [echo(1), echo(2), say(1), say(2)]);
    assert_eq!(
        order(Now::Named("echo")),
        [echo(1), say(1), echo(2), say(2)]
    );
}

/// A host that cannot let a run wait between two tries says so, and no try follows: the use has
/// failed with what the host says.
#[test]
fn a_wait_between_tries_that_the_host_refuses() {
    for (step, line) in [
        ("boom \"busy\" retry 3 wait 1s", 2),
        ("for x in [1] { boom \"busy\" retry 3 wait 1s }", 2),
        (
            "boom \"busy\" retry 3 wait 1s each x in [1, 2] concurrent 2",
            2,
        ),
    ] {
        for otherwise in ["", " else { return failed.message }"] {
            let source = match step.strip_suffix(" }") {
                Some(step) => format!("action main() {{\n  {step}{otherwise} }}\n}}\n"),
                None => format!("action main() {{\n  {step}{otherwise}\n}}\n"),
            };
            let loaded = loaded(&source, "");
            let mut desk = Desk::new(Now::Every);
            let mut run = loaded.start("main", Record::default()).expect("`main`");
            let Needs::Wait { id, .. } = run.go(None, &mut desk, &Ahead(0)) else {
                panic!("{source}")
            };
            // It is not final, so a try would follow it.
            let refused = Failure::new(FailureCode::named("no_room"), "no room to wait");
            let needs = run.go(Some((id, Reply::Failed(refused))), &mut desk, &Ahead(0));
            match needs {
                Needs::Failed(failure) if otherwise.is_empty() => {
                    assert_eq!(failure.message, "no room to wait");
                    assert_eq!(failure.code.as_str(), "no_room");
                    assert_eq!(failure.at.map(|at| at.line), Some(line), "{source}");
                }
                Needs::Done(value) => assert_eq!(shown(&value), r#""no room to wait""#),
                other => panic!("{other:?}\n{source}"),
            }
            assert_eq!(desk.asked.len(), 1, "{source}");
        }
    }
}
