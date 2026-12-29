//! The event `file.changed` of a host of rules (RFC 0019, "Files that change"): what each rule
//! asks for is a pattern of paths, and the host sets it off where a file that fits is another
//! than it was.
//!
//! A notice of the system says only in which folder to look. What a folder has is held here,
//! and what has changed is what is not as it was when the host looked last. So the same is
//! found on each system, and several notices of one saving are one change or none.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::os::fd::BorrowedFd;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime};

use cotl_core::Value;
use cotl_rules::Rules;

use crate::files::{Pattern, folder_of, joined, names};
use crate::sys::notices::{Hold, Notice, Notices, is_full};
use crate::tables::HashMap;

/// A value as a file of cotl writes it.
fn written(value: &Value) -> String {
    let mut written = String::new();
    if !cotl_core::tools::ops::write_most(value, &mut written, SHOWN) {
        written.push_str(" …");
    }
    written
}

/// The most of a pattern that a message shows.
const SHOWN: usize = 200;
/// The name of the event.
pub(crate) const CHANGED: &str = "file.changed";
/// The most folders and files that a host watches, for all its patterns together.
const MOST: usize = 20_000;
/// How long nothing more has to change before the rules are told of what did.
const QUIET: Duration = Duration::from_millis(50);
/// How long the rules wait at the most where it does not stop.
const LONGEST: Duration = Duration::from_secs(1);
/// How far apart two writes may be that a system gives one time. Linux took the time of its last
/// tick before 6.13, and a tick is 10 ms at the most.
const TICK: Duration = Duration::from_millis(20);

/// The parts of each pattern that are tried in a folder, by the number of the pattern.
type At = Vec<(usize, Vec<usize>)>;
/// The paths that changed, each with the patterns that it fits.
type Found = BTreeMap<String, BTreeSet<usize>>;

/// Which file or folder something is, whatever its name.
type Id = (u64, u64);

/// What a file is held to: which it is, its size, and when it was changed last.
type Stamp = (Id, u64, (i64, i64));

fn id_of(about: &fs::Metadata) -> Id {
    (about.dev(), about.ino())
}

/// What is at a path, or what a link there leads to, with whether it is a link. A link that
/// leads nowhere is what it is itself.
fn about(path: &Path) -> Option<(fs::Metadata, bool)> {
    let itself = fs::symlink_metadata(path).ok()?;
    if !itself.is_symlink() {
        return Some((itself, false));
    }
    Some((fs::metadata(path).unwrap_or(itself), true))
}

fn stamp_of(about: &fs::Metadata) -> Stamp {
    let modified = (about.mtime(), about.mtime_nsec());
    (id_of(about), about.len(), modified)
}

/// Whether a file was changed so shortly before `now` that another change may come with the
/// same time.
fn is_fresh(about: &fs::Metadata, now: SystemTime) -> bool {
    about.modified().is_ok_and(|at| {
        let apart = now.duration_since(at);
        apart.unwrap_or_else(|later| later.duration()) < TICK
    })
}

/// A file that fits a pattern, as the host saw it last.
#[derive(Debug)]
struct Seen {
    stamp: Stamp,
    /// Whether what is written next may leave the stamp as it is.
    is_fresh: bool,
    /// Whether something was written since then.
    is_written: bool,
    /// The patterns that it fits.
    of: Vec<usize>,
    hold: Option<Hold>,
}

/// A folder that a pattern goes through, as the host saw it last.
#[derive(Debug)]
struct Folder {
    at: At,
    id: Id,
    hold: Option<Hold>,
    files: BTreeMap<String, Seen>,
    /// The names in it that are folders which a pattern goes through as well.
    below: BTreeSet<String>,
}

/// A pattern that rules ask for.
struct Asked {
    written: String,
    pattern: Pattern,
    /// The folder that it names before its first `*` or `?`.
    folder: String,
    /// Whether that folder has gone, and the host has said so.
    is_gone: bool,
}

impl Asked {
    /// What a rule writes for it.
    fn shown(&self) -> String {
        format!("`{CHANGED} {}`", written(&Value::text(&self.written)))
    }
}

/// The rules that ask for the same patterns: one event is for all of them.
#[derive(Debug)]
pub(crate) struct Set {
    of: Vec<usize>,
    /// The rules, by their places among those of the host.
    pub(crate) rules: Vec<usize>,
    /// What they ask the event for.
    pub(crate) asks: Vec<Value>,
}

/// Why a host watches nothing: what is wrong with what a rule asks for, or what the system
/// refused.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NotWatched {
    /// The rule, by its place among those of the host.
    pub(crate) rule: usize,
    pub(crate) message: String,
}

/// That nothing more is watched.
struct Full {
    /// The pattern by which it was found.
    of: usize,
    /// What the system said, where it was the system that refused.
    why: Option<io::Error>,
}

/// The files that the rules of a host ask for, and what has become of them.
pub(crate) struct Changes {
    asked: Vec<Asked>,
    pub(crate) sets: Vec<Set>,
    /// Each folder by its path as the patterns show it.
    folders: BTreeMap<String, Folder>,
    /// How many folders and files there are, and how many there may be.
    count: usize,
    most: usize,
    notices: Notices,
    /// The folder in which to look, by the number of a watch, and the name in it where a file
    /// is watched. Two paths may lead to one.
    by: HashMap<i32, Vec<(String, Option<String>)>>,
    /// The folders of which the system told since the host looked last.
    stale: BTreeSet<String>,
    /// Whether the system let notices go, so that every folder is to be looked at.
    lost: bool,
    /// When the first was told of what the rules have not been told yet.
    first: Option<Instant>,
    /// When the host hears the system again. Until then it does not wait for it: a file that
    /// is written to without an end would wake it each time.
    hears_at: Option<Instant>,
    /// Whether the host has said that it watches no more.
    is_full: bool,
}

impl Changes {
    /// What the rules ask for, with every file as it is now. `None` where no rule names the
    /// event.
    pub(crate) fn of(rules: &Rules) -> Result<Option<Self>, NotWatched> {
        Self::with_most(rules, MOST)
    }

    fn with_most(rules: &Rules, most: usize) -> Result<Option<Self>, NotWatched> {
        let mut asked: Vec<Asked> = Vec::new();
        let mut first_rule: Vec<usize> = Vec::new();
        let mut sets: Vec<Set> = Vec::new();
        for (rule, of) in rules.rules().iter().enumerate() {
            let mut set: BTreeSet<usize> = BTreeSet::new();
            for watched in of.head.events.iter().filter(|on| on.event == CHANGED) {
                let written = match &watched.asked {
                    Some(Value::Text(text)) if Pattern::of(text.as_str()).begins().is_some() => {
                        text.as_str()
                    }
                    _ => {
                        return Err(NotWatched {
                            rule,
                            message: format!(
                                "`{CHANGED}` is asked for a pattern of paths, as `{CHANGED} \"src/**/*.rs\"`"
                            ),
                        });
                    }
                };
                let known = asked.iter().position(|of| of.written == written);
                set.insert(known.unwrap_or_else(|| {
                    let pattern = Pattern::of(written);
                    asked.push(Asked {
                        written: written.to_owned(),
                        folder: pattern.folder(),
                        pattern,
                        is_gone: false,
                    });
                    first_rule.push(rule);
                    asked.len() - 1
                }));
            }
            if set.is_empty() {
                continue;
            }
            let of: Vec<usize> = set.into_iter().collect();
            match sets.iter_mut().find(|set| set.of == of) {
                Some(set) => set.rules.push(rule),
                None => sets.push(Set {
                    asks: of
                        .iter()
                        .map(|of| Value::text(&asked[*of].written))
                        .collect(),
                    of,
                    rules: vec![rule],
                }),
            }
        }
        if asked.is_empty() {
            return Ok(None);
        }
        let not_watched = |of: usize, message: String| NotWatched {
            rule: first_rule[of],
            message: format!("{}: {message}", asked_shown(&asked, of)),
        };
        for (of, one) in asked.iter().enumerate() {
            if !folder_of(&one.folder).is_dir() {
                return Err(not_watched(
                    of,
                    format!("the folder `{}` is not there", one.folder),
                ));
            }
        }
        #[cfg(target_os = "macos")]
        crate::sys::may_open(most as u64 + 256);
        let notices = match Notices::new() {
            Ok(notices) => notices,
            Err(error) => return Err(not_watched(0, error.to_string())),
        };
        let mut changes = Self {
            asked: Vec::new(),
            sets,
            folders: BTreeMap::new(),
            count: 0,
            most,
            notices,
            by: HashMap::default(),
            stale: BTreeSet::new(),
            lost: false,
            first: None,
            hears_at: None,
            is_full: false,
        };
        std::mem::swap(&mut changes.asked, &mut asked);
        let begins = changes.begins();
        let full = changes.look(begins, false, true, &mut Found::new());
        let not_watched = |of: usize, message: String| NotWatched {
            rule: first_rule[of],
            message: format!("{}: {message}", changes.asked[of].shown()),
        };
        if let Err(full) = full {
            return Err(not_watched(full.of, changes.why_no_more(&full)));
        }
        // A folder that the system does not let the host watch would be one that never
        // changes.
        for (of, one) in changes.asked.iter().enumerate() {
            let folder = changes.folders.get(&one.folder);
            if folder.is_none_or(|folder| folder.hold.is_none()) {
                let why = changes.watched(&one.folder, true).err();
                let why = why.map_or_else(|| "it has gone".to_owned(), |why| why.to_string());
                let shown = if one.folder.is_empty() {
                    "."
                } else {
                    &one.folder
                };
                return Err(not_watched(
                    of,
                    format!("the folder `{shown}` cannot be watched: {why}"),
                ));
            }
        }
        Ok(Some(changes))
    }

    /// Where the patterns begin.
    fn begins(&self) -> Vec<(String, Option<At>)> {
        let mut begins: BTreeMap<&str, At> = BTreeMap::new();
        for (of, asked) in self.asked.iter().enumerate() {
            if let Some((shown, at)) = asked.pattern.begins() {
                begins.entry(shown).or_default().push((of, at.to_vec()));
            }
        }
        let begins = begins.into_iter();
        begins
            .map(|(shown, at)| (shown.to_owned(), Some(at)))
            .collect()
    }

    /// The file on which the host waits for the system to tell something, where it does not
    /// wait for a time.
    pub(crate) fn waits_for(&self) -> Option<BorrowedFd<'_>> {
        self.hears_at.is_none().then(|| self.notices.fd())
    }

    /// When the host is to look, where it waits for a time.
    pub(crate) fn due(&self) -> Option<Instant> {
        self.hears_at
    }

    /// The system has something to tell.
    pub(crate) fn is_told(&mut self, now: Instant) {
        self.hears_at.get_or_insert(now);
    }

    /// What has changed, where it is time to tell the rules of it: the paths for each of the
    /// sets that has any, by the place of the set. `say` is given what the person is to know.
    pub(crate) fn come(
        &mut self,
        now: Instant,
        mut say: impl FnMut(&str),
    ) -> Vec<(usize, Vec<String>)> {
        if self.hears_at.is_none_or(|at| at > now) {
            return Vec::new();
        }
        let (any, more) = self.hear();
        if more {
            self.first.get_or_insert(now);
        }
        let Some(first) = self.first else {
            self.hears_at = any.then(|| now + QUIET);
            return Vec::new();
        };
        if more && now < first + LONGEST {
            self.hears_at = Some((now + QUIET).min(first + LONGEST));
            return Vec::new();
        }
        (self.first, self.hears_at) = (None, None);
        let mut found = Found::new();
        let lost = std::mem::take(&mut self.lost);
        let stale = std::mem::take(&mut self.stale);
        let to_do = if lost {
            self.begins()
        } else {
            // The last is looked at first, so a folder comes before those below it.
            stale.into_iter().rev().map(|shown| (shown, None)).collect()
        };
        // What the host could not take in is said there, once.
        if let Err(full) = self.look(to_do, lost, false, &mut found)
            && !std::mem::replace(&mut self.is_full, true)
        {
            say(&format!(
                "{}: {}: what comes to be there now sets nothing off",
                self.asked[full.of].shown(),
                self.why_no_more(&full)
            ));
        }
        for asked in &mut self.asked {
            let is_gone = !self.folders.contains_key(&asked.folder);
            if is_gone && !asked.is_gone {
                say(&format!(
                    "{}: the folder `{}` has gone, and is watched again once it is back",
                    asked.shown(),
                    asked.folder
                ));
            }
            asked.is_gone = is_gone;
        }
        let paths = |set: &Set| -> Vec<String> {
            let fits = |of: &BTreeSet<usize>| set.of.iter().any(|one| of.contains(one));
            let paths = found.iter().filter(|(_, of)| fits(of));
            paths.map(|(path, _)| path.clone()).collect()
        };
        let sets = self.sets.iter().map(paths).enumerate();
        sets.filter(|(_, paths)| !paths.is_empty()).collect()
    }

    /// Hears the system: whether it told anything, and whether any of it is of a file or a
    /// folder that the rules ask for.
    fn hear(&mut self) -> (bool, bool) {
        let (mut any, mut more) = (false, false);
        let Self {
            asked,
            folders,
            notices,
            by,
            stale,
            lost,
            ..
        } = self;
        notices.hear(|notice| {
            any = true;
            match notice {
                Notice::Lost => (*lost, more) = (true, true),
                Notice::Gone(number) => {
                    for (shown, name) in by.remove(&number).unwrap_or_default() {
                        if let Some(folder) = folders.get_mut(&shown) {
                            // The system has let go of it, and the number is of nothing.
                            let hold = match name {
                                None => Some(&mut folder.hold),
                                Some(name) => {
                                    folder.files.get_mut(&name).map(|seen| &mut seen.hold)
                                }
                            };
                            if let Some(hold) = hold {
                                hold.take_if(|hold| hold.number() == number);
                            }
                            stale.insert(shown);
                            more = true;
                        }
                    }
                }
                Notice::Of {
                    by: number,
                    name,
                    is_folder,
                    is_written,
                } => {
                    for (shown, _) in by.get(&number).into_iter().flatten() {
                        let Some(folder) = folders.get_mut(shown) else {
                            continue;
                        };
                        let fits = |name: &str| {
                            folder.at.iter().any(|(of, at)| {
                                let fit = asked[*of].pattern.fit(at, name, true, is_folder);
                                fit.whole || !fit.next.is_empty()
                            })
                        };
                        if let Some(seen) = name.and_then(|name| folder.files.get_mut(name)) {
                            seen.is_written |= is_written;
                        }
                        if name.is_none_or(fits) {
                            stale.insert(shown.clone());
                            more = true;
                        }
                    }
                }
            }
        });
        (any, more)
    }

    /// Looks at folders, and at those below them that are new or others than they were, and
    /// notes each file that is not as it was. A folder stands with the parts of the patterns
    /// that are tried in it, or without them where they are those that were tried before.
    /// With `anew` each is watched anew and looked at with all that is below it. With
    /// `at_once` it ends at the first that is one too many.
    fn look(
        &mut self,
        mut to_do: Vec<(String, Option<At>)>,
        anew: bool,
        at_once: bool,
        found: &mut Found,
    ) -> Result<(), Full> {
        let mut full = Ok(());
        while let Some((shown, at)) = to_do.pop() {
            let known = self.folders.remove(&shown);
            let Some(at) = at.or_else(|| known.as_ref().map(|folder| folder.at.clone())) else {
                continue;
            };
            let path = folder_of(&shown);
            let is = about(path).filter(|(about, _)| about.is_dir());
            let Some((is, _)) = is else {
                if let Some(folder) = known {
                    self.leaves(shown, folder, found);
                }
                continue;
            };
            let first_of = at.first().map_or(0, |(of, _)| *of);
            let mut folder = match known {
                Some(folder) => folder,
                None if self.count >= self.most => {
                    full = Err(Full {
                        of: first_of,
                        why: None,
                    });
                    if at_once {
                        return full;
                    }
                    continue;
                }
                None => {
                    self.count += 1;
                    Folder {
                        at: Vec::new(),
                        id: id_of(&is),
                        hold: None,
                        files: BTreeMap::new(),
                        below: BTreeSet::new(),
                    }
                }
            };
            // It is watched before it is read: what changes meanwhile is told.
            if anew || folder.hold.is_none() || folder.id != id_of(&is) || folder.at != at {
                let of_files = |(of, at): &(usize, Vec<usize>)| self.asked[*of].pattern.ends_at(at);
                let files = at.iter().any(of_files);
                let hold = self.watched(&shown, files);
                if let Err(why) = &hold
                    && is_full(why)
                {
                    let why = io::Error::from_raw_os_error(why.raw_os_error().unwrap_or(0));
                    full = Err(Full {
                        of: first_of,
                        why: Some(why),
                    });
                    if at_once {
                        return full;
                    }
                }
                let hold = hold.ok();
                self.holds(&shown, None, hold.as_ref());
                let before = std::mem::replace(&mut folder.hold, hold);
                self.let_go(&shown, None, before);
                (folder.id, folder.at) = (id_of(&is), at);
            }

            // What it has now.
            let reads = |(of, at): &(usize, Vec<usize>)| self.asked[*of].pattern.reads(at);
            let mut names = if folder.at.iter().any(reads) {
                names(path)
            } else {
                Vec::new()
            };
            let read = names.len();
            for (of, at) in &folder.at {
                self.asked[*of].pattern.look_for(path, at, &mut names, read);
            }
            let mut files: BTreeMap<String, (fs::Metadata, bool, Vec<usize>)> = BTreeMap::new();
            let mut below: BTreeMap<String, (Id, At)> = BTreeMap::new();
            for (number, (name, is_folder)) in names.into_iter().enumerate() {
                let mut whole: Vec<usize> = Vec::new();
                let mut next = At::new();
                for (of, at) in &folder.at {
                    let pattern = &self.asked[*of].pattern;
                    let fit = pattern.fit(at, &name, number < read, is_folder);
                    if fit.whole {
                        whole.push(*of);
                    }
                    if !fit.next.is_empty() {
                        next.push((*of, fit.next));
                    }
                }
                if whole.is_empty() && next.is_empty() {
                    continue;
                }
                let Some((is, is_link)) = about(&path.join(&name)) else {
                    continue;
                };
                if !is.is_dir() {
                    if !whole.is_empty() {
                        files.insert(name, (is, is_link, whole));
                    }
                } else if !next.is_empty() {
                    below.insert(name, (id_of(&is), next));
                }
            }

            // The files that went make room before those that came are taken in.
            let went = |name: &String, _: &mut Seen| !files.contains_key(name);
            let gone: Vec<(String, Seen)> = folder.files.extract_if(.., went).collect();
            for (name, seen) in gone {
                self.count -= 1;
                self.let_go(&shown, Some(&name), seen.hold);
                found
                    .entry(joined(&shown, &name))
                    .or_default()
                    .extend(seen.of);
            }
            for (name, (mut is, is_link, of)) in files {
                let path = path.join(&name);
                let seen = folder.files.remove(&name);
                if seen.is_none() && self.count >= self.most {
                    full = Err(Full {
                        of: of[0],
                        why: None,
                    });
                    if at_once {
                        return full;
                    }
                    continue;
                }
                let (had, mut hold) = match seen {
                    // Another write at the time that the host saw is told by the system alone.
                    Some(seen) if seen.is_fresh && seen.is_written => (None, seen.hold),
                    Some(seen) => (Some(seen.stamp), seen.hold),
                    None => {
                        self.count += 1;
                        (None, None)
                    }
                };
                let is_another = had.is_none_or(|had| had.0 != id_of(&is));
                if Notices::wants_file(is_link) && (anew || is_another || hold.is_none()) {
                    let new = self.notices.file(&path);
                    if let Err(why) = &new
                        && is_full(why)
                    {
                        let why = io::Error::from_raw_os_error(why.raw_os_error().unwrap_or(0));
                        full = Err(Full {
                            of: of[0],
                            why: Some(why),
                        });
                        if at_once {
                            return full;
                        }
                    }
                    let new = new.ok();
                    self.holds(&shown, Some(&name), new.as_ref());
                    self.let_go(&shown, Some(&name), std::mem::replace(&mut hold, new));
                    // What was written before it was watched is seen now, and what is written
                    // from here on is told.
                    if let Some((now, _)) = about(&path) {
                        is = now;
                    }
                } else if !Notices::wants_file(is_link) {
                    self.let_go(&shown, Some(&name), hold.take());
                }
                let stamp = stamp_of(&is);
                if had != Some(stamp) {
                    let of = of.iter().copied();
                    found.entry(joined(&shown, &name)).or_default().extend(of);
                }
                let seen = Seen {
                    stamp,
                    is_fresh: is_fresh(&is, SystemTime::now()),
                    is_written: false,
                    of,
                    hold,
                };
                folder.files.insert(name, seen);
            }

            for name in &folder.below {
                if !below.contains_key(name) {
                    let shown = joined(&shown, name);
                    if let Some(folder) = self.folders.remove(&shown) {
                        self.leaves(shown, folder, found);
                    }
                }
            }
            folder.below.clear();
            for (name, (id, at)) in below {
                let shown = joined(&shown, &name);
                let is_as_it_was = self.folders.get(&shown).is_some_and(|folder| {
                    folder.id == id && folder.hold.is_some() && folder.at == at
                });
                if anew || !is_as_it_was {
                    to_do.push((shown, Some(at)));
                }
                folder.below.insert(name);
            }
            self.folders.insert(shown, folder);
        }
        full
    }

    /// Watches a folder.
    fn watched(&self, shown: &str, files: bool) -> io::Result<Hold> {
        self.notices.folder(folder_of(shown), files)
    }

    /// Notes in which folder to look when the system tells of what is held.
    fn holds(&mut self, shown: &str, name: Option<&str>, hold: Option<&Hold>) {
        if let Some(hold) = hold {
            let of = self.by.entry(hold.number()).or_default();
            of.push((shown.to_owned(), name.map(str::to_owned)));
        }
    }

    /// Lets something go that was held for a folder, where nothing else holds the same.
    fn let_go(&mut self, shown: &str, name: Option<&str>, hold: Option<Hold>) {
        let Some(hold) = hold else { return };
        if let Some(of) = self.by.get_mut(&hold.number()) {
            let is_it =
                |(of, one): &(String, Option<String>)| of == shown && one.as_deref() == name;
            if let Some(at) = of.iter().position(is_it) {
                of.swap_remove(at);
            }
            if of.is_empty() {
                self.by.remove(&hold.number());
                self.notices.let_go(hold);
            }
        }
    }

    /// A folder is there no longer, and nothing that was in it.
    fn leaves(&mut self, shown: String, folder: Folder, found: &mut Found) {
        let mut left = vec![(shown, folder)];
        while let Some((shown, folder)) = left.pop() {
            self.count -= 1 + folder.files.len();
            self.let_go(&shown, None, folder.hold);
            for (name, seen) in folder.files {
                self.let_go(&shown, Some(&name), seen.hold);
                found
                    .entry(joined(&shown, &name))
                    .or_default()
                    .extend(seen.of);
            }
            for name in folder.below {
                let shown = joined(&shown, &name);
                if let Some(folder) = self.folders.remove(&shown) {
                    left.push((shown, folder));
                }
            }
        }
    }

    /// Why nothing more is watched.
    fn why_no_more(&self, full: &Full) -> String {
        match &full.why {
            None => format!(
                "there are more than {} folders and files, which is the most that a host watches",
                self.most
            ),
            Some(why) => format!(
                "the system lets the host watch no more than {} folders and files: {why}",
                self.count
            ),
        }
    }
}

fn asked_shown(asked: &[Asked], of: usize) -> String {
    asked[of].shown()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::rc::Rc;

    use cotl_core::{Duration as Passed, Time};
    use cotl_rules::{Now, Setup, Source as RuleFile};

    use super::*;

    /// A folder of one test, whose files the patterns name by whole paths.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("cotl-changes-{}-{name}", std::process::id());
            let folder = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("a folder");
            Self(folder)
        }

        fn path(&self, name: &str) -> String {
            let path = self.0.join(name);
            path.to_str().expect("UTF-8").to_owned()
        }

        fn write(&self, name: &str, text: &str) {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
            fs::write(path, text).expect("a file");
        }

        /// The files of one rule that asks for this pattern in the folder.
        fn watched(&self, pattern: &str, most: usize) -> Result<Changes, NotWatched> {
            let rules = format!("on file.changed \"{}\" {{ }}\n", self.path(pattern));
            let host = crate::host_of_rules(None, None, false).expect("the host");
            let zone = Rc::new(crate::script::Shows::System);
            let now = Now {
                passed: Passed(0),
                wall: Time::FIRST,
            };
            let file = RuleFile {
                name: "it.cotl",
                text: &rules,
            };
            let mut none = |_: &str| Ok(None);
            let mut files = crate::rules::NoFiles;
            let setup = Setup::new(host, zone, &mut files, &mut none);
            let rules = Rules::new(&[file], setup, now).expect("the rules");
            let changes = Changes::with_most(&rules, most)?;
            Ok(changes.expect("a rule names the event"))
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Changes {
        /// What has changed by now, by the last parts of the paths, and what was said.
        fn now(&mut self) -> (Vec<String>, Vec<String>) {
            let mut said = Vec::new();
            let mut at = Instant::now();
            for _ in 0..1000 {
                self.is_told(at);
                let came = self.come(at, |line| said.push(line.to_owned()));
                if !came.is_empty() || self.due().is_none() {
                    let paths = came.into_iter().flat_map(|(_, paths)| paths);
                    let name = |path: String| path.rsplit('/').next().map(str::to_owned);
                    return (paths.filter_map(name).collect(), said);
                }
                at += QUIET;
            }
            panic!("it is never quiet");
        }
    }

    fn nothing() -> (Vec<String>, Vec<String>) {
        (Vec::new(), Vec::new())
    }

    /// Two writes that the system gives one time, as Linux did within a tick: the size and the
    /// time are as they were, and the notice alone says that something was written.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_write_at_the_time_that_was_seen_is_a_change() {
        let folder = Folder::new("fresh");
        folder.write("a", "one");
        folder.write("b", "one");
        let at = SystemTime::now();
        let is_at = |name: &str| {
            let file = fs::File::options().write(true).open(folder.0.join(name));
            let file = file.expect("the file");
            file.set_modified(at).expect("its time");
        };
        is_at("a");
        is_at("b");
        let mut changes = folder.watched("*", 100).expect("it is watched");
        let was_fresh = |changes: &mut Changes, is: bool| {
            let seen = changes
                .folders
                .values_mut()
                .flat_map(|of| of.files.values_mut());
            seen.for_each(|seen| seen.is_fresh = is);
        };
        was_fresh(&mut changes, true);
        folder.write("a", "two");
        is_at("a");
        // What gets another right is not written.
        let rights = fs::metadata(folder.0.join("b"))
            .expect("the file")
            .permissions();
        fs::set_permissions(folder.0.join("b"), rights).expect("its rights");
        assert_eq!(changes.now(), (vec!["a".to_owned()], Vec::new()));
        // One that was seen long after it was written has another time with each write, but
        // where a program puts the time back. That is not looked for.
        was_fresh(&mut changes, false);
        folder.write("a", "six");
        is_at("a");
        assert_eq!(changes.now(), nothing());

        let about = fs::metadata(folder.0.join("a")).expect("the file");
        let late = Duration::from_millis(19);
        for now in [at, at + late, at - late] {
            assert!(is_fresh(&about, now), "{now:?}");
        }
        for now in [at + TICK, at - TICK, at + LONGEST] {
            assert!(!is_fresh(&about, now), "{now:?}");
        }
    }

    #[test]
    fn a_host_watches_so_many_folders_and_files_and_says_so() {
        let folder = Folder::new("many");
        folder.write("src/a.rs", "");
        folder.write("src/deep/b.rs", "");
        folder.write("src/other.txt", "");
        let there = folder.watched("src/**/*.rs", MOST).expect("few").count;
        let of = |most: usize| folder.watched("src/**/*.rs", most);
        let refused = of(there - 1).err().expect("one is too many");
        assert_eq!(refused.rule, 0);
        assert!(
            refused.message.ends_with(&format!(
                "there are more than {} folders and files, which is the most that a host watches",
                there - 1
            )),
            "{}",
            refused.message
        );
        // Exactly as many as there may be, and one more: it is said once, those that are known
        // are watched as before, and one that goes makes room.
        let mut changes = of(there).expect("as many as there may be");
        folder.write("src/c.rs", "");
        let (paths, said) = changes.now();
        assert_eq!((paths.len(), said.len()), (0, 1), "{said:?}");
        assert!(said[0].ends_with("what comes to be there now sets nothing off"));
        folder.write("src/d.rs", "");
        folder.write("src/deep/b.rs", "bb");
        assert_eq!(changes.now(), (vec!["b.rs".to_owned()], Vec::new()));
        fs::remove_file(folder.path("src/d.rs")).expect("it is removed");
        fs::remove_file(folder.path("src/a.rs")).expect("it is removed");
        assert_eq!(changes.now().0, ["a.rs", "c.rs"]);
        assert_eq!(changes.count, there);
        folder.write("src/c.rs", "cc");
        assert_eq!(changes.now().0, ["c.rs"]);
    }

    #[test]
    fn nothing_is_lost_where_the_system_lost_notices() {
        let folder = Folder::new("lost");
        folder.write("src/a.rs", "");
        folder.write("src/deep/b.rs", "");
        folder.write("src/deep/far/c.rs", "");
        let mut changes = folder.watched("src/**/*.rs", MOST).expect("few");
        let count = changes.count;
        folder.write("src/deep/b.rs", "bb");
        folder.write("src/new/d.rs", "d");
        fs::remove_dir_all(folder.path("src/deep/far")).expect("it is removed");
        // The notices are heard and let go, as where the queue of the system was full.
        changes.notices.hear(|_| {});
        assert_eq!(changes.now(), nothing());
        changes.lost = true;
        changes.first = Some(Instant::now());
        assert_eq!(changes.now().0, ["b.rs", "c.rs", "d.rs"]);
        assert_eq!(changes.count, count);
        // Each folder is watched as it was before, also the new one.
        folder.write("src/new/d.rs", "dd");
        folder.write("src/a.rs", "aa");
        assert_eq!(changes.now().0, ["a.rs", "d.rs"]);
        assert_eq!(changes.now(), nothing());
    }

    #[test]
    fn what_is_watched_no_longer_is_held_no_longer() {
        let folder = Folder::new("held");
        folder.write("src/a/b/c.rs", "");
        folder.write("src/d.rs", "");
        let mut changes = folder.watched("src/**/*.rs", MOST).expect("few");
        let (count, held) = (changes.count, changes.by.len());
        for turn in 0..3 {
            fs::rename(folder.path("src/a"), folder.path("away")).expect("it is renamed");
            assert_eq!(changes.now().0, ["c.rs"], "{turn}");
            assert!(changes.count == count - 3 && changes.by.len() < held);
            // Nothing is told of what lies elsewhere.
            folder.write("away/b/c.rs", "c");
            assert!(!changes.hear().1);
            fs::rename(folder.path("away"), folder.path("src/a")).expect("it is renamed");
            assert_eq!(changes.now().0, ["c.rs"], "{turn}");
            assert_eq!((changes.count, changes.by.len()), (count, held));
        }
        // What a link leads to is watched itself, and no longer once the link has gone.
        folder.write("elsewhere", "");
        std::os::unix::fs::symlink("../elsewhere", folder.path("src/link.rs")).expect("a link");
        assert_eq!(changes.now().0, ["link.rs"]);
        assert_eq!((changes.count, changes.by.len()), (count + 1, held + 1));
        fs::remove_file(folder.path("src/link.rs")).expect("it is removed");
        assert_eq!(changes.now().0, ["link.rs"]);
        assert_eq!((changes.count, changes.by.len()), (count, held));
        // The system gives the number of a folder that has gone to another one, and so the
        // host does not take the new one for the old one that it watched.
        fs::remove_dir_all(folder.path("src/a")).expect("it is removed");
        // The system says so once nothing has the folder open, and a program that is being
        // started by another test may have it for a moment.
        let began = Instant::now();
        while changes.folders[&folder.path("src/a")].hold.is_some() {
            assert!(began.elapsed() < Duration::from_secs(20), "nothing is told");
            std::thread::sleep(Duration::from_millis(1));
            changes.hear();
        }
    }

    /// A file that is put in the place of another may have the size and the time of that one,
    /// as those of a package have: it is another file.
    #[test]
    fn a_file_in_the_place_of_another_is_a_change() {
        let folder = Folder::new("replaced");
        let long_ago = SystemTime::now() - Duration::from_secs(3600);
        for (name, text) in [("a", "one"), ("b", "two")] {
            folder.write(name, text);
            let file = fs::File::options().write(true).open(folder.0.join(name));
            let file = file.expect("the file");
            file.set_modified(long_ago).expect("its time");
        }
        let mut changes = folder.watched("*", 100).expect("it is watched");
        fs::rename(folder.path("b"), folder.path("a")).expect("it is renamed");
        assert_eq!(changes.now().0, ["a", "b"]);
    }

    #[test]
    fn a_folder_that_has_gone_is_told_of_once() {
        let folder = Folder::new("gone");
        folder.write("src/a.rs", "");
        let mut changes = folder.watched("src/*.rs", 100).expect("it is watched");
        fs::remove_dir_all(folder.path("src")).expect("it is removed");
        let (paths, said) = changes.now();
        assert_eq!(
            (paths, said.len()),
            (vec!["a.rs".to_owned()], 1),
            "{said:?}"
        );
        // The name is there again, and it is no folder.
        folder.write("src", "");
        assert_eq!(changes.now(), nothing());
        fs::remove_file(folder.path("src")).expect("it is removed");
        folder.write("src/a.rs", "");
        assert_eq!(changes.now(), (vec!["a.rs".to_owned()], Vec::new()));
    }

    /// The system holds so many notices and lets the others go: what they were about is found
    /// all the same, also in a folder of which it told nothing.
    #[cfg(target_os = "linux")]
    #[test]
    fn what_the_system_had_no_room_to_tell_is_found() {
        let folder = Folder::new("overflow");
        folder.write("a", "");
        folder.write("below/c", "");
        let mut changes = folder.watched("**", 100).expect("it is watched");
        let most = fs::read_to_string("/proc/sys/fs/inotify/max_queued_events");
        let most = most.expect("the file").trim().parse::<usize>();
        // There and back again is four notices.
        for _ in 0..=most.expect("a number") / 4 {
            fs::rename(folder.path("a"), folder.path("b")).expect("it is renamed");
            fs::rename(folder.path("b"), folder.path("a")).expect("it is renamed");
        }
        folder.write("below/c", "c");
        assert_eq!(changes.now().0, ["c"]);
    }

    /// What is written without a pause is told as well, a second after it began.
    #[test]
    fn what_goes_on_and_on_is_told_after_a_second() {
        let folder = Folder::new("on-and-on");
        folder.write("a", "");
        let mut changes = folder.watched("*", 100).expect("it is watched");
        let first = Instant::now();
        let (mut at, mut text) = (first, String::new());
        changes.is_told(at);
        for _ in 0..100 {
            text.push('x');
            folder.write("a", &text);
            if !changes.come(at, |_| {}).is_empty() {
                assert_eq!(at, first + LONGEST);
                return;
            }
            at = changes.due().expect("it waits for quiet");
        }
        panic!("it is never told");
    }

    #[test]
    fn what_no_rule_asks_for_wakes_the_host_seldom_and_makes_it_look_at_nothing() {
        let folder = Folder::new("others");
        folder.write("src/a.rs", "");
        let mut changes = folder.watched("src/*.rs", MOST).expect("few");
        let now = Instant::now();
        folder.write("src/log.txt", "a line");
        changes.is_told(now);
        assert!(changes.come(now, |_| {}).is_empty());
        if cfg!(target_os = "linux") {
            assert!(changes.stale.is_empty() && changes.first.is_none());
        }
        // The host does not wait for the system before a while has passed.
        assert!(changes.waits_for().is_none());
        assert_eq!(changes.due(), Some(now + QUIET));
        // A change in that time is told as it is otherwise, once it is quiet.
        folder.write("src/a.rs", "a");
        let at = now + QUIET;
        assert!(changes.come(at, |_| {}).is_empty());
        assert_eq!(changes.come(at + QUIET, |_| {}).len(), 1);
        assert!(changes.waits_for().is_some() && changes.due().is_none());
        // Of a folder that has no such files, only the names matter.
        folder.write("src/below/a.rs", "");
        let mut changes = folder.watched("src/*/a.rs", MOST).expect("few");
        folder.write("src/a.rs", "ab");
        // The folder above is watched for the name of this one, and other tests have theirs in it.
        let mut is_told = false;
        changes.notices.hear(|notice| {
            is_told |= matches!(
                notice,
                Notice::Of {
                    name: Some("a.rs"),
                    ..
                }
            );
        });
        assert!(!is_told);
    }
}
