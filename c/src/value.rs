//! A value as C has it, and the functions that make and read one.

use std::cell::RefCell;
use std::ffi::{c_char, c_int};
use std::mem::{ManuallyDrop, size_of, transmute};

use cotl_core::tools::{Work, ops};
use cotl_core::{Bytes, Duration, Failure, FailureCode, Limits, List, Record, Text, Time, Value};

use crate::entry::{Gives, Misuse, bytes, entry, fails, is, lent, looked_up, nothing_lent, text};

/// The kinds, by the numbers of `cotl.h`.
mod kind {
    pub(super) const NONE: u32 = 0;
    pub(super) const BOOL: u32 = 1;
    pub(super) const INT: u32 = 2;
    pub(super) const NUM: u32 = 3;
    pub(super) const DURATION: u32 = 4;
    pub(super) const TIME: u32 = 5;
    pub(super) const TEXT: u32 = 6;
    pub(super) const BYTES: u32 = 7;
    pub(super) const LIST: u32 = 8;
    pub(super) const RECORD: u32 = 9;
}

/// What `_internal` says of a value that holds something: whoever has it gives it back.
const OWNED: u32 = 0x636f_7401;
/// Or it is lent, and what it was read from gives it back.
const LENT: u32 = 0x636f_7402;

/// `cotl_value`: its kind, whether it is owned or lent, and what it is.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct cotl_value {
    kind: u32,
    internal: u32,
    of: Of,
}

/// A `bool` and the four kinds that are a whole number in `i`, a `num` in `n`, and what the
/// library holds in `held`.
#[repr(C)]
#[derive(Clone, Copy)]
union Of {
    i: i64,
    n: f64,
    held: *const (),
}

const _: () = assert!(size_of::<cotl_value>() == 16 && align_of::<Of>() <= 8);

impl std::fmt::Debug for cotl_value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut told = f.debug_struct("cotl_value");
        told.field("kind", &self.kind)
            .field("internal", &self.internal);
        told.finish_non_exhaustive()
    }
}

impl cotl_value {
    pub(crate) const NONE: Self = Self::plain(kind::NONE, 0);

    /// Whether it is `none`.
    pub(crate) const fn is_none(&self) -> bool {
        self.kind == kind::NONE
    }

    const fn plain(kind: u32, i: i64) -> Self {
        Self {
            kind,
            internal: 0,
            of: Of { i },
        }
    }

    const fn held(kind: u32, held: *const ()) -> Self {
        // The whole of `i` is written first: a pointer may be shorter.
        let mut of = Of { i: 0 };
        of.held = held;
        Self {
            kind,
            internal: OWNED,
            of,
        }
    }
}

// The four kinds that hold something are each one pointer, and the compiler refuses these four
// lines where that changes.

/// A value for C, which is to give it back.
#[inline]
pub(crate) fn owned(value: Value) -> cotl_value {
    type V = cotl_value;
    // SAFETY: each of the four is one pointer with a count behind it, or NULL for bytes that
    // are none. It is read back by `view` alone, by the kind beside it.
    unsafe {
        match value {
            Value::None => V::NONE,
            Value::Bool(_) => V::plain(kind::BOOL, i64::from(value.holds())),
            Value::Int(int) => V::plain(kind::INT, int),
            Value::Num(num) => V {
                of: Of { n: num.get() },
                ..V::plain(kind::NUM, 0)
            },
            Value::Duration(duration) => V::plain(kind::DURATION, duration.0),
            Value::Time(time) => V::plain(kind::TIME, time.micros()),
            Value::Text(text) => V::held(kind::TEXT, transmute::<Text, *const ()>(text)),
            Value::Bytes(bytes) => V::held(kind::BYTES, transmute::<Bytes, *const ()>(bytes)),
            Value::List(list) => V::held(kind::LIST, transmute::<List, *const ()>(list)),
            Value::Record(record) => V::held(kind::RECORD, transmute::<Record, *const ()>(record)),
        }
    }
}

/// A value that is lent to C for as long as this one stands and does not change.
#[inline]
pub(crate) fn lend(value: &Value) -> cotl_value {
    // SAFETY: the copy is not dropped here, and who reads a lent value takes a hold of its own
    // or looks at it, and never gives it back.
    let copy = owned(unsafe { std::ptr::read(value) });
    cotl_value {
        internal: if copy.internal == OWNED { LENT } else { 0 },
        ..copy
    }
}

/// What a value of C is, without a hold of its own: it is not to be dropped.
///
/// # Safety
///
/// What is held was not given back, which is the one thing that nothing here can see.
#[inline]
unsafe fn view(value: &cotl_value) -> Result<ManuallyDrop<Value>, Misuse> {
    // SAFETY: each bit pattern is an int, a number and, with a mark, a pointer that `owned`
    // wrote for this kind.
    let value = unsafe {
        match value.kind {
            kind::NONE => Value::None,
            kind::BOOL => match value.of.i {
                0 => Value::bool(false),
                1 => Value::bool(true),
                _ => return Err("a bool is 0 or 1".into()),
            },
            kind::INT => Value::Int(value.of.i),
            kind::NUM => Value::num(value.of.n)
                .ok_or_else(|| Misuse::from("a num is a number, and not infinite"))?,
            kind::DURATION => Value::Duration(Duration(value.of.i)),
            kind::TIME => Time::at(value.of.i)
                .map(Value::Time)
                .ok_or_else(|| Misuse::from("a time is in the years 0000 to 9999"))?,
            kind::TEXT..=kind::RECORD if !matches!(value.internal, OWNED | LENT) => {
                return Err(
                    "a text, bytes, a list or a record is made by a function of cotl".into(),
                );
            }
            kind::TEXT => Value::Text(transmute::<*const (), Text>(value.of.held)),
            kind::BYTES => Value::Bytes(transmute::<*const (), Bytes>(value.of.held)),
            kind::LIST => Value::List(transmute::<*const (), List>(value.of.held)),
            kind::RECORD => Value::Record(transmute::<*const (), Record>(value.of.held)),
            other => return Err(format!("{other} is no kind of a value").into()),
        }
    };
    Ok(ManuallyDrop::new(value))
}

/// Looks at a value of C.
///
/// # Safety
///
/// `value` is NULL or a value, and what it holds was not given back.
pub(crate) unsafe fn seen<R>(
    value: *const cotl_value,
    look: impl FnOnce(&Value) -> R,
) -> Result<R, Misuse> {
    // SAFETY: the caller says so.
    let value = unsafe { value.as_ref() }.ok_or_else(|| Misuse::from("the value is NULL"))?;
    // SAFETY: as above.
    Ok(look(&*unsafe { view(value) }?))
}

/// A value of C with a hold of its own.
///
/// # Safety
///
/// As [`seen`].
pub(crate) unsafe fn read(value: *const cotl_value) -> Result<Value, Misuse> {
    // SAFETY: the caller says so.
    unsafe { seen(value, Value::clone) }
}

/// What a function of the host wrote, which belongs to the library.
///
/// # Safety
///
/// As [`seen`], and nobody else gives it back.
#[inline]
pub(crate) unsafe fn taken(value: &cotl_value) -> Result<Value, Misuse> {
    if value.internal == LENT && value.kind >= kind::TEXT {
        return Err("a value that is lent was given away: `cotl_clone` makes one to give".into());
    }
    // SAFETY: the caller says so.
    unsafe { view(value) }.map(ManuallyDrop::into_inner)
}

/// Writes a value to its place, which takes it. Without a place it is dropped.
///
/// # Safety
///
/// `out` is NULL or a place for a value.
pub(crate) unsafe fn write(out: *mut cotl_value, value: Value) {
    if !out.is_null() {
        // SAFETY: the caller says so.
        unsafe { out.write(owned(value)) };
    }
}

/// A function that makes a value.
///
/// # Safety
///
/// `out` is NULL or a place for a value.
unsafe fn makes(out: *mut cotl_value, make: impl FnOnce() -> Result<Value, Misuse>) -> c_int {
    // SAFETY: the caller says so.
    unsafe { entry(out, || Ok((is::DONE, make()?))) }
}

/// A function that changes a list or a record in its place. What is there is taken out, changed
/// and put back.
///
/// # Safety
///
/// Both are NULL or a value, and what they hold was not given back.
unsafe fn changes(
    value: *mut cotl_value,
    with: *const cotl_value,
    change: impl FnOnce(&mut Value, Value) -> Result<(), Misuse>,
) -> c_int {
    // SAFETY: the caller says so, and nothing else has the value meanwhile. `with` may be the
    // same place, and is read before.
    let work = || unsafe {
        let with = read(with)?;
        let place = value
            .as_mut()
            .ok_or_else(|| Misuse::from("the value is NULL"))?;
        // One that is lent is not the program's to change, as it is not its to give.
        let mut of = ManuallyDrop::new(taken(place)?);
        // A list that is held twice is copied by the change, and has another address then.
        let changed = change(&mut of, with);
        *place = owned(ManuallyDrop::into_inner(of));
        changed.map(|()| (is::DONE, Value::None))
    };
    // SAFETY: nothing is written.
    unsafe { entry(std::ptr::null_mut(), work) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_text(utf8: *const c_char, len: usize, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a text and a place.
    unsafe { makes(out, || Ok(Value::text(text(utf8, len, "the text")?))) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_bytes(
    at: *const std::ffi::c_void,
    len: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives bytes and a place.
    unsafe {
        makes(out, || {
            Ok(Value::bytes(bytes(at.cast(), len, "the bytes")?))
        })
    }
}

/// Values that C has in a row, each with a hold of its own.
///
/// # Safety
///
/// `count` values are at `items`.
unsafe fn row(items: *const cotl_value, count: usize) -> Result<Vec<Value>, Misuse> {
    if items.is_null() && count > 0 {
        return Err(format!("the elements are NULL, and {count} of them").into());
    }
    // SAFETY: the caller says so.
    (0..count)
        .map(|at| unsafe { read(items.add(at)) })
        .collect()
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_list(
    items: *const cotl_value,
    count: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives values in a row and a place.
    unsafe { makes(out, || Ok(Value::list(row(items, count)?))) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_list_add(list: *mut cotl_value, item: *const cotl_value) -> c_int {
    // SAFETY: C gives two values.
    unsafe {
        changes(list, item, |list, item| {
            let Value::List(list) = list else {
                return Err("an element is added to a list alone".into());
            };
            list.change().push(item);
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_record(out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a place.
    unsafe { makes(out, || Ok(Value::Record(Record::default()))) }
}

thread_local! {
    /// The names of fields that C said last. A host makes records of a few kinds, and the texts
    /// of their names are made once.
    static NAMES: RefCell<Vec<Text>> = const { RefCell::new(Vec::new()) };
}

fn name_of(name: &str) -> Text {
    const MOST: usize = 64;
    let known = NAMES.try_with(|names| {
        let mut names = names.try_borrow_mut().ok()?;
        if let Some(known) = names.iter().find(|known| known.as_str() == name) {
            return Some(known.clone());
        }
        if names.len() == MOST {
            names.clear();
        }
        names.push(Text::new(name));
        names.last().cloned()
    });
    known.ok().flatten().unwrap_or_else(|| Text::new(name))
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_record_set(
    record: *mut cotl_value,
    name: *const c_char,
    len: usize,
    value: *const cotl_value,
) -> c_int {
    // SAFETY: C gives a name and two values.
    unsafe {
        changes(record, value, |record, value| {
            let name = text(name, len, "the name")?;
            let Value::Record(record) = record else {
                return Err("a field is set in a record alone".into());
            };
            record.set(name_of(name), value);
            Ok(())
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_text_of(text: *const cotl_value, len: *mut usize) -> *const c_char {
    // SAFETY: C gives a value and a place for a number. What is lent lies behind a pointer, and
    // stands for as long as the value does.
    unsafe {
        let found = looked_up(None, || {
            seen(text, |value| match value {
                Value::Text(text) => Some(std::ptr::from_ref(text.as_str())),
                _ => None,
            })
        });
        match found {
            Some(text) => lent(&*text, len),
            None => nothing_lent(len),
        }
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_bytes_of(value: *const cotl_value, len: *mut usize) -> *const u8 {
    // SAFETY: as above.
    unsafe {
        let found = looked_up(None, || {
            seen(value, |value| match value {
                Value::Bytes(bytes) => Some(std::ptr::from_ref(bytes.as_slice())),
                _ => None,
            })
        });
        match found {
            Some(bytes) => {
                nothing_lent(len);
                if !len.is_null() {
                    len.write(bytes.len());
                }
                bytes.cast()
            }
            None => nothing_lent(len).cast(),
        }
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_len(value: *const cotl_value) -> usize {
    let len = |value: &Value| match value {
        Value::Text(text) => text.len(),
        Value::Bytes(bytes) => bytes.len(),
        Value::List(list) => list.len(),
        Value::Record(record) => record.len(),
        _ => 0,
    };
    // SAFETY: C gives a value.
    looked_up(0, || unsafe { seen(value, len) })
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_at(
    list: *const cotl_value,
    at: usize,
    out: *mut cotl_value,
) -> c_int {
    let element = |value: &Value| match value {
        Value::List(list) => list
            .get(at)
            .ok_or_else(|| Misuse(format!("the list has {} elements, and no {at}", list.len()))),
        _ => Err("an element is read of a list alone".into()),
    };
    // SAFETY: C gives a value and a place.
    unsafe { makes(out, || seen(list, element)?) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_get(
    record: *const cotl_value,
    name: *const c_char,
    len: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a value, a name and a place.
    unsafe {
        makes(out, || {
            let name = text(name, len, "the name")?;
            seen(record, |value| match value {
                Value::Record(record) => Ok(record.get_str(name).cloned().unwrap_or_default()),
                _ => Err("a field is read of a record alone".into()),
            })?
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_field(
    record: *const cotl_value,
    at: usize,
    name: *mut *const c_char,
    len: *mut usize,
    out: *mut cotl_value,
) -> c_int {
    let field = |value: &Value| match value {
        Value::Record(record) => match record.iter().nth(at) {
            Some((name, value)) => Ok((std::ptr::from_ref(name.as_str()), value.clone())),
            None => Err(Misuse(format!(
                "the record has {} fields, and no {at}",
                record.len()
            ))),
        },
        _ => Err("a field is read of a record alone".into()),
    };
    // SAFETY: C gives a value and places. The name is lent for as long as the record stands.
    unsafe {
        makes(out, || {
            let (of, value) = seen(record, field)??;
            let of = lent(&*of, len);
            if !name.is_null() {
                name.write(of);
            }
            Ok(value)
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_clone(value: *const cotl_value, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a value and a place.
    unsafe { makes(out, || read(value)) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_drop(value: *mut cotl_value) -> c_int {
    // SAFETY: C gives a value or NULL.
    let work = || unsafe {
        if let Some(place) = value.as_mut() {
            let gone = taken(place);
            // What stands in the structure itself holds nothing, also where it is no value.
            if gone.is_ok() || place.kind < kind::TEXT {
                *place = cotl_value::NONE;
            }
            drop(gone?);
        }
        Ok((is::DONE, Value::None))
    };
    // SAFETY: nothing is written.
    unsafe { entry(std::ptr::null_mut(), work) }
}

/// The units after which two values are not compared any further.
const COMPARED: u64 = 10_000_000;

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_equals(
    one: *const cotl_value,
    other: *const cotl_value,
    equal: *mut c_int,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives two values and places.
    unsafe {
        entry(out, || {
            if equal.is_null() {
                return Err("the place for what was found is NULL".into());
            }
            let mut work = Work::new(Some(COMPARED), Limits::default());
            let found = seen(one, |one| {
                seen(other, |other| ops::equal(one, other, &mut work))
            })??;
            Ok(match found {
                Ok(are) => {
                    equal.write(c_int::from(are));
                    (is::DONE, Value::None)
                }
                Err(failure) => fails(&failure),
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_failure(
    code: *const c_char,
    code_len: usize,
    message: *const c_char,
    message_len: usize,
    is_final: c_int,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives two texts and a place.
    unsafe {
        entry(out, || {
            let mut said = Record::default();
            let code = text(code, code_len, "the code")?;
            said.set(name_of("code"), Value::text(code));
            let message = text(message, message_len, "the message")?;
            said.set(name_of("message"), Value::text(message));
            said.set(name_of("final"), Value::bool(is_final != 0));
            failure(&Value::Record(said.clone()))?;
            Ok::<Gives, _>((is::FAILED, Value::Record(said)))
        })
    }
}

/// The failure that a function of the host gives, or an answer: a record as [`cotl_failure`]
/// makes it, which may have a `result` beside, and what else a failure of this interface has.
pub(crate) fn failure(said: &Value) -> Result<Box<Failure>, Misuse> {
    let wrong = |what: &str| Misuse(format!("a failure {what}: `cotl_failure` makes one"));
    let Value::Record(said) = said else {
        return Err(wrong("is a record with `code` and `message`"));
    };
    let (Some(Value::Text(code)), Some(Value::Text(message))) =
        (said.get_str("code"), said.get_str("message"))
    else {
        return Err(wrong("has a text for its `code` and for its `message`"));
    };
    let is_word = code.as_str().starts_with(|c: char| c.is_ascii_lowercase())
        && (code.as_str().bytes())
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    if !is_word {
        return Err(wrong("has a word in lower case for its `code`"));
    }
    let mut failure = Failure::new(FailureCode::named(code.as_str()), message.as_str());
    failure.is_final = match said.get_str("final") {
        None | Some(Value::None) => false,
        Some(holds @ Value::Bool(_)) => holds.holds(),
        Some(_) => return Err(wrong("has a bool for its `final`")),
    };
    failure.result = said.get_str("result").cloned().unwrap_or_default();
    Ok(failure)
}
