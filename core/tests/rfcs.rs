//! The RFCs as tests: every block of cotl in the specifications is read, and so is
//! every value of their tables of test vectors. So the specification and the
//! implementation cannot part unseen.

use cotl_core::tools::FUNCTIONS;
use cotl_core::{
    Ahead, Code, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Pack, Place, Time,
    UseError, Used, Value, check, load, read_text,
};

const RFC_0017: &str = include_str!("../../docs/en/rfcs/0017-a-language-for-rules-and-steps.md");
const RFC_0018: &str =
    include_str!("../../docs/en/rfcs/0018-cotl-run-a-host-for-everyday-scripts.md");
const RFC_0019: &str = include_str!("../../docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md");
const RFC_0021: &str = include_str!("../../docs/en/rfcs/0021-cotl-fmt-one-layout-for-a-file.md");

/// The blocks of a page that are fenced as `text`, each with the line on which it begins.
fn blocks(page: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (at, line) in page.lines().enumerate() {
        match &mut open {
            None if line == "```text" => open = Some((at + 2, String::new())),
            None => {}
            Some(_) if line == "```" => blocks.extend(open.take()),
            Some((_, text)) => {
                text.push_str(line);
                text.push('\n');
            }
        }
    }
    blocks
}

/// Whether a block is a file of cotl: its first line that is no comment begins an item.
fn is_cotl(block: &str) -> bool {
    let first = block
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    let Some(first) = first else { return false };
    let word = first
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .next()
        .unwrap_or("");
    // The grammar itself is written in such a block, with `=` after each of its names.
    let is_grammar = first.split_whitespace().nth(1) == Some("=");
    matches!(
        word,
        "place" | "use" | "let" | "fn" | "keep" | "action" | "on" | "example" | "record"
    ) && !is_grammar
}

fn errors(source: &str) -> Vec<Finding> {
    read_text(source)
        .into_iter()
        .filter(Finding::is_error)
        .collect()
}

fn read_blocks(name: &str, page: &str) -> usize {
    let mut read = 0;
    for (line, block) in blocks(page) {
        if !is_cotl(&block) {
            continue;
        }
        let errors = errors(&block);
        assert!(
            errors.is_empty(),
            "{name}, the block at line {line}: {errors:#?}\n{block}"
        );
        read += 1;
    }
    read
}

#[test]
fn every_block_of_cotl_in_rfc_0017_is_read() {
    // The number is written down, so that a block that is passed over is seen.
    assert_eq!(read_blocks("RFC 0017", RFC_0017), 21);
}

#[test]
fn every_block_of_cotl_in_rfc_0018_is_read() {
    assert_eq!(read_blocks("RFC 0018", RFC_0018), 14);
}

/// A page shows the language as `cotl fmt` lays it out (RFC 0021): each block that is
/// a file of cotl is in the layout, so that what is read on a page is what the tool
/// writes.
#[test]
fn every_block_of_cotl_in_the_rfcs_is_in_the_layout() {
    let mut held = 0;
    for (name, page) in [
        ("RFC 0017", RFC_0017),
        ("RFC 0018", RFC_0018),
        ("RFC 0019", RFC_0019),
    ] {
        for (line, block) in blocks(page) {
            if !is_cotl(&block) {
                continue;
            }
            assert_eq!(
                cotl_core::laid_out(&block).as_deref(),
                Ok(&*block),
                "{name}, the block at line {line}"
            );
            held += 1;
        }
    }
    assert_eq!(held, 21 + 14 + 5);
}

/// The vectors of RFC 0021: each row of its table is a text of one line with its
/// layout, and its proposal and its quick start have texts of several lines. Each is
/// laid out by the build that checks itself.
#[test]
fn the_vectors_of_rfc_0021_are_laid_out_as_the_page_has_them() {
    let laid_out = |text: &str| cotl_core::tools::laid_out_checked(text);
    let section = RFC_0021.split("### Examples and test vectors").nth(1);
    let section = section.and_then(|rest| rest.split("\n### ").next());
    let rows = section.expect("the section of the vectors").lines();
    let mut held = 0;
    for row in rows.filter(|line| line.starts_with("| `")) {
        // A cell is written between two backticks, and no text of the table has one.
        let cells: Vec<&str> = row.split('`').collect();
        let [_, written, _, layout, _] = cells[..] else {
            panic!("a row has two texts: {row}");
        };
        let (written, layout) = (format!("{written}\n"), format!("{layout}\n"));
        assert_eq!(laid_out(&written).as_deref(), Ok(&*layout), "{row}");
        held += 1;
    }
    assert_eq!(held, 18);

    let blocks = blocks(RFC_0021);
    let block = |at: usize| &*blocks[at].1;
    // The proposal: a file that is written carelessly, and its layout.
    assert_eq!(laid_out(block(0)).as_deref(), Ok(block(1)));
    // The quick start: the text that its command prints, and what the tool prints.
    let quick = "action main( n:int=1 ) {\nout.print n+1   # one more\n}\n";
    assert!(RFC_0021.contains(&quick.replace('\n', "\\n")));
    assert_eq!(laid_out(quick).as_deref(), Ok(block(2)));
    // An element over several lines, and a block that is opened on a line that goes on,
    // as the specification shows them.
    for (at, begins) in [(4, "let wide = [\n"), (5, "on command when")] {
        assert!(block(at).starts_with(begins), "{}", block(at));
        assert_eq!(laid_out(block(at)).as_deref(), Ok(block(at)));
    }
    // A file with text blocks, as the page shows it and with each of its lines further in.
    let mut with_blocks = blocks
        .iter()
        .filter(|(_, block)| block.contains("\"\"\"\n"));
    let (Some((_, file)), None) = (with_blocks.next(), with_blocks.next()) else {
        panic!("one file with text blocks");
    };
    assert_eq!(laid_out(file).as_deref(), Ok(&**file));
    assert_eq!(
        laid_out(&file.replace('\n', "\n    ")).as_deref(),
        Ok(&**file)
    );
}

/// The names that the blocks use, of cotty and of `cotl run`, as one pack. It stands in
/// for the packs of those hosts until they give theirs as data: it has their names, and
/// of most actions not their parameters.
const STAND_IN: &str = include_str!("standin.json");

/// A place of a level that mounts the stand-in and keeps.
fn place(level: u8) -> Host {
    let place = format!(
        "{{\"place\": \"rfc\", \"level\": {level}, \"packs\": [\"standin\"], \"keeps\": true, \"units\": 1000000, \"calls\": 1000}}"
    );
    let pack = Pack::from_json(STAND_IN).expect("the stand-in pack");
    Host::new(Place::from_json(&place).expect("the place"), vec![pack]).expect("the host")
}

/// Every block finds its names: those of cotty at level 2, as its places are, and the
/// scripts at level 3. Nothing is found in them, no warning either.
#[test]
fn every_block_of_cotl_finds_its_names_at_its_level() {
    let (cotty, scripts) = (place(2), place(3));
    let mut counts = [0, 0];
    for (name, page) in [("RFC 0017", RFC_0017), ("RFC 0018", RFC_0018)] {
        for (line, block) in blocks(page) {
            if !is_cotl(&block) {
                continue;
            }
            // A script says so in its first line, and RFC 0018 has nothing else.
            let script = name == "RFC 0018"
                || block
                    .lines()
                    .next()
                    .is_some_and(|first| first.contains("level 3"));
            let found = check(&block, if script { &scripts } else { &cotty });
            assert!(
                found.is_empty(),
                "{name}, the block at line {line}: {found:#?}\n{block}"
            );
            counts[usize::from(script)] += 1;
        }
    }
    assert_eq!(counts, [19, 16]);
}

/// A script of the RFCs that has a `while` is refused where a place of cotty would read it:
/// such a loop is no part of level 2, and a `for` over a stream is.
#[test]
fn the_scripts_of_the_rfcs_are_of_level_3() {
    let cotty = place(2);
    let mut refused = 0;
    for (_, block) in blocks(RFC_0018) {
        if is_cotl(&block)
            && check(&block, &cotty)
                .iter()
                .any(|finding| finding.code == Code::NotHere || finding.code == Code::Cycle)
        {
            refused += 1;
        }
    }
    assert!(refused >= 1, "{refused}");
}

/// The blocks with a word taken away, written twice or put elsewhere, at a place of each
/// level: the reader ends, and every finding lies inside the text.
#[test]
fn no_text_that_is_made_of_the_blocks_makes_the_reader_fail() {
    let places = [place(1), place(2), place(3)];
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut next = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % below as u64) as usize
    };
    let mut read = 0;
    for page in [RFC_0017, RFC_0018] {
        for (_, block) in blocks(page) {
            if !is_cotl(&block) {
                continue;
            }
            let words: Vec<&str> = block.split_inclusive([' ', '\n']).collect();
            for _ in 0..200 {
                let mut changed = words.clone();
                let (one, other) = (next(changed.len()), next(changed.len()));
                match next(3) {
                    0 => drop(changed.remove(one)),
                    1 => changed.insert(one, words[other]),
                    _ => changed.swap(one, other),
                }
                let source = changed.concat();
                for place in &places {
                    for finding in check(&source, place) {
                        let (start, end) = finding.bytes;
                        assert!(
                            start <= end && end as usize <= source.len(),
                            "{finding:#?}\n{source}"
                        );
                    }
                    read += 1;
                }
            }
        }
    }
    assert_eq!(read, 35 * 200 * 3);
}

/// The values of the table of test vectors of RFC 0017: the first cell of each row.
/// A `|` in a cell stands behind a backslash there, which is no part of the value.
fn vectors() -> Vec<String> {
    let start = RFC_0017
        .find("### Examples and test vectors")
        .expect("the section of the test vectors");
    let table = RFC_0017[start..]
        .lines()
        .skip_while(|line| !line.starts_with("| Value |"))
        .skip(2);
    table
        .take_while(|line| line.starts_with('|'))
        .map(|line| {
            let cell = line.strip_prefix("| `").expect("a value in code ticks");
            cell[..cell.find("` | ").expect("the end of the first cell")].replace("\\|", "|")
        })
        .collect()
}

#[test]
fn every_value_of_the_test_vectors_is_read() {
    let vectors = vectors();
    assert_eq!(vectors.len(), 193);
    for value in &vectors {
        let source = format!("let it = {value}\n");
        let errors = errors(&source);
        // The rows that are an error of the grammar, each with the text that its fix
        // gives, or with none.
        let fixed = match value.as_str() {
            "program == \"nvim\" && zoomed" => Some("let it = program == \"nvim\" and zoomed\n"),
            "cwd starts\"/srv/\"" => Some("let it = cwd starts \"/srv/\"\n"),
            "cwd matches r\"^/srv/\"" => None,
            "{w: len(w) for w in job}" => Some("let it = {(w): len(w) for w in job}\n"),
            _ => {
                assert!(errors.is_empty(), "{value}: {errors:#?}");
                continue;
            }
        };
        assert_eq!(errors.len(), 1, "{value}: {errors:#?}");
        assert_eq!(errors[0].code, Code::Syntax);
        assert_eq!(errors[0].fixed(&source).as_deref(), fixed);
        if fixed.is_none() {
            assert!(
                errors[0]
                    .hint
                    .as_deref()
                    .is_some_and(|hint| hint.contains("re\"…\""))
            );
        }
    }
}

#[test]
fn the_warning_of_the_vectors_that_the_grammar_gives() {
    let findings = read_text("let it = join(job, '\\n')\n");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].code, Code::RawEscape);
    assert!(!findings[0].is_error());
    assert_eq!((findings[0].start.line, findings[0].start.column), (1, 20));
    assert_eq!((findings[0].end.line, findings[0].end.column), (1, 24));
    let findings = read_text("let it = 0755\n");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].code, Code::LeadingZero);
    assert!(!findings[0].is_error());
    assert_eq!((findings[0].start.line, findings[0].start.column), (1, 10));
    assert_eq!((findings[0].end.line, findings[0].end.column), (1, 14));
}

/// cotty's place `condition`, as the table of test vectors has it: a place of level 1
/// that mounts the facts of the session and the time now, beside a pack of the
/// environment that it does not mount.
fn condition() -> Host {
    let cotty = r#"{"pack": "cotty", "facts": [
        {"name": "cwd", "type": {"type": "string"}},
        {"name": "job", "type": {"type": "array", "items": {"type": "string"}}},
        {"name": "var.*", "type": {"type": "string"}},
        {"name": "program", "type": {"type": "string"}},
        {"name": "zoomed", "type": {"type": "boolean"}}]}"#;
    let clock = r#"{"pack": "clock", "facts": [
        {"name": "clock.now", "type": {"type": "string", "format": "date-time"}}]}"#;
    let env = r#"{"pack": "env", "facts": [{"name": "env",
        "type": {"type": ["string", "null"]},
        "params": {"type": "object", "properties": {"name": {"type": "string"}},
            "required": ["name"]}}]}"#;
    let place =
        r#"{"place": "condition", "level": 1, "packs": ["cotty", "clock"], "units": 10000}"#;
    let packs = [cotty, clock, env].map(|pack| Pack::from_json(pack).expect("a pack"));
    Host::new(Place::from_json(place).expect("the place"), packs.into()).expect("the host")
}

/// The facts of the table: `cwd` as `/srv/app/api`, `job` as `zsh` and `nvim`,
/// `var.file` not set, and the time now as `2026-12-08T22:30:00Z`.
struct Session;

impl Facts for Session {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Ok(match name {
            "cwd" => Value::text("/srv/app/api"),
            "job" => Value::list(vec![Value::text("zsh"), Value::text("nvim")]),
            "var.file" => Value::text(""),
            "clock.now" => Value::Time(Time::at(1_796_769_000_000_000).expect("a moment")),
            other => {
                return Err(Failure::new(
                    FailureCode::NotThere,
                    format!("no fact `{other}`"),
                ));
            }
        })
    }
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A host that notes each fact that it is asked for.
struct Asked(Vec<String>);

impl Facts for Asked {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        self.0.push(name.to_owned());
        Ok(Value::text(if name == "var.file" { "main.rs" } else { "" }))
    }
}

/// A variable of a session is one of a family of the pack, `var.*`: a file says which
/// of them it reads before anything runs, and the host is asked for each by the name
/// that the file writes.
#[test]
fn a_host_is_asked_for_a_name_of_a_family_as_the_file_writes_it() {
    let pack = r#"{"pack": "term", "facts": [
        {"name": "var.*", "type": {"type": "string"}},
        {"name": "note.*", "type": {"type": "string"}, "effect": ["reads"],
         "params": {"type": "object", "properties": {"of": {"type": "string"}}, "required": ["of"]}}]}"#;
    let place = r#"{"place": "condition", "level": 1, "packs": ["term"], "units": 10000}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    let host =
        Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host");
    let source =
        "let it = path.ext(var.file) == \"rs\" and not var.in_editor and not note.side(\"a\")\n";
    let loaded = load("family.cotl", source, &host, &mut NoFiles).expect("the file");
    let names = ["var.file", "var.in_editor", "note.side"];
    let reads: Vec<&str> = loaded.facts().collect();
    assert_eq!(reads, names);
    let mut asked = Asked(Vec::new());
    let computed = loaded
        .compute("it", &mut asked, &Ahead(0))
        .expect("the `let`");
    assert!(computed.value.expect("a value").equals(&Value::bool(true)));
    assert_eq!(asked.0, names);
    // The value that was worked out by the reference says the same.
    let mut asked = Asked(Vec::new());
    let computed = loaded
        .compute_by_reference("it", &mut asked, &Ahead(0))
        .expect("the `let`");
    assert!(computed.value.expect("a value").equals(&Value::bool(true)));
    assert_eq!(asked.0, names);
    // What a name of the family does is what the family says, under the name that
    // was written.
    let place = r#"{"place": "run", "level": 3, "packs": ["term"]}"#;
    let host = Host::new(
        Place::from_json(place).expect("the place"),
        host.packs().to_vec(),
    )
    .expect("the host");
    let source = "action look() {\n  return note.side(\"a\") + var.file\n}\n";
    let loaded = load("family.cotl", source, &host, &mut NoFiles).expect("the file");
    let effects = loaded.effects(&host).expect("a list");
    let told: Vec<(&str, Option<&[String]>)> = effects
        .iter()
        .map(|effect| (&*effect.name, effect.effect.as_deref()))
        .collect();
    assert_eq!(told, [("note.side", Some(&["reads".to_owned()][..]))]);
}

/// What a value gives at the place `condition`: the value, the code of its failure, or
/// `None` where the file has an error.
fn given(value: &str) -> Option<Result<Value, String>> {
    let loaded = load(
        "vector.cotl",
        &format!("let it = {value}\n"),
        &condition(),
        &mut NoFiles,
    )
    .ok()?;
    let computed = loaded
        .compute("it", &mut Session, &Ahead(0))
        .expect("the `let` of the row");
    Some(
        computed
            .value
            .map_err(|failure| failure.code.as_str().to_owned()),
    )
}

/// Every row of the table of test vectors gives what its second cell says: a value,
/// which is written there as the language writes it, a failure with its code, or an
/// error of the file.
#[test]
fn every_value_of_the_test_vectors_gives_what_the_table_says() {
    let start = RFC_0017
        .find("### Examples and test vectors")
        .expect("the section of the test vectors");
    let rows = RFC_0017[start..]
        .lines()
        .skip_while(|line| !line.starts_with("| Value |"))
        .skip(2);
    let mut computed = 0;
    for row in rows.take_while(|line| line.starts_with('|')) {
        let row = row.strip_prefix("| `").expect("a value in code ticks");
        let (value, gives) = row.split_once("` | ").expect("the two cells of a row");
        let value = &*value.replace("\\|", "|");
        let gives = gives.trim_end_matches(" |");
        let found = given(value);
        if gives.starts_with("an error") {
            assert!(found.is_none(), "{value} is an error of its file");
        } else if let Some(code) = gives.strip_prefix("fails with `") {
            let code = &code[..code.find('`').expect("the end of the code")];
            let failed = found.and_then(Result::err);
            assert_eq!(failed.as_deref(), Some(code), "{value}");
        } else {
            // The value is written in the cell, in code ticks, as a file writes it.
            let written = gives.strip_prefix('`').expect("a value in code ticks");
            let written = &written[..written.rfind('`').map_or(written.len(), |end| {
                written[..=end]
                    .find("`:")
                    .or_else(|| written[..=end].find("`,"))
                    .unwrap_or(end)
            })];
            let (Some(Ok(found)), Some(Ok(wanted))) = (given(value), given(written)) else {
                panic!("{value} gives {found:?}, and the table says {written}");
            };
            assert!(
                found.equals(&wanted),
                "{value} gives {found:?}, and the table says {written}"
            );
            assert_eq!(found.kind(), wanted.kind(), "{value}");
            computed += 1;
        }
    }
    // The other rows fail or are errors of their file.
    assert_eq!(computed, 143);
}

#[test]
fn every_function_of_the_specification_is_in_the_table() {
    let start = RFC_0017
        .find("#### The language: functions")
        .expect("the section of the functions");
    let table = RFC_0017[start..]
        .lines()
        .skip_while(|line| !line.starts_with("| Function |"))
        .skip(2);
    let mut named = Vec::new();
    for row in table.take_while(|line| line.starts_with('|')) {
        let cell = row
            .trim_start_matches("| ")
            .split(" | ")
            .next()
            .unwrap_or("");
        // A cell holds calls in code ticks, as `split(t, sep?)`.
        for call in cell.split('`').skip(1).step_by(2) {
            if let Some((name, _)) = call.split_once('(') {
                named.push(name.to_owned());
            }
        }
    }
    named.sort();
    named.dedup();
    let mut table: Vec<String> = FUNCTIONS
        .iter()
        .map(|function| function.name.to_owned())
        .collect();
    table.sort();
    assert_eq!(named, table);
}
