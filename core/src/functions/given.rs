//! What one use of a function is given: its arguments in the order of its parameters,
//! with `none` for one that was left out.

use crate::about::Spot;
use crate::bytes::Bytes;
use crate::failure::{Failure, FailureCode, Fallible, Work};
use crate::functions::{Function, KindSet};
use crate::value::{List, Record, Text, Value};

/// The arguments of one use of a function.
pub(crate) struct Given<'a> {
    pub(super) function: &'static Function,
    pub(super) args: &'a [Value],
}

impl<'a> Given<'a> {
    /// The argument at a place. One that may be left out, and was, is `none`.
    pub(super) fn value(&self, at: usize) -> &'a Value {
        const NONE: &Value = &Value::None;
        self.args.get(at).unwrap_or(NONE)
    }

    /// The failure of an argument that is of a kind which the function does not take:
    /// `` `split` takes a text as `sep`, and this is an int ``.
    #[cold]
    pub(super) fn wrong(&self, at: usize, takes: &str) -> Box<Failure> {
        let param = self.function.params.get(at).map_or("", |param| param.name);
        let place = if self.function.params.len() > 1 {
            format!(" as `{param}`")
        } else {
            String::new()
        };
        let given = self.value(at);
        let message = format!(
            "`{}` takes {takes}{place}, and this is {}",
            self.function.name,
            given.kind().with_article()
        );
        let mut about = Spot::Of(param, &Spot::Named(self.function.name)).about();
        // The kinds that the message names.
        let of_param = self.function.params.get(at).map(|param| param.kinds);
        let mut known = KindSet::named(takes).into_iter().chain(of_param);
        if let Some(takes) = known.find(|kinds| kinds.to_string() == takes) {
            about = about.of_kinds(takes, KindSet::one(given.kind()));
        }
        crate::failure::wrong_kind(&[given], message).about(about)
    }

    /// A failure of the function, with its name before the message.
    #[cold]
    pub(super) fn fail(&self, code: FailureCode, message: &str) -> Box<Failure> {
        Failure::by_language(code, format!("`{}`: {message}", self.function.name))
    }

    pub(super) fn text(&self, at: usize) -> Fallible<&'a Text> {
        match self.value(at) {
            Value::Text(text) => Ok(text),
            _ => Err(self.wrong(at, "a text")),
        }
    }

    pub(super) fn bytes(&self, at: usize) -> Fallible<&'a Bytes> {
        match self.value(at) {
            Value::Bytes(bytes) => Ok(bytes),
            _ => Err(self.wrong(at, "bytes")),
        }
    }

    pub(super) fn list(&self, at: usize) -> Fallible<&'a List> {
        match self.value(at) {
            Value::List(list) => Ok(list),
            _ => Err(self.wrong(at, "a list")),
        }
    }

    pub(super) fn record(&self, at: usize) -> Fallible<&'a Record> {
        match self.value(at) {
            Value::Record(record) => Ok(record),
            _ => Err(self.wrong(at, "a record")),
        }
    }

    pub(super) fn int(&self, at: usize) -> Fallible<i64> {
        match self.value(at) {
            Value::Int(int) => Ok(*int),
            _ => Err(self.wrong(at, "an int")),
        }
    }

    /// A number as a `num`: an `int` as the one that is nearest to it.
    pub(super) fn num(&self, at: usize) -> Fallible<f64> {
        match self.value(at) {
            Value::Int(int) => Ok(*int as f64),
            Value::Num(num) => Ok(num.get()),
            _ => Err(self.wrong(at, "a number")),
        }
    }

    /// A bool that may be left out, and is not then.
    pub(super) fn may_bool(&self, at: usize) -> Fallible<bool> {
        match self.value(at) {
            Value::None => Ok(false),
            value @ Value::Bool(_) => Ok(value.holds()),
            _ => Err(self.wrong(at, "a bool")),
        }
    }

    /// A text that may be left out.
    pub(super) fn may_text(&self, at: usize) -> Fallible<Option<&'a Text>> {
        match self.value(at) {
            Value::None => Ok(None),
            _ => self.text(at).map(Some),
        }
    }

    /// A number as a `num`, that may be left out.
    pub(super) fn may_num(&self, at: usize) -> Fallible<Option<f64>> {
        match self.value(at) {
            Value::None => Ok(None),
            _ => self.num(at).map(Some),
        }
    }

    /// An int that may be left out.
    pub(super) fn may_int(&self, at: usize) -> Fallible<Option<i64>> {
        match self.value(at) {
            Value::None => Ok(None),
            _ => self.int(at).map(Some),
        }
    }
}

/// Puts one more value into a list that a function builds: it is counted, and the list
/// must not get longer than a list may be.
pub(super) fn push(values: &mut Vec<Value>, value: Value, work: &mut Work) -> Fallible<()> {
    work.list_fits(values.len() + 1)?;
    work.count(1)?;
    values.push(value);
    Ok(())
}
