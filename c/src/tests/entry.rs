//! What stands around each function, where something in it goes wrong.

use super::*;
use crate::entry::{Gives, Misuse, Owned, entry};

/// A defect of the library is a number for the program as any other, and the object in which it
/// came up is not used again: nobody knows what it holds.
#[test]
fn a_defect_is_told_and_voids_its_object() {
    let object = Owned::new("the run", 1);
    let uses = |work: fn(&mut i32) -> Result<Gives, Misuse>| {
        // SAFETY: `of` gives a place.
        of(|out| unsafe { entry(out, || object.with(work)) })
    };
    assert_eq!(
        shown(&done(uses(|of| Ok((is::DONE, Value::Int(i64::from(*of))))))),
        "1"
    );
    // A wrong use that is seen before anything was done leaves it as it is.
    assert_eq!(
        misuse(uses(|_| Err("no such thing".into()))),
        "no such thing"
    );
    done(uses(|_| Ok((is::DONE, Value::None))));

    let (number, said) = uses(|_| panic!("the list is empty"));
    assert_eq!(number, is::FAULT);
    assert_eq!(
        shown(&said),
        r#"{code: "fault", message: "a defect of cotl: the list is empty"}"#
    );
    let again = misuse(uses(|_| Ok((is::DONE, Value::None))));
    assert!(again.starts_with("the run can only be freed: "), "{again}");
    assert!(object.may_go().is_ok());
}
