//! The errors of this crate as a caller meets them: each says itself in one line, and
//! each goes where an error of any kind is asked for.

use std::error::Error;

use cotl_core::tools::Pattern;
use cotl_core::{
    Failure, FailureCode, Files, Host, LayoutError, Place, Record, UseError, Used, ValueError,
    laid_out, load, read_text, read_value,
};

/// A place of level 3 with no pack.
fn host() -> Host {
    let place = r#"{"place": "run", "level": 3, "packs": []}"#;
    Host::new(Place::from_json(place).expect("the place"), Vec::new()).expect("the host")
}

/// A folder in which no file is found, for the reason that it is given.
struct Refuses(fn(&str) -> UseError);

impl Files for Refuses {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err((self.0)(path))
    }
}

/// What a function says that hands any error on with `?`.
fn handed_on<T, E: Error + 'static>(result: Result<T, E>) -> String {
    fn inner<T, E: Error + 'static>(result: Result<T, E>) -> Result<T, Box<dyn Error>> {
        Ok(result?)
    }
    match inner(result) {
        Ok(_) => panic!("no error"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn a_failure_says_its_code_and_its_message() {
    let failure = Failure::new(FailureCode::NotThere, "the list has no element 4");
    assert_eq!(failure.to_string(), "not_there: the list has no element 4");
    assert_eq!(failure.code.to_string(), "not_there");
    // A code of a host is written as the host named it.
    let late = Failure::new(FailureCode::named("late"), "the answer came after its time");
    assert_eq!(late.to_string(), "late: the answer came after its time");
    // A failure lies behind a pointer where it is handed back, and is an error there
    // too.
    assert_eq!(
        handed_on(Err::<(), _>(late)),
        "late: the answer came after its time"
    );
}

#[test]
fn a_finding_says_where_it_stands_and_what_it_says_in_one_line() {
    let found = read_text("let = 2\n");
    let [only] = found.as_slice() else {
        panic!("{found:#?}");
    };
    assert_eq!(only.start.to_string(), "1:5");
    assert_eq!(only.level.to_string(), "error");
    assert_eq!(only.code.to_string(), "syntax");
    assert_eq!(
        only.to_string(),
        "1:5: error syntax: `=` where a name was expected"
    );
}

#[test]
fn a_text_that_is_no_pattern_says_why_and_at_which_byte() {
    let error = Pattern::new("ab)").expect_err("no pattern");
    assert_eq!(error.to_string(), "this `)` closes no `(` (at byte 2)");
    assert_eq!(
        handed_on(Pattern::new("ab)")),
        "this `)` closes no `(` (at byte 2)"
    );
}

#[test]
fn a_text_that_is_not_laid_out_says_which_of_three_things_it_is() {
    let one = laid_out("let = 2\n").expect_err("an error of the grammar");
    let LayoutError::Refused(errors) = &one else {
        panic!("{one:?}");
    };
    assert_eq!(errors.len(), 1);
    assert_eq!(
        one.to_string(),
        format!("the grammar refuses the text: {}", errors[0])
    );
    let two = laid_out("let = 2\nlet = 3\n").expect_err("two errors of the grammar");
    let LayoutError::Refused(errors) = &two else {
        panic!("{two:?}");
    };
    assert_eq!(errors.len(), 2);
    assert_eq!(
        two.to_string(),
        format!(
            "the grammar refuses the text with 2 errors, the first: {}",
            errors[0]
        )
    );
    // The reader hands over an error with each refusal. A list without one, which a
    // host can make, says no more than that the text is refused.
    assert_eq!(
        LayoutError::Refused(Vec::new()).to_string(),
        "the grammar refuses the text"
    );
    assert_eq!(
        LayoutError::TooLong.to_string(),
        "the layout of the text is over the limit of 1048576 bytes"
    );
    assert_eq!(
        handed_on(Err::<(), _>(LayoutError::Fault)),
        "what was written anew did not read as the text reads: a fault of cotl"
    );
}

#[test]
fn a_text_that_gives_no_value_says_whether_it_was_read() {
    // Not one value as a file writes one: the sentence of the reader.
    let unread = read_value("[1, 2").expect_err("no value");
    assert!(matches!(unread, ValueError::NotWritten(_)), "{unread:?}");
    for behind in [
        "let b = 2",
        "let p = re\"x\"",
        "fn f() = 1",
        "example 1 gives 1",
        "action a() { }",
    ] {
        let two = read_value(&format!("1\n{behind}")).expect_err(behind);
        assert_eq!(two.to_string(), "this is more than one value", "{behind}");
        assert!(cotl_core::tools::written_value(&format!("1\n{behind}")).is_none());
    }
    for alone in ["1", "1 # one", "1\n# one\n", "\n  1"] {
        let one = read_value(alone).expect(alone);
        assert!(matches!(one, cotl_core::Value::Int(1)), "{alone}");
    }
    let two = read_value("1\nlet b = 2").expect_err("two values");
    assert_eq!(two.to_string(), "this is more than one value");
    // A value that is read and cannot be computed: the failure, as it says itself.
    let failed = read_value("[1, 2][4]").expect_err("a failure");
    let ValueError::Failed(failure) = &failed else {
        panic!("{failed:?}");
    };
    assert_eq!(failure.code, FailureCode::NotThere);
    assert_eq!(failed.to_string(), failure.to_string());
    assert_eq!(handed_on(read_value("[1, 2][4]")), failure.to_string());
}

#[test]
fn a_file_that_is_not_handed_over_is_told_with_the_reason_of_its_host() {
    let source = "use \"lib.cotl\" as lib\nlet a = 1\n";
    let told = |files: &mut Refuses| {
        let found = load("main.cotl", source, &host(), files).expect_err("an error");
        found[0].message.clone()
    };
    // The reason is a text, or what an error of the system says of itself.
    assert_eq!(
        told(&mut Refuses(|path| format!("no file `{path}`").into())),
        "the file `lib.cotl` cannot be used: no file `lib.cotl`"
    );
    assert_eq!(
        told(&mut Refuses(|_| "it is no file".into())),
        "the file `lib.cotl` cannot be used: it is no file"
    );
    let gone = || std::io::Error::new(std::io::ErrorKind::NotFound, "nothing is there");
    assert_eq!(
        told(&mut Refuses(|_| {
            std::io::Error::new(std::io::ErrorKind::NotFound, "nothing is there").into()
        })),
        "the file `lib.cotl` cannot be used: nothing is there"
    );
    let error = UseError::from(gone());
    assert_eq!(error.message(), "nothing is there");
    assert_eq!(error, UseError::new("nothing is there"));
    assert_eq!(handed_on(Err::<(), _>(error)), "nothing is there");
}

#[test]
fn a_run_that_is_not_made_again_says_why_in_a_few_words() {
    let loaded = load(
        "main.cotl",
        "action a() { }\n",
        &host(),
        &mut Refuses(|_| "no file".into()),
    )
    .expect("a file");
    // What was written is not what this crate writes.
    let error = loaded.resume(&Record::default()).expect_err("no run");
    assert_eq!(error.to_string(), error.message());
    assert!(!error.message().is_empty());
    assert_eq!(
        handed_on(loaded.resume(&Record::default())),
        error.message()
    );
}
