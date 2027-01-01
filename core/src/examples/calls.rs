//! What an example says of the calls of a run: the actions that are used, in order, and of
//! each the arguments that must be as written.

use super::{Call, written};
use crate::failure::{Failure, Fallible, Work};
use crate::finding::FailedWith;
use crate::host::{Host, Mounted, nearest_within};
use crate::ops;
use crate::pack::Action;
use crate::value::{List, Record, Text, Value};

/// What is wrong with an example, and what helps with it.
#[derive(Default)]
pub(super) struct Bad {
    pub(super) message: String,
    pub(super) hint: Option<String>,
    pub(super) nearest: Vec<String>,
    /// The failure with which what was tried ended, where the message tells of it.
    pub(super) failure: Option<Box<FailedWith>>,
}

impl Bad {
    /// The same, which tells of a failure.
    pub(super) fn of(mut self, failure: &Failure) -> Self {
        self.failure = Some(FailedWith::of(failure));
        self
    }

    /// The same with more behind it.
    pub(super) fn and(&self, between: &str, more: &str) -> Self {
        Self {
            message: format!("{}{between}{more}", self.message),
            failure: self.failure.clone(),
            ..Self::default()
        }
    }
}

impl From<String> for Bad {
    fn from(message: String) -> Self {
        Self {
            message,
            ..Self::default()
        }
    }
}

/// A call as an example names it.
pub(super) struct Wanted {
    action: Text,
    /// The arguments that must be as written: none of them where the name stands alone.
    args: Option<Record>,
}

/// The calls that a list names, each held to what the place has. `of_file` says whether a
/// name is that of an action of the file, and `near` is the work that is left for finding
/// the nearest names.
pub(super) fn wanted(
    list: &List,
    host: &Host,
    of_file: impl Fn(&str) -> bool,
    near: &mut u64,
) -> Result<Vec<Wanted>, Bad> {
    let mut calls = Vec::with_capacity(list.len());
    for element in list.iter() {
        let (name, args) = match element {
            Value::Text(name) => (name.clone(), None),
            Value::Record(fields) => match fields.iter().next() {
                Some((name, args)) if fields.len() == 1 => (name.clone(), Some(args)),
                _ => return Err(no_call(element)),
            },
            other => return Err(no_call(other)),
        };
        let action = match host.action(name.as_str()) {
            Mounted::Here(action) => action,
            _ => {
                return Err(no_action(
                    name.as_str(),
                    args,
                    host,
                    of_file(name.as_str()),
                    near,
                ));
            }
        };
        let args = match args {
            None => None,
            Some(Value::Record(args)) => {
                if action.params.is_closed()
                    && let Some((param, _)) = args
                        .iter()
                        .find(|(param, _)| action.params.property(param.as_str()).is_none())
                {
                    let known = action.params.properties.iter();
                    return Err(Bad {
                        message: format!("`{name}` has no parameter `{param}`"),
                        nearest: nearest_within(
                            param.as_str(),
                            known.map(|(name, _)| &**name),
                            near,
                        ),
                        ..Bad::default()
                    });
                }
                Some(args.clone())
            }
            Some(other) => return Err(no_arguments(action, other)),
        };
        calls.push(Wanted { action: name, args });
    }
    Ok(calls)
}

/// An element that names no call.
fn no_call(element: &Value) -> Bad {
    let hint = match element {
        Value::Record(fields) if fields.len() > 1 => "each call is an element of its own",
        _ => {
            "`\"ACTION\"` names a call, and `{\"ACTION\": {NAME: VALUE}}` also what it must be given"
        }
    };
    Bad {
        message: format!(
            "a list says which actions are used, each by its name or by a record with the name as its one field, and this element is {}",
            written(element)
        ),
        hint: Some(hint.to_owned()),
        nearest: Vec::new(),
        failure: None,
    }
}

/// An element whose name is that of no action of the place.
fn no_action(name: &str, args: Option<&Value>, host: &Host, of_file: bool, near: &mut u64) -> Bad {
    // The name of an action goes over records in what an example is given, as in
    // `proc: {read: ""}`, and here it stands whole.
    let whole = args.and_then(|args| match args {
        Value::Record(args) if args.len() == 1 => {
            let (last, args) = args.iter().next()?;
            let whole = format!("{name}.{last}");
            matches!(host.action(&whole), Mounted::Here(_))
                .then(|| format!("`{}`", element(&whole, args)))
        }
        _ => None,
    });
    let hint = match whole {
        Some(whole) => Some(format!("the name of an action stands whole: {whole}")),
        None if of_file => {
            Some("an action of the file is not in the list, and what it uses is".to_owned())
        }
        None => None,
    };
    let nearest = if hint.is_some() {
        Vec::new()
    } else {
        let known = host.actions().map(|action| action.name.as_str());
        nearest_within(name, known, near)
    };
    Bad {
        message: format!("no action of this place is named `{name}`"),
        hint,
        nearest,
        failure: None,
    }
}

/// What stands for the arguments of an action and is no record.
fn no_arguments(action: &Action, given: &Value) -> Bad {
    let name = &action.name;
    let hint = action.main.as_deref().map(|main| {
        let mut args = Record::default();
        args.set(main.into(), given.clone());
        format!("`{}`", element(name, &Value::Record(args)))
    });
    Bad {
        message: format!(
            "what `{name}` is given is a record of its arguments, and this is {}",
            written(given)
        ),
        hint,
        nearest: Vec::new(),
        failure: None,
    }
}

/// An element of the list as a file writes it.
fn element(name: &str, args: &Value) -> String {
    let mut element = Record::default();
    element.set(name.into(), args.clone());
    written(&Value::Record(element))
}

/// Holds the calls of a run to those that an example names, and gives what is otherwise.
pub(super) fn held(
    used: &[Call],
    wanted: &[Wanted],
    list: &Value,
    work: &mut Work,
) -> Fallible<Option<String>> {
    work.count(used.len().min(wanted.len()) as u64)?;
    let same = |(call, wanted): (&Call, &Wanted)| *call.action == *wanted.action.as_str();
    if used.len() != wanted.len() || !used.iter().zip(wanted).all(same) {
        let names = used.iter().map(|call| Value::text(&*call.action));
        return Ok(Some(format!(
            "the example uses {}, and not {}",
            written(&Value::list(names.collect())),
            written(list)
        )));
    }
    for (at, (call, wanted)) in used.iter().zip(wanted).enumerate() {
        for (name, wanted) in wanted.args.iter().flat_map(Record::iter) {
            let gave = call.args.get(name);
            if as_written(gave.unwrap_or(&Value::None), wanted, true, work)? {
                continue;
            }
            // An argument that is `none` says nothing else than one that is left out.
            let gave = gave.filter(|gave| !matches!(gave, Value::None));
            let is = match gave {
                None => "is not given".to_owned(),
                Some(gave) => format!("is {}", written(gave)),
            };
            let was = match wanted {
                Value::None => "and was not to be given".to_owned(),
                wanted if gave.is_none() => format!("and was to be {}", written(wanted)),
                wanted => format!("and not {}", written(wanted)),
            };
            return Ok(Some(format!(
                "`{name}` of `{}`, call {} of the example, {is}, {was}",
                call.action,
                at + 1
            )));
        }
    }
    Ok(None)
}

/// Whether a value is what an example says of it: a record need hold only the fields that
/// are written, each as written, also inside the elements of a list, and any other value
/// is equal to it. With `or_none`, a field that is not there is one that is `none`. Each
/// field and each element that is looked at counts a unit, as one that is compared does.
pub(super) fn as_written(
    gave: &Value,
    wanted: &Value,
    or_none: bool,
    work: &mut Work,
) -> Fallible<bool> {
    /// What is still to compare.
    enum Open<'v> {
        Pair(&'v Value, &'v Value),
        /// The rest of two lists, which are of one length.
        Lists(&'v [Value], &'v [Value]),
    }
    // It is kept here, and not in calls inside one another, so that a value may be as
    // deep as a file can make it.
    let mut open = vec![Open::Pair(gave, wanted)];
    while let Some(next) = open.pop() {
        let (gave, wanted) = match next {
            Open::Pair(gave, wanted) => (gave, wanted),
            Open::Lists([gave, more @ ..], [wanted, others @ ..]) => {
                work.count(1)?;
                open.push(Open::Lists(more, others));
                (gave, wanted)
            }
            Open::Lists(..) => continue,
        };
        match (gave, wanted) {
            (Value::Record(gave), Value::Record(wanted)) => {
                for (name, wanted) in wanted.iter() {
                    work.count(1)?;
                    match gave.get(name) {
                        Some(gave) => open.push(Open::Pair(gave, wanted)),
                        None if or_none && matches!(wanted, Value::None) => {}
                        None => return Ok(false),
                    }
                }
            }
            (Value::List(gave), Value::List(wanted)) => {
                if gave.len() != wanted.len() {
                    return Ok(false);
                }
                open.push(Open::Lists(gave.as_slice(), wanted.as_slice()));
            }
            _ => {
                if !ops::equal(gave, wanted, work)? {
                    return Ok(false);
                }
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use crate::{Files, Finding, Host, Pack, Place, UseError, Used, check_file};

    struct NoFiles;

    impl Files for NoFiles {
        fn used(&mut self, _: &str, _: &str) -> Result<Used, UseError> {
            Err("no file is there".into())
        }
    }

    const PACK: &str = r#"{"pack": "p", "facts": [], "events": [], "actions": [
      {"name": "say", "main": "text", "effect": [], "params": {"type": "object",
        "properties": {"text": {"type": "string"}, "loud": {"type": "boolean", "default": false},
          "with": {"type": "object"}, "to": {"type": "array"}}, "required": ["text"]}},
      {"name": "light.set", "effect": [], "params": {"type": "object",
        "properties": {"on": {"type": "boolean"}, "secs": {"type": ["number", "null"]}}}},
      {"name": "any.thing", "effect": [], "params": {"type": "object", "additionalProperties": true}}
    ]}"#;

    /// What is found in a file with these steps and what one example says of them.
    fn findings(steps: &str, gives: &str) -> Vec<Finding> {
        let place = r#"{"place": "p", "level": 3, "packs": ["p"], "units": 20000}"#;
        let host = Host::new(
            Place::from_json(place).unwrap(),
            vec![Pack::from_json(PACK).unwrap()],
        )
        .unwrap();
        let source = format!(
            "action go() {{\n{steps}\n}}\nexample {{}} gives {gives}\naction _own() {{ stop }}\n"
        );
        check_file("a.cotl", &source, &host, &mut NoFiles)
    }

    fn found(steps: &str, gives: &str) -> Vec<String> {
        findings(steps, gives)
            .into_iter()
            .map(|finding| {
                assert_eq!(finding.code.as_str(), "bad_example", "{finding:?}");
                let mut said = finding.message;
                for more in finding.hint.into_iter().chain(finding.nearest) {
                    said.push_str(" | ");
                    said.push_str(&more);
                }
                said
            })
            .collect()
    }

    const STEPS: &str = "say \"hi\" with={a: 1, b: {c: 2, d: 3}} to=[{x: 1, y: 2}, 3]\nlight.set on=true secs=none\nsay \"bye\"";

    #[test]
    fn a_call_is_held_to_the_arguments_that_are_written_and_to_no_other() {
        for gives in [
            r#"["say", "light.set", "say"]"#,
            r#"[{say: {text: "hi"}}, {"light.set": {on: true}}, "say"]"#,
            // Nothing is held where nothing is written, and none of the order of the names.
            r#"[{say: {}}, {"light.set": {}}, {say: {}}]"#,
            r#"[{say: {with: {b: {c: 2}}, text: "hi"}}, "light.set", "say"]"#,
            // At every depth, also inside the elements of a list.
            r#"[{say: {to: [{y: 2}, 3]}}, "light.set", "say"]"#,
            // What the call did not give, and what it gave as `none`.
            r#"[{say: {loud: none, with: {z: none}}}, {"light.set": {secs: none}}, {say: {to: none}}]"#,
            // The list is a value, and may be worked out.
            r#"[{"say": {text: t}} for t in ["hi"]] + ["light.set", "say"]"#,
        ] {
            assert_eq!(found(STEPS, gives), Vec::<String>::new(), "{gives}");
        }
    }

    #[test]
    fn a_call_that_was_given_something_else_is_told_with_its_argument() {
        for (gives, says) in [
            (
                r#"[{say: {text: "ho"}}, "light.set", "say"]"#,
                r#"`text` of `say`, call 1 of the example of `go`, is "hi", and not "ho""#,
            ),
            (
                r#"["say", {"light.set": {on: false}}, "say"]"#,
                "`on` of `light.set`, call 2 of the example of `go`, is true, and not false",
            ),
            (
                r#"["say", "light.set", {say: {loud: true}}]"#,
                "`loud` of `say`, call 3 of the example of `go`, is not given, and was to be true",
            ),
            // The default of a pack is put in by its host, and the call did not give it.
            (
                r#"["say", "light.set", {say: {loud: false}}]"#,
                "`loud` of `say`, call 3 of the example of `go`, is not given, and was to be false",
            ),
            (
                r#"["say", {"light.set": {on: none}}, "say"]"#,
                "`on` of `light.set`, call 2 of the example of `go`, is true, and was not to be given",
            ),
            (
                r#"["say", {"light.set": {secs: 5}}, "say"]"#,
                "`secs` of `light.set`, call 2 of the example of `go`, is not given, and was to be 5",
            ),
            (
                r#"[{say: {to: [{y: 2}]}}, "light.set", "say"]"#,
                "`to` of `say`, call 1 of the example of `go`, is [{x: 1, y: 2}, 3], and not [{y: 2}]",
            ),
            (
                r#"[{say: {with: {b: {c: 9}}}}, "light.set", "say"]"#,
                "`with` of `say`, call 1 of the example of `go`, is {a: 1, b: {c: 2, d: 3}}, and not {b: {c: 9}}",
            ),
            // Which actions are used comes first.
            (
                r#"[{say: {text: "ho"}}, "say"]"#,
                r#"the example of `go` uses ["say", "light.set", "say"], and not [{say: {text: "ho"}}, "say"]"#,
            ),
        ] {
            assert_eq!(found(STEPS, gives), [says], "{gives}");
        }
    }

    #[test]
    fn an_element_that_names_no_call_is_told_with_the_way_to_write_it() {
        let no_call = |shown: &str, hint: &str| {
            format!(
                "a list says which actions are used, each by its name or by a record with the name as its one field, and this element is {shown} | {hint}"
            )
        };
        let forms = "`\"ACTION\"` names a call, and `{\"ACTION\": {NAME: VALUE}}` also what it must be given";
        for (gives, says) in [
            ("[1]", no_call("1", forms)),
            ("[{}]", no_call("{}", forms)),
            ("[none]", no_call("none", forms)),
            (
                "[{say: {}, \"light.set\": {}}]",
                no_call(
                    "{say: {}, \"light.set\": {}}",
                    "each call is an element of its own",
                ),
            ),
            (
                "[{say: \"hi\"}]",
                "what `say` is given is a record of its arguments, and this is \"hi\" | `{say: {text: \"hi\"}}`".to_owned(),
            ),
            (
                "[{\"light.set\": true}]",
                "what `light.set` is given is a record of its arguments, and this is true".to_owned(),
            ),
            (
                "[\"light.sett\"]",
                "no action of this place is named `light.sett` | light.set".to_owned(),
            ),
            (
                "[{light: {set: {on: true}}}]",
                "no action of this place is named `light` | the name of an action stands whole: `{\"light.set\": {on: true}}`".to_owned(),
            ),
            (
                "[\"_own\"]",
                "no action of this place is named `_own` | an action of the file is not in the list, and what it uses is".to_owned(),
            ),
            (
                "[{\"light.set\": {onn: true}}]",
                "`light.set` has no parameter `onn` | on".to_owned(),
            ),
        ] {
            assert_eq!(found("say \"hi\"", gives), [says], "{gives}");
        }
        // One that takes any argument is held to what is written of them.
        assert_eq!(
            found("any.thing a=1", "[{\"any.thing\": {a: 1, b: none}}]"),
            Vec::<String>::new()
        );
        assert_eq!(
            found("any.thing a=1", "[{\"any.thing\": {b: 1}}]"),
            ["`b` of `any.thing`, call 1 of the example of `go`, is not given, and was to be 1"]
        );
    }

    #[test]
    fn arguments_that_hold_more_than_can_be_gone_through_are_not_compared() {
        // Each list holds the one before it twice, and the two sides share nothing.
        let deep = |of: &str| {
            let mut value = of.to_owned();
            for _ in 0..16 {
                value = format!("(let x = {value}\n[x, x])");
            }
            value
        };
        let steps = format!("let t = {}\nsay \"hi\" to=t", deep("[1]"));
        let bad = found(&steps, &format!("[{{say: {{to: {}}}}}]", deep("[1]")));
        assert_eq!(bad.len(), 1);
        assert!(
            bad[0].starts_with(
                "what the example of `go` gives is not compared with what it was to give: `limit`"
            ),
            "{bad:?}"
        );
    }
}
