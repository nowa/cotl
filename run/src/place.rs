//! Where a file is read: what its line says, held against what its reader was told
//! (RFC 0017, "The language: a file that says its place").
//!
//! A reader is told a place, packs and the name of the lines of a source on its
//! command line, and a file may say the same three in its first line. What one of the
//! two says and the other leaves out holds. Where both speak they say the same, or the
//! file is not read: neither wins over the other. Only the own place of a reader, which
//! a line names by its name, gives way to another: to the file of a place that a person
//! names on the command line.

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use cotl_core::{Code, DataError, Finding, Part, Place, Said, SaidPlace};

/// The name by which a line names the place of `cotl run`.
pub const OF_RUN: &str = "run";
/// The name by which a line names the place of `cotl serve`.
pub const OF_SERVE: &str = "serve";

/// A place as it is named: by its name, or by the path of its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Named {
    /// A place that the reader has by this name.
    Name(String),
    /// The file of a place.
    File(String),
}

/// What a reader was told of where its files are read, and what a file and its reader
/// say of it together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    /// The place.
    pub place: Option<Named>,
    /// The files of the packs that are mounted beside what the place has.
    pub packs: Vec<String>,
    /// The name of the events that the lines of a source are.
    pub lines: Option<String>,
    /// The names of the reader's own places, where the file of `place` is one that a
    /// person gave it on the command line: a line that names one of these goes with
    /// that file, which has no more than the reader lets it have.
    pub own: &'static [&'static str],
}

impl Told {
    /// Whether nothing was told.
    pub fn is_nothing(&self) -> bool {
        self.place.is_none() && self.packs.is_empty() && self.lines.is_none()
    }
}

/// Who names the file of a place. The limits protect the machine of the person who runs a
/// file, so that person may raise them, and the file may not (RFC 0018, "The place").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NamedBy {
    /// The first line of the file that is read: no number of `limits` is higher than that of
    /// the place of the host.
    #[default]
    File,
    /// The person, on the command line: the numbers of `limits` may be higher.
    Person,
}

impl NamedBy {
    /// Who named the file, where the command line may have: the person, where it did, also
    /// where the line of a file names the same.
    #[must_use]
    pub fn of(command_line: bool) -> Self {
        if command_line {
            Self::Person
        } else {
            Self::File
        }
    }

    /// The widest place that a host takes beside this one.
    pub(crate) fn widest(self, widest: Place, place: &Place) -> Place {
        match self {
            Self::File => widest,
            Self::Person => cotl_core::tools::with_limits_of(widest, place),
        }
    }
}

/// Why a place that is written is none that a host of this crate reads a file at.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PlaceError {
    /// The text is no place, or the place does not go with the packs of the host.
    /// The error says of itself where in the data that is.
    Data(DataError),
    /// The place has more than the place `run`: each thing that it has more, in a
    /// few words.
    MoreThanRun(Vec<String>),
    /// The place has more than a place of `cotl serve` may have: each such thing,
    /// in a few words.
    MoreThanServe(Vec<String>),
    /// The place keeps, and that is all that it has more: the host was given no
    /// folder to keep in.
    Keeps,
}

impl PlaceError {
    /// What the person who runs the file can do about it, where there is something: a limit
    /// that the line of a file may not raise is raised by the command line.
    #[must_use]
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::MoreThanRun(more) | Self::MoreThanServe(more) => more
                .iter()
                .any(|each| each.starts_with("`limits."))
                .then_some("`--place FILE` on the command line may raise `limits`, and the line of a file may not"),
            Self::Data(_) | Self::Keeps => None,
        }
    }
}

impl fmt::Display for PlaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Data(error) => error.fmt(f),
            Self::MoreThanRun(more) => {
                write!(
                    f,
                    "the place has more than the place `run`: {}",
                    more.join("; ")
                )
            }
            Self::MoreThanServe(more) => write!(
                f,
                "the place has more than the place `serve` may have: {}",
                more.join("; ")
            ),
            Self::Keeps => f.write_str(
                "the place keeps, and `cotl serve` keeps where it is given a folder: --state FOLDER",
            ),
        }
    }
}

impl Error for PlaceError {
    /// What the error of the data has under it: that error itself is what this one
    /// says, and is not said twice.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Data(error) => error.source(),
            Self::MoreThanRun(_) | Self::MoreThanServe(_) | Self::Keeps => None,
        }
    }
}

impl From<DataError> for PlaceError {
    fn from(error: DataError) -> Self {
        Self::Data(error)
    }
}

/// What the line of a file and the reader of the file say together. The paths of the
/// line are taken from the folder of the file, and two paths say the same where they
/// lead to the same file. Where the two say otherwise, the finding stands at the part
/// of the line that does.
pub fn agreed(file: &Path, said: &Said, told: &Told) -> Result<Told, Box<Finding>> {
    let from_folder = |part: &Part| from_folder_of(file, part);
    let named = match &said.place {
        SaidPlace::Name(part) => Named::Name(part.text.clone()),
        SaidPlace::File(part) => Named::File(from_folder(part)),
    };
    let written = |named: &Named, part: Option<&Part>| match (named, part) {
        (Named::Name(name), _) => format!("the place `{name}`"),
        // The line's own path is shown as the file writes it.
        (Named::File(_), Some(part)) => format!("the place of `{}`", part.text),
        (Named::File(path), None) => format!("the place of `{path}`"),
    };
    let place = match &told.place {
        None => named,
        Some(other) => {
            let same = match (&named, other) {
                (Named::Name(one), Named::Name(other)) => one == other,
                (Named::File(one), Named::File(other)) => same_file(one, other),
                // The own place of the reader, for which a person gives another.
                (Named::Name(one), Named::File(_)) => told.own.contains(&one.as_str()),
                _ => false,
            };
            if !same {
                let part = said.place.part();
                return Err(otherwise(
                    part,
                    format!(
                        "the file says {}, and it is read at {}",
                        written(&named, Some(part)),
                        written(other, None)
                    ),
                ));
            }
            other.clone()
        }
    };
    let packs: Vec<String> = said.packs.iter().map(from_folder).collect();
    let packs = match (packs.is_empty(), told.packs.is_empty()) {
        (_, true) => packs,
        (true, false) => told.packs.clone(),
        (false, false) => {
            for (part, path) in said.packs.iter().zip(&packs) {
                if !told.packs.iter().any(|other| same_file(path, other)) {
                    return Err(otherwise(
                        part,
                        format!(
                            "the file names the pack of `{}`, and it is read with {}",
                            part.text,
                            listed(&told.packs)
                        ),
                    ));
                }
            }
            if let Some(more) = told
                .packs
                .iter()
                .find(|other| !packs.iter().any(|path| same_file(path, other)))
            {
                return Err(otherwise(
                    &said.packs[0],
                    format!(
                        "the file is read with the pack of `{more}`, which its line does not name beside its own"
                    ),
                ));
            }
            told.packs.clone()
        }
    };
    let lines = match (&said.lines, &told.lines) {
        (Some(part), Some(other)) if part.text != *other => {
            return Err(otherwise(
                part,
                format!(
                    "the file says that the lines of its source are `{}`, and it is read with `{other}`",
                    part.text
                ),
            ));
        }
        (Some(part), _) => Some(part.text.clone()),
        (None, other) => other.clone(),
    };
    Ok(Told {
        place: Some(place),
        packs,
        lines,
        // A place that a line names by a file is that line's, and narrows no other.
        own: if told.place.is_some() { told.own } else { &[] },
    })
}

/// The path of a file that the line of another names, from the folder of that one.
/// Where a link leads to the file, its folder is the one that it lies in, as for a
/// file that it uses: a script that is called by a link in a folder of `PATH` finds
/// what lies beside it.
fn from_folder_of(file: &Path, part: &Part) -> String {
    let real = file.is_symlink().then(|| std::fs::canonicalize(file).ok());
    let file = real.flatten().unwrap_or_else(|| PathBuf::from(file));
    let folder = file.parent().unwrap_or(Path::new(""));
    folder.join(&part.text).to_string_lossy().into_owned()
}

/// The part of the line of a file that names a pack, by the path of the pack as
/// [`agreed`] gives it: none where the line does not name it.
pub fn part_of_pack<'s>(file: &Path, said: &'s Said, path: &str) -> Option<&'s Part> {
    let mut parts = said.packs.iter();
    parts.find(|part| same_file(&from_folder_of(file, part), path))
}

/// Whether a script brings its packs to a place that a person gave with `--place`,
/// and no `--pack` names them. The place is how the person lets the script do less,
/// and a pack starts a program: there the person names it.
pub fn brings_packs(said: &Said, told: &Told) -> bool {
    matches!(told.place, Some(Named::File(_))) && told.packs.is_empty() && !said.packs.is_empty()
}

/// Why such a pack is not taken, for the message of a finding.
pub const BROUGHT: &str = "with `--place` a script takes the packs of `--pack` alone";

/// The finding of a line that says otherwise than its reader.
fn otherwise(part: &Part, message: String) -> Box<Finding> {
    let mut finding = part.error(Code::NotHere, message);
    finding.hint = Some(
        "the line and the reader say the same, or one of the two leaves it out: neither wins over the other"
            .to_owned(),
    );
    Box::new(finding)
}

/// The packs that a reader was told, for a message.
fn listed(packs: &[String]) -> String {
    let names: Vec<String> = packs.iter().map(|path| format!("`{path}`")).collect();
    match names.as_slice() {
        [one] => format!("the pack of {one}"),
        _ => format!("the packs of {}", names.join(", ")),
    }
}

/// Whether two paths lead to the same file. Where one of them leads to none, they are
/// the same where they are written the same.
fn same_file(one: &str, other: &str) -> bool {
    match (std::fs::canonicalize(one), std::fs::canonicalize(other)) {
        (Ok(one), Ok(other)) => one == other,
        _ => Path::new(one) == Path::new(other),
    }
}

/// The finding of a line that names a place which the reader does not have by that
/// name, with the names that it has.
pub fn no_such_place(said: &Said, reader: &str, has: &[&str]) -> Finding {
    let part = said.place.part();
    let mut finding = part.error(
        Code::NotHere,
        format!("{reader} has no place `{}`", part.text),
    );
    finding.nearest = has.iter().map(|name| (*name).to_owned()).collect();
    finding.hint = Some(
        "`place NAME` names a place that the reader has, and `place \"FILE\"` the file of one"
            .to_owned(),
    );
    finding
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(line: &str) -> Said {
        cotl_core::said(line).expect("a line")
    }

    fn told(place: Option<Named>, packs: &[&str], lines: Option<&str>) -> Told {
        Told {
            place,
            packs: packs.iter().map(|path| (*path).to_owned()).collect(),
            lines: lines.map(str::to_owned),
            own: &[],
        }
    }

    #[test]
    fn an_error_of_a_place_says_each_thing_that_the_place_has_more() {
        let more = || vec!["it keeps".to_owned(), "it mounts `proc.run`".to_owned()];
        assert_eq!(
            PlaceError::MoreThanRun(more()).to_string(),
            "the place has more than the place `run`: it keeps; it mounts `proc.run`"
        );
        assert_eq!(
            PlaceError::MoreThanServe(more()).to_string(),
            "the place has more than the place `serve` may have: it keeps; it mounts `proc.run`"
        );
        assert_eq!(
            PlaceError::Keeps.to_string(),
            "the place keeps, and `cotl serve` keeps where it is given a folder: --state FOLDER"
        );
        // A limit is the one thing of these that the command line may raise.
        for more_than in [PlaceError::MoreThanRun, PlaceError::MoreThanServe] {
            assert_eq!(more_than(more()).hint(), None);
            let limits = vec!["it keeps".to_owned(), "`limits.list` 3, past 2".to_owned()];
            assert!(more_than(limits).hint().is_some());
        }
        assert_eq!(PlaceError::Keeps.hint(), None);
    }

    #[test]
    fn what_one_says_and_the_other_leaves_out_holds() {
        let file = Path::new("rules/day.cotl");
        // The line alone: its paths are taken from the folder of the file.
        let both = agreed(
            file,
            &said("place serve pack \"day.json\""),
            &Told::default(),
        )
        .expect("nothing says otherwise");
        assert_eq!(
            both,
            told(Some(Named::Name("serve".into())), &["rules/day.json"], None)
        );
        let both = agreed(
            file,
            &said("place \"../narrow.json\" lines job"),
            &Told::default(),
        )
        .expect("nothing says otherwise");
        assert_eq!(
            both,
            told(
                Some(Named::File("rules/../narrow.json".into())),
                &[],
                Some("job")
            )
        );
        // The reader adds what the line leaves out, and says the same where both speak.
        let reader = told(Some(Named::Name("serve".into())), &["rules/day.json"], None);
        let both = agreed(file, &said("place serve"), &reader).expect("the same");
        assert_eq!(both, reader);
        let both = agreed(file, &said("place serve pack \"day.json\""), &reader).expect("the same");
        assert_eq!(both, reader);
        let reader = told(None, &[], Some("job"));
        let both = agreed(file, &said("place serve lines job"), &reader).expect("the same");
        assert_eq!(
            both,
            told(Some(Named::Name("serve".into())), &[], Some("job"))
        );
    }

    #[test]
    fn a_line_that_says_otherwise_is_not_here_at_its_part() {
        let file = Path::new("day.cotl");
        let line = "place serve pack \"day.json\" lines job";
        let wrong = |reader: &Told| {
            let finding = agreed(file, &said(line), reader).expect_err("it says otherwise");
            assert_eq!(finding.code, Code::NotHere);
            assert!(finding.is_error() && finding.hint.is_some());
            let (start, end) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
            (line[start..end].to_owned(), finding.message)
        };
        let (at, message) = wrong(&told(Some(Named::Name("run".into())), &[], None));
        assert_eq!(at, "serve");
        assert_eq!(
            message,
            "the file says the place `serve`, and it is read at the place `run`"
        );
        let (at, message) = wrong(&told(Some(Named::File("narrow.json".into())), &[], None));
        assert_eq!(at, "serve");
        assert_eq!(
            message,
            "the file says the place `serve`, and it is read at the place of `narrow.json`"
        );
        let (at, message) = wrong(&told(None, &["other.json"], None));
        assert_eq!(at, "\"day.json\"");
        assert_eq!(
            message,
            "the file names the pack of `day.json`, and it is read with the pack of `other.json`"
        );
        let (at, message) = wrong(&told(None, &["day.json", "more.json"], None));
        assert_eq!(at, "\"day.json\"");
        assert_eq!(
            message,
            "the file is read with the pack of `more.json`, which its line does not name beside its own"
        );
        let (at, message) = wrong(&told(None, &[], Some("beat")));
        assert_eq!(at, "job");
        assert_eq!(
            message,
            "the file says that the lines of its source are `job`, and it is read with `beat`"
        );
        // The file of a place against a name, and against another file.
        let line = "place \"narrow.json\"";
        let finding = agreed(
            file,
            &said(line),
            &told(Some(Named::Name("run".into())), &[], None),
        )
        .expect_err("it says otherwise");
        assert_eq!(
            finding.message,
            "the file says the place of `narrow.json`, and it is read at the place `run`"
        );
        let finding = agreed(
            file,
            &said(line),
            &told(Some(Named::File("wide.json".into())), &[], None),
        )
        .expect_err("it says otherwise");
        assert_eq!(
            finding.message,
            "the file says the place of `narrow.json`, and it is read at the place of `wide.json`"
        );
    }

    #[test]
    fn two_paths_that_lead_to_one_file_say_the_same() {
        let folder = std::env::temp_dir().join(format!("cotl-place-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("rules")).expect("a folder");
        std::fs::write(folder.join("day.json"), "{}").expect("a file");
        let file = folder.join("rules/day.cotl");
        let pack = folder.join("day.json").to_string_lossy().into_owned();
        let reader = told(None, &[&pack], None);
        let both = agreed(&file, &said("place serve pack \"../day.json\""), &reader)
            .expect("one file by two paths");
        assert_eq!(both.packs, [pack]);
        let finding = agreed(&file, &said("place serve pack \"day.json\""), &reader)
            .expect_err("another file");
        assert_eq!(finding.code, Code::NotHere);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_name_that_the_reader_has_no_place_for_is_told_with_those_it_has() {
        let line = said("place sevre");
        let finding = no_such_place(&line, "this tool", &["run", "serve"]);
        assert_eq!(finding.code, Code::NotHere);
        assert_eq!(finding.message, "this tool has no place `sevre`");
        assert_eq!(finding.nearest, ["run", "serve"]);
    }
}
