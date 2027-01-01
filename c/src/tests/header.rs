//! `cotl.h` is written by hand. What it says of each function is held to the code here.

use std::collections::BTreeMap;

const HEADER: &str = include_str!("../../include/cotl.h");

const SOURCES: [&str; 8] = [
    include_str!("../lib.rs"),
    include_str!("../file.rs"),
    include_str!("../host.rs"),
    include_str!("../json.rs"),
    include_str!("../rules.rs"),
    include_str!("../run.rs"),
    include_str!("../stop.rs"),
    include_str!("../value.rs"),
];

/// A type as both languages have it: `const` and the stars behind a name.
fn of_c(written: &str) -> String {
    let written = written.trim();
    let stars = written.matches('*').count();
    let is_const = written.starts_with("const ");
    let name = written
        .trim_start_matches("const ")
        .split([' ', '*'])
        .next();
    let name = match name.expect("a name") {
        "int" => "c_int",
        "char" => "c_char",
        "void" if stars > 0 => "c_void",
        "size_t" => "usize",
        "uint8_t" => "u8",
        "uint32_t" => "u32",
        "int32_t" => "i32",
        "uint64_t" => "u64",
        "int64_t" => "i64",
        other => other,
    };
    let mut is = String::new();
    for star in 0..stars {
        // `const char **` is a place for a pointer to what does not change.
        is.push_str(if is_const && star + 1 == stars {
            "*const "
        } else {
            "*mut "
        });
    }
    is + name
}

fn of_rust(written: &str) -> String {
    let written = written.trim().replace("std::ffi::", "");
    let option = written.strip_prefix("Option<");
    option.map_or(written.clone(), |of| of.trim_end_matches('>').to_owned())
}

/// The functions of the header: what each gives, and what it takes.
fn in_header() -> BTreeMap<String, Vec<String>> {
    let mut text = String::new();
    // Comments say nothing of a type.
    for (at, part) in HEADER.split("/*").enumerate() {
        text.push_str(if at == 0 {
            part
        } else {
            part.split_once("*/").expect("an end").1
        });
    }
    let declared = text.split("COTL_API ").skip(1).filter_map(|rest| {
        let (head, rest) = rest.split_once('(')?;
        let (gives, name) = head.rsplit_once(['*', ' '])?;
        let pointer = if head.contains('*') { "*" } else { "" };
        let args = rest.split_once(')')?.0.replace('\n', " ");
        let mut all = vec![of_c(&format!("{gives}{pointer}"))];
        for arg in args.split(',').map(str::trim).filter(|arg| *arg != "void") {
            let end = arg.rfind(['*', ' ']).expect("a type and a name") + 1;
            all.push(of_c(&arg[..end]));
        }
        name.starts_with("cotl_").then(|| (name.to_owned(), all))
    });
    declared.collect()
}

fn in_code() -> BTreeMap<String, Vec<String>> {
    let mut all = BTreeMap::new();
    for source in SOURCES {
        for rest in source.split("#[unsafe(no_mangle)]\npub ").skip(1) {
            let rest = rest
                .trim_start_matches("unsafe ")
                .trim_start_matches("extern \"C\" fn ");
            let (name, rest) = rest.split_once('(').expect("arguments");
            let (args, rest) = rest.split_once(") -> ").expect("what it gives");
            let mut types = vec![of_rust(rest.split_once(" {").expect("a body").0)];
            for arg in args.split(',').map(str::trim).filter(|arg| !arg.is_empty()) {
                types.push(of_rust(arg.split_once(':').expect("a type").1));
            }
            all.insert(name.to_owned(), types);
        }
    }
    all
}

#[test]
fn the_header_says_what_the_code_has() {
    let (header, code) = (in_header(), in_code());
    assert!(code.len() > 40, "{}", code.len());
    for (name, types) in &code {
        assert_eq!(header.get(name), Some(types), "{name}");
    }
    let only: Vec<_> = header
        .keys()
        .filter(|name| !code.contains_key(*name))
        .collect();
    assert_eq!(only, [""; 0], "the code has none of these");
}

#[test]
fn the_header_says_the_version_and_the_numbers() {
    let number = |name: &str| {
        let line = HEADER.lines().find_map(|line| {
            let rest = line
                .trim_start()
                .trim_start_matches("#define ")
                .strip_prefix(name)?;
            let rest = rest.trim_start_matches([' ', '=']);
            let end = rest
                .find(|c: char| !c.is_ascii_digit())
                .unwrap_or(rest.len());
            rest[..end].parse::<i32>().ok()
        });
        line.unwrap_or_else(|| panic!("no {name}"))
    };
    let version = ["MAJOR", "MINOR", "PATCH"].map(|part| number(&format!("COTL_VERSION_{part}")));
    let of_crate = env!("CARGO_PKG_VERSION")
        .split('-')
        .next()
        .expect("a version");
    let of_crate: Vec<i32> = of_crate
        .split('.')
        .map(|part| part.parse().unwrap())
        .collect();
    assert_eq!(version.to_vec(), of_crate);
    use crate::entry::is;
    let numbers = [
        ("COTL_DONE", is::DONE),
        ("COTL_FAILED", is::FAILED),
        ("COTL_FINDINGS", is::FINDINGS),
        ("COTL_MISUSE", is::MISUSE),
        ("COTL_FAULT", is::FAULT),
        ("COTL_LATER", is::LATER),
        ("COTL_STOPPED", is::STOPPED),
        ("COTL_NEEDS_CALL", is::NEEDS_CALL),
        ("COTL_NEEDS_WAIT", is::NEEDS_WAIT),
        ("COTL_NEEDS_UNTIL", is::NEEDS_UNTIL),
        ("COTL_NEEDS_NEXT", is::NEEDS_NEXT),
        ("COTL_NEEDS_CLOSE", is::NEEDS_CLOSE),
        ("COTL_NEEDS_ANSWERS", is::NEEDS_ANSWERS),
        ("COTL_NOTHING", is::NOTHING),
        ("COTL_GAVE", is::GAVE),
        ("COTL_GO", is::GO),
        ("COTL_AT_LIMIT", is::AT_LIMIT),
        ("COTL_ENDED", is::ENDED),
    ];
    for (name, value) in numbers {
        assert_eq!(number(&format!("{name} ")), value, "{name}");
    }
}
