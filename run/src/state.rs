//! What a host keeps (RFC 0019, "State"; RFC 0017, "The language: steps", "The
//! language: rules" and "The language: limits"): the kept values of each file and its
//! runs that wait, in a folder of the user's that one host uses at a time.
//!
//! The folder has a file that says what it is, `cotl-state`, with the number of the
//! form in which the rest is written. The host holds that file locked for as long as
//! it runs. Beside it stands one file for each file of cotl that has something kept,
//! named by the hash of the name under which that file is loaded. It holds one record,
//! with the kept values and the runs, so that what a run set and where it waits are
//! written as one. The record is
//! written out as a value goes from one run to another ([`cotl_core::Sent`]): a form
//! that holds every value that a run can make, however deep it is and whatever it
//! shares, each kind as it is, and that is read with nothing taken on trust.
//!
//! A file of state is written anew as a whole, beside the one that is there, made sure
//! of on the disk, and then put in its place. So the file that is there is whole at
//! every moment, whenever the host or the machine ends.

use crate::tables::HashMap;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use cotl_core::{Failure, FailureCode, Fallible, Record, Sent, Value, kept_size};

use crate::files;
use crate::told;

/// The number of the form in which a folder is written.
const FORM: u32 = 0;
/// The file that says what the folder is, and that a host holds locked.
const MARK: &str = "cotl-state";

/// What is kept for one file of cotl.
struct Kept {
    /// Where it is written.
    path: PathBuf,
    /// The kept values that were set, in the order in which they first were, each
    /// with what it counts as.
    values: Vec<(String, Value, u64)>,
    /// The runs of the file that wait, each under the number that the host gave it,
    /// as it is written, and with what it counts as.
    runs: Vec<(u64, Value, u64)>,
    /// The runs that were read when the host took the file, until the host takes
    /// them up: they stay written until then.
    read: Vec<Value>,
    /// Whether what is written is no longer what is kept.
    changed: bool,
}

impl Kept {
    /// What is kept for the file counts as, toward what the place keeps for a file.
    fn counts_as(&self) -> u64 {
        let values = self.values.iter().map(|(_, _, size)| size);
        let runs = self.runs.iter().map(|(_, _, size)| size);
        values
            .chain(runs)
            .fold(0, |all, size| all.saturating_add(*size))
    }
}

/// The folder of a host that keeps, and what it keeps there.
pub(crate) struct State {
    folder: PathBuf,
    /// The file that says what the folder is. It is held locked until the host ends.
    /// A host that works its runs out holds none: it reads the folder, and takes it
    /// from no other host.
    _mark: Option<File>,
    /// Whether the host works its runs out: nothing is written then.
    dry: bool,
    /// What is kept for each file, by the name under which it is loaded.
    files: HashMap<String, Kept>,
    /// The files in the order in which the host took them, which is the order in
    /// which they are written: the files of the host first, each with its runs that
    /// wait, and then the files that those use.
    order: Vec<String>,
    /// The bytes that are kept for one file at the most.
    most: u64,
    /// Whether something was set since the files were last written.
    changed: bool,
    /// Whether the last writing failed, and was told.
    failing: bool,
    /// For a test: how often the folder was written.
    #[cfg(test)]
    writes: u32,
}

impl State {
    /// Takes a folder for one host. It is made where it is not there, for the user
    /// alone. A folder that another host uses, one that is written in another form,
    /// and one that holds other things than a host's are refused, and nothing in them
    /// is changed.
    pub(crate) fn open(folder: &Path, most: u64) -> Result<Self, String> {
        if !folder.exists() {
            let mut make = fs::DirBuilder::new();
            make.recursive(true).mode(0o700);
            make.create(folder)
                .map_err(|error| format!("the folder cannot be made: {error}"))?;
        }
        let mark = folder.join(MARK);
        // An empty folder becomes a host's. One with other things in it, and no mark,
        // is none: a person who names such a folder by mistake finds nothing written
        // there. The folder is looked at once for both, so that the mark of a host
        // which takes the same folder at this moment is never one of the other things:
        // the lock below then says which of the two has the folder.
        let inside = fs::read_dir(folder).map_err(|error| format!("it is not read: {error}"))?;
        let names: Vec<_> = inside.flatten().map(|entry| entry.file_name()).collect();
        if !names.is_empty() && !names.iter().any(|name| name == MARK) {
            return Err(format!(
                "the folder holds other things, and no `{MARK}`: a host keeps its state in a folder that a host made, or in an empty one"
            ));
        }
        let mut open = OpenOptions::new();
        open.read(true).write(true).create(true).mode(0o600);
        let mut mark = open
            .open(&mark)
            .map_err(|error| format!("`{MARK}` is not opened: {error}"))?;
        match mark.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err("another host uses the folder".to_owned());
            }
            Err(TryLockError::Error(error)) => {
                return Err(format!("`{MARK}` is not locked: {error}"));
            }
        }
        let mut said = String::new();
        mark.read_to_string(&mut said)
            .map_err(|error| format!("`{MARK}` is not read: {error}"))?;
        let ours = format!("cotl state {FORM}\n");
        if said.is_empty() {
            let written = mark
                .write_all(ours.as_bytes())
                .and_then(|()| mark.sync_all());
            written.map_err(|error| format!("`{MARK}` is not written: {error}"))?;
        } else if said != ours {
            let first = said.lines().next().unwrap_or_default();
            let first: String = first.chars().take(40).collect();
            return Err(format!(
                "the folder is written in a form that this host does not read: its `{MARK}` says `{first}`, and this host writes `cotl state {FORM}`"
            ));
        }
        Ok(Self {
            folder: folder.to_owned(),
            _mark: Some(mark),
            dry: false,
            files: HashMap::default(),
            order: Vec::new(),
            most,
            changed: false,
            failing: false,
            #[cfg(test)]
            writes: 0,
        })
    }

    /// Reads a folder for a host that works its runs out and does nothing
    /// (`cotl serve --dry`). The folder is not made, not taken and never written: a
    /// host that runs may use it at the same time, and each of its files is whole
    /// whenever it is read. A folder that is not there keeps nothing. One that is of
    /// another form, or no host's, is refused as [`State::open`] refuses it.
    pub(crate) fn look(folder: &Path, most: u64) -> Result<Self, String> {
        let looked = Self {
            folder: folder.to_owned(),
            _mark: None,
            dry: true,
            files: HashMap::default(),
            order: Vec::new(),
            most,
            changed: false,
            failing: false,
            #[cfg(test)]
            writes: 0,
        };
        if !folder.exists() {
            return Ok(looked);
        }
        let ours = format!("cotl state {FORM}\n");
        match fs::read_to_string(folder.join(MARK)) {
            // An empty mark is that of a host which takes the folder at this moment,
            // and has kept nothing yet.
            Ok(said) if said == ours || said.is_empty() => Ok(looked),
            Ok(said) => {
                let first: String = said
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(40)
                    .collect();
                Err(format!(
                    "the folder is written in a form that this host does not read: its `{MARK}` says `{first}`, and this host writes `cotl state {FORM}`"
                ))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let mut inside =
                    fs::read_dir(folder).map_err(|error| format!("it is not read: {error}"))?;
                match inside.next() {
                    None => Ok(looked),
                    Some(_) => Err(format!(
                        "the folder holds other things, and no `{MARK}`: a host keeps its state in a folder that a host made, or in an empty one"
                    )),
                }
            }
            Err(error) => Err(format!("`{MARK}` is not read: {error}")),
        }
    }

    /// Takes a file of cotl, by the name under which it is loaded, with the names of
    /// its `keep`s: what was kept for it is read, and what was kept under a name that
    /// no `keep` of the file has any more is let go.
    pub(crate) fn file(&mut self, known: &str, keeps: &[&str]) -> Result<(), String> {
        if self.files.contains_key(known) {
            return Ok(());
        }
        let hash: String = files::sha256_of(known.as_bytes());
        let path = self.folder.join(format!("{hash}.state"));
        let mut kept = Kept {
            path,
            values: Vec::new(),
            runs: Vec::new(),
            read: Vec::new(),
            changed: false,
        };
        let shown = kept.path.display().to_string();
        match fs::read(&kept.path) {
            Ok(bytes) => {
                let no_state = || format!("{shown} is no state of the file {known}");
                let mut rest = &bytes[..];
                let read = Sent::read(&mut rest).filter(|_| rest.is_empty());
                let Some(Value::Record(record)) = read.map(Sent::value) else {
                    return Err(no_state());
                };
                let of = record.get_str("file");
                let values = record.get_str("kept");
                let (Some(Value::Text(of)), Some(Value::Record(values))) = (of, values) else {
                    return Err(no_state());
                };
                if of.as_str() != known {
                    return Err(no_state());
                }
                for (name, value) in values.iter() {
                    if keeps.contains(&name.as_str()) {
                        let size = self.counted(name.as_str(), value);
                        let name = name.as_str().to_owned();
                        kept.values.push((name, value.clone(), size));
                    } else {
                        kept.changed = true;
                        self.changed = true;
                    }
                }
                match record.get_str("runs") {
                    None => {}
                    Some(Value::List(runs)) => kept.read = runs.iter().cloned().collect(),
                    Some(_) => return Err(no_state()),
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{shown}: {error}")),
        }
        self.files.insert(known.to_owned(), kept);
        self.order.push(known.to_owned());
        Ok(())
    }

    /// What a kept value counts as: its name, and the bytes of its JSON. One that is
    /// more than the place keeps is such a value only where a file of state was not
    /// written by a host at this place, and it counts as what it is all the same:
    /// the count takes the time of what the file holds, each thing once, however
    /// often the value holds it, and ends at the largest number where the value is
    /// more than a number says.
    fn counted(&self, name: &str, value: &Value) -> u64 {
        let size = kept_size(value, u64::MAX).unwrap_or(u64::MAX);
        (name.len() as u64).saturating_add(size)
    }

    /// What the value that is kept under a name counts as, without its name, where
    /// that is more than the place keeps for a file: a `set` that makes such a value
    /// no larger is taken, so the value that is set is counted up to this.
    pub(crate) fn kept_past(&self, file: &str, name: &str) -> Option<u64> {
        let values = &self.files.get(file)?.values;
        let (_, _, size) = values.iter().find(|(of, _, _)| of == name)?;
        let size = size.saturating_sub(name.len() as u64);
        (size > self.most).then_some(size)
    }

    /// The kept value of a file under a name, where one was set.
    pub(crate) fn kept(&self, file: &str, name: &str) -> Option<Value> {
        let values = &self.files.get(file)?.values;
        let found = values.iter().find(|(of, _, _)| of == name);
        found.map(|(_, value, _)| value.clone())
    }

    /// A `set` of a kept value: `size` is the bytes of its JSON. What would make the
    /// kept values of the file more than the place keeps for a file is refused with
    /// `limit`, and what was kept stays; what makes them less is never refused.
    pub(crate) fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        let most = self.most;
        let Some(kept) = self.files.get_mut(file) else {
            return Err(Failure::new(
                FailureCode::Refused,
                format!("the host keeps nothing for the file {file}"),
            ));
        };
        let size = (name.len() as u64).saturating_add(size);
        let at = kept.values.iter().position(|(of, _, _)| of == name);
        let before = at.map_or(0, |at| kept.values[at].2);
        let all = kept.counts_as();
        if size > before && (all - before).saturating_add(size) > most {
            return Err(Failure::new(
                FailureCode::Limit,
                format!(
                    "with this `{name}` what is kept for the file would be more than the {most} bytes that the place keeps for a file"
                ),
            ));
        }
        match at {
            Some(at) => (kept.values[at].1, kept.values[at].2) = (value, size),
            None => kept.values.push((name.to_owned(), value, size)),
        }
        kept.changed = true;
        self.changed = true;
        Ok(())
    }

    /// The runs of a file that waited when the host before this one ended, as they
    /// were written. The host takes them up, each once: it makes each again and
    /// writes it down anew, or lets it go.
    pub(crate) fn waited(&mut self, file: &str) -> Vec<Value> {
        let Some(kept) = self.files.get_mut(file) else {
            return Vec::new();
        };
        if !kept.read.is_empty() {
            kept.changed = true;
            self.changed = true;
        }
        std::mem::take(&mut kept.read)
    }

    /// A run of a file waits: it is written down, under the number that the host
    /// gave it. It counts as the bytes of its JSON. One that would make what is kept
    /// for the file more than the place keeps for a file is refused with `limit`.
    pub(crate) fn waits(&mut self, file: &str, id: u64, run: Value) -> Fallible<()> {
        let most = self.most;
        let Some(kept) = self.files.get_mut(file) else {
            return Err(Failure::new(
                FailureCode::Refused,
                format!("the host keeps nothing for the file {file}"),
            ));
        };
        let all = kept.counts_as();
        let size = kept_size(&run, most).filter(|size| all.saturating_add(*size) <= most);
        let Some(size) = size else {
            return Err(Failure::new(
                FailureCode::Limit,
                format!(
                    "with this run that waits, what is kept for the file would be more than the {most} bytes that the place keeps for a file"
                ),
            ));
        };
        kept.runs.push((id, run, size));
        kept.changed = true;
        self.changed = true;
        Ok(())
    }

    /// A run of a file waits no longer where it was written down: it goes on, or it
    /// has ended. What was written of it is let go.
    pub(crate) fn goes_on(&mut self, file: &str, id: u64) {
        let Some(kept) = self.files.get_mut(file) else {
            return;
        };
        let before = kept.runs.len();
        kept.runs.retain(|(of, _, _)| *of != id);
        if kept.runs.len() != before {
            kept.changed = true;
            self.changed = true;
        }
    }

    /// For a test: how often the folder was written.
    #[cfg(test)]
    pub(crate) fn writes(&self) -> u32 {
        self.writes
    }

    /// Whether something was set that the folder has not got yet. A host that works
    /// its runs out writes nothing, and so owes nothing.
    pub(crate) fn owes(&self) -> bool {
        self.changed && !self.dry
    }

    /// Writes what was set since the last time, where anything was. What cannot be
    /// written is told once, until it can be written again, and stays to be written
    /// the next time: the host goes on with what it keeps in memory.
    pub(crate) fn written(&mut self) {
        if !self.changed || self.dry {
            return;
        }
        match self.write() {
            Ok(()) => (self.changed, self.failing) = (false, false),
            Err(why) => {
                if !std::mem::replace(&mut self.failing, true) {
                    told::host(&format!(
                        "cotl serve: what is kept is not written, and is tried again: {why}"
                    ));
                }
            }
        }
    }

    /// Writes each file of which something was set since it was last written. What
    /// cannot be written stays to be written the next time.
    ///
    /// Two files are not written as one. A run is written with the kept values of
    /// its own file, and before a file that it uses: a host that is killed between
    /// the two has the run where it waits now, and has lost what an action of the
    /// used file set on the way there. The other order would have the run where it
    /// waited before, and its steps from there done a second time.
    fn write(&mut self) -> Result<(), String> {
        let mut failed = None;
        let mut any = false;
        for known in &self.order {
            let Some(kept) = self.files.get_mut(known) else {
                continue;
            };
            if !kept.changed {
                continue;
            }
            match written(known, kept) {
                Ok(()) => (kept.changed, any) = (false, true),
                Err(error) => {
                    failed.get_or_insert_with(|| format!("{}: {error}", kept.path.display()));
                }
            }
        }
        if any {
            #[cfg(test)]
            {
                self.writes += 1;
            }
            // The names of the files are made sure of as their bytes were.
            let folder = File::open(&self.folder).and_then(|folder| folder.sync_all());
            if let Err(error) = folder {
                failed.get_or_insert_with(|| format!("{}: {error}", self.folder.display()));
            }
        }
        failed.map_or(Ok(()), Err)
    }
}

/// Writes what is kept for one file, as a whole: beside the file that is there, and
/// then in its place. A file for which nothing is kept, and of which no run waits, is
/// removed.
fn written(known: &str, kept: &Kept) -> std::io::Result<()> {
    if kept.values.is_empty() && kept.runs.is_empty() && kept.read.is_empty() {
        return match fs::remove_file(&kept.path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let mut values = Record::default();
    for (name, value, _) in &kept.values {
        values.set(name.as_str().into(), value.clone());
    }
    let mut record = Record::default();
    record.set("file".into(), Value::text(known));
    record.set("kept".into(), Value::Record(values));
    // The runs that the host has not taken up yet stay written as they were read.
    let waiting = kept.runs.iter().map(|(_, run, _)| run);
    let runs: Vec<Value> = kept.read.iter().chain(waiting).cloned().collect();
    if !runs.is_empty() {
        record.set("runs".into(), Value::list(runs));
    }
    let mut bytes = Vec::new();
    Sent::of(&Value::Record(record)).write(&mut bytes);
    let mut beside = kept.path.clone().into_os_string();
    beside.push(".new");
    let beside = PathBuf::from(beside);
    let mut open = OpenOptions::new();
    open.write(true).create(true).truncate(true).mode(0o600);
    let mut file = open.open(&beside)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&beside, &kept.path)
}

/// Opens a folder that a host of this process has just let go, for the tests.
///
/// A program that another test starts is, between its fork and its exec, a copy of
/// this process with every descriptor that was open then, the folder's mark among
/// them, and the lock on the mark is held for as long as a copy of its descriptor is
/// open. So a folder that a test let go is another host's for a moment more where a
/// test beside it starts a program, and the opening is tried again until that program
/// has become itself.
#[cfg(test)]
pub(crate) fn open_let_go(folder: &Path, most: u64) -> Result<State, String> {
    let mut tries = 0;
    loop {
        match State::open(folder, most) {
            Err(error) if tries < 1000 && error == "another host uses the folder" => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            opened => return opened,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own under the system's, which is removed when the test ends.
    /// With it a test holds `sys::alone`: a host lets a folder go and another takes
    /// it at once, which no start of a program may stand beside.
    struct Scratch(PathBuf, #[allow(dead_code)] crate::sys::Alone);

    impl Scratch {
        fn new(name: &str) -> Self {
            let alone = crate::sys::alone();
            let folder =
                std::env::temp_dir().join(format!("cotl-state-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Self(folder, alone)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn shown(value: Option<Value>) -> String {
        let mut out = String::new();
        match value {
            Some(value) => cotl_core::ops::write(&value, &mut out),
            None => out.push_str("nothing"),
        }
        out
    }

    fn keep(state: &mut State, file: &str, name: &str, value: Value) -> Fallible<()> {
        let size = kept_size(&value, u64::MAX).expect("a size");
        state.keep(file, name, value, size)
    }

    #[test]
    fn what_is_kept_is_there_for_the_next_host() {
        let scratch = Scratch::new("next");
        let folder = scratch.0.join("deep").join("state");
        let deep = {
            // A value deeper than a file may write one, which holds one list twice.
            let mut value = Value::list(vec![Value::Int(1)]);
            for _ in 0..200 {
                value = Value::list(vec![value]);
            }
            Value::list(vec![value.clone(), value])
        };
        {
            let mut state = State::open(&folder, 1 << 20).expect("the folder");
            state
                .file("/rules/a.cotl", &["count", "deep", "gone"])
                .expect("the file");
            state.file("/rules/b.cotl", &["count"]).expect("the file");
            keep(&mut state, "/rules/a.cotl", "count", Value::Int(3)).expect("kept");
            keep(&mut state, "/rules/a.cotl", "deep", deep.clone()).expect("kept");
            keep(&mut state, "/rules/a.cotl", "gone", Value::text("x")).expect("kept");
            keep(&mut state, "/rules/b.cotl", "count", Value::Int(7)).expect("kept");
            assert_eq!(shown(state.kept("/rules/a.cotl", "count")), "3");
            state.write().expect("written");
        }
        let mut state = open_let_go(&folder, 1 << 20).expect("the folder again");
        // The file has no `keep gone` any more.
        state
            .file("/rules/a.cotl", &["count", "deep"])
            .expect("the file");
        state.file("/rules/b.cotl", &["count"]).expect("the file");
        assert_eq!(shown(state.kept("/rules/a.cotl", "count")), "3");
        assert_eq!(shown(state.kept("/rules/b.cotl", "count")), "7");
        assert_eq!(shown(state.kept("/rules/a.cotl", "gone")), "nothing");
        assert_eq!(
            shown(state.kept("/rules/a.cotl", "deep")),
            shown(Some(deep))
        );
        // Nothing stands beside the files that are written, and each is the user's.
        let mut names: Vec<String> = fs::read_dir(&folder)
            .expect("the folder")
            .map(|entry| {
                entry
                    .expect("an entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        names.sort();
        assert_eq!(names.len(), 3);
        assert!(names.contains(&MARK.to_owned()));
        assert!(
            names
                .iter()
                .all(|name| name == MARK || name.ends_with(".state"))
        );
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).expect("there").permissions().mode() & 0o777;
        assert_eq!(mode(&folder), 0o700);
        for name in &names {
            assert_eq!(mode(&folder.join(name)), 0o600);
        }
    }

    #[test]
    fn one_host_uses_a_folder_at_a_time() {
        let scratch = Scratch::new("one");
        let first = State::open(&scratch.0, 1 << 20).expect("the folder");
        let second = State::open(&scratch.0, 1 << 20).err();
        assert_eq!(second.as_deref(), Some("another host uses the folder"));
        drop(first);
        assert!(open_let_go(&scratch.0, 1 << 20).is_ok());
    }

    #[test]
    fn a_folder_that_is_no_host_s_is_refused_and_not_changed() {
        let scratch = Scratch::new("other");
        fs::create_dir_all(&scratch.0).expect("made");
        fs::write(scratch.0.join("notes.txt"), "mine").expect("written");
        let refused = State::open(&scratch.0, 1 << 20).err().expect("refused");
        assert!(
            refused.starts_with("the folder holds other things"),
            "{refused}"
        );
        assert_eq!(fs::read_dir(&scratch.0).expect("the folder").count(), 1);
        // A folder of another form is read by no host of this one.
        let scratch = Scratch::new("form");
        fs::create_dir_all(&scratch.0).expect("made");
        fs::write(scratch.0.join(MARK), "cotl state 7\n").expect("written");
        let refused = State::open(&scratch.0, 1 << 20).err().expect("refused");
        assert!(refused.contains("says `cotl state 7`"), "{refused}");
        assert_eq!(
            fs::read(scratch.0.join(MARK)).expect("there"),
            b"cotl state 7\n"
        );
    }

    #[test]
    fn a_folder_that_a_host_is_taking_keeps_nothing_yet() {
        // The mark as a host has it between making it and writing it: a host that
        // only looks reads a folder that keeps nothing, and is not turned away.
        let scratch = Scratch::new("taking");
        fs::create_dir_all(&scratch.0).expect("made");
        fs::write(scratch.0.join(MARK), "").expect("written");
        let looked = State::look(&scratch.0, 1 << 20);
        assert_eq!(looked.err(), None);
        // A host that takes the folder then finds the mark there, and no other thing.
        assert_eq!(State::open(&scratch.0, 1 << 20).err(), None);
    }

    #[test]
    fn a_value_past_what_the_place_keeps_is_counted_and_made_smaller() {
        let scratch = Scratch::new("past");
        let long = Value::list(vec![
            Value::text("x".repeat(30)),
            Value::text("y".repeat(30)),
        ]);
        {
            let mut state = State::open(&scratch.0, 1 << 20).expect("the folder");
            state.file("/a.cotl", &["log"]).expect("read");
            keep(&mut state, "/a.cotl", "log", long).expect("kept");
            state.written();
        }
        // A host at a place that keeps 40 bytes reads the 68 of the list, with the 3
        // of its name, as what they are.
        let mut state = open_let_go(&scratch.0, 40).expect("the folder");
        state.file("/a.cotl", &["log"]).expect("read");
        assert_eq!(state.kept_past("/a.cotl", "log"), Some(68));
        assert_eq!(state.kept_past("/a.cotl", "other"), None);
        // No larger is taken, though it is more than the place keeps; larger is not.
        let less = Value::list(vec![
            Value::text("x".repeat(30)),
            Value::text("y".repeat(20)),
        ]);
        assert!(keep(&mut state, "/a.cotl", "log", less).is_ok());
        assert_eq!(state.kept_past("/a.cotl", "log"), Some(58));
        let more = Value::list(vec![
            Value::text("x".repeat(30)),
            Value::text("y".repeat(21)),
        ]);
        let refused = keep(&mut state, "/a.cotl", "log", more).expect_err("refused");
        assert_eq!(refused.code, FailureCode::Limit);
        // Once it is within what the place keeps, it is past nothing.
        assert!(keep(&mut state, "/a.cotl", "log", Value::text("z")).is_ok());
        assert_eq!(state.kept_past("/a.cotl", "log"), None);
    }

    #[test]
    fn a_value_that_holds_one_thing_many_times_over_is_counted_to_a_number() {
        // A list that holds a list twice, sixty times over: a few hundred bytes as it
        // is written into the folder, and 8 EB of JSON.
        let scratch = Scratch::new("many");
        let mut value = Value::text("x");
        for _ in 0..60 {
            value = Value::list(vec![value.clone(), value]);
        }
        {
            // No host of this tool keeps such a value: the folder is made by hand.
            let mut state = State::open(&scratch.0, 1 << 20).expect("the folder");
            state.file("/a.cotl", &["log"]).expect("read");
            state.keep("/a.cotl", "log", value, 1).expect("kept");
            state.written();
        }
        // It counts as what it is, 7 bytes for each `"x"` with what stands around it
        // and 4 less, and is counted by going through sixty lists and no more.
        let mut state = open_let_go(&scratch.0, 40).expect("the folder");
        state.file("/a.cotl", &["log"]).expect("read");
        assert_eq!(state.kept_past("/a.cotl", "log"), Some(7 * (1 << 60) - 4));
        assert!(keep(&mut state, "/a.cotl", "log", Value::text("z".repeat(50))).is_ok());
        assert_eq!(state.kept_past("/a.cotl", "log"), Some(52));
    }

    #[test]
    fn what_is_kept_for_a_file_is_held_to_the_place() {
        let scratch = Scratch::new("most");
        let mut state = State::open(&scratch.0, 30).expect("the folder");
        state.file("/a.cotl", &["a", "b"]).expect("the file");
        keep(&mut state, "/a.cotl", "a", Value::text("x".repeat(10))).expect("kept");
        keep(&mut state, "/a.cotl", "b", Value::text("y".repeat(10))).expect("kept");
        // 13 and 13 are kept: a third more is refused, and what was kept stays.
        let refused = keep(&mut state, "/a.cotl", "a", Value::text("x".repeat(20)));
        assert_eq!(refused.expect_err("refused").code, FailureCode::Limit);
        assert_eq!(
            shown(state.kept("/a.cotl", "a")),
            format!("\"{}\"", "x".repeat(10))
        );
        // What makes the kept values less is taken.
        keep(&mut state, "/a.cotl", "a", Value::text("")).expect("kept");
        keep(&mut state, "/a.cotl", "b", Value::text("y".repeat(20))).expect("kept");
        // A file that the host did not take keeps nothing.
        let refused = keep(&mut state, "/b.cotl", "a", Value::Int(1));
        assert_eq!(refused.expect_err("refused").code, FailureCode::Refused);
    }

    #[test]
    fn the_runs_that_wait_are_written_with_the_kept_values() {
        let scratch = Scratch::new("runs");
        let run = |at: i64, holds: &str| {
            let mut run = Record::default();
            run.set("at".into(), Value::Int(at));
            run.set("holds".into(), Value::text(holds));
            Value::Record(run)
        };
        let open = |most: u64| {
            let mut state = open_let_go(&scratch.0, most).expect("the folder");
            state.file("/a.cotl", &["a"]).expect("the file");
            state
        };
        {
            let mut state = open(1 << 20);
            keep(&mut state, "/a.cotl", "a", Value::Int(1)).expect("kept");
            state.waits("/a.cotl", 1, run(1, "one")).expect("written");
            state.waits("/a.cotl", 2, run(2, "two")).expect("written");
            // The first goes on, and is written down no longer.
            state.goes_on("/a.cotl", 1);
            state.write().expect("written");
        }
        {
            // A host that writes before it has taken the runs up leaves them written.
            let mut state = open(1 << 20);
            keep(&mut state, "/a.cotl", "a", Value::Int(2)).expect("kept");
            state.write().expect("written");
        }
        {
            let mut state = open(1 << 20);
            assert_eq!(shown(state.kept("/a.cotl", "a")), "2");
            let waited = state.waited("/a.cotl");
            assert_eq!(waited.len(), 1);
            assert_eq!(shown(waited.first().cloned()), "{at: 2, holds: \"two\"}");
            // Each is taken up once, and one that is not written down anew is gone.
            assert!(state.waited("/a.cotl").is_empty());
            state.write().expect("written");
        }
        assert!(open(1 << 20).waited("/a.cotl").is_empty());
        // A run counts as its JSON, toward the same limit as the kept values: `a`
        // counts as 2, and the run as 22.
        let mut state = open(40);
        state.waits("/a.cotl", 1, run(1, "one")).expect("written");
        let refused = state.waits("/a.cotl", 2, run(2, "two"));
        assert_eq!(refused.expect_err("refused").code, FailureCode::Limit);
        let refused = keep(&mut state, "/a.cotl", "a", Value::text("x".repeat(16)));
        assert_eq!(refused.expect_err("refused").code, FailureCode::Limit);
        state.goes_on("/a.cotl", 1);
        keep(&mut state, "/a.cotl", "a", Value::text("x".repeat(16))).expect("kept");
        // A file of which a run waits, and nothing else is kept, has its file of state.
        let mut state = State::open(&scratch.0.join("other"), 1 << 20).expect("the folder");
        state.file("/b.cotl", &[]).expect("the file");
        state.waits("/b.cotl", 1, run(1, "one")).expect("written");
        state.write().expect("written");
        let count = || {
            fs::read_dir(scratch.0.join("other"))
                .expect("there")
                .count()
        };
        assert_eq!(count(), 2);
        state.goes_on("/b.cotl", 1);
        state.write().expect("written");
        assert_eq!(count(), 1);
    }

    #[test]
    fn a_file_that_is_no_state_is_told_of() {
        let scratch = Scratch::new("torn");
        {
            let mut state = State::open(&scratch.0, 1 << 20).expect("the folder");
            state.file("/a.cotl", &["a"]).expect("the file");
            keep(&mut state, "/a.cotl", "a", Value::Int(1)).expect("kept");
            state.write().expect("written");
            // A second writing takes the place of the first.
            keep(&mut state, "/a.cotl", "a", Value::Int(2)).expect("kept");
            state.write().expect("written");
        }
        let written: Vec<PathBuf> = fs::read_dir(&scratch.0)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").path())
            .filter(|path| path.extension().is_some_and(|ends| ends == "state"))
            .collect();
        assert_eq!(written.len(), 1);
        let whole = fs::read(&written[0]).expect("there");
        fs::write(&written[0], &whole[..whole.len() - 1]).expect("cut");
        let mut state = open_let_go(&scratch.0, 1 << 20).expect("the folder");
        let refused = state.file("/a.cotl", &["a"]).expect_err("refused");
        assert!(
            refused.ends_with("is no state of the file /a.cotl"),
            "{refused}"
        );
        // The state of another file under that name is none of this file's.
        fs::write(&written[0], &whole).expect("whole again");
        let other = written[0].with_file_name(format!("{}.state", files::sha256_of(b"/b.cotl")));
        fs::copy(&written[0], &other).expect("copied");
        assert!(state.file("/a.cotl", &["a"]).is_ok());
        assert!(state.file("/b.cotl", &["a"]).is_err());
    }
}
