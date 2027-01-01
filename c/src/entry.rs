//! What each function of the interface does around its work: it stops a panic, it tells of a
//! wrong use, and it holds an object against its thread and against a second use at once.

use std::any::Any;
use std::cell::{Cell, UnsafeCell};
use std::ffi::{c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, Ordering};

use cotl_core::{Failure, FailureCode, Record, Value};

use crate::value::{self, cotl_value};

/// What a function gives: the numbers of `cotl.h`.
pub(crate) mod is {
    use std::ffi::c_int;

    pub(crate) const DONE: c_int = 0;
    pub(crate) const FAILED: c_int = 1;
    pub(crate) const FINDINGS: c_int = 2;
    pub(crate) const MISUSE: c_int = 3;
    pub(crate) const FAULT: c_int = 4;
    pub(crate) const LATER: c_int = 5;
    pub(crate) const STOPPED: c_int = 6;
    pub(crate) const NEEDS_CALL: c_int = 16;
    pub(crate) const NEEDS_WAIT: c_int = 17;
    pub(crate) const NEEDS_UNTIL: c_int = 18;
    pub(crate) const NEEDS_NEXT: c_int = 19;
    pub(crate) const NEEDS_CLOSE: c_int = 20;
    pub(crate) const NEEDS_ANSWERS: c_int = 21;
    pub(crate) const NOTHING: c_int = 32;
    pub(crate) const GAVE: c_int = 33;
    pub(crate) const GO: c_int = 34;
    pub(crate) const AT_LIMIT: c_int = 35;
    pub(crate) const ENDED: c_int = 36;
}

/// A wrong use of the interface, with what is wrong.
#[derive(Debug)]
pub(crate) struct Misuse(pub(crate) String);

impl From<&str> for Misuse {
    fn from(what: &str) -> Self {
        Self(what.to_owned())
    }
}

impl From<String> for Misuse {
    fn from(what: String) -> Self {
        Self(what)
    }
}

/// A number and what goes to `out` with it.
pub(crate) type Gives = (c_int, Value);

/// What fails is given as `cotl try --json` says it, with `final` and, where there is one, its
/// `result`.
pub(crate) fn fails(failure: &Failure) -> Gives {
    (is::FAILED, value_of_failure(failure))
}

pub(crate) fn value_of_failure(failure: &Failure) -> Value {
    let mut said = Record::default();
    said.set("code".into(), Value::text(failure.code.as_str()));
    said.set("message".into(), Value::text(failure.message.as_str()));
    said.set("by".into(), Value::text(failure.by.to_string()));
    if let Some(about) = &failure.about {
        said.set("about".into(), about.to_value());
    }
    if let Some(at) = &failure.at {
        said.set("file".into(), Value::text(&*at.file));
        said.set("line".into(), Value::Int(i64::from(at.line)));
    }
    if !matches!(failure.result, Value::None) {
        said.set("result".into(), failure.result.clone());
    }
    said.set("final".into(), Value::bool(failure.is_final));
    Value::Record(said)
}

/// Does the work of a function that gives a number, and writes what belongs to it.
///
/// # Safety
///
/// `out` is NULL or a place for a value.
pub(crate) unsafe fn entry(
    out: *mut cotl_value,
    work: impl FnOnce() -> Result<Gives, Misuse>,
) -> c_int {
    let (number, gave) = match catch_unwind(AssertUnwindSafe(work)) {
        Ok(Ok(gives)) => gives,
        Ok(Err(Misuse(what))) => (is::MISUSE, told("misuse", &what)),
        Err(panic) => (is::FAULT, told("fault", &of_panic(&*panic))),
    };
    // SAFETY: the caller says so of `out`.
    unsafe { value::write(out, gave) };
    number
}

/// Does the work of a function that gives what it looked up, and `otherwise` where it was used
/// wrongly.
pub(crate) fn looked_up<T>(otherwise: T, work: impl FnOnce() -> Result<T, Misuse>) -> T {
    match catch_unwind(AssertUnwindSafe(work)) {
        Ok(Ok(found)) => found,
        Ok(Err(_)) | Err(_) => otherwise,
    }
}

fn told(code: &str, what: &str) -> Value {
    let mut said = Record::default();
    said.set("code".into(), Value::text(code));
    said.set("message".into(), Value::text(what));
    Value::Record(said)
}

fn of_panic(panic: &(dyn Any + Send)) -> String {
    let text = panic.downcast_ref::<&str>().copied();
    let text = text.or_else(|| panic.downcast_ref::<String>().map(String::as_str));
    format!("a defect of cotl: {}", text.unwrap_or("it panicked"))
}

/// A text of C: its bytes and how many there are. NULL is the empty one where the count is 0.
///
/// # Safety
///
/// `len` bytes are at `at`, and nobody writes them while the text is in use.
pub(crate) unsafe fn text<'a>(
    at: *const c_char,
    len: usize,
    what: &str,
) -> Result<&'a str, Misuse> {
    // SAFETY: the caller says so.
    let bytes = unsafe { bytes(at.cast(), len, what) }?;
    std::str::from_utf8(bytes).map_err(|_| Misuse(format!("{what} is not UTF-8")))
}

/// # Safety
///
/// As [`text`].
pub(crate) unsafe fn bytes<'a>(at: *const u8, len: usize, what: &str) -> Result<&'a [u8], Misuse> {
    match at.is_null() {
        true if len == 0 => Ok(&[]),
        true => Err(Misuse(format!("{what} is NULL, and {len} bytes long"))),
        false if len > isize::MAX as usize => Err(Misuse(format!("{what} is too long"))),
        // SAFETY: the caller says so, and no slice is longer than that.
        false => Ok(unsafe { std::slice::from_raw_parts(at, len) }),
    }
}

/// Lends a text to C.
///
/// # Safety
///
/// `len` is NULL or a place for a number.
pub(crate) unsafe fn lent(text: &str, len: *mut usize) -> *const c_char {
    if !len.is_null() {
        // SAFETY: the caller says so.
        unsafe { len.write(text.len()) };
    }
    text.as_ptr().cast()
}

/// Nothing to lend.
///
/// # Safety
///
/// As [`lent`].
pub(crate) unsafe fn nothing_lent(len: *mut usize) -> *const c_char {
    if !len.is_null() {
        // SAFETY: the caller says so.
        unsafe { len.write(0) };
    }
    std::ptr::null()
}

/// The number of this thread. It is given once, and to no other thread afterwards.
fn this_thread() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    thread_local! {
        static THIS: u64 = NEXT.fetch_add(1, Ordering::Relaxed);
    }
    THIS.try_with(|this| *this).unwrap_or(0)
}

/// The thread on which an object was made, the only one that may use it.
#[derive(Debug)]
pub(crate) struct Home(u64);

impl Home {
    pub(crate) fn here() -> Self {
        Self(this_thread())
    }

    pub(crate) fn hold(&self, what: &str) -> Result<(), Misuse> {
        match self.0 == this_thread() {
            true => Ok(()),
            false => Err(Misuse(format!(
                "{what} is used on another thread than its own"
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Rests,
    /// One of its functions goes on, and called a function of the host.
    Works,
    /// It was used wrongly in the middle, or a defect came up in it. It can be freed alone.
    Void,
}

/// An object that changes while it is used: a run, or the rules of some files.
#[derive(Debug)]
pub(crate) struct Owned<T> {
    what: &'static str,
    home: Home,
    state: Cell<State>,
    of: UnsafeCell<T>,
}

impl<T> Owned<T> {
    pub(crate) fn new(what: &'static str, of: T) -> Self {
        Self {
            what,
            home: Home::here(),
            state: Cell::new(State::Rests),
            of: UnsafeCell::new(of),
        }
    }

    fn rests(&self) -> Result<(), Misuse> {
        self.home.hold(self.what)?;
        let what = self.what;
        match self.state.get() {
            State::Rests => Ok(()),
            State::Works => Err(Misuse(format!(
                "{what} is used by a function that it has called"
            ))),
            State::Void => Err(Misuse(format!(
                "{what} can only be freed: a function of the host was wrong, or cotl had a defect"
            ))),
        }
    }

    /// Does something with the object. Until it is done, no function takes the object.
    pub(crate) fn with<R>(
        &self,
        work: impl FnOnce(&mut T) -> Result<R, Misuse>,
    ) -> Result<R, Misuse> {
        struct Back<'a>(&'a Cell<State>, State);
        impl Drop for Back<'_> {
            fn drop(&mut self) {
                self.0.set(self.1);
            }
        }
        self.rests()?;
        self.state.set(State::Works);
        // A panic leaves it void.
        let mut back = Back(&self.state, State::Void);
        // SAFETY: the object is on this thread, and nothing else has it while it works.
        let given = work(unsafe { &mut *self.of.get() });
        back.1 = State::Rests;
        given
    }

    /// As [`Self::with`], where a wrong use came from a function of the host in the middle of the
    /// work, and the object is void then.
    pub(crate) fn work<R>(
        &self,
        work: impl FnOnce(&mut T) -> Result<Result<R, Misuse>, Misuse>,
    ) -> Result<R, Misuse> {
        let given = self.with(work)?;
        if given.is_err() {
            self.state.set(State::Void);
        }
        given
    }

    /// Looks at the object. Where one of its functions goes on, there is nothing to see.
    pub(crate) fn look<R>(&self, look: impl FnOnce(&T) -> R) -> Result<R, Misuse> {
        self.rests()?;
        // SAFETY: as above, and the look calls nothing of the host.
        Ok(look(unsafe { &*self.of.get() }))
    }

    /// Whether it may be freed: it is on its thread, and does not work.
    pub(crate) fn may_go(&self) -> Result<(), Misuse> {
        self.home.hold(self.what)?;
        match self.state.get() {
            State::Works => self.rests(),
            State::Rests | State::Void => Ok(()),
        }
    }
}

/// How many times what computes may stand inside one another on a thread, by a function of the
/// host that computes again.
const DEEPEST: u32 = 16;

thread_local! {
    static DEEP: Cell<u32> = const { Cell::new(0) };
}

/// Computes, where the thread is not too deep in it.
pub(crate) fn nested<R>(compute: impl FnOnce() -> R) -> Result<R, Box<Failure>> {
    struct Up;
    impl Drop for Up {
        fn drop(&mut self) {
            let _ = DEEP.try_with(|deep| deep.set(deep.get() - 1));
        }
    }
    let deep = DEEP.try_with(Cell::get).unwrap_or(DEEPEST);
    if deep >= DEEPEST {
        let message = format!("what computes stands at most {DEEPEST} deep in one another");
        return Err(Failure::new(FailureCode::Limit, message));
    }
    DEEP.set(deep + 1);
    let _up = Up;
    Ok(compute())
}

/// What a pointer of C points at.
///
/// # Safety
///
/// It is NULL, or what one of the functions of this crate gave, which was not freed.
pub(crate) unsafe fn at<'a, T>(at: *const T, what: &str) -> Result<&'a T, Misuse> {
    // SAFETY: the caller says so.
    unsafe { at.as_ref() }.ok_or_else(|| Misuse(format!("{what} is NULL")))
}

/// Gives an object to C.
///
/// # Safety
///
/// `to` is NULL or a place for a pointer.
pub(crate) unsafe fn hand<T>(to: *mut *mut T, of: T) {
    // SAFETY: the caller says so, and it was held against NULL before.
    unsafe { to.write(Box::into_raw(Box::new(of))) };
}

/// Holds a place for a pointer against NULL, and writes NULL there.
///
/// # Safety
///
/// `to` is NULL or a place for a pointer.
pub(crate) unsafe fn place<T>(to: *mut *mut T, what: &str) -> Result<(), Misuse> {
    if to.is_null() {
        return Err(Misuse(format!("the place for {what} is NULL")));
    }
    // SAFETY: the caller says so.
    unsafe { to.write(std::ptr::null_mut()) };
    Ok(())
}
