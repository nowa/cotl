//! The files that a step names for its programs: `from`, `to` and `errors_to` (RFC 0018,
//! "The pack proc").
//!
//! They are opened before any program of the step is started, in this order, so a `from`
//! that is not there leaves the file of `to` as it was. Of the two that are written, one
//! that is not there is made last, and only where both can be: a step that fails here
//! leaves no empty file. It is not made first and removed again, since a step beside this
//! one, which adds to the same file, may have opened it by then. A pipe with a name is opened only
//! once something opens its other end, and the system lets the one who asks wait until
//! then: a thread asks for such a file, so that the host goes on meanwhile, with its
//! signals, with the `within` of the step and with whatever goes on beside it.

use std::fs::{File, Metadata, Permissions};
use std::io::{self, PipeReader, PipeWriter};
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use cotl_core::{Failure, FailureCode, Fallible};

use crate::files;
use crate::sys::{self, wait_for};

/// The stack of the thread that opens them, which does nothing else.
const STACK: usize = 64 << 10;

/// How often a pipe is opened from its other end for a thread that is to leave it, with
/// 2 ms after each: a file that the system lets wait for something else holds the end of
/// a step no longer.
const GIVEN_UP: u32 = 50;

/// The files of a step, by their paths.
#[derive(Clone, Debug, Default)]
pub(crate) struct StepFiles {
    /// The standard input of the first program.
    pub(crate) from: Option<PathBuf>,
    /// The standard output of the step.
    pub(crate) to: Option<PathBuf>,
    /// The standard error of each program.
    pub(crate) errors_to: Option<PathBuf>,
    /// Whether the two that are written are added to, and not made anew.
    pub(crate) append: bool,
    /// The mask of the step, for a file that is made here.
    pub(crate) mask: Option<u32>,
}

/// Those files, open.
#[derive(Debug, Default)]
pub(crate) struct Opened {
    pub(crate) from: Option<File>,
    pub(crate) to: Option<File>,
    pub(crate) errors_to: Option<File>,
}

/// Why they are not all open. A thread hands it over, so it is no [`Failure`], whose
/// result may hold what is of one thread.
#[derive(Debug)]
enum Unopened {
    /// The system says so of the file of `from`.
    From(PathBuf, io::Error),
    /// Or of one that is written.
    To(PathBuf, io::Error),
    /// `to` and `errors_to` are one file.
    Same,
    /// The step was given up meanwhile.
    GivenUp,
}

impl Unopened {
    fn failure(self) -> Box<Failure> {
        match self {
            Self::From(path, error) => files::failed(&path.display().to_string(), &error),
            Self::To(path, error) => files::io_failure(format!("{}: {error}", path.display())),
            Self::Same => Failure::new(
                FailureCode::BadArguments,
                "`to` and `errors_to` are the same file, and each would write over the other: \
                 `errors=\"output\"` puts both into the file of `to`",
            ),
            Self::GivenUp => Failure::new(FailureCode::Limit, "the step was given up"),
        }
    }
}

/// The file of `to` or of `errors_to`. Under a mask of the step, a file that is made
/// here has the mode that a program with that mask would give it: it is made with no
/// more, and then given it whole, since the mask of the host takes bits away. A file
/// that was there keeps its mode. With `whole` its text stays for now.
fn written(path: &Path, append: bool, whole: bool, mask: Option<u32>) -> io::Result<File> {
    let mode = 0o666 & !mask.unwrap_or(0);
    if mask.is_some() {
        let made = File::options()
            .write(true)
            .append(append)
            .create_new(true)
            .mode(mode)
            .open(path);
        match made {
            Ok(file) => {
                file.set_permissions(Permissions::from_mode(mode))?;
                return Ok(file);
            }
            // It is there, or a link stands at the path: opened as without a mask,
            // and what a link leads to is made with no more than the mode.
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    File::options()
        .create(true)
        .write(true)
        .append(append)
        .truncate(!append && !whole)
        .mode(mode)
        .open(path)
}

/// Whether what the system tells of two files is of one.
fn is_one(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
}

/// How many links in a row are followed, as many as the system does.
const LINKS: u32 = 40;

/// The path at which the system makes a file that is not there: this one, or what a link
/// to nothing leads to.
fn made_at(path: &Path) -> PathBuf {
    let mut path = path.to_owned();
    for _ in 0..LINKS {
        let Ok(to) = path.read_link() else {
            break;
        };
        path = folder_of(&path).join(to);
    }
    path
}

fn folder_of(path: &Path) -> &Path {
    match path.parent() {
        Some(above) if above != Path::new("") => above,
        _ => Path::new("."),
    }
}

/// Whether two paths are of one file, before either is opened: two that are there by
/// what they lead to, and otherwise by the folder and the name.
fn same(a: &Path, b: &Path) -> bool {
    if let (Ok(a), Ok(b)) = (a.metadata(), b.metadata()) {
        return is_one(&a, &b);
    }
    let whole = |path: &Path| {
        let path = made_at(path);
        let above = folder_of(&path).canonicalize().ok()?;
        Some(above.join(path.file_name()?))
    };
    whole(a).is_some_and(|a| whole(b) == Some(a))
}

/// Whether nothing is at a path yet, and a file can be made there.
fn is_to_be_made(path: &Path) -> io::Result<bool> {
    match path.metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            sys::may_make_in(folder_of(&made_at(path)))?;
            Ok(true)
        }
        // What else is wrong with it, its opening says.
        _ => Ok(false),
    }
}

impl StepFiles {
    /// Each file that is named, with whether it is read.
    fn paths(&self) -> impl Iterator<Item = (&Path, bool)> {
        let written = [&self.to, &self.errors_to];
        let from = self.from.iter().map(|path| (path.as_path(), true));
        from.chain(
            written
                .into_iter()
                .flatten()
                .map(|path| (path.as_path(), false)),
        )
    }

    /// Whether one of them is a pipe with a name, which is opened by [`Opening`].
    pub(crate) fn may_wait(&self) -> bool {
        self.paths()
            .any(|(path, _)| path.metadata().is_ok_and(|of| of.file_type().is_fifo()))
    }

    /// Opens them, one after another. A file that is made anew is emptied once all of
    /// them are open and `to` and `errors_to` are known to be two, so that a step which
    /// fails here has emptied neither.
    pub(crate) fn open(&self) -> Fallible<Opened> {
        self.opened(&AtomicBool::new(false))
            .map_err(Unopened::failure)
    }

    fn opened(&self, given_up: &AtomicBool) -> Result<Opened, Unopened> {
        let go_on = || match given_up.load(Ordering::Acquire) {
            true => Err(Unopened::GivenUp),
            false => Ok(()),
        };
        let mut opened = Opened::default();
        if let (Some(to), Some(errors_to)) = (&self.to, &self.errors_to)
            && same(to, errors_to)
        {
            return Err(Unopened::Same);
        }
        go_on()?;
        if let Some(path) = &self.from {
            let file = File::open(path).map_err(|error| Unopened::From(path.clone(), error))?;
            opened.from = Some(file);
            go_on()?;
        }
        let both = self.to.is_some() && self.errors_to.is_some();
        let mut files = Vec::new();
        for (path, file) in [
            (&self.to, &mut opened.to),
            (&self.errors_to, &mut opened.errors_to),
        ] {
            if let Some(path) = path {
                let is_made =
                    is_to_be_made(path).map_err(|error| Unopened::To(path.clone(), error))?;
                files.push((is_made, path, file));
            }
        }
        files.sort_by_key(|(is_made, ..)| *is_made);
        for (_, path, file) in files {
            let made = written(path, self.append, both, self.mask);
            *file = Some(made.map_err(|error| Unopened::To(path.clone(), error))?);
            go_on()?;
        }
        // Two paths may be of one file that something else made meanwhile, or whose name
        // the system takes in capitals as well.
        if let (Some(to), Some(errors_to)) = (&opened.to, &opened.errors_to) {
            let told = |file: &File, path: &Option<PathBuf>| {
                let path = || path.clone().unwrap_or_default();
                file.metadata().map_err(|error| Unopened::To(path(), error))
            };
            let (about_to, about_errors) = (told(to, &self.to)?, told(errors_to, &self.errors_to)?);
            if is_one(&about_to, &about_errors) {
                return Err(Unopened::Same);
            }
            for (file, about, path) in [
                (to, about_to, &self.to),
                (errors_to, about_errors, &self.errors_to),
            ] {
                if !self.append && about.is_file() {
                    let path = || path.clone().unwrap_or_default();
                    file.set_len(0)
                        .map_err(|error| Unopened::To(path(), error))?;
                }
            }
        }
        Ok(opened)
    }
}

/// The files of a step while a thread opens them. Where this is let go, the thread is
/// waited for no longer: it is told to stop, and each pipe is opened from its other end
/// for a moment, so that the thread leaves the one that it waits at.
#[derive(Debug)]
pub(crate) struct Opening {
    step: StepFiles,
    /// Whether the thread has said how it went, and nothing holds it.
    over: bool,
    given_up: Arc<AtomicBool>,
    said: Receiver<Result<Opened, Unopened>>,
    /// It can be read, and has ended, once the thread has said how it went.
    ended: PipeReader,
}

impl Opening {
    pub(crate) fn begin(step: StepFiles) -> Fallible<Self> {
        Self::start(step)
            .map_err(|error| files::io_failure(format!("the files of the step: {error}")))
    }

    fn start(step: StepFiles) -> io::Result<Self> {
        let (ended, ends): (PipeReader, PipeWriter) = io::pipe()?;
        let given_up = Arc::new(AtomicBool::new(false));
        let (says, said) = channel();
        let (its_files, its_word) = (step.clone(), given_up.clone());
        std::thread::Builder::new()
            .name("the files of a step".to_owned())
            .stack_size(STACK)
            .spawn(move || {
                // Where nothing takes what is said, the files are closed again.
                let _ = says.send(its_files.opened(&its_word));
                drop(ends);
            })?;
        Ok(Self {
            step,
            over: false,
            given_up,
            said,
            ended,
        })
    }

    /// The files, once they are open, or the failure of the step.
    pub(crate) fn taken(&mut self) -> Option<Fallible<Opened>> {
        Some(self.said()?.map_err(Unopened::failure))
    }

    fn said(&mut self) -> Option<Result<Opened, Unopened>> {
        let said = match self.said.try_recv() {
            Ok(said) => said,
            Err(TryRecvError::Empty) => return None,
            // The thread ended without a word, which it does nowhere.
            Err(TryRecvError::Disconnected) => Err(Unopened::GivenUp),
        };
        self.over = true;
        Some(said)
    }

    /// The file to wait on until then.
    pub(crate) fn file(&self) -> BorrowedFd<'_> {
        self.ended.as_fd()
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        if self.over {
            return;
        }
        self.given_up.store(true, Ordering::Release);
        // The thread may have looked at that word just before, and come to the pipe only
        // after this opened it: so it is done again until the thread has ended.
        for _ in 0..GIVEN_UP {
            for (path, is_read) in self.step.paths() {
                if path.metadata().is_ok_and(|of| of.file_type().is_fifo()) {
                    // This waits for nothing: an end that nobody opens is refused at once.
                    let _ = File::options()
                        .read(!is_read)
                        .write(is_read)
                        .custom_flags(libc::O_NONBLOCK)
                        .open(path);
                }
            }
            if wait_for(&[self.ended.as_fd()], &[], Some(2)) == [true] {
                break;
            }
        }
    }
}

/// A pipe with a name, open to be read by a fact: once something opens its other end, or
/// nothing where a signal ends the run before that. The thread is let go as that of a step is.
///
/// A read of it does not wait. Two threads, or two programs, may read one pipe: both are told
/// that something is there, one takes it, and no signal would reach the other in a read that
/// waits. The pipe is made so once it is open, since an open that does not wait would give a
/// pipe into which nobody writes yet, which reads as one that was closed.
pub(crate) fn pipe_to_read(path: &Path) -> Option<io::Result<File>> {
    let step = StepFiles {
        from: Some(path.to_owned()),
        ..StepFiles::default()
    };
    let mut opening = match Opening::start(step) {
        Ok(opening) => opening,
        Err(error) => return Some(Err(error)),
    };
    if !sys::readable(opening.file()) {
        return None;
    }
    Some(match opening.said()? {
        Ok(Opened {
            from: Some(file), ..
        }) if is_open_elsewhere(path) => Ok(file),
        Ok(Opened {
            from: Some(file), ..
        }) => sys::no_wait(file.as_fd()).map(|()| file),
        Err(Unopened::From(_, error)) => Err(error),
        _ => return None,
    })
}

/// Whether what was opened at the path may be the open file that another program has too, so
/// that what is set on it is set for that program. Linux opens `/dev/fd/3` anew, and other
/// systems give the file that has the number.
fn is_open_elsewhere(path: &Path) -> bool {
    cfg!(not(target_os = "linux"))
        && path
            .canonicalize()
            .map_or(true, |path| path.starts_with("/dev/fd"))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::*;

    /// The thread that waits at a pipe with a name is let go with its step, whichever
    /// of the files the pipe is: nothing else ever opens it.
    #[test]
    fn a_thread_that_waits_at_a_pipe_ends_with_its_step() {
        let folder = std::env::temp_dir().join(format!("cotl-step-files-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let pipe = folder.join("pipe");
        // To the end: a program that another test starts has the ends of the pipes a moment
        // longer, and the thread is not over for as long.
        let _alone = crate::sys::alone();
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.unwrap().success());
        let one = |from: bool, to: bool, errors_to: bool| StepFiles {
            from: from.then(|| pipe.clone()),
            to: to.then(|| pipe.clone()),
            errors_to: errors_to.then(|| pipe.clone()),
            ..StepFiles::default()
        };
        for step in [
            one(true, false, false),
            one(false, true, false),
            one(false, false, true),
        ] {
            assert!(step.may_wait());
            // At once, while the thread comes to the pipe, and once it waits there.
            let soon = (0..500).map(Duration::from_micros);
            for pause in soon.chain([Duration::from_millis(20)]) {
                let mut opening = Opening::begin(step.clone()).unwrap();
                let begun = Instant::now();
                while begun.elapsed() < pause {
                    std::hint::spin_loop();
                }
                assert!(opening.taken().is_none());
                let ended = opening.ended.try_clone().unwrap();
                drop(opening);
                assert_eq!(wait_for(&[ended.as_fd()], &[], Some(0)), [true]);
            }
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
