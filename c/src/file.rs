//! A file that is loaded, with those that it uses.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_void};
use std::rc::Rc;
use std::sync::Arc;

use cotl_core::tools::{self, sha256};
use cotl_core::{Files, Finding, Limits, Loaded, Record, UseError, Used, Value};

use crate::entry::{Gives, Home, Misuse, at, entry, fails, hand, is, nested, place, text};
use crate::host::{KeptName, Program, Ready, Sites, cotl_host};
use crate::stop::{cotl_stop, word};
use crate::value::{cotl_value, failure, taken};

/// Gives the file that another one names.
pub type cotl_open_fn = unsafe extern "C" fn(
    open_user: *mut c_void,
    from: *const c_char,
    from_len: usize,
    path: *const c_char,
    path_len: usize,
    out: *mut cotl_value,
) -> c_int;

/// A file with what belongs to it. Its runs have a hold of it.
#[derive(Debug)]
pub(crate) struct Held {
    // The steps that `sites` knows lie in `loaded`.
    pub(crate) sites: Sites,
    pub(crate) loaded: Loaded,
    pub(crate) host: Arc<Ready>,
    pub(crate) keeps: Vec<KeptName>,
    /// The texts of the file and of those that it uses, by their names.
    texts: BTreeMap<String, String>,
    name: String,
    /// The hash of all of them, which says later whether they are the same.
    pub(crate) hash: String,
}

/// `cotl_file`.
#[derive(Debug)]
pub struct cotl_file {
    home: Home,
    /// Whether a defect came up in it. It can be freed alone then.
    is_void: Cell<bool>,
    /// How many of its functions go on, each of which may have called the host.
    works: Cell<u32>,
    held: Rc<Held>,
}

impl cotl_file {
    pub(crate) fn held(&self) -> Result<&Rc<Held>, Misuse> {
        self.home.hold("the file")?;
        match self.is_void.get() {
            true => Err("the file can only be freed: cotl had a defect".into()),
            false => Ok(&self.held),
        }
    }

    /// Does something with the file. A panic leaves it void.
    fn with<R>(&self, work: impl FnOnce(&Rc<Held>) -> Result<R, Misuse>) -> Result<R, Misuse> {
        struct Back<'a>(&'a cotl_file);
        impl Drop for Back<'_> {
            fn drop(&mut self) {
                self.0.works.set(self.0.works.get() - 1);
                if std::thread::panicking() {
                    self.0.is_void.set(true);
                }
            }
        }
        let held = self.held()?;
        self.works.set(self.works.get() + 1);
        let _back = Back(self);
        work(held)
    }
}

/// The files that the program gives, each of which is kept as it was given.
#[derive(Debug)]
pub(crate) struct OfProgram {
    open: Option<cotl_open_fn>,
    user: *mut c_void,
    texts: BTreeMap<String, String>,
    wrong: Option<Misuse>,
}

impl OfProgram {
    pub(crate) fn new(open: Option<cotl_open_fn>, user: *mut c_void) -> Self {
        Self {
            open,
            user,
            texts: BTreeMap::new(),
            wrong: None,
        }
    }

    /// Whether the function was right.
    pub(crate) fn held(self) -> Result<BTreeMap<String, String>, Misuse> {
        self.wrong.map_or(Ok(self.texts), Err)
    }

    /// What the function wrote.
    fn read(number: c_int, gave: Value) -> Result<Result<Used, UseError>, Misuse> {
        let wrong = |what: &str| Misuse(format!("the function that gives a used file {what}"));
        match (number, gave) {
            (is::DONE, Value::Record(file)) => match (file.get_str("name"), file.get_str("text")) {
                (Some(Value::Text(name)), Some(Value::Text(text))) => Ok(Ok(Used {
                    name: name.as_str().to_owned(),
                    text: text.as_str().to_owned(),
                })),
                _ => Err(wrong("gives a record with `name` and `text`, two texts")),
            },
            (is::DONE, _) => Err(wrong("gives a record with `name` and `text`")),
            (is::FAILED, gave) => match failure(&gave) {
                Ok(failure) => Ok(Err(UseError::new(failure.message.as_str()))),
                Err(Misuse(what)) => Err(wrong(&format!("failed without a failure: {what}"))),
            },
            (other, _) => Err(wrong(&format!(
                "gave {other}, and not COTL_DONE or COTL_FAILED"
            ))),
        }
    }
}

impl Files for OfProgram {
    fn used(&mut self, from: &str, path: &str) -> Result<Used, UseError> {
        let Some(open) = self.open else {
            return Err("the host gives no file that another one uses".into());
        };
        if self.wrong.is_some() {
            return Err("the host was wrong".into());
        }
        let mut out = cotl_value::NONE;
        // SAFETY: the program gave the function for this, and what it wrote belongs to the
        // library.
        let gave = unsafe {
            let number = open(
                self.user,
                from.as_ptr().cast(),
                from.len(),
                path.as_ptr().cast(),
                path.len(),
                &raw mut out,
            );
            taken(&out).and_then(|gave| Self::read(number, gave))
        };
        match gave {
            Ok(Ok(used)) => {
                self.texts.insert(used.name.clone(), used.text.clone());
                Ok(used)
            }
            Ok(Err(why)) => Err(why),
            Err(wrong) => {
                self.wrong = Some(wrong);
                Err("the host was wrong".into())
            }
        }
    }
}

/// The list of findings, each as `cotl check --json` writes it.
pub(crate) fn findings<'f>(name: &str, all: impl IntoIterator<Item = &'f Finding>) -> Value {
    let one = |finding: &Finding| from_line(&finding.to_json(name));
    Value::list(all.into_iter().map(one).collect())
}

/// A line of JSON that the language wrote, as a value.
pub(crate) fn from_line(json: &str) -> Value {
    let mut all = Limits::default();
    (all.text, all.list, all.file) = (u64::MAX, u64::MAX, u64::MAX);
    Value::from_json(json, all).expect("what the language wrote is JSON")
}

/// A hash of the texts and of their names. The length of each stands before it, so no two
/// groups of files give the same to hash.
fn hash_of(name: &str, texts: &BTreeMap<String, String>) -> String {
    let mut all = Vec::new();
    let mut add = |text: &str| {
        all.extend_from_slice(&(text.len() as u64).to_le_bytes());
        all.extend_from_slice(text.as_bytes());
    };
    add(name);
    for (name, text) in texts {
        add(name);
        add(text);
    }
    sha256(&all)
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_file_load(
    host: *const cotl_host,
    name: *const c_char,
    name_len: usize,
    source: *const c_char,
    source_len: usize,
    open: Option<cotl_open_fn>,
    open_user: *mut c_void,
    file: *mut *mut cotl_file,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, two texts and places.
    unsafe {
        entry(out, || {
            place(file, "the file")?;
            let host = at(host, "the host")?.ready()?.clone();
            let name = text(name, name_len, "the name of the file")?;
            let source = text(source, source_len, "the text of the file")?;
            let mut files = OfProgram::new(open, open_user);
            let loaded = cotl_core::load(name, source, &host.host, &mut files);
            let mut texts = files.held()?;
            let loaded = match loaded {
                Ok(loaded) => loaded,
                Err(all) => return Ok((is::FINDINGS, findings(name, &all))),
            };
            texts.insert(name.to_owned(), source.to_owned());
            let warnings = findings(name, loaded.warnings());
            let keeps = loaded.keeps();
            let held = Held {
                sites: Sites::default(),
                keeps: keeps.map(|(of, name)| (of.into(), name.into())).collect(),
                hash: hash_of(name, &texts),
                name: name.to_owned(),
                loaded,
                host,
                texts,
            };
            hand(
                file,
                cotl_file {
                    home: Home::here(),
                    is_void: Cell::new(false),
                    works: Cell::new(0),
                    held: Rc::new(held),
                },
            );
            Ok((is::DONE, warnings))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_file_examples(file: *const cotl_file, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a file and a place.
    unsafe {
        entry(out, || {
            at(file, "the file")?.with(|held| {
                let (host, source) = (&held.host, &held.texts[&held.name]);
                let all = held.loaded.examples(source, &host.host, &host.zone);
                let number = if all.is_empty() {
                    is::DONE
                } else {
                    is::FINDINGS
                };
                Ok((number, findings(&held.name, &all)))
            })
        })
    }
}

/// The uses of a file that have an effect, and what its actions and rules fail with.
fn effects(held: &Held) -> Result<Vec<Value>, Box<Finding>> {
    let host = &held.host.host;
    let column = |file: &str, byte: u32| {
        let text = held.texts.get(file).map_or("", String::as_str);
        let before = text.get(..byte as usize).unwrap_or(text);
        let line = before.rfind('\n').map_or(0, |end| end + 1);
        before[line..].chars().count() as u32 + 1
    };
    let of_source = |place: &cotl_core::SourcePlace| column(&place.file, place.at);
    let mut all = Vec::new();
    for listed in held.loaded.listed(host, &held.name)? {
        for one in &listed.uses {
            let at = column(&one.effect.file, one.at);
            let said = tools::use_as_record(one, host, at, &of_source);
            all.push(Value::Record(said));
        }
        if !listed.uses.is_empty() && !listed.fails.is_empty() {
            let mut said = Record::default();
            said.set("kind".into(), Value::text("fails"));
            said.set("file".into(), Value::text(held.name.as_str()));
            said.set("line".into(), Value::Int(i64::from(listed.line)));
            said.set("in".into(), Value::text(&*listed.within));
            let from = tools::sources_as_value(&listed.fails, &of_source);
            said.set("from".into(), from);
            all.push(Value::Record(said));
        }
    }
    Ok(all)
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_file_effects(file: *const cotl_file, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a file and a place.
    unsafe {
        entry(out, || {
            at(file, "the file")?.with(|held| {
                Ok(match effects(held) {
                    Ok(all) => (is::DONE, Value::list(all)),
                    Err(passes) => (is::FINDINGS, findings(&held.name, [&*passes])),
                })
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_file_compute(
    file: *const cotl_file,
    name: *const c_char,
    len: usize,
    user: *mut c_void,
    stop: *const cotl_stop,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a file, a name, a word and a place.
    unsafe {
        entry(out, || {
            let (name, word) = (text(name, len, "the name")?, word(stop));
            at(file, "the file")?.with(|held| {
                let (host, loaded) = (&*held.host, &held.loaded);
                let mut facts = Program::new(host, &held.sites, user).keeping(&held.keeps)?;
                facts.stop = word.as_deref();
                let computed = nested(|| match word.clone() {
                    Some(word) => loaded.compute_until(name, word, &mut facts, &host.zone),
                    None => loaded.compute(name, &mut facts, &host.zone),
                });
                let computed = match computed {
                    Ok(computed) => facts.held(computed)?,
                    Err(too_deep) => return Ok(fails(&too_deep)),
                };
                let computed =
                    computed.ok_or_else(|| Misuse(format!("the file has no `let {name}`")))?;
                Ok::<Gives, _>(match computed.value {
                    Ok(value) => (is::DONE, value),
                    Err(failure) => fails(&failure),
                })
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_file_free(file: *mut cotl_file) -> c_int {
    // SAFETY: C gives a file that it did not free, or NULL.
    unsafe {
        entry(std::ptr::null_mut(), || {
            if let Some(of) = file.as_ref() {
                of.home.hold("the file")?;
                if of.works.get() > 0 {
                    return Err("the file is used by a function that it has called".into());
                }
                drop(Box::from_raw(file));
            }
            Ok((is::DONE, Value::None))
        })
    }
}
