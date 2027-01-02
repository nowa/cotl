//! Text blocks and `f'…'` (RFC 0017, "The language: its text"): what each of them is, where a
//! value of several lines stands in one, what is told of one that is written wrong, and what
//! is counted.

use std::sync::OnceLock;
use std::time::{Duration, Instant};

use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Level, Pack,
    Place, UseError, Used, Value, check_file, laid_out, load, read_text,
};

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A desk whose one fact is a text of several lines, which nothing knows before the run.
struct Lines;

impl Facts for Lines {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        match name {
            "lines" => Ok(Value::text("x\n\ny\n")),
            _ => Err(Failure::new(FailureCode::NotThere, name)),
        }
    }
}

fn place(limits: &str) -> Host {
    let place = format!(r#"{{"place": "run", "level": 3, "packs": ["desk"]{limits}}}"#);
    let pack = r#"{"pack": "desk", "facts": [{"name": "lines", "type": {"type": "string"}}]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(&place).expect("the place"), vec![pack]).expect("the host")
}

/// What the `let` with the name `a` of a file gives, by the engine and by the tree.
fn computed(source: &str, limits: &str) -> Computed {
    let loaded = load("a.cotl", source, &place(limits), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let computed = loaded.compute_checked("a", &mut Lines, &Ahead(0));
    computed.expect("a `let` of the file")
}

fn gives(source: &str) -> String {
    match computed(source, "").value {
        Ok(Value::Text(text)) => text.as_str().to_owned(),
        other => panic!("{source}\n{other:?}"),
    }
}

fn told(source: &str) -> Vec<Finding> {
    check_file("a.cotl", source, &place(""), &mut NoFiles)
}

/// The file as the fixes of its findings make it.
fn fixed(source: &str) -> String {
    let mut text = source.to_owned();
    for finding in told(source).iter().rev() {
        if let Some(fix) = &finding.fix {
            let (start, end) = finding.bytes;
            text.replace_range(start as usize..end as usize, fix);
        }
    }
    text
}

/// Each block beside its value. The ends of its lines in the file are no part of that.
#[test]
fn a_block_is_its_lines_without_its_margin() {
    for (block, value) in [
        ("\"\"\"\n  a\n    b\n  \"\"\"", "a\n  b"),
        // The last quotes may stand to the left of every line.
        ("\"\"\"\n  a\n    b\n\"\"\"", "  a\n    b"),
        ("\"\"\"\n\"\"\"", ""),
        ("\"\"\"\n\n\"\"\"", ""),
        ("\"\"\" \t\n   \n\n  \"\"\"", "\n"),
        // An empty line before the last quotes is the line end at the end of the value.
        ("\"\"\"\n  a\n\n  \"\"\"", "a\n"),
        // A line of white space is an empty one, also where it has less than the margin of it.
        (
            "\"\"\"\n    a\n  \n\t\t\t\t\t\n    b\n    \"\"\"",
            "a\n\n\nb",
        ),
        // White space behind something stays, and so does what stands in from the margin.
        ("\"\"\"\n  a  \n  \tb\t\n  \"\"\"", "a  \n\tb\t"),
        ("\"\"\"\n\ta\n\t b\n\t\"\"\"", "a\n b"),
        // The escapes of double quotes, and the quotes of the text itself.
        (
            "\"\"\"\n  a\\tb\\n\\\\\n  \\u{41}\\\"\"\" \"\"\n  \"\"\"",
            "a\tb\n\\\nA\"\"\" \"\"",
        ),
        (
            "\'\'\'\n  a\\tb\\\n  \"\"\" \'\' \\\n  \'\'\'",
            "a\\tb\\\n\"\"\" \'\' \\",
        ),
        // A backslash at the end of a line: the next one follows without its margin.
        (
            "\"\"\"\n  a\\\n    b\\\\\n  c\\\n  \\\n  d\n  \"\"\"",
            "a  b\\\ncd",
        ),
        ("\"\"\"\n  a\\\n\n  \"\"\"", "a"),
        // Braces are themselves where no `f` stands before the quotes.
        ("\"\"\"\n  {{a} }\n  \"\"\"", "{{a} }"),
        ("f\"\"\"\n  {{{1}}}\n  \"\"\"", "{1}"),
        ("f\'\'\'\n  {{{1}}} \\n\\{2}\n  \'\'\'", "{1} \\n\\2"),
        (
            "f\"\"\"\n  {\"a\"}{f\"{1}\"} {\'\"\"\"\'}\n  {[2][0]}\n  \"\"\"",
            "a1 \"\"\"\n2",
        ),
        // The rest of the value may follow.
        ("\"\"\"\n  a\n  \"\"\" + \"b\"", "ab"),
        (
            "join([\"\"\"\n  a\n  \"\"\", \'\'\'\n    b\n    \'\'\'], \"-\")",
            "a-b",
        ),
        // A character of several bytes, and a carriage return that ends no line.
        ("\"\"\"\n  é\rü\n  \"\"\"", "é\rü"),
    ] {
        let source = format!("let a = {block}\n");
        assert_eq!(gives(&source), value, "{source}");
        // Whichever way the lines of the file end.
        let source = source.replace('\n', "\r\n");
        assert_eq!(gives(&source), value, "{source:?}");
        assert_eq!(told(&source), [], "{source:?}");
    }
}

/// A carriage return ends a line with the line feed behind it, and is a character of its line
/// without one: so at the end of a file as well.
#[test]
fn a_carriage_return_at_the_end_of_a_file_ends_no_line() {
    let messages = |source: &str| -> Vec<(String, u32)> {
        let told = told(source).into_iter();
        told.map(|finding| (finding.message, finding.bytes.0))
            .collect()
    };
    for quotes in ["\"\"\"", "'''", "f\"\"\"", "f'''", "re\"\"\""] {
        for behind in ["", " ", "b", "\r", "\\"] {
            let source = format!("let a = {quotes}{behind}");
            let returned = messages(&format!("{source}\r"));
            // As where any other character stands there.
            assert_eq!(returned, messages(&format!("{source}b")), "{source:?}");
            assert!(!returned.is_empty(), "{source:?}");
        }
    }
}

/// A file may end anywhere, as one that is being written does, and it is told of.
#[test]
fn a_file_that_ends_anywhere_is_read() {
    let whole = "let a = f\"\"\" \n  é{1} \\\n  {{{\"b\"}\\n\n\n    c\"\"\"\"\nlet b = '''\n  x\n '''\nlet c = re\"\"\"a\"\"\"\nlet d = \"\"\"d\"\"\"\n";
    for line_end in ["\n", "\r\n", "\r"] {
        let whole = whole.replace('\n', line_end);
        for (at, _) in whole.char_indices() {
            for end in [
                "", "\r", "\n", "\\", "\\\r", "{", "{\r", "\"\"\"\r", "'''\r",
            ] {
                let source = format!("{}{end}", &whole[..at]);
                for finding in told(&source) {
                    // It stands in the file, between two characters of it.
                    let (start, end) = finding.bytes;
                    let part = source.get(start as usize..end as usize);
                    assert!(part.is_some(), "{source:?}\n{finding:?}");
                }
            }
        }
    }
}

/// What a value of several lines is where its braces stand.
#[test]
fn a_value_of_several_lines_stands_where_its_braces_stand() {
    for (block, value) in [
        (
            "f\"\"\"\n  <a>\n    {lines}\n  </a>\n  \"\"\"",
            "<a>\n  x\n\n  y\n\n</a>",
        ),
        // With its own white space kept, and with that of the margin taken away.
        ("f\"\"\"\n    {\"a\\n  b\"}\n  \"\"\"", "  a\n    b"),
        ("f\"\"\"\n  {lines}\n  \"\"\"", "x\n\ny\n"),
        ("f\"\"\"\n  \t {\"a\\nb\"}\n  \"\"\"", "\t a\n\t b"),
        ("f\'\'\'\n    {\"a\\nb\"}\n  \'\'\'", "  a\n  b"),
        // Behind anything else on its line, a value among it, nothing is added.
        (
            "f\"\"\"\n    - {\"a\\nb\"}\n    {1}{\"a\\nb\"}\n  \"\"\"",
            "  - a\nb\n  1a\nb",
        ),
        ("f\"\"\"\n    {\"\"}{\"a\\nb\"}\n  \"\"\"", "  a\nb"),
        ("f\"\"\"\n    \\t{\"a\\nb\"}\n  \"\"\"", "  \ta\nb"),
        // Nor behind a line end that is written as an escape.
        ("f\"\"\"\n  c\\n  {\"a\\nb\"}\n  \"\"\"", "c\n  a\nb"),
        // A line is that of the value: one that goes on with the line before is no new one.
        ("f\"\"\"\n  <a>\\\n    {\"a\\nb\"}\n  \"\"\"", "<a>  a\nb"),
        ("f\"\"\"\n    \\\n   {\"a\\nb\"}\n  \"\"\"", "   a\n   b"),
        // An empty line within it, and a line end at its end, get no white space.
        (
            "f\"\"\"\n    {\"a\\n\\n\\nb\\n\"}|\n  \"\"\"",
            "  a\n\n\n  b\n|",
        ),
        ("f\"\"\"\n    {\"\\n\"}|\n  \"\"\"", "  \n|"),
        // In a text of one line, and in one that goes over lines, a value is put in as it is.
        ("f\"  {\"a\\nb\"}\"", "  a\nb"),
        ("f\"\n  {\"a\\nb\"}\n  \"", "\n  a\nb\n  "),
    ] {
        let source = format!("let a = {block}\n");
        assert_eq!(gives(&source), value, "{source}");
        assert_eq!(
            gives(
                &source
                    .replace('\n', "\r\n")
                    .replace("f\"\r\n", "f\"\n")
                    .replace("}\r\n  \"\r\n", "}\n  \"\r\n")
            ),
            value,
            "{source}"
        );
    }
}

/// `f'…'` reads values and no escape.
#[test]
fn a_text_with_values_in_single_quotes_takes_its_backslashes_as_they_are() {
    for (text, value) in [
        (r#"f'<a b="{1 + 1}"/>'"#, r#"<a b="2"/>"#),
        (r"f'C:\new\{'a' + 'b'}'", r"C:\new\ab"),
        (r#"f'{{{join(["a", "b"], "\n")}}}'"#, "{a\nb}"),
        ("f''", ""),
        ("f'a\n  {1}'", "a\n  1"),
    ] {
        let source = format!("let a = {text}\n");
        assert_eq!(gives(&source), value, "{source}");
        assert_eq!(told(&source), [], "{source}");
    }
    // One that looks like an escape is told of once, at the first.
    for (text, place) in [
        (r"f'{1}\n'", Some(5)),
        (r"f'a\t b\n'", Some(3)),
        (r"f'\r{1}'", Some(2)),
        (r"f'\nx \d \t_ \n1'", None),
        ("f'''\n  {1}\\n\n  '''", None),
        ("'''\n  \\n\n  '''", None),
        ("'\\n'", Some(0)),
    ] {
        let source = format!("let a = {text}\n");
        let found = told(&source);
        let places: Vec<u32> = found.iter().map(|found| found.bytes.0 - 8).collect();
        assert_eq!(places, place.into_iter().collect::<Vec<_>>(), "{source}");
        for found in found {
            assert_eq!(found.level, Level::Warning);
            assert_eq!(found.code.as_str(), "raw_escape");
            let hint = found.hint.expect("the ways out");
            assert!(hint.contains("double quotes"), "{hint}");
        }
    }
}

/// What is told of a block that is written wrong: one finding for one cause, at its place,
/// and where there is a fix, what it makes of the file holds.
#[test]
fn a_block_that_is_written_wrong_is_told_of_once() {
    const LATE: &str = "a text block begins on the line behind its first quotes";
    const EARLY: &str = "the last quotes of a text block stand on a line of their own";
    const MARGIN: &str = "this line of a text block does not begin with the margin of the block";
    const WHITE: &str = "white space stands behind the backslash that ends a line";
    const FOLDED: &str = "the last line of a text block ends with a backslash";
    const OPEN: &str = "a text block is not closed";
    const BRACES: &str = "a value in the braces of a text block ends on its line";
    for (source, wanted, made) in [
        // On one line it is the text of one line that it was meant as.
        (
            "let a = \"\"\"x\"\"\"\n",
            (1, 9, LATE),
            Some("let a = \"x\"\n"),
        ),
        (
            "let a = \"\"\"\"\"\"\n",
            (1, 9, LATE),
            Some("let a = \"\"\n"),
        ),
        (
            "let a = \'\'\' \"x\" \'\'\'\n",
            (1, 9, LATE),
            Some("let a = \' \"x\" \'\n"),
        ),
        (
            "let a = f\"\"\"x {1}\"\"\" + \"b\"\n",
            (1, 9, LATE),
            Some("let a = f\"x {1}\" + \"b\"\n"),
        ),
        ("let a = \"\"\"\"x\" y\"\"\"\n", (1, 9, LATE), None),
        ("let a = \"\"\"x\\n\"\"\"\n", (1, 9, LATE), None),
        ("let a = \"\"\"x\n  y\n  \"\"\"\n", (1, 9, LATE), None),
        // The last quotes go to a line of their own, with what all lines begin with.
        (
            "let a = \"\"\"\n    x\n\n  \ty\"\"\"\n",
            (4, 5, EARLY),
            Some("let a = \"\"\"\n    x\n\n  \ty\n  \"\"\"\n"),
        ),
        (
            "let a = f\"\"\"\r\n  {1}\"\"\"\r\n",
            (2, 6, EARLY),
            Some("let a = f\"\"\"\r\n  {1}\r\n  \"\"\"\r\n"),
        ),
        // A quote of the text stays with it.
        (
            "let a = \"\"\"\n  say \"x\"\"\"\"\n",
            (2, 10, EARLY),
            Some("let a = \"\"\"\n  say \"x\"\n  \"\"\"\n"),
        ),
        (
            "let a = \'\'\'\n  x\'\'\'\n",
            (2, 4, EARLY),
            Some("let a = \'\'\'\n  x\n  \'\'\'\n"),
        ),
        (
            "let a = \"\"\"\n    x\n  y\n z\n    \"\"\"\n",
            (3, 1, MARGIN),
            None,
        ),
        ("let a = \"\"\"\n\tx\n    \"\"\"\n", (2, 1, MARGIN), None),
        ("let a = f\"\"\"\nx{1}\n  \"\"\"\n", (2, 1, MARGIN), None),
        (
            "let a = \"\"\"\n  x\\ \t\n  y\n  \"\"\"\n",
            (2, 5, WHITE),
            Some("let a = \"\"\"\n  x\\\n  y\n  \"\"\"\n"),
        ),
        (
            "let a = \"\"\"\n  x\\\n  \"\"\"\n",
            (2, 4, FOLDED),
            Some("let a = \"\"\"\n  x\n  \"\"\"\n"),
        ),
        // Nothing behind it is read as anything else.
        (
            "let a = \"\"\"\n  x\nlet b = (\nlet c = \"\n",
            (1, 9, OPEN),
            None,
        ),
        ("let a = f\"\"\"\n  {1}\n", (1, 9, OPEN), None),
        ("let a = \"\"\"", (1, 9, OPEN), None),
        // A value ends on its line, and its rest is not told of.
        (
            "let a = f\"\"\"\n  {join([\n    \"x\",\n  ], \"\")}\n  \"\"\"\nlet b = 1\n",
            (2, 3, BRACES),
            None,
        ),
        (
            "let a = f\"\"\"\n  {len(\"x)}\n  \"\"\"\nlet b = 1\n",
            (2, 8, "a text in double quotes is not closed"),
            None,
        ),
        (
            "let a = f\"\"\"\n  x}\n  \"\"\"\n",
            (2, 4, "a single `}` in a text with values"),
            Some("let a = f\"\"\"\n  x}}\n  \"\"\"\n"),
        ),
        (
            "let a = f\"\"\"\n  {join([\"a\"], \\\", \\\")}\n  \"\"\"\n",
            (
                2,
                16,
                "a quote in the braces of a text has no backslash before it",
            ),
            Some("let a = f\"\"\"\n  {join([\"a\"], \", \")}\n  \"\"\"\n"),
        ),
        // Other words do not stand before three quotes.
        (
            "let a = \"x\" matches re\"\"\"x\"\"\"\n",
            (1, 21, "`re` does not stand before three quotes"),
            Some("let a = \"x\" matches re\"x\"\n"),
        ),
        (
            "let a = x\"\"\"\n  00\n  \"\"\"\n",
            (1, 9, "`x` does not stand before three quotes"),
            None,
        ),
        (
            "let a = b\"\"\"\n  00\n  \"\"\"\n",
            (
                1,
                9,
                "`b` directly before a quote begins no text of this language",
            ),
            None,
        ),
    ] {
        let found = told(source);
        let said = |found: &Finding| (found.start.line, found.start.column, found.message.clone());
        let first = found.first().map(said);
        assert_eq!(
            first,
            Some((wanted.0, wanted.1, wanted.2.to_owned())),
            "{source}"
        );
        assert_eq!(found.len(), 1, "{source}\n{found:#?}");
        assert!(found[0].fix.is_some() == made.is_some(), "{source}");
        if let Some(made) = made {
            assert_eq!(fixed(source), made, "{source}");
            assert_eq!(told(made), [], "{made}");
        } else {
            assert!(
                found[0].hint.is_some() || wanted.2.contains("closed"),
                "{source}"
            );
        }
    }
}

/// A fix takes its finding away: put in, none with the same message begins where it began. This
/// goes through each row of four parts out of which blocks and their mistakes are made.
#[test]
fn a_fix_that_is_put_in_its_place_is_not_asked_for_again() {
    const PARTS: [&str; 12] = [
        "\"\"\"", "\"", "'''", "'", "f", "re", "x", "\\", "{", "}", "\n", "\n  ",
    ];
    let host = place("");
    let check = |source: &str| check_file("a.cotl", source, &host, &mut NoFiles);
    let (mut fixes, mut left) = (0, Vec::new());
    for row in 0..PARTS.len().pow(4) {
        let mut source = "let a = ".to_owned();
        let mut of = row;
        for _ in 0..4 {
            source.push_str(PARTS[of % PARTS.len()]);
            of /= PARTS.len();
        }
        for finding in check(&source) {
            let Some(fix) = &finding.fix else { continue };
            fixes += 1;
            let (start, end) = (finding.bytes.0 as usize, finding.bytes.1 as usize);
            let made = format!("{}{fix}{}", &source[..start], &source[end..]);
            let same = |other: &Finding| {
                other.bytes.0 == finding.bytes.0 && other.message == finding.message
            };
            if check(&made).iter().any(same) {
                left.push(format!("{source:?} -> {made:?}: {}", finding.message));
            }
        }
    }
    assert!(fixes > 500, "{fixes}");
    left.sort_by_key(String::len);
    assert!(
        left.is_empty(),
        "{}:\n{}",
        left.len(),
        left[..left.len().min(20)].join("\n")
    );
}

/// How many lines lack the margin, and what it is.
#[test]
fn a_line_without_the_margin_is_told_what_the_margin_is() {
    for (lines, last, wanted) in [
        ("    x\n  y\n", "    ", "margin of each line: 4 spaces"),
        (
            "\tx\n  y\n z\n",
            "\t",
            "1 tab; a tab is not counted as spaces; 1 more line is without it",
        ),
        ("x\ny\nz\n", " ", "1 space; 2 more lines are without it"),
        (
            "x\n",
            "\t ",
            "`\\t `, with each tab as `\\t`; a tab is not counted as spaces",
        ),
    ] {
        let found = told(&format!("let a = \"\"\"\n{lines}{last}\"\"\"\n"));
        let hint = found[0].hint.as_deref().unwrap_or_default();
        assert!(hint.ends_with(wanted), "{hint}");
    }
}

/// The white space that a value gets is counted as all text that is made.
#[test]
fn the_white_space_that_is_added_counts() {
    let (wide, lines) = (" ".repeat(1_000), "a\\n".repeat(1_000));
    let source = format!("let a = f\"\"\"\n{wide}{{\"{lines}\"}}\n\"\"\"\n");
    let whole = computed(&source, "");
    let Ok(Value::Text(text)) = &whole.value else {
        panic!("{:?}", whole.value);
    };
    // A million bytes more than the value has, one unit for each 64 of them.
    assert_eq!(text.len(), 1_000 * 1_000 + 2_000);
    assert!(whole.units >= text.len() as u64 / 64, "{}", whole.units);
    // It is refused before it is made where a text may not be so long.
    let short = computed(&source, r#", "limits": {"text": 1000000}"#);
    let failure = short.value.expect_err("the text is too long");
    assert_eq!(failure.code, FailureCode::Limit);
    assert!(failure.message.contains("1002000"), "{}", failure.message);
    // A file within its limit may ask for 50 GB: no memory is asked for those.
    let (wide, lines) = (" ".repeat(200_000), "\\n ".repeat(250_000));
    let source = format!("let a = f\"\"\"\n{wide}{{\"{lines}\"}}\n\"\"\"\n");
    let huge = computed(&source, "");
    let failure = huge.value.expect_err("the text is too long");
    assert_eq!(failure.code, FailureCode::Limit);
}

/// What the layout makes of a block: its margin follows the code, and its value stays.
#[test]
fn the_layout_moves_the_margin_and_nothing_else() {
    for (source, wanted) in [
        // A block that does not begin its line stands one step in from that line.
        (
            "let a=\"\"\"  \n      x\n        y \t\n   \t\n      \"\"\"\n",
            "let a = \"\"\"\n  x\n    y \t\n\n  \"\"\"\n",
        ),
        // One that does stands as its line.
        (
            "let a = join([\n      \"\"\"\nx\n\"\"\",\n  f\'\'\'\n\t{1}\n\t\'\'\'\n], \"\")\n",
            "let a = join([\n  \"\"\"\n  x\n  \"\"\",\n  f\'\'\'\n  {1}\n  \'\'\'\n], \"\")\n",
        ),
        // What follows the last quotes stands on their line, and a bracket or another block
        // that is opened there is one step in from it.
        (
            "let a = f(\"\"\"\nx\n\"\"\", [\n1,\n], \"\"\"\ny\n\"\"\",\nz=2)\nfn f(a, b, c, z) = a\n",
            "let a = f(\"\"\"\n  x\n  \"\"\", [\n    1,\n  ], \"\"\"\n    y\n    \"\"\",\n  z=2)\nfn f(a, b, c, z) = a\n",
        ),
        // A line that goes on with an element is one step in from where that begins.
        (
            "let a = join([\"\"\"\nx\n\"\"\"\n+ \"y\", \"z\"], \"\")\n",
            "let a = join([\"\"\"\n  x\n  \"\"\"\n  + \"y\", \"z\"], \"\")\n",
        ),
        (
            "action a() {\n      return   \"\"\"\n  x\\\n    y\n  \"\"\"\n}\n",
            "action a() {\n  return \"\"\"\n    x\\\n      y\n    \"\"\"\n}\n",
        ),
        (
            "let a = \"\"\"\n      \"\"\"\n",
            "let a = \"\"\"\n  \"\"\"\n",
        ),
        // The lines end as those of the file do.
        (
            "let b = 1\r\nlet a = \"\"\"\n  x\n\n  \"\"\"\r\n",
            "let b = 1\r\nlet a = \"\"\"\r\n  x\r\n\r\n  \"\"\"\r\n",
        ),
        // No other text becomes one, and none of its lines is touched.
        (
            "let a = \"x\n      y  \n\"\n",
            "let a = \"x\n      y  \n\"\n",
        ),
    ] {
        let made = laid_out(source).expect("the layout");
        assert_eq!(made, wanted, "{source}");
        if source.contains("let a") {
            assert_eq!(gives(source), gives(&made), "{source}");
        }
    }
}

/// How long this thread has worked: what else the machine does adds next to nothing to it.
/// Where the system does not say so, it is the time on the wall.
fn worked() -> Duration {
    static BEGAN: OnceLock<Instant> = OnceLock::new();
    let said = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let said = said.and_then(|said| said.split(' ').next()?.parse().ok());
    let on_the_wall = || BEGAN.get_or_init(Instant::now).elapsed();
    said.map_or_else(on_the_wall, Duration::from_nanos)
}

/// A text eight times as long takes eight times as long to read, or to refuse. Of one that
/// was looked through again for each of its parts it would be 64 times.
#[test]
fn a_long_block_is_read_once() {
    let of = |begin: &'static str, part: &str, end: &str| {
        let (part, end) = (part.to_owned(), end.to_owned());
        move |long: usize| {
            let times = (long - begin.len() - end.len()) / part.len();
            format!("{begin}{}{end}", part.repeat(times))
        }
    };
    let read = |source: &str| {
        let begun = worked();
        let _ = read_text(source);
        worked().saturating_sub(begun)
    };
    let wide = " ".repeat(2_000);
    // Values at the head of a line whose end is far away.
    let far = |long: usize| {
        let (values, text) = ("{1}".repeat(long / 24), "x".repeat(long / 8 * 7));
        format!("let a = f\"\"\"\n{values}{text}\n\"\"\"\n")
    };
    let sources: [&dyn Fn(usize) -> String; 17] = [
        // Lines that hold nothing but their margin, and those that hold nothing.
        &of("let a = \"\"\"\n", "  \n", "  \"\"\"\n"),
        &of("let a = \"\"\"\n", "\n", "\"\"\"\n"),
        &of(
            "let a = \"\"\"\n",
            &format!("{wide}x\n"),
            &format!("{wide}\"\"\"\n"),
        ),
        // Lines that lack it.
        &of("let a = \"\"\"\n", "x\n", "  \"\"\"\n"),
        // Values on one line and on many, closed and not.
        &of("let a = f\"\"\"\n", "{1}", "\n\"\"\"\n"),
        &of("let a = f\"\"\"\n", "{1", "\n\"\"\"\n"),
        &of("let a = f\"\"\"\n", "{\"", "\n\"\"\"\n"),
        &of("let a = f\"\"\"\n", "  {1}\n", "  \"\"\"\n"),
        &of("let a = f\"\"\"\n", "}", "\n\"\"\"\n"),
        // Quotes and backslashes, and blocks that stand one behind another.
        &of("let a = \"\"\"\n", "\"\" ", "\n\"\"\"\n"),
        &of("let a = \"\"\"\n", "\\\n", "\n\"\"\"\n"),
        &of("let a = \"\"\"x", "\\", "\n\"\"\"\n"),
        &of("let a = [", "\"\"\"\n\"\"\",", "]\n"),
        &of("let a = [", "\"\"\"x\"\"\",", "]\n"),
        // First quotes without last ones.
        &of("let a = [", "\"\"\"x\n''',", "]\n"),
        &of("", "let a = \"\"\"\n", ""),
        &far,
    ];
    for source in sources {
        let (short, long) = (source(125_000), source(1_000_000));
        let least = (0..3).map(|_| read(&short)).min().unwrap_or_default();
        let most = least * 20 + Duration::from_millis(50);
        let is_quick = (0..8).any(|_| read(&long) < most);
        assert!(
            is_quick,
            "{}: {least:?}, then more than {most:?}",
            &short[..20]
        );
        // What is laid out is held against its text, and laid out again.
        let _ = laid_out(&short);
    }
}
