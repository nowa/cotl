//! The pack `files`: what this host adds to the standard pack `file` (RFC 0018, "The
//! pack files"). Its facts read, and its actions write, copy, move, remove and make.
//!
//! A path that does not begin with `/` is taken from the folder that the script was
//! started in, which is the folder of the host's process: the host never leaves it.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use cotl_core::{Failure, FailureCode, Fallible, Limits, Record, Time, Value};

use crate::programs::nonce;
use crate::sys;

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

/// `file.sha256(path)`: the hash of the bytes of a file, as 64 hexadecimal digits.
pub(crate) fn sha256(path: &str) -> Fallible<Value> {
    if path.is_empty() {
        return Err(Failure::new(
            FailureCode::NotThere,
            "no file has an empty path",
        ));
    }
    let mut file = File::open(path).map_err(|error| unread(path, &error))?;
    if file.metadata().is_ok_and(|about| about.is_dir()) {
        return Err(Failure::new(
            FailureCode::NotThere,
            format!("{path} is a folder, and no file"),
        ));
    }
    let mut hash = Sha256::new();
    let mut room = vec![0u8; 1 << 16];
    loop {
        // A file of any size: a signal ends the reading between two pieces.
        if let Some(ended) = ended() {
            return Err(ended);
        }
        match file.read(&mut room) {
            Ok(0) => break,
            Ok(read) => hash.take(&room[..read]),
            Err(error) if error.kind() == ErrorKind::Interrupted => {}
            Err(error) => return Err(unread(path, &error)),
        }
    }
    let digits: String = hash
        .end()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(Value::text(digits))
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

/// The hash of some bytes, as 64 hexadecimal digits.
pub fn sha256_of(bytes: &[u8]) -> String {
    let mut hash = Sha256::new();
    hash.take(bytes);
    hash.end()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// SHA-256, as FIPS 180-4 has it.
struct Sha256 {
    state: [u32; 8],
    /// The bytes that do not fill a block yet.
    rest: Vec<u8>,
    bytes: u64,
}

const ROUNDS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            rest: Vec::with_capacity(64),
            bytes: 0,
        }
    }

    fn take(&mut self, mut bytes: &[u8]) {
        self.bytes += bytes.len() as u64;
        if !self.rest.is_empty() {
            let wanted = (64 - self.rest.len()).min(bytes.len());
            self.rest.extend_from_slice(&bytes[..wanted]);
            bytes = &bytes[wanted..];
            if self.rest.len() < 64 {
                return;
            }
            let block: [u8; 64] = self.rest[..].try_into().expect("a block of 64 bytes");
            self.block(&block);
            self.rest.clear();
        }
        let (blocks, rest) = bytes.as_chunks::<64>();
        for block in blocks {
            self.block(block);
        }
        self.rest.extend_from_slice(rest);
    }

    fn block(&mut self, block: &[u8; 64]) {
        let mut words = [0u32; 64];
        for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for at in 16..64 {
            let (a, b) = (words[at - 15], words[at - 2]);
            let small = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
            let large = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
            words[at] = words[at - 16]
                .wrapping_add(small)
                .wrapping_add(words[at - 7])
                .wrapping_add(large);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for at in 0..64 {
            let big_e = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let chosen = (e & f) ^ (!e & g);
            let one = h
                .wrapping_add(big_e)
                .wrapping_add(chosen)
                .wrapping_add(ROUNDS[at])
                .wrapping_add(words[at]);
            let big_a = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let most = (a & b) ^ (a & c) ^ (b & c);
            let two = big_a.wrapping_add(most);
            (h, g, f, e, d, c, b, a) =
                (g, f, e, d.wrapping_add(one), c, b, a, one.wrapping_add(two));
        }
        for (state, add) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *state = state.wrapping_add(add);
        }
    }

    fn end(mut self) -> [u8; 32] {
        let bits = self.bytes.wrapping_mul(8);
        let mut last = std::mem::take(&mut self.rest);
        last.push(0x80);
        while last.len() % 64 != 56 {
            last.push(0);
        }
        last.extend_from_slice(&bits.to_be_bytes());
        for block in last.as_chunks::<64>().0 {
            self.block(block);
        }
        let mut out = [0u8; 32];
        for (bytes, word) in out.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        out
    }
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
    let absolute = pattern.starts_with('/');
    let mut parts: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
    // `**` after `**` says nothing more. At the end of a pattern `**` is every name
    // below, as `**/*` is: taken as no folder or any folders alone, it would leave
    // nothing to fit a name.
    parts.dedup_by(|part, before| *part == "**" && *before == "**");
    if parts.last() == Some(&"**") {
        parts.push("*");
    }
    let mut found: Vec<String> = Vec::new();
    if let Some(first) = parts.first() {
        let at: &[usize] = if *first == "**" { &[0, 1] } else { &[0] };
        let (folder, shown) = if absolute { ("/", "/") } else { (".", "") };
        Pattern { parts, limits }.walk(Path::new(folder), shown, at, &mut found)?;
    }
    found.sort_unstable();
    // Every folder is gone through once, so nothing was found twice.
    debug_assert!(found.windows(2).all(|pair| pair[0] != pair[1]));
    Ok(Value::list(found.into_iter().map(Value::text).collect()))
}

/// The names of a folder as texts, without those that are not UTF-8: such a name is no
/// text that a pattern could give back.
fn names(folder: &Path) -> Vec<(String, bool)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut names: Vec<(String, bool)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            // A link to a folder is gone into as the folder is, by a part that is
            // written; `**` does not follow it, so that no path is gone round.
            let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
            Some((name, is_dir))
        })
        .collect();
    names.sort_unstable();
    names
}

/// Whether a part of a pattern is a name as it is written, with no `*` and no `?`.
fn written(part: &str) -> bool {
    !part.contains(['*', '?'])
}

/// A pattern as its parts. No `**` follows another, and none is the last part.
struct Pattern<'a> {
    parts: Vec<&'a str>,
    limits: Limits,
}

impl Pattern<'_> {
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
        found: &mut Vec<String>,
    ) -> Fallible<()> {
        // A tree of any size: a signal ends the walk between two folders.
        if let Some(ended) = ended() {
            return Err(ended);
        }
        let parts = &self.parts;
        let joined = |name: &str| {
            if shown.is_empty() || shown.ends_with('/') {
                format!("{shown}{name}")
            } else {
                format!("{shown}/{name}")
            }
        };
        // The folder is read where a part with `*` or `?` is tried in it. A part that
        // is a name is looked for: no folder is read for it, and it finds `..`, and a
        // name in a folder that may be gone into and not read.
        let mut names = if at.iter().any(|&place| !written(parts[place])) {
            names(folder)
        } else {
            Vec::new()
        };
        let read = names.len();
        for &place in at {
            let part = parts[place];
            let among_read = names[..read]
                .binary_search_by(|(name, _)| name.as_str().cmp(part))
                .is_ok();
            let looked_for = names[read..].iter().any(|(name, _)| name == part);
            if written(part)
                && !among_read
                && !looked_for
                && folder.join(part).symlink_metadata().is_ok()
            {
                names.push((part.to_string(), false));
            }
        }
        for (number, (name, is_folder)) in names.iter().enumerate() {
            let was_read = number < read;
            let mut whole = false;
            let mut next: Vec<usize> = Vec::new();
            for &place in at {
                let part = parts[place];
                if part == "**" {
                    // No folder, or any folders: the part after it was tried here,
                    // and both are tried in each folder below. A link is not followed,
                    // so that no path is gone round, and a folder whose name begins
                    // with a dot is not gone into.
                    if was_read && *is_folder && !name.starts_with('.') {
                        next.extend([place, place + 1]);
                    }
                    continue;
                }
                let fit = if written(part) {
                    part == name
                } else {
                    was_read && fits(part, name)
                };
                if !fit {
                    continue;
                }
                if place + 1 == parts.len() {
                    whole = true;
                    continue;
                }
                next.push(place + 1);
                if parts[place + 1] == "**" {
                    next.push(place + 2);
                }
            }
            if whole {
                if found.len() as u64 >= self.limits.list {
                    return Err(Failure::new(
                        FailureCode::Limit,
                        format!(
                            "more paths fit than a list may hold here, {}",
                            self.limits.list
                        ),
                    ));
                }
                found.push(joined(name));
            }
            if next.is_empty() {
                continue;
            }
            // A link to a folder is gone into as the folder is, by a part that is
            // written: what came by `**` alone came through a folder that is none.
            let path = folder.join(name);
            if !(was_read && *is_folder) && !path.is_dir() {
                continue;
            }
            next.sort_unstable();
            next.dedup();
            self.walk(&path, &joined(name), &next, found)?;
        }
        Ok(())
    }
}

/// A mode as a script writes it, in octal digits: `"644"`.
fn mode_of(written: &str) -> Fallible<u32> {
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

/// `file.write`: the file holds the text. Without `append`, it is written beside the
/// file and put in its place, so that no reader sees half of it.
pub(crate) fn write(path: &str, text: &str, append: bool, mode: Option<&str>) -> Fallible<()> {
    let mode = mode.map(mode_of).transpose()?;
    // Where the path is a link, the file that it leads to is the one written.
    let target = match fs::symlink_metadata(path) {
        Ok(about) if about.file_type().is_symlink() => {
            fs::canonicalize(path).map_err(|error| failed(path, &error))?
        }
        _ => PathBuf::from(path),
    };
    // A file that is given a mode has it before it holds the text, and a new one is
    // made with no more than it: the text is never in a file that more may read than
    // the mode says.
    let exact = |file: &File, mode: u32| file.set_permissions(fs::Permissions::from_mode(mode));
    if append {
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
            file.write_all(text.as_bytes())
        })();
        return written.map_err(|error| failed(path, &error));
    }
    if target.is_dir() {
        return Err(io_failure(format!("{path} is a folder, and no file")));
    }
    // A file that was there keeps its mode, and a new one has the system's.
    let kept = fs::metadata(&target)
        .ok()
        .map(|about| about.mode() & 0o7777);
    let wanted = mode.or(kept);
    let whole = beside(&target);
    let written = (|| {
        let mut options = File::options();
        options.write(true).create_new(true);
        if wanted.is_some() {
            // For the person alone, until it has its mode.
            options.mode(0o600);
        }
        let mut file = options.open(&whole)?;
        if let Some(mode) = wanted {
            exact(&file, mode)?;
        }
        file.write_all(text.as_bytes())?;
        drop(file);
        fs::rename(&whole, &target)
    })();
    written.map_err(|error| {
        let _ = fs::remove_file(&whole);
        failed(path, &error)
    })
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
        Err(Stopped::Failed(error)) => Err(ended().unwrap_or_else(|| failed(to, &error))),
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
            .map_err(|error| failed(to, &error));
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
        Err(error) => Err(failed(to, &error)),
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
    fn the_hash_is_that_of_the_standard() {
        let hash = |bytes: &[u8]| -> String {
            let mut hash = Sha256::new();
            // In pieces of every length, so that a block is filled in every way.
            for piece in bytes.chunks(7) {
                hash.take(piece);
            }
            hash.end()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect()
        };
        assert_eq!(
            hash(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hash(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hash(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hash(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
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
