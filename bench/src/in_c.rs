//! A run of `programs.cotl` by the library of the C interface: the one that programs in other
//! languages load, which lies beside this program. What is counted is the library as it is
//! given out, with each call into it and back.

#![expect(
    unsafe_code,
    reason = "a library is loaded, and its functions are those of C"
)]

use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
use std::ffi::{CString, c_char, c_int, c_void};
use std::path::PathBuf;
use std::ptr;

use crate::measures::Round;

/// `cotl_value`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Value {
    kind: u32,
    internal: u32,
    held: u64,
}

const INT: u32 = 2;
const DONE: c_int = 0;
const NOTHING: c_int = 32;

/// `cotl_call`.
#[repr(C)]
struct Call {
    user: *mut c_void,
    fn_user: *mut c_void,
}

type Fn = extern "C" fn(*const Call, *const Value, usize, *mut Value) -> c_int;

unsafe extern "C" {
    fn dlopen(path: *const c_char, how: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// The library beside this program, where `cargo build -p cotl-c` put it.
fn path() -> PathBuf {
    let mut path = std::env::current_exe().expect("the path of this program");
    path.set_file_name(format!("{DLL_PREFIX}cotl{DLL_SUFFIX}"));
    path
}

/// Whether the library is there: a test of this crate alone builds none.
#[cfg(test)]
pub(crate) fn is_built() -> bool {
    path().exists()
}

/// The functions of `cotl.h` that a run takes, under their names there.
macro_rules! functions {
    ($($name:ident($($of:ty),*);)*) => {
        #[derive(Clone, Copy)]
        struct Library { $($name: unsafe extern "C" fn($($of),*) -> c_int,)* }

        fn library() -> Library {
            let path = path();
            let text = CString::new(path.to_str().expect("a path in UTF-8")).expect("a path");
            // SAFETY: the path ends with a zero. 2 is `RTLD_NOW` on every system.
            let library = unsafe { dlopen(text.as_ptr(), 2) };
            assert!(!library.is_null(), "no library at {}: build cotl-c", path.display());
            Library { $($name: {
                let name = concat!(stringify!($name), "\0");
                // SAFETY: the library is open for as long as the program runs.
                let at = unsafe { dlsym(library, name.as_ptr().cast()) };
                assert!(!at.is_null(), "the library has no {}", stringify!($name));
                // SAFETY: the function has this head in cotl.h, and a pointer to one is as
                // large as one to data on every system that has `dlsym`.
                unsafe { std::mem::transmute::<*mut c_void, unsafe extern "C" fn($($of),*) -> c_int>(at) }
            },)* }
        }
    };
}

functions! {
    cotl_host_new(*const u8, usize, *mut *mut c_void, *mut Value);
    cotl_host_pack(*mut c_void, *const u8, usize, *mut Value);
    cotl_host_fn(*mut c_void, *const u8, usize, Fn, *mut c_void, *mut Value);
    cotl_host_ready(*mut c_void, *mut Value);
    cotl_file_load(
        *const c_void, *const u8, usize, *const u8, usize, *const c_void, *mut c_void,
        *mut *mut c_void, *mut Value
    );
    cotl_record(*mut Value);
    cotl_record_set(*mut Value, *const u8, usize, *const Value);
    cotl_drop(*mut Value);
    cotl_run_start(*const c_void, *const u8, usize, *const Value, *mut *mut c_void, *mut Value);
    cotl_run_go(*mut c_void, *mut c_void, u32, c_int, *const Value, *mut Value);
    cotl_run_free(*mut c_void);
}

/// The action `tick`: it adds its argument to the sum that `user` is.
extern "C" fn tick(call: *const Call, args: *const Value, count: usize, _: *mut Value) -> c_int {
    assert_eq!(count, 1, "an argument for each parameter");
    // SAFETY: the library lends a call and one value, and `user` is the sum of `at_once`.
    unsafe {
        if (*args).kind == INT {
            *(*call).user.cast::<i64>() += (*args).held.cast_signed();
        }
    }
    DONE
}

/// The fact that no run here looks up.
extern "C" fn none(_: *const Call, _: *const Value, _: usize, _: *mut Value) -> c_int {
    DONE
}

/// The run of `measures::at_once`, whose host is in C: each action is done by a function that
/// the library calls.
pub(crate) fn at_once(turns: i64) -> Round {
    let of = library();
    let mut out = Value::default();
    let (mut host, mut file) = (ptr::null_mut(), ptr::null_mut());
    let (place, pack) = (
        include_str!("programs.place.json"),
        include_str!("desk.json"),
    );
    let (text, main, name) = (include_str!("programs.cotl"), "programs.cotl", "tick");
    // SAFETY: each text has its length, and each object is the one that the library gave. They
    // stand for as long as the program runs.
    unsafe {
        let o = &raw mut out;
        let is = (of.cotl_host_new)(place.as_ptr(), place.len(), &raw mut host, o);
        assert_eq!(is, DONE, "the place");
        let is = (of.cotl_host_pack)(host, pack.as_ptr(), pack.len(), o);
        assert_eq!(is, DONE, "the pack");
        let is = (of.cotl_host_fn)(host, name.as_ptr(), name.len(), tick, ptr::null_mut(), o);
        assert_eq!(is, DONE, "the function");
        // A fact without a function is refused, though this run uses none.
        for fact in [
            "items", "log", "files", "written", "commands", "dates", "folder", "job", "mode",
        ] {
            let is = (of.cotl_host_fn)(host, fact.as_ptr(), fact.len(), none, ptr::null_mut(), o);
            assert_eq!(is, DONE, "the function of a fact");
        }
        assert_eq!((of.cotl_host_ready)(host, o), DONE, "the host");
        let is = (of.cotl_file_load)(
            host,
            main.as_ptr(),
            main.len(),
            text.as_ptr(),
            text.len(),
            ptr::null(),
            ptr::null_mut(),
            &raw mut file,
            o,
        );
        assert_eq!(is, DONE, "the file");
        (of.cotl_drop)(o);
    }
    Box::new(move || {
        let (mut args, mut out, mut run) = (Value::default(), Value::default(), ptr::null_mut());
        let n = Value {
            kind: INT,
            internal: 0,
            held: turns.cast_unsigned(),
        };
        let mut sum = 0_i64;
        // SAFETY: as above; the sum stands until the run has ended.
        unsafe {
            (of.cotl_record)(&raw mut args);
            (of.cotl_record_set)(&raw mut args, "n".as_ptr(), 1, &raw const n);
            let is = (of.cotl_run_start)(
                file,
                "each".as_ptr(),
                4,
                &raw const args,
                &raw mut run,
                &raw mut out,
            );
            assert_eq!(is, DONE, "the action");
            let user = (&raw mut sum).cast();
            let is = (of.cotl_run_go)(run, user, 0, NOTHING, ptr::null(), &raw mut out);
            assert_eq!(is, DONE, "the run");
            (of.cotl_drop)(&raw mut args);
            (of.cotl_drop)(&raw mut out);
            (of.cotl_run_free)(run);
        }
        assert_eq!(sum, turns * (turns - 1) / 2, "the sum");
    })
}
