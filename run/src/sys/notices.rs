//! What the system tells of folders and files that are watched: `inotify` on Linux and
//! `kqueue` on macOS. A notice says no more than where to look. What has changed is found by
//! looking, so that it is the same on both, and nothing is lost where the system lost notices.

use std::io;
use std::os::fd::BorrowedFd;
use std::path::Path;

/// What the system told.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "android")),
    allow(
        dead_code,
        reason = "macOS loses no notice, and a system that watches nothing has none"
    )
)]
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Notice<'a> {
    /// Something is another in what this number watches.
    Of {
        /// The number of the watch.
        by: i32,
        /// The name in the folder that it is about, where the system says one.
        name: Option<&'a str>,
        /// Whether the name is that of a folder.
        is_folder: bool,
        /// Whether something was written to the file of this name. A system whose times tell
        /// two writes apart has no need to say so.
        is_written: bool,
    },
    /// What this number watched has gone, and the watch with it.
    Gone(i32),
    /// The system had more to tell than it holds, and let some of it go.
    Lost,
}

/// How often the host reads at one time what the system has to tell. That is a queue of Linux
/// which is full of short names, or a notice for each thing that may be watched on macOS.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "macos"))]
const MOST_READS: usize = 512;

/// Whether the system refused to watch one more for the number of those that it watches.
pub(crate) fn is_full(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ENOSPC | libc::EMFILE | libc::ENFILE | libc::ENOMEM)
    )
}

/// What a person is told where the system refused to watch one more, by [`is_full`].
pub(crate) fn why_full(error: &io::Error) -> String {
    if cfg!(any(target_os = "linux", target_os = "android"))
        && error.raw_os_error() == Some(libc::ENOSPC)
    {
        // Its own words are of a disk that is full.
        return "the system watches nothing more for this user: \
                `fs.inotify.max_user_watches` is reached"
            .to_owned();
    }
    format!("the system watches nothing more: {error}")
}

/// What a person is told where the system gave no queue of notices.
pub(crate) fn why_no_queue(error: &io::Error) -> String {
    if cfg!(any(target_os = "linux", target_os = "android"))
        && error.raw_os_error() == Some(libc::EMFILE)
    {
        return "the system lets no more programs of this user watch files: \
                `fs.inotify.max_user_instances` is reached"
            .to_owned();
    }
    error.to_string()
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod of_system {
    use std::ffi::CString;
    use std::fs::File;
    use std::io::Read;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;

    use super::{BorrowedFd, Notice, Path, io};

    /// The names of a folder: one that is made, that goes, or that comes from elsewhere. And
    /// the folder itself, which goes.
    const NAMES: u32 = libc::IN_CREATE
        | libc::IN_DELETE
        | libc::IN_MOVED_FROM
        | libc::IN_MOVED_TO
        | libc::IN_DELETE_SELF
        | libc::IN_MOVE_SELF;
    /// What is written to a file, and its times.
    const FILES: u32 = libc::IN_MODIFY | libc::IN_CLOSE_WRITE | libc::IN_ATTRIB;
    /// The head of a notice: the number, what it is, a number that is of no use here, and the
    /// bytes of the name behind it.
    const HEAD: usize = 16;

    /// A queue of notices.
    #[derive(Debug)]
    pub(crate) struct Notices(File);

    /// Something that is watched, until it is let go.
    #[derive(Debug)]
    pub(crate) struct Hold(i32);

    impl Hold {
        /// The number by which a notice names it. Two paths to one folder have one number.
        pub(crate) fn number(&self) -> i32 {
            self.0
        }
    }

    impl Notices {
        /// A queue that watches nothing yet.
        pub(crate) fn new() -> io::Result<Self> {
            // SAFETY: the call takes two flags and no pointer.
            let queue = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
            if queue == -1 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the number is that of a file which was opened just now, and nothing
            // else has it.
            Ok(Self(unsafe { File::from_raw_fd(queue) }))
        }

        /// The file that can be read when there is a notice.
        pub(crate) fn fd(&self) -> BorrowedFd<'_> {
            self.0.as_fd()
        }

        /// Whether a file has to be watched itself, beside its folder. One that a link leads
        /// to lies elsewhere.
        pub(crate) fn wants_file(is_link: bool, _: bool) -> bool {
            is_link
        }

        /// Watches a folder: its names, and with `files` what is written to those in it.
        pub(crate) fn folder(&self, path: &Path, files: bool) -> io::Result<Hold> {
            let of = if files { NAMES | FILES } else { NAMES };
            // Two paths may lead to one folder, and the second may want less than the first.
            // A file that was removed may still be written to, and is none of the folder.
            let how = libc::IN_ONLYDIR | libc::IN_MASK_ADD | libc::IN_EXCL_UNLINK;
            self.watch(path, of | how)
        }

        /// Watches a file, or what a link leads to.
        pub(crate) fn file(&self, path: &Path) -> io::Result<Hold> {
            let of = FILES | libc::IN_DELETE_SELF | libc::IN_MOVE_SELF;
            self.watch(path, of | libc::IN_MASK_ADD)
        }

        fn watch(&self, path: &Path, of: u32) -> io::Result<Hold> {
            let path = CString::new(path.as_os_str().as_bytes())?;
            // SAFETY: the queue is open, and the path is a text of C that lives through the
            // call, which keeps no pointer.
            let number = unsafe { libc::inotify_add_watch(self.0.as_raw_fd(), path.as_ptr(), of) };
            match number {
                -1 => Err(io::Error::last_os_error()),
                _ => Ok(Hold(number)),
            }
        }

        /// Watches it no longer. No other hold has the number.
        #[allow(
            clippy::needless_pass_by_value,
            reason = "what is let go is held no longer"
        )]
        pub(crate) fn let_go(&self, hold: Hold) {
            // SAFETY: the call takes two numbers. One that is watched no longer is refused.
            unsafe { libc::inotify_rm_watch(self.0.as_raw_fd(), hold.0) };
        }

        /// Hears what the system has to tell, and waits for nothing. Where more comes while it
        /// hears, it leaves the rest for another time.
        pub(crate) fn hear(&mut self, mut to: impl FnMut(Notice<'_>)) {
            // The system gives whole notices, and none is longer than the longest name.
            let mut room = [0u8; 1 << 14];
            for _ in 0..super::MOST_READS {
                let Ok(read @ 1..) = self.0.read(&mut room) else {
                    break;
                };
                let mut left = &room[..read];
                while let Some((head, rest)) = left.split_at_checked(HEAD) {
                    let part = |at: usize| [head[at], head[at + 1], head[at + 2], head[at + 3]];
                    let by = i32::from_ne_bytes(part(0));
                    let what = u32::from_ne_bytes(part(4));
                    let length = u32::from_ne_bytes(part(12)) as usize;
                    let (name, rest) = rest.split_at(length.min(rest.len()));
                    left = rest;
                    if what & libc::IN_Q_OVERFLOW != 0 {
                        to(Notice::Lost);
                        continue;
                    }
                    if what & (libc::IN_IGNORED | libc::IN_UNMOUNT) != 0 {
                        to(Notice::Gone(by));
                        continue;
                    }
                    // Zeroes fill the name up.
                    let end = name.iter().position(|byte| *byte == 0);
                    let name = &name[..end.unwrap_or(name.len())];
                    // A name that is no text is one that no pattern fits.
                    let Ok(name) = std::str::from_utf8(name) else {
                        continue;
                    };
                    to(Notice::Of {
                        by,
                        name: (!name.is_empty()).then_some(name),
                        is_folder: what & libc::IN_ISDIR != 0,
                        is_written: what & libc::IN_MODIFY != 0,
                    });
                }
            }
        }
    }
}

#[cfg(target_os = "macos")]
mod of_system {
    use std::ffi::CString;
    use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;
    use std::ptr;

    use super::{BorrowedFd, Notice, Path, io};

    /// What the system tells of something that is open here.
    const OF: u32 = libc::NOTE_WRITE
        | libc::NOTE_EXTEND
        | libc::NOTE_ATTRIB
        | libc::NOTE_LINK
        | libc::NOTE_DELETE
        | libc::NOTE_RENAME
        | libc::NOTE_REVOKE;

    /// A queue of notices.
    #[derive(Debug)]
    pub(crate) struct Notices(OwnedFd);

    /// Something that is watched, until it is let go: it is open for as long.
    #[derive(Debug)]
    pub(crate) struct Hold(OwnedFd);

    impl Hold {
        /// The number by which a notice names it.
        pub(crate) fn number(&self) -> i32 {
            self.0.as_raw_fd()
        }
    }

    impl Notices {
        /// A queue that watches nothing yet.
        pub(crate) fn new() -> io::Result<Self> {
            // SAFETY: the call takes nothing.
            let queue = unsafe { libc::kqueue() };
            if queue == -1 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the number is that of a file which was opened just now, and nothing
            // else has it.
            let queue = unsafe { OwnedFd::from_raw_fd(queue) };
            // SAFETY: the file is open, and the call takes a flag and no pointer. A program
            // that is started does not have the queue.
            unsafe { libc::fcntl(queue.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
            Ok(Self(queue))
        }

        /// The file that can be read when there is a notice.
        pub(crate) fn fd(&self) -> BorrowedFd<'_> {
            self.0.as_fd()
        }

        /// Whether a file has to be watched itself, beside its folder: the system tells of a
        /// folder which names it has, and nothing of what is written to them. To watch one is
        /// to open it, which for a pipe or a device others would notice.
        pub(crate) fn wants_file(_: bool, is_file: bool) -> bool {
            is_file
        }

        /// Watches the names of a folder.
        pub(crate) fn folder(&self, path: &Path, _: bool) -> io::Result<Hold> {
            self.watch(path, libc::O_DIRECTORY)
        }

        /// Watches a file, or what a link leads to.
        pub(crate) fn file(&self, path: &Path) -> io::Result<Hold> {
            self.watch(path, 0)
        }

        fn watch(&self, path: &Path, how: i32) -> io::Result<Hold> {
            let path = CString::new(path.as_os_str().as_bytes())?;
            let how = how | libc::O_EVTONLY | libc::O_CLOEXEC | libc::O_NONBLOCK;
            // SAFETY: the path is a text of C that lives through the call.
            let file = unsafe { libc::open(path.as_ptr(), how) };
            if file == -1 {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: the number is that of a file which was opened just now, and nothing
            // else has it.
            let file = unsafe { OwnedFd::from_raw_fd(file) };
            let asked = libc::kevent {
                ident: file.as_raw_fd() as usize,
                filter: libc::EVFILT_VNODE,
                flags: libc::EV_ADD | libc::EV_CLEAR,
                fflags: OF,
                data: 0,
                udata: ptr::null_mut(),
            };
            // SAFETY: the queue is open. It reads one entry, which lives through the call, and
            // has no room to write to.
            let done = unsafe {
                libc::kevent(
                    self.0.as_raw_fd(),
                    &raw const asked,
                    1,
                    ptr::null_mut(),
                    0,
                    ptr::null(),
                )
            };
            match done {
                -1 => Err(io::Error::last_os_error()),
                _ => Ok(Hold(file)),
            }
        }

        /// Watches it no longer: the system lets the notices of a file go that is closed.
        #[allow(clippy::unused_self, reason = "another system asks its queue for it")]
        pub(crate) fn let_go(&self, hold: Hold) {
            drop(hold);
        }

        /// Hears what the system has to tell, and waits for nothing. Where more comes while it
        /// hears, it leaves the rest for another time.
        pub(crate) fn hear(&mut self, mut to: impl FnMut(Notice<'_>)) {
            const ROOM: usize = 64;
            let none = libc::timespec {
                tv_sec: 0,
                tv_nsec: 0,
            };
            for _ in 0..super::MOST_READS {
                let empty = libc::kevent {
                    ident: 0,
                    filter: 0,
                    flags: 0,
                    fflags: 0,
                    data: 0,
                    udata: ptr::null_mut(),
                };
                let mut room = [empty; ROOM];
                // SAFETY: the queue is open. It is given nothing to read, and writes entries
                // into the room, as many as there is room for. The time is none.
                let came = unsafe {
                    libc::kevent(
                        self.0.as_raw_fd(),
                        ptr::null(),
                        0,
                        room.as_mut_ptr(),
                        ROOM as i32,
                        &raw const none,
                    )
                };
                let came = usize::try_from(came).unwrap_or(0);
                for notice in &room[..came] {
                    let by = notice.ident as i32;
                    eprintln!("notice {by} {:#x}", notice.fflags);
                    let gone = libc::NOTE_DELETE | libc::NOTE_REVOKE;
                    to(if notice.fflags & gone == 0 {
                        Notice::Of {
                            by,
                            name: None,
                            is_folder: false,
                            is_written: false,
                        }
                    } else {
                        Notice::Gone(by)
                    });
                }
                if came < ROOM {
                    break;
                }
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "android", target_os = "macos")))]
mod of_system {
    use super::{BorrowedFd, Notice, Path, io};

    /// A queue of notices, which this host does not have on this system.
    #[derive(Debug)]
    pub(crate) enum Notices {}

    /// Something that is watched, which nothing is on this system.
    #[derive(Debug)]
    pub(crate) enum Hold {}

    impl Hold {
        pub(crate) fn number(&self) -> i32 {
            match *self {}
        }
    }

    impl Notices {
        pub(crate) fn new() -> io::Result<Self> {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "this host watches no files on this system",
            ))
        }

        pub(crate) fn fd(&self) -> BorrowedFd<'_> {
            match *self {}
        }

        pub(crate) fn wants_file(_: bool, _: bool) -> bool {
            false
        }

        pub(crate) fn folder(&self, _: &Path, _: bool) -> io::Result<Hold> {
            match *self {}
        }

        pub(crate) fn file(&self, _: &Path) -> io::Result<Hold> {
            match *self {}
        }

        pub(crate) fn let_go(&self, hold: Hold) {
            match hold {}
        }

        pub(crate) fn hear(&mut self, _: impl FnMut(Notice<'_>)) {
            match *self {}
        }
    }
}

pub(crate) use of_system::{Hold, Notices};
