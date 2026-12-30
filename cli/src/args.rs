//! The words of a command line, which every command of the tool reads in one way.
//!
//! - An option is a word that begins with `--`. Its value stands behind `=` in the same
//!   word, or is the next word, whatever that word begins with: a word that was taken
//!   as a value is nothing else. So a script's own words are read (RFC 0018, "The
//!   command line"), and so the options of `cotty` are.
//! - `-h` is `--help`. No other word of one dash and more is taken, and none is a
//!   file: an option that was written wrongly ends the command before it reads or
//!   writes anything. A file of such a name is written `./-name`.
//! - `--` ends the options: every word after it is a plain word, whatever it begins
//!   with. A `--` that is the value of an option ends nothing.
//! - `-` alone is the standard input, which a command reads or refuses.
//!
//! A command reads all its words before it reads a file, so a word that it does not
//! take leaves every file as it is.

use std::fmt::Display;

/// Why a command did not do what it was asked. The tool ends with the status 2.
#[derive(Debug)]
pub(crate) enum Failed {
    /// A wrong use of a command, by the command's name: the lines of its use follow
    /// what is said. Without a name, the lines of every command do.
    Use(&'static str, String),
    /// Anything else, said as it stands: a file that cannot be read, words that do
    /// not go together, a name that nothing has, and what the tool cannot write.
    Other(String),
}

impl Failed {
    /// A wrong use of `command`.
    pub(crate) fn wrong(command: &'static str, why: impl Display) -> Self {
        Self::Use(command, why.to_string())
    }

    /// What is said of it on one line, with the name of the tool before it.
    pub(crate) fn sentence(&self) -> String {
        match self {
            Self::Use("", why) => format!("cotl: {why}"),
            Self::Use(command, why) => format!("cotl {command}: {why}"),
            Self::Other(said) => said.clone(),
        }
    }

    /// The code of the line of JSON that says it.
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::Use(..) => "bad_arguments",
            Self::Other(_) => "failed",
        }
    }
}

impl From<String> for Failed {
    fn from(said: String) -> Self {
        Self::Other(said)
    }
}

/// The commands to which a text may be given in the place of a file.
const TAKES_TEXT: [&str; 3] = ["run", "check", "effects"];

/// A word of a command line.
pub(crate) enum Word<'a> {
    /// An option by its name, with the two dashes before it, and the value that stands
    /// behind `=` in the same word.
    Option(&'a str, Option<&'a str>),
    /// A word that is no option: a file, or what else the command takes.
    Plain(&'a str),
    /// `-`, the standard input.
    Input,
}

/// The words of one command, as they are read.
pub(crate) struct Words<'a> {
    command: &'static str,
    words: std::slice::Iter<'a, String>,
    /// Whether `--` was read: every word is plain then.
    plain: bool,
    /// The options that take one value and were given one.
    given: Vec<&'a str>,
}

impl<'a> Words<'a> {
    pub(crate) fn new(command: &'static str, words: &'a [String]) -> Self {
        Self {
            command,
            words: words.iter(),
            plain: false,
            given: Vec::new(),
        }
    }

    /// The next word, and nothing at the end. `--` itself is no word.
    pub(crate) fn word(&mut self) -> Result<Option<Word<'a>>, Failed> {
        loop {
            let Some(word) = self.words.next() else {
                return Ok(None);
            };
            let word = word.as_str();
            if self.plain {
                return Ok(Some(Word::Plain(word)));
            }
            if word == "--" {
                self.plain = true;
                continue;
            }
            if let Some(named) = word.strip_prefix("--") {
                return match named.split_once('=') {
                    // `--help` is the same in every command, and takes no value.
                    Some(("help", _)) => Err(self.wrong("--help takes no value")),
                    Some((name, value)) => {
                        Ok(Some(Word::Option(&word[..2 + name.len()], Some(value))))
                    }
                    None => Ok(Some(Word::Option(word, None))),
                };
            }
            return match word {
                "-" => Ok(Some(Word::Input)),
                // The text of a file, in the commands that take one.
                "-e" if TAKES_TEXT.contains(&self.command) => Ok(Some(Word::Option(word, None))),
                "-h" => Ok(Some(Word::Option("--help", None))),
                _ if word.starts_with('-') => Err(self.wrong(format!(
                    "no option is named {word}: a file of that name is written ./{word}"
                ))),
                _ => Ok(Some(Word::Plain(word))),
            };
        }
    }

    /// The value of the option that was read last: what stands behind `=`, or the
    /// next word, whatever it begins with. `takes` says what the value is.
    pub(crate) fn value(
        &mut self,
        name: &str,
        behind: Option<&'a str>,
        takes: &str,
    ) -> Result<&'a str, Failed> {
        if let Some(value) = behind {
            return Ok(value);
        }
        match self.words.next() {
            Some(next) => Ok(next),
            None => Err(self.wrong(format!("{name} takes {takes}"))),
        }
    }

    /// The value of an option that is given once at the most.
    pub(crate) fn once(
        &mut self,
        name: &'a str,
        behind: Option<&'a str>,
        takes: &str,
    ) -> Result<&'a str, Failed> {
        if self.given.contains(&name) {
            return Err(self.wrong(format!("{name} is given twice")));
        }
        self.given.push(name);
        self.value(name, behind, takes)
    }

    /// An option that takes no value has none behind `=`.
    pub(crate) fn alone(&self, name: &str, behind: Option<&str>) -> Result<(), Failed> {
        match behind {
            None => Ok(()),
            Some(_) => Err(self.wrong(format!("{name} takes no value"))),
        }
    }

    /// The words that were not read yet, as they stand.
    pub(crate) fn rest(self) -> impl Iterator<Item = &'a String> {
        self.words
    }

    /// Whether `--` was read: every word after it is plain.
    pub(crate) fn ended(&self) -> bool {
        self.plain
    }

    /// The words that were not read yet, without reading them.
    pub(crate) fn left(&self) -> &'a [String] {
        self.words.as_slice()
    }

    /// A wrong use of the command.
    pub(crate) fn wrong(&self, why: impl Display) -> Failed {
        Failed::wrong(self.command, why)
    }

    /// What is said of an option that the command does not have.
    pub(crate) fn no_option(&self, name: &str) -> Failed {
        self.wrong(format!("no option is named {name}"))
    }

    /// What is said of `-` by a command that does not read the standard input.
    pub(crate) fn no_input(&self) -> Failed {
        self.wrong("`-` is the standard input, which the command does not read: a file of that name is written ./-")
    }
}

#[cfg(test)]
mod tests {
    use super::{Failed, Word, Words};

    fn words(written: &[&str]) -> Vec<String> {
        written.iter().map(|word| (*word).to_owned()).collect()
    }

    /// Each word as the reader gives it, on one line.
    fn read(written: &[&str]) -> Result<Vec<String>, String> {
        let written = words(written);
        let mut words = Words::new("check", &written);
        let mut read = Vec::new();
        loop {
            match words.word().map_err(|failed| failed.sentence())? {
                Some(Word::Option(name, Some(value))) => read.push(format!("{name} = {value}")),
                Some(Word::Option(name, None)) => read.push(name.to_owned()),
                Some(Word::Plain(word)) => read.push(format!("plain {word}")),
                Some(Word::Input) => read.push("input".to_owned()),
                None => return Ok(read),
            }
        }
    }

    #[test]
    fn an_option_has_two_dashes_and_may_have_its_value_behind_an_equals_sign() {
        assert_eq!(
            read(&["--json", "a.cotl", "--place=run", "--assume=n=1", "--x="]).unwrap(),
            [
                "--json",
                "plain a.cotl",
                "--place = run",
                "--assume = n=1",
                "--x = "
            ]
        );
    }

    #[test]
    fn a_word_of_one_dash_is_no_file() {
        assert_eq!(read(&["-h"]).unwrap(), ["--help"]);
        assert_eq!(read(&["-"]).unwrap(), ["input"]);
        for word in ["-c", "-check", "-V", "-1"] {
            let said = read(&["a.cotl", word]).unwrap_err();
            assert_eq!(
                said,
                format!(
                    "cotl check: no option is named {word}: a file of that name is written ./{word}"
                )
            );
        }
    }

    #[test]
    fn every_word_after_two_dashes_is_plain() {
        assert_eq!(
            read(&["--json", "--", "-c", "--fix", "-", "--"]).unwrap(),
            ["--json", "plain -c", "plain --fix", "plain -", "plain --"]
        );
    }

    #[test]
    fn a_value_is_the_next_word_whatever_it_begins_with() {
        let written = words(&[
            "--place", "run", "--lines", "--json", "--pack", "--", "--pack",
        ]);
        let mut words = Words::new("check", &written);
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        assert_eq!(words.once(name, behind, "a place").unwrap(), "run");
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        // A word that was taken as a value is no option, and no `--`.
        assert_eq!(words.once(name, behind, "a name").unwrap(), "--json");
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        assert_eq!(
            words.value(name, behind, "the file of a pack").unwrap(),
            "--"
        );
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        let said = words.value(name, behind, "the file of a pack").unwrap_err();
        assert_eq!(
            said.sentence(),
            "cotl check: --pack takes the file of a pack"
        );
        assert_eq!(said.code(), "bad_arguments");
    }

    #[test]
    fn a_value_stands_behind_an_equals_sign_too_and_some_options_are_given_once() {
        let written = words(&["--place=-odd", "--place=run", "--json=yes"]);
        let mut words = Words::new("check", &written);
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        assert_eq!(words.once(name, behind, "a place").unwrap(), "-odd");
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        let twice = words.once(name, behind, "a place").unwrap_err();
        assert_eq!(twice.sentence(), "cotl check: --place is given twice");
        let Ok(Some(Word::Option(name, behind))) = words.word() else {
            panic!("an option");
        };
        let said = words.alone(name, behind).unwrap_err();
        assert_eq!(said.sentence(), "cotl check: --json takes no value");
    }

    #[test]
    fn what_failed_says_its_code() {
        let wrong = Failed::wrong("", "no command is named `chek`");
        assert_eq!(wrong.sentence(), "cotl: no command is named `chek`");
        assert_eq!(wrong.code(), "bad_arguments");
        let other = Failed::from("cotl: a.cotl: gone".to_owned());
        assert_eq!(other.sentence(), "cotl: a.cotl: gone");
        assert_eq!(other.code(), "failed");
    }
}
