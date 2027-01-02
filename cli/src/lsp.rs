//! `cotl lsp`: the tool as a server for an editor (RFC 0020). The server is the crate
//! `cotl-lsp`; here are its pipes, and how it reads a document: as `cotl check`
//! reads a file.

use std::io::{BufReader, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::mpsc::{self, TryRecvError};

use cotl_core::{Code, Files, Finding, Host, SaidPlace, UseError, Used};
use cotl_lsp::{Frame, Server, Tool};
use cotl_run::{Disk, NamedBy, Told};

use crate::args::{Failed, Word, Words};
use crate::texts::OfHost;
use crate::{RUN, SERVE, Unbuilt, host_of, host_said_by, of_place, tell};

/// The tool as the server sees it: the files of the disk, and the places that the
/// first line of a file may say.
#[derive(Debug, Default)]
struct OfDisk {
    /// The hosts that were built last of what the tool has by itself, the newest
    /// first, each with the place and the lines that it is of.
    own: Vec<(Own, Rc<Host>)>,
}

/// The place and the lines of a host that no file is read for.
type Own = (Option<String>, Option<String>);

/// How many hosts are kept.
const KEPT: usize = 4;

/// The most bytes of a file that a document names, as the server reads it: a file
/// that the document uses, and the file of a place or of a pack. It is the most that
/// a document itself may be, in one message.
const NAMED: u64 = cotl_lsp::MOST;

/// Whether a file is one that the server reads: a file, and no folder, pipe or
/// device, of at most `most` bytes. Otherwise, why not. What is no file is not
/// opened: a pipe would be waited for until something writes to it, and a device
/// may have no end.
fn is_read(path: &Path, most: u64) -> Result<(), String> {
    let held = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if !held.is_file() {
        return Err("it is no file".to_owned());
    }
    if held.len() > most {
        return Err(longer(most));
    }
    Ok(())
}

fn longer(most: u64) -> String {
    format!("the file is longer than the {most} bytes that the server reads of one")
}

/// The bytes of a file that the server reads, or why it does not.
fn bytes_of(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    is_read(path, most)?;
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    // The file may have grown since: no more than one byte past the most is read.
    file.take(most.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > most {
        return Err(longer(most));
    }
    Ok(bytes)
}

impl OfDisk {
    /// The host of the packs, the place and the lines that are named, as [`host_of`]
    /// builds it. A document is read at each change of it, and a host for which no
    /// file is read is the same each time: it is built once, from the JSON of the
    /// tool, and kept. One that a file is read for is built each time, as the file
    /// may have changed.
    fn kept(
        &mut self,
        packs: &[String],
        place: Option<&str>,
        lines: Option<&str>,
    ) -> Result<Rc<Host>, Unbuilt> {
        // A document is read at what its own line names.
        let by = NamedBy::File;
        let place_of_file = place.filter(|place| *place != RUN && *place != SERVE);
        if !packs.is_empty() || place_of_file.is_some() {
            // The files that the line names are read as any file that a document
            // names is.
            for path in packs {
                let unread = |why| Unbuilt::Pack {
                    path: path.clone(),
                    why,
                };
                is_read(Path::new(path), NAMED).map_err(unread)?;
            }
            if let Some(path) = place_of_file {
                let unread = |why| of_place(path, why);
                is_read(Path::new(path), NAMED).map_err(unread)?;
            }
            return host_of(packs, place, lines, by, &OfHost::default()).map(Rc::new);
        }
        let own = (place.map(str::to_owned), lines.map(str::to_owned));
        let host = match self.own.iter().position(|(of, _)| *of == own) {
            Some(at) => self.own.remove(at).1,
            None => Rc::new(host_of(packs, place, lines, by, &OfHost::default())?),
        };
        self.own.insert(0, (own, Rc::clone(&host)));
        self.own.truncate(KEPT);
        Ok(host)
    }

    /// The host of a document that says no place, and of one whose first line
    /// cannot be taken: the place `run`.
    fn of_run(&mut self) -> Rc<Host> {
        self.kept(&[], None, None)
            .unwrap_or_else(|_| Rc::new(cotl_run::host()))
    }
}

impl Files for OfDisk {
    /// A file of the disk, found as [`Disk`] finds it, and read as the server reads.
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let wanted = Path::new(from).parent().unwrap_or(Path::new("")).join(path);
        let bytes = bytes_of(&wanted, NAMED)?;
        let text = String::from_utf8(bytes).map_err(|_| "the file is not UTF-8")?;
        let name = Disk::known_as(&wanted);
        Ok(Used { name, text })
    }
}

impl Tool for OfDisk {
    fn host(&mut self, path: Option<&Path>, source: &str) -> (Rc<Host>, Option<Box<Finding>>) {
        // A document that is no file has no folder: the files that its first line
        // names are not there for it.
        if path.is_none()
            && let Some(said) = cotl_core::said(source)
            && (matches!(said.place, SaidPlace::File(_)) || !said.packs.is_empty())
        {
            let why =
                "the document is no file, and has no folder to find the files of this line from";
            let finding = said.line.error(Code::NotHere, why);
            return (self.of_run(), Some(Box::new(finding)));
        }
        let file = path.map(|path| path.to_string_lossy());
        let file = file.as_deref().unwrap_or_default();
        let read = OfHost::default();
        let said = host_said_by(file, source, &Told::default(), &read, |at| {
            self.kept(at.packs, at.place, at.lines)
        });
        match said {
            Ok(Some(host)) => (host, None),
            Ok(None) => (self.of_run(), None),
            Err(finding) => (self.of_run(), Some(finding)),
        }
    }

    fn known_as(&self, path: &Path) -> String {
        Disk::known_as(path)
    }

    fn entries(&mut self, folder: &Path, most: usize) -> Vec<(String, bool)> {
        let Ok(held) = std::fs::read_dir(folder) else {
            return Vec::new();
        };
        // Each entry that is read counts, so that no more than `most` are: one
        // that cannot be read is an entry all the same, of no name. A name that is
        // not UTF-8 is given as it can be, and names nothing that is found.
        let entries = held.take(most).map(|entry| {
            let Ok(entry) = entry else {
                return (String::new(), false);
            };
            // The kind of the entry itself: a link to a folder is no folder.
            let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
            let name = entry.file_name().into_string();
            let name = name.unwrap_or_else(|name| name.to_string_lossy().into_owned());
            (name, is_folder)
        });
        entries.collect()
    }

    fn text(&mut self, path: &Path, most: u64) -> Option<String> {
        String::from_utf8(bytes_of(path, most).ok()?).ok()
    }
}

/// `cotl lsp [--stdio]`: speaks the protocol on the standard input and output until
/// `exit`, or until the input ends.
pub(crate) fn lsp(arguments: &[String]) -> Result<ExitCode, Failed> {
    let mut words = Words::new("lsp", arguments);
    while let Some(word) = words.word()? {
        match word {
            Word::Option("--help", _) => return crate::help(Some("lsp")),
            // Some clients add `--stdio`, which is how the server speaks anyway.
            Word::Option("--stdio", behind) => words.alone("--stdio", behind)?,
            Word::Option(name, _) => return Err(words.no_option(name)),
            Word::Input => return Err(words.no_input()),
            Word::Plain(word) => {
                return Err(words.wrong(format!("takes no word, and `{word}` is one")));
            }
        }
    }
    // The messages are read on a thread of their own, so that the server knows
    // whether another one waits: a document is read when none does, and of several
    // changes of it the last is read.
    let (read, waiting) = mpsc::channel();
    std::thread::spawn(move || {
        let mut input = BufReader::new(std::io::stdin().lock());
        while let Ok(Some(frame)) = cotl_lsp::framed(&mut input) {
            if read.send(frame).is_err() {
                break;
            }
        }
    });
    let mut server = Server::new(OfDisk::default());
    let mut out = std::io::stdout().lock();
    let mut say = |bodies: Vec<String>| {
        let written = bodies
            .iter()
            .try_for_each(|body| cotl_lsp::frame(&mut out, body));
        written.and_then(|()| out.flush()).is_ok()
    };
    loop {
        let frame = match waiting.try_recv() {
            Ok(frame) => frame,
            Err(TryRecvError::Empty) => {
                if !say(server.settle()) {
                    break;
                }
                match waiting.recv() {
                    Ok(frame) => frame,
                    Err(_) => break,
                }
            }
            Err(TryRecvError::Disconnected) => break,
        };
        let said = match frame {
            Frame::Body(body) => server.take(&body),
            Frame::TooLong(length) => {
                tell(format_args!(
                    "cotl lsp: a message of {length} bytes was dropped: the most that is read is {}",
                    cotl_lsp::MOST
                ));
                Vec::new()
            }
            Frame::NoLength => {
                tell("cotl lsp: a header without `Content-Length` was passed over");
                Vec::new()
            }
        };
        if !say(said) {
            break;
        }
        if let Some(status) = server.ended() {
            return Ok(ExitCode::from(status));
        }
    }
    // The input ended, or the output was closed, without `exit`.
    Ok(ExitCode::from(1))
}

#[cfg(test)]
mod tests {
    use std::os::unix::ffi::OsStrExt;

    use super::*;

    /// What the server reads of the disk is a file within a bound, and the entries
    /// of a folder are counted as they are read.
    #[test]
    fn a_file_is_read_within_its_bound_and_an_entry_counts_as_it_is_read() {
        let folder = std::env::temp_dir().join(format!("cotl-of-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("below")).expect("a folder is made");
        let file = folder.join("five.cotl");
        std::fs::write(&file, "12345").expect("a file is written");
        let mut tool = OfDisk::default();
        assert_eq!(tool.text(&file, 5).as_deref(), Some("12345"));
        assert_eq!(tool.text(&file, 4), None);
        assert_eq!(bytes_of(&file, 5), Ok(b"12345".to_vec()));
        let longer = "the file is longer than the 4 bytes that the server reads of one";
        assert_eq!(bytes_of(&file, 4), Err(longer.to_owned()));
        // What is no file is not opened: a folder, a device, and a link to one.
        let no_file = Err("it is no file".to_owned());
        assert_eq!(bytes_of(&folder.join("below"), 5), no_file);
        assert_eq!(bytes_of(Path::new("/dev/zero"), 5), no_file);
        std::os::unix::fs::symlink("/dev/zero", folder.join("zero")).expect("a link is made");
        assert_eq!(bytes_of(&folder.join("zero"), 5), no_file);
        assert!(bytes_of(&folder.join("none"), 5).is_err());
        // A file that a text uses is read so, from the folder of the text.
        let from = folder.join("a.cotl");
        let from = from.to_str().expect("a path of UTF-8");
        let mut used = |path: &str| tool.used(from, path).map(|used| used.text);
        assert_eq!(used("five.cotl"), Ok("12345".to_owned()));
        assert_eq!(used("zero"), Err("it is no file".into()));
        assert_eq!(used("below"), Err("it is no file".into()));
        // The entries: no more than are asked for, a link to a folder as no folder,
        // and a name that is not UTF-8 as an entry all the same.
        std::os::unix::fs::symlink(folder.join("below"), folder.join("link")).expect("a link");
        let odd = std::ffi::OsStr::from_bytes(b"\xff.cotl");
        // The file system of macOS takes no such name.
        let written = std::fs::write(folder.join(odd), "let a = 1\n");
        assert!(written.is_ok() || cfg!(target_os = "macos"), "{written:?}");
        let mut held = tool.entries(&folder, 100);
        held.sort();
        let named = |name: &str, is_folder: bool| (name.to_owned(), is_folder);
        let mut there = vec![
            named("below", true),
            named("five.cotl", false),
            named("link", false),
            named("zero", false),
        ];
        there.extend(written.is_ok().then(|| named("\u{fffd}.cotl", false)));
        assert_eq!(held, there);
        assert_eq!(tool.entries(&folder, 2).len(), 2);
        assert_eq!(tool.entries(&folder.join("none"), 2), []);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A host that no file is read for is built once, and given again; of those that
    /// the first lines of documents name, the last few are kept.
    #[test]
    fn a_host_of_the_tool_is_built_once() {
        let mut tool = OfDisk::default();
        let (first, refused) = tool.host(None, "action main() { out.print \"x\" }\n");
        assert!(refused.is_none());
        let (again, _) = tool.host(None, "let a = 1\n");
        assert!(Rc::ptr_eq(&first, &again));
        // A first line that cannot be taken has the host of a script, the same one.
        let (of_none, refused) = tool.host(None, "place nowhere\n");
        assert!(refused.is_some());
        assert!(Rc::ptr_eq(&first, &of_none));
        // The place of rules is another host, and kept as well.
        let (rules, refused) = tool.host(None, "place serve\n");
        assert!(refused.is_none());
        assert!(!Rc::ptr_eq(&first, &rules));
        let (rules_again, _) = tool.host(None, "place serve\nlet a = 1\n");
        assert!(Rc::ptr_eq(&rules, &rules_again));
        // More lines of a source than are kept: the oldest host is let go, and the
        // newest stay.
        for name in ["a", "b", "c", "d", "e"] {
            let (_, refused) = tool.host(None, &format!("place serve lines {name}\n"));
            assert!(refused.is_none(), "{refused:?}");
        }
        assert_eq!(tool.own.len(), KEPT);
        let (e, _) = tool.host(None, "place serve lines e\n");
        let (e_again, _) = tool.host(None, "place serve lines e\n");
        assert!(Rc::ptr_eq(&e, &e_again));
        let (first_again, _) = tool.host(None, "let a = 1\n");
        assert!(!Rc::ptr_eq(&first, &first_again));
    }
}
