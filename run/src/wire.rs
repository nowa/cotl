//! What the host and a process that does uses for it write to one another.
//!
//! The two are one program, started twice, so the form of the bytes is its own and
//! may change with it. Each thing that is written is a frame: its length in eight
//! bytes, and then its bytes. What is read is held to that form all the same: a
//! frame that is no such thing is read as nothing, and the one that reads it ends
//! what it does with the other.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;

use cotl_core::{Sent, SentFailure, UseApart, Used};

use crate::apart::{Handed, How, Report, Shared};

/// What the host writes to a process that does uses for it.
#[derive(Debug)]
pub(crate) enum ToProcess {
    /// What the process has of the run, before anything else.
    Shared(Shared),
    /// Something to do, with the number of what the run asked.
    Handed(u32, Handed),
    /// The run is being ended: the process ends the use that it does as at a signal
    /// with this number, with its deferred steps.
    End(i32),
    /// The host waits for the deferred steps no longer.
    GiveUp,
}

fn put(out: &mut Vec<u8>, number: u64) {
    out.extend_from_slice(&number.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

fn take_byte(bytes: &mut &[u8]) -> Option<u8> {
    let (first, rest) = bytes.split_first()?;
    *bytes = rest;
    Some(*first)
}

fn take(bytes: &mut &[u8]) -> Option<u64> {
    let (number, rest) = bytes.split_first_chunk::<8>()?;
    *bytes = rest;
    Some(u64::from_le_bytes(*number))
}

fn take_bytes<'b>(bytes: &mut &'b [u8]) -> Option<&'b [u8]> {
    let length = usize::try_from(take(bytes)?).ok()?;
    let (taken, rest) = bytes.split_at_checked(length)?;
    *bytes = rest;
    Some(taken)
}

fn take_text(bytes: &mut &[u8]) -> Option<String> {
    String::from_utf8(take_bytes(bytes)?.to_vec()).ok()
}

impl ToProcess {
    /// The bytes of a frame that holds this.
    pub(crate) fn written(&self) -> Vec<u8> {
        let mut out = vec![0; 8];
        match self {
            Self::Shared(shared) => {
                out.extend([0, u8::from(shared.trace)]);
                for text in [&shared.file, &shared.known, &shared.text] {
                    put_bytes(&mut out, text.as_bytes());
                }
                put(&mut out, shared.used.len() as u64);
                for ((from, path), used) in &shared.used {
                    for text in [from, path, &used.name, &used.text] {
                        put_bytes(&mut out, text.as_bytes());
                    }
                }
                match &shared.place {
                    None => out.push(0),
                    Some(place) => {
                        out.push(1);
                        put_bytes(&mut out, place.as_bytes());
                    }
                }
                put(&mut out, shared.packs.len() as u64);
                for pack in &shared.packs {
                    put_bytes(&mut out, pack.as_bytes());
                }
            }
            Self::Handed(id, handed) => {
                out.push(1);
                put(&mut out, u64::from(*id));
                match handed {
                    Handed::Use { of, .. } => {
                        out.push(0);
                        of.write(&mut out);
                    }
                    Handed::Call { action, args } => {
                        out.push(1);
                        put_bytes(&mut out, action.as_bytes());
                        args.write(&mut out);
                    }
                    Handed::Quit => out.push(2),
                }
            }
            Self::End(signal) => {
                out.push(2);
                put(&mut out, *signal as u64);
            }
            Self::GiveUp => out.push(3),
        }
        framed(out)
    }

    /// What the bytes inside a frame hold.
    pub(crate) fn read(mut bytes: &[u8]) -> Option<Self> {
        let bytes = &mut bytes;
        let read = match take_byte(bytes)? {
            0 => {
                let trace = take_byte(bytes)? != 0;
                let (file, known, text) = (take_text(bytes)?, take_text(bytes)?, take_text(bytes)?);
                let count = usize::try_from(take(bytes)?).ok()?;
                let mut used = Vec::new();
                for _ in 0..count {
                    let (from, path) = (take_text(bytes)?, take_text(bytes)?);
                    let (name, text) = (take_text(bytes)?, take_text(bytes)?);
                    used.push(((from, path), Used { name, text }));
                }
                let place = match take_byte(bytes)? {
                    0 => None,
                    _ => Some(take_text(bytes)?),
                };
                let count = usize::try_from(take(bytes)?).ok()?;
                let mut packs = Vec::new();
                for _ in 0..count {
                    packs.push(take_text(bytes)?);
                }
                Self::Shared(Shared {
                    trace,
                    file,
                    known,
                    text,
                    used,
                    place,
                    packs,
                })
            }
            1 => {
                let id = u32::try_from(take(bytes)?).ok()?;
                let handed = match take_byte(bytes)? {
                    0 => Handed::Use {
                        of: UseApart::read(bytes)?,
                        file: 0,
                    },
                    1 => Handed::Call {
                        action: take_text(bytes)?.into(),
                        args: Sent::read(bytes)?,
                    },
                    2 => Handed::Quit,
                    _ => return None,
                };
                Self::Handed(id, handed)
            }
            2 => Self::End(i32::try_from(take(bytes)?).ok()?),
            3 => Self::GiveUp,
            _ => return None,
        };
        bytes.is_empty().then_some(read)
    }
}

/// Writes the length of a frame into the eight bytes that were left for it.
fn framed(mut out: Vec<u8>) -> Vec<u8> {
    let length = (out.len() - 8) as u64;
    out[..8].copy_from_slice(&length.to_le_bytes());
    out
}

impl Report {
    /// The bytes of a frame that holds the report. The place of the thread is that
    /// of the one who reads, and is not written.
    pub(crate) fn written(&self) -> Vec<u8> {
        let mut out = vec![0; 8];
        put(&mut out, u64::from(self.id));
        out.push(u8::from(self.call));
        match &self.how {
            How::Gave(gave) => {
                out.push(0);
                gave.write(&mut out);
            }
            How::Failed(failure) => {
                out.push(1);
                failure.write(&mut out);
            }
            How::Stopped => out.push(2),
            How::Signal(signal) => {
                out.push(3);
                put(&mut out, *signal as u64);
            }
        }
        put(&mut out, self.temps.len() as u64);
        for path in &self.temps {
            put_bytes(&mut out, path.as_os_str().as_bytes());
        }
        framed(out)
    }

    /// What the bytes inside a frame hold, as the report of the process at a place.
    pub(crate) fn read(mut bytes: &[u8], thread: usize) -> Option<Self> {
        let bytes = &mut bytes;
        let id = u32::try_from(take(bytes)?).ok()?;
        let call = take_byte(bytes)? != 0;
        let how = match take_byte(bytes)? {
            0 => How::Gave(Sent::read(bytes)?),
            1 => How::Failed(SentFailure::read(bytes)?),
            2 => How::Stopped,
            3 => How::Signal(i32::try_from(take(bytes)?).ok()?),
            _ => return None,
        };
        let count = usize::try_from(take(bytes)?).ok()?;
        let mut temps = Vec::new();
        for _ in 0..count {
            let path = OsString::from_vec(take_bytes(bytes)?.to_vec());
            temps.push(PathBuf::from(path));
        }
        bytes.is_empty().then_some(Self {
            thread,
            id,
            how,
            temps,
            call,
        })
    }
}

/// The frames that come from the other, as their bytes are read.
#[derive(Debug, Default)]
pub(crate) struct Frames {
    /// What was read and is no whole frame yet.
    bytes: VecDeque<u8>,
}

impl Frames {
    /// Takes bytes that were read.
    pub(crate) fn feed(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
    }

    /// The next frame that has come whole: the bytes inside it.
    pub(crate) fn next(&mut self) -> Option<Vec<u8>> {
        if self.bytes.len() < 8 {
            return None;
        }
        let mut length = [0u8; 8];
        for (place, byte) in length.iter_mut().zip(self.bytes.iter()) {
            *place = *byte;
        }
        let length = usize::try_from(u64::from_le_bytes(length)).ok()?;
        if self.bytes.len() - 8 < length {
            return None;
        }
        self.bytes.drain(..8);
        Some(self.bytes.drain(..length).collect())
    }
}

/// Writes a frame, whole.
pub(crate) fn send(to: &mut impl Write, frame: &[u8]) -> io::Result<()> {
    to.write_all(frame)?;
    to.flush()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cotl_core::{Failure, FailureCode, Value};

    #[test]
    fn what_is_written_is_read_as_it_was() {
        let shared = Shared {
            trace: true,
            file: "script.cotl".into(),
            known: "/x/script.cotl".into(),
            text: "action main() {\n}\n".into(),
            used: vec![(
                ("/x/script.cotl".into(), "lib.cotl".into()),
                Used {
                    name: "/x/lib.cotl".into(),
                    text: "let a = 1\n".into(),
                },
            )],
            place: Some("{}".into()),
            packs: vec!["{\"pack\": \"a\"}".into(), String::new()],
        };
        let call = Handed::Call {
            action: "file.copy".into(),
            args: Sent::of(&Value::text("a")),
        };
        let written: Vec<Vec<u8>> = vec![
            ToProcess::Shared(shared).written(),
            ToProcess::Handed(7, call).written(),
            ToProcess::Handed(8, Handed::Quit).written(),
            ToProcess::End(15).written(),
            ToProcess::GiveUp.written(),
        ];
        // The bytes come in pieces of any size, and each frame is read once whole.
        let all: Vec<u8> = written.concat();
        let mut frames = Frames::default();
        let mut read = Vec::new();
        for piece in all.chunks(5) {
            frames.feed(piece);
            while let Some(frame) = frames.next() {
                read.push(ToProcess::read(&frame).expect("a frame"));
            }
        }
        let again: Vec<Vec<u8>> = read.iter().map(ToProcess::written).collect();
        assert_eq!(again, written);
        assert!(
            matches!(&read[0], ToProcess::Shared(shared) if shared.trace && shared.used.len() == 1)
        );
        assert!(matches!(&read[3], ToProcess::End(15)));

        let failure = Failure::new(FailureCode::Other("io".into()), "no room");
        let reports = [
            (How::Gave(Sent::of(&Value::Int(3))), vec![]),
            (
                How::Failed(SentFailure::of(&failure)),
                vec![PathBuf::from("/tmp/a b")],
            ),
            (How::Stopped, vec![]),
            (
                How::Signal(2),
                vec![PathBuf::from("/tmp/x"), PathBuf::from("y")],
            ),
        ];
        for (how, temps) in reports {
            let report = Report {
                thread: 0,
                id: 9,
                how,
                temps,
                call: true,
            };
            let written = report.written();
            let read = Report::read(&written[8..], 4).expect("a report");
            assert_eq!((read.thread, read.id, read.call), (4, 9, true));
            assert_eq!(read.written(), written);
            // What is cut short, and what has more after it, is no report.
            for cut in 8..written.len() - 1 {
                assert!(Report::read(&written[8..cut], 0).is_none(), "at {cut}");
            }
            let mut more = written[8..].to_vec();
            more.push(0);
            assert!(Report::read(&more, 0).is_none());
        }
    }
}
