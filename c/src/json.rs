//! Values from JSON and to it, and by the schema of a name.

use std::ffi::{c_char, c_int};

use cotl_core::{Fallible, Value};

use crate::entry::{Gives, Misuse, at, entry, fails, is, text};
use crate::host::{Ready, cotl_host};
use crate::value::{cotl_value, read, seen};

fn gives(value: Fallible<Value>) -> Gives {
    match value {
        Ok(value) => (is::DONE, value),
        Err(failure) => fails(&failure),
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_from_json(
    host: *const cotl_host,
    json: *const c_char,
    len: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a text and a place.
    unsafe {
        entry(out, || {
            let host = at(host, "the host")?.ready()?;
            let json = text(json, len, "the JSON")?;
            // A defect for the test of what becomes of one, in a build for that test alone.
            #[cfg(cotl_fault)]
            assert_ne!(json, "a defect");
            Ok(gives(Value::from_json(json, host.limits)))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_to_json(
    host: *const cotl_host,
    value: *const cotl_value,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a value and a place.
    unsafe {
        entry(out, || {
            // Both are held, since the function of the zone may give them back.
            let host = at(host, "the host")?.ready()?.clone();
            let json = read(value)?.to_json(&host.zone, host.limits);
            Ok(gives(json.map(Value::text)))
        })
    }
}

/// What comes in for a name: the value of a fact, what an action gives, the fields of an event.
fn from_wire(ready: &Ready, name: &str, value: Value) -> Result<Fallible<Value>, Misuse> {
    let host = &ready.host;
    if let Some(schema) = host.fact_type(name).or_else(|| host.gives(name)) {
        return Ok(schema.read_wire(value));
    }
    match (host.event_named(name), value) {
        (Some(event), Value::Record(fields)) => Ok(event.read_wire(fields).map(Value::Record)),
        (Some(_), _) => Err("the fields of an event are a record".into()),
        (None, _) => Err(format!("the place has no `{name}`").into()),
    }
}

/// What goes out for a name: the value of a fact, the arguments of an action, the answer to an
/// event.
fn to_wire(ready: &Ready, name: &str, value: &Value) -> Result<Value, Misuse> {
    let host = &ready.host;
    if let Some(schema) = host.fact_type(name).or_else(|| host.params(name)) {
        return Ok(schema.to_wire(value));
    }
    match (host.event_named(name), value) {
        (Some(event), Value::Record(answer)) => Ok(Value::Record(event.answer_to_wire(answer))),
        (Some(_), _) => Err("the answer to an event is a record".into()),
        (None, _) => Err(format!("the place has no `{name}`").into()),
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_from_wire(
    host: *const cotl_host,
    name: *const c_char,
    len: usize,
    value: *const cotl_value,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a name, a value and a place.
    unsafe {
        entry(out, || {
            let (host, name) = (at(host, "the host")?.ready()?, text(name, len, "the name")?);
            let value = seen(value, Value::clone)?;
            Ok(gives(from_wire(host, name, value)?))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_to_wire(
    host: *const cotl_host,
    name: *const c_char,
    len: usize,
    value: *const cotl_value,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a name, a value and a place.
    unsafe {
        entry(out, || {
            let (host, name) = (at(host, "the host")?.ready()?, text(name, len, "the name")?);
            let value = seen(value, |value| to_wire(host, name, value))??;
            Ok((is::DONE, value))
        })
    }
}
