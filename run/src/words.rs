//! The way from a command line to the arguments of a script (RFC 0018, "The command
//! line").
//!
//! The words after the file become the arguments of the entry by eight rules, which
//! the comments below name by their numbers. What does not fit the head is told in one
//! line, and the host prints the usage after it. Nothing here reads a file or starts
//! anything: the same words and the same head give the same outcome.

use cotl_core::{ActionHead, Ahead, HeadParam, Limits, ParamType, Record, Value, Work};

/// What the words of a command line are for an entry.
#[derive(Debug)]
pub enum Words {
    /// The arguments of the entry, by the names of its parameters. A parameter that
    /// got none is not among them: the run gives it the value after its `=`.
    Arguments(Record),
    /// `--help` stood among the options: the usage is printed on the standard output,
    /// and nothing is done.
    Help,
    /// The words do not fit the head, and this says why in one line. The usage is
    /// printed after it on the standard error, and nothing is done.
    Wrong(String),
}

/// What a parameter has got so far.
#[derive(Debug)]
enum Got {
    Nothing,
    One(Value),
    /// The elements of a parameter of type `list`, and whether its option gave them.
    Several(Vec<Value>, bool),
}

/// Whether a word is an option where it stands before `--`: it begins with `-`, and is
/// neither `-` alone nor a number with a `-` before it. No name begins with a digit.
fn is_option(word: &str) -> bool {
    let mut bytes = word.bytes();
    bytes.next() == Some(b'-') && bytes.next().is_some_and(|second| !second.is_ascii_digit())
}

/// The option of a parameter, as a person writes it: `--name`, with `-` for each `_`,
/// and `-n` for a name of one letter.
fn option_of(name: &str) -> String {
    if name.chars().count() == 1 {
        format!("-{name}")
    } else {
        format!("--{}", name.replace('_', "-"))
    }
}

/// A word as a message shows it, in code ticks. A character that would end the line,
/// or that a terminal acts on, is written as its escape: what is told of a command
/// line stays one line, whatever the words hold.
fn shown(word: &str) -> String {
    let mut shown = String::from('`');
    for c in word.chars() {
        if c.is_control() {
            shown.extend(c.escape_default());
        } else {
            shown.push(c);
        }
    }
    shown.push('`');
    shown
}

/// The value that a word is for a parameter, or why it is none (rule 6).
fn read(param: &HeadParam, word: &str) -> Result<Value, String> {
    let by = |function: &str| {
        let function = cotl_core::function_named(function).expect("a function of the language");
        let mut work = Work::new(None, Limits::default());
        function.call(&[Value::text(word)], None, &Ahead(0), &mut work)
    };
    let no = |what: &str| {
        Err(format!(
            "{} is no {what}, for `{}`",
            shown(word),
            param.name
        ))
    };
    match &param.kind {
        ParamType::Text | ParamType::List => Ok(Value::text(word)),
        ParamType::Int => match by("int") {
            Ok(value @ Value::Int(_)) => Ok(value),
            _ => no("int"),
        },
        ParamType::Num => match by("num") {
            Ok(value @ Value::Num(_)) => Ok(value),
            _ => no("num"),
        },
        ParamType::Record => match by("json.parse") {
            Ok(value @ Value::Record(_)) => Ok(value),
            _ => no("record written as JSON"),
        },
        ParamType::OneOf(texts) if texts.iter().any(|text| text == word) => Ok(Value::text(word)),
        ParamType::OneOf(_) => Err(format!(
            "{} is none of {}, for `{}`",
            shown(word),
            param.kind.written(),
            param.name
        )),
        // An option of a `bool` takes no value, and no word goes to one.
        ParamType::Bool => no("value that a bool takes"),
    }
}

/// The arguments that the words of a command line give an entry.
pub fn arguments(head: &ActionHead, words: &[String]) -> Words {
    let params = &head.params;
    let at = |name: &str| params.iter().position(|param| param.name == name);
    let mut got: Vec<Got> = params.iter().map(|_| Got::Nothing).collect();
    let mut plain: Vec<&str> = Vec::new();
    let wrong = |why: String| Words::Wrong(why);

    // Rules 1 to 4 and 7: the options, from left to right. What is read first decides.
    let mut words = words.iter().map(String::as_str);
    let mut options_ended = false;
    while let Some(word) = words.next() {
        if options_ended || !is_option(word) {
            plain.push(word);
            continue;
        }
        if word == "--" {
            options_ended = true;
            continue;
        }
        let (written, joined) = match word.split_once('=') {
            Some((written, value)) => (written, Some(value)),
            None => (word, None),
        };
        // Rule 2: `--NAME` with `-` for `_`, and `-N` for a name of one letter. Letters
        // are not joined, and no value is joined to a letter.
        let name = match written.strip_prefix("--") {
            Some(long) if long.chars().count() > 1 => long.replace('-', "_"),
            Some(_) => String::new(),
            None if written.chars().count() == 2 => written[1..].to_owned(),
            None => String::new(),
        };
        // Rule 3: `--no-NAME` is false for a `bool`, unless a parameter has that name.
        let (found, truth) = match at(&name) {
            Some(found) => (Some(found), true),
            None => {
                let positive = name.strip_prefix("no_").and_then(&at);
                let is_bool = |found: &usize| params[*found].kind == ParamType::Bool;
                (positive.filter(is_bool), false)
            }
        };
        let Some(found) = found else {
            // Rule 7: `--help` is the usage, unless the entry has a parameter `help`.
            if written == "--help" && joined.is_none() {
                return Words::Help;
            }
            let hint = match at(&written.trim_start_matches('-').replace('-', "_")) {
                Some(meant) => format!(
                    ": the option of `{}` is {}",
                    params[meant].name,
                    option_of(&params[meant].name)
                ),
                None => String::new(),
            };
            return wrong(format!("{} names no parameter{hint}", shown(written)));
        };
        let param = &params[found];
        if param.kind == ParamType::Bool {
            if joined.is_some() {
                return wrong(format!("{} takes no value", shown(written)));
            }
            if !matches!(got[found], Got::Nothing) {
                return wrong(format!("`{}` is given twice", param.name));
            }
            got[found] = Got::One(Value::bool(truth));
            continue;
        }
        // Rule 3: the value is what follows `=`, or the next word whatever it begins
        // with. A word that was taken as a value is nothing else.
        let Some(value) = joined.or_else(|| words.next()) else {
            return wrong(format!("{} needs a value", shown(written)));
        };
        let value = match read(param, value) {
            Ok(value) => value,
            Err(why) => return wrong(why),
        };
        // Rule 4: a `list` gets one element each time, and any other is given once.
        match (&mut got[found], &param.kind) {
            (Got::Nothing, ParamType::List) => got[found] = Got::Several(vec![value], true),
            (Got::Several(elements, _), _) => elements.push(value),
            (Got::Nothing, _) => got[found] = Got::One(value),
            (Got::One(_), _) => return wrong(format!("`{}` is given twice", param.name)),
        }
    }

    // Rule 5: each word that is no option goes to the first parameter that has no value
    // yet, passing over those of type `bool`, and a `list` takes every word that is left.
    let mut next = 0;
    for word in plain {
        let free = |at: usize| match (&got[at], &params[at].kind) {
            (_, ParamType::Bool) => false,
            (Got::Nothing, _) => true,
            (Got::Several(_, by_option), _) => !by_option,
            (Got::One(_), _) => false,
        };
        while next < params.len() && !free(next) {
            next += 1;
        }
        let Some(param) = params.get(next) else {
            return wrong(format!("no parameter is left for {}", shown(word)));
        };
        let value = match read(param, word) {
            Ok(value) => value,
            Err(why) => return wrong(why),
        };
        match (&mut got[next], &param.kind) {
            (Got::Several(elements, _), _) => elements.push(value),
            (_, ParamType::List) => got[next] = Got::Several(vec![value], false),
            _ => got[next] = Got::One(value),
        }
    }

    // Rule 8: a parameter without a value after `=` must have got one.
    let mut arguments = Record::default();
    for (param, got) in params.iter().zip(got) {
        let value = match got {
            Got::One(value) => value,
            Got::Several(elements, _) => Value::list(elements),
            Got::Nothing if param.default.is_some() => continue,
            Got::Nothing => return wrong(format!("`{}` is not given", param.name)),
        };
        arguments.set(param.name.as_str().into(), value);
    }
    Words::Arguments(arguments)
}

/// A parameter as the command line takes it, without the brackets of one that may be
/// left out: `SERVER`, `--dry`, `TAG …`.
fn taken(param: &HeadParam) -> String {
    let option = option_of(&param.name);
    match (&param.kind, param.default.as_deref()) {
        (ParamType::Bool, Some("false")) => option,
        (ParamType::Bool, Some("true")) => format!("--no-{}", param.name.replace('_', "-")),
        (ParamType::Bool, _) => format!("{option}|--no-{}", param.name.replace('_', "-")),
        (ParamType::List, _) => format!("{} …", param.name.to_uppercase()),
        _ => param.name.to_uppercase(),
    }
}

/// The usage of an entry: one line with the name of the script and the parameters as
/// the command line takes them, then the comment lines above the action, then each
/// parameter with its type and the value that it has without a word. `entry` is the
/// word that names the action, where the script has no `main`.
pub fn usage(script: &str, entry: Option<&str>, head: &ActionHead) -> String {
    let mut first = format!("usage: {script}");
    if let Some(entry) = entry {
        first.push_str(&format!(" {entry}"));
    }
    let shown: Vec<String> = head.params.iter().map(taken).collect();
    for (param, shown) in head.params.iter().zip(&shown) {
        first.push_str(&if param.default.is_some() {
            format!(" [{shown}]")
        } else {
            format!(" {shown}")
        });
    }
    let mut lines = vec![first];
    lines.extend(head.description.iter().map(|line| format!("  {line}")));
    let width = shown
        .iter()
        .map(|shown| shown.chars().count())
        .max()
        .unwrap_or(0);
    for (param, shown) in head.params.iter().zip(&shown) {
        let pad = " ".repeat(width - shown.chars().count());
        let mut line = format!("  {shown}{pad}  {}", param.kind.written());
        if let Some(default) = &param.default {
            line.push_str(&format!(", {default} without it"));
        }
        lines.push(line);
    }
    lines.join("\n") + "\n"
}

/// The list of the actions of a script that has no `main`, each with the first line of
/// its comment.
pub fn listing<'a>(script: &str, heads: impl Iterator<Item = &'a ActionHead>) -> String {
    let heads: Vec<&ActionHead> = heads.collect();
    let width = heads
        .iter()
        .map(|head| head.name.chars().count())
        .max()
        .unwrap_or(0);
    let mut lines = vec![format!("usage: {script} ACTION [WORD …]")];
    for head in heads {
        let line = match head.description.first() {
            Some(first) => format!("  {:width$}  {first}", head.name),
            None => format!("  {}", head.name),
        };
        lines.push(line);
    }
    lines.join("\n") + "\n"
}
