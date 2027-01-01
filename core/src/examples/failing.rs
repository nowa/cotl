//! The failure that an example says must come: `example VALUE fails FAILURE`, where what
//! stands after `fails` is what stands after `fail`.

use std::fmt;

use super::calls::{Bad, as_written};
use super::{failed_in, not_compared, written};
use crate::failure::{Failure, FailureCode, Fallible, Work, is_code};
use crate::host::nearest_within;
use crate::value::{Record, Text, Value};

/// The fields of a failure, as `failed` has them.
const FIELDS: [&str; 4] = ["code", "message", "result", "final"];

/// What an example says of a failure: a field that it does not write is not compared.
pub(super) struct Failing<'w> {
    /// As the example writes it.
    said: &'w Value,
    code: Option<&'w str>,
    message: Option<&'w Text>,
    result: Option<&'w Value>,
    is_final: Option<bool>,
}

/// As the example writes it.
impl fmt::Display for Failing<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&written(self.said))
    }
}

impl<'w> Failing<'w> {
    /// The failure that a value says, or what is wrong with it. `near` is the work that is
    /// left for finding the nearest names.
    pub(super) fn of(said: &'w Value, near: &mut u64) -> Result<Self, Bad> {
        let mut failing = Self {
            said,
            code: None,
            message: None,
            result: None,
            is_final: None,
        };
        let fields = match said {
            // As `fail "TEXT"` makes it.
            Value::Text(message) => {
                failing.code = Some(FailureCode::Failed.as_str());
                failing.message = Some(message);
                return Ok(failing);
            }
            Value::Record(fields) => fields,
            other => {
                return Err(wrong(format!(
                    "a failure is a text or a record, and this is {}",
                    written(other)
                )));
            }
        };
        if fields.is_empty() {
            return Err(wrong("an empty record says no failure".to_owned()));
        }
        for (name, value) in fields.iter() {
            match (name.as_str(), value) {
                ("code", Value::Text(code)) if code.as_str() == "limit" => {
                    return Err(wrong(
                        "`limit` is no failure that an example can say: how much may be used is a matter of the place".to_owned(),
                    ));
                }
                ("code", Value::Text(code)) if is_code(code) => failing.code = Some(code.as_str()),
                ("code", other) => {
                    return Err(wrong(format!(
                        "the `code` of a failure is a word in lower case, and this is {}",
                        written(other)
                    )));
                }
                ("message", Value::Text(message)) => failing.message = Some(message),
                ("message", other) => {
                    return Err(wrong(format!(
                        "the `message` of a failure is a text, and this is {}",
                        written(other)
                    )));
                }
                ("result", result) => failing.result = Some(result),
                ("final", Value::Bool(_)) => failing.is_final = Some(value.holds()),
                ("final", other) => {
                    return Err(wrong(format!(
                        "the `final` of a failure is a bool, and this is {}",
                        written(other)
                    )));
                }
                (other, _) => {
                    return Err(Bad {
                        nearest: nearest_within(other, FIELDS.into_iter(), near),
                        ..wrong(format!("a failure has no field `{other}`"))
                    });
                }
            }
        }
        Ok(failing)
    }

    /// The failure itself, for a fact or an action that is to fail so. What it does not say is as
    /// in the one that `fail` makes, and the code is `failed`.
    fn made(&self) -> Box<Failure> {
        let code = self.code.map_or(FailureCode::Failed, FailureCode::named);
        let message = self.message.map_or("", Text::as_str);
        let mut failure = Failure::new(code, message);
        if let Some(result) = self.result {
            failure.result = result.clone();
        }
        if let Some(is_final) = self.is_final {
            failure.is_final = is_final;
        }
        failure
    }

    /// Holds how a value or a run ended to the failure, and gives what is otherwise. `main` is
    /// the file of the example.
    pub(super) fn held(
        &self,
        ended: Result<&Value, &Failure>,
        main: &str,
        work: &mut Work,
    ) -> Result<(), Bad> {
        let failure = match ended {
            Ok(gave) => {
                return Err(Bad::from(format!(
                    "the example gives {}, and was to fail with {self}",
                    written(gave)
                )));
            }
            Err(failure) => failure,
        };
        if self
            .is(failure, work)
            .map_err(|over| Bad::from(not_compared(&over)))?
        {
            return Ok(());
        }
        // What the example says beside the code and the message is said of the failure too.
        let mut more = Record::default();
        if self.result.is_some() {
            more.set("result".into(), failure.result.clone());
        }
        if self.is_final.is_some() {
            more.set("final".into(), Value::bool(failure.is_final));
        }
        let more = if more.is_empty() {
            String::new()
        } else {
            format!(" {}", written(&Value::Record(more)))
        };
        let otherwise = Bad::from(format!(
            "the example fails {}{more}, and was to fail with {self}",
            failed_in(failure, main)
        ));
        Err(otherwise.of(failure))
    }

    /// Whether a failure is the one that is said.
    fn is(&self, failure: &Failure, work: &mut Work) -> Fallible<bool> {
        // How much may be used is a matter of the place: at another one it would not come.
        if failure.code == FailureCode::Limit
            || self.code.is_some_and(|code| code != failure.code.as_str())
            || self
                .is_final
                .is_some_and(|is_final| is_final != failure.is_final)
        {
            return Ok(false);
        }
        if let Some(message) = self.message {
            work.count(message.as_str().len() as u64 / 64)?;
            if message.as_str() != failure.message.as_str() {
                return Ok(false);
            }
        }
        match self.result {
            None => Ok(true),
            Some(wanted) => as_written(&failure.result, wanted, false, work),
        }
    }
}

/// The failure that a value says which stands behind `fails`, or what is wrong with it.
pub(crate) fn failure_of(said: &Value) -> Result<Box<Failure>, String> {
    let mut near = 0;
    let failing = Failing::of(said, &mut near).map_err(|bad| bad.message)?;
    Ok(failing.made())
}

/// What says no failure, with both ways to write one.
fn wrong(message: String) -> Bad {
    Bad {
        message,
        hint: Some(
            "`fails \"MESSAGE\"` is what `fail \"MESSAGE\"` makes, and `fails {code: \"CODE\"}` a failure with that code, whatever its message"
                .to_owned(),
        ),
        nearest: Vec::new(),
        failure: None,
    }
}

#[cfg(test)]
mod tests;
