//! What a host keeps (RFC 0019, "State"): the states of its files, as the rules give
//! them, in a folder of the user's that one host uses at a time.
//!
//! The folder has a file that says what it is, `cotl-state`, with the number of the
//! form in which the rest is written. The host holds that file locked for as long as
//! it runs. Beside it stands one file for each file of cotl that has something kept,
//! named by the hash of the name under which that file is loaded: the bytes of its
//! state, with the kept values and the runs that wait, so that what a run set and where
//! it waits are written as one.
//!
//! A file of state is written anew as a whole, beside the one that is there, made sure
//! of on the disk, and then put in its place. So the file that is there is whole at
//! every moment, whenever the host or the machine ends.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Seek, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use cotl_core::{Sent, Value};
use cotl_rules::State as Kept;

use crate::told;

/// The form of the folder. In the form 0 a file held one record with the name of its file
/// of cotl, the kept values and the runs. Such a folder is read, and written on in this
/// form.
const FORM: u32 = 1;
/// The file that says that a folder is a host's.
const MARK: &str = "cotl-state";

/// What is kept in the folder of a host.
pub(crate) struct State {
    folder: PathBuf,
    /// The file that is held locked for as long as the host runs, where it writes.
    _mark: Option<File>,
    /// Whether the folder is only read, for runs that are worked out.
    dry: bool,
    /// The files of cotl, in the order in which the rules asked for their states, each
    /// with a state that is not written yet. They are written in this order, so that a
    /// run is written before the kept values of a file that it uses.
    files: Vec<(String, Option<Kept>)>,
    /// Whether the last write failed, which was said then.
    failing: bool,
    /// How often the folder was written.
    #[cfg(test)]
    writes: u32,
}

/// What the mark of a folder says, as the number of its form, or why this host does not
/// read the folder.
fn form_of(said: &str) -> Result<u32, String> {
    let form = said.strip_prefix("cotl state ");
    let form = form.and_then(|rest| rest.strip_suffix('\n')?.parse::<u32>().ok());
    match form.filter(|form| *form <= FORM) {
        Some(form) => Ok(form),
        None => {
            let first = said.lines().next().unwrap_or_default();
            let first: String = first.chars().take(40).collect();
            Err(format!(
                "the folder is written in a form that this host does not read: its `{MARK}` says `{first}`, and this host writes `cotl state {FORM}`"
            ))
        }
    }
}

const OTHER_THINGS: &str = "the folder holds other things, and no `cotl-state`: a host keeps its state in a folder that a host made, or in an empty one";

impl State {
    fn at(folder: &Path, mark: Option<File>) -> Self {
        Self {
            folder: folder.to_owned(),
            dry: mark.is_none(),
            _mark: mark,
            files: Vec::new(),
            failing: false,
            #[cfg(test)]
            writes: 0,
        }
    }

    /// Takes the folder of a host, which is made where it is not there.
    ///
    /// # Errors
    ///
    /// Why the folder is none that this host uses.
    pub(crate) fn open(folder: &Path) -> Result<Self, String> {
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
            return Err(OTHER_THINGS.to_owned());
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
        if said.is_empty() || form_of(&said)? != FORM {
            // The files of the form before say themselves which form they are in.
            let written = mark
                .rewind()
                .and_then(|()| mark.write_all(format!("cotl state {FORM}\n").as_bytes()))
                .and_then(|()| mark.sync_all());
            written.map_err(|error| format!("`{MARK}` is not written: {error}"))?;
        }
        Ok(Self::at(folder, Some(mark)))
    }

    /// Reads the folder of a host for runs that are worked out: it is neither made nor
    /// taken nor written, so another host may use it meanwhile.
    ///
    /// # Errors
    ///
    /// Why the folder is none that this host reads.
    pub(crate) fn look(folder: &Path) -> Result<Self, String> {
        if folder.exists() {
            match fs::read_to_string(folder.join(MARK)) {
                // An empty mark is that of a host which takes the folder at this moment,
                // and has kept nothing yet.
                Ok(said) if said.is_empty() => {}
                Ok(said) => {
                    form_of(&said)?;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let mut inside =
                        fs::read_dir(folder).map_err(|error| format!("it is not read: {error}"))?;
                    if inside.next().is_some() {
                        return Err(OTHER_THINGS.to_owned());
                    }
                }
                Err(error) => return Err(format!("`{MARK}` is not read: {error}")),
            }
        }
        Ok(Self::at(folder, None))
    }

    /// The file for what is kept of a file of cotl, by the name under which that is
    /// loaded.
    fn path(&self, known: &str) -> PathBuf {
        let hash: String = cotl_core::sha256(known.as_bytes());
        self.folder.join(format!("{hash}.state"))
    }

    /// The state of a file as the folder has it, or `None` where it has none.
    ///
    /// # Errors
    ///
    /// Why the file cannot be read. What is in it is for the rules to read.
    pub(crate) fn of(&mut self, known: &str) -> Result<Option<Vec<u8>>, String> {
        self.files.push((known.to_owned(), None));
        let path = self.path(known);
        match fs::read(&path) {
            Ok(bytes) => Ok(Some(of_form_0(&bytes, known).unwrap_or(bytes))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(format!("{}: {error}", path.display())),
        }
    }

    /// Takes the state of a file, which is written with the next [`State::written`].
    pub(crate) fn gives(&mut self, known: &str, state: Kept) {
        match self.files.iter_mut().find(|(file, _)| file == known) {
            Some((_, owed)) => *owed = Some(state),
            None => self.files.push((known.to_owned(), Some(state))),
        }
    }

    /// How often the folder was written.
    #[cfg(test)]
    pub(crate) fn writes(&self) -> u32 {
        self.writes
    }

    /// Whether something was given that is not in the folder yet.
    pub(crate) fn owes(&self) -> bool {
        !self.dry && self.files.iter().any(|(_, owed)| owed.is_some())
    }

    /// Writes what was given since the last time. Where that fails, the host says so once,
    /// and it is tried again the next time.
    pub(crate) fn written(&mut self) {
        if !self.owes() {
            return;
        }
        match self.write() {
            Ok(()) => self.failing = false,
            Err(why) => {
                if !std::mem::replace(&mut self.failing, true) {
                    told::host(&format!(
                        "what is kept is not written, and is tried again: {why}"
                    ));
                }
            }
        }
    }

    fn write(&mut self) -> Result<(), String> {
        let mut failed = None;
        let mut any = false;
        for at in 0..self.files.len() {
            let (known, owed) = &mut self.files[at];
            let Some(state) = owed.take() else {
                continue;
            };
            let known = known.clone();
            let path = self.path(&known);
            match put(&path, &state) {
                Ok(()) => any = true,
                Err(error) => {
                    failed.get_or_insert_with(|| format!("{}: {error}", path.display()));
                    self.files[at].1 = Some(state);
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

/// Puts a state in the place of the one that is there. A file of cotl that has nothing
/// kept any more has no file.
fn put(path: &Path, state: &Kept) -> std::io::Result<()> {
    if state.is_empty() {
        return match fs::remove_file(path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let mut beside = path.to_owned().into_os_string();
    beside.push(".new");
    let beside = PathBuf::from(beside);
    let mut open = OpenOptions::new();
    open.write(true).create(true).truncate(true).mode(0o600);
    let mut file = open.open(&beside)?;
    file.write_all(&state.bytes())?;
    file.sync_all()?;
    drop(file);
    fs::rename(&beside, path)
}

/// The state of a file as a folder of the form 0 has it, written as the rules read it, or
/// `None` where it is none of that form.
fn of_form_0(bytes: &[u8], known: &str) -> Option<Vec<u8>> {
    let mut rest = bytes;
    let read = Sent::read(&mut rest).filter(|_| rest.is_empty())?;
    let Value::Record(record) = read.into_value() else {
        return None;
    };
    let (Value::Text(of), Value::Record(kept)) = (record.get_str("file")?, record.get_str("kept")?)
    else {
        return None;
    };
    if of.as_str() != known {
        return None;
    }
    let runs = record.get_str("runs").cloned();
    let runs = runs.unwrap_or_else(|| Value::list(Vec::new()));
    let mut now = b"cotl state 0 0\n".to_vec();
    Sent::of(&Value::Record(kept.clone())).write(&mut now);
    Sent::of(&runs).write(&mut now);
    Some(now)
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
pub(crate) fn open_let_go(folder: &Path) -> Result<State, String> {
    let mut tries = 0;
    loop {
        match State::open(folder) {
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
    use crate::rules::NoFiles;
    use cotl_core::{Duration, Fallible, Host, Pack, Place, Record, Time};
    use cotl_rules::{Now, Occurrence, Output, Rules, Setup, Source};

    /// A folder of its own under the system's, which is removed when the test ends.
    /// With it a test holds `sys::alone`: a host lets a folder go and another takes
    /// it at once, which no start of a program may stand beside.
    struct Scratch(PathBuf, crate::sys::Alone);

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

    /// The last state that the rules of a text give, once an event came `times` times and
    /// what waits then has had its time where `over`.
    fn given(text: &str, before: Option<Vec<u8>>, times: u32, over: bool) -> Kept {
        struct Nothing;
        impl cotl_core::Facts for Nothing {
            fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
                Ok(Value::None)
            }
        }
        let place = r#"{"place": "t", "level": 2, "packs": ["t"], "keeps": true,
            "units": 1000, "calls": 10}"#;
        let pack = r#"{"pack": "t", "version": 0, "facts": [], "actions": [],
            "events": [{"name": "beat", "fields": {"type": "object"}}]}"#;
        let place = Place::from_json(place).expect("the place");
        let pack = Pack::from_json(pack).expect("the pack");
        let host = Host::new(place, vec![pack]).expect("the host");
        let at = |seconds: i64| Now {
            passed: Duration(seconds * 1_000_000),
            wall: Time::at(seconds * 1_000_000).expect("a time"),
        };
        let setup = Setup {
            host,
            zone: std::rc::Rc::new(crate::script::Shows::System),
            look_every: None,
            files: &mut NoFiles,
            states: &mut |_| Ok(before.clone()),
            stop: None,
            worked_out: false,
        };
        let file = Source {
            name: "/a.cotl",
            text,
        };
        let mut rules = Rules::new(&[file], setup, at(0)).expect("the rules");
        let mut last = None;
        let mut now = 0;
        for _ in 0..times {
            now += 1;
            let beat = Occurrence {
                name: "beat".to_owned(),
                fields: Record::default(),
                awaited: false,
                id: Value::None,
                rules: None,
            };
            rules.event(beat, at(now)).expect("an event");
            while let Some(output) = rules.next_output(&mut Nothing) {
                if let Output::Keep { state, .. } = output {
                    last = Some(state);
                }
            }
        }
        if over {
            rules.time_passed(at(now + 60));
            while let Some(output) = rules.next_output(&mut Nothing) {
                if let Output::Keep { state, .. } = output {
                    last = Some(state);
                }
            }
        }
        last.expect("a state")
    }

    const COUNTS: &str = "keep count = 0\n\non beat {\n  set count += 1\n}\n";

    fn names(folder: &Path) -> Vec<String> {
        let inside = fs::read_dir(folder).expect("the folder");
        let name = |entry: std::io::Result<fs::DirEntry>| {
            entry
                .expect("an entry")
                .file_name()
                .into_string()
                .expect("a name")
        };
        let mut names: Vec<String> = inside.map(name).collect();
        names.sort();
        names
    }

    #[test]
    fn what_is_given_is_there_for_the_next_host() {
        let scratch = Scratch::new("next");
        let folder = scratch.0.join("deep").join("state");
        let (one, two) = (given(COUNTS, None, 1, false), given(COUNTS, None, 2, false));
        {
            let mut state = State::open(&folder).expect("the folder");
            for known in ["/rules/a.cotl", "/rules/b.cotl"] {
                assert_eq!(state.of(known), Ok(None));
            }
            assert!(!state.owes());
            // What is given last is what is written, in the order of the files.
            state.gives("/rules/b.cotl", one.clone());
            state.gives("/rules/a.cotl", one.clone());
            state.gives("/rules/a.cotl", two.clone());
            let owed: Vec<&str> = state.files.iter().map(|(name, _)| name.as_str()).collect();
            assert_eq!(owed, ["/rules/a.cotl", "/rules/b.cotl"]);
            assert!(state.owes());
            assert_eq!(names(&folder), [MARK]);
            state.written();
            assert!(!state.owes());
            assert_eq!(state.writes(), 1);
        }
        let mut state = open_let_go(&folder).expect("the folder again");
        assert_eq!(state.of("/rules/a.cotl"), Ok(Some(two.bytes())));
        assert_eq!(state.of("/rules/b.cotl"), Ok(Some(one.bytes())));
        // Nothing stands beside the files that are written, and each is the user's.
        let names = names(&folder);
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
    fn a_file_of_which_nothing_is_kept_any_more_has_no_file() {
        let scratch = Scratch::new("empty");
        let waits = "on beat {\n  wait 5s\n}\n";
        let (waiting, over) = (given(waits, None, 1, false), given(waits, None, 1, true));
        assert!(!waiting.is_empty() && over.is_empty());
        let mut state = State::open(&scratch.0).expect("the folder");
        state.gives("/a.cotl", waiting);
        state.written();
        assert_eq!(names(&scratch.0).len(), 2);
        for _ in 0..2 {
            state.gives("/a.cotl", over.clone());
            state.written();
            assert_eq!(names(&scratch.0), [MARK]);
            assert!(!state.owes());
        }
    }

    #[test]
    fn a_folder_that_is_looked_at_is_not_written() {
        let scratch = Scratch::new("looked");
        let mut state = State::look(&scratch.0).expect("no folder");
        assert_eq!(state.of("/a.cotl"), Ok(None));
        state.gives("/a.cotl", given(COUNTS, None, 1, false));
        assert!(!state.owes());
        state.written();
        assert!(!scratch.0.exists());
    }

    #[test]
    fn what_cannot_be_written_is_owed_until_it_is() {
        let scratch = Scratch::new("owed");
        let mut state = State::open(&scratch.0).expect("the folder");
        let one = given(COUNTS, None, 1, false);
        // A folder stands where the file would be written first.
        let known = "/a.cotl";
        let beside = scratch
            .0
            .join(format!("{}.state.new", cotl_core::sha256(known.as_bytes())));
        fs::create_dir(&beside).expect("made");
        state.gives(known, one.clone());
        assert!(state.write().is_err());
        assert!(state.owes());
        fs::remove_dir(&beside).expect("removed");
        assert_eq!(state.write(), Ok(()));
        assert!(!state.owes());
        assert_eq!(state.of(known), Ok(Some(one.bytes())));
    }

    #[test]
    fn a_folder_of_the_form_before_is_read_and_written_on() {
        let scratch = Scratch::new("form0");
        fs::create_dir_all(&scratch.0).expect("made");
        fs::write(scratch.0.join(MARK), "cotl state 0\n").expect("written");
        let known = "/a.cotl";
        let path = scratch
            .0
            .join(format!("{}.state", cotl_core::sha256(known.as_bytes())));
        let mut kept = Record::default();
        kept.set("count".into(), Value::Int(41));
        let mut record = Record::default();
        record.set("file".into(), Value::text(known));
        record.set("kept".into(), Value::Record(kept));
        let mut bytes = Vec::new();
        Sent::of(&Value::Record(record)).write(&mut bytes);
        fs::write(&path, &bytes).expect("written");
        let count = |bytes: Option<Vec<u8>>| given(COUNTS, bytes, 1, false).bytes();
        // One that only looks changes nothing there.
        let mut looked = State::look(&scratch.0).expect("the folder");
        let found = looked.of(known).expect("read");
        assert!(found.is_some());
        let mark = || fs::read_to_string(scratch.0.join(MARK)).expect("there");
        assert_eq!(mark(), "cotl state 0\n");
        // One that takes it says the form of now, and reads each file as it finds it.
        for _ in 0..2 {
            let mut state = open_let_go(&scratch.0).expect("the folder");
            assert_eq!(mark(), "cotl state 1\n");
            assert_eq!(state.of(known).expect("read"), found);
        }
        assert_eq!(count(found), given(COUNTS, None, 42, false).bytes());
        // The state of another file under that name is none of this file's.
        assert!(of_form_0(&bytes, "/b.cotl").is_none());
        assert!(of_form_0(&bytes[..bytes.len() - 1], known).is_none());
    }

    #[test]
    fn one_host_uses_a_folder_at_a_time() {
        let scratch = Scratch::new("one");
        let first = State::open(&scratch.0).expect("the folder");
        let second = State::open(&scratch.0).err();
        assert_eq!(second.as_deref(), Some("another host uses the folder"));
        drop(first);
        assert!(open_let_go(&scratch.0).is_ok());
    }

    #[test]
    fn a_folder_that_is_no_host_s_is_refused_and_not_changed() {
        let scratch = Scratch::new("other");
        fs::create_dir_all(&scratch.0).expect("made");
        fs::write(scratch.0.join("notes.txt"), "mine").expect("written");
        let refused = State::open(&scratch.0).err().expect("refused");
        assert!(
            refused.starts_with("the folder holds other things"),
            "{refused}"
        );
        assert_eq!(fs::read_dir(&scratch.0).expect("the folder").count(), 1);
        // A folder of another form is read by no host of this one.
        let scratch = Scratch::new("form");
        fs::create_dir_all(&scratch.0).expect("made");
        fs::write(scratch.0.join(MARK), "cotl state 7\n").expect("written");
        let refused = State::open(&scratch.0).err().expect("refused");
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
        let looked = State::look(&scratch.0);
        assert_eq!(looked.err(), None);
        // A host that takes the folder then finds the mark there, and no other thing.
        assert_eq!(State::open(&scratch.0).err(), None);
    }
}
