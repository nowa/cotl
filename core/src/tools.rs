//! What the tools of cotl take beside the interface of the crate: the command `cotl`, its
//! language server, the playground of its site and its tests.
//!
//! **Nothing here is promised.** A name in this module may change or go with any version,
//! so a host does not build on it, or asks for one version exactly. Where a host needs one
//! of them, it can move to the root of the crate, which adds a name there and takes none
//! away.
//!
//! The one bound is within cotl itself: from 0.1.0 on, `cotl-rules` and `cotl-std` ask for
//! a compatible version of this crate and not for the same one, so what these two take from
//! here stays as it is while the version begins with `0.1`.

use crate::{
    Files, Finding, Host, Loaded, Value, effects, loaded, names, token, uses, value_alone,
};

pub use crate::changes::compared;
pub use crate::effects::LIST_WRITTEN;
pub use crate::failure::Work;
pub use crate::functions::{FUNCTIONS, Function, Param, Takes, function_named, functions_near};
pub use crate::host::{nearest, nearest_line, nearest_within};
pub use crate::layout::laid_out_checked;
pub use crate::marks::{GivenAt, Item, Mark, Marks, MarksError, What, marks, marks_checked};
pub use crate::pattern::{Pattern, PatternError};
pub use crate::said::said_checked;
pub use crate::sha256::{Sha256, sha256};
pub use crate::shell::{ShellCode, shell_code};
pub use crate::sources::{Way, leave_out};
pub use crate::token::is_word;

/// The functions of the language, as a table and as the functions of this crate.
pub mod functions {
    pub use crate::functions::*;
}

/// What the operators of the language do.
pub mod ops {
    pub use crate::ops::*;
}

/// Where a value ends that stands in braces inside a text of a host's own, as a
/// placeholder `{VALUE}` of a host's file of settings does: the byte of the `}` that
/// closes it, for a text that begins directly after the `{`. The language finds it
/// as it finds the end of a value in `f"{VALUE}"`: a brace of a record inside the
/// value is counted, and one inside a text in quotes or after `#` is none. Nothing
/// where no `}` closes it. The text is read up to that byte and no further, so a
/// host that reads many placeholders of one text reads the text once.
///
/// What stands before the `}` is not said to be a value: [`crate::read_text`] and
/// [`crate::check()`] say that of it.
pub fn closing_brace(text: &str) -> Option<usize> {
    token::closes(text)
}

/// Reads a value that is written whole, and computes nothing: a text, a number, a
/// duration, `true`, `false` or `none`, or a list or a record of such values. `None`
/// where the text is no value, and where it is a value that is computed, as a use
/// of a function is.
///
/// A host that reads many values as it reads a file, as the defaults of the
/// arguments that the heads of its actions write, takes time with their text by
/// this: [`crate::read_value`] takes what computing the value takes, which no text bounds.
pub fn written_value(written: &str) -> Option<Value> {
    let loaded = value_alone(written).ok()?;
    let form = loaded.files().last()?;
    let (_, of) = form.lets.first()?;
    effects::written(form, of.value)
}

/// What a value counts as where a place keeps it (RFC 0017, "The language: limits"):
/// the bytes of its JSON on one line, as `json.text` writes it, with a time in UTC.
/// `None` where that is more than `most`: the count ends there, so that a value which
/// holds one list many times over is counted in the time that `most` allows.
pub fn kept_size(value: &Value, most: u64) -> Option<u64> {
    functions::json_bytes(value, most)
}

/// The work that [`crate::load`] spends on the nearest names to names that are nothing, for
/// one text: pairs of characters held against each other. Past it a finding has no
/// nearest names.
pub const NEAR_WORK: u64 = names::NEAR_WORK;

/// Reads a file as [`crate::load`] does, and spends on the nearest names what is left of
/// `near`, from which it takes what it spent. A host that reads many files against
/// many names begins with [`NEAR_WORK`] for all of them: each file with a name that
/// is nothing would else hold that name against every name, with work of its own.
///
/// # Errors
///
/// The findings of a file with an error.
pub fn load_within(
    name: &str,
    source: &str,
    host: &Host,
    files: &mut dyn Files,
    near: &mut u64,
) -> Result<Loaded, Vec<Finding>> {
    let reader = uses::Reader::new(host, Some(files)).within(near);
    loaded(name, source, reader, host)
}

/// Reads a file as [`crate::load`] does, and takes one whose values are of kinds that are never
/// taken where they are used: `bad_kind` and what `bad_arguments` says of a computed
/// value. Such a use fails while the file runs. It is here for what makes files by chance
/// and runs them, and for nothing that a person runs.
///
/// # Errors
///
/// The findings of a file with any other error.
pub fn load_of_any_kinds(
    name: &str,
    source: &str,
    host: &Host,
    files: &mut dyn Files,
) -> Result<Loaded, Vec<Finding>> {
    let reader = uses::Reader::new(host, Some(files)).of_any_kinds();
    loaded(name, source, reader, host)
}
