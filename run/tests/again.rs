//! A host that is used as a crate, and not through the tool: it runs one script after
//! another in one process, and what a run took of the process is given back when the
//! run has ended; and it is given options that the tool would have refused.

use std::sync::{Mutex, PoisonError};

use cotl_core::Value;
use cotl_run::{Options, run};

/// A process has one run at a time: the signals of the process are that run's, and so
/// is the pipe through which they and the threads of its uses wake it. The tests of
/// this file each begin runs, and are done side by side unless something holds them
/// apart, so each holds this for as long as it goes on. Without it, the two took the
/// signals at the same moment once in a while, each made the pipe, and the run of
/// the one whose pipe was not kept waited for its threads without an end.
static ONE_RUN: Mutex<()> = Mutex::new(());

/// What is assumed is of a run that is worked out. A host that is given it for a run
/// that is done says so and runs nothing: the value would stand for a fact of the
/// machine while the actions are done.
#[test]
fn a_run_that_is_done_assumes_nothing() {
    let _one = ONE_RUN.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = std::env::temp_dir().join(format!("cotl-assume-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder is made");
    let made = folder.join("made");
    let script = folder.join("script.cotl");
    let text = format!(
        "action main() {{\n  if env(\"COTL_NOT_SET\") == \"yes\" {{ file.write \"{}\" text=\"x\" }}\n}}\n",
        made.display()
    );
    std::fs::write(&script, text).expect("the script is written");
    let file = script.to_str().expect("a path of UTF-8");
    let assume = vec![("env".to_owned(), Value::text("yes"))];
    let options = Options {
        assume: assume.clone(),
        ..Options::default()
    };
    assert_eq!(run(options, file, &[]), 2);
    assert!(!made.exists());
    // Worked out, it assumes it, and still does nothing.
    let options = Options {
        assume,
        dry: true,
        ..Options::default()
    };
    assert_eq!(run(options, file, &[]), 0);
    assert!(!made.exists());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn a_process_runs_many_scripts_whose_uses_are_done_by_threads() {
    let _one = ONE_RUN.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = std::env::temp_dir().join(format!("cotl-again-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).expect("the folder is made");
    let script = folder.join("script.cotl");
    // Uses of an action of the file, as many at a time as the place lets, so that
    // each run has as many threads as a host starts. A run that could start none
    // would fail its uses.
    let text = r#"action main() {
  _twice k each k in range(64) parallel 64 as got
  if sum(got) != 4032 { fail "the uses gave another sum" }
}

action _twice(k: int) {
  wait 1ms
  return k * 2
}
"#;
    std::fs::write(&script, text).expect("the script is written");
    let file = script.to_str().expect("a path of UTF-8");
    // The seats of the threads are 64 in all, and a run takes each of them: the
    // next run must find them free again.
    for round in 0..40 {
        let status = run(Options::default(), file, &[]);
        assert_eq!(status, 0, "the run of round {round}");
    }
    let _ = std::fs::remove_dir_all(&folder);
}
