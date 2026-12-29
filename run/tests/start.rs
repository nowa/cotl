//! What a start makes of the packs: a file of its own, since the count is one of the whole
//! process.

use cotl_core::ready::made;
use cotl_core::{Host, check};

/// A pack may grow without a script that uses none of the new names paying for it: a start
/// makes a fact or an action where the script names one, and once.
#[test]
fn a_start_makes_only_what_the_script_uses() {
    let checked = |source: &str, host: &Host| {
        assert_eq!(check(source, host), [], "{source}");
        made()
    };
    // As `cotl run` asks for it, for a script that names no place and no pack.
    let host = cotl_run::host_with(None, &[]).expect("the host of every script");
    assert_eq!(checked("", &host), 0);
    assert_eq!(checked("let words = [\"a\", \"b\"]\n", &host), 0);
    let script = "action main() {\n  proc.run [\"true\"]\n  proc.run [\"true\"]\n}\n";
    assert_eq!(checked(script, &host), 1);
    let script = "action main() {\n  proc.run [\"cat\", file.read(\"a\")]\n}\n";
    assert_eq!(checked(script, &host), 2);
    // Another host of the process, and one that another thread has, take the same.
    let again = std::thread::spawn(move || checked(script, &host) + made());
    assert_eq!(again.join().expect("it ends"), 4);
    assert_eq!(checked(script, &cotl_run::host()), 2);
    // What goes through all of them makes all of them, for every host.
    let all: usize = cotl_run::host().names().len();
    let whole = made();
    assert!(whole > all, "{whole} and {all}");
    assert!(!cotl_run::host().described_json().is_empty());
    assert_eq!(made(), whole);
}
