//! The functions of command lines: `shell.words`, `shell.calls`, `shell.seen`,
//! `shell.flag`, `shell.option` and `shell.options`.
//!
//! A command line is read as a shell of POSIX reads it, and nothing is run. Two of the
//! functions read the same pieces in two ways. `shell.calls` is strict: it gives a list
//! only where every word of the text is the word that a program would get, so a rule
//! that lets something through knows all of what it lets through. `shell.seen` is
//! loose: it gives every call that it can find, inside brackets, quotes and the
//! arguments of programs that run a command, so a rule that refuses finds what is
//! written however the text is built.

use super::given::{Given, push};
use crate::failure::{FailureCode, Fallible, Work};
use crate::time::Zone;
use crate::value::{List, Record, Text, Value};

/// A word of a command line.
#[derive(Debug, Default)]
struct Word {
    /// What a program would get: the word with its quotes and backslashes read.
    text: String,
    /// Where it stands in the text, in bytes.
    from: usize,
    to: usize,
    /// Whether the shell computes it: it holds `$`, a backtick, a star or another mark
    /// that the shell reads, outside quotes that keep it.
    computed: bool,
    /// The texts inside it that the shell would run: `$(…)` and what stands between
    /// backticks.
    run: Vec<(usize, usize)>,
}

/// What joins two calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Join {
    /// `&&`, `||` and `|`: a call stands on each side.
    Both,
    /// `;`: a call need not follow.
    End,
    /// The end of a line: a call need not follow, and after `&&`, `||` or `|` the call
    /// goes on in the next line.
    Line,
}

#[derive(Debug)]
enum Piece {
    Word(Word),
    /// `&&`, `||`, `|`, `;` and the end of a line.
    Join(Join),
    /// A mark that ends a call and that plain calls do not have: `&`, `|&`, `;;`,
    /// round brackets, and curly brackets that stand alone.
    Break,
    /// `>`, `<` and their kin. The word after it is where it leads, and no argument.
    Redirect,
    /// `#` and the rest of its line.
    Comment,
}

/// Where the backtick closes that stands at `at`, or the end of the text.
fn backtick(bytes: &[u8], at: usize) -> usize {
    let mut end = at + 1;
    while end < bytes.len() && bytes[end] != b'`' {
        end += if bytes[end] == b'\\' { 2 } else { 1 };
    }
    end.min(bytes.len())
}

/// Where the round bracket closes that was opened before `from`, or the end of the
/// text. What a shell does not read as a bracket is stepped over: brackets inside it,
/// quotes with the brackets inside them, backslashes, and comments, in which a quote
/// opens nothing. What is open is kept in a list and not in calls inside one another,
/// since a text may open as many as it has characters.
fn closing(source: &str, from: usize) -> usize {
    let bytes = source.as_bytes();
    // What is open, the last of it last: double quotes, or else a round bracket.
    let mut quotes = vec![false];
    // Whether a word may begin here: there a `#` begins a comment.
    let mut begins = true;
    let mut at = from;
    while at < bytes.len() {
        let byte = bytes[at];
        if quotes.last() == Some(&true) {
            match byte {
                b'\\' => at += 1,
                b'`' => at = backtick(bytes, at),
                b'"' => {
                    quotes.pop();
                    begins = false;
                }
                b'$' if bytes.get(at + 1) == Some(&b'(') => {
                    quotes.push(false);
                    begins = true;
                    at += 1;
                }
                _ => {}
            }
        } else {
            match byte {
                b'\\' => at += 1,
                b'`' => at = backtick(bytes, at),
                b'\'' => {
                    at = bytes[at + 1..]
                        .iter()
                        .position(|byte| *byte == b'\'')
                        .map_or(bytes.len(), |end| at + 1 + end)
                }
                b'"' => quotes.push(true),
                b'#' if begins => {
                    // The rest of the line, whose end is read as any other.
                    at = bytes[at..]
                        .iter()
                        .position(|byte| *byte == b'\n')
                        .map_or(bytes.len(), |end| at + end);
                    continue;
                }
                b'(' => quotes.push(false),
                b')' => {
                    quotes.pop();
                    if quotes.is_empty() {
                        return at;
                    }
                }
                _ => {}
            }
            begins = matches!(
                byte,
                b' ' | b'\t' | b'\r' | b'\n' | b';' | b'&' | b'|' | b'(' | b')'
            );
        }
        at += 1;
    }
    bytes.len()
}

/// Reads a command line into its pieces, and says whether a quote or a backslash at
/// its end was left open.
fn pieces(source: &str) -> (Vec<Piece>, bool) {
    let bytes = source.as_bytes();
    let (mut pieces, mut open) = (Vec::new(), false);
    let mut word: Option<Word> = None;
    let mut at = 0;
    // Ends the word that is being read, if there is one.
    fn end(word: &mut Option<Word>, at: usize, pieces: &mut Vec<Piece>) {
        if let Some(mut word) = word.take() {
            word.to = at;
            // A curly bracket that stands alone opens or closes a group of calls.
            let alone = word.to - word.from == 1 && matches!(word.text.as_str(), "{" | "}");
            pieces.push(if alone {
                Piece::Break
            } else {
                Piece::Word(word)
            });
        }
    }
    // What stands in the text from `$(`, `<(`, `>(` or a backtick to where it closes:
    // it is kept as it is written, and what is inside is noted as a text that the shell
    // would run.
    fn substitution(source: &str, word: &mut Word, at: usize) -> usize {
        let bytes = source.as_bytes();
        let (inside, after) = if bytes[at] == b'`' {
            let end = backtick(bytes, at);
            ((at + 1, end), (end + 1).min(bytes.len()))
        } else {
            let end = closing(source, at + 2);
            ((at + 2, end), (end + 1).min(bytes.len()))
        };
        word.computed = true;
        word.run.push(inside);
        word.text.push_str(&source[at..after]);
        after
    }
    while at < bytes.len() {
        let character = source[at..].chars().next().unwrap_or(' ');
        let next = bytes.get(at + 1).copied();
        match character {
            ' ' | '\t' | '\r' => {
                end(&mut word, at, &mut pieces);
                at += 1;
            }
            '\n' => {
                end(&mut word, at, &mut pieces);
                pieces.push(Piece::Join(Join::Line));
                at += 1;
            }
            '#' if word.is_none() => {
                at = bytes[at..]
                    .iter()
                    .position(|byte| *byte == b'\n')
                    .map_or(bytes.len(), |line_end| at + line_end);
                pieces.push(Piece::Comment);
            }
            '&' | '|' | ';' | '(' | ')' => {
                end(&mut word, at, &mut pieces);
                let (piece, width) = match (character, next) {
                    ('&', Some(b'&')) | ('|', Some(b'|')) => (Piece::Join(Join::Both), 2),
                    ('&', Some(b'>')) => (
                        Piece::Redirect,
                        if bytes.get(at + 2) == Some(&b'>') {
                            3
                        } else {
                            2
                        },
                    ),
                    ('|', Some(b'&')) | (';', Some(b';')) => (Piece::Break, 2),
                    ('|', _) => (Piece::Join(Join::Both), 1),
                    (';', _) => (Piece::Join(Join::End), 1),
                    _ => (Piece::Break, 1),
                };
                pieces.push(piece);
                at += width;
            }
            '<' | '>' if next == Some(b'(') => {
                // `<(…)` and `>(…)` run what is inside them, and stand in their word
                // as the name of a file.
                let word = word.get_or_insert_with(|| Word {
                    from: at,
                    ..Word::default()
                });
                at = substitution(source, word, at);
            }
            '<' | '>' => {
                // Digits that stand directly before it say which stream it leads, and
                // are no word.
                let number = word.as_ref().is_some_and(|word| {
                    !word.computed
                        && source[word.from..at]
                            .bytes()
                            .all(|byte| byte.is_ascii_digit())
                });
                if number {
                    word = None;
                } else {
                    end(&mut word, at, &mut pieces);
                }
                at += 1;
                if matches!(bytes.get(at), Some(b'<' | b'>' | b'&' | b'|')) {
                    at += 1;
                }
                if matches!(bytes.get(at), Some(b'<' | b'-')) {
                    at += 1;
                }
                pieces.push(Piece::Redirect);
            }
            _ => {
                let word = word.get_or_insert_with(|| Word {
                    from: at,
                    ..Word::default()
                });
                match character {
                    '\\' => match source[at + 1..].chars().next() {
                        // A backslash before the end of a line joins the two lines.
                        Some('\n') => at += 2,
                        Some(kept) => {
                            word.text.push(kept);
                            at += 1 + kept.len_utf8();
                        }
                        None => {
                            open = true;
                            at += 1;
                        }
                    },
                    '\'' => {
                        let close = bytes[at + 1..].iter().position(|byte| *byte == b'\'');
                        let to = close.map_or(bytes.len(), |close| at + 1 + close);
                        word.text.push_str(&source[at + 1..to]);
                        open |= close.is_none();
                        at = (to + 1).min(bytes.len());
                    }
                    '"' => {
                        at += 1;
                        loop {
                            let Some(inside) = source[at..].chars().next() else {
                                open = true;
                                break;
                            };
                            match inside {
                                '"' => {
                                    at += 1;
                                    break;
                                }
                                // Inside double quotes a backslash keeps only these.
                                '\\' if matches!(
                                    bytes.get(at + 1),
                                    Some(b'"' | b'\\' | b'$' | b'`')
                                ) =>
                                {
                                    word.text.push(char::from(bytes[at + 1]));
                                    at += 2;
                                }
                                '\\' if bytes.get(at + 1) == Some(&b'\n') => at += 2,
                                '`' => at = substitution(source, word, at),
                                '$' if bytes.get(at + 1) == Some(&b'(') => {
                                    at = substitution(source, word, at)
                                }
                                '$' => {
                                    word.computed = true;
                                    word.text.push('$');
                                    at += 1;
                                }
                                inside => {
                                    word.text.push(inside);
                                    at += inside.len_utf8();
                                }
                            }
                        }
                    }
                    '`' => at = substitution(source, word, at),
                    '$' if next == Some(b'(') => at = substitution(source, word, at),
                    '$' | '*' | '?' | '[' | '{' | '}' => {
                        word.computed = true;
                        word.text.push(character);
                        at += 1;
                    }
                    '~' | '!' if at == word.from => {
                        word.computed = true;
                        word.text.push(character);
                        at += 1;
                    }
                    // A shell also reads `~` as a home after `=` and `:`: some in every
                    // word, some where a variable is set, as in `export PATH=~/bin`.
                    '~' if matches!(bytes[at - 1], b'=' | b':') => {
                        word.computed = true;
                        word.text.push(character);
                        at += 1;
                    }
                    other => {
                        word.text.push(other);
                        at += other.len_utf8();
                    }
                }
            }
        }
    }
    end(&mut word, at.min(bytes.len()), &mut pieces);
    (pieces, open)
}

/// Whether a word, as it is written, gives a variable a value: `NAME=…`.
fn assigns(source: &str, word: &Word) -> bool {
    let written = &source.as_bytes()[word.from..word.to];
    let name = written
        .iter()
        .take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_')
        .count();
    let after = &written[name..];
    name > 0
        && !written[0].is_ascii_digit()
        && (after.starts_with(b"=") || after.starts_with(b"+="))
}

/// The words of the shell that begin a part of a call and are not its program.
const BEFORE_A_CALL: [&str; 9] = [
    "if", "then", "elif", "else", "while", "until", "do", "!", "coproc",
];

/// The words of the shell that stand where a program would and run nothing by
/// themselves.
const NO_PROGRAM: [&str; 8] = [
    "for", "case", "select", "function", "fi", "done", "esac", "in",
];

/// A call that was found: its words, and where it stands in its text.
struct Call {
    words: Vec<String>,
    text: String,
}

impl Call {
    fn of(source: &str, words: &[Word]) -> Self {
        let (from, to) = (
            words.first().map_or(0, |word| word.from),
            words.last().map_or(0, |word| word.to),
        );
        Self {
            words: words.iter().map(|word| word.text.clone()).collect(),
            text: source[from..to].to_owned(),
        }
    }

    /// The call as a record: `{program, words, text}`.
    fn value(self, work: &mut Work) -> Fallible<Value> {
        work.make_list(self.words.len())?;
        work.through_text(self.text.len())?;
        let mut record = Record::default();
        record.set(
            "program".into(),
            Value::text(self.words.first().map_or("", String::as_str)),
        );
        record.set(
            "words".into(),
            Value::list(self.words.into_iter().map(Value::text).collect()),
        );
        record.set("text".into(), Value::text(self.text));
        Ok(Value::Record(record))
    }
}

/// The plain calls of a command line, or why it is more than plain calls.
fn plain_calls(source: &str) -> Result<Vec<Call>, String> {
    let (pieces, open) = pieces(source);
    if open {
        return Err("a quote is left open".to_owned());
    }
    let (mut calls, mut words) = (Vec::new(), Vec::<Word>::new());
    let mut needs_call = false;
    let close = |words: &mut Vec<Word>, calls: &mut Vec<Call>| {
        if let Some(first) = words.first() {
            // `time` is a word of the shell as well: `shell.seen` reads it as a program
            // that runs a command, which it also is.
            if BEFORE_A_CALL.contains(&first.text.as_str())
                || NO_PROGRAM.contains(&first.text.as_str())
                || first.text == "time"
            {
                return Err(format!(
                    "`{}` is a word of the shell, and no program",
                    first.text
                ));
            }
            calls.push(Call::of(source, words));
            words.clear();
        }
        Ok(())
    };
    for piece in pieces {
        match piece {
            Piece::Word(word) if word.computed => {
                return Err(format!(
                    "the shell computes the word `{}`",
                    &source[word.from..word.to]
                ));
            }
            Piece::Word(word) if words.is_empty() && assigns(source, &word) => {
                return Err(format!(
                    "`{}` sets a variable for the call",
                    &source[word.from..word.to]
                ));
            }
            Piece::Word(word) => {
                words.push(word);
                needs_call = false;
            }
            Piece::Join(Join::Line) if words.is_empty() => {}
            Piece::Join(join) => {
                if words.is_empty() && (join == Join::Both || needs_call) {
                    return Err("a call is missing beside `&&`, `||` or `|`".to_owned());
                }
                close(&mut words, &mut calls)?;
                needs_call = join == Join::Both;
            }
            Piece::Break => {
                return Err(
                    "it holds `&`, a bracket or another mark that plain calls do not have"
                        .to_owned(),
                );
            }
            Piece::Redirect => return Err("it leads a stream to or from a file".to_owned()),
            Piece::Comment => return Err("it holds a comment".to_owned()),
        }
    }
    if needs_call {
        return Err("a call is missing after `&&`, `||` or `|`".to_owned());
    }
    close(&mut words, &mut calls)?;
    if calls.is_empty() {
        return Err("it holds no call".to_owned());
    }
    Ok(calls)
}

/// How deep texts that run inside one another are looked into.
const DEEPEST: u32 = 8;

/// The shells that run a text given after `-c`.
const SHELLS: [&str; 7] = ["sh", "bash", "zsh", "dash", "ksh", "fish", "ash"];

/// A program that runs the command that stands after its own options.
struct Runner {
    name: &'static str,
    /// Its options of one letter that take a value.
    short: &'static str,
    /// Its options of a word that take a value, which may stand in the next word.
    long: &'static [&'static str],
    /// How many words stand between its options and the command.
    before: usize,
}

const fn runner(
    name: &'static str,
    short: &'static str,
    long: &'static [&'static str],
    before: usize,
) -> Runner {
    Runner {
        name,
        short,
        long,
        before,
    }
}

const RUNNERS: [Runner; 15] = [
    runner(
        "sudo",
        "CDghpRrTtUu",
        &[
            "chdir",
            "chroot",
            "close-from",
            "command-timeout",
            "group",
            "host",
            "other-user",
            "prompt",
            "role",
            "type",
            "user",
        ],
        0,
    ),
    runner("doas", "Cu", &[], 0),
    runner(
        "env",
        "aCSu",
        &["argv0", "chdir", "split-string", "unset"],
        0,
    ),
    runner("nohup", "", &[], 0),
    runner("nice", "n", &["adjustment"], 0),
    runner(
        "ionice",
        "cnPpu",
        &["class", "classdata", "pgid", "pid", "uid"],
        0,
    ),
    runner("time", "fo", &["format", "output"], 0),
    runner("command", "", &[], 0),
    runner("exec", "a", &[], 0),
    runner("builtin", "", &[], 0),
    runner(
        "xargs",
        "adEILnPs",
        &[
            "arg-file",
            "delimiter",
            "max-args",
            "max-chars",
            "max-procs",
            "process-slot-var",
        ],
        0,
    ),
    runner("stdbuf", "eio", &["error", "input", "output"], 0),
    runner("setsid", "", &[], 0),
    // A length of time stands before the command.
    runner("timeout", "ks", &["kill-after", "signal"], 1),
    runner("watch", "nqs", &["equexit", "interval", "shotsdir"], 0),
];

/// `ssh`: after its options the host stands, and then a command line of the host.
const SSH: Runner = runner("ssh", "BbcDEeFIiJLlmOopQRSWw", &[], 1);

/// An option that a program was given.
struct Opt<'a> {
    /// Its letter, or its word with the two dashes.
    name: &'a str,
    /// Its value, where it takes one.
    value: Option<&'a str>,
    /// How many of the words stand up to its end.
    upto: usize,
}

/// What stands at the head of the words of a program: its options, read as `getopt`
/// reads them.
struct Head<'a> {
    given: Vec<Opt<'a>>,
    /// The words after the options.
    rest: &'a [Word],
}

impl<'a> Head<'a> {
    /// Reads the options. A letter that takes a value takes the rest of its word, or
    /// the next word: `-uroot`, `-u root`. A word takes what stands after its `=`, or
    /// the next word where it is one that takes a value: `--user=root`, `--user root`.
    /// `--` ends the options.
    fn of(words: &'a [Word], runner: &Runner) -> Self {
        let mut given = Vec::new();
        let mut at = 0;
        while let Some(word) = words.get(at) {
            let text = word.text.as_str();
            if text == "--" {
                at += 1;
                break;
            }
            if !text.starts_with('-') || text == "-" {
                break;
            }
            at += 1;
            // The option, with its value where that stands in the next word.
            let mut give = |name: &'a str, value: Option<&'a str>, takes_next: bool| {
                let value = value.or_else(|| {
                    let next = words.get(at).filter(|_| takes_next);
                    next.map(|word| word.text.as_str())
                });
                at += usize::from(takes_next);
                given.push(Opt {
                    name,
                    value,
                    upto: at,
                });
            };
            if let Some(long) = text.strip_prefix("--") {
                match long.split_once('=') {
                    Some((name, value)) => give(&text[..2 + name.len()], Some(value), false),
                    // A word that is cut short is the option still.
                    None => give(
                        text,
                        None,
                        runner.long.iter().any(|known| known.starts_with(long)),
                    ),
                }
                continue;
            }
            // Letters one after another, up to the first that takes a value.
            for (from, letter) in text.char_indices().skip(1) {
                let to = from + letter.len_utf8();
                if runner.short.contains(letter) {
                    let after = Some(&text[to..]).filter(|after| !after.is_empty());
                    give(&text[from..to], after, after.is_none());
                    break;
                }
                give(&text[from..to], None, false);
            }
        }
        Self {
            given,
            rest: words.get(at..).unwrap_or(&[]),
        }
    }

    /// An option that was given, by its letter or by its word. The word may be cut
    /// short, as `getopt` lets it be.
    fn option(&self, letter: &str, word: &str) -> Option<&Opt<'a>> {
        self.given
            .iter()
            .find(|given| match given.name.strip_prefix("--") {
                Some(long) => !long.is_empty() && word.starts_with(long),
                None => given.name == letter,
            })
    }
}

/// Every call that is written in a text.
fn seen_calls(source: &str, depth: u32, calls: &mut Vec<Call>, work: &mut Work) -> Fallible<()> {
    work.through_text(source.len())?;
    let (pieces, _) = pieces(source);
    let mut words: Vec<Word> = Vec::new();
    let mut is_target = false;
    for piece in pieces {
        match piece {
            Piece::Word(word) => {
                if std::mem::take(&mut is_target) {
                    // Where a stream leads is no argument, and may still run a text.
                    seen_inside(source, &word, depth, calls, work)?;
                } else {
                    words.push(word);
                }
            }
            Piece::Join(_) | Piece::Break => {
                seen_call(source, &std::mem::take(&mut words), depth, calls, work)?
            }
            Piece::Redirect => is_target = true,
            Piece::Comment => {}
        }
    }
    seen_call(source, &words, depth, calls, work)
}

/// The calls in the texts that a word would run.
fn seen_inside(
    source: &str,
    word: &Word,
    depth: u32,
    calls: &mut Vec<Call>,
    work: &mut Work,
) -> Fallible<()> {
    if depth < DEEPEST {
        for (from, to) in &word.run {
            seen_calls(&source[*from..*to], depth + 1, calls, work)?;
        }
    }
    Ok(())
}

/// One call of a text, and the calls that it holds.
fn seen_call(
    source: &str,
    words: &[Word],
    depth: u32,
    calls: &mut Vec<Call>,
    work: &mut Work,
) -> Fallible<()> {
    for word in words {
        seen_inside(source, word, depth, calls, work)?;
    }
    // What stands before the program: variables that are set, and words of the shell.
    let before = words
        .iter()
        .take_while(|word| assigns(source, word) || BEFORE_A_CALL.contains(&word.text.as_str()))
        .count();
    let words = &words[before..];
    let Some(first) = words.first() else {
        return Ok(());
    };
    if NO_PROGRAM.contains(&first.text.as_str()) {
        return Ok(());
    }
    work.list_fits(calls.len() + 1)?;
    work.count(1)?;
    calls.push(Call::of(source, words));
    if depth >= DEEPEST {
        return Ok(());
    }
    // A program that runs a command: the command is a call as well.
    let program = first.text.rsplit('/').next().unwrap_or("");
    let rest = &words[1..];
    if SHELLS.contains(&program) {
        // The text after `-c`, which may stand among other letters, as in `-lc`.
        let option = rest.iter().position(|word| {
            word.text.starts_with('-') && !word.text.starts_with("--") && word.text.contains('c')
        });
        if let Some(text) = option.and_then(|at| rest.get(at + 1)) {
            seen_calls(&text.text, depth + 1, calls, work)?;
        }
    } else if program == "eval" {
        seen_joined(rest, depth, calls, work)?;
    } else if program == "ssh" {
        // After the options and the host, the words are a command line of the host.
        let command = Head::of(rest, &SSH).rest;
        seen_joined(command.get(SSH.before..).unwrap_or(&[]), depth, calls, work)?;
    } else if program == "find" {
        // What stands after `-exec` and its kin, up to `;` or `+`, is a command.
        let mut at = 0;
        while at < rest.len() {
            at += 1;
            let runs = matches!(
                rest[at - 1].text.as_str(),
                "-exec" | "-execdir" | "-ok" | "-okdir"
            );
            if runs {
                let command = &rest[at..];
                let length = command
                    .iter()
                    .position(|word| matches!(word.text.as_str(), ";" | "+"))
                    .unwrap_or(command.len());
                seen_call(source, &command[..length], depth + 1, calls, work)?;
                at += length;
            }
        }
    } else if let Some(runner) = RUNNERS.iter().find(|runner| runner.name == program) {
        seen_command(source, runner, rest, depth, calls, work)?;
    }
    Ok(())
}

/// The calls of words that a shell is handed as one text.
fn seen_joined(words: &[Word], depth: u32, calls: &mut Vec<Call>, work: &mut Work) -> Fallible<()> {
    let text: Vec<&str> = words.iter().map(|word| word.text.as_str()).collect();
    seen_calls(&text.join(" "), depth + 1, calls, work)
}

/// The command that a program runs after its own options, and the calls that it holds.
/// The words are those after the name of the program.
fn seen_command(
    source: &str,
    runner: &Runner,
    words: &[Word],
    depth: u32,
    calls: &mut Vec<Call>,
    work: &mut Work,
) -> Fallible<()> {
    let head = Head::of(words, runner);
    let mut command = head.rest;
    if runner.name == "env" {
        let split = head.option("S", "split-string");
        if let Some((split, upto)) = split.and_then(|split| Some((split.value?, split.upto))) {
            // What `-S` holds is options and words of `env` once more, and the words
            // after it follow them.
            let mut text = split.to_owned();
            for word in words.get(upto..).unwrap_or(&[]) {
                text.push(' ');
                text.push_str(&word.text);
            }
            work.through_text(text.len())?;
            if depth >= DEEPEST {
                return Ok(());
            }
            let words: Vec<Word> = (pieces(&text).0.into_iter())
                .filter_map(|piece| match piece {
                    Piece::Word(word) => Some(word),
                    _ => None,
                })
                .collect();
            return seen_command(&text, runner, &words, depth + 1, calls, work);
        }
        // A dash alone, which is `-i`, and variables that are set for the command stand
        // before it.
        let set = command
            .iter()
            .take_while(|word| word.text == "-" || assigns(source, word))
            .count();
        command = &command[set..];
    }
    let command = command.get(runner.before..).unwrap_or(&[]);
    if runner.name == "watch" && head.option("x", "exec").is_none() {
        // Without `-x`, `watch` hands its words to a shell as one text.
        return seen_joined(command, depth, calls, work);
    }
    seen_call(source, command, depth + 1, calls, work)
}

/// `shell.words`: one call as its words, with the quotes and the backslashes read.
/// Nothing else is read: `&&` and `>` are words here.
pub(super) fn words(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.bytes())?;
    let source = text.as_str();
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut characters = source.chars().peekable();
    let open = || given.fail(FailureCode::BadInput, "a quote is left open");
    while let Some(character) = characters.next() {
        match character {
            ' ' | '\t' | '\n' | '\r' => {
                if let Some(word) = word.take() {
                    push(&mut words, Value::text(word), work)?;
                }
            }
            '\\' => match characters.next() {
                Some('\n') => {}
                Some(kept) => word.get_or_insert_default().push(kept),
                None => return Err(open()),
            },
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match characters.next() {
                        Some('\'') => break,
                        Some(inside) => word.push(inside),
                        None => return Err(open()),
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match characters.next() {
                        Some('"') => break,
                        Some('\\') => match characters.peek() {
                            Some('"' | '\\' | '$' | '`') => word.extend(characters.next()),
                            Some('\n') => {
                                characters.next();
                            }
                            _ => word.push('\\'),
                        },
                        Some(inside) => word.push(inside),
                        None => return Err(open()),
                    }
                }
            }
            other => word.get_or_insert_default().push(other),
        }
    }
    if let Some(word) = word {
        push(&mut words, Value::text(word), work)?;
    }
    Ok(Value::list(words))
}

/// `shell.calls`: a command line as a list of `{program, words, text}`, where it is
/// plain calls joined by `&&`, `||`, `;` and `|`.
pub(super) fn calls(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    work.through_text(text.bytes())?;
    let calls = plain_calls(text.as_str()).map_err(|why| {
        given.fail(
            FailureCode::BadInput,
            &format!("the text is more than plain calls: {why}"),
        )
    })?;
    let mut list = Vec::new();
    for call in calls {
        let call = call.value(work)?;
        push(&mut list, call, work)?;
    }
    Ok(Value::list(list))
}

/// `shell.seen`: every call whose words are written in the text.
pub(super) fn seen(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    let text = given.text(0)?;
    let mut calls = Vec::new();
    seen_calls(text.as_str(), 0, &mut calls, work)?;
    let mut list = Vec::with_capacity(calls.len());
    for call in calls {
        list.push(call.value(work)?);
    }
    Ok(Value::list(list))
}

/// The words of a call: of the record that `shell.calls` and `shell.seen` give, or of a
/// list of words.
fn words_of<'a>(given: &Given<'a>) -> Fallible<&'a List> {
    let wrong = || given.wrong(0, "a call, as `shell.calls` gives it, or a list of words");
    match given.value(0) {
        Value::List(words) => Ok(words),
        Value::Record(call) => match call.get_str("words") {
            Some(Value::List(words)) => Ok(words),
            _ => Err(wrong()),
        },
        _ => Err(wrong()),
    }
}

/// The name of an option without its dashes.
fn bare(name: &Text) -> &str {
    name.as_str().trim_start_matches('-')
}

/// What a word that names an option holds of its value.
enum Named<'a> {
    /// The value: the text after `--base=`, or what stands behind the letter, as `main`
    /// in `-bmain`.
    Value(&'a str),
    /// Only the name: the value, where the option takes one, is the next word.
    Alone,
}

/// Every place where an option of a call is given, each with the value that it has
/// there: the text after `--base=`, what stands behind the letter in its own word, or
/// the next word, whatever that begins with. A place has no value where the option
/// stands last. An option of one letter is given where its letter stands among others
/// too, as `f` in `-xvf`, and a short name of more than one letter is refused. The
/// words after `--` are no options.
///
/// Which options take a value is known to the program alone. The one that is asked for
/// is read as one that takes a value, so the word after it is no option, and every
/// other word of dashes is read as an option of its own. Whether an option is given
/// does not hang on that reading: its first place is found before a word is taken for a
/// value.
fn places<'a>(given: &Given<'a>, work: &mut Work) -> Fallible<Vec<Option<&'a str>>> {
    let words = words_of(given)?;
    let long = bare(given.text(1)?);
    let short = given
        .may_text(2)?
        .map(bare)
        .filter(|short| !short.is_empty());
    // A letter is found among the letters of a word, as `f` in `-rf`. A name of more
    // than one would be found inside other names, as `name` in `-iname`.
    if short.is_some_and(|short| short.chars().nth(1).is_some()) {
        return Err(given.fail(
            FailureCode::BadInput,
            "the short name of an option is one letter, as `f`",
        ));
    }
    let text = |word: &'a Value| {
        if let Value::Text(text) = word {
            text.as_str()
        } else {
            ""
        }
    };
    let mut places = Vec::new();
    // The first word is the program.
    let mut rest = words.iter().skip(1).map(text);
    while let Some(word) = rest.next() {
        // A word is gone through for the name, so it counts by its length too.
        work.count(1)?;
        work.through_text(word.len())?;
        if word == "--" {
            break;
        }
        let named = if let Some(name) = word.strip_prefix("--") {
            if long.is_empty() {
                None
            } else if name == long {
                Some(Named::Alone)
            } else {
                name.strip_prefix(long)
                    .and_then(|behind| behind.strip_prefix('='))
                    .map(Named::Value)
            }
        } else if let (Some(letters), Some(short)) = (word.strip_prefix('-'), short) {
            // Alone, before its value, or among other letters, as `f` in `-rf`.
            letters.split_once(short).map(|(_, behind)| {
                if behind.is_empty() {
                    Named::Alone
                } else {
                    Named::Value(behind)
                }
            })
        } else {
            None
        };
        match named {
            Some(Named::Value(value)) => places.push(Some(value)),
            // The next word is the value, and so no option and no end of the options.
            Some(Named::Alone) => {
                let value = rest.next();
                if value.is_some() {
                    work.count(1)?;
                }
                places.push(value);
            }
            None => {}
        }
    }
    Ok(places)
}

/// `shell.flag`: whether an option of a call is given, with a value or without one.
pub(super) fn flag(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::bool(!places(given, work)?.is_empty()))
}

/// `shell.option`: the value of an option of a call, of the last place where it has
/// one, as most programs read an option that is given several times.
pub(super) fn option(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(places(given, work)?
        .into_iter()
        .flatten()
        .next_back()
        .map_or(Value::None, Value::text))
}

/// `shell.options`: every value of an option of a call, in their order.
pub(super) fn options(given: &Given<'_>, _: &dyn Zone, work: &mut Work) -> Fallible<Value> {
    Ok(Value::list(
        places(given, work)?
            .into_iter()
            .flatten()
            .map(Value::text)
            .collect(),
    ))
}
