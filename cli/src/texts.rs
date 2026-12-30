//! The files that the list of a file is made from (RFC 0017, "The tool"): the file
//! itself, those that it uses, and those of its place and of its packs. Each is read
//! once, so what a list says of a text is said of the one that it was made from.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use cotl_core::tools::sha256;
use cotl_core::{Files, SourcePlace, UseError, Used};
use cotl_run::{Disk, NotRead, path_from};

use crate::text_as_json;

/// What a file is to the one that is listed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Role {
    /// It is that file, which the command line names.
    Named,
    /// That file uses it, itself or through another.
    Used,
    /// It is the file of the place.
    Place,
    /// It is the file of a pack.
    Pack,
}

impl Role {
    const ALL: [Self; 4] = [Self::Named, Self::Used, Self::Place, Self::Pack];

    const fn name(self) -> &'static str {
        match self {
            Self::Named => "named",
            Self::Used => "used",
            Self::Place => "place",
            Self::Pack => "pack",
        }
    }

    /// The role of that name.
    pub(crate) fn of_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|role| role.name() == name)
    }
}

/// What stands in the place of a file whose text is given: `-` where it is read from the
/// standard input, and `-e` where it is a word of the command line.
pub(crate) const INPUT: &str = "-";
pub(crate) const CODE: &str = "-e";

/// A file that is named by one of the two, as only a word behind `--` can: by a path, so that
/// what is told of it is told of no text.
pub(crate) fn named(file: &str) -> &str {
    match file {
        INPUT => "./-",
        CODE => "./-e",
        _ => file,
    }
}

/// The name under which a file is known, or a text that is given in its place.
pub(crate) fn known_as(file: &str) -> String {
    if matches!(file, INPUT | CODE) {
        Disk::known_without_file()
    } else {
        Disk::known_as(Path::new(file))
    }
}

/// The files of a place and of packs, as they were read for one host. Where the host
/// asks for a file again, it has the text that was read first.
#[derive(Debug, Default)]
pub(crate) struct OfHost(RefCell<Vec<(Role, String, Rc<str>)>>);

impl OfHost {
    /// The text of a file of a place or of a pack.
    pub(crate) fn text(&self, role: Role, path: &str) -> Result<Rc<str>, NotRead> {
        let mut read = self.0.borrow_mut();
        if let Some((_, _, text)) = read.iter().find(|(of, at, _)| *of == role && at == path) {
            return Ok(Rc::clone(text));
        }
        let text: Rc<str> = cotl_run::text_of(path)?.into();
        read.push((role, path.to_owned(), Rc::clone(&text)));
        Ok(text)
    }

    /// The files that were read: the role of each, the whole name by which it is known, and
    /// its text.
    pub(crate) fn all(&self) -> Vec<(&'static str, String, Rc<str>)> {
        let read = self.0.borrow();
        let all = read.iter().map(|(role, path, text)| {
            (
                role.name(),
                Disk::known_as(Path::new(path)),
                Rc::clone(text),
            )
        });
        all.collect()
    }
}

/// The lines and the columns of a text, for an offset in it, whatever the length of the
/// line: a list may ask for a hundred thousand places of one line.
#[derive(Debug)]
struct Columns {
    /// The offset at which each line begins.
    starts: Vec<u32>,
    /// The bytes that begin no character.
    inside: Vec<u32>,
}

impl Columns {
    fn new(text: &str) -> Self {
        let (mut starts, mut inside) = (vec![0], Vec::new());
        for (at, byte) in text.bytes().enumerate() {
            if byte == b'\n' {
                starts.push(at as u32 + 1);
            } else if byte & 0xC0 == 0x80 {
                inside.push(at as u32);
            }
        }
        Self { starts, inside }
    }

    /// The column of an offset, in characters and from 1, as a finding has it.
    fn column(&self, at: u32) -> u32 {
        let start = self.starts[self.starts.partition_point(|start| *start <= at) - 1];
        let before = |at: u32| self.inside.partition_point(|inside| *inside < at) as u32;
        at - start - (before(at) - before(start)) + 1
    }
}

/// One of the files.
#[derive(Debug)]
struct One {
    /// Its name in the list.
    name: String,
    role: Role,
    /// The path to it from the folder of the file that is listed, which itself has none.
    path: Option<String>,
    sha256: String,
}

/// The files that the list of one file is made from.
#[derive(Debug)]
pub(crate) struct Texts {
    /// The name under which the file that is listed is loaded.
    known: String,
    all: Vec<One>,
    /// The columns of the text of each file of cotl, by its name in the list.
    columns: HashMap<String, Columns>,
}

impl Texts {
    /// The file that is listed, by its path on the command line, with its text.
    pub(crate) fn of(file: &str, source: &str) -> Self {
        let mut texts = Self {
            known: known_as(file),
            all: Vec::new(),
            columns: HashMap::new(),
        };
        texts.add(Role::Named, file, None, source);
        texts.columns.insert(file.to_owned(), Columns::new(source));
        texts
    }

    /// The name under which the file that is listed is loaded.
    pub(crate) fn known(&self) -> &str {
        &self.known
    }

    fn add(&mut self, role: Role, name: &str, path: Option<String>, text: &str) {
        self.all.push(One {
            name: name.to_owned(),
            role,
            path,
            sha256: sha256(text.as_bytes()),
        });
    }

    /// The path to a file from the folder of the one that is listed. Both are the
    /// whole paths, with links followed, so it is the same wherever the folder that has
    /// the two of them lies.
    fn path_to(&self, known: &str) -> String {
        path_from(&self.known, known)
    }

    /// Takes in the files of the host with which the file was read: that of the place,
    /// and those of the packs.
    pub(crate) fn of_host(&mut self, host: &OfHost) {
        for role in [Role::Place, Role::Pack] {
            for (_, path, text) in host.0.borrow().iter().filter(|(of, _, _)| *of == role) {
                let from_folder = self.path_to(&Disk::known_as(Path::new(path)));
                self.add(role, path, Some(from_folder), text);
            }
        }
    }

    /// The column of an offset in one of the files.
    pub(crate) fn column_at(&self, file: &str, at: u32) -> u32 {
        self.columns.get(file).map_or(1, |text| text.column(at))
    }

    /// The column of a source.
    pub(crate) fn column(&self, place: &SourcePlace) -> u32 {
        self.column_at(&place.file, place.at)
    }

    /// The files as a list has them: an object of JSON for each.
    pub(crate) fn lines(&self) -> impl Iterator<Item = String> {
        self.all.iter().map(|one| {
            let path = match &one.path {
                Some(path) => format!(", \"path\": {}", text_as_json(path)),
                None => String::new(),
            };
            format!(
                "{{\"kind\": \"file\", \"file\": {}{path}, \"role\": \"{}\", \"sha256\": \"{}\"}}",
                text_as_json(&one.name),
                one.role.name(),
                one.sha256
            )
        })
    }
}

impl Files for Texts {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let used = Disk.used(from, path)?;
        if !self.columns.contains_key(&used.name) {
            let from_folder = self.path_to(&used.name);
            self.add(Role::Used, &used.name, Some(from_folder), &used.text);
            self.columns
                .insert(used.name.clone(), Columns::new(&used.text));
        }
        Ok(used)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_column_counts_characters() {
        let text = "ab\n名字 x\n\nlast é!";
        let columns = Columns::new(text);
        let at = |what: &str| columns.column(text.find(what).expect("it is there") as u32);
        assert_eq!([at("a"), at("b")], [1, 2]);
        assert_eq!([at("名"), at("字"), at("x")], [1, 2, 4]);
        assert_eq!([at("last"), at("é"), at("!")], [1, 6, 7]);
        assert_eq!(columns.column(text.len() as u32), 8);
    }

    #[test]
    fn a_path_leads_from_the_folder_of_the_file_that_is_listed() {
        let texts = |known: &str| Texts {
            known: known.to_owned(),
            all: Vec::new(),
            columns: HashMap::new(),
        };
        let path = |known: &str, to: &str| texts(known).path_to(to);
        assert_eq!(path("/a/b/deploy.cotl", "/a/b/lib.cotl"), "lib.cotl");
        assert_eq!(path("/a/b/deploy.cotl", "/a/b/c/lib.cotl"), "c/lib.cotl");
        assert_eq!(path("/a/b/deploy.cotl", "/a/lib.cotl"), "../lib.cotl");
        assert_eq!(path("/a/b/deploy.cotl", "/a/bc/lib.cotl"), "../bc/lib.cotl");
        assert_eq!(path("/deploy.cotl", "/a/lib.cotl"), "a/lib.cotl");
        // The same two files, in a folder that lies elsewhere.
        assert_eq!(
            path("/z/y/x/b/deploy.cotl", "/z/y/x/lib.cotl"),
            "../lib.cotl"
        );
    }

    #[test]
    fn a_role_is_found_by_its_name() {
        for role in Role::ALL {
            let name = role.name();
            assert_eq!(role.name(), name);
            assert_eq!(Role::of_name(name), Some(role));
        }
        assert_eq!(Role::of_name("other"), None);
    }
}
