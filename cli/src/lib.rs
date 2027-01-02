//! `cotl`, the tool of the language (RFC 0017, "The tool"; RFC 0018, "The tool").
//!
//! It has the two hosts, `cotl run` and `cotl serve`; `cotl check`, `cotl effects` and
//! `cotl try`, which read files at a place and print what they find, what the files
//! may do, and what one action or rule would do; `cotl describe`, which prints the
//! version and the functions, a place with what it mounts, or one entry of a place;
//! `cotl guide`, which prints the pages of the guide; and `cotl lsp`, the tool as a
//! server for an editor (RFC 0020). Where no pack and no place is named, the place is `run`, that of the
//! host for scripts which the tool carries.

#![forbid(unsafe_code)]
#![deny(
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "a macro that prints ends the tool with a panic where its stream cannot \
              be written: `tell` and `Printed` write, and the tool keeps its status"
)]

mod args;
mod lsp;
mod play;
mod since;
mod texts;

use std::cell::Cell;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

use args::{Failed, Word, Words};
use since::Unread;
use texts::{CODE, INPUT, OfHost, Role, Texts, known_as, named};

use cotl_core::tools::{self, Assumed, FUNCTIONS, Function, PublicKind, PublicName, nearest_line};
use cotl_core::{
    Ahead, Code, Entry, FILE_LIMIT, Failure, Fallible, Finding, Host, LANGUAGE, LayoutError,
    Limits, Listed, ListedUse, Loaded, Nearest, Pack, Place, Record, SaidPlace, SourcePlace, Spent,
    UnreadField, Value,
};
use cotl_run::{
    Disk, GivenText, Named, NamedBy, NotRead, Options, Parallel, RunMode, Serve, Told, shown,
    shown_fixed,
};
use std::fmt::{self, Write as _};

/// The commands of the tool, in the order in which the usage names them: each by its
/// name, with the lines of its use and with what it does.
const COMMANDS: [(&str, &str, &str); 11] = [
    (
        "run",
        "cotl run [--dry-run [--assume NAME=VALUE]…] [--trace] [--place FILE]
         [--pack FILE]… [--parallel threads|processes|turns]
         [--record FILE | --replay FILE] FILE|-|-e CODE [WORD …]",
        "run runs a script: the words after the file are the arguments of its action main, or
name another of its actions. The options stand before the file, and every word after
it is the script's. With --trace, each call is printed before it is done. With
--place, the script is read and run at the place of a file, which may have less than
the place of `cotl run` and higher limits, and nothing else more; the first line of the
script may name that file in place of the option, as `place \"FILE\"`, and then raises
no limit. With --dry-run, the run is worked out
and nothing is done: each call is printed, and gives none or the value of an --assume
for its action; a fact is read, or is the value of an --assume. A value is written as
a file writes one, a text in quotes:
--assume proc.read='\" M a.md\"' --assume file.exists=true
--assume 'file.read(\"a.txt\")=\"red\"' --assume 'file.read(\"b.txt\")=\"blue\"', one for each call
--assume 'proc.read=fails \"no repository\"', for a failure in its place
Each name and each call is given once. Where one call of a name has a value, every other
call of it needs one as well, its own or that of the name alone: one without a value ends
the run with status 2.
With --pack, given once for each, the script uses the actions of a pack whose file
names a program, which the first use starts; the first line of the script may name the
file after its place, as `place run pack \"FILE\"`. With --place, only the packs of
--pack are taken.
The uses of an action of the file by a call with `parallel` are done by threads, as
many at a time as the call says; with --parallel processes by processes of the tool,
and with --parallel turns they take turns in the run, as those of a call with
`concurrent` do.
With --record, a file is written what the run asks of the machine and what it is
answered, and with --replay the run is done again from that file: the answers are those
of the recording, nothing is done outside, and no time is waited. The script may be
another by then: where it asks for something that the run did not, the replay ends with
status 2 and says what. The file holds all that the script read, and only the person
can open it.
With - in the place of the file, the script is read from the standard input, and then
has no input of its own; with -e, it is the next word, and its input is free:
git status --porcelain | cotl run -e 'action main() { for line in script.lines { … } }'
Either is a whole file, whose folder is the one in which the command runs.",
    ),
    (
        "serve",
        "cotl serve [--record FILE | --dry-run [--assume NAME=VALUE]…] [--trace] [--json]
           [--place FILE] [--state FOLDER] [--lines NAME | --pack FILE] FILE …
           [-- PROGRAM [ARGUMENT …]]",
        "serve stays and sets off the rules of the files: by the events of the clock, by files
that change, and by the lines that the program after -- writes, each an event of the
name of --lines, with the fields of the line where it is an object of JSON and with
the field line otherwise. With --pack, the program gives the pack of the file and speaks the
protocol: lines of JSON on its output and on its input, by which it says its events,
is told what the rules answered, and is asked for the actions of its pack. It ends
when the output of the program has ended, and at a signal, with each run ended. With
--trace, each rule is printed when a run of it begins, and each call before it is
done. With --place, the files are read and run at the place of a file, which may have
less than the place of `cotl serve`, the level 3, any units and calls, and higher
limits, which the first line of a file does not raise. What the first line of a file
says needs no option: `place serve lines NAME`, `place serve pack \"FILE\"`, or `place
\"FILE\"` with either after it, each path from the folder of the file. The files of
one host are read at one place, and a line that says otherwise than an option or than
the line of another file is an error: nothing is started. With --state, the place
keeps: a file may have `keep`, and what its rules set of such a value is written in
the folder, for this host and for the one that is started next. A run that waits for a
time is written there too: it is not ended with the host, and the host that is started
next goes on with it. One host uses a folder at a time. With --dry-run, every run is
worked out and nothing is done: each call is printed on the standard output and gives
none or the value of an --assume for its action, as with cotl run, no time is waited,
the answer to an event is printed as the line that the program would be told, and the
program is told that nothing was answered. A folder of --state is read then, and not
written. With --record, a file is written what the rules go by: the events, the facts
that were read, what each call gave, and the time. `cotl try --events` plays it. The
file holds the values of environment variables that were read too, and only the person
can open it. With --json, what the host says on the standard
error is lines of JSON, each an object with kind: finding, host, rule, call or run.",
    ),
    (
        "check",
        "cotl check [--json] [--fix] [--place FILE] [--pack FILE]… [--lines NAME] FILE …|-|-e CODE
         cotl check [--json] --pack FILE …",
        "check reads each file at the place that its first line says, as `place serve lines
NAME`, so the files of one command may be read at several places. A file whose line
says otherwise than --place, --pack or --lines is not read: the finding not_here. A
file without the line is read at the place of --place, with the packs of --pack, which
names one pack and is given once for each. With packs and no place, it reads at a
place of level 3 that mounts all of them and keeps. With a place and no pack, the
packs are those of `cotl run`. With neither, and with --place run, it reads at the
place of `cotl run`. With --place serve, it reads at the place of `cotl serve` as
--state makes it, which keeps, with the event of --lines or the one pack of --pack
beside it; with --lines and the file of a place, at that place as `cotl serve --place`
takes it, and so with one --pack and the file of a place that mounts other packs than
that one. With --fix, the fix of each error that has one is put into the file, the
file is read again, up to eight times, and each fix that was put in is printed with
`fixed` for its level. The fix of a warning is not put in: a file without errors is
loaded, and --fix changes no file that is loaded. Every file is read before one is
written, so a file that cannot be read leaves the others as they are.
With --pack alone, given once for each, it reads the packs, and lists what their author
may take for read and is not: each field that is passed over, as `gives` of a fact, whose
`type` was meant; each word of their schemas that may forbid a value and that no file is
held to, as `pattern`: the host of the pack has to hold its arguments to it; and each
action without an `effect`.
With - it reads one file from the standard input, and with -e CODE the next word as one.",
    ),
    (
        "effects",
        "cotl effects [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …|-|-e CODE
         cotl effects --since LIST [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE|-|-e CODE",
        "effects lists, for each action that a file gives and for each of its rules, each use
of an action or a fact that has an effect: what it may start, write, remove and read,
with the arguments that are written, and the most times of the use where the text says
it. The lines below a use name its sources: what each argument is computed from, after
`from`, and what decides, after `by`, which value it has or whether the use is made.
A list is printed whole or not at all: a file whose list would pass 65,536 uses or
64 MiB has an error in its place.
With --since, a file is compared with a list of it that was kept, as effects --json
printed it, and what differs is printed: - is gone, + is added, and ~ is a use that is
written the same and comes from what another use gives. The texts are compared too, by
their hashes. The status is 0 where the list and every text are the same, 1 where one of
them is another, and 2 where they could not be compared.",
    ),
    (
        "try",
        "cotl try [--json] [--place FILE] [--pack FILE]… [--lines NAME] [--event JSON]
         [--assume NAME=VALUE]… FILE:LINE | FILE:ACTION
         cotl try --events EVENTS [--json] [--place FILE] [--pack FILE]… [--lines NAME]
         [--assume NAME=VALUE]… FILE …",
        "try works out the rule or the action that stands on a line of a file, or the action
of that name, and does nothing:
it prints each call that would be made, and what the run would give. An
--assume gives an argument, a fact, or what an action gives, by its name, as a value
that is written as a file writes one, a text in quotes. For a call with certain
arguments alone the name has them behind it:
--assume 'file.read(\"a.txt\")=\"red\"' --assume 'file.read(\"b.txt\")=\"blue\"'
Each name and each call is given once. Where one call of a name has a value, every other
call of it needs one as well, its own or that of the name alone: one without a value ends
the run with status 2.
A failure stands behind the word fails: --assume 'proc.read=fails \"no repository\"'
Of a rule it says first whether the rule would be set off, with the event of --event,
an object of JSON, and then the condition of the rule and each fact and kept value
that the condition read. A rule on several events is worked out with the first of
them, or with the one that --assume event_name='\"NAME\"' says. Its status is 0
where the action would end as done, and where the rule would be set off.
With --events, a row of events is played to the rules of the files by a clock of its
own, and nothing is done. Each line of EVENTS is an object of JSON with the time at which
it counts, and an event, facts, what a call of an action takes and gives, or nothing:
{\"at\": \"10s\", \"event\": \"motion\", \"fields\": {\"room\": \"hall\"}}
{\"at\": 20, \"facts\": {\"env(\\\"HOME\\\")\": \"/home/ada\", \"file.exists\": true}}
{\"at\": \"1m\", \"action\": \"proc.run\", \"takes\": \"15s\", \"gives\": null}
What happens is printed with its time: the runs that begin and end, their calls, the
kept values that they set, and why an event did not set off a rule. The play ends with
the last line. Its status is 0, and 1 where a run or a condition failed.",
    ),
    (
        "describe",
        "cotl describe [--json] [function [NAME]]
cotl describe [--json] place [NAME | --place FILE] [--pack FILE]…
cotl describe pack NAME
cotl describe [--json] fact|action|event [NAME] [--place FILE] [--pack FILE]…
cotl describe [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …",
        "describe prints the version of the language and its functions, or one of them;
describe place prints a place and what it mounts. The places are run and serve, and
with --place and --pack it is the place that check reads at with the same options.
describe pack prints a pack of the tool as the file that --pack reads.
describe fact, describe action and describe event print one entry of a place by its
name, or every one of the kind, of run where no option names another place. With any
other first word, describe prints what each file gives to a file that uses it: its
actions, its functions and its lets, each with the line of its name, its parameters,
the kinds of value that it may give and the comment above it. A name that begins with
_ is not among them. Nothing of a file runs, its examples neither. A file whose name is
one of the six words is written ./place.",
    ),
    (
        "guide",
        "cotl guide [language | run | serve | moving]",
        "guide prints the guide, in Markdown: the language on one page, each of the two hosts
on one, and how a shell script, a justfile and a small Python script are moved; all
four without a topic. Each example of it is one that check accepts.",
    ),
    (
        "fmt",
        "cotl fmt [--check] FILE … | -",
        "fmt writes each file anew in the one layout of the language: how far each line stands
in, the spaces between its tokens, and the empty lines. The lines stay those of the
file, and so does what stands in quotes and in a comment. A file that is in the layout
is not written. A file with an error of the grammar is left as it is, and its errors
are printed; a file that cannot be read or written is said, and the files after it are
still laid out. With --check no file is written, each file that is not in the layout
is named, and the status is 1 where there is one. With - for the files, the standard
input is written anew on the standard output.",
    ),
    (
        "lsp",
        "cotl lsp [--stdio]",
        "lsp is the tool as a server for an editor: it speaks the Language Server Protocol on
its standard input and output, which --stdio says too. For each document that the
editor has open it says what check finds, read at the place that the first line of the
document says and at the place of `cotl run` where it says none; it offers the fix of
a finding; it says what each word is, as semantic tokens; and it answers hover and
completion.",
    ),
    (
        "help",
        "cotl help [COMMAND]",
        "help prints the usage of the tool, or of one command. So do --help and -h, alone or
behind a command, help and version among them.",
    ),
    (
        "version",
        "cotl version",
        "version prints the version of the tool, and so do --version and -V. describe prints
the version of the language.",
    ),
];

/// What holds for every command, at the end of the usage.
const FOR_ALL: &str = "\
An option stands before the files or after them, and in run before the file. Its
value is the next word, whatever that begins with, or stands behind = in the same
word, as --place=FILE. An option of one value is given once. A word of one dash and
more is no file: a file of that name is written ./-name, and in check, effects, try
and fmt every word after -- is a file. In serve the words after -- are the source, a
program with its own words. A word that a command does not take ends the command
before it reads or writes a file.

With --json, check, effects, try and describe print lines of JSON, each an object with
kind. The last line is a summary with the counts of the lines before it, or an error
with code and message where the command could not do what it was asked, and nothing is
said on the standard error then. A wrong use is such a line where --json is written
among the options.

The status is 0, and 1 where the answer of a command is no: check found an error, fmt
--check a file that is not in the layout, and try a rule that would not be set off or
an action that would fail. serve ends with 1 where its source did not end as done. It
is 2 where a command could not do what it was asked: a wrong use, a file that cannot
be read or written, and a file with an error that effects, try, fmt, run or serve was
to read. A script that run starts ends with its own status. A reader of the output
that goes away ends what is printed and nothing else: the files are written and the
status is the same.";

/// The lines of the use of commands, as the usage has them: `usage: ` before the
/// first, and each other line as far in.
fn used<'a>(lines: impl Iterator<Item = &'a str>) -> String {
    let lines: Vec<&str> = lines.flat_map(str::lines).collect();
    format!("usage: {}", lines.join("\n       "))
}

/// Writes a line to the standard error. Where that cannot be written, as with a
/// reader that has gone away or a disk that is full, nobody is there to be told,
/// and the tool goes on to the status that it ends with.
fn tell(line: impl std::fmt::Display) {
    let _ = writeln!(std::io::stderr().lock(), "{line}");
}

/// The whole usage: the lines of every command, what each does, and what holds for
/// all of them.
fn usage() -> String {
    let does: Vec<&str> = COMMANDS.iter().map(|(_, _, does)| *does).collect();
    format!(
        "{}\n\n{}\n\n{FOR_ALL}",
        used(COMMANDS.iter().map(|(_, lines, _)| *lines)),
        does.join("\n\n")
    )
}

/// `cotl help [COMMAND]`, and the `--help` of a command: the usage on the standard
/// output, whole or of the one command.
fn help(command: Option<&str>) -> Result<ExitCode, Failed> {
    let Some(name) = command else {
        return printed(vec![usage()]);
    };
    match COMMANDS.iter().find(|(command, ..)| *command == name) {
        Some((_, lines, does)) => {
            printed(vec![format!("{}\n\n{does}", used(std::iter::once(*lines)))])
        }
        None => Err(Failed::wrong(
            "help",
            format!("no command is named `{name}`"),
        )),
    }
}

/// What the tool says of a use that failed, on the standard error: the sentence, and
/// under a wrong use of a command the lines of that command's use.
fn said_of(failed: &Failed) -> String {
    let sentence = failed.sentence();
    match failed {
        Failed::Use(name, _) => match COMMANDS.iter().find(|(command, ..)| command == name) {
            Some((_, lines, _)) => format!(
                "{sentence}\n{}\n`cotl help {name}` says what the command does.",
                used(std::iter::once(*lines))
            ),
            None => format!(
                "{sentence}\n{}\n`cotl help` says what each command does.",
                used(COMMANDS.iter().map(|(_, lines, _)| *lines))
            ),
        },
        Failed::Other(_) => sentence,
    }
}

/// The pages of the guide, in the order in which `cotl guide` prints them: the
/// language, the two hosts, and how a script of another language is moved. They are
/// part of the program, so a page says what this version takes, and the tests of the
/// tool hold each example of a page, and each name that it lists, against the tool.
const GUIDE: [(&str, &str); 4] = [
    ("language", include_str!("../guide/language.md")),
    ("run", include_str!("../guide/run.md")),
    ("serve", include_str!("../guide/serve.md")),
    ("moving", include_str!("../guide/moving.md")),
];

/// The names of the places that the tool carries: that of `cotl run`, and that of
/// `cotl serve`.
const RUN: &str = "run";
const SERVE: &str = "serve";

/// The exit status for a wrong use of the tool, and for a file that cannot be read.
const USE: u8 = 2;

/// The version of the tool.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The commands that print lines of JSON on the standard output with `--json`: what
/// such a command says of a use that failed is a line too, the last.
const LINES_OF_JSON: [&str; 4] = ["check", "effects", "try", "describe"];

/// The tool, by the words of the program's own command line. It writes to the streams of
/// the process and gives the status to end with, so a program that calls it does nothing
/// else. That program is what `script.tool` names, and what `--parallel processes` starts.
pub fn main() -> ExitCode {
    // The words as they were written. One that is no UTF-8 names nothing that the
    // tool reads, and is read here only to tell which command was meant.
    let written: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let whole = written.iter().all(|word| word.to_str().is_some());
    let arguments: Vec<String> = written
        .iter()
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let Some((command, rest)) = arguments.split_first() else {
        // No word at all is the usage alone.
        tell(usage());
        return ExitCode::from(USE);
    };
    // Whether the command read `--json` among its words.
    let asked = Cell::new(false);
    let done = match command.as_str() {
        _ if !whole => Err(Failed::Other("cotl: an argument is not UTF-8".to_owned())),
        "run" => run(rest),
        "serve" => serve(rest),
        "check" => check(rest, &asked),
        "effects" => effects(rest, &asked),
        "try" => tried(rest, &asked),
        "describe" => describe(rest, &asked),
        "guide" => guide(rest),
        "fmt" => fmt(rest),
        "lsp" => lsp::lsp(rest),
        "help" | "--help" | "-h" => match rest {
            [] => help(None),
            [word] if word == "--help" || word == "-h" => help(Some("help")),
            [command] => help(Some(command.as_str())),
            _ => Err(Failed::wrong("help", "one command at a time")),
        },
        "version" | "--version" | "-V" => match rest {
            [] => printed(vec![format!("cotl {VERSION}")]),
            [word] if word == "--help" || word == "-h" => help(Some("version")),
            _ => Err(Failed::wrong("version", "takes no word")),
        },
        other => Err(Failed::wrong("", format!("no command is named `{other}`"))),
    };
    let failed = match done {
        Ok(status) => return status,
        Err(failed) => failed,
    };
    // What a command says of a use that failed is a line of JSON where it read
    // `--json`. A command that ends at a word that it does not take has not read the
    // words behind that word, so of a wrong use a `--json` that is written among the
    // options counts too, and so it does where a word is no UTF-8 and no command read
    // the words.
    let written = || {
        rest.iter()
            .take_while(|word| *word != "--")
            .any(|word| word == "--json" || word.starts_with("--json="))
    };
    let json = asked.get()
        || ((!whole || matches!(failed, Failed::Use(..)))
            && LINES_OF_JSON.contains(&command.as_str())
            && written());
    if json {
        let text = |text: &str| as_json(&Value::text(text));
        let _ = writeln!(
            std::io::stdout(),
            "{{\"kind\": \"error\", \"code\": {}, \"message\": {}}}",
            text(failed.code()),
            text(&failed.sentence())
        );
    } else {
        tell(said_of(&failed));
    }
    ExitCode::from(USE)
}

/// The text of a file, or why it cannot be had.
fn text_of(path: &str) -> Result<String, String> {
    cotl_run::text_of(path).map_err(|error| format!("cotl: {path}: {error}"))
}

/// Why [`host_of`] built no host.
#[derive(Debug)]
enum Unbuilt {
    /// The file of a pack cannot be taken as one: its path as it was named, and why.
    Pack { path: String, why: String },
    /// The file of a place cannot be taken as one: its path as it was named, and why.
    Place {
        path: String,
        why: String,
        /// What the person can do about it.
        hint: Option<&'static str>,
    },
    /// What was named does not go together, or is nothing that the tool takes: the
    /// sentence, without the name of the tool.
    Other(String),
}

/// The line of a command that named the same: the name of the tool, the file where
/// the error is of one, and why.
impl fmt::Display for Unbuilt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Pack { path, why } | Self::Place { path, why, .. } => {
                write!(f, "cotl: {path}: {why}")
            }
            Self::Other(why) => write!(f, "cotl: {why}"),
        }
    }
}

impl std::error::Error for Unbuilt {}

/// A command says the error as its line, and the lines of no use after it.
impl From<Unbuilt> for Failed {
    fn from(error: Unbuilt) -> Self {
        Self::Other(error.to_string())
    }
}

/// Where a file is read, by what its line and the command line say together.
#[derive(Clone, Copy)]
struct Where<'a> {
    /// The files of the packs that are named.
    packs: &'a [String],
    /// The place: the name of one that the tool has, or its file.
    place: Option<&'a str>,
    /// The name of the lines of a source.
    lines: Option<&'a str>,
    /// The host that the line of the file names, `run` or `serve`, where the command
    /// line gives the file of another place for it.
    of: Option<&'a str>,
    /// Whether a script brings its packs to a place that the command line names.
    brought: bool,
    /// Whether the place `serve` keeps: it does where the host is given a folder.
    keeps: bool,
    /// Who names the place: the line of the file, or the person on the command line.
    by: NamedBy,
    /// The files of the place and of the packs, as they are read.
    read: &'a OfHost,
}

/// The place that is named with its packs, or the place `run` where neither is named
/// or the place is named so. The place `serve` has the pack of a source beside its
/// own: the event of a plain source, by its name, or the one pack that is named. The
/// place `run` has the packs of programs beside its own.
fn host_of(
    packs: &[String],
    place: Option<&str>,
    lines: Option<&str>,
    by: NamedBy,
    read: &OfHost,
) -> Result<Host, Unbuilt> {
    host_that(Where {
        packs,
        place,
        lines,
        of: None,
        brought: false,
        keeps: true,
        by,
        read,
    })
}

/// The host that `cotl describe` tells of: that of [`host_of`], but that the place
/// `serve` keeps nothing.
fn described_at(packs: &[String], place: Option<&str>) -> Result<Host, Unbuilt> {
    host_that(Where {
        packs,
        place,
        lines: None,
        of: None,
        brought: false,
        keeps: false,
        by: NamedBy::Person,
        read: &OfHost::default(),
    })
}

/// Whose place the file of a place is, where packs are beside it.
enum Whose {
    /// That of another host, which has these packs and no other.
    Own,
    /// That of `cotl serve`, with the pack of its source.
    Serve,
    /// That of `cotl run`, with the packs of programs.
    Run,
}

/// Tells whose place it is by what the place and the packs say of themselves (RFC
/// 0018, "The tool"). A place that lists packs, each of which is beside it, is of the
/// host that has them, unless each pack beside it has a program: only `cotl run` starts
/// those. `cotl run` keeps nothing, and takes no pack without a program.
/// The error is a pack that the place lists and that no host has.
fn whose(place: &Place, beside: &[Pack]) -> Result<Whose, String> {
    let is_beside = |name: &String| beside.iter().any(|pack| pack.name() == name);
    let of_programs = beside.iter().all(|pack| pack.program().is_some());
    if !of_programs && !place.packs().is_empty() && place.packs().iter().all(is_beside) {
        return Ok(Whose::Own);
    }
    let ours = cotl_run::packs();
    let missing = place
        .packs()
        .iter()
        .find(|name| !is_beside(name) && !ours.iter().any(|pack| pack.name() == name.as_str()));
    if let Some(name) = missing {
        return Err(format!(
            "the place `{}` mounts the pack `{name}`, which was not given",
            place.name()
        ));
    }
    Ok(match beside {
        _ if place.keeps() => Whose::Serve,
        [source] if source.program().is_none() => Whose::Serve,
        _ => Whose::Run,
    })
}

/// Why a place that lists packs was taken for one of `cotl serve`, where that is since some
/// of them are not beside it, and the options that make it the place of another host.
fn why_of_serve(place: &Place, beside: &[Pack]) -> Option<String> {
    // Each of them is of the tool: a host of `cotl serve` has no other, and a place that
    // lists one of nobody was told of before.
    let is_beside = |name: &&String| !beside.iter().any(|pack| pack.name() == name.as_str());
    let wanting: Vec<&String> = place.packs().iter().filter(is_beside).collect();
    let (first, more) = wanting.split_first()?;
    let options: Vec<String> = wanting
        .iter()
        .map(|name| format!("--pack {name}.json"))
        .collect();
    let one = if more.is_empty() { first } else { "NAME" };
    Some(format!(
        ": the place `{}` lists packs that were not given, and with `{}` as well it is read as that of a host of its own (`cotl describe pack {one}` prints such a file)",
        place.name(),
        options.join(" ")
    ))
}

fn of_place(path: &str, why: String) -> Unbuilt {
    Unbuilt::Place {
        path: path.to_owned(),
        why,
        hint: None,
    }
}

/// The file of a place that a host of this tool does not take.
fn not_taken(path: &str, error: &cotl_run::PlaceError) -> Unbuilt {
    Unbuilt::Place {
        path: path.to_owned(),
        why: error.to_string(),
        hint: error.hint(),
    }
}

/// The text of the file of a place.
fn place_text(path: &str, read: &OfHost) -> Result<Rc<str>, Unbuilt> {
    let text = read.text(Role::Place, path);
    text.map_err(|error| of_place(path, error.to_string()))
}

/// A pack that is named, read as its host reads it.
fn pack_at(
    path: &str,
    read: &OfHost,
    made: impl FnOnce(&str) -> Result<Pack, cotl_core::DataError>,
) -> Result<Pack, Unbuilt> {
    let unread = |why: String| Unbuilt::Pack {
        path: path.to_owned(),
        why,
    };
    let text = read
        .text(Role::Pack, path)
        .map_err(|error| unread(error.to_string()))?;
    made(&text).map_err(|error| unread(error.to_string()))
}

/// The host of rules: its place by its name, or the file of a place, with the name of
/// the lines of a source or with its pack, as `cotl serve` has it.
fn host_of_serve(at: Where<'_>) -> Result<Host, Unbuilt> {
    let source = match (at.lines, at.packs) {
        (None, []) => None,
        (Some(name), []) => Some(
            cotl_run::lines_pack(name)
                .map_err(|why| Unbuilt::Other(format!("--lines {name}: {why}")))?,
        ),
        (None, [path]) => Some(pack_at(path, at.read, cotl_run::pack_of_source)?),
        _ => {
            return Err(Unbuilt::Other(format!(
                "the place `{SERVE}` takes one source: the event of --lines, or the one pack of --pack"
            )));
        }
    };
    // A file is read as `cotl serve --state` reads it: whether the host is given
    // a folder to keep in is a matter of its start, and none of the file.
    match at.place {
        Some(path) if path != SERVE => {
            let written = place_text(path, at.read)?;
            cotl_run::host_of_rules_named(Some(&written), source.as_ref(), true, at.by)
                .map_err(|why| not_taken(path, &why))
        }
        _ => cotl_run::host_of_rules(None, source.as_ref(), at.keeps)
            .map_err(|why| Unbuilt::Other(format!("the place `{SERVE}`: {why}"))),
    }
}

/// The host of a script: the place `run`, or the file of one with less, with the packs
/// of programs beside its own, as `cotl run` has it.
fn host_of_run(at: Where<'_>) -> Result<Host, Unbuilt> {
    if at.lines.is_some() {
        return Err(Unbuilt::Other(format!(
            "--lines names the events of a source of `cotl serve`, and the place `{RUN}` takes none"
        )));
    }
    if let (true, Some(path)) = (at.brought, at.packs.first()) {
        return Err(Unbuilt::Pack {
            path: path.clone(),
            why: cotl_run::BROUGHT.to_owned(),
        });
    }
    let mut packs = Vec::with_capacity(at.packs.len());
    for path in at.packs {
        packs.push(pack_at(path, at.read, cotl_run::pack_of_program)?);
    }
    match at.place {
        Some(path) if path != RUN => {
            let written = place_text(path, at.read)?;
            cotl_run::host_named(Some(&written), &packs, at.by).map_err(|why| not_taken(path, &why))
        }
        _ => cotl_run::host_with(None, &packs)
            .map_err(|why| Unbuilt::Other(format!("the place `{RUN}`: {why}"))),
    }
}

/// The host of a file that is read there.
fn host_that(at: Where<'_>) -> Result<Host, Unbuilt> {
    let Where {
        packs,
        place,
        lines,
        of,
        ..
    } = at;
    match place.filter(|place| [RUN, SERVE].contains(place)).or(of) {
        Some(SERVE) => return host_of_serve(at),
        Some(_) => return host_of_run(at),
        None if lines.is_some() => return host_of_serve(at),
        None if place.is_none() && packs.is_empty() => return Ok(cotl_run::host()),
        None => {}
    }
    let mut read = Vec::with_capacity(packs.len());
    for path in packs {
        read.push(pack_at(path, at.read, Pack::from_json)?);
    }
    let place = match place {
        Some(path) => {
            let of_data = |error: cotl_core::DataError| of_place(path, error.to_string());
            let place = Place::from_json(&place_text(path, at.read)?).map_err(of_data)?;
            // A place with no pack named beside it is a place of this tool, as `cotl
            // run --place` takes one: its packs are those of `cotl run`.
            if packs.is_empty() {
                return Host::new(place, cotl_run::packs()).map_err(of_data);
            }
            match whose(&place, &read).map_err(|why| of_place(path, why))? {
                Whose::Serve => {
                    let host = host_of_serve(at)?;
                    return Ok(match why_of_serve(&place, &read) {
                        Some(why) => tools::saying_why_a_source(host, why),
                        None => host,
                    });
                }
                Whose::Run => return host_of_run(at),
                Whose::Own => {}
            }
            place
        }
        None => {
            // A place that takes everything, so that what is found is of the packs alone.
            let names: Vec<String> = read
                .iter()
                .map(|pack| format!("\"{}\"", pack.name()))
                .collect();
            let place = format!(
                "{{\"place\": \"check\", \"level\": 3, \"packs\": [{}], \"keeps\": true}}",
                names.join(", ")
            );
            Place::from_json(&place).map_err(|error| Unbuilt::Other(error.to_string()))?
        }
    };
    Host::new(place, read).map_err(|error| Unbuilt::Other(error.to_string()))
}

/// What a command line says of where the files are read: a place by the name of one
/// that this tool has, or by its file, the packs, and the name of the lines of a source.
fn told_of(packs: &[String], place: Option<&str>, lines: Option<&str>) -> Told {
    let named = |place: &str| {
        if place == RUN || place == SERVE {
            Named::Name(place.to_owned())
        } else {
            Named::File(place.to_owned())
        }
    };
    Told {
        place: place.map(named),
        packs: packs.to_vec(),
        lines: lines.map(str::to_owned),
        // The two hosts of the tool, for whose places the file of another may stand.
        own: &[RUN, SERVE],
    }
}

/// The host of a file that says its place in its first line (RFC 0017, "The language:
/// a file that says its place"): the place of that line, with what the command line
/// says beside it. A file without the line has none of its own, and is read where the
/// command line says. A line that says otherwise than the command line, or that names
/// what this tool cannot take, is a finding of the file, and the file is not read.
fn host_said(
    file: &str,
    source: &str,
    told: &Told,
    read: &OfHost,
) -> Result<Option<Host>, Box<Finding>> {
    host_said_by(file, source, told, read, host_that)
}

/// [`host_said`], with the host built by `build` from where the file is read:
/// [`host_that`], or what stands for it where a host is kept.
fn host_said_by<H>(
    file: &str,
    source: &str,
    told: &Told,
    read: &OfHost,
    build: impl FnOnce(Where<'_>) -> Result<H, Unbuilt>,
) -> Result<Option<H>, Box<Finding>> {
    let Some(said) = cotl_core::said(source) else {
        return Ok(None);
    };
    let both = cotl_run::agreed(Path::new(file), &said, told)?;
    let place = match &both.place {
        Some(Named::Name(name)) if name == RUN || name == SERVE => Some(name.clone()),
        Some(Named::Name(_)) => {
            let finding = cotl_run::no_such_place(&said, "this tool", &[RUN, SERVE]);
            return Err(Box::new(finding));
        }
        // A file that is named as one of the two places are is still a file.
        Some(Named::File(path)) if path == RUN || path == SERVE => Some(format!("./{path}")),
        Some(Named::File(path)) => Some(path.clone()),
        None => None,
    };
    // The host that the line names, also where the command line gives another place.
    let of = match &said.place {
        SaidPlace::Name(part) => [RUN, SERVE].into_iter().find(|of| *of == part.text),
        SaidPlace::File(_) => None,
    };
    if of == Some(RUN) && both.lines.is_some() {
        let message = "a script has no source, and takes no `lines`";
        let part = said.lines.as_ref().unwrap_or(&said.line);
        return Err(Box::new(part.error(Code::NotHere, message)));
    }
    let source_of = both.packs.len() + usize::from(both.lines.is_some());
    if of == Some(SERVE) && source_of > 1 {
        let message = "a host of rules takes one source: the lines of a program, or the one pack that it gives";
        let part = said.lines.as_ref().or(said.packs.last());
        return Err(Box::new(
            part.unwrap_or(&said.line).error(Code::NotHere, message),
        ));
    }
    let at = Where {
        packs: &both.packs,
        place: place.as_deref(),
        lines: both.lines.as_deref(),
        of,
        brought: cotl_run::brings_packs(&said, told),
        keeps: true,
        by: NamedBy::of(told.place.is_some()),
        read,
    };
    match build(at) {
        Ok(host) => Ok(Some(host)),
        // What the line names cannot be taken. The message is the one of a command
        // line that names the same, without the name of the tool, and it stands at
        // the pack that it is about, or at the place.
        Err(unbuilt) => {
            let first = |text: &str| text.lines().next().unwrap_or_default().to_owned();
            let at_place = |message: String| said.place.part().error(Code::NotHere, message);
            let finding = match &unbuilt {
                Unbuilt::Pack { path, why } => {
                    match cotl_run::part_of_pack(Path::new(file), &said, path) {
                        Some(part) => {
                            let why = first(why);
                            let message = format!(
                                "the file `{}` cannot be taken as a pack: {why}",
                                part.text
                            );
                            part.error(Code::NotHere, message)
                        }
                        // A pack that the command line names, and the line of the file does not.
                        None => at_place(first(&format!("{path}: {why}"))),
                    }
                }
                Unbuilt::Place { path, why, hint } => match &said.place {
                    SaidPlace::File(part) => {
                        let why = first(why);
                        let message =
                            format!("the file `{}` cannot be taken as a place: {why}", part.text);
                        let mut finding = part.error(Code::NotHere, message);
                        finding.hint = hint.map(str::to_owned);
                        finding
                    }
                    SaidPlace::Name(_) => at_place(first(&format!("{path}: {why}"))),
                },
                // The packs do not go with the host or with one another: it stands at
                // the first that the line names.
                Unbuilt::Other(why) => match said.packs.first() {
                    Some(part) => part.error(Code::NotHere, first(why)),
                    None => at_place(first(why)),
                },
            };
            Err(Box::new(finding))
        }
    }
}

/// What `--assume NAME=VALUE` gives: the name as it is written, and what stands for it in the
/// record of what is given, as [`tools::read_given`] has it. The value is as a file writes one. A
/// word that is no such value is refused, and is not taken for a text: `True` for
/// `true` would be assumed without a word otherwise. What is said of a word without
/// quotes shows how a text is written inside the quotes of a shell.
fn assumed<'a>(
    words: &mut Words<'a>,
    behind: Option<&'a str>,
) -> Result<(&'a str, (String, Value)), Failed> {
    let word = words.value("--assume", behind, "NAME=VALUE")?;
    let Some((name, written)) = tools::name_and_value(word) else {
        return Err(words.wrong("--assume takes NAME=VALUE"));
    };
    match tools::read_given(name, written) {
        Ok(given) => Ok((name, given)),
        Err(error) if written.contains(['"', '\'']) => {
            Err(words.wrong(format!("--assume {name}: {error}")))
        }
        Err(error) => Err(words.wrong(format!(
            "--assume {name}: {error}: VALUE is written as a file writes a value, and a text \
             stands in quotes, as --assume {name}='\"{written}\"'"
        ))),
    }
}

/// Takes an `--assume` of a command whose runs are worked out: each name once.
fn assumes<'a>(
    words: &mut Words<'a>,
    behind: Option<&'a str>,
    assume: &mut Vec<(String, Value)>,
) -> Result<(), Failed> {
    let (name, given) = assumed(words, behind)?;
    if assume
        .iter()
        .any(|(given, _)| tools::given_name(given) == name)
    {
        return Err(words.wrong(format!("--assume {name} is given twice")));
    }
    assume.push(given);
    Ok(())
}

/// `cotl run [--dry-run [--assume NAME=VALUE]…] [--trace] [--place FILE]
/// [--pack FILE]… [--parallel threads|processes|turns] FILE [WORD …]`: the options stand before the
/// file, and every word after it is the script's. `cotl run --serve` is what the tool
/// starts for `--parallel processes`, and is no command for a person.
fn run(arguments: &[String]) -> Result<ExitCode, Failed> {
    let mut options = Options::default();
    let mut parallel_named = false;
    let (mut dry, mut record, mut replay) = (false, None, None);
    let mut code = None;
    let mut words = Words::new("run", arguments);
    let file = loop {
        match words.word()? {
            Some(Word::Option("--help", _)) => return help(Some("run")),
            Some(Word::Option("--trace", behind)) => {
                words.alone("--trace", behind)?;
                options.trace = true;
            }
            Some(Word::Option("--dry-run", behind)) => {
                words.alone("--dry-run", behind)?;
                dry = true;
            }
            Some(Word::Option("--assume", behind)) => {
                assumes(&mut words, behind, &mut options.assume)?;
            }
            Some(Word::Option("--serve", None)) => {
                return Ok(ExitCode::from(cotl_run::serve_process()));
            }
            Some(Word::Option("--parallel", behind)) => {
                let takes = "threads, processes or turns";
                let named = words.once("--parallel", behind, takes)?;
                let Some(parallel) = Parallel::named(named) else {
                    return Err(words.wrong(format!("--parallel takes {takes}")));
                };
                options.parallel = parallel;
                parallel_named = true;
            }
            Some(Word::Option("--record", behind)) => {
                let path = words.once("--record", behind, "the file of the recording")?;
                record = Some(path.to_owned());
            }
            Some(Word::Option("--replay", behind)) => {
                let path = words.once("--replay", behind, "the file of a recording")?;
                replay = Some(path.to_owned());
            }
            Some(Word::Option("--place", behind)) => {
                let path = words.once("--place", behind, "the file of a place")?;
                options.place = Some(path.to_owned());
            }
            // One pack for each time that the option is given.
            Some(Word::Option("--pack", behind)) => {
                let path = words.value("--pack", behind, "the file of a pack")?;
                options.packs.push(path.to_owned());
            }
            Some(Word::Option(CODE, _)) => {
                code = Some(words.value(CODE, None, "the text of a script")?);
                break CODE;
            }
            Some(Word::Option(name, _)) => {
                return Err(words.wrong(format!(
                    "no option {name} stands before the file: a word for the script \
                     stands after the file"
                )));
            }
            Some(Word::Input) => break INPUT,
            Some(Word::Plain(file)) => break named(file),
            None => return Err(words.wrong("no file is named")),
        }
    };
    if !dry && !options.assume.is_empty() {
        return Err(words.wrong("--assume says what a run with --dry-run assumes"));
    }
    let not_together =
        |one: &str, other: &str| Err(words.wrong(format!("{one} and {other} do not go together")));
    options.mode = match (dry, record, replay) {
        (false, None, None) => RunMode::Run,
        (true, None, None) => RunMode::DryRun,
        (false, Some(path), None) => RunMode::Record(path),
        (false, None, Some(path)) => RunMode::Replay(path),
        (true, Some(_), _) => return not_together("--dry-run", "--record"),
        (true, None, Some(_)) => return not_together("--dry-run", "--replay"),
        (false, Some(_), Some(_)) => return not_together("--record", "--replay"),
    };
    if parallel_named && matches!(options.mode, RunMode::Replay(_)) {
        return Err(words.wrong("--parallel says how uses are done, and --replay does none"));
    }
    if parallel_named
        && matches!(options.mode, RunMode::Record(_))
        && options.parallel != Parallel::Turns
    {
        return Err(words.wrong("the uses of a run with --record take turns"));
    }
    let script: Vec<String> = words.rest().cloned().collect();
    if matches!(options.mode, RunMode::Replay(_)) && !script.is_empty() {
        return Err(Failed::wrong(
            "run",
            "the entry and its arguments are those of the recording: no word stands behind \
             the file",
        ));
    }
    options.text = match (file, code) {
        (INPUT, _) => Some(input_text("run")?),
        (_, code) => code.map(str::to_owned),
    }
    .map(|text| GivenText {
        text,
        from_input: file == INPUT,
    });
    cotl_run::run_and_exit(options, file, &script)
}

/// `cotl serve [--trace] [--place FILE] [--state FOLDER] [--lines NAME | --pack FILE] FILE … [--
/// PROGRAM [ARGUMENT …]]`: an option stands before the files or after them, and
/// before `--`; what follows `--` is the source, a program with its arguments. The
/// reader of the words finds that `--`, so a `--` that is the value of an option is
/// none.
fn serve(arguments: &[String]) -> Result<ExitCode, Failed> {
    let mut options = Serve::default();
    let mut files = Vec::new();
    // The source: the program that stands after `--`, with its arguments.
    let mut source: &[String] = &[];
    let mut words = Words::new("serve", arguments);
    while let Some(word) = words.word()? {
        match word {
            // The first word after `--` is the program, and every word behind it is
            // the program's own.
            _ if words.ended() => {
                source = &arguments[arguments.len() - words.left().len() - 1..];
                break;
            }
            Word::Option("--help", _) => return help(Some("serve")),
            Word::Option("--trace", behind) => {
                words.alone("--trace", behind)?;
                options.trace = true;
            }
            Word::Option("--dry-run", behind) => {
                words.alone("--dry-run", behind)?;
                options.dry = true;
            }
            Word::Option("--record", behind) => {
                let takes = "the file that is to have the recording";
                options.record = Some(words.once("--record", behind, takes)?.to_owned());
            }
            Word::Option("--assume", behind) => {
                assumes(&mut words, behind, &mut options.assume)?;
            }
            Word::Option("--json", behind) => {
                words.alone("--json", behind)?;
                options.json = true;
            }
            Word::Option("--lines", behind) => {
                let takes = "the name of the events of the source";
                options.lines = Some(words.once("--lines", behind, takes)?.to_owned());
            }
            Word::Option("--place", behind) => {
                let path = words.once("--place", behind, "the file of a place")?;
                options.place = Some(path.to_owned());
            }
            Word::Option("--pack", behind) => {
                let takes = "the file of the pack of the source";
                options.pack = Some(words.once("--pack", behind, takes)?.to_owned());
            }
            Word::Option("--state", behind) => {
                let takes = "the folder in which the host keeps";
                options.state = Some(words.once("--state", behind, takes)?.to_owned());
            }
            Word::Option(name, _) => return Err(words.no_option(name)),
            Word::Input => return Err(words.no_input()),
            Word::Plain(file) => files.push(file.to_owned()),
        }
    }
    if words.ended() && source.is_empty() {
        return Err(words.wrong("a program stands after `--`"));
    }
    if files.is_empty() {
        return Err(words.wrong("no file is named"));
    }
    if !options.dry && !options.assume.is_empty() {
        return Err(words.wrong("--assume says what a host with --dry-run assumes"));
    }
    if options.dry && options.record.is_some() {
        return Err(words.wrong(
            "one of --record and --dry-run is given: a host with --dry-run does nothing that could be recorded",
        ));
    }
    Ok(ExitCode::from(cotl_run::serve(&options, &files, source)))
}

/// What `check`, `effects` and `try` take alike: where the files are read, and
/// whether what is printed is lines of JSON.
struct Reading<'j> {
    /// Whether what is printed is lines of JSON. The caller of the command holds it,
    /// for what is said of a use that failed.
    json: &'j Cell<bool>,
    packs: Vec<String>,
    place: Option<String>,
    lines: Option<String>,
    /// The files of the host that the options name, as they are read.
    read: OfHost,
}

impl<'j> Reading<'j> {
    fn new(json: &'j Cell<bool>) -> Self {
        Self {
            json,
            packs: Vec::new(),
            place: None,
            lines: None,
            read: OfHost::default(),
        }
    }

    /// Takes an option that the three commands have alike. `false` for another.
    fn takes<'a>(
        &mut self,
        words: &mut Words<'a>,
        name: &'a str,
        behind: Option<&'a str>,
    ) -> Result<bool, Failed> {
        match name {
            "--json" => {
                words.alone(name, behind)?;
                self.json.set(true);
            }
            "--lines" => {
                let takes = "the name of the events of a source";
                self.lines = Some(words.once(name, behind, takes)?.to_owned());
            }
            // One pack for each time that the option is given.
            "--pack" => {
                let path = words.value(name, behind, "the file of a pack")?;
                self.packs.push(path.to_owned());
            }
            "--place" => {
                let takes = "the file of a place, or `run` or `serve`";
                self.place = Some(words.once(name, behind, takes)?.to_owned());
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The host that the options name.
    fn host(&self) -> Result<Host, Failed> {
        let (place, lines) = (self.place.as_deref(), self.lines.as_deref());
        let by = NamedBy::Person;
        Ok(host_of(&self.packs, place, lines, by, &self.read)?)
    }

    /// The host at which the files are read that say no place of their own. Where each
    /// of them names a host, and the command line gives for the place of that host
    /// the file of one, the options alone do not say whose place it is: what does not
    /// go together is told of each file. A place or a pack that cannot be read is an
    /// error of the command line still.
    fn host_for(&self, sources: &[String]) -> Result<Host, Failed> {
        let is_file = self
            .place
            .as_deref()
            .is_some_and(|place| ![RUN, SERVE].contains(&place));
        let names_host = |source: &String| {
            cotl_core::said(source).is_some_and(|said| match said.place {
                SaidPlace::Name(part) => [RUN, SERVE].contains(&part.text.as_str()),
                SaidPlace::File(_) => false,
            })
        };
        match self.host() {
            Err(_) if is_file && sources.iter().all(names_host) => {
                let path = self.place.as_deref().unwrap_or_default();
                Place::from_json(&place_text(path, &self.read)?)
                    .map_err(|error| of_place(path, error.to_string()))?;
                for path in &self.packs {
                    pack_at(path, &self.read, Pack::from_json)?;
                }
                Ok(cotl_run::host())
            }
            host => host,
        }
    }

    /// What the options say of where the files are read.
    fn told(&self) -> Told {
        told_of(&self.packs, self.place.as_deref(), self.lines.as_deref())
    }
}

/// What `cotl check` and `cotl effects` read: the files that are named, or one text in their
/// place (RFC 0017, "The tool cotl").
#[derive(Default)]
struct Files<'a> {
    /// The files, or [`INPUT`] or [`CODE`] alone.
    named: Vec<&'a str>,
    /// The text of `-e`.
    code: Option<&'a str>,
}

impl<'a> Files<'a> {
    fn file(&mut self, words: &Words<'a>, file: &'a str) -> Result<(), Failed> {
        self.alone(words, false)?;
        self.named.push(named(file));
        Ok(())
    }

    /// A text in the place of the files: the standard input, or the next word.
    fn text(&mut self, words: &mut Words<'a>, of: &'static str) -> Result<(), Failed> {
        self.alone(words, true)?;
        if of == CODE {
            self.code = Some(words.value(CODE, None, "the text of a file")?);
        }
        self.named.push(of);
        Ok(())
    }

    /// The text of each, as `command` reads it.
    fn sources(&self, command: &str) -> Result<Vec<String>, Failed> {
        match (&self.named[..], self.code) {
            ([INPUT], _) => Ok(vec![input_text(command)?]),
            ([CODE], Some(code)) => Ok(vec![code.to_owned()]),
            (files, _) => sources_of(files),
        }
    }

    /// Whether a text stands in the place of the files.
    fn is_text(&self) -> bool {
        matches!(self.named[..], [INPUT | CODE])
    }

    /// A text stands alone: no file is beside it, and no other text.
    fn alone(&self, words: &Words<'a>, text: bool) -> Result<(), Failed> {
        if self.is_text() || text && !self.named.is_empty() {
            return Err(words.wrong(
                "`-` and -e give one text in the place of a file, and nothing stands beside it",
            ));
        }
        Ok(())
    }
}

/// The text of each file, in their order: every file is read before a line is
/// printed and before a file is written, so one that cannot be read ends the command
/// with nothing done.
fn sources_of(files: &[&str]) -> Result<Vec<String>, Failed> {
    let sources = files.iter().map(|file| text_of(file));
    Ok(sources.collect::<Result<Vec<String>, String>>()?)
}

/// Writes a file whole: a new file beside it, with the same permissions, which then
/// takes its name, so that no reader finds half a file. A link is followed. What is no
/// plain file is not written: a pipe or a device has no file beside it to take its name.
fn rewrite(path: &str, text: &str) -> std::io::Result<()> {
    let target = std::fs::canonicalize(path)?;
    let about = std::fs::metadata(&target)?;
    if !about.is_file() {
        return Err(std::io::Error::other(
            "it is no plain file, and is not written",
        ));
    }
    let tail = format!(".fix-{}", std::process::id());
    // The name of a file has 255 bytes at the most, and this one is the file's with
    // more around it.
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let mut kept = name.len().min(254usize.saturating_sub(tail.len()));
    while !name.is_char_boundary(kept) {
        kept -= 1;
    }
    let beside = target.with_file_name(format!(".{}{tail}", &name[..kept]));
    // A file of that name that is there already is somebody else's, and stays.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&beside)?;
    let written = (|| {
        file.set_permissions(about.permissions())?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&beside, &target)
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    written
}

/// What `cotl fmt` says of a text that could not be laid out for a fault of the tool.
fn fault(file: &str) -> String {
    format!(
        "cotl fmt: {file}: what was written anew did not read as the file reads: this is a \
         fault of cotl, and the file is left as it is"
    )
}

/// What `cotl fmt` prints of a text that is left as it is for what it is: the errors
/// of the grammar, as `check` shows them, or that its layout is over the limit of a
/// file. A fault of the tool is no such thing, and is what the tool says of itself.
fn left_as_it_is(file: &str, why: LayoutError) -> Result<Vec<String>, String> {
    match why {
        LayoutError::Refused(errors) => {
            let lines = errors.iter().map(|finding| shown(file, finding));
            Ok(lines.collect())
        }
        LayoutError::TooLong => Ok(vec![format!(
            "{file}: error: the layout of the file is over the limit of {FILE_LIMIT} bytes: \
             its lines stand many levels in"
        )]),
        _ => Err(fault(file)),
    }
}

/// What `cotl fmt` did with one file.
enum Laid {
    /// The file is in the layout.
    Same,
    /// It was written anew; with `--check`, it would be.
    Changed,
    /// It is left as it is, with what is printed of it.
    Left(Vec<String>),
}

fn fmt_file(file: &str, check: bool) -> Result<Laid, String> {
    let source = text_of(file)?;
    match cotl_core::laid_out(&source) {
        Ok(anew) if anew == source => Ok(Laid::Same),
        Ok(_) if check => Ok(Laid::Changed),
        Ok(anew) => {
            rewrite(file, &anew).map_err(|error| format!("cotl: {file}: {error}"))?;
            Ok(Laid::Changed)
        }
        Err(why) => left_as_it_is(file, why).map(Laid::Left),
    }
}

/// The standard output of a command, which goes on when nobody reads what it prints:
/// a reader that has gone away ends what is printed, and nothing else. The files are
/// written all the same, and the status is the one that the command would end with.
struct Printed {
    /// The command, for what is said of an output that cannot be written.
    command: &'static str,
    out: std::io::StdoutLock<'static>,
    /// Why nothing more is printed.
    ended: Option<std::io::ErrorKind>,
}

impl Printed {
    fn new(command: &'static str) -> Self {
        Self {
            command,
            out: std::io::stdout().lock(),
            ended: None,
        }
    }

    fn line(&mut self, line: &str) {
        self.write(format_args!("{line}\n"));
    }

    /// Several lines, each with its end.
    fn lines(&mut self, lines: &str) {
        self.write(format_args!("{lines}"));
    }

    fn write(&mut self, what: std::fmt::Arguments<'_>) {
        if self.ended.is_some() {
            return;
        }
        if let Err(error) = self.out.write_fmt(what) {
            // A reader that has gone away ends the output, and nothing is wrong with
            // that. Anything else is said, on the standard error also where the lines
            // are JSON: the standard output is what cannot be written.
            if error.kind() != std::io::ErrorKind::BrokenPipe {
                let tool = if self.command.is_empty() { "" } else { " " };
                tell(format_args!(
                    "cotl{tool}{}: the standard output: {error}",
                    self.command
                ));
            }
            self.ended = Some(error.kind());
        }
    }

    /// The status of a run that ended with `status` otherwise: the same where a reader
    /// went away, and 2 where the output could not be written.
    fn status(&self, status: u8) -> u8 {
        match self.ended {
            None | Some(std::io::ErrorKind::BrokenPipe) => status,
            Some(_) => USE,
        }
    }
}

/// `cotl fmt [--check] FILE … | -`: each file in the one layout of the language
/// (RFC 0021).
fn fmt(arguments: &[String]) -> Result<ExitCode, Failed> {
    let (mut check, mut input) = (false, false);
    let mut files = Vec::new();
    let mut words = Words::new("fmt", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return help(Some("fmt")),
            Word::Option("--check", behind) => {
                words.alone("--check", behind)?;
                check = true;
            }
            Word::Option(name, _) => return Err(words.no_option(name)),
            Word::Input => input = true,
            Word::Plain(file) => files.push(file),
        }
    }
    if input {
        if !files.is_empty() {
            return Err(words.wrong("`-` is the standard input, and stands for all the files"));
        }
        return Ok(fmt_input(check)?);
    }
    if files.is_empty() {
        return Err(words.wrong("no file is named"));
    }
    let (mut changed, mut left, mut failed) = (0usize, 0usize, 0usize);
    let mut printed = Printed::new("fmt");
    // A file that cannot be read or written, or that shows a fault of the tool, is said
    // at once, and the files after it are still laid out.
    for file in &files {
        match fmt_file(file, check) {
            Ok(Laid::Same) => {}
            Ok(Laid::Changed) if check => {
                changed += 1;
                printed.line(&format!("{file}: not in the layout"));
            }
            Ok(Laid::Changed) => {
                changed += 1;
                printed.line(&format!("{file}: laid out"));
            }
            Ok(Laid::Left(lines)) => {
                left += 1;
                for line in lines {
                    printed.line(&line);
                }
            }
            Err(why) => {
                failed += 1;
                tell(why);
            }
        }
    }
    let count = if files.len() == 1 {
        "1 file".to_owned()
    } else {
        format!("{} files", files.len())
    };
    let what = if check {
        "not in the layout"
    } else {
        "laid out"
    };
    let parts = [(changed, what), (left, "with errors"), (failed, "failed")];
    let parts: Vec<String> = parts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, what)| format!("{count} {what}"))
        .collect();
    if parts.is_empty() {
        printed.line(&format!("ok: {count}"));
    } else {
        printed.line(&format!("{count}: {}", parts.join(", ")));
    }
    // A file that is left for its errors was not laid out: the command could not do
    // what it was asked, as with a file that it cannot read.
    let status = if failed > 0 || left > 0 {
        USE
    } else {
        u8::from(check && changed > 0)
    };
    Ok(ExitCode::from(printed.status(status)))
}

/// The standard input as the text of a file, for a command.
fn input_text(command: &str) -> Result<String, String> {
    let input = std::io::stdin().lock();
    cotl_run::text_within(input, cotl_run::READ).map_err(|error| match error {
        NotRead::Over(most) => {
            format!(
                "cotl {command}: the standard input is over {most} bytes, the most that is read"
            )
        }
        NotRead::NotUtf8 => format!("cotl {command}: the standard input is not UTF-8"),
        error => format!("cotl {command}: the standard input: {error}"),
    })
}

/// `cotl fmt -`: the standard input in the layout, on the standard output. What is
/// said of it goes to the standard error, so that the output is the text or nothing.
fn fmt_input(check: bool) -> Result<ExitCode, String> {
    let source = input_text("fmt")?;
    match cotl_core::laid_out(&source) {
        Ok(anew) if check => {
            if anew == source {
                return Ok(ExitCode::SUCCESS);
            }
            tell("-: not in the layout");
            Ok(ExitCode::from(1))
        }
        Ok(anew) => {
            let mut out = std::io::stdout().lock();
            match out.write_all(anew.as_bytes()).and_then(|()| out.flush()) {
                Ok(()) => Ok(ExitCode::SUCCESS),
                // A reader that has gone away has what it wanted.
                Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
                    Ok(ExitCode::SUCCESS)
                }
                Err(error) => Err(format!("cotl fmt: the standard output: {error}")),
            }
        }
        Err(why) => {
            for line in left_as_it_is("-", why)? {
                tell(line);
            }
            Ok(ExitCode::from(USE))
        }
    }
}

/// A field of a pack that is not read, as a line for its author.
fn not_read_line(path: &str, of: &UnreadField, json: bool) -> String {
    if json {
        let near = of.near.map_or_else(String::new, |near| {
            format!(", \"near\": {}", text_as_json(near))
        });
        return format!(
            "{{\"kind\": \"not_read\", \"file\": {}, \"at\": {}, \"field\": {}{near}}}",
            text_as_json(path),
            text_as_json(&of.at),
            text_as_json(&of.field)
        );
    }
    let near = of.near.map_or_else(String::new, |near| {
        let one = if of.of.starts_with(['a', 'e']) {
            "an"
        } else {
            "a"
        };
        format!("; {one} {} has `{near}`", of.of)
    });
    format!("{path}: {}: `{}` is not read{near}", of.at, of.field)
}

/// `cotl check --pack FILE`, without a file of cotl: what the author of a pack is told
/// of it. Every pack is read before a line is printed.
fn check_packs(reading: &Reading<'_>) -> Result<ExitCode, Failed> {
    // The pack of a program is read as its host reads it. Of any other the author knows
    // whether it goes through JSON.
    let read = |text: &str| {
        let pack = Pack::from_json(text)?;
        if pack.program().is_some() {
            pack.for_wire()?;
        }
        Ok(pack)
    };
    let mut packs = Vec::new();
    for path in &reading.packs {
        packs.push((path, pack_at(path, &reading.read, read)?));
    }
    let json = reading.json.get();
    let (mut unread, mut count, mut unsaid) = (0usize, 0usize, 0usize);
    let mut out = Printed::new("check");
    for (path, pack) in &packs {
        for field in pack.not_read() {
            unread += 1;
            out.line(&not_read_line(path, &field, json));
        }
        for word in pack.not_held() {
            count += 1;
            out.line(&if json {
                format!(
                    "{{\"kind\": \"not_held\", \"file\": {}, \"at\": {}, \"word\": {}}}",
                    text_as_json(path),
                    text_as_json(&word.at),
                    text_as_json(&word.word)
                )
            } else {
                format!("{path}: {}: `{}` is not held", word.at, word.word)
            });
        }
        for name in pack.without_effect() {
            unsaid += 1;
            out.line(&if json {
                format!(
                    "{{\"kind\": \"no_effect\", \"file\": {}, \"name\": {}}}",
                    text_as_json(path),
                    text_as_json(name)
                )
            } else if pack.program().is_some() {
                format!(
                    "{path}: `{name}` has no `effect`: `cotl effects` lists each use of it with \
                     `starts` alone where the host starts the `program` of the pack, and with \
                     `effect unknown` where it does not; `\"effect\": []` says that it does \
                     nothing else outside the file"
                )
            } else {
                format!(
                    "{path}: `{name}` has no `effect`: `cotl effects` lists each use of it with \
                     `effect unknown`, and `\"effect\": []` says that it does nothing outside \
                     the file"
                )
            });
        }
    }
    let read = packs.len();
    if json {
        out.line(&format!(
            "{{\"kind\": \"summary\", \"packs\": {read}, \"not_read\": {unread}, \
             \"not_held\": {count}, \"no_effect\": {unsaid}}}"
        ));
    } else {
        let packs = if read == 1 { "pack" } else { "packs" };
        let fields = match unread {
            0 => None,
            1 => Some("1 field is not read".to_owned()),
            _ => Some(format!("{unread} fields are not read")),
        };
        let words = match count {
            0 => None,
            1 => Some("1 word is not held".to_owned()),
            _ => Some(format!("{count} words are not held")),
        };
        let actions = match unsaid {
            0 => None,
            1 => Some("1 action has no `effect`".to_owned()),
            _ => Some(format!("{unsaid} actions have no `effect`")),
        };
        let told: Vec<String> = [fields, words, actions].into_iter().flatten().collect();
        out.line(&if told.is_empty() {
            format!("ok: {read} {packs}")
        } else {
            format!("{read} {packs}: {}", told.join(", "))
        });
    }
    Ok(ExitCode::from(out.status(0)))
}

/// `cotl check [--json] [--fix] [--place FILE] [--pack FILE]… [--lines NAME] FILE …`
fn check(arguments: &[String], asked: &Cell<bool>) -> Result<ExitCode, Failed> {
    let mut reading = Reading::new(asked);
    let mut fix = false;
    let mut files = Files::default();
    let mut words = Words::new("check", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return help(Some("check")),
            Word::Option("--fix", behind) => {
                words.alone("--fix", behind)?;
                fix = true;
            }
            Word::Option(CODE, _) => files.text(&mut words, CODE)?,
            Word::Option(name, behind) => {
                if !reading.takes(&mut words, name, behind)? {
                    return Err(words.no_option(name));
                }
            }
            Word::Input => files.text(&mut words, INPUT)?,
            Word::Plain(file) => files.file(&words, file)?,
        }
    }
    if fix && files.is_text() {
        return Err(words.wrong("--fix writes into a file, and a text in its place has none"));
    }
    if files.named.is_empty() {
        let of_packs = !(fix || reading.place.is_some() || reading.lines.is_some());
        if of_packs && !reading.packs.is_empty() {
            return check_packs(&reading);
        }
        return Err(words.wrong("no file is named"));
    }
    // A file that is named twice is one file: every file is read before one is
    // written, so the second reading would be of the text before its fixes.
    let mut named = std::collections::HashSet::new();
    files
        .named
        .retain(|file| named.insert(std::fs::canonicalize(file).unwrap_or_else(|_| file.into())));
    let json = reading.json.get();
    let sources = files.sources("check")?;
    let host = reading.host_for(&sources)?;
    let told = reading.told();
    let (mut errors, mut warnings, mut fixed) = (0usize, 0usize, 0usize);
    let mut out = Printed::new("check");
    for (file, mut source) in files.named.iter().copied().zip(sources) {
        let known = known_as(file);
        // A file is read at the place that its first line says, and where it says
        // none, at that of the command line. The place says how long a file may be.
        let at = |host: &Host, source: &str| {
            let found = cotl_core::check_file(&known, source, host, &mut Disk);
            (found, host.place().limits().file)
        };
        let read = |source: &str| match host_said(file, source, &told, &OfHost::default()) {
            Ok(Some(own)) => at(&own, source),
            Ok(None) => at(&host, source),
            Err(finding) => (vec![*finding], u64::MAX),
        };
        // With --fix, the fixes of the errors are put in and the text is read again,
        // until a reading has no error with a fix; the file is written once, after.
        let (found, put_in) = if fix {
            let fixed = tools::fixed_through(&source, read);
            source = fixed.text;
            (fixed.found, fixed.put_in)
        } else {
            (read(&source).0, Vec::new())
        };
        if !put_in.is_empty() {
            rewrite(file, &source).map_err(|error| format!("cotl: {file}: {error}"))?;
        }
        fixed += put_in.len();
        for finding in &put_in {
            let line = if json {
                tools::to_json_fixed(finding, file)
            } else {
                shown_fixed(file, finding)
            };
            out.line(&line);
        }
        for finding in found {
            if finding.is_error() {
                errors += 1;
            } else {
                warnings += 1;
            }
            let line = if json {
                finding.to_json(file)
            } else {
                shown(file, &finding)
            };
            out.line(&line);
        }
    }
    if json {
        // The last line counts the lines before it, and `fixed` where fixes were asked for.
        let put_in = if fix {
            format!(", \"fixed\": {fixed}")
        } else {
            String::new()
        };
        out.line(&format!(
            "{{\"kind\": \"summary\", \"files\": {}, \"errors\": {errors}, \"warnings\": {warnings}{put_in}}}",
            files.named.len()
        ));
    } else {
        let files = if files.named.len() == 1 {
            "1 file".to_owned()
        } else {
            format!("{} files", files.named.len())
        };
        let put_in = if fixed == 0 {
            String::new()
        } else {
            format!(", {fixed} fixed")
        };
        if errors == 0 && warnings == 0 {
            out.line(&format!("ok: {files}{put_in}"));
        } else {
            let count =
                |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
            out.line(&format!(
                "{files}: {}, {}{put_in}",
                count(errors, "error"),
                count(warnings, "warning")
            ));
        }
    }
    Ok(ExitCode::from(out.status(u8::from(errors > 0))))
}

/// A file with the host that it was read with: that of its own place, where its first
/// line says one, and the one that the options tell of otherwise.
fn loaded_at(
    file: &str,
    source: &str,
    told: &Told,
    of_told: &Host,
) -> Result<(Loaded, Host), Vec<Finding>> {
    let known = Disk::known_as(Path::new(file));
    let read = &OfHost::default();
    let own = host_said(file, source, told, read).map_err(|finding| vec![*finding])?;
    let host = own.unwrap_or_else(|| of_told.clone());
    let loaded = cotl_core::load(&known, source, &host, &mut Disk)?;
    Ok((loaded, host))
}

/// Prints the errors of a file that has no list, which stand in its place, and counts
/// them.
fn list_errors(out: &mut Printed, file: &str, findings: &[Finding], json: bool) -> usize {
    let mut errors = 0;
    for finding in findings.iter().filter(|finding| finding.is_error()) {
        errors += 1;
        let line = if json {
            finding.to_json(file)
        } else {
            shown(file, finding)
        };
        out.line(&line);
    }
    errors
}

fn text_as_json(text: &str) -> String {
    as_json(&Value::text(text))
}

fn texts_as_json(texts: &[String]) -> String {
    let texts = texts.iter().map(|text| Value::text(text.as_str()));
    as_json(&Value::list(texts.collect()))
}

/// A use with an effect as `cotl effects --json` writes it: nothing where that is longer than a
/// list may be.
fn use_as_json(listed: &ListedUse, host: &Host, texts: &Texts) -> Option<String> {
    let at = texts.column_at(&listed.effect.file, listed.at);
    let column = &|place: &SourcePlace| texts.column(place);
    json_most(&Value::Record(tools::use_as_record(
        listed, host, at, column,
    )))
}

/// The line of a use with an effect for a person.
struct UseLine<'a> {
    file: &'a str,
    line: i64,
    /// What it does, where its pack says so.
    effect: Option<&'a [String]>,
    /// The use as a file writes it.
    used: &'a str,
    within: &'a str,
    times: Option<i64>,
    is_deferred: bool,
    program: &'a [String],
}

impl fmt::Display for UseLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let effect = self.effect.map(|words| words.join(", "));
        let effect = effect.as_deref().unwrap_or("effect unknown");
        write!(f, "{}:{}: {effect}: ", self.file, self.line)?;
        write!(f, "{}; in {}", self.used, self.within)?;
        if let Some(times) = self.times {
            write!(f, "; at most {times}")?;
        }
        if self.is_deferred {
            f.write_str("; deferred")?;
        }
        if !self.program.is_empty() {
            write!(f, "; program {}", texts_as_json(self.program))?;
        }
        Ok(())
    }
}

fn use_as_text(listed: &ListedUse, host: &Host) -> String {
    let effect = &listed.effect;
    let line = UseLine {
        file: &effect.file,
        line: i64::from(effect.line),
        effect: effect.effect.as_deref(),
        used: &host.use_of(effect),
        within: &effect.within,
        times: effect.times.map(|times| times as i64),
        is_deferred: effect.deferred,
        program: &effect.program,
    };
    line.to_string()
}

/// The object of a list with the sources of what makes an action or a rule fail.
fn fails_line(file: &str, line: i64, within: &str, from: &Value) -> String {
    format!(
        "{{\"kind\": \"fails\", \"file\": {}, \"line\": {line}, \"in\": {}, \"from\": {}}}",
        text_as_json(file),
        text_as_json(within),
        as_json(from),
    )
}

/// The list of one file as it is written, with how many uses it has.
#[derive(Default)]
struct ListOfFile {
    lines: String,
    uses: usize,
}

impl ListOfFile {
    /// Adds a line, where the list is no longer than a list may be with it.
    fn line(&mut self, line: &str) -> Option<()> {
        let fits = self.lines.len() + line.len() < tools::LIST_WRITTEN;
        fits.then(|| {
            self.lines.push_str(line);
            self.lines.push('\n');
        })
    }

    /// Adds what an action or a rule has in the list, as lines for a person.
    fn add(&mut self, action: &Listed, host: &Host) -> Option<()> {
        for listed in &action.uses {
            self.line(&use_as_text(listed, host))?;
            for line in listed.lines() {
                self.line(&format!("  {line}"))?;
            }
        }
        self.uses += action.uses.len();
        Some(())
    }

    /// The same as objects of JSON.
    fn add_json(&mut self, action: &Listed, file: &str, host: &Host, texts: &Texts) -> Option<()> {
        for listed in &action.uses {
            self.line(&use_as_json(listed, host, texts)?)?;
        }
        if !action.uses.is_empty() && !action.fails.is_empty() {
            let from = tools::sources_as_value(&action.fails, &|place| texts.column(place));
            let line = i64::from(action.line);
            self.line(&fails_line(file, line, &action.within, &from))?;
        }
        self.uses += action.uses.len();
        Some(())
    }
}

/// The list of a file as it is written, whole: nothing of it is printed before it is
/// known to be no longer than a list may be. A longer one is an error of that file.
fn list_of(
    file: &str,
    source: &str,
    told: &Told,
    of_told: (&Host, &OfHost),
    json: bool,
) -> Result<ListOfFile, Vec<Finding>> {
    let one = |finding: Box<Finding>| vec![*finding];
    let mut texts = Texts::of(file, source);
    let read = OfHost::default();
    let own = host_said(file, source, told, &read).map_err(one)?;
    let (host, read) = match own {
        Some(host) => (host, &read),
        None => (of_told.0.clone(), of_told.1),
    };
    let known = texts.known().to_owned();
    let loaded = cotl_core::load(&known, source, &host, &mut texts)?;
    texts.of_host(read);
    let all = loaded.listed(&host, file).map_err(one)?;
    let mut list = ListOfFile::default();
    if json {
        for line in texts.lines() {
            // The uses behind these lines are held to the bound with them.
            list.lines.push_str(&line);
            list.lines.push('\n');
        }
    }
    for action in &all {
        let added = if json {
            list.add_json(action, file, &host, &texts)
        } else {
            list.add(action, &host)
        };
        added.ok_or_else(|| one(action.passes()))?;
    }
    Ok(list)
}

/// `cotl effects [--json] [--since LIST] [--place FILE] [--pack FILE]… [--lines NAME]
/// FILE …`: lists each use of a name that has an effect with what it comes from, or what
/// differs from a list that was kept, and uses nothing.
fn effects(arguments: &[String], asked: &Cell<bool>) -> Result<ExitCode, Failed> {
    let mut reading = Reading::new(asked);
    let mut files = Files::default();
    let mut since = None;
    let mut words = Words::new("effects", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return help(Some("effects")),
            Word::Option("--since", behind) => {
                let takes = "the file of a list, as `cotl effects --json` printed it";
                since = Some(words.once("--since", behind, takes)?);
            }
            Word::Option(CODE, _) => files.text(&mut words, CODE)?,
            Word::Option(name, behind) => {
                if !reading.takes(&mut words, name, behind)? {
                    return Err(words.no_option(name));
                }
            }
            Word::Input => files.text(&mut words, INPUT)?,
            Word::Plain(file) => files.file(&words, file)?,
        }
    }
    if files.named.is_empty() {
        return Err(words.wrong("no file is named"));
    }
    if since.is_some() && files.named.len() > 1 {
        return Err(words.wrong("--since compares one file with its list, and more are named"));
    }
    let json = reading.json.get();
    let kept = match since {
        Some(path) => Some((path, kept_list(path)?)),
        None => None,
    };
    let sources = files.sources("effects")?;
    let of_told = reading.host_for(&sources)?;
    let told = reading.told();
    let of_told = (&of_told, &reading.read);
    let mut out = Printed::new("effects");
    // What the last line of JSON counts: the uses that are listed, and the errors of
    // the files that have no list.
    let (mut listed, mut errors) = (0usize, 0usize);
    let mut status = 0;
    for (file, source) in files.named.iter().copied().zip(&sources) {
        let list = match list_of(file, source, &told, of_told, json || kept.is_some()) {
            Ok(list) => list,
            Err(findings) => {
                errors += list_errors(&mut out, file, &findings, json);
                status = USE;
                continue;
            }
        };
        if let Some((path, kept)) = &kept {
            let now = format!("{}{}\n", list.lines, effects_summary(1, list.uses, 0));
            let answer = since::compare(kept, &now, json).map_err(|unread| match unread {
                Unread::Kept(why) => format!(
                    "cotl effects: {path}: this is no list that `cotl effects --json` printed \
                     of one file: {why}"
                ),
                Unread::Now(why) => {
                    format!("cotl effects: {file}: its list cannot be compared: {why}")
                }
            })?;
            out.lines(&answer.lines);
            return Ok(ExitCode::from(out.status(u8::from(!answer.is_same))));
        }
        listed += list.uses;
        out.lines(&list.lines);
    }
    if json {
        out.line(&effects_summary(files.named.len(), listed, errors));
    }
    Ok(ExitCode::from(out.status(status)))
}

/// The last line of `cotl effects --json`.
fn effects_summary(files: usize, uses: usize, errors: usize) -> String {
    format!(
        "{{\"kind\": \"summary\", \"files\": {files}, \"effects\": {uses}, \"errors\": {errors}}}"
    )
}

/// The text of a list that was kept.
fn kept_list(path: &str) -> Result<String, String> {
    let read = std::fs::File::open(path)
        .map_err(NotRead::from)
        .and_then(|file| cotl_run::text_within(file, since::LIST_READ));
    read.map_err(|error| format!("cotl: {path}: {error}"))
}

/// A value as JSON writes it, on one line: nothing where that takes more than the
/// tool writes of one value.
fn json_most(value: &Value) -> Option<String> {
    // The line is the tool's, and no text of a file: it may be as long as the tool
    // writes, and the writing ends there.
    let mut limits = Limits::default();
    limits.text = cotl_run::WRITTEN as u64;
    value.to_json_marked(&Ahead(0), limits).ok()
}

/// What the object of a failure says of it: its code, its message, who gave it, and what
/// it is about.
fn failure_fields(failure: &Failure) -> String {
    let text = |text: &str| as_json(&Value::text(text));
    let mut fields = format!(
        "\"code\": {}, \"message\": {}, \"by\": \"{}\"",
        text(failure.code.as_str()),
        text(&failure.message),
        failure.by
    );
    if let Some(about) = &failure.about {
        let _ = write!(fields, ", \"about\": {}", about.to_json());
    }
    fields
}

/// A value that the text of a file wrote, as JSON writes it.
fn as_json(value: &Value) -> String {
    json_most(value).unwrap_or_else(|| "null".to_owned())
}

/// What `cotl try` says of a value that it does not write.
fn too_long() -> String {
    format!(
        "cotl try: a value that takes more than {} MiB to write is not written",
        cotl_run::WRITTEN >> 20
    )
}

/// What `cotl try` works out: what stands on a line, or the action of a name.
enum Which {
    Line(u32),
    Action(String),
}

/// `cotl try [--json] [--place FILE] [--pack FILE]… [--lines NAME] [--event JSON]
/// [--assume NAME=VALUE]… FILE:LINE | FILE:ACTION`: works the rule or the action on that
/// line, or the action of that name, out with what is assumed, and uses nothing.
fn tried(arguments: &[String], asked: &Cell<bool>) -> Result<ExitCode, Failed> {
    let mut reading = Reading::new(asked);
    let mut targets = Vec::new();
    let mut events = None;
    let mut given = Record::default();
    // Whether the event came as JSON, which has no times.
    let mut as_json_given = false;
    // The names that were given a value: each once.
    let mut named: Vec<&str> = Vec::new();
    let mut words = Words::new("try", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return help(Some("try")),
            Word::Option("--assume", behind) => {
                let (name, (said, value)) = assumed(&mut words, behind)?;
                if named.contains(&name) {
                    return Err(words.wrong(format!("--assume {name} is given twice")));
                }
                named.push(name);
                given.set(said.as_str().into(), value);
            }
            Word::Option("--event", behind) => {
                let written = words.once("--event", behind, "the event, an object of JSON")?;
                if named.contains(&"event") {
                    return Err(words.wrong("the event is given by --event and by --assume"));
                }
                named.push("event");
                given.set("event".into(), Value::Record(event_of(written)?));
                as_json_given = true;
            }
            Word::Option("--events", behind) => {
                events = Some(words.once("--events", behind, "a file of events, one on a line")?);
            }
            Word::Option(name, behind) => {
                if !reading.takes(&mut words, name, behind)? {
                    return Err(words.no_option(name));
                }
            }
            Word::Input => return Err(words.no_input()),
            Word::Plain(word) => targets.push(word),
        }
    }
    if let Some(events) = events {
        if as_json_given {
            return Err(words.wrong("--event is one event, and --events a file of them"));
        }
        return play::played(&reading, &words, events, &targets, &given);
    }
    if targets.len() > 1 {
        return Err(words.wrong("one FILE:LINE or FILE:ACTION at a time"));
    }
    let target = targets.first().copied();
    // No name of an action begins with a digit, so a line and a name are apart.
    let which_of = |target: &str| {
        let (file, which) = target.rsplit_once(':')?;
        let begins = |first: char| first.is_ascii_alphabetic() || first == '_';
        let goes_on = |one: char| one.is_ascii_alphanumeric() || one == '_';
        let which = if which.starts_with(begins) && which.chars().all(goes_on) {
            Which::Action(which.to_owned())
        } else {
            Which::Line(which.parse().ok()?)
        };
        Some((file.to_owned(), which))
    };
    let Some((file, which)) = target.and_then(which_of) else {
        return Err(words.wrong(
            "takes FILE:LINE, the line of a rule or of an action, or FILE:ACTION, the name of one",
        ));
    };
    let json = reading.json.get();
    let source = text_of(&file)?;
    let of_told = reading.host_for(std::slice::from_ref(&source))?;
    let told = reading.told();
    let known = Disk::known_as(Path::new(&file));
    let mut out = Printed::new("try");
    // The file's own place, where its first line says one. What is worked out has a
    // limit of units and of calls at every place.
    let own =
        host_said(&file, &source, &told, &OfHost::default()).map_err(|finding| vec![*finding]);
    let loaded = own.and_then(|own| {
        let host = own.unwrap_or(of_told);
        let limits = (host.place().units(), host.place().calls());
        let host = host.worked_out();
        let loaded = cotl_core::load(&known, &source, &host, &mut Disk)?;
        Ok((loaded, host, limits))
    });
    let (loaded, host, limits) = match loaded {
        Ok(loaded) => loaded,
        Err(findings) => {
            for finding in findings.iter().filter(|finding| finding.is_error()) {
                let line = if json {
                    finding.to_json(&file)
                } else {
                    shown(&file, finding)
                };
                out.line(&line);
            }
            if json {
                let errors = findings.iter().filter(|finding| finding.is_error());
                out.line(&format!(
                    "{{\"kind\": \"summary\", \"errors\": {}}}",
                    errors.count()
                ));
            }
            return Ok(ExitCode::from(out.status(USE)));
        }
    };
    Assumed::read(&given, &host).map_err(|why| words.wrong(format!("--assume: {why}")))?;
    let tried = match &which {
        Which::Line(line) => {
            if let Some(message) = tools::no_event_on(&loaded, *line, &given) {
                return Err(words.wrong(message));
            }
            // JSON has no times and no bytes: a text is one where the pack says so.
            if as_json_given {
                let of = tools::event_on(&loaded, *line, &given);
                let of = of.and_then(|name| host.event_named(name));
                if let (Some(of), Some(Value::Record(event))) = (of, given.get_str("event")) {
                    let event = of.read_wire(event.clone()).map_err(|failure| {
                        words.wrong(format!("cotl try: --event: {}", failure.message))
                    })?;
                    given.set("event".into(), Value::Record(event));
                }
            }
            let tried = tools::try_action(&loaded, *line, &given, &source, &host, &Ahead(0));
            tried.ok_or_else(|| {
                format!("cotl try: no rule and no action stands on line {line} of {file}")
            })
        }
        Which::Action(name) => {
            let tried = tools::try_named(&loaded, name, &given, &host, &Ahead(0));
            tried.ok_or_else(|| {
                let near = nearest_line(&Nearest::new().to(name, tools::own_actions(&loaded)));
                format!("cotl try: no action of {file} is named `{name}`{near}")
            })
        }
    };
    let tried = tried.map_err(Failed::Other)?;
    // The script by the name that the person wrote, and a file that it uses by its
    // whole path.
    let told = |name: &str| {
        if name == known {
            file.clone()
        } else {
            name.to_owned()
        }
    };
    let text = |text: &str| as_json(&Value::text(text));
    // Of a rule, whether it would be set off: a condition that fails does not hold. One that
    // came to a use for which nothing is assumed says neither.
    let is_known = |set_off: &&Fallible<bool>| set_off.is_ok() || tried.missed.is_none();
    if let Some(set_off) = tried.set_off.as_ref().filter(is_known) {
        let line = match (set_off, json) {
            (Ok(holds), true) => format!(
                "{{\"kind\": \"rule\", \"rule\": {}, \"set_off\": {holds}}}",
                text(&tried.action)
            ),
            (Err(failure), true) => format!(
                "{{\"kind\": \"rule\", \"rule\": {}, \"set_off\": false, {}}}",
                text(&tried.action),
                failure_fields(failure)
            ),
            (Ok(true), false) => format!("{}: set off", tried.action),
            (Ok(false), false) => format!("{}: not set off", tried.action),
            (Err(failure), false) => format!(
                "{}: not set off: its condition fails with {}: {}",
                tried.action,
                failure.code.as_str(),
                failure.message
            ),
        };
        out.line(&line);
        // Its condition, and what that read: what decided it.
        if let Some(condition) = &tried.condition {
            let units = host.place().units();
            for line in condition_said(condition, matches!(set_off, Ok(true)), units, json)? {
                out.line(&line);
            }
        }
        if !matches!(set_off, Ok(true)) {
            // A rule that is not set off makes no call.
            if json {
                out.line(&format!(
                    "{{\"kind\": \"summary\", \"rule\": {}, \"calls\": 0, \"units\": 0}}",
                    text(&tried.action)
                ));
            }
            return Ok(ExitCode::from(out.status(1)));
        }
    }
    for call in &tried.calls {
        let line = if json {
            let with = json_most(&Value::Record(call.args.clone())).ok_or_else(too_long)?;
            format!(
                "{{\"kind\": \"call\", \"do\": {}, \"with\": {with}, \"file\": {}, \"line\": {}{}}}",
                text(&call.action),
                text(&told(&call.at.file)),
                call.at.line,
                if call.deferred {
                    ", \"deferred\": true"
                } else {
                    ""
                }
            )
        } else {
            let written = host.written_most(&call.action, &call.args, cotl_run::WRITTEN);
            format!(
                "{}:{}: {}",
                told(&call.at.file),
                call.at.line,
                written.ok_or_else(too_long)?
            )
        };
        out.line(&line);
    }
    // The trial ended at a use for which nothing is assumed: what came before it is said.
    if let Some(missed) = &tried.missed {
        let at = missed.at.as_ref();
        let at = at.map_or(file.clone(), |at| format!("{}:{}", told(&at.file), at.line));
        return Err(Failed::Other(format!(
            "{at}: not_assumed: {}",
            missed.message
        )));
    }
    // What the run would keep: each kept value of the file that it set, as it then is.
    for (name, value) in &tried.kept {
        let line = if json {
            let value = json_most(value).ok_or_else(too_long)?;
            format!(
                "{{\"kind\": \"keeps\", \"name\": {}, \"value\": {value}}}",
                text(name)
            )
        } else {
            let mut written = format!("keeps {name} = ");
            if !tools::ops::write_most(value, &mut written, cotl_run::WRITTEN) {
                return Err(too_long().into());
            }
            written
        };
        out.line(&line);
    }
    let (last, status) = match &tried.ended {
        Ok(value) if json => {
            let value = json_most(value).ok_or_else(too_long)?;
            (format!("{{\"kind\": \"gives\", \"value\": {value}}}"), 0)
        }
        Ok(value) => {
            let mut written = "gives ".to_owned();
            if !tools::ops::write_most(value, &mut written, cotl_run::WRITTEN) {
                return Err(too_long().into());
            }
            (written, 0)
        }
        Err(failure) => {
            let at = failure.at.as_ref().map(|at| (told(&at.file), at.line));
            let line = if json {
                let at = at.map_or(String::new(), |(file, line)| {
                    format!(", \"file\": {}, \"line\": {line}", text(&file))
                });
                format!("{{\"kind\": \"failure\", {}{at}}}", failure_fields(failure))
            } else {
                let at = at.map_or(String::new(), |(file, line)| format!("{file}:{line}: "));
                format!("{at}{failure}")
            };
            (line, 1)
        }
    };
    out.line(&last);
    if json {
        // What was tried, under the name of what it is.
        let what = match tried.set_off {
            Some(_) => "rule",
            None => "action",
        };
        // Of a rule, the modifiers that would have waited, each with its time as a
        // file writes it.
        let mut waits = String::new();
        for (name, time) in [("held", tried.held), ("every", tried.every)] {
            if let Some(time) = time {
                let mut written = String::new();
                tools::ops::write(&Value::Duration(time), &mut written);
                let _ = write!(waits, ", \"{name}\": {}", text(&written));
            }
        }
        out.line(&format!(
            "{{\"kind\": \"summary\", \"{what}\": {}, \"calls\": {}, \"units\": {}{waits}}}",
            text(&tried.action),
            tried.calls.len(),
            tried.spent.units
        ));
    } else {
        out.line(&format!("used {}", spent_of(tried.spent, limits)));
    }
    // The status of a rule says whether it would be set off, however its run ends.
    let status = if tried.set_off.is_some() { 0 } else { status };
    Ok(ExitCode::from(out.status(status)))
}

/// What a run counted, each number beside the limit that its place has for it: a place may
/// have none, and then a trial has one of its own, which says nothing of the place.
fn spent_of(spent: Spent, (units, calls): (Option<u64>, Option<u64>)) -> String {
    let units = counted_of(spent.units, units, "unit");
    format!("{units}, {}", counted_of(spent.calls, calls, "call"))
}

/// One of those numbers, with the name of what it counts.
fn counted_of(count: u64, most: Option<u64>, name: &str) -> String {
    let said = grouped(count);
    match most {
        Some(most) => format!("{said} of {} {name}s", grouped(most)),
        None if count == 1 => format!("{said} {name}"),
        None => format!("{said} {name}s"),
    }
}

/// A number with a comma before each three of its digits.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut said = String::new();
    for (at, digit) in digits.char_indices() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            said.push(',');
        }
        said.push(digit);
    }
    said
}

/// The lines of a rule's condition in a trial: the condition as its file writes it,
/// and each fact and each kept value that it read, with what that was.
fn condition_said(
    condition: &cotl_core::Condition,
    holds: bool,
    units: Option<u64>,
    json: bool,
) -> Result<Vec<String>, String> {
    let text = |text: &str| as_json(&Value::text(text));
    if json {
        let mut line = format!(
            "{{\"kind\": \"value\", \"when\": {}, \"holds\": {holds}, \"read\": {{",
            text(&condition.said)
        );
        for (at, (name, value)) in condition.read.iter().enumerate() {
            let value = json_most(value).ok_or_else(too_long)?;
            let comma = if at == 0 { "" } else { ", " };
            let _ = write!(line, "{comma}{}: {value}", text(name));
        }
        line.push('}');
        if condition.more > 0 {
            let _ = write!(line, ", \"more\": {}", condition.more);
        }
        let _ = write!(line, ", \"units\": {}}}", condition.spent.units);
        return Ok(vec![line]);
    }
    let mut lines = vec![format!("when {}", condition.said)];
    for (name, value) in &condition.read {
        let mut written = format!("read {name} = ");
        if !tools::ops::write_most(value, &mut written, cotl_run::WRITTEN) {
            return Err(too_long());
        }
        lines.push(written);
    }
    if condition.more > 0 {
        lines.push(format!("read {} more", condition.more));
    }
    let used = counted_of(condition.spent.units, units, "unit");
    lines.push(format!("used {used}"));
    Ok(lines)
}

/// The event of `--event`: an object of JSON, as the record `event` of a rule.
fn event_of(written: &str) -> Result<Record, Failed> {
    match Value::from_json(written, Limits::default()) {
        Ok(Value::Record(event)) => Ok(event),
        Ok(_) => Err(Failed::wrong("try", "--event takes an object of JSON")),
        Err(failure) => Err(Failed::wrong(
            "try",
            format!("--event: {}", failure.message),
        )),
    }
}

/// The first words of `cotl describe` that name no file.
const DESCRIBED: [&str; 6] = ["function", "place", "pack", "fact", "action", "event"];

/// Where the text of a place says what is not of the place.
const OF_LANGUAGE: &str = "    beside these: the steps of the language, as `wait 5s`, `retry`, `each` and `defer`, and its functions: see `cotl guide language`";

/// What other languages have as a function, and this one writes as a form of its own.
const FORMS: [(&str, &str); 7] = [
    ("first", "first x in xs where x > 1"),
    ("any", "any x in xs where x > 1"),
    ("all", "all x in xs where x > 1"),
    ("count", "count x in xs where x > 1"),
    ("starts", "t starts \"ab\""),
    ("ends", "t ends \".rs\""),
    ("matches", "t matches re\"^a\""),
];

/// `cotl describe [--json] [function [NAME]]`,
/// `cotl describe [--json] place [NAME | --place FILE] [--pack FILE]…`,
/// `cotl describe pack NAME`,
/// `cotl describe [--json] fact|action|event [NAME] [--place FILE] [--pack FILE]…`, and
/// `cotl describe [--json] [--place FILE] [--pack FILE]… [--lines NAME] FILE …`
fn describe(arguments: &[String], asked: &Cell<bool>) -> Result<ExitCode, Failed> {
    let mut reading = Reading::new(asked);
    let mut named = Vec::new();
    let mut words = Words::new("describe", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return help(Some("describe")),
            Word::Option(name, behind) => {
                if !reading.takes(&mut words, name, behind)? {
                    return Err(words.no_option(name));
                }
            }
            Word::Input => return Err(words.no_input()),
            Word::Plain(word) => named.push(word),
        }
    }
    // Six words say what is described, and any other first word is a file.
    if named.first().is_some_and(|word| !DESCRIBED.contains(word)) {
        return describe_files(&named, &reading);
    }
    if reading.lines.is_some() {
        return Err(words.wrong("--lines says how a file is read, and no file is named"));
    }
    let json = reading.json.get();
    let packs = reading.packs;
    let mut place = reading.place.as_deref();
    let kind = match named.first() {
        Some(&"fact") => Some(Entry::Fact),
        Some(&"action") => Some(Entry::Action),
        Some(&"event") => Some(Entry::Event),
        _ => None,
    };
    if let Some(kind) = kind {
        let name = match named[1..] {
            [] => None,
            [name] => Some(name),
            _ => return Err(words.wrong(format!("one {} at a time", kind.as_str()))),
        };
        let host = described_at(&packs, place)?;
        return entries(&host, kind, name, json);
    }
    if let ["place", name @ ..] = named.as_slice() {
        match (name, place) {
            ([], _) => {}
            ([name @ (RUN | SERVE)], None) => place = Some(name),
            ([_], Some(_)) => {
                return Err(words.wrong("the place is given by its name and by --place"));
            }
            ([name], None) => {
                return Err(Failed::Other(format!(
                    "cotl: no place is named `{name}`{}",
                    nearest_line(&[RUN, SERVE])
                )));
            }
            _ => return Err(words.wrong("one place at a time")),
        }
        let host = described_at(&packs, place)?;
        if !json {
            // The place says what the host gives. That `wait` is no action of it does
            // not mean that a script cannot wait.
            let mut lines = host.described();
            let head = lines.iter().position(String::is_empty);
            lines.insert(head.unwrap_or(lines.len()), OF_LANGUAGE.to_owned());
            return printed(lines);
        }
        // The last line counts what the place mounts, by what it is.
        let mut lines = host.described_json();
        let count = |kind: &str| {
            let head = format!("{{\"kind\": \"{kind}\"");
            lines.iter().filter(|line| line.starts_with(&head)).count()
        };
        let summary = format!(
            "{{\"kind\": \"summary\", \"facts\": {}, \"actions\": {}, \"events\": {}}}",
            count("fact"),
            count("action"),
            count("event")
        );
        lines.push(summary);
        return printed(lines);
    }
    if place.is_some() || !packs.is_empty() {
        return Err(words.wrong(
            "--place and --pack name a place, and go with `place`, `fact`, `action`, `event` or a file",
        ));
    }
    if let ["pack", name @ ..] = named.as_slice() {
        return match name {
            [] => Err(words.wrong(format!("name one pack: {}", names_of_packs()))),
            [name] => pack_as_file(name),
            _ => Err(words.wrong("one pack at a time")),
        };
    }
    let (version, functions): (bool, Vec<&Function>) = match named.as_slice() {
        [] => (true, FUNCTIONS.iter().collect()),
        ["function"] => (false, FUNCTIONS.iter().collect()),
        ["function", name] => match tools::function_named(name) {
            Some(function) => (false, vec![function]),
            None => {
                let near = match FORMS.iter().find(|(word, _)| word == name) {
                    Some((_, form)) => {
                        format!(
                            "\n    it is a form of the language, `{form}`: see `cotl guide language`"
                        )
                    }
                    None => nearest_line(&tools::functions_near(name)),
                };
                return Err(Failed::Other(format!(
                    "cotl: no function is named `{name}`{near}"
                )));
            }
        },
        _ => return Err(words.wrong("one function at a time")),
    };
    let mut lines = Vec::new();
    if version && json {
        lines.push(format!(
            "{{\"kind\": \"cotl\", \"version\": \"{VERSION}\", \"language\": {LANGUAGE}}}"
        ));
    } else if version {
        lines.push(format!("cotl, version {LANGUAGE} of the language\n"));
    }
    let count = functions.len();
    for function in functions {
        lines.push(if json {
            function.to_json()
        } else {
            function.described()
        });
    }
    if json {
        lines.push(format!("{{\"kind\": \"summary\", \"functions\": {count}}}"));
    }
    printed(lines)
}

/// The packs of the tool, each as the text that it is read from.
const PACKS: [(&str, &str); 9] = [
    ("clock", cotl_std::CLOCK),
    ("env", cotl_std::ENV),
    ("file", cotl_std::FILE),
    ("files", cotl_run::FILES),
    ("proc", cotl_run::PROC),
    ("out", cotl_run::OUT),
    ("script", cotl_run::SCRIPT),
    ("ask", cotl_run::ASK),
    ("http", cotl_run::HTTP),
];

fn names_of_packs() -> String {
    PACKS.map(|(name, _)| format!("`{name}`")).join(", ")
}

/// Prints a pack of the tool as the file that `--pack` reads, and nothing beside it, so
/// that the output is that file.
fn pack_as_file(name: &str) -> Result<ExitCode, Failed> {
    let Some((_, text)) = PACKS.iter().find(|(of, _)| *of == name) else {
        return Err(Failed::Other(format!(
            "cotl: no pack of this tool is named `{name}`\n    the packs: {}",
            names_of_packs()
        )));
    };
    printed(vec![text.trim_end().to_owned()])
}

/// What each file gives to a file that uses it. Nothing of a file is computed.
fn describe_files(files: &[&str], reading: &Reading<'_>) -> Result<ExitCode, Failed> {
    let json = reading.json.get();
    // A word that was meant as one of the six is no file, as a rule.
    let sources = sources_of(files).map_err(|failed| match failed {
        Failed::Other(message) if !Path::new(files[0]).exists() => {
            let near = Nearest::new().to(files[0], DESCRIBED);
            let near = nearest_line(near.get(..1).unwrap_or_default());
            Failed::Other(format!("{message}{near}"))
        }
        failed => failed,
    })?;
    let of_told = reading.host_for(&sources)?;
    let told = reading.told();
    let mut out = Printed::new("describe");
    let mut counts = [0usize; 4];
    let (mut errors, mut status, mut first) = (0usize, 0, true);
    for (file, source) in files.iter().copied().zip(&sources) {
        let (loaded, host) = match loaded_at(file, source, &told, &of_told) {
            Ok(loaded) => loaded,
            Err(findings) => {
                errors += list_errors(&mut out, file, &findings, json);
                status = USE;
                continue;
            }
        };
        let names = tools::public(&loaded, source, &host);
        if names.is_empty() && !json {
            out.line(&format!(
                "{file}: no action, no function, no record and no `let` that another file may use"
            ));
        }
        for name in &names {
            let of_kind = match name.kind {
                PublicKind::Action => 0,
                PublicKind::Function => 1,
                PublicKind::Record => 2,
                _ => 3,
            };
            counts[of_kind] += 1;
            if json {
                out.line(&public_json(file, name));
                continue;
            }
            // An empty line stands between two names.
            if !std::mem::take(&mut first) {
                out.line("");
            }
            // A declared record gives what its fields say, each on a line of its own.
            let gives = match name.gives() {
                Some(gives) if gives != "none" && name.kind != PublicKind::Record => {
                    format!(" gives {gives}")
                }
                _ => String::new(),
            };
            out.line(&format!("{file}:{}: {}{gives}", name.line, name.head()));
            for line in &name.description {
                out.line(format!("    {line}").trim_end());
            }
            if name.kind == PublicKind::Record {
                for field in &name.params {
                    out.line(&format!("  {}", field.head()));
                    for line in &field.description {
                        out.line(format!("    {line}").trim_end());
                    }
                }
            }
        }
    }
    if json {
        let [actions, functions, records, lets] = counts;
        out.line(&format!(
            "{{\"kind\": \"summary\", \"files\": {}, \"actions\": {actions}, \"functions\": {functions}, \"records\": {records}, \"lets\": {lets}, \"errors\": {errors}}}",
            files.len()
        ));
    }
    Ok(ExitCode::from(out.status(status)))
}

/// A public name of a file as one line of JSON.
fn public_json(file: &str, name: &PublicName) -> String {
    let text = |text: &str| as_json(&Value::text(text));
    let mut line = format!(
        "{{\"kind\": \"{}\", \"file\": {}, \"line\": {}, \"name\": {}",
        name.kind.as_str(),
        text(file),
        name.line,
        text(&name.name)
    );
    let of = match name.kind {
        PublicKind::Action | PublicKind::Function => Some("params"),
        PublicKind::Record => Some("fields"),
        _ => None,
    };
    if let Some(of) = of {
        let params: Vec<String> = name
            .params
            .iter()
            .map(|param| {
                let mut written = format!(
                    "{{\"name\": {}, \"optional\": {}",
                    text(&param.name),
                    param.default.is_some()
                );
                if let Some(kind) = &param.kind {
                    let _ = write!(written, ", \"type\": {}", text(&kind.written()));
                }
                if let Some(default) = &param.default {
                    let _ = write!(written, ", \"default\": {}", text(default));
                }
                if name.kind == PublicKind::Record {
                    let description = param.description.join("\n");
                    let _ = write!(written, ", \"description\": {}", text(&description));
                }
                written + "}"
            })
            .collect();
        let _ = write!(line, ", \"{of}\": [{}]", params.join(", "));
    }
    if !name.one_of.is_empty() {
        let names: Vec<String> = name.one_of.iter().map(|name| text(name)).collect();
        let _ = write!(line, ", \"one_of\": [{}]", names.join(", "));
    }
    if let Some(of) = &name.list_of {
        let _ = write!(line, ", \"list_of\": {}", text(&of.written()));
    }
    if name.kind != PublicKind::Record
        && let Some(gives) = name.gives()
    {
        let _ = write!(line, ", \"gives\": {}", text(&gives));
    }
    if matches!(name.kind, PublicKind::Action | PublicKind::Record) {
        let schema = name.schema.as_deref().unwrap_or("null");
        let _ = write!(line, ", \"schema\": {schema}");
    }
    let _ = write!(
        line,
        ", \"description\": {}}}",
        text(&name.description.join("\n"))
    );
    line
}

/// The entries of one kind of a place, or the one of a name.
fn entries(host: &Host, kind: Entry, name: Option<&str>, json: bool) -> Result<ExitCode, Failed> {
    let what = kind.as_str();
    if let Some(name) = name
        && host.told(kind, name).is_none()
    {
        let of_kind = host.names().into_iter().filter(|(of, _)| *of == kind);
        let near = Nearest::new().to(name, of_kind.map(|(_, name)| name));
        // It may be there as something else.
        let others = [Entry::Fact, Entry::Action, Entry::Event];
        let other = others.iter().find(|of| host.told(**of, name).is_some());
        let hint = if let Some(other) = other {
            format!(
                "\n    it is there: `cotl describe {} {name}`",
                other.as_str()
            )
        } else if tools::function_named(name).is_some() {
            format!("\n    it is a function: `cotl describe function {name}`")
        } else {
            nearest_line(&near)
        };
        return Err(Failed::Other(format!(
            "cotl: the place `{}` has no {what} `{name}`{hint}",
            host.place().name()
        )));
    }
    if json {
        let mut lines = tools::told_json(host, kind, name);
        let count = lines.len();
        lines.push(format!("{{\"kind\": \"summary\", \"{what}s\": {count}}}"));
        return printed(lines);
    }
    if let Some(name) = name {
        return printed(host.told(kind, name).unwrap_or_default());
    }
    let mut lines = Vec::new();
    for (_, name) in host.names().into_iter().filter(|(of, _)| *of == kind) {
        if !lines.is_empty() {
            lines.push(String::new());
        }
        lines.extend(host.told(kind, name).unwrap_or_default());
    }
    if lines.is_empty() {
        lines.push(format!("the place `{}` has no {what}", host.place().name()));
    }
    printed(lines)
}

/// `cotl guide [TOPIC]`: one page of the guide, or all of them with an empty line
/// between two.
fn guide(arguments: &[String]) -> Result<ExitCode, Failed> {
    let mut topics = Vec::new();
    let mut words = Words::new("guide", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return help(Some("guide")),
            Word::Option(name, _) => return Err(words.no_option(name)),
            Word::Input => return Err(words.no_input()),
            Word::Plain(topic) => topics.push(topic),
        }
    }
    let pages: Vec<&str> = match topics.as_slice() {
        [] => GUIDE.iter().map(|(_, page)| *page).collect(),
        [topic] => match GUIDE.iter().find(|(name, _)| name == topic) {
            Some((_, page)) => vec![*page],
            None => {
                let names: Vec<&str> = GUIDE.iter().map(|(name, _)| *name).collect();
                return Err(Failed::Other(format!(
                    "cotl guide: no topic is named `{topic}`\n    the topics: {}",
                    names.join(", ")
                )));
            }
        },
        _ => return Err(words.wrong("one topic at a time")),
    };
    printed(vec![
        pages
            .iter()
            .map(|page| page.trim_end())
            .collect::<Vec<_>>()
            .join("\n\n"),
    ])
}

/// Prints lines on the standard output. A reader that has gone away ends the output,
/// and nothing is wrong with that; an output that cannot be written is said.
fn printed(lines: Vec<String>) -> Result<ExitCode, Failed> {
    let mut out = Printed::new("");
    for line in lines {
        out.line(&line);
    }
    Ok(ExitCode::from(out.status(0)))
}
