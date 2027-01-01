//! The way from a command line to the arguments of a script (RFC 0018, "The command
//! line").
//!
//! The words after the file become the arguments of the entry by nine rules, which
//! the comments below name by their numbers. What does not fit the head is told in one
//! line, and the host prints the usage after it. Nothing here reads a file or starts
//! anything: the same words and the same head give the same outcome.

use cotl_core::tools::Work;
use cotl_core::{ActionHead, Ahead, HeadParam, Limits, ParamType, Record, UnfitHead, Value};
use std::fmt::Write as _;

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
    /// The elements of a parameter that takes several, and whether its option gave them.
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

/// The duration that a word is: a number with its unit and at most a `-` before it, and
/// nothing beside them, as white space or a comment of a file would be.
fn duration(word: &str) -> Option<Value> {
    let number = word.strip_prefix('-').unwrap_or(word);
    let is_plain = number.starts_with(|first: char| first.is_ascii_digit())
        && number
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.');
    is_plain.then(|| cotl_core::read_literal(word))?
}

/// Whether a parameter gets one element for each word: a `list` or a `[TYPE]`.
fn takes_several(kind: &ParamType) -> bool {
    matches!(kind, ParamType::List) || elements(kind).is_some()
}

/// The type of the elements of a `[TYPE]`, or of a list that a file declares.
fn elements(kind: &ParamType) -> Option<&ParamType> {
    match kind {
        ParamType::ListOf(of) => Some(of),
        ParamType::NamedList(_, of) => Some(of),
        _ => None,
    }
}

/// The value that a word is for a parameter of a type, or for one of its elements, or why it
/// is none (rule 6).
fn read(name: &str, kind: &ParamType, word: &str) -> Result<Value, String> {
    let by = |function: &str| {
        let function =
            cotl_core::tools::function_named(function).expect("a function of the language");
        let mut work = Work::new(None, Limits::default());
        function.call(&[Value::text(word)], None, &Ahead(0), &mut work)
    };
    let no = |what: &str| Err(format!("{} is no {what}, for `{name}`", shown(word)));
    match kind {
        // No action that a command line names has an `any`.
        ParamType::Any | ParamType::Text | ParamType::List | ParamType::Words => {
            Ok(Value::text(word))
        }
        // The function `int` cuts a number at its point, and a word is not cut unasked.
        ParamType::Int => match cotl_core::tools::whole_number(word) {
            Some(int) => Ok(Value::Int(int)),
            None => no("int"),
        },
        ParamType::Num => match by("num") {
            Ok(value @ Value::Num(_)) => Ok(value),
            _ => no("num"),
        },
        // As a file writes it, so with its unit: a number alone says none.
        ParamType::Duration => match duration(word) {
            Some(value @ Value::Duration(_)) => Ok(value),
            _ => no("duration, as `90s` or `1.5h`"),
        },
        ParamType::Time => match by("time.parse") {
            Ok(value @ Value::Time(_)) => Ok(value),
            _ => no("time of RFC 3339, as `2026-11-30T09:05:00Z`"),
        },
        ParamType::ListOf(of) => read(name, of, word),
        ParamType::NamedList(_, of) => read(name, of, word),
        // The record is held to its declaration once each argument has its words.
        ParamType::Record | ParamType::Named(_) => match by("json.parse") {
            Ok(value @ Value::Record(_)) => Ok(value),
            _ => no("record written as JSON"),
        },
        ParamType::OneOf(texts) if texts.iter().any(|text| text == word) => Ok(Value::text(word)),
        ParamType::OneOf(_) => Err(format!(
            "{} is none of {}, for `{name}`",
            shown(word),
            kind.written()
        )),
        // An option of a `bool` takes no value, and no word goes to one.
        ParamType::Bool => no("value that a bool takes"),
        kind => no(&format!(
            "value that a command line gives a {}",
            kind.written()
        )),
    }
}

/// Why no word can say what a type takes, with what to write in its place (rule 10).
fn unsayable(name: &str, kind: &ParamType) -> Option<(String, String)> {
    let several = "a word may be meant as digits, as base64 or as a path";
    let written = kind.written();
    let element = match elements(kind) {
        Some(of) => of,
        None if *kind == ParamType::Bytes => {
            return Some((
                format!("`{name}` is of type `bytes`, and {several}"),
                format!(
                    "`{name}: text` takes the path of a file, and `file.bytes({name})` its bytes; `hex.decode` and `base64.decode` read a text"
                ),
            ));
        }
        None => return None,
    };
    let why = match element {
        ParamType::Bytes => {
            return Some((
                format!("`{name}` is of type `{written}`, and {several}"),
                format!(
                    "`{name}: [text]` takes the paths of files, and `file.bytes` the bytes of each"
                ),
            ));
        }
        ParamType::Bool => "no word is a `bool`",
        ParamType::List | ParamType::Words => "no word is a list",
        of if elements(of).is_some() => "no word is a list",
        _ => return None,
    };
    Some((
        format!("`{name}` is of type `{written}`, and {why}"),
        "a declared record takes them in a field, as JSON in one word, and a file holds more"
            .to_owned(),
    ))
}

/// The parameter that keeps a command line from starting an action by its head, with
/// why and with what to write (rules 9 and 10). Of some types no word says a value. A parameter of type
/// `words` takes every word from the one at which the parameters before it have their
/// values. So nothing may stand behind it, and of those before it each takes one word and
/// needs it: of any other, nothing would say whether a word is still for it.
fn unfit(head: &ActionHead) -> Option<(usize, String, String)> {
    let params = &head.params;
    let mut all = params.iter().enumerate();
    let found = all.find_map(|(at, param)| Some((at, unsayable(&param.name, &param.kind)?)));
    if let Some((at, (why, hint))) = found {
        return Some((at, why, hint));
    }
    let of = params
        .iter()
        .position(|param| param.kind == ParamType::Words)?;
    let args = &params[of].name;
    if let Some(behind) = params.get(of + 1) {
        return Some((
            of + 1,
            format!(
                "`{args}` of type `words` takes every word that is left, and none comes to `{}`",
                behind.name
            ),
            "a parameter of type `words` is the last of the head".to_owned(),
        ));
    }
    let stands = params[..of].iter().position(|param| {
        param.default.is_some() || param.kind == ParamType::Bool || takes_several(&param.kind)
    })?;
    let param = &params[stands];
    let what = match &param.kind {
        ParamType::Bool => "is a `bool`".to_owned(),
        kind if takes_several(kind) => format!("is a `{}`", kind.written()),
        _ => "may be left out".to_owned(),
    };
    Some((
        stands,
        format!(
            "nothing says whether a word is for `{}`, which {what}, or for `{args}` of type `words`",
            param.name
        ),
        "a parameter before one of type `words` has no value after `=`, and is no `bool` and no `list`"
            .to_owned(),
    ))
}

/// The entries of a file that no command line could start (rules 9 and 10): of `main`
/// alone where the file has it, and else of each action whose name does not begin with `_`.
/// `main` with a parameter that no word can say is an error. Another action may be one that only files
/// that use this one call.
pub(crate) fn unfit_heads(heads: &[ActionHead]) -> Vec<UnfitHead> {
    let has_main = heads.iter().any(|head| head.name == "main");
    let is_entry = |head: &ActionHead| {
        if has_main {
            head.name == "main"
        } else {
            !head.name.starts_with('_')
        }
    };
    let entries = heads.iter().enumerate().filter(|(_, head)| is_entry(head));
    entries
        .filter_map(|(action, head)| {
            let (param, why, hint) = unfit(head)?;
            let message = format!("no command line can start `{}`: {why}", head.name);
            let unfit = UnfitHead::new(action, param, message, hint);
            let HeadParam { name, kind, .. } = &head.params[param];
            let is_error = has_main && unsayable(name, kind).is_some();
            Some(if is_error { unfit.as_error() } else { unfit })
        })
        .collect()
}

/// Gives a word that is no option to the first parameter that has no value yet, passing
/// over those of type `bool` (rule 5). `next` is the first that may have none.
fn placed(
    params: &[HeadParam],
    got: &mut [Got],
    next: &mut usize,
    word: &str,
) -> Result<(), String> {
    let free = |at: usize| match (&got[at], &params[at].kind) {
        (_, ParamType::Bool) => false,
        (Got::Nothing, _) => true,
        (Got::Several(_, by_option), _) => !by_option,
        (Got::One(_), _) => false,
    };
    while *next < params.len() && !free(*next) {
        *next += 1;
    }
    let Some(param) = params.get(*next) else {
        return Err(format!("no parameter is left for {}", shown(word)));
    };
    let value = read(&param.name, &param.kind, word)?;
    match (&mut got[*next], &param.kind) {
        (Got::Several(elements, _), _) => elements.push(value),
        (_, kind) if takes_several(kind) => got[*next] = Got::Several(vec![value], false),
        _ => got[*next] = Got::One(value),
    }
    Ok(())
}

/// The arguments that the words of a command line give an entry.
pub fn arguments(head: &ActionHead, words: &[String]) -> Words {
    let wrong = |why: String| Words::Wrong(why);
    if let Some((_, why, _)) = unfit(head) {
        return wrong(why);
    }
    // A parameter of type `words` is the last, and has no option (rule 9).
    let hands_on = head
        .params
        .last()
        .is_some_and(|param| param.kind == ParamType::Words);
    let params = &head.params[..head.params.len() - usize::from(hands_on)];
    let at = |name: &str| params.iter().position(|param| param.name == name);
    let mut got: Vec<Got> = params.iter().map(|_| Got::Nothing).collect();
    let mut plain: Vec<&str> = Vec::new();
    let mut next = 0;

    // Rules 1 to 4 and 7: the options, from left to right. What is read first decides.
    let mut words = words.iter().map(String::as_str);
    let mut options_ended = false;
    loop {
        // Rule 9: from here on each word is an element as it is.
        if hands_on && got.iter().all(|got| !matches!(got, Got::Nothing)) {
            break;
        }
        let Some(word) = words.next() else { break };
        if options_ended || !is_option(word) {
            if hands_on {
                if let Err(why) = placed(params, &mut got, &mut next, word) {
                    return wrong(why);
                }
            } else {
                plain.push(word);
            }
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
                let positive = name.strip_prefix("no_").and_then(at);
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
                // Most scripts that take such a word hand it on to a program.
                None => match params.last() {
                    Some(last) if takes_several(&last.kind) => format!(
                        ": a `{}` takes no word that begins with `-`, and `{}: words` in the head takes every word that is left",
                        last.kind.written(),
                        last.name
                    ),
                    _ => String::new(),
                },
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
        let value = match read(&param.name, &param.kind, value) {
            Ok(value) => value,
            Err(why) => return wrong(why),
        };
        // Rule 4: a list gets one element each time, and any other is given once.
        match (&mut got[found], &param.kind) {
            (Got::Nothing, kind) if takes_several(kind) => {
                got[found] = Got::Several(vec![value], true);
            }
            (Got::Several(elements, _), _) => elements.push(value),
            (Got::Nothing, _) => got[found] = Got::One(value),
            (Got::One(_), _) => return wrong(format!("`{}` is given twice", param.name)),
        }
    }

    // Rule 5: each word that is no option goes to the first parameter that has no value
    // yet, passing over those of type `bool`, and a list takes every word that is left.
    for word in plain {
        if let Err(why) = placed(params, &mut got, &mut next, word) {
            return wrong(why);
        }
    }
    if hands_on {
        let rest: Vec<Value> = words.map(Value::text).collect();
        got.push(if rest.is_empty() {
            Got::Nothing
        } else {
            Got::Several(rest, false)
        });
    }

    // Rule 8: a parameter without a value after `=` must have got one.
    let mut arguments = Record::default();
    for (param, got) in head.params.iter().zip(got) {
        let value = match got {
            Got::One(value) => value,
            Got::Several(elements, _) => Value::list(elements),
            Got::Nothing if param.default.is_some() => continue,
            Got::Nothing if param.kind == ParamType::Words => {
                return wrong(format!(
                    "`{0}` takes one word at the least: with `{0}: words = []` in the head it takes none as well",
                    param.name
                ));
            }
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
        (kind, _) if takes_several(kind) || *kind == ParamType::Words => {
            format!("{} …", param.name.to_uppercase())
        }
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
        let _ = write!(first, " {entry}");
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
            let _ = write!(line, ", {default} without it");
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
