//! The text of a run that is put away ([`crate::Run::save`]).
//!
//! `cotl run 2 HASH BYTES`: the hash is that of the files ([`crate::same`]), and the bytes,
//! in base64, are a record as [`crate::Sent`] writes it, with what [`crate::Run::written`]
//! gives as `run` and, where the run waits for a time, with the whole `time`. A later version
//! that writes another form gives it another number and reads this one still. The form 1 is
//! that of the C library of 0.2.4, whose hash is SHA-256: that library reads it.

use crate::functions;
use crate::same::Hash;
use crate::value::{Duration, Record, Value};

/// What a run that was put away begins with.
const MARK: &str = "cotl run 2 ";

pub(crate) fn write(hash: Hash, said: &Value) -> String {
    let mut bytes = Vec::new();
    crate::Sent::write_of(said, &mut bytes);
    let mut out = String::from(MARK);
    hash.write(&mut out);
    out.push(' ');
    functions::write_base64(&bytes, false, &mut out);
    out
}

/// Why a text is no run of the files.
pub(crate) enum NoRun {
    /// It is not what this crate writes.
    NotOne,
    /// It is of other files.
    OfOthers,
}

/// What [`crate::Run::written`] gave of the run, and how long it was to wait.
pub(crate) fn read(saved: &str, hash: Hash) -> Result<(Record, Option<Duration>), NoRun> {
    let rest = saved.strip_prefix(MARK).ok_or(NoRun::NotOne)?;
    let (of, rest) = rest.split_once(' ').ok_or(NoRun::NotOne)?;
    let mut ours = String::new();
    hash.write(&mut ours);
    let is_hash = of.len() == ours.len() && of.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !is_hash {
        return Err(NoRun::NotOne);
    }
    if of != ours {
        return Err(NoRun::OfOthers);
    }
    let bytes = functions::read_base64(rest, false).map_err(|_| NoRun::NotOne)?;
    let mut rest = &*bytes;
    let said = match crate::Sent::read(&mut rest).map(crate::Sent::into_value) {
        Some(Value::Record(said)) if rest.is_empty() => said,
        _ => return Err(NoRun::NotOne),
    };
    let Some(Value::Record(run)) = said.get_str("run") else {
        return Err(NoRun::NotOne);
    };
    let time = match said.get_str("time") {
        Some(Value::Duration(time)) => Some(*time),
        None => None,
        Some(_) => return Err(NoRun::NotOne),
    };
    Ok((run.clone(), time))
}
