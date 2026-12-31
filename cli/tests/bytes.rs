//! What a script does with bytes: it reads them of a file, a program and its standard
//! input, and writes them to a file, a program and its standard output (RFC 0018, the
//! packs `proc`, `file` and `out`).

use std::fs::File;
use std::path::PathBuf;
use std::process::{Command, Output};

mod common;

use common::Starts;

/// A folder of one test, which is removed when the test ends.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let folder = common::temp_dir().join(format!("cotl-bytes-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("the folder is made");
        Self(folder)
    }

    fn file(&self, name: &str, bytes: impl AsRef<[u8]>) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).expect("the file is written");
        path.to_str().expect("a path of UTF-8").to_owned()
    }

    /// A file with these bytes, for the standard input of a script.
    fn input(&self, bytes: &[u8]) -> File {
        File::open(self.file("input", bytes)).expect("the file is there")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cotl() -> Command {
    common::command(env!("CARGO_BIN_EXE_cotl"))
}

/// Runs a script whose `main` has these steps in the folder of the test, with these bytes
/// as its standard input.
fn run(scratch: &Scratch, steps: &str, input: &[u8]) -> Output {
    let script = scratch.file("script.cotl", format!("action main() {{\n{steps}\n}}\n"));
    cotl()
        .args(["run", &script])
        .current_dir(&scratch.0)
        .ended_reading(scratch.input(input))
}

/// What a script prints that ends well and says nothing on its standard error.
fn prints(scratch: &Scratch, steps: &str, input: &[u8]) -> Vec<u8> {
    let output = run(scratch, steps, input);
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{steps}\n{errors}");
    assert_eq!(errors, "", "{steps}");
    output.stdout
}

#[test]
fn a_file_is_read_as_bytes_whole_and_in_parts() {
    let scratch = Scratch::new("file");
    scratch.file("ten", [0, 1, 2, 3, 4, 5, 6, 7, 0xfe, 0xff]);
    scratch.file("none", "");
    for (asked, hex) in [
        (r#"file.bytes("ten")"#, "0001020304050607feff"),
        (r#"file.bytes("ten", count=2)"#, "0001"),
        (r#"file.bytes("ten", count=0)"#, ""),
        (r#"file.bytes("ten", count=100)"#, "0001020304050607feff"),
        (r#"file.bytes("ten", from=7)"#, "07feff"),
        (r#"file.bytes("ten", from=7, count=2)"#, "07fe"),
        (r#"file.bytes("ten", from=-2)"#, "feff"),
        (r#"file.bytes("ten", from=-2, count=1)"#, "fe"),
        (r#"file.bytes("ten", from=-100, count=1)"#, "00"),
        (r#"file.bytes("ten", from=10)"#, ""),
        (r#"file.bytes("ten", from=9223372036854775807)"#, ""),
        (r#"file.bytes("none")"#, ""),
        (r#"file.bytes("none", from=-1)"#, ""),
        // What is no regular file is read to its end, from its beginning alone.
        (r#"file.bytes("/dev/null")"#, ""),
        (r#"file.bytes("/dev/zero", count=3)"#, "000000"),
    ] {
        let printed = prints(&scratch, &format!("  out.print hex.encode({asked})"), b"");
        assert_eq!(
            String::from_utf8_lossy(&printed),
            format!("{hex}\n"),
            "{asked}"
        );
    }
    for (asked, code) in [
        (r#"file.bytes("gone")"#, "not_there"),
        (r#"file.bytes(".")"#, "not_there"),
        (r#"file.bytes("/dev/null", from=0)"#, "bad_input"),
        (r#"file.bytes("ten", count=len("a") - 2)"#, "bad_arguments"),
    ] {
        let output = run(&scratch, &format!("  out.print hex.encode({asked})"), b"");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{asked}: {errors}");
        assert!(errors.contains(&format!(" {code}: ")), "{asked}: {errors}");
    }
}

/// The limit is of what is read, and not of the file.
#[test]
fn a_part_of_a_file_over_the_limit_is_read() {
    let scratch = Scratch::new("large");
    let most = 64 << 20;
    // It takes no room: what was never written is read as zeros.
    let file = File::create(scratch.0.join("large")).expect("the file is made");
    file.set_len(most + 1).expect("the file is as long");
    drop(file);
    for (asked, len) in [
        (r#"file.bytes("large", from=-4)"#, 4),
        (r#"file.bytes("large", from=1)"#, most),
        (r#"file.bytes("large", count=67108864)"#, most),
    ] {
        let printed = prints(&scratch, &format!("  out.print len({asked})"), b"");
        assert_eq!(
            String::from_utf8_lossy(&printed),
            format!("{len}\n"),
            "{asked}"
        );
    }
    for asked in [
        r#"file.bytes("large")"#,
        r#"file.bytes("large", count=67108865)"#,
    ] {
        let output = run(&scratch, &format!("  out.print len({asked})"), b"");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert!(
            errors.contains(" limit: large holds more than bytes may be here, 67108864: `count`"),
            "{asked}: {errors}"
        );
    }
}

/// The two hashes of a file say what those of its bytes say, for each part and each key.
#[test]
fn a_file_is_hashed_and_signed_whole_and_in_parts() {
    let scratch = Scratch::new("signed");
    let ten = [0, 1, 2, 3, 4, 5, 6, 7, 0xfe, 0xff];
    scratch.file("ten", ten);
    scratch.file("none", b"");
    // It is read in more than one piece.
    scratch.file("long", ten.repeat(20_000));
    let parts = [
        "",
        ", count=2",
        ", count=0",
        ", count=100",
        ", from=7",
        ", from=7, count=2",
        ", from=-2",
        ", from=-2, count=1",
        ", from=-100, count=1",
        ", from=10",
        ", from=9223372036854775807",
        ", count=65536",
        ", from=1, count=65537",
        ", from=-100000",
    ];
    let mut steps = String::from("  let long = join([x\"0b\" for i in range(65)], x\"\")\n");
    for file in ["ten", "none", "long"] {
        for part in parts {
            steps += &format!(
                r#"  if file.sha256("{file}"{part}) != hex.encode(hash.sha256(file.bytes("{file}"{part}))) {{ out.print "sha256 {file}{part}" }}
  for key in [x"", x"01", slice(long, 1), long] {{
    let is = file.hmac_sha256("{file}", key=key{part})
    if not hash.same(is, hash.hmac_sha256(file.bytes("{file}"{part}), key=key)) {{ out.print "hmac {file}{part}" }}
  }}
"#
            );
        }
    }
    assert_eq!(String::from_utf8_lossy(&prints(&scratch, &steps, b"")), "");
    // What no function here worked out: `openssl dgst -sha256 -hmac key` of the ten bytes.
    let known = r#"  out.print hex.encode(file.hmac_sha256("ten", key=utf8.encode("key")))"#;
    assert_eq!(
        String::from_utf8_lossy(&prints(&scratch, known, b"")),
        "8762866d9a2d23dc2b8fea1ae4516f3743b9441c73509658335d2260bd0ae42d\n"
    );
    for (asked, code) in [
        (r#""gone""#, "not_there"),
        (r#""""#, "not_there"),
        (r#"".""#, "not_there"),
        (r#""/dev/null", from=0"#, "bad_input"),
        (r#""ten", count=len("a") - 2"#, "bad_arguments"),
    ] {
        for (fact, key) in [
            ("file.sha256", ""),
            ("file.hmac_sha256", r#", key=x"5ec2e7""#),
        ] {
            let output = run(
                &scratch,
                &format!("  out.print kind({fact}({asked}{key}))"),
                b"",
            );
            let errors = String::from_utf8_lossy(&output.stderr);
            assert_eq!(output.status.code(), Some(1), "{fact}({asked}): {errors}");
            assert!(errors.contains(&format!(" {code}: ")), "{asked}: {errors}");
            assert!(!errors.contains("5ec2e7"), "{errors}");
        }
    }
}

/// A part that is signed may be longer than a value may be, in a file that is longer than 32
/// bits count.
#[test]
fn more_is_signed_than_a_value_may_hold() {
    let scratch = Scratch::new("signs-large");
    let file = File::create(scratch.0.join("large")).expect("the file is made");
    // It takes no room: what was never written is read as zeros.
    file.set_len(5 << 30).expect("the file is as long");
    drop(file);
    // Seven bytes more than a value may hold, behind the first 4 GiB and before the end.
    let most = 64 << 20;
    let steps = format!(
        r#"  out.print hex.encode(file.hmac_sha256("large", key=x"01", from={}, count={}))
  out.print file.sha256("large", from=-4)"#,
        5 * (1i64 << 30) - 2 * most,
        most + 7
    );
    let printed = prints(&scratch, &steps, b"");
    assert_eq!(
        String::from_utf8_lossy(&printed),
        "4884400d55aa12f981e487091e2009c2cd010938d9d054354ad5fb2bf497d3a6\ndf3f619804a92fdb4057192dc43dd748ea778adc52bc498ce80524c014b81119\n"
    );
}

/// The warning on a signature that is compared names the one that is there.
#[test]
fn a_signature_of_a_file_that_is_compared_is_told() {
    let scratch = Scratch::new("compared");
    for (of, warns) in [
        ("hmac_sha256(\"ten\", key=x\"01\")", true),
        ("bytes(\"ten\")", false),
    ] {
        let steps = format!("  if file.{of} == x\"00\" {{ out.print \"the same\" }}");
        let script = scratch.file("script.cotl", format!("action main() {{\n{steps}\n}}\n"));
        let checked = cotl().args(["check", &script]).ended();
        let said = String::from_utf8_lossy(&checked.stdout).into_owned();
        let named =
            "warning compared_signature: a signature of `file.hmac_sha256` is compared with `==`";
        assert_eq!(said.contains(named), warns, "{said}");
    }
}

#[test]
fn bytes_are_written_as_they_are() {
    let scratch = Scratch::new("write");
    let printed = prints(
        &scratch,
        r#"  file.write "a" text=x"00 ff"
  file.write "a" text=x"0a" append=true
  file.write "a" text="b" append=true
  proc.run ["cat"] input=file.bytes("a") to="b"
  proc.start ["cat"] input_open=true to="c" as p
  proc.write p text=x"fe"
  proc.write p text="d" close=true
  proc.wait p
  out.write file.bytes("a")
  out.write file.bytes("b")
  out.write x""
  out.write file.bytes("c")"#,
        b"",
    );
    assert_eq!(printed, b"\x00\xff\nb\x00\xff\nb\xfed");
    // It takes bytes alone, and `out.print` takes none.
    for (step, word) in [
        (r#"out.write "a""#, "out.write"),
        (r#"out.print file.bytes("a")"#, "out.write"),
    ] {
        let output = run(&scratch, &format!("  {step}"), b"");
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_ne!(output.status.code(), Some(0), "{step}");
        assert!(output.stdout.is_empty(), "{step}");
        assert!(errors.contains(word), "{step}: {errors}");
    }
}

#[test]
fn what_a_program_writes_is_had_as_bytes() {
    let scratch = Scratch::new("proc");
    let printed = prints(
        &scratch,
        r#"  proc.bytes ["printf", "\\377\\000\\n"] as a
  out.write a
  proc.bytes ["cat"] input=x"01 02" pipe=[["cat"]] as b
  out.write b
  proc.bytes ["true"] as c
  out.print len(c)
  proc.bytes ["sh", "-c", "printf '\\376'; printf '\\375e' >&2; exit 3"] errors="keep" as d else {
    out.print failed.code
    out.print hex.encode(failed.result.output)
    out.print failed.result.errors
    out.print failed.result.exit_status
  }"#,
        b"",
    );
    let after = "exit\nfe\n\u{fffd}e\n3\n";
    assert_eq!(
        printed,
        [b"\xff\x00\n\x01\x020\n", after.as_bytes()].concat()
    );
    // More than bytes may be ends the program, and the run: no `else` takes a limit.
    let output = run(
        &scratch,
        r#"  proc.bytes ["cat", "/dev/zero"] as a else {
    out.print f"{failed.code} {len(failed.result.output)}"
  }"#,
        b"",
    );
    let why = String::from_utf8_lossy(&output.stderr);
    assert_eq!((output.stdout.len(), output.status.code()), (0, Some(1)));
    assert!(why.contains("limit: "), "{why}");
    assert!(why.contains("67108864"), "{why}");
}

/// The input is read once, and a script has it both as a text and as bytes.
#[test]
fn the_standard_input_is_had_as_bytes() {
    let scratch = Scratch::new("input");
    for (steps, input, printed) in [
        (
            "  out.write script.bytes",
            &b"\xff\x00\n"[..],
            &b"\xff\x00\n"[..],
        ),
        (
            "  out.write script.bytes\n  out.print script.input",
            b"a\n",
            b"a\na\n\n",
        ),
        // The input is the script's, and no program of it takes it first.
        (
            "  proc.run [\"cat\"]\n  out.write x\"2e\"\n  out.write script.bytes",
            b"a\n",
            b".a\n",
        ),
        (
            "  out.print script.input\n  out.write script.bytes",
            b"a\n",
            b"a\n\na\n",
        ),
        (
            "  out.print script.input ?? \"no text\"\n  out.write script.bytes\n  out.print script.input ?? \"none\"",
            b"\xff",
            b"no text\n\xffnone\n",
        ),
        (
            "  for line in script.lines {\n    out.print line\n    break\n  }\n  out.write script.bytes\n  for line in script.lines { out.print line }",
            b"a\nb\xff\nc",
            b"a\nb\xff\nc",
        ),
        // A program that is started is given none of what the script reads.
        ("  proc.run [\"cat\"]\n  out.write script.bytes", b"a", b"a"),
    ] {
        assert_eq!(prints(&scratch, steps, input), printed, "{steps}");
    }
    let output = run(
        &scratch,
        "  out.print script.input\n  out.write script.bytes",
        b"\xff",
    );
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(
        errors.contains(" bad_input: the standard input is not UTF-8"),
        "{errors}"
    );
}

/// A word of a command line is no bytes: `main` with such a parameter is an error of the
/// file, and another action is told of and not begun.
#[test]
fn no_entry_takes_bytes_from_a_word() {
    let scratch = Scratch::new("entry");
    let told = |text: &str, words: &[&str]| {
        let script = scratch.file("entry.cotl", text);
        let checked = cotl().args(["check", &script]).ended();
        let ran = cotl().args(["run", &script]).args(words).ended();
        [checked, ran].map(|output| {
            let printed = [output.stdout, output.stderr].concat();
            (
                output.status.code(),
                String::from_utf8_lossy(&printed).into_owned(),
            )
        })
    };
    let [(checked, says), (ran, why)] = told(
        "action main(key: bytes) {\n  out.print len(key)\n}\n",
        &["ff"],
    );
    assert_eq!((checked, ran), (Some(1), Some(2)), "{says}{why}");
    for told in [&says, &why] {
        assert!(told.contains("1:13: error unfit_head: "), "{told}");
        assert!(told.contains("file.bytes(key)"), "{told}");
    }
    let two = "action digest(key: bytes) {\n  return len(key)\n}\n\
               action hello(name) {\n  out.print name\n}\n";
    let [(checked, says), (ran, why)] = told(two, &["digest", "ff"]);
    assert_eq!((checked, ran), (Some(0), Some(2)), "{says}{why}");
    assert!(says.contains("1:15: warning unfit_head: "), "{says}");
    assert!(why.contains("`key` is of type `bytes`"), "{why}");
    let [_, (ran, printed)] = told(two, &["hello", "a"]);
    assert_eq!((ran, printed.as_str()), (Some(0), "a\n"));
}

/// A recording holds the bytes that were read, and a replay gives them again.
#[test]
fn bytes_are_played_again_from_a_recording() {
    let scratch = Scratch::new("record");
    let data = scratch.file("data", b"\xffa");
    let script = |more: &str| {
        let text = format!(
            "action main() {{\n  let a = file.bytes(\"{data}\", from=0)\n  \
               proc.bytes [\"printf\", \"\\\\376\"] as b\n{more}  \
               file.write \"{data}.out\" text=a + b\n  out.write a + b + script.bytes\n}}\n"
        );
        scratch.file("script.cotl", text)
    };
    let tape = scratch.0.join("tape");
    let tape = tape.to_str().expect("a path of UTF-8");
    let ran = cotl()
        .args(["run", "--record", tape, &script("")])
        .ended_reading(scratch.input(b"\x00z"));
    assert_eq!(ran.stdout, b"\xffa\xfe\x00z");
    std::fs::remove_file(&data).expect("the file is removed");
    std::fs::remove_file(format!("{data}.out")).expect("the script wrote it");
    // Also with a line that writes bytes put in: what is printed is the script's own. And with
    // one that asks for the input earlier than the run did, which no step changes.
    for (more, first) in [
        ("", &b""[..]),
        ("  out.write x\"2e\"\n", b"."),
        ("  out.print len(script.bytes)\n", b"2\n"),
    ] {
        let played = cotl()
            .args(["run", "--replay", tape, &script(more)])
            .ended();
        let errors = String::from_utf8_lossy(&played.stderr);
        assert_eq!(played.status.code(), Some(0), "{errors}");
        assert_eq!(
            played.stdout,
            [first, b"\xffa\xfe\x00z"].concat(),
            "{errors}"
        );
        assert!(!std::path::Path::new(&format!("{data}.out")).exists());
    }
}
