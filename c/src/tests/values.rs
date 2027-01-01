use std::mem::{align_of, offset_of, size_of};

use super::*;
use crate::value::{
    cotl_at, cotl_bytes, cotl_bytes_of, cotl_clone, cotl_drop, cotl_equals, cotl_failure,
    cotl_field, cotl_get, cotl_len, cotl_list, cotl_list_add, cotl_record, cotl_record_set,
    cotl_text, cotl_text_of, lend, owned, read,
};

/// A value as C writes it, by its numbers.
#[repr(C)]
#[derive(Clone, Copy)]
struct Written {
    kind: u32,
    internal: u32,
    i: i64,
}

fn written(kind: u32, i: i64) -> cotl_value {
    let value = Written {
        kind,
        internal: 0,
        i,
    };
    // SAFETY: the two have one form, which the first test holds.
    unsafe { std::mem::transmute(value) }
}

#[test]
fn a_value_has_the_form_that_the_header_says() {
    assert_eq!(size_of::<cotl_value>(), 16);
    assert_eq!(align_of::<cotl_value>(), align_of::<i64>());
    assert_eq!((offset_of!(Written, kind), offset_of!(Written, i)), (0, 8));
    // SAFETY: these six hold nothing.
    let kind = |value: Value| unsafe { std::mem::transmute::<cotl_value, Written>(owned(value)) };
    let plain = [
        (Value::None, 0, 0),
        (Value::bool(true), 1, 1),
        (Value::Int(-3), 2, -3),
        (Value::num(1.5).unwrap(), 3, 1.5f64.to_bits() as i64),
        (Value::Duration(cotl_core::Duration(7)), 4, 7),
        (Value::Time(cotl_core::Time::at(9).unwrap()), 5, 9),
    ];
    for (value, number, i) in plain {
        let is = kind(value.clone());
        assert_eq!((is.kind, is.internal, is.i), (number, 0, i));
        let held = owned(value.clone());
        // SAFETY: it holds nothing.
        let back = unsafe { read(&raw const held) }.unwrap();
        assert_eq!(shown(&back), shown(&value));
    }
}

/// What a program writes by hand is held to what each kind may be.
#[test]
fn a_value_that_is_none_is_a_misuse() {
    let wrong = [
        written(10, 0),
        written(u32::MAX, 0),
        written(1, 2),
        written(3, f64::NAN.to_bits() as i64),
        written(3, f64::INFINITY.to_bits() as i64),
        written(5, i64::MAX),
        // What holds something was made by no function.
        written(6, 0),
        written(8, 4096),
    ];
    for value in wrong {
        // SAFETY: a value that holds something and has no mark is not followed.
        misuse(of(|out| unsafe { cotl_list(&raw const value, 1, out) }));
        // SAFETY: as above.
        misuse(of(|out| unsafe { cotl_clone(&raw const value, out) }));
    }
    // SAFETY: as above.
    unsafe {
        let zero = written(3, (-0.0f64).to_bits() as i64);
        let list = done(of(|out| cotl_list(&raw const zero, 1, out)));
        assert_eq!(shown(&list), "[0.0]");
        misuse(of(|out| cotl_clone(null(), out)));
        misuse(of(|out| cotl_list(null(), 1, out)));
        let (bytes, len) = (b"\xff\xfe", 2);
        misuse(of(|out| cotl_text(bytes.as_ptr().cast(), len, out)));
        misuse(of(|out| cotl_text(null(), 1, out)));
        assert_eq!(shown(&done(of(|out| cotl_text(null(), 0, out)))), "\"\"");
    }
}

#[test]
fn lists_and_records_are_made_and_read() {
    // SAFETY: each pointer is to a value of this test.
    unsafe {
        let (name, len) = c("Ada");
        let mut text = owned(done(of(|out| cotl_text(name, len, out))));
        let mut record = owned(done(of(|out| cotl_record(out))));
        let (field, field_len) = c("name");
        assert_eq!(
            cotl_record_set(&raw mut record, field, field_len, &raw const text),
            is::DONE
        );
        let mut list = owned(done(of(|out| cotl_list(&raw const record, 1, out))));
        // The list took a hold of its own, so the record changes and the list does not.
        let three = owned(Value::Int(3));
        let (age, age_len) = c("age");
        assert_eq!(
            cotl_record_set(&raw mut record, age, age_len, &raw const three),
            is::DONE
        );
        assert_eq!(cotl_list_add(&raw mut list, &raw const three), is::DONE);
        assert_eq!(cotl_list_add(&raw mut list, &raw const record), is::DONE);
        let all = read(&raw const list).unwrap();
        assert_eq!(shown(&all), r#"[{name: "Ada"}, 3, {name: "Ada", age: 3}]"#);
        assert_eq!(cotl_len(&raw const list), 3);
        assert_eq!(cotl_len(&raw const three), 0);

        assert_eq!(
            shown(&done(of(|out| cotl_at(&raw const list, 1, out)))),
            "3"
        );
        misuse(of(|out| cotl_at(&raw const list, 3, out)));
        misuse(of(|out| cotl_at(&raw const record, 0, out)));
        let name = done(of(|out| cotl_get(&raw const record, field, field_len, out)));
        assert_eq!(shown(&name), "\"Ada\"");
        let none = done(of(|out| cotl_get(&raw const record, c("no").0, 2, out)));
        assert_eq!(shown(&none), "none");
        misuse(of(|out| cotl_get(&raw const list, field, field_len, out)));
        let (mut at, mut length) = (null(), 0);
        let value = done(of(|out| {
            cotl_field(&raw const record, 1, &raw mut at, &raw mut length, out)
        }));
        assert_eq!(crate::entry::text(at, length, "the name").unwrap(), "age");
        assert_eq!(shown(&value), "3");
        misuse(of(|out| {
            cotl_field(&raw const record, 2, null_mut(), null_mut(), out)
        }));

        // A wrong use changes nothing.
        assert_eq!(cotl_list_add(&raw mut record, &raw const three), is::MISUSE);
        assert_eq!(
            cotl_record_set(&raw mut list, age, age_len, &raw const three),
            is::MISUSE
        );
        assert_eq!(cotl_list_add(&raw mut list, null()), is::MISUSE);
        assert_eq!(cotl_len(&raw const list), 3);
        assert_eq!(cotl_len(&raw const record), 2);

        for value in [&raw mut text, &raw mut record, &raw mut list] {
            assert_eq!(cotl_drop(value), is::DONE);
            // The second time there is nothing.
            assert_eq!(cotl_drop(value), is::DONE);
            assert!(matches!(crate::value::read(value), Ok(Value::None)));
        }
        assert_eq!(cotl_drop(null_mut()), is::DONE);
    }
}

#[test]
fn texts_and_bytes_are_lent() {
    // SAFETY: as above.
    unsafe {
        let mut text = owned(Value::text("früh"));
        let mut len = 7;
        let at = cotl_text_of(&raw const text, &raw mut len);
        assert_eq!(crate::entry::text(at, len, "the text").unwrap(), "früh");
        assert_eq!(cotl_len(&raw const text), 5);
        assert!(cotl_bytes_of(&raw const text, &raw mut len).is_null());
        assert_eq!(len, 0);
        assert!(!cotl_text_of(&raw const text, null_mut()).is_null());

        let mut bytes = owned(done(of(|out| {
            cotl_bytes(b"\0\xff".as_ptr().cast(), 2, out)
        })));
        let at = cotl_bytes_of(&raw const bytes, &raw mut len);
        assert_eq!(std::slice::from_raw_parts(at, len), b"\0\xff");
        assert!(cotl_text_of(&raw const bytes, &raw mut len).is_null());
        assert!(cotl_text_of(null(), &raw mut len).is_null());
        cotl_drop(&raw mut text);
        cotl_drop(&raw mut bytes);
    }
}

/// What is lent is looked at and cloned, and neither changed nor given back.
#[test]
fn a_lent_value_is_no_own_one() {
    // SAFETY: as above.
    unsafe {
        let value = Value::list(vec![Value::text("a")]);
        let mut lent = lend(&value);
        assert_eq!(cotl_len(&raw const lent), 1);
        let clone = done(of(|out| cotl_clone(&raw const lent, out)));
        assert_eq!(shown(&clone), "[\"a\"]");
        assert_eq!(cotl_drop(&raw mut lent), is::MISUSE);
        let one = owned(Value::Int(1));
        assert_eq!(cotl_list_add(&raw mut lent, &raw const one), is::MISUSE);
        assert_eq!(shown(&value), "[\"a\"]");
        // A number has nothing to lend, and is given on as it is.
        let number = lend(&Value::Int(3));
        assert_eq!(shown(&taken(&number).unwrap()), "3");
    }
}

#[test]
fn two_values_are_compared_up_to_a_bound() {
    let equal = |one: &Value, other: &Value| {
        let mut are = 7;
        let (one, other) = (lend(one), lend(other));
        // SAFETY: as above.
        let gave =
            of(|out| unsafe { cotl_equals(&raw const one, &raw const other, &raw mut are, out) });
        (gave, are)
    };
    let list = |n| Value::list(vec![Value::Int(n), Value::text("x")]);
    assert_eq!(equal(&list(1), &list(1)).1, 1);
    assert_eq!(equal(&list(1), &list(2)).1, 0);
    assert_eq!(equal(&Value::Int(1), &Value::num(1.0).unwrap()).1, 1);
    // One list that stands in many places is small, and has no end when it is gone through.
    let (mut one, mut other) = (list(1), list(1));
    for _ in 0..40 {
        one = Value::list(vec![one.clone(), one]);
        other = Value::list(vec![other.clone(), other]);
    }
    let ((number, failure), are) = equal(&one, &other);
    assert_eq!((number, are), (is::FAILED, 7));
    assert!(
        shown(&failure).contains(r#"code: "limit""#),
        "{}",
        shown(&failure)
    );
}

#[test]
fn a_failure_is_held_to_what_one_is() {
    let failure = |code: &str, message: &str, is_final| {
        let ((code, code_len), (message, len)) = (c(code), c(message));
        // SAFETY: as above.
        of(|out| unsafe { cotl_failure(code, code_len, message, len, is_final, out) })
    };
    let (number, said) = failure("too_much", "at most 100", 1);
    assert_eq!(number, is::FAILED);
    assert_eq!(
        shown(&said),
        r#"{code: "too_much", message: "at most 100", final: true}"#
    );
    for code in ["", "Too much", "_x", "9a", "a-b"] {
        misuse(failure(code, "", 0));
    }
}
