//! The pack `files`: what this host adds to the standard pack `file` (RFC 0018, "The
//! pack files"). Its facts read, and its actions write, copy, move, remove and make.
//!
//! A path that does not begin with `/` is taken from the folder that the script was
//! started in, which is the folder of the host's process: the host never leaves it.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use cotl_core::tools::{HmacSha256, Sha256};
use cotl_core::{Failure, FailureCode, Fallible, Limits, Record, Time, Value};
use cotl_std::replaced;

use crate::programs::nonce;
use crate::{step_files, sys};

/// The failure of an action that the system refused: `no_file` where what it needs is
/// not there, which the same use would meet again, and `io` with the system's words
/// for everything else.
pub(crate) fn failed(what: &str, error: &io::Error) -> Box<Failure> {
    if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) {
        let mut failure = Failure::new(
            FailureCode::Other("no_file".into()),
            format!("{what} is not there"),
        );
        failure.is_final = true;
        return failure;
    }
    io_failure(format!("{what}: {error}"))
}

/// The same of a step that was to make `to`. Where the folder is missing in which it was
/// to lie, that folder is what is told of: `to` is not there yet in any case.
fn unmade(to: &str, error: &io::Error) -> Box<Failure> {
    let mut failure = failed(to, error);
    if error.kind() == ErrorKind::NotFound
        && let Some(above) = Path::new(to).parent()
        // A link to nothing is there, and no folder can be made in its place.
        && !above.as_os_str().is_empty()
        && fs::symlink_metadata(above).is_err_and(|error| error.kind() == ErrorKind::NotFound)
    {
        failure.message = format!(
            "the folder {} is not there: `file.mkdir` makes it",
            above.display()
        );
    }
    failure
}

pub(crate) fn io_failure(message: String) -> Box<Failure> {
    Failure::new(FailureCode::Other("io".into()), message)
}

/// The failure of a fact that the system does not let read, as the standard pack has
/// it: `not_there`, or `refused` with the system's words.
fn unread(what: &str, error: &io::Error) -> Box<Failure> {
    match error.kind() {
        ErrorKind::NotFound
        | ErrorKind::NotADirectory
        | ErrorKind::IsADirectory
        | ErrorKind::InvalidFilename
        | ErrorKind::InvalidInput => {
            Failure::new(FailureCode::NotThere, format!("{what} is not there"))
        }
        _ if error.get_ref().is_some_and(|inner| inner.is::<GivenUp>()) => let_go(),
        _ => Failure::new(FailureCode::Refused, format!("{what}: {error}")),
    }
}

/// `file.is_dir(path)`
pub(crate) fn is_dir(path: &str) -> Value {
    Value::bool(!path.is_empty() && Path::new(path).is_dir())
}

/// `file.stat(path, follow)`: what is at a path, or none. It is told of a link itself,
/// and with `follow` of what the link leads to at last.
pub(crate) fn stat(path: &str, follow: bool) -> Fallible<Value> {
    if path.is_empty() {
        return Ok(Value::None);
    }
    let about = if follow {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    };
    let about = match about {
        Ok(about) => about,
        Err(error) => {
            return match unread(path, &error) {
                failure if failure.code == FailureCode::NotThere => Ok(Value::None),
                failure => Err(failure),
            };
        }
    };
    let kind = if about.file_type().is_symlink() {
        "link"
    } else if about.is_dir() {
        "dir"
    } else {
        "file"
    };
    let modified = about.modified().ok().and_then(|modified| {
        let micros = match modified.duration_since(UNIX_EPOCH) {
            Ok(since) => i64::try_from(since.as_micros()).ok()?,
            Err(before) => -i64::try_from(before.duration().as_micros()).ok()?,
        };
        Time::at(micros)
    });
    let mut record = Record::default();
    record.set("kind".into(), Value::text(kind));
    record.set(
        "size".into(),
        Value::Int(i64::try_from(about.len()).unwrap_or(i64::MAX)),
    );
    record.set("modified".into(), modified.map_or(Value::None, Value::Time));
    record.set(
        "mode".into(),
        Value::text(format!("{:o}", about.mode() & 0o7777)),
    );
    Ok(Value::Record(record))
}

/// The failure of something long that the host was doing when a signal came that
/// ends the run, or nothing where none has come. It is the word of the host that
/// says so, and the failure has the code `limit`, which is how a run ends that finds
/// the word while it computes: nothing takes the failure, and the run leaves its
/// blocks with their deferred steps. The signal itself stays where the loop of the
/// host finds it.
///
/// A signal that the loop has not taken yet does not say so: where a run found the
/// word, it does its deferred steps before the loop has its turn, and what those do
/// is not ended by the signal that ended the run.
pub(crate) fn ended() -> Option<Box<Failure>> {
    sys::stop_is_set().then(let_go)
}

/// The failure of what the host lets go of because a signal ends the run.
pub(crate) fn let_go() -> Box<Failure> {
    Failure::new(FailureCode::Limit, LET_GO)
}

/// Whether a fact failed so: the signal that let go of it ended the run right there.
pub(crate) fn was_let_go(gave: &Fallible<Value>) -> bool {
    matches!(gave, Err(failure) if failure.code == FailureCode::Limit && failure.message == LET_GO)
}

const LET_GO: &str = "the run is being ended by a signal";

/// A folder is no file to read, though it opens as one on some systems.
fn refuse_folder(written: &str, about: &fs::Metadata) -> Fallible<()> {
    if about.is_dir() {
        let message = format!("{written} is a folder, and no file");
        return Err(Failure::new(FailureCode::NotThere, message));
    }
    Ok(())
}

/// A file that is open to be read by a fact. Only a regular file always has something to read, or
/// its end: with any other, as a pipe, each read waits until there is something. A signal that
/// ends the run ends that wait, and the wait for what opens a pipe at its other end.
#[derive(Debug)]
pub(crate) struct ToRead {
    pub(crate) file: File,
    is_waited_for: bool,
}

/// What a read fails with that was given up, as [`let_go`] says.
#[derive(Debug)]
struct GivenUp;

impl std::fmt::Display for GivenUp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(LET_GO)
    }
}

impl std::error::Error for GivenUp {}

impl ToRead {
    /// Opens the file at `path`, which the script wrote as `written`, with the failures of
    /// `file.read` where it cannot be read.
    pub(crate) fn open(written: &str, path: &Path) -> Fallible<Self> {
        let refused = |error: io::Error| unread(written, &error);
        // What a link leads to is asked for, as that of `/dev/fd/3`. Only how the file is
        // opened goes by it: another may stand at the path once it is open.
        let about = fs::metadata(path).map_err(refused)?;
        refuse_folder(written, &about)?;
        let file = if about.file_type().is_fifo() {
            step_files::pipe_to_read(path).ok_or_else(let_go)?
        } else {
            File::open(path)
        };
        Self::of_open(written, file.map_err(refused)?)
    }

    /// The file that was opened. What it is, is asked of the open file, and not of its path.
    fn of_open(written: &str, file: File) -> Fallible<Self> {
        let about = file.metadata().map_err(|error| unread(written, &error))?;
        refuse_folder(written, &about)?;
        Ok(Self {
            file,
            is_waited_for: !about.is_file(),
        })
    }

    /// Reads to the end of the file, and `most` bytes at most.
    fn read_within(mut self, most: u64, into: &mut Vec<u8>) -> io::Result<usize> {
        if self.is_waited_for {
            self.by_ref().take(most).read_to_end(into)
        } else {
            self.file.take(most).read_to_end(into)
        }
    }
}

impl Read for ToRead {
    fn read(&mut self, room: &mut [u8]) -> io::Result<usize> {
        loop {
            if self.is_waited_for && !sys::readable(self.file.as_fd()) {
                return Err(io::Error::other(GivenUp));
            }
            match self.file.read(room) {
                // Another reader of a pipe has taken what was there.
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {}
                read => return read,
            }
        }
    }
}

/// `file.read(path, invalid?)`: the text of a file, as the standard pack gives it.
pub(crate) fn read(path: &str, file: ToRead, replaces: bool, limits: Limits) -> Fallible<Value> {
    let most = limits.text;
    let mut bytes = Vec::new();
    // One byte past the limit is enough to know that the file is longer.
    file.read_within(most.saturating_add(1), &mut bytes)
        .map_err(|error| unread(path, &error))?;
    let too_long = || {
        Failure::new(
            FailureCode::Limit,
            format!("{path} is longer than a text may be here, {most} bytes"),
        )
    };
    if bytes.len() as u64 > most {
        return Err(too_long());
    }
    match String::from_utf8(bytes) {
        Ok(text) => Ok(Value::text(text)),
        Err(wrong) if replaces => replaced(wrong.as_bytes(), most)
            .map(Value::text)
            .ok_or_else(too_long),
        Err(_) => Err(Failure::new(
            FailureCode::BadInput,
            format!("{path} is not UTF-8"),
        )),
    }
}

/// A file with the part of it that is read: `from` and `count` of `file.bytes` and of the two
/// hashes.
struct Part<'p> {
    path: &'p str,
    /// The file, moved to where the part begins, or nothing where no file reaches so far.
    file: Option<ToRead>,
    /// Whether a place in the file was given.
    is_moved: bool,
    /// How many bytes are read at most.
    count: Option<u64>,
    /// How many are there, where the system says so.
    there: Option<u64>,
}

impl<'p> Part<'p> {
    /// `part` has the two arguments, or fewer where they were left out.
    fn of(path: &'p str, mut of: ToRead, part: &[Value]) -> Fallible<Self> {
        let file = &mut of.file;
        let whole = |at: usize, name: &str| match part.get(at) {
            None | Some(Value::None) => Ok(None),
            Some(Value::Int(number)) => Ok(Some(*number)),
            Some(_) => Err(Failure::new(
                FailureCode::BadArguments,
                format!("`{name}` is a whole number"),
            )),
        };
        let (from, count) = (whole(0, "from")?, whole(1, "count")?);
        let count = match count.map(u64::try_from) {
            None => None,
            Some(Ok(count)) => Some(count),
            Some(Err(_)) => {
                return Err(Failure::new(
                    FailureCode::BadArguments,
                    "`count` is how many bytes are read, and none is below 0",
                ));
            }
        };
        let refused = |error: io::Error| unread(path, &error);
        let about = file.metadata().map_err(refused)?;
        let mut there = about.is_file().then_some(about.len());
        let mut is_there = true;
        if let Some(from) = from {
            if !about.is_file() {
                return Err(Failure::new(
                    FailureCode::BadInput,
                    format!("{path} is no regular file, and `from` is a place in one"),
                ));
            }
            let at = match u64::try_from(from) {
                Ok(from) => from,
                // The system says where the end is: a file that it makes as it is read, as
                // those of `/proc`, has a size of 0 and no end to count from.
                Err(_) => {
                    let end = file.seek(SeekFrom::End(0)).map_err(refused)?;
                    end.saturating_sub(from.unsigned_abs())
                }
            };
            // The system refuses a place that no file of this folder could have, here or when
            // it is read. Nothing is there.
            is_there = file.seek(SeekFrom::Start(at)).is_ok();
            there = there.map(|size| size.saturating_sub(at));
        }
        Ok(Self {
            path,
            file: is_there.then_some(of),
            is_moved: from.is_some(),
            count,
            there,
        })
    }

    /// What a read of the part gave: how many bytes, and none at a place that no file has.
    fn read(&self, read: io::Result<usize>) -> Fallible<usize> {
        match read {
            Err(error) if self.is_moved && error.kind() == ErrorKind::InvalidInput => Ok(0),
            read => read.map_err(|error| unread(self.path, &error)),
        }
    }

    /// Hands all the bytes over, a piece at a time.
    fn go_through(mut self, mut take: impl FnMut(&[u8])) -> Fallible<()> {
        let Some(mut file) = self.file.take() else {
            return Ok(());
        };
        let mut left = self.count.unwrap_or(u64::MAX);
        let mut room = vec![0u8; 1 << 16];
        while left > 0 {
            // A file of any size: a signal ends the reading between two pieces.
            if let Some(ended) = ended() {
                return Err(ended);
            }
            let most = room.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            let read = file.read(&mut room[..most]);
            if matches!(&read, Err(error) if error.kind() == ErrorKind::Interrupted) {
                continue;
            }
            match self.read(read)? {
                0 => break,
                read => {
                    take(&room[..read]);
                    left -= read as u64;
                }
            }
        }
        Ok(())
    }
}

/// `file.bytes(path, from?, count?)`: the bytes of a file, or some of them. The limit is of
/// those that are read, so a part of a file of any size can be had.
pub(crate) fn bytes(path: &str, file: ToRead, part: &[Value], limits: Limits) -> Fallible<Value> {
    let mut part = Part::of(path, file, part)?;
    let most = limits.text;
    // One byte past the limit is enough to know that there are more.
    let asked = part.count.unwrap_or(u64::MAX).min(most.saturating_add(1));
    let mut read = Vec::with_capacity(part.there.unwrap_or(0).min(asked) as usize);
    if let Some(file) = part.file.take() {
        part.read(file.read_within(asked, &mut read))?;
    }
    if read.len() as u64 > most {
        return Err(Failure::new(
            FailureCode::Limit,
            format!(
                "{path} holds more than bytes may be here, {most}: `count` says how many are read"
            ),
        ));
    }
    Ok(Value::bytes(read))
}

/// `file.sha256(path, from?, count?)`: the hash of the bytes of a file, as 64 hexadecimal
/// digits.
pub(crate) fn sha256(path: &str, file: ToRead, part: &[Value]) -> Fallible<Value> {
    let mut hash = Sha256::new();
    Part::of(path, file, part)?.go_through(|bytes| hash.take(bytes))?;
    let digits = hash
        .end()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    Ok(Value::text(digits))
}

/// `file.hmac_sha256(path, key, from?, count?)`: the signature of the bytes of a file.
pub(crate) fn hmac_sha256(path: &str, file: ToRead, key: &[u8], part: &[Value]) -> Fallible<Value> {
    let mut signature = HmacSha256::new(key);
    Part::of(path, file, part)?.go_through(|bytes| signature.take(bytes))?;
    Ok(Value::bytes(signature.end()))
}

/// The folder that a file lies in, by its whole name.
pub fn folder_of_file(file: &str) -> String {
    let folder = Path::new(file).parent().unwrap_or(Path::new("/"));
    folder.to_string_lossy().into_owned()
}

/// The way to a file from the folder of another. Both are whole paths with links
/// followed, so it is the same wherever the folder that has the two of them lies.
pub fn path_from(file: &str, to: &str) -> String {
    let folder = Path::new(file).parent().unwrap_or(Path::new(""));
    let mut from = folder.components().peekable();
    let mut to = Path::new(to).components().peekable();
    while from.peek().is_some() && from.peek() == to.peek() {
        from.next();
        to.next();
    }
    let up = from.map(|_| "..".into());
    let down = to.map(|part| part.as_os_str().to_string_lossy());
    up.chain(down).collect::<Vec<_>>().join("/")
}

/// Whether a name fits a part of a pattern: `*` is any characters, `?` is one, and a
/// name that begins with a dot fits only a part that begins with one.
fn fits(part: &str, name: &str) -> bool {
    if name.starts_with('.') && !part.starts_with('.') {
        return false;
    }
    let (part, name): (Vec<char>, Vec<char>) = (part.chars().collect(), name.chars().collect());
    // Where the pattern and the name stand, and where the last `*` stood with the
    // place in the name that it was tried at: a name is gone through once.
    let (mut p, mut n) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while n < name.len() {
        if p < part.len() && (part[p] == '?' || part[p] == name[n]) && part[p] != '*' {
            p += 1;
            n += 1;
        } else if p < part.len() && part[p] == '*' {
            star = Some((p, n));
            p += 1;
        } else if let Some((at, tried)) = star {
            p = at + 1;
            n = tried + 1;
            star = Some((at, tried + 1));
        } else {
            return false;
        }
    }
    part[p..].iter().all(|c| *c == '*')
}

/// `file.glob(pattern)`: the paths that fit, in order.
pub(crate) fn glob(pattern: &str, limits: Limits) -> Fallible<Value> {
    let pattern = Pattern::of(pattern);
    let mut found: Vec<String> = Vec::new();
    if let Some((shown, at)) = pattern.begins() {
        let folder = folder_of(shown);
        pattern.walk(folder, shown, at, limits, &mut found)?;
    }
    found.sort_unstable();
    // Every folder is gone through once, so nothing was found twice.
    debug_assert!(found.windows(2).all(|pair| pair[0] != pair[1]));
    Ok(Value::list(found.into_iter().map(Value::text).collect()))
}

/// What a name in a folder is, as far as the folder says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Named {
    Folder,
    File,
    /// A link, or what the folder does not say.
    Other,
}

/// The names of a folder as texts, without those that are not UTF-8: such a name is no
/// text that a pattern could give back.
pub(crate) fn names(folder: &Path) -> Vec<(String, Named)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<(String, Named)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            // A link to a folder is gone into as the folder is, by a part that is
            // written; `**` does not follow it, so that no path is gone round.
            let is = match entry.file_type() {
                Ok(kind) if kind.is_dir() => Named::Folder,
                Ok(kind) if kind.is_file() => Named::File,
                _ => Named::Other,
            };
            Some((name, is))
        })
        .collect();
    names.sort_unstable();
    names
}

/// The folder that a pattern shows by such a beginning of its paths: nothing is the folder
/// that the host works in.
pub(crate) fn folder_of(shown: &str) -> &Path {
    Path::new(if shown.is_empty() { "." } else { shown })
}

/// The path of a name in a folder that a pattern shows so.
pub(crate) fn joined(shown: &str, name: &str) -> String {
    if shown.is_empty() || shown.ends_with('/') {
        format!("{shown}{name}")
    } else {
        format!("{shown}/{name}")
    }
}

/// Whether a part of a pattern is a name as it is written, with no `*` and no `?`.
fn written(part: &str) -> bool {
    !part.contains(['*', '?'])
}

/// A pattern of paths as its parts. No `**` follows another, and none is the last part.
pub(crate) struct Pattern {
    parts: Vec<String>,
    absolute: bool,
}

/// What a name in a folder is to a pattern.
#[derive(Default)]
pub(crate) struct Fit {
    /// Whether the path of the name fits the pattern.
    pub(crate) whole: bool,
    /// The parts that are tried in what the name is, where it is a folder: in order and
    /// each once.
    pub(crate) next: Vec<usize>,
}

impl Pattern {
    /// The pattern that a script or a rule writes.
    pub(crate) fn of(pattern: &str) -> Self {
        let parts = pattern.split('/').filter(|part| !part.is_empty());
        let mut parts: Vec<String> = parts.map(str::to_owned).collect();
        // `**` after `**` says nothing more. At the end of a pattern `**` is every name
        // below, as `**/*` is: taken as no folder or any folders alone, it would leave
        // nothing to fit a name.
        parts.dedup_by(|part, before| part == "**" && before == "**");
        if parts.last().is_some_and(|part| part == "**") {
            parts.push("*".to_owned());
        }
        Self {
            parts,
            absolute: pattern.starts_with('/'),
        }
    }

    /// The folder that the pattern begins in, as its paths show it, and the parts that are
    /// tried there. `None` for a pattern with no part, which nothing fits.
    pub(crate) fn begins(&self) -> Option<(&'static str, &'static [usize])> {
        let first = self.parts.first()?;
        let at: &[usize] = if first == "**" { &[0, 1] } else { &[0] };
        Some((if self.absolute { "/" } else { "" }, at))
    }

    /// The folder that the pattern names before its first part with `*` or `?`, as its paths
    /// show it. The last part is no folder, whatever it is.
    pub(crate) fn folder(&self) -> String {
        let folders = &self.parts[..self.parts.len().saturating_sub(1)];
        let written = folders.iter().take_while(|part| written(part));
        let first = if self.absolute { "/" } else { "" };
        written.fold(first.to_owned(), |shown, part| joined(&shown, part))
    }

    /// Whether a folder is read for these parts. A part that is a name is looked for: no
    /// folder is read for it, and it finds `..`, and a name in a folder that may be gone
    /// into and not read.
    pub(crate) fn reads(&self, at: &[usize]) -> bool {
        at.iter().any(|&place| !written(&self.parts[place]))
    }

    /// Whether a path ends at one of these parts, so that what is in the folder may fit.
    pub(crate) fn ends_at(&self, at: &[usize]) -> bool {
        at.iter().any(|place| place + 1 == self.parts.len())
    }

    /// Puts the names that these parts write behind those that were read of the folder, the
    /// first `read`: each that is there and is not among them.
    pub(crate) fn look_for(
        &self,
        folder: &Path,
        at: &[usize],
        names: &mut Vec<(String, Named)>,
        read: usize,
    ) {
        for &place in at {
            let part = &self.parts[place];
            let among_read = names[..read]
                .binary_search_by(|(name, _)| name.cmp(part))
                .is_ok();
            let looked_for = names[read..].iter().any(|(name, _)| name == part);
            if written(part)
                && !among_read
                && !looked_for
                && folder.join(part).symlink_metadata().is_ok()
            {
                names.push((part.clone(), Named::Other));
            }
        }
    }

    /// What a name in a folder is to these parts. `was_read` says that the folder was read
    /// for it, and `is_folder` that it is a folder and no link to one.
    pub(crate) fn fit(&self, at: &[usize], name: &str, was_read: bool, is_folder: bool) -> Fit {
        let parts = &self.parts;
        let mut fit = Fit::default();
        for &place in at {
            let part = &parts[place];
            if part == "**" {
                // No folder, or any folders: the part after it was tried here,
                // and both are tried in each folder below. A link is not followed,
                // so that no path is gone round, and a folder whose name begins
                // with a dot is not gone into.
                if was_read && is_folder && !name.starts_with('.') {
                    fit.next.extend([place, place + 1]);
                }
                continue;
            }
            let fits = if written(part) {
                part == name
            } else {
                was_read && fits(part, name)
            };
            if !fits {
                continue;
            }
            if place + 1 == parts.len() {
                fit.whole = true;
                continue;
            }
            fit.next.push(place + 1);
            if parts[place + 1] == "**" {
                fit.next.push(place + 2);
            }
        }
        fit.next.sort_unstable();
        fit.next.dedup();
        fit
    }

    /// Goes through a folder with every part of the pattern that its names are tried
    /// at: `at` is their places, in order and each once. With `**` in a pattern a
    /// folder is reached at more than one part, and it is still gone through once, so
    /// the time is that of the folders below times the parts, and no path is found
    /// twice.
    fn walk(
        &self,
        folder: &Path,
        shown: &str,
        at: &[usize],
        limits: Limits,
        found: &mut Vec<String>,
    ) -> Fallible<()> {
        // A tree of any size: a signal ends the walk between two folders.
        if let Some(ended) = ended() {
            return Err(ended);
        }
        let mut names = if self.reads(at) {
            names(folder)
        } else {
            Vec::new()
        };
        let read = names.len();
        self.look_for(folder, at, &mut names, read);
        for (number, (name, is)) in names.iter().enumerate() {
            let was_read = number < read;
            let is_folder = *is == Named::Folder;
            let fit = self.fit(at, name, was_read, is_folder);
            if fit.whole {
                if found.len() as u64 >= limits.list {
                    return Err(Failure::new(
                        FailureCode::Limit,
                        format!("more paths fit than a list may hold here, {}", limits.list),
                    ));
                }
                found.push(joined(shown, name));
            }
            if fit.next.is_empty() {
                continue;
            }
            // A link to a folder is gone into as the folder is, by a part that is
            // written: what came by `**` alone came through a folder that is none.
            let path = folder.join(name);
            if !(was_read && is_folder) && !path.is_dir() {
                continue;
            }
            self.walk(&path, &joined(shown, name), &fit.next, limits, found)?;
        }
        Ok(())
    }
}

/// A mode as a script writes it, in octal digits: `"644"`.
pub(crate) fn mode_of(written: &str) -> Fallible<u32> {
    octal(written).ok_or_else(|| {
        Failure::new(
            FailureCode::BadArguments,
            format!("`mode` is octal digits, as \"644\", and this is \"{written}\""),
        )
    })
}

/// A mask as a script writes it, in octal digits: `"077"`, the bits of a mode that a
/// new file does not get.
pub(crate) fn mask_of(written: &str) -> Fallible<u32> {
    octal(written).filter(|mask| *mask <= 0o777).ok_or_else(|| {
        Failure::new(
            FailureCode::BadArguments,
            format!("`mask` is octal digits up to \"777\", as \"077\", and this is \"{written}\""),
        )
    })
}

/// The number that one to four octal digits write.
fn octal(written: &str) -> Option<u32> {
    let fine = !written.is_empty()
        && written.len() <= 4
        && written.bytes().all(|b| (b'0'..=b'7').contains(&b));
    u32::from_str_radix(written, 8).ok().filter(|_| fine)
}

/// A name beside a path that nothing has: for a file that is written whole and then
/// put in the place of another.
fn beside(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or(String::new(), |name| name.to_string_lossy().into_owned());
    path.with_file_name(format!(".{name}.{:016x}.cotl", nonce()))
}

/// A file that is written beside its place and put there once it is whole, so that no reader
/// sees half of it. Where it is let go before, nothing of it is left.
#[derive(Debug)]
pub(crate) struct Whole {
    /// The path as the step has it.
    path: String,
    target: PathBuf,
    /// The file beside it, with its path, until it is put in its place.
    beside: Option<(File, PathBuf)>,
}

impl Whole {
    pub(crate) fn begin(path: &str, mode: Option<&str>) -> Fallible<Self> {
        let mode = mode.map(mode_of).transpose()?;
        let target = leads_to(path)?;
        if target.is_dir() {
            return Err(io_failure(format!("{path} is a folder, and no file")));
        }
        // A file that was there keeps its mode, and a new one has the system's.
        let kept = fs::metadata(&target)
            .ok()
            .map(|about| about.mode() & 0o7777);
        let wanted = mode.or(kept);
        let whole = beside(&target);
        let mut options = File::options();
        options.write(true).create_new(true);
        if wanted.is_some() {
            // For the person alone, until it has its mode.
            options.mode(0o600);
        }
        let file = options.open(&whole).map_err(|error| unmade(path, &error))?;
        let begun = Self {
            path: path.to_owned(),
            target,
            beside: Some((file, whole)),
        };
        if let (Some(mode), Some((file, _))) = (wanted, &begun.beside) {
            exact(file, mode).map_err(|error| unmade(path, &error))?;
        }
        Ok(begun)
    }

    pub(crate) fn write(&mut self, bytes: &[u8]) -> Fallible<()> {
        let Some((file, _)) = &mut self.beside else {
            return Ok(());
        };
        file.write_all(bytes)
            .map_err(|error| unmade(&self.path, &error))
    }

    /// Puts it in its place.
    pub(crate) fn place(mut self) -> Fallible<()> {
        let Some((_, whole)) = &self.beside else {
            return Ok(());
        };
        fs::rename(whole, &self.target).map_err(|error| unmade(&self.path, &error))?;
        self.beside = None;
        Ok(())
    }
}

impl Drop for Whole {
    fn drop(&mut self) {
        if let Some((_, whole)) = &self.beside {
            let _ = fs::remove_file(whole);
        }
    }
}

/// The file that is written at a path: where that is a link, the one that it leads to.
fn leads_to(path: &str) -> Fallible<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(about) if about.file_type().is_symlink() => {
            fs::canonicalize(path).map_err(|error| failed(path, &error))
        }
        _ => Ok(PathBuf::from(path)),
    }
}

/// A file that is given a mode has it before it holds the text, and a new one is made with no
/// more than it: the text is never in a file that more may read than the mode says.
fn exact(file: &File, mode: u32) -> io::Result<()> {
    file.set_permissions(fs::Permissions::from_mode(mode))
}

/// `file.write`: the file holds the text, or the bytes. Without `append`, it is written whole
/// and put in its place.
pub(crate) fn write(path: &str, bytes: &[u8], append: bool, mode: Option<&str>) -> Fallible<()> {
    if append {
        let mode = mode.map(mode_of).transpose()?;
        let target = leads_to(path)?;
        let mut options = File::options();
        options.create(true).append(true);
        if let Some(mode) = mode {
            options.mode(mode & 0o777);
        }
        let written = (|| {
            let mut file = options.open(&target)?;
            if let Some(mode) = mode {
                exact(&file, mode)?;
            }
            file.write_all(bytes)
        })();
        return written.map_err(|error| unmade(path, &error));
    }
    let mut whole = Whole::begin(path, mode)?;
    whole.write(bytes)?;
    whole.place()
}

/// What stands in the way at `to`: a file takes the place of a file, and of nothing
/// else.
fn clear_way(from_is_file: bool, to: &str) -> Fallible<()> {
    match fs::symlink_metadata(to) {
        Err(_) => Ok(()),
        Ok(about) if from_is_file && about.is_file() => Ok(()),
        Ok(_) => Err(io_failure(format!(
            "{to} is there, and only a file takes the place of a file"
        ))),
    }
}

/// What names a file or a folder for the system, by whatever path it is reached.
type Identity = (u64, u64);

fn identity(about: &fs::Metadata) -> Identity {
    (about.dev(), about.ino())
}

/// Why a copy of a tree did not come to its end.
enum Stopped {
    Failed(io::Error),
    /// It came upon the folder that it is making.
    AtItself,
}

impl From<io::Error> for Stopped {
    fn from(error: io::Error) -> Self {
        Self::Failed(error)
    }
}

/// Copies what `about` says is at `from` to `to`, where nothing is: a folder with what
/// it holds, and a link as a link. `made` is the outermost folder of the copy, once it
/// is there: it is no part of what is copied, and where the copy comes upon it, it
/// stops.
fn copy_tree(
    from: &Path,
    about: &fs::Metadata,
    to: &Path,
    made: Option<Identity>,
) -> Result<(), Stopped> {
    // A tree of any size: a signal ends the copy between two of its files.
    if sys::stop_is_set() {
        return Err(Stopped::Failed(ErrorKind::Interrupted.into()));
    }
    if about.file_type().is_symlink() {
        std::os::unix::fs::symlink(fs::read_link(from)?, to)?;
        return Ok(());
    }
    if !about.is_dir() {
        fs::copy(from, to)?;
        return Ok(());
    }
    if made == Some(identity(about)) {
        return Err(Stopped::AtItself);
    }
    fs::create_dir(to)?;
    let made = match made {
        Some(made) => made,
        None => identity(&fs::symlink_metadata(to)?),
    };
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let path = entry.path();
        let about = fs::symlink_metadata(&path)?;
        copy_tree(&path, &about, &to.join(entry.file_name()), Some(made))?;
    }
    fs::set_permissions(to, about.permissions())?;
    Ok(())
}

/// Whether a path at which nothing is yet lies in a folder: the folder that the
/// path is to lie in is that folder, or lies in it, both as the system names them
/// with every link followed.
fn lies_in(path: &Path, folder: &Path) -> bool {
    let above = match path.parent() {
        Some(above) if !above.as_os_str().is_empty() => above,
        _ => Path::new("."),
    };
    match (fs::canonicalize(above), fs::canonicalize(folder)) {
        (Ok(above), Ok(folder)) => above.starts_with(folder),
        // One of the two is not there: the copy fails at it, and says so.
        _ => false,
    }
}

/// Copies what is at `from`, which `about` says, to `to`, where nothing is: a folder
/// with what it holds. A `to` in that folder is refused. The copy would find there what
/// it has made and copy that as well, a folder in a folder, until a path is too long for
/// the system.
fn copy_apart(from: &str, about: &fs::Metadata, to: &str) -> Fallible<()> {
    let (source, target) = (Path::new(from), Path::new(to));
    let into_itself = || io_failure(format!("{to} lies in {from}, the folder that is copied"));
    if about.is_dir() && lies_in(target, source) {
        return Err(into_itself());
    }
    match copy_tree(source, about, target, None) {
        Ok(()) => Ok(()),
        Err(Stopped::Failed(error)) => Err(ended().unwrap_or_else(|| unmade(to, &error))),
        // The paths do not say that one lies in the other: a part of the folder is
        // mounted elsewhere, and `to` lies there. What the copy made is taken away.
        Err(Stopped::AtItself) => Err(match fs::remove_dir_all(target) {
            Ok(()) => into_itself(),
            Err(error) => io_failure(format!(
                "{to} lies in {from}, the folder that is copied, and what was copied is left there: {error}"
            )),
        }),
    }
}

/// Whether the file at `to` is the one that `about` is of.
fn is_itself(about: &fs::Metadata, to: &str) -> bool {
    fs::metadata(to).is_ok_and(|there| identity(&there) == identity(about))
}

fn itself(from: &str, to: &str) -> Box<Failure> {
    io_failure(format!("{to} is the file {from} itself"))
}

/// `file.copy`: a file, or a folder with what it holds. A link at `from` is followed,
/// and one in a folder is copied as the link that it is.
pub(crate) fn copy(from: &str, to: &str) -> Fallible<()> {
    let about = fs::metadata(from).map_err(|error| failed(from, &error))?;
    clear_way(about.is_file(), to)?;
    if about.is_file() {
        // The system empties the file at `to` before it reads the one at `from`: a
        // file that is copied onto itself, by its path or by another name of it,
        // would be left with nothing.
        if is_itself(&about, to) {
            return Err(itself(from, to));
        }
        return fs::copy(from, to)
            .map(|_| ())
            .map_err(|error| unmade(to, &error));
    }
    copy_apart(from, &about, to)
}

/// Whether the folder of a path has an entry with just the name that ends the path. A
/// file system that takes no account of small and capital letters finds an entry under
/// a name that it does not have. What cannot be read is taken to have it.
fn is_an_entry(path: &str) -> bool {
    let path = Path::new(path);
    let above = match path.parent() {
        Some(above) if !above.as_os_str().is_empty() => above,
        _ => Path::new("."),
    };
    let (Some(name), Ok(mut entries)) = (path.file_name(), fs::read_dir(above)) else {
        return true;
    };
    entries.any(|entry| entry.map_or(true, |entry| entry.file_name() == name))
}

/// `file.move`: what is at `from`, and a link as the link that it is.
pub(crate) fn rename(from: &str, to: &str) -> Fallible<()> {
    let about = fs::symlink_metadata(from).map_err(|error| failed(from, &error))?;
    clear_way(about.is_file(), to)?;
    // Of a file with two names the system leaves both and calls it done, and through
    // two mounts of one folder `to` may be the one name that the file has: it is never
    // removed here. Only another spelling of its own name is a move.
    let same = about.is_file() && is_itself(&about, to);
    if same && is_an_entry(to) {
        return Err(itself(from, to));
    }
    match fs::rename(from, to) {
        Ok(()) => Ok(()),
        // The two lie on different file systems, or on two mounts of one: it is copied,
        // and then removed.
        Err(error) if error.kind() == ErrorKind::CrossesDevices => {
            if same {
                return Err(itself(from, to));
            }
            copy_apart(from, &about, to)?;
            remove(from, true)
        }
        Err(error) => Err(unmade(to, &error)),
    }
}

/// Removes what a run made for a while, the latest first.
pub(crate) fn remove_temps(temps: Vec<std::path::PathBuf>) {
    for path in temps.into_iter().rev() {
        let _ = remove(&path.to_string_lossy(), true);
    }
}

/// `file.remove`: what is not there is no failure, and a folder that holds something
/// needs `recursive`.
pub(crate) fn remove(path: &str, recursive: bool) -> Fallible<()> {
    let about = match fs::symlink_metadata(path) {
        Ok(about) => about,
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(());
        }
        Err(error) => return Err(failed(path, &error)),
    };
    let removed = if !about.is_dir() {
        fs::remove_file(path)
    } else if recursive {
        fs::remove_dir_all(path)
    } else {
        fs::remove_dir(path)
    };
    match removed {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) if error.kind() == ErrorKind::DirectoryNotEmpty => Err(io_failure(format!(
            "{path} holds something: recursive=true removes it with what it holds"
        ))),
        Err(error) => Err(failed(path, &error)),
    }
}

/// `file.mkdir`: the folder, and the folders above it. A mode is of the folders that
/// are made here: one that was there is not this step's, and keeps its own.
pub(crate) fn mkdir(path: &str, mode: Option<&str>) -> Fallible<()> {
    let Some(mode) = mode.map(mode_of).transpose()? else {
        return fs::create_dir_all(path).map_err(|error| failed(path, &error));
    };
    let folder = Path::new(path);
    // Every folder that is made here is made with no more than the mode, so that
    // none is ever there with more. Those above it are the person's to write and to
    // enter besides, without which the one below could not be made, and are left
    // as they are made: with the mode, less what the mask of the host takes.
    if let Some(above) = folder
        .parent()
        .filter(|above| !above.as_os_str().is_empty())
    {
        fs::DirBuilder::new()
            .recursive(true)
            .mode((mode | 0o300) & 0o777)
            .create(above)
            .map_err(|error| failed(path, &error))?;
    }
    match fs::DirBuilder::new().mode(mode & 0o777).create(folder) {
        // The folder itself is given the mode whole: the mask of the host took bits
        // away, and a mode says more than the system takes when it makes a folder.
        Ok(()) => fs::set_permissions(folder, fs::Permissions::from_mode(mode))
            .map_err(|error| failed(path, &error)),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists && folder.is_dir() => Ok(()),
        Err(error) => Err(failed(path, &error)),
    }
}

/// `file.temp`: a new file or a new folder whose name begins with `prefix`, in the
/// folder `under` or in the system's folder for such files. It is made with a mode
/// that only the person has: the system's folder is one that every user of the
/// machine reads.
pub(crate) fn temp(dir: bool, prefix: &str, under: Option<&str>) -> Fallible<PathBuf> {
    if prefix.contains('/') {
        return Err(Failure::new(
            FailureCode::BadArguments,
            "`prefix` is the beginning of a name, and holds no `/`",
        ));
    }
    let folder = under.map_or_else(std::env::temp_dir, PathBuf::from);
    for _ in 0..64 {
        let path = folder.join(format!("{prefix}{:016x}", nonce()));
        let made = if dir {
            fs::DirBuilder::new().mode(0o700).create(&path)
        } else {
            File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&path)
                .map(|_| ())
        };
        match made {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(&folder.display().to_string(), &error)),
        }
    }
    Err(io_failure(format!(
        "no name is free in {}",
        folder.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A recording has these words: with others the signal in one that was made before would
    /// be a failure like any other.
    #[test]
    fn what_a_signal_lets_go_of_is_known_by_its_words() {
        let words = "the run is being ended by a signal";
        assert!(was_let_go(&Err(Failure::new(FailureCode::Limit, words))));
        assert!(was_let_go(&Err(let_go())));
    }

    #[test]
    fn a_name_fits_a_part_of_a_pattern() {
        assert!(fits("*.md", "a.md") && fits("*", "a") && fits("a?c", "abc"));
        assert!(fits("*a*b*", "xxaxxbxx") && fits("**", "anything") && fits("", ""));
        assert!(!fits("*.md", "a.txt") && !fits("a?c", "ac") && !fits("a", "ab"));
        // A name that begins with a dot fits only a part that does.
        assert!(!fits("*", ".git") && fits(".*", ".git") && fits(".g?t", ".git"));
        assert!(fits("*é*", "café") && fits("?", "é"));
        // A long name against many stars is gone through once.
        assert!(!fits(&"*a".repeat(40), &"a".repeat(39)));
    }

    /// Between the look at a path and the open another file may come to stand there.
    #[test]
    fn what_was_opened_is_asked_what_it_is_and_not_its_path() {
        let (reads, _writes) = io::pipe().expect("a pipe");
        let pipe = ToRead::of_open("a", File::from(std::os::fd::OwnedFd::from(reads)));
        assert!(pipe.expect("a pipe is read").is_waited_for);
        let folder = Folder::new();
        fs::write(folder.0.join("a"), "text").expect("a file");
        let file = ToRead::of_open("a", File::open(folder.0.join("a")).expect("the file"));
        assert!(!file.expect("a file is read").is_waited_for);
        let refused = ToRead::of_open("a", File::open(&folder.0).expect("the folder"));
        let refused = refused.expect_err("a folder is no file");
        assert_eq!(refused.code, FailureCode::NotThere);
        assert_eq!(refused.message, "a is a folder, and no file");
    }

    /// A folder that is the test's own, and goes with it.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            let made = temp(true, "cotl-files-", None).expect("a folder");
            Self(made)
        }

        fn at(&self, path: &str) -> String {
            self.0.join(path).to_str().expect("a path").to_owned()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Where a part of a folder is mounted elsewhere, no path says that a copy lies in
    /// what is copied. A test cannot mount, so a folder that is there already stands for
    /// the one that the copy makes.
    #[test]
    fn a_copy_stops_where_it_comes_upon_what_it_makes() {
        let folder = Folder::new();
        fs::create_dir_all(folder.at("a/deep/made")).unwrap();
        fs::write(folder.at("a/in.txt"), "x").unwrap();
        let about = |path: &str| fs::symlink_metadata(folder.at(path)).unwrap();
        let made = Some(identity(&about("a/deep/made")));
        let copied = |to: &str, made| {
            let (from, to) = (folder.at("a"), folder.at(to));
            copy_tree(Path::new(&from), &about("a"), Path::new(&to), made)
        };
        assert!(matches!(copied("b", made), Err(Stopped::AtItself)));
        assert!(!folder.0.join("b/deep/made").exists());
        assert!(copied("c", None).is_ok());
        assert!(folder.0.join("c/deep/made").is_dir());
    }

    /// Between two file systems a move is a copy and a removal, and takes a link as the
    /// system takes it on one: the link, and not what it leads to.
    #[test]
    fn a_move_between_two_file_systems_takes_a_link_as_a_link() {
        let folder = Folder::new();
        fs::create_dir(folder.at("a")).unwrap();
        std::os::unix::fs::symlink("a", folder.at("link")).unwrap();
        let about = fs::symlink_metadata(folder.at("link")).unwrap();
        copy_apart(&folder.at("link"), &about, &folder.at("moved")).unwrap();
        assert_eq!(fs::read_link(folder.at("moved")).unwrap(), Path::new("a"));
    }

    #[test]
    fn an_entry_has_the_name_that_its_folder_says() {
        let folder = Folder::new();
        fs::write(folder.at("a.txt"), "x").unwrap();
        assert!(is_an_entry(&folder.at("a.txt")));
        assert!(!is_an_entry(&folder.at("A.txt")));
        // What cannot be read is taken to have it, so that nothing is moved onto it.
        assert!(is_an_entry(&folder.at("nowhere/a.txt")));
        assert!(is_an_entry(&folder.at("..")));
    }

    #[test]
    fn a_mode_is_octal_digits() {
        assert_eq!(mode_of("644").unwrap(), 0o644);
        assert_eq!(mode_of("0755").unwrap(), 0o755);
        for wrong in ["", "8", "rw", "77777", "+x", "-1"] {
            assert_eq!(mode_of(wrong).unwrap_err().code, FailureCode::BadArguments);
        }
    }
}
