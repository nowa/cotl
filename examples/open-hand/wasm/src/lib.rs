//! The rules for a page: it writes a question into [`input`], calls [`ask`], and reads the answer at
//! [`output`]. Both are JSON, as [`Talk`] has them.

use open_hand_rules::Talk;
use std::cell::RefCell;

#[derive(Default)]
struct Page {
    talk: Talk,
    input: Vec<u8>,
    output: String,
}

thread_local! {
    static PAGE: RefCell<Page> = RefCell::default();
}

/// The address of `length` bytes for a question.
#[unsafe(no_mangle)]
pub extern "C" fn input(length: usize) -> *mut u8 {
    PAGE.with_borrow_mut(|page| {
        page.input.clear();
        page.input.resize(length, 0);
        page.input.as_mut_ptr()
    })
}

/// Answers the question, and gives the length of the answer.
#[unsafe(no_mangle)]
pub extern "C" fn ask() -> usize {
    PAGE.with_borrow_mut(|page| {
        let question = String::from_utf8_lossy(&page.input).into_owned();
        page.output = page.talk.ask(&question);
        page.output.len()
    })
}

/// The address of the answer. It stays until the next question.
#[unsafe(no_mangle)]
pub extern "C" fn output() -> *const u8 {
    PAGE.with_borrow(|page| page.output.as_ptr())
}
