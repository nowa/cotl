//! The head of an action of a file, as a host shows it and fills it (RFC 0017, "The
//! language: steps"; RFC 0018, "The command line").
//!
//! A host lists the actions of a file with their descriptions, and takes the arguments
//! of one from somewhere: a command line, a binding, a call of an agent. For both it
//! needs the head as the file writes it, and nothing of the steps.

use std::sync::Arc;

/// The type that a parameter of an action is written with.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParamType {
    /// `any`: every value. No action that is called from outside its file has it.
    Any,
    /// `text`, and a parameter that is written without a type.
    Text,
    /// `int`
    Int,
    /// `num`
    Num,
    /// `duration`
    Duration,
    /// `time`
    Time,
    /// `bytes`
    Bytes,
    /// `bool`
    Bool,
    /// `list`
    List,
    /// `words`: a list whose elements are all texts.
    Words,
    /// `record`
    Record,
    /// Texts with `|` between them: the parameter is one of them.
    OneOf(Vec<String>),
    /// `[TYPE]`: a list whose elements each fit the type.
    ListOf(Box<Self>),
    /// A record that the file declares, by its name, or one of a file that it uses, behind
    /// its name for that file: `lib.release`.
    Named(Box<str>),
    /// A list that the file declares, `record NAME = [TYPE]`, by its name as [`Self::Named`]
    /// has one, with the type of its elements as the file that declares it writes it.
    NamedList(Box<str>, Arc<Self>),
}

impl ParamType {
    /// The type as a head writes it: `int`, or `"fast" | "slow"`.
    pub fn written(&self) -> String {
        match self {
            Self::Any => "any".to_owned(),
            Self::Text => "text".to_owned(),
            Self::Int => "int".to_owned(),
            Self::Num => "num".to_owned(),
            Self::Duration => "duration".to_owned(),
            Self::Time => "time".to_owned(),
            Self::Bytes => "bytes".to_owned(),
            Self::Bool => "bool".to_owned(),
            Self::List => "list".to_owned(),
            Self::Words => "words".to_owned(),
            Self::Record => "record".to_owned(),
            Self::ListOf(of) => format!("[{}]", of.written()),
            Self::Named(name) | Self::NamedList(name, _) => name.to_string(),
            Self::OneOf(texts) => {
                let texts: Vec<String> = texts
                    .iter()
                    .map(|text| {
                        let mut written = String::new();
                        crate::json::write_text(&mut written, text);
                        written
                    })
                    .collect();
                texts.join(" | ")
            }
        }
    }
}

/// A parameter of an action of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct HeadParam {
    /// Its name.
    pub name: String,
    /// The type that it is written with.
    pub kind: ParamType,
    /// The value after its `=`, as the file writes it. A parameter that has one may be
    /// left out.
    pub default: Option<String>,
    /// Whether it takes `none` beside its type, which it does where the value after
    /// its `=` is `none`.
    pub or_none: bool,
}

/// The head of an action of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ActionHead {
    /// The name of the action.
    pub name: String,
    /// The comment lines directly above it, each without its `#` and the space after
    /// that. The first is the line that a list shows.
    pub description: Vec<String>,
    /// Its parameters, in their order. The first is its main one.
    pub params: Vec<HeadParam>,
}
