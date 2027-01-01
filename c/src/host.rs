//! A host: a place, its packs, and the functions of the program for its facts and actions.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_int, c_void};
use std::mem::MaybeUninit;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use cotl_core::tools::{self, kept_size};
use cotl_core::{
    Act, Ahead, Entry, Facts, Failure, FailureCode, Fallible, Host, Limits, Pack, Place, Record,
    Text, Time, Value, Zone,
};

use crate::entry::{Misuse, at, entry, hand, is, lent, looked_up, nothing_lent, place, text};
use crate::value::{self, cotl_value, failure, lend, taken};

/// A function of the host for a fact or an action.
pub type cotl_fn = unsafe extern "C" fn(
    call: *const cotl_call,
    args: *const cotl_value,
    count: usize,
    out: *mut cotl_value,
) -> c_int;

/// How many seconds the clocks of the zone are ahead of UTC.
pub type cotl_zone_fn = unsafe extern "C" fn(fn_user: *mut c_void, time_us: i64) -> i32;

/// Reads a kept value.
pub type cotl_kept_fn = unsafe extern "C" fn(
    user: *mut c_void,
    fn_user: *mut c_void,
    file: *const c_char,
    file_len: usize,
    name: *const c_char,
    name_len: usize,
    out: *mut cotl_value,
) -> c_int;

/// Keeps a value.
pub type cotl_keep_fn = unsafe extern "C" fn(
    user: *mut c_void,
    fn_user: *mut c_void,
    file: *const c_char,
    file_len: usize,
    name: *const c_char,
    name_len: usize,
    value: *const cotl_value,
    out: *mut cotl_value,
) -> c_int;

/// What a program gave with a function. It is a pointer or a number, and means nothing here.
#[derive(Clone, Copy, Debug)]
struct OfProgram(*mut c_void);

// SAFETY: nothing here looks at what it points at. `cotl.h` says that the functions of a host
// may be called from any thread that uses the host, with what was given with them.
unsafe impl Send for OfProgram {}
// SAFETY: as above.
unsafe impl Sync for OfProgram {}

/// A function of the program, with what it gave for it.
#[derive(Clone, Copy, Debug)]
struct Function {
    does: cotl_fn,
    fn_user: OfProgram,
}

/// A function of the program for a name, or for a family of names.
#[derive(Debug)]
struct Registered {
    name: Box<str>,
    does: Function,
    /// The parameters that the pack says, in their order: of the fact of this name, and of the
    /// action. A pack may have both.
    of_fact: Option<Vec<Box<str>>>,
    of_action: Option<Vec<Box<str>>>,
}

/// The time zone: that of the program, or UTC.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OfProgramZone(Option<(cotl_zone_fn, OfProgram)>);

impl Zone for OfProgramZone {
    fn ahead(&self, at: Time) -> i32 {
        match self.0 {
            // SAFETY: the program gave the function for this.
            Some((ahead, fn_user)) => unsafe { ahead(fn_user.0, at.micros()) },
            None => Ahead(0).ahead(at),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Keeps {
    kept: cotl_kept_fn,
    keep: cotl_keep_fn,
    fn_user: OfProgram,
}

/// A host that is put together.
#[derive(Debug)]
struct Making {
    place: Place,
    packs: Vec<Pack>,
    functions: Vec<Registered>,
    zone: OfProgramZone,
    keeps: Option<Keeps>,
}

/// A host that does not change any more.
#[derive(Debug)]
pub(crate) struct Ready {
    pub(crate) host: Host,
    pub(crate) zone: OfProgramZone,
    pub(crate) limits: Limits,
    functions: Vec<Registered>,
    /// Where the function of a name is, and that of a family by the name up to its `*`.
    of_name: HashMap<Box<str>, u32>,
    of_family: HashMap<Box<str>, u32>,
    keeps: Option<Keeps>,
}

// Any thread may use a host that is ready, and the compiler sees here that it can.
const _: () = {
    const fn for_any_thread<T: Send + Sync>() {}
    for_any_thread::<cotl_host>();
};

/// `cotl_host`.
#[derive(Debug)]
pub struct cotl_host {
    making: Mutex<Option<Making>>,
    ready: OnceLock<Arc<Ready>>,
}

impl cotl_host {
    fn making(&self) -> MutexGuard<'_, Option<Making>> {
        self.making.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changes(&self, change: impl FnOnce(&mut Making) -> Result<(), Misuse>) -> Done {
        match &mut *self.making() {
            Some(making) => change(making).map(|()| (is::DONE, Value::None)),
            None => Err("the host is ready, and does not change any more".into()),
        }
    }

    pub(crate) fn ready(&self) -> Result<&Arc<Ready>, Misuse> {
        let ready = self.ready.get();
        ready.ok_or_else(|| "the host is not ready: `cotl_host_ready` comes first".into())
    }
}

type Done = Result<crate::entry::Gives, Misuse>;

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_new(
    place_json: *const c_char,
    len: usize,
    host: *mut *mut cotl_host,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a text and places.
    unsafe {
        entry(out, || {
            place(host, "the host")?;
            let of = Place::from_json(text(place_json, len, "the place")?)
                .map_err(|wrong| Misuse(format!("the place: {wrong}")))?;
            let making = Making {
                place: of,
                packs: Vec::new(),
                functions: Vec::new(),
                zone: OfProgramZone(None),
                keeps: None,
            };
            hand(
                host,
                cotl_host {
                    making: Mutex::new(Some(making)),
                    ready: OnceLock::new(),
                },
            );
            Ok((is::DONE, Value::None))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_pack(
    host: *mut cotl_host,
    pack_json: *const c_char,
    len: usize,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a text and a place.
    unsafe {
        entry(out, || {
            let pack = Pack::from_json(text(pack_json, len, "the pack")?)
                .map_err(|wrong| Misuse(format!("the pack: {wrong}")))?;
            at(host, "the host")?.changes(|making| {
                making.packs.push(pack);
                Ok(())
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_fn(
    host: *mut cotl_host,
    name: *const c_char,
    len: usize,
    does: Option<cotl_fn>,
    fn_user: *mut c_void,
    out: *mut cotl_value,
) -> c_int {
    // SAFETY: C gives a host, a name and a place.
    unsafe {
        entry(out, || {
            let name = text(name, len, "the name")?;
            let does = does.ok_or_else(|| Misuse(format!("the function of `{name}` is NULL")))?;
            at(host, "the host")?.changes(|making| {
                if making.functions.iter().any(|known| *known.name == *name) {
                    return Err(format!("`{name}` has a function already").into());
                }
                making.functions.push(Registered {
                    name: name.into(),
                    does: Function {
                        does,
                        fn_user: OfProgram(fn_user),
                    },
                    of_fact: None,
                    of_action: None,
                });
                Ok(())
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_zone(
    host: *mut cotl_host,
    ahead: Option<cotl_zone_fn>,
    fn_user: *mut c_void,
) -> c_int {
    // SAFETY: C gives a host.
    unsafe {
        entry(std::ptr::null_mut(), || {
            at(host, "the host")?.changes(|making| {
                making.zone = OfProgramZone(ahead.map(|ahead| (ahead, OfProgram(fn_user))));
                Ok(())
            })
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_keeps(
    host: *mut cotl_host,
    kept: Option<cotl_kept_fn>,
    keep: Option<cotl_keep_fn>,
    fn_user: *mut c_void,
) -> c_int {
    // SAFETY: C gives a host.
    unsafe {
        entry(std::ptr::null_mut(), || {
            let (Some(kept), Some(keep)) = (kept, keep) else {
                return Err("a host that keeps has both functions".into());
            };
            let fn_user = OfProgram(fn_user);
            at(host, "the host")?.changes(|making| {
                making.keeps = Some(Keeps {
                    kept,
                    keep,
                    fn_user,
                });
                Ok(())
            })
        })
    }
}

/// The host from what was put together.
fn made_ready(making: &Making) -> Result<Ready, Misuse> {
    let host = Host::new(making.place.clone(), making.packs.clone())
        .map_err(|wrong| Misuse(format!("the host: {wrong}")))?;
    let (mut functions, mut of_name, mut of_family) = (Vec::new(), HashMap::new(), HashMap::new());
    for of in &making.functions {
        let name = &*of.name;
        // A program may have a function for what this place leaves out.
        if !making.packs.iter().any(|pack| tools::is_used(pack, name)) {
            return Err(format!("no pack has a fact or an action `{name}`").into());
        }
        let here = functions.len() as u32;
        match name.strip_suffix('*') {
            Some(family) => of_family.insert(family.into(), here),
            None => of_name.insert(name.into(), here),
        };
        functions.push(Registered {
            name: name.into(),
            does: of.does,
            of_fact: tools::params_of_fact(&host, name),
            of_action: tools::params_of_action(&host, name),
        });
    }
    let ready = Ready {
        limits: making.place.limits(),
        host,
        zone: making.zone,
        functions,
        of_name,
        of_family,
        keeps: making.keeps,
    };
    let names = ready.host.names();
    let unanswered: Vec<_> = names
        .iter()
        .filter(|(entry, name)| {
            *entry == Entry::Fact
                && !tools::is_stream(&ready.host, name)
                && ready.of_fact(name).is_none()
        })
        .map(|(_, name)| format!("`{name}`"))
        .collect();
    if !unanswered.is_empty() {
        let all = unanswered.join(", ");
        return Err(format!("a fact is given at once, and no function was given for {all}").into());
    }
    Ok(ready)
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_ready(host: *mut cotl_host, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives a host and a place.
    unsafe {
        entry(out, || {
            let host = at(host, "the host")?;
            let mut making = host.making();
            let of = making.as_ref().ok_or("the host is ready already")?;
            let ready = made_ready(of)?;
            if host.ready.set(Arc::new(ready)).is_ok() {
                *making = None;
            }
            Ok((is::DONE, Value::None))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_host_free(host: *mut cotl_host) -> c_int {
    // SAFETY: C gives a host that it did not free, or NULL.
    unsafe {
        entry(std::ptr::null_mut(), || {
            if let Some(of) = host.as_ref() {
                if of
                    .ready
                    .get()
                    .is_some_and(|ready| Arc::strong_count(ready) > 1)
                {
                    return Err("a file, a run or rules use the host".into());
                }
                drop(Box::from_raw(host));
            }
            Ok((is::DONE, Value::None))
        })
    }
}

impl Ready {
    /// The function of an action, with the parameters of it.
    fn of_action(&self, name: &str) -> Option<(Function, &[Box<str>])> {
        let function = &self.functions[*self.of_name.get(name)? as usize];
        Some((function.does, function.of_action.as_deref()?))
    }

    /// The function of a fact, or that of its family, with the parameters of the fact.
    fn of_fact(&self, name: &str) -> Option<(Function, &[Box<str>])> {
        let params = |at: u32| {
            let function = &self.functions[at as usize];
            Some((function.does, function.of_fact.as_deref()?))
        };
        let own = self.of_name.get(name).copied().and_then(params);
        own.or_else(|| {
            if self.of_family.is_empty() {
                return None;
            }
            let family = name.rfind('.').map(|dot| &name[..=dot])?;
            self.of_family.get(family).copied().and_then(params)
        })
    }
}

/// A step that uses an action: its function, and where each parameter of the action stands among
/// the arguments of the step. It is found once.
#[derive(Debug)]
struct Site {
    step: usize,
    function: Option<Function>,
    /// By the order of the pack, [`LEFT_OUT`] where the step gives nothing for it.
    given: Box<[u32]>,
}

const LEFT_OUT: u32 = u32::MAX;

impl Site {
    fn new(ready: &Ready, act: &Act<'_>, step: usize) -> Self {
        let found = ready.of_action(act.action());
        let (function, params) = found.map_or((None, &[][..]), |of| (Some(of.0), of.1));
        let place = |param: &str| {
            let mut names = act.iter().map(|(name, _)| name);
            names
                .position(|name| *name == *param)
                .map_or(LEFT_OUT, |at| at as u32)
        };
        Self {
            step,
            function,
            given: params.iter().map(|param| place(param)).collect(),
        }
    }
}

/// How many steps are found with one look.
const NEAR: usize = 32;

/// The steps of the files that are loaded together. It lives no longer than they do, since a
/// step is known by where it lies.
#[derive(Debug)]
pub(crate) struct Sites {
    near: [Cell<*const Site>; NEAR],
    /// Each in a box, since `near` points at it.
    all: RefCell<HashMap<usize, Box<Site>>>,
}

impl Default for Sites {
    fn default() -> Self {
        Self {
            near: [const { Cell::new(std::ptr::null()) }; NEAR],
            all: RefCell::default(),
        }
    }
}

impl Sites {
    #[inline]
    fn of(&self, ready: &Ready, act: &Act<'_>, step: usize) -> &Site {
        // The places of steps are far apart, and differ in the bits in the middle.
        let near = &self.near[(step >> 5 ^ step >> 10) % NEAR];
        // SAFETY: what `near` points at lies in `all`, which gives nothing back before it goes.
        match unsafe { near.get().as_ref() } {
            Some(site) if site.step == step => site,
            _ => self.look(ready, act, step, near),
        }
    }

    #[cold]
    fn look(&self, ready: &Ready, act: &Act<'_>, step: usize, near: &Cell<*const Site>) -> &Site {
        let mut all = self.all.borrow_mut();
        let site = all.entry(step);
        let site = site.or_insert_with(|| Box::new(Site::new(ready, act, step)));
        near.set(&raw const **site);
        // SAFETY: as above.
        unsafe { &*near.get() }
    }
}

/// What a function of the host is called for: what `cotl.h` shows of it, and more behind that.
#[repr(C)]
#[derive(Debug)]
pub struct cotl_call {
    user: *mut c_void,
    fn_user: *mut c_void,
    of: Use,
    by: By,
}

#[derive(Debug)]
enum Use {
    Action {
        act: *const Act<'static>,
        given: *const [u32],
    },
    Fact {
        name: *const str,
        args: *const [Value],
        params: *const [Box<str>],
        file: Option<*const str>,
    },
}

/// The rule and the run that ask, by their numbers, or 0.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct By {
    pub(crate) rule: u32,
    pub(crate) run: u64,
}

/// The program as the host of what computes now.
#[derive(Debug)]
pub(crate) struct Program<'a> {
    pub(crate) ready: &'a Ready,
    pub(crate) sites: &'a Sites,
    pub(crate) user: *mut c_void,
    pub(crate) stop: Option<&'a AtomicBool>,
    pub(crate) by: By,
    /// What a function of the program did wrong. Nothing is asked of it from then on.
    pub(crate) wrong: Option<Misuse>,
    /// The kept values of the files, by file and name, and what each counts as, once it was
    /// needed.
    kept: Vec<(&'a KeptName, Option<u64>)>,
    /// What [`KEPT`] was when those were looked at.
    kept_at: u64,
}

thread_local! {
    /// How many values the hosts of this thread kept. A function of the host may do another run
    /// of the same file, which keeps values as well.
    static KEPT: Cell<u64> = const { Cell::new(0) };
}

/// A kept value: its file and its name.
pub(crate) type KeptName = (Box<str>, Box<str>);

/// So many arguments lie on the stack. An action with more has them on the heap.
const FEW: usize = 12;

impl<'a> Program<'a> {
    pub(crate) fn new(ready: &'a Ready, sites: &'a Sites, user: *mut c_void) -> Self {
        Self {
            ready,
            sites,
            user,
            stop: None,
            by: By::default(),
            wrong: None,
            kept: Vec::new(),
            kept_at: 0,
        }
    }

    /// The same for a file that has these kept values.
    pub(crate) fn keeping(mut self, names: &'a [KeptName]) -> Result<Self, Misuse> {
        if !names.is_empty() && self.ready.keeps.is_none() {
            return Err("the file has kept values, and `cotl_host_keeps` was not called".into());
        }
        self.kept = names.iter().map(|name| (name, None)).collect();
        Ok(self)
    }

    /// What was given, held against the wrong uses of the program.
    pub(crate) fn held<R>(self, given: R) -> Result<R, Misuse> {
        match self.wrong {
            Some(wrong) => Err(wrong),
            None => Ok(given),
        }
    }

    /// What ends the run before a function is called: it was stopped, or is void.
    #[inline]
    fn ends(&self) -> Fallible<()> {
        let is_stopped = self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed));
        if is_stopped || self.wrong.is_some() {
            return Err(self.ended());
        }
        Ok(())
    }

    #[cold]
    fn ended(&self) -> Box<Failure> {
        // The word is left as it is: the run finds it, and puts it back.
        Failure::new(FailureCode::Limit, "the host ended the run")
    }

    #[cold]
    fn is_wrong(&mut self, name: &str, what: &str) -> Box<Failure> {
        self.wrong = Some(Misuse(format!("the function of `{name}` {what}")));
        self.ended()
    }

    /// Calls a function with its arguments, the parameter `at` of which is `value(at)`. What it
    /// writes is in `out`.
    #[inline(always)]
    fn call<'v>(
        &mut self,
        function: Function,
        of: Use,
        count: usize,
        value: impl Fn(usize) -> Option<&'v Value>,
        out: &mut cotl_value,
    ) -> c_int {
        let call = cotl_call {
            user: self.user,
            fn_user: function.fn_user.0,
            of,
            by: self.by,
        };
        let one = |at| value(at).map_or(cotl_value::NONE, lend);
        if count <= FEW {
            let mut args = [const { MaybeUninit::<cotl_value>::uninit() }; FEW];
            for (at, arg) in args.iter_mut().enumerate().take(count) {
                arg.write(one(at));
            }
            // SAFETY: the program gave the function for this, and `count` of the values were
            // written.
            unsafe { (function.does)(&raw const call, args.as_ptr().cast(), count, out) }
        } else {
            let args: Vec<_> = (0..count).map(one).collect();
            // SAFETY: as above.
            unsafe { (function.does)(&raw const call, args.as_ptr(), count, out) }
        }
    }

    /// What a function gave, as the language takes it. `None` is for later.
    fn given(
        &mut self,
        name: &str,
        number: c_int,
        out: &cotl_value,
        may_be_later: bool,
    ) -> Option<Fallible<Value>> {
        // SAFETY: what the function wrote belongs to the library.
        let value = match unsafe { taken(out) } {
            Ok(value) => value,
            Err(Misuse(what)) => return Some(Err(self.is_wrong(name, &format!("gave: {what}")))),
        };
        match number {
            is::DONE => Some(Ok(value)),
            is::FAILED => match failure(&value) {
                Ok(failure) => Some(Err(failure)),
                Err(Misuse(what)) => Some(Err(
                    self.is_wrong(name, &format!("failed without one: {what}"))
                )),
            },
            is::LATER if may_be_later && matches!(value, Value::None) => None,
            is::LATER if may_be_later => {
                Some(Err(self.is_wrong(name, "said COTL_LATER and wrote a value")))
            }
            is::LATER => Some(Err(self.is_wrong(
                name,
                "said COTL_LATER, and the value of a fact is given at once",
            ))),
            other => Some(Err(self.is_wrong(
                name,
                &format!("gave {other}, and not COTL_DONE, COTL_FAILED or COTL_LATER"),
            ))),
        }
    }

    fn ask(&mut self, file: Option<&str>, name: &str, args: &[Value]) -> Fallible<Value> {
        self.ends()?;
        let Some((function, params)) = self.ready.of_fact(name) else {
            return Err(Failure::new(
                FailureCode::Refused,
                format!("the host has no function for `{name}`"),
            ));
        };
        let of = Use::Fact {
            name,
            args,
            params,
            file: file.map(std::ptr::from_ref),
        };
        let mut out = cotl_value::NONE;
        let is = self.call(function, of, params.len(), |at| args.get(at), &mut out);
        let gave = self.given(name, is, &out, false);
        gave.expect("a fact is not later")
    }

    /// What the program keeps under a name of a file.
    fn kept_value(&mut self, file: &str, name: &str) -> Option<Value> {
        let keeps = self.ready.keeps?;
        // A word that stops ends the run a little later. Here it would be as if nothing were
        // kept, and the run would go on with a value that is wrong.
        if self.wrong.is_some() {
            return None;
        }
        let mut out = cotl_value::NONE;
        // SAFETY: the program gave the function for this.
        let number = unsafe {
            (keeps.kept)(
                self.user,
                keeps.fn_user.0,
                file.as_ptr().cast(),
                file.len(),
                name.as_ptr().cast(),
                name.len(),
                &raw mut out,
            )
        };
        // SAFETY: what the function wrote belongs to the library.
        match (number, unsafe { taken(&out) }) {
            (is::DONE, Ok(value)) => Some(value),
            (is::NOTHING, Ok(Value::None)) => None,
            (is::DONE | is::NOTHING, Err(Misuse(what))) => {
                self.is_wrong(name, &format!("that reads what is kept gave: {what}"));
                None
            }
            _ => {
                let what =
                    "that reads what is kept gives COTL_DONE with the value, or COTL_NOTHING";
                self.is_wrong(name, what);
                None
            }
        }
    }

    /// What a kept value counts as with its name, by its place in the list, or nothing where none
    /// is kept.
    fn kept_size(&mut self, at: usize) -> u64 {
        let kept = KEPT.get();
        if self.kept_at != kept {
            self.kept.iter_mut().for_each(|(_, size)| *size = None);
            self.kept_at = kept;
        }
        let ((file, name), known) = self.kept[at];
        if let Some(size) = known {
            return size;
        }
        let value = self.kept_value(file, name);
        let size = value.map_or(0, |value| {
            let size = kept_size(&value, u64::MAX).unwrap_or(u64::MAX);
            size.saturating_add(name.len() as u64)
        });
        self.kept[at].1 = Some(size);
        size
    }

    fn place_of_kept(&self, file: &str, name: &str) -> Option<usize> {
        let mut all = self.kept.iter();
        all.position(|((of, called), _)| **of == *file && **called == *name)
    }

    /// Whether the file may keep a value of this size under the name, beside what it keeps.
    fn may_keep(&mut self, at: usize, size: u64) -> Fallible<()> {
        // What makes the file smaller is never refused.
        if size <= self.kept_size(at) {
            return Ok(());
        }
        let (file, name) = self.kept[at].0;
        let mut all = size;
        for other in 0..self.kept.len() {
            if other != at && self.kept[other].0.0 == *file {
                all = all.saturating_add(self.kept_size(other));
            }
        }
        let most = self.ready.limits.kept;
        match all > most {
            true => Err(Failure::of_limit(
                "kept",
                most,
                format!(
                    "with this `{name}` what is kept for the file would be more than the {most} bytes that the place keeps for a file"
                ),
            )),
            false => Ok(()),
        }
    }

    fn keep_value(&mut self, file: &str, name: &str, value: &Value) -> Fallible<()> {
        let Some(keeps) = self.ready.keeps else {
            return Err(Failure::new(
                FailureCode::Refused,
                format!("this host keeps nothing, and `{name}` is a kept value"),
            ));
        };
        self.ends()?;
        let (lent, mut out) = (lend(value), cotl_value::NONE);
        // SAFETY: the program gave the function for this.
        let number = unsafe {
            (keeps.keep)(
                self.user,
                keeps.fn_user.0,
                file.as_ptr().cast(),
                file.len(),
                name.as_ptr().cast(),
                name.len(),
                &raw const lent,
                &raw mut out,
            )
        };
        match self.given(name, number, &out, false) {
            Some(Err(failure)) => Err(failure),
            Some(Ok(_)) | None => Ok(()),
        }
    }
}

impl Facts for Program<'_> {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        self.ask(None, name, args)
    }

    fn fact_of_file(&mut self, file: &str, name: &str) -> Fallible<Value> {
        self.ask(Some(file), name, &[])
    }

    fn kept(&mut self, file: &str, name: &str) -> Option<Value> {
        self.kept_value(file, name)
    }

    fn kept_past(&mut self, file: &str, name: &str) -> Option<u64> {
        let at = self.place_of_kept(file, name)?;
        let size = self.kept_size(at).saturating_sub(name.len() as u64);
        (size > self.ready.limits.kept).then_some(size)
    }

    fn keep(&mut self, file: &str, name: &str, value: Value, size: u64) -> Fallible<()> {
        let at = self.place_of_kept(file, name);
        let size = size.saturating_add(name.len() as u64);
        if let Some(at) = at {
            self.may_keep(at, size)?;
        }
        let kept = KEPT.get();
        self.keep_value(file, name, &value)?;
        KEPT.set(KEPT.get() + 1);
        // Where the function that keeps it kept nothing else, the other sizes stay known.
        if let Some(at) = at.filter(|_| self.kept_at == kept && KEPT.get() == kept + 1) {
            self.kept[at].1 = Some(size);
            self.kept_at = kept + 1;
        }
        Ok(())
    }

    #[inline]
    fn act(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        match tools::step_of(act) {
            Some(step) => self.does(act, self.sites.of(self.ready, act, step)),
            None => self.does_told(act),
        }
    }
}

impl Program<'_> {
    /// An action whose step is not known by now, as behind a state.
    #[cold]
    #[inline(never)]
    fn does_told(&mut self, act: &Act<'_>) -> Option<Fallible<Value>> {
        self.does(act, &Site::new(self.ready, act, 0))
    }

    // It stands in `act` itself: a call from one to the other costs a tenth of the whole.
    #[inline(always)]
    fn does(&mut self, act: &Act<'_>, site: &Site) -> Option<Fallible<Value>> {
        let function = site.function?;
        if let Err(ended) = self.ends() {
            return Some(Err(ended));
        }
        let values = tools::values_of(act);
        let of = Use::Action {
            act: std::ptr::from_ref(act).cast(),
            given: &raw const *site.given,
        };
        let count = site.given.len();
        let value = |at: usize| values.get(site.given[at] as usize);
        let mut out = cotl_value::NONE;
        let is = self.call(function, of, count, value, &mut out);
        // Most actions give nothing.
        if is == is::DONE && out.is_none() {
            return Some(Ok(Value::None));
        }
        self.given(act.action(), is, &out, true)
    }
}

/// Looks at the use that a function was called for.
///
/// # Safety
///
/// `call` is NULL or what the function got, which has not ended.
unsafe fn used<T>(call: *const cotl_call, otherwise: T, look: impl FnOnce(&cotl_call) -> T) -> T {
    // SAFETY: the caller says so.
    looked_up(otherwise, || Ok(look(unsafe { at(call, "the call") }?)))
}

impl cotl_call {
    /// The name of what is used, and the file in which the use stands.
    fn names(&self) -> (&str, Option<Arc<str>>) {
        // SAFETY: what the call points at stands for as long as its function goes on.
        unsafe {
            match &self.of {
                Use::Action { act, .. } => ((**act).action(), Some((**act).at().file)),
                Use::Fact { name, .. } => (&**name, None),
            }
        }
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_name(call: *const cotl_call, len: *mut usize) -> *const c_char {
    // SAFETY: C gives what its function got, and a place.
    unsafe {
        let name = used(call, None, |call| Some(std::ptr::from_ref(call.names().0)));
        name.map_or_else(|| nothing_lent(len), |name| lent(&*name, len))
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_given(call: *const cotl_call, at: usize) -> c_int {
    let given = |call: &cotl_call| {
        // SAFETY: as in `names`.
        let is = unsafe {
            match &call.of {
                Use::Action { given, .. } => (&**given).get(at).is_some_and(|at| *at != LEFT_OUT),
                // To a fact the two are one: what is left out is `none`.
                Use::Fact { args, .. } => (&**args)
                    .get(at)
                    .is_some_and(|arg| !matches!(arg, Value::None)),
            }
        };
        c_int::from(is)
    };
    // SAFETY: C gives what its function got.
    unsafe { used(call, 0, given) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_named(call: *const cotl_call, out: *mut cotl_value) -> c_int {
    // SAFETY: C gives what its function got and a place, and what the call points at stands for
    // as long as its function goes on.
    unsafe {
        entry(out, || {
            let named = match &at(call, "the call")?.of {
                Use::Action { act, .. } => (**act).args(),
                Use::Fact { args, params, .. } => {
                    let mut named = Record::default();
                    for (name, arg) in (&**params).iter().zip(&**args) {
                        if !matches!(arg, Value::None) {
                            named.set(Text::from(&**name), arg.clone());
                        }
                    }
                    named
                }
            };
            Ok((is::DONE, Value::Record(named)))
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_file(call: *const cotl_call, len: *mut usize) -> *const c_char {
    // SAFETY: C gives what its function got, and a place. The name of a file lies with the file,
    // which stands for longer than the call.
    unsafe {
        let file = used(call, None, |call| match &call.of {
            Use::Fact { file, .. } => *file,
            Use::Action { .. } => call.names().1.map(|file| Arc::as_ptr(&file)),
        });
        file.map_or_else(|| nothing_lent(len), |file| lent(&*file, len))
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_line(call: *const cotl_call) -> u32 {
    // SAFETY: C gives what its function got.
    unsafe {
        used(call, 0, |call| match &call.of {
            Use::Action { act, .. } => (**act).at().line,
            Use::Fact { .. } => 0,
        })
    }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_rule(call: *const cotl_call) -> u32 {
    // SAFETY: C gives what its function got.
    unsafe { used(call, 0, |call| call.by.rule) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_run(call: *const cotl_call) -> u64 {
    // SAFETY: C gives what its function got.
    unsafe { used(call, 0, |call| call.by.run) }
}

/// # Safety
///
/// As `cotl.h` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn cotl_call_deferred(call: *const cotl_call) -> c_int {
    // SAFETY: C gives what its function got.
    unsafe {
        used(call, 0, |call| match &call.of {
            Use::Action { act, .. } => c_int::from((**act).is_deferred()),
            Use::Fact { .. } => 0,
        })
    }
}

/// The arguments of a use by their places, as its function would get them: for a use that the
/// host does later.
pub(crate) fn in_order(ready: &Ready, name: &str, named: &Record) -> Vec<Value> {
    let params = tools::params_of_action(&ready.host, name).unwrap_or_default();
    let value = |param: &str| named.get_str(param).cloned().unwrap_or_default();
    params.iter().map(|param| value(param)).collect()
}

/// Values that are lent for as long as they stand where they are.
pub(crate) fn all_lent(values: &[Value]) -> Vec<cotl_value> {
    values.iter().map(value::lend).collect()
}
