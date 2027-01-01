//! Bytes (RFC 0017, "The language: values" and "The language: functions"): how they are
//! written, what each operation and function gives of them, what fails, what is told before a
//! run, and what is counted.

use std::collections::VecDeque;

use cotl_core::tools::{load_of_any_kinds, same};
use cotl_core::{
    Ahead, Computed, Facts, Failure, FailureCode, Fallible, Files, Finding, Host, Loaded, Needs,
    Pack, Place, Record, Reply, Run, UseError, Used, Value, check_file, load,
};

/// A host that gives back what a fact is asked with, and holds it.
#[derive(Default)]
struct Echo(Vec<Value>);

impl Facts for Echo {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        match args {
            [given] => {
                self.0.push(given.clone());
                Ok(Value::Int(self.0.len() as i64))
            }
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

fn place(units: Option<u64>) -> Host {
    let units = units.map_or(String::new(), |units| format!(", \"units\": {units}"));
    let place = format!("{{\"place\": \"run\", \"level\": 3, \"packs\": [\"echo\"]{units}}}");
    let pack = r#"{"pack": "echo", "version": 1, "description": "Takes a value.", "facts": [
        {"name": "echo.took", "description": "How many values were taken.",
         "type": {"type": "integer"},
         "params": {"type": "object", "properties": {"it": {}}, "required": ["it"]}}
    ]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(&place).expect("the place"), vec![pack]).expect("the host")
}

fn each_of(source: &str, loaded: Result<Loaded, Vec<Finding>>) -> Vec<Computed> {
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let names: Vec<String> = loaded.lets().map(str::to_owned).collect();
    let mut echo = Echo::default();
    names
        .iter()
        .map(|name| {
            let computed = loaded.compute_checked(name, &mut echo, &Ahead(0));
            computed.expect("a `let` of the file")
        })
        .collect()
}

fn lets(values: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let values = values.into_iter().enumerate();
    let lets = values.map(|(at, value)| format!("let value{at} = {}\n", value.as_ref()));
    lets.collect()
}

fn computed(source: &str) -> Vec<Computed> {
    each_of(
        source,
        load("bytes.cotl", source, &place(None), &mut NoFiles),
    )
}

fn told(value: &str) -> Vec<Finding> {
    let source = format!("let value = {value}\n");
    check_file("bytes.cotl", &source, &place(None), &mut NoFiles)
}

/// Each value beside what it gives.
const GIVES: &[(&str, &str)] = &[
    // How they are written: either case, and white space around the bytes.
    ("x\"4A 6b\"", "x\"4a6b\""),
    ("x\" 4a\t6b\r\n 6c\n\"", "x\"4a6b6c\""),
    ("x\"  \"", "x\"\""),
    ("kind(x\"00\")", "\"bytes\""),
    ("not x\"\"", "true"),
    ("not x\"00\"", "false"),
    // Bytes are no text.
    ("[x\"41\"] == [\"A\"]", "false"),
    ("x\"41\" == x\"41\"", "true"),
    ("x\"41\" in [x\"42\", x\"41\"]", "true"),
    ("{a: x\"41\"} == {a: x\"4100\"}", "false"),
    // The operators.
    ("x\"41 42 ff\"[2]", "255"),
    ("x\"41 42 ff\"[-3]", "65"),
    ("x\"41\" + x\"\" + x\"42\"", "x\"4142\""),
    ("x\"42 ff\" in x\"41 42 ff\"", "true"),
    ("x\"42 41\" in x\"41 42 ff\"", "false"),
    ("x\"\" in x\"\"", "true"),
    ("x\"41 42\" starts x\"41\"", "true"),
    ("x\"41 42\" ends x\"41\"", "false"),
    ("x\"41 42\" ends x\"41 42\"", "true"),
    ("x\"42\" ends x\"41 42\"", "false"),
    // Functions that take them as they take a text.
    ("len(x\"41 42 ff\")", "3"),
    ("slice(x\"41 42 ff\", 1)", "x\"42ff\""),
    ("slice(x\"41 42 ff\", -2, -1)", "x\"42\""),
    ("slice(x\"41 42 ff\", 2, 1)", "x\"\""),
    ("slice(x\"41 42 ff\", -9, 9)", "x\"4142ff\""),
    (
        "split(x\"41 0a 42 0a\", x\"0a\")",
        "[x\"41\", x\"42\", x\"\"]",
    ),
    (
        "split(x\"41 0a 42 0a 43\", x\"0a\", max=2)",
        "[x\"41\", x\"420a43\"]",
    ),
    ("split(x\"\", x\"0a\")", "[x\"\"]"),
    ("split(x\"41 42\", x\"\")", "[x\"41\", x\"42\"]"),
    ("split(x\"41 42 43\", x\"\", max=2)", "[x\"41\", x\"4243\"]"),
    (
        "split(x\"41 42 43\", x\"\", max=3)",
        "[x\"41\", x\"42\", x\"43\"]",
    ),
    ("split(x\"\", x\"\")", "[]"),
    ("join([x\"41\", x\"42\"], x\"0a 0b\")", "x\"410a0b42\""),
    ("join([x\"41\", x\"42\"], x\"\")", "x\"4142\""),
    ("join([], x\"2c\")", "x\"\""),
    ("join([])", "\"\""),
    (
        "unique([x\"41\", x\"4100\", x\"41\"])",
        "[x\"41\", x\"4100\"]",
    ),
    ("reverse([x\"41\", x\"42\"])", "[x\"42\", x\"41\"]"),
    // Between bytes and a text.
    ("utf8.encode(\"aé\")", "x\"61c3a9\""),
    ("utf8.decode(x\"61 c3 a9\")", "\"aé\""),
    ("utf8.decode(x\"ef bb bf 61\")", "\"\\u{feff}a\""),
    (
        "utf8.decode(x\"61 ff 62\", invalid=\"replace\")",
        "\"a\\u{fffd}b\"",
    ),
    ("utf8.decode(x\"ff\") ?? \"none\"", "\"none\""),
    ("hex.encode(x\"00 AB\")", "\"00ab\""),
    ("hex.decode(\"00aB\")", "x\"00ab\""),
    // RFC 4648, section 10.
    ("base64.encode(x\"\")", "\"\""),
    ("base64.encode(utf8.encode(\"f\"))", "\"Zg==\""),
    ("base64.encode(utf8.encode(\"fo\"))", "\"Zm8=\""),
    ("base64.encode(utf8.encode(\"foo\"))", "\"Zm9v\""),
    ("base64.encode(utf8.encode(\"foob\"))", "\"Zm9vYg==\""),
    ("base64.encode(utf8.encode(\"fooba\"))", "\"Zm9vYmE=\""),
    ("base64.encode(utf8.encode(\"foobar\"))", "\"Zm9vYmFy\""),
    ("utf8.decode(base64.decode(\"Zm9vYmE=\"))", "\"fooba\""),
    ("utf8.decode(base64.decode(\"Zm9vYmFy\"))", "\"foobar\""),
    ("base64.encode(x\"fb ff\")", "\"+/8=\""),
    ("base64.encode(x\"fb ff\", url=true)", "\"-_8\""),
    ("base64.decode(\"-_8\", url=true)", "x\"fbff\""),
    ("base64.decode(\"-_8=\", url=true)", "x\"fbff\""),
    // FIPS 180-4, with the message of no bits and one of two blocks.
    (
        "hex.encode(hash.sha256(utf8.encode(\"abc\")))",
        "\"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\"",
    ),
    (
        "hex.encode(hash.sha256(x\"\"))",
        "\"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\"",
    ),
    (
        "hex.encode(hash.sha256(utf8.encode(\"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq\")))",
        "\"248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1\"",
    ),
    // RFC 4231: the test cases 1 and 2, and 6 with a key of more than a block.
    (
        "hex.encode(hash.hmac_sha256(utf8.encode(\"Hi There\"), join([x\"0b\" for i in range(20)], x\"\")))",
        "\"b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7\"",
    ),
    (
        "hex.encode(hash.hmac_sha256(utf8.encode(\"what do ya want for nothing?\"), key=utf8.encode(\"Jefe\")))",
        "\"5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843\"",
    ),
    // A key of a whole block is taken as it is, and one byte more is hashed.
    (
        "hex.encode(hash.hmac_sha256(utf8.encode(\"abc\"), join([x\"6b\" for i in range(64)], x\"\")))",
        "\"ae0c0e4a2340cf50185eb46aaa8723f4769153661612e212fb0d1fa3170c6202\"",
    ),
    (
        "hex.encode(hash.hmac_sha256(utf8.encode(\"abc\"), join([x\"6b\" for i in range(65)], x\"\")))",
        "\"ed378e5dfa30dc98814ba09b2e610d9b6af66054922ceef9480da094a3f11b2d\"",
    ),
    (
        "hex.encode(hash.hmac_sha256(utf8.encode(\"Test Using Larger Than Block-Size Key - Hash Key First\"), join([x\"aa\" for i in range(131)], x\"\")))",
        "\"60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54\"",
    ),
    ("hash.same(x\"41 42\", x\"41 42\")", "true"),
    ("hash.same(x\"41 42\", x\"41 43\")", "false"),
    ("hash.same(x\"41 42\", x\"43 42\")", "false"),
    ("hash.same(x\"41 42\", x\"42 43\")", "false"),
    ("hash.same(x\"01 02 03\", x\"02 03 01\")", "false"),
    ("hash.same(x\"41 42\", x\"41\")", "false"),
    // Between bytes and whole numbers.
    ("bytes.list(x\"00 7f ff\")", "[0, 127, 255]"),
    ("bytes.of([0, 127, 255])", "x\"007fff\""),
    ("bytes.of([])", "x\"\""),
    ("bytes.part(x\"00 02 6f 6b\", 2, 2)", "x\"6f6b\""),
    ("bytes.part(x\"00 02 6f 6b\", 0, count=4)", "x\"00026f6b\""),
    ("bytes.part(x\"00 02\", 2, 0)", "x\"\""),
    ("bytes.part(x\"\", 0, 0)", "x\"\""),
    ("bytes.part(x\"00 02 6f\", 2, 2) ?? x\"ff\"", "x\"ff\""),
    ("bytes.int(x\"01 02\", \"big\")", "258"),
    ("bytes.int(x\"01 02\", \"little\")", "513"),
    ("bytes.int(x\"ff\", \"big\", signed=true)", "-1"),
    (
        "bytes.int(x\"80 00 00 00 00 00 00 00\", \"big\", true)",
        "-9223372036854775807 - 1",
    ),
    (
        "bytes.int(x\"7f ff ff ff ff ff ff ff\", \"big\")",
        "9223372036854775807",
    ),
    ("bytes.of_int(258, 2, \"big\")", "x\"0102\""),
    ("bytes.of_int(258, 4, order=\"little\")", "x\"02010000\""),
    ("bytes.of_int(-2, 3, \"big\", signed=true)", "x\"fffffe\""),
    ("bytes.of_int(255, 1, \"big\")", "x\"ff\""),
    ("bytes.of_int(-128, 1, \"big\", signed=true)", "x\"80\""),
];

#[test]
fn bytes_give_what_they_say() {
    let all = computed(&lets(
        GIVES.iter().flat_map(|(value, gives)| [value, gives]),
    ));
    for (pair, (value, gives)) in all.chunks(2).zip(GIVES) {
        let [given, wanted] = pair else {
            unreachable!()
        };
        let (given, wanted) = (given.value.as_ref(), wanted.value.as_ref());
        let given = given.unwrap_or_else(|failure| panic!("{value}: {failure:?}"));
        assert!(
            same(given, wanted.unwrap()),
            "{value}: {} is not {gives}",
            given.written()
        );
    }
}

/// Each value beside the code with which it fails, and the code of what is told before a run.
const FAILS: &[(&str, &str, &str)] = &[
    ("x\"41\"[1]", "not_there", ""),
    ("x\"41\"[\"a\"]", "wrong_kind", "bad_kind"),
    ("\"a\" + x\"41\"", "wrong_kind", "bad_kind"),
    ("x\"41\" < x\"42\"", "wrong_kind", "bad_kind"),
    ("65 in x\"41\"", "wrong_kind", "bad_kind"),
    ("x\"41\" in \"A\"", "wrong_kind", "bad_kind"),
    ("x\"41\" starts \"A\"", "wrong_kind", "bad_kind"),
    ("x\"41\" matches \"A\"", "wrong_kind", "bad_kind"),
    ("[b for b in x\"41\"]", "wrong_kind", "bad_kind"),
    ("f\"{x\"41\"}\"", "wrong_kind", "bad_kind"),
    ("text(x\"41\")", "wrong_kind", "bad_arguments"),
    ("json.text(x\"41\")", "wrong_kind", "bad_arguments"),
    ("json.text([1, {a: x\"41\"}])", "wrong_kind", ""),
    ("toml.text({a: x\"41\"})", "wrong_kind", ""),
    ("csv.text([[x\"41\"]])", "wrong_kind", ""),
    ("sort([x\"42\", x\"41\"])", "wrong_kind", ""),
    ("max([x\"42\", x\"41\"])", "wrong_kind", ""),
    ("lines(x\"41\")", "wrong_kind", "bad_arguments"),
    ("int(x\"41\")", "wrong_kind", "bad_arguments"),
    ("split(x\"41\")", "wrong_kind", ""),
    ("split(x\"41\", \"A\")", "wrong_kind", ""),
    ("split(\"A\", x\"41\")", "wrong_kind", ""),
    (
        "split(x\"41\", x\"41\", max=1)",
        "out_of_range",
        "bad_arguments",
    ),
    ("join([x\"41\"])", "wrong_kind", "bad_arguments"),
    ("join([x\"41\"], \",\")", "wrong_kind", "bad_arguments"),
    (
        "join([x\"41\", \"A\"], x\"\")",
        "wrong_kind",
        "bad_arguments",
    ),
    // So many bytes or none at all, also where the end is past every int.
    ("bytes.part(x\"00 02 6f\", 2, 2)", "bad_input", ""),
    ("bytes.part(x\"00 02\", 3, 0)", "bad_input", ""),
    (
        "bytes.part(x\"00 02\", 1, 9223372036854775807)",
        "bad_input",
        "",
    ),
    (
        "bytes.part(x\"00 02\", 9223372036854775807, 9223372036854775807)",
        "bad_input",
        "",
    ),
    (
        "bytes.part(x\"00 02\", -1, 1)",
        "bad_input",
        "bad_arguments",
    ),
    (
        "bytes.part(x\"00 02\", 1, -1)",
        "bad_input",
        "bad_arguments",
    ),
    ("bytes.part(x\"00 02\", 0 - 1, 1)", "bad_input", ""),
    ("bytes.part(x\"00 02\", 1, 0 - 1)", "bad_input", ""),
    // What is no bytes and no int is told of before what is too short.
    ("bytes.part(x\"00 02\", 9, {a: none}.a)", "not_there", ""),
    (
        "bytes.part(x\"00 02\", 9, \"1\")",
        "wrong_kind",
        "bad_arguments",
    ),
    ("bytes.part([0, 2], 0, 1)", "wrong_kind", "bad_arguments"),
    ("utf8.decode(x\"61 ff\")", "bad_input", ""),
    (
        "utf8.decode(x\"61\", invalid=\"drop\")",
        "bad_input",
        "bad_arguments",
    ),
    (
        "utf8.decode(x\"61\", invalid=lower(\"DROP\"))",
        "bad_input",
        "",
    ),
    ("hex.decode(\"0\")", "bad_input", ""),
    ("hex.decode(\"00 ab\")", "bad_input", ""),
    ("base64.decode(\"Zg\")", "bad_input", ""),
    ("base64.decode(\"Zg=\")", "bad_input", ""),
    ("base64.decode(\"Zg===\")", "bad_input", ""),
    ("base64.decode(\"Zh==\")", "bad_input", ""),
    ("base64.decode(\"Zm9v\\n\")", "bad_input", ""),
    ("base64.decode(\"Zm 9v\")", "bad_input", ""),
    ("base64.decode(\"-_8=\")", "bad_input", ""),
    ("base64.decode(\"+/8\", url=true)", "bad_input", ""),
    ("base64.decode(\"Zg=\", url=true)", "bad_input", ""),
    ("base64.decode(\"Z\", url=true)", "bad_input", ""),
    ("hash.sha256(\"abc\")", "wrong_kind", "bad_arguments"),
    ("bytes.of([256])", "out_of_range", ""),
    ("bytes.of([-1])", "out_of_range", ""),
    ("bytes.of([65.0])", "wrong_kind", "bad_arguments"),
    ("bytes.int(x\"\", \"big\")", "out_of_range", ""),
    (
        "bytes.int(x\"00 00 00 00 00 00 00 00 00\", \"big\")",
        "out_of_range",
        "",
    ),
    (
        "bytes.int(x\"80 00 00 00 00 00 00 00\", \"big\")",
        "out_of_range",
        "",
    ),
    (
        "bytes.int(x\"01\", \"middle\")",
        "bad_input",
        "bad_arguments",
    ),
    ("bytes.of_int(256, 1, \"big\")", "out_of_range", ""),
    ("bytes.of_int(-1, 4, \"big\")", "out_of_range", ""),
    (
        "bytes.of_int(128, 1, \"big\", signed=true)",
        "out_of_range",
        "",
    ),
    ("bytes.of_int(1, 9, \"big\")", "out_of_range", ""),
];

#[test]
fn bytes_fail_where_they_are_not_taken() {
    for (value, code, before) in FAILS {
        let said: Vec<String> = (told(value).iter())
            .map(|finding| finding.code.as_str().to_owned())
            .collect();
        let wanted: &[&str] = if before.is_empty() { &[] } else { &[before] };
        assert_eq!(said, wanted, "{value}");
        // A host may load a file whose kinds do not go together, as one from before they were
        // looked at. What is refused as it is written does not come to a run.
        let source = lets([value]);
        let Ok(loaded) = load_of_any_kinds("bytes.cotl", &source, &place(None), &mut NoFiles)
        else {
            assert_eq!(*before, "bad_arguments", "{value}");
            continue;
        };
        let all = each_of(&source, Ok(loaded));
        let failed = all[0].value.as_ref().err();
        assert_eq!(
            failed.map(|failure| failure.code.as_str()),
            Some(*code),
            "{value}"
        );
    }
}

/// Where bytes or a text are none of an encoding, the message says from where on.
#[test]
fn a_message_names_the_place_where_an_encoding_ends() {
    for (value, said) in [
        (
            r#"utf8.decode(x"6162ff63")"#,
            "the bytes are no UTF-8 from place 2 on",
        ),
        (
            r#"utf8.decode(x"61e282")"#,
            "the bytes are no UTF-8 from place 1 on",
        ),
        (
            r#"hex.decode("0aé1")"#,
            "character 3 is no hexadecimal digit",
        ),
        (
            r#"hex.decode("0a1g")"#,
            "character 4 is no hexadecimal digit",
        ),
        (
            r#"base64.decode("AA-A")"#,
            "character 3 is no character of base64 here, and is one with `url=true`",
        ),
    ] {
        let all = computed(&lets([value]));
        let failure = all[0].value.as_ref().expect_err(value);
        assert!(
            failure.message.ends_with(said),
            "{value}: {}",
            failure.message
        );
    }
}

/// What is told of a value with bytes, and what its hint names.
#[test]
fn the_hint_names_what_may_be_meant() {
    let rows = [
        ("b\"hello\"", "syntax", "utf8.encode"),
        ("x'41'", "syntax", "two hexadecimal digits"),
        ("x\"4\"", "syntax", "two hexadecimal digits"),
        ("x\"4 1\"", "syntax", "two hexadecimal digits"),
        ("x\"4g\"", "syntax", "two hexadecimal digits"),
        ("x\"0x41\"", "syntax", "two hexadecimal digits"),
        ("[b for b in x\"41\"]", "bad_kind", "bytes.list(b)"),
        ("text(x\"41\")", "bad_arguments", "hex.encode(b)"),
        (
            "json.text(slice(x\"41\", 0))",
            "bad_arguments",
            "base64.encode(b)",
        ),
        (
            "join([x\"41\"], \"\")",
            "bad_arguments",
            "join(parts, x\"\")",
        ),
        ("10 in x\"0a\"", "bad_kind", "x\"0a\" in b"),
        ("f\"{x\"41\"}\"", "bad_kind", "hex.encode(b)"),
        (
            "slice(x\"41 42\", 0, 1) == \"RIFF\"",
            "never_equal",
            "x\"52494646\"",
        ),
        (
            "slice(x\"41 42\", 0, 1) == \"RIFF\"",
            "never_equal",
            "utf8.encode(\"RIFF\")",
        ),
        (
            "lower(\"A\") != hash.sha256(x\"\")",
            "never_equal",
            "hex.encode(b)",
        ),
        ("x\"41\" in split(\"a b\")", "never_equal", "utf8.encode(t)"),
        ("\"A\" not in [x\"41\"]", "never_equal", "x\"41\""),
    ];
    for (value, code, names) in rows {
        let told = told(value);
        let [finding] = &told[..] else {
            panic!("{value}: {told:#?}");
        };
        assert_eq!(finding.code.as_str(), code, "{value}");
        let hint = finding.hint.as_deref().unwrap_or_default();
        assert!(hint.contains(names), "{value}: {hint}");
    }
    // Both may be `none`, and then they are equal.
    let source = "fn f(a: bytes = none, b: text = none) = a == b\n";
    assert!(check_file("bytes.cotl", source, &place(None), &mut NoFiles).is_empty());
}

#[test]
fn a_signature_that_is_compared_is_told() {
    let head = "fn sign(body: bytes, key: bytes) = hash.hmac_sha256(body, key)\n\
                let mac = hash.hmac_sha256(x\"\", x\"01\")\nlet sum = hash.sha256(x\"\")\n\
                let header = lower(\"SHA256=\")\n";
    let told = |value: &str| {
        let source = format!("{head}let value = {value}\n");
        let told = check_file("bytes.cotl", &source, &place(None), &mut NoFiles);
        let told: Vec<&str> = told.iter().map(|finding| finding.code.as_str()).collect();
        told.join(" ")
    };
    for value in [
        "mac == x\"00\"",
        "hex.encode(mac) != header",
        "header == \"sha256=\" + hex.encode(mac)",
        "header == f\"sha256={hex.encode(mac)}\"",
        "base64.encode(sign(x\"\", x\"01\")) in [header]",
        "header ends hex.encode(mac)",
        "(let made = hex.encode(mac); made == header)",
        "upper(hex.encode(slice(mac, 0, 16))) == header",
        "bytes.part(mac, 0, 16) == x\"00\"",
    ] {
        assert_eq!(told(value), "compared_signature", "{value}");
    }
    for value in [
        "hash.same(mac, x\"00\")",
        "sum == x\"00\"",
        "header == hex.encode(sum)",
        "len(mac) == 32",
        "header starts \"sha256=\"",
    ] {
        assert_eq!(told(value), "", "{value}");
    }
}

#[test]
fn the_units_of_bytes() {
    // Two hundred bytes are four pieces of 64.
    let head = "let long = join([x\"00 01 02 03 04 05 06 07 08 09\" for i in range(20)], x\"\")\n";
    let whole = computed(head)[0].units;
    let rows = [
        ("len(long)", 1),
        ("long + long", 1 + 7),
        ("long == long + x\"\"", 1 + 5 + 4),
        ("x\"0a\" in long", 1 + 4),
        ("long starts x\"00 01\"", 1 + 1),
        // A `slice` counts one beside its use, however long it is.
        ("slice(long, 1)", 1 + 1 + 4),
        ("len(slice(long, 1))", 2 + 1),
        ("len(bytes.part(long, 1, 199))", 2 + 1),
        ("bytes.list(slice(long, 0, 20))", 1 + 20 + 2),
        // Up to the first cut, which is within the first piece.
        ("len(split(long, x\"00\", max=2))", 2 + 1 + 2),
        ("hash.sha256(long)", 1 + 4 * 4),
        ("hash.sha256(x\"\")", 1 + 4),
        // As `upper` of a text: what is made, which is no shorter than what is read.
        ("hex.encode(long)", 1 + 7),
    ];
    let source = format!("{head}{}", lets(rows.iter().map(|(value, _)| value)));
    let all = computed(&source);
    let counts: Vec<(&str, u64)> = (all[1..].iter().zip(rows))
        .map(|(computed, (value, _))| (value, computed.units - whole * uses(value)))
        .collect();
    assert_eq!(counts, rows);
}

/// How often `long` stands in a value: a `let` of the file is computed where it is named.
fn uses(value: &str) -> u64 {
    value.matches("long").count() as u64
}

/// What goes to a host is its own: a long part is copied once and counted, and a short one was
/// copied as it was made.
#[test]
fn a_part_that_goes_to_a_host_counts_its_length() {
    let of = |value: &str| {
        let source = format!("let whole = utf8.encode(pad(\"\", 1000))\nlet value = {value}\n");
        let all = computed(&source);
        assert!(all[1].value.is_ok(), "{value}: {:?}", all[1].value);
        all[1].units - all[0].units
    };
    let part = |to: u32| of(&format!("echo.took(slice(whole, 1, {to}))"));
    assert_eq!(part(700) - part(60), 699u64.div_ceil(64));
    assert_eq!(of("echo.took(bytes.part(whole, 1, 699))"), part(700));
    // A part that the value itself holds twice is copied once.
    let twice = of("echo.took((let part = slice(whole, 1, 700); [part, part]))");
    let once = of("echo.took((let part = slice(whole, 1, 700); [part, 0]))");
    assert_eq!(twice, once);
}

/// A place that keeps, whose action takes any value.
fn desk() -> Host {
    let place = r#"{"place": "rules", "level": 2, "packs": ["desk"], "keeps": true,
        "units": 100000, "calls": 100, "parallel": 8}"#;
    let pack = r#"{"pack": "desk", "version": 1, "actions": [
        {"name": "take", "main": "it",
         "params": {"type": "object", "properties": {"it": {}}, "required": ["it"]}},
        {"name": "both", "params": {"type": "object", "properties": {"it": {}, "more": {}}}}
    ]}"#;
    let pack = Pack::from_json(pack).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

/// A host that keeps, as a table of its own.
#[derive(Default)]
struct Kept(Vec<(String, Value)>);

impl Facts for Kept {
    fn fact(&mut self, name: &str, _: &[Value]) -> Fallible<Value> {
        Err(Failure::new(
            FailureCode::NotThere,
            format!("no fact `{name}`"),
        ))
    }

    fn kept(&mut self, _: &str, name: &str) -> Option<Value> {
        let found = self.0.iter().find(|(of, _)| of == name);
        found.map(|(_, value)| value.clone())
    }

    fn keep(&mut self, _: &str, name: &str, value: Value, _: u64) -> Fallible<()> {
        self.0.retain(|(of, _)| of != name);
        self.0.push((name.to_owned(), value));
        Ok(())
    }
}

/// What the action `main` of a file asked for, how it ended, and its units. A `take` fails the
/// first time where the host says so. The answers come in the order in which they were asked
/// for, each where the run waits for nothing but them.
fn played(source: &str, fails: bool) -> (Vec<&'static str>, String, u64) {
    let (asked, ended, units) = ended(source, fails);
    let ended = ended.map_or_else(
        |failure| failure.code.as_str().to_owned(),
        |_| "done".into(),
    );
    (asked, ended, units)
}

/// The same, with what the run gave or its failure.
fn ended(source: &str, fails: bool) -> (Vec<&'static str>, Fallible<Value>, u64) {
    let loaded = load("bytes.cotl", source, &desk(), &mut NoFiles);
    let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
    let run = loaded.start("main", Record::default());
    goes_on(run.expect("the action"), source, fails)
}

/// What a run asked for until its end, with what it gave or its failure.
fn goes_on(mut run: Run, source: &str, fails: bool) -> (Vec<&'static str>, Fallible<Value>, u64) {
    let (mut kept, mut asked, mut answers) = (Kept::default(), Vec::new(), VecDeque::new());
    let (mut answer, mut fails) = (None, fails);
    loop {
        match run.go(answer.take(), &mut kept, &Ahead(0)) {
            Needs::Call { id, .. } => {
                asked.push("take");
                answers.push_back((
                    id,
                    match std::mem::take(&mut fails) {
                        true => Reply::Failed(Failure::new(FailureCode::Failed, "not now")),
                        false => Reply::Gave(Value::None),
                    },
                ));
            }
            Needs::Wait { id, .. } => {
                asked.push("wait");
                answers.push_back((id, Reply::Go));
            }
            Needs::Until { id, .. } => {
                asked.push("until");
                answers.push_back((id, Reply::AtLimit));
            }
            Needs::Answers => answer = answers.pop_front(),
            Needs::Done(value) => return (asked, Ok(value), run.units()),
            Needs::Failed(failure) => return (asked, Err(failure), run.units()),
            _ => panic!("{source}\nasks for something else"),
        }
    }
}

/// A part that a loop gives to its host counts its length at each turn, where the loop stays in
/// place while it waits as where its steps go one at a time.
#[test]
fn a_part_that_a_loop_gives_to_its_host_counts_its_length() {
    let units = |gives: &str| {
        let source = format!(
            "action main() {{\n  let whole = utf8.encode(pad(\"\", 64000))\n  \
             for n in range(1, 4) {{\n    take it={gives}\n  }}\n}}\n"
        );
        let loaded = load("bytes.cotl", &source, &desk(), &mut NoFiles);
        let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
        let of = |run: Option<Run>| goes_on(run.expect("`main`"), &source, false).2;
        let alone = of(loaded.start_alone("main", Record::default()));
        let by_reference = of(loaded.start_by_reference("main", Record::default()));
        assert_eq!(alone, by_reference, "{gives}");
        alone
    };
    // Three parts of 1,000 units each. Their lengths take one unit each to compute.
    let more = units("slice(whole, n)") + 3 - units("len(slice(whole, n))");
    assert_eq!(more, 3_000);
}

/// A wait begins the units of a run anew. So what a run holds is counted before it waits, and
/// what passes the limit there fails the run instead: after the wait nothing would tell.
#[test]
fn parts_that_pass_the_limit_at_a_wait_fail_the_run_there() {
    // Bytes that count 20,000 units to make, and parts of them of 10,000 units each, of 100,000.
    let waits = [
        ("wait 1s", "", "wait"),
        ("wait until not parts up to 1s else { stop }", "", "until"),
        ("take it=0 retry 1 wait 1s", "take", "wait"),
        ("_waits x each x in [1, 2] concurrent 2", "wait", "wait"),
    ];
    for (step, before, asks) in waits {
        let with = |parts: u32| {
            let source = format!(
                "action _waits(x: int) {{ wait 1s }}\n\naction main() {{\n  \
                 let whole = utf8.encode(pad(\"\", 640000))\n  \
                 let parts = [slice(whole, i) for i in range(1, {})]\n  {step}\n  \
                 return len(parts)\n}}\n",
                parts + 1
            );
            let (asked, ended, _) = played(&source, true);
            (asked.join(" "), ended)
        };
        let (asked, ended) = with(5);
        assert!(
            asked.starts_with(before) && asked.contains(asks),
            "{step}: {asked}"
        );
        assert_eq!(ended, "done", "{step}");
        let (asked, ended) = with(9);
        // A use that waits beside others does so all the same, and no other begins.
        assert_eq!(
            (asked.as_str(), ended.as_str()),
            (before, "limit"),
            "{step}"
        );
    }
}

/// The head of the files below: `parts` are as many parts as a case has, of 10,000 units each,
/// of 100,000, and the bytes that they are taken from count 20,000 to make.
fn with_parts(count: u32, rest: &str) -> String {
    format!(
        "let whole = utf8.encode(pad(\"\", 640000))\n\
         fn parts(whole) = [slice(whole, i) for i in range(1, {})]\n\n{rest}\n",
        count + 1
    )
}

/// What the uses of a call hold that go on beside one another is counted where one of them
/// waits, and so is what a block is left with while what it put off waits: the units begin anew
/// after the wait, and nothing would tell that they had passed the limit.
#[test]
fn what_is_held_beside_a_wait_is_counted_there() {
    let beside = "action main() {\n  _use whole=whole n=n each n in [0, 1] concurrent 2\n}";
    // The `else` takes the failure of a use, and does not take a limit.
    let or_else = "action main() {\n  \
                   _use whole=whole n=n each n in [0, 1] concurrent 2 else { take it=1 }\n}";
    let cases = [
        (
            "a name of a use that awaits an answer",
            "action _use(whole: bytes, n: int) {\n  if n == 0 { take it=0; wait 1s; return 0 }\n  \
             let held = parts(whole)\n  take it=0\n  return len(held)\n}",
            beside,
            "take take wait",
            "done",
        ),
        (
            "a name that a use has after another one waited",
            "action _use(whole: bytes, n: int) {\n  \
             if n == 0 { take it=0; wait 1s; wait 1s; return 0 }\n  \
             take it=0\n  let held = parts(whole)\n  take it=0\n  return len(held)\n}",
            beside,
            "take take wait take wait",
            "done",
        ),
        (
            "a name of a use inside a use",
            "action _use(whole: bytes, n: int) {\n  if n == 0 { take it=0; wait 1s; return 0 }\n  \
             _in whole=whole n=n each n in [0, 1] concurrent 2\n}\n\n\
             action _in(whole: bytes, n: int) {\n  if n == 0 { return 0 }\n  \
             let held = parts(whole)\n  take it=0\n  return len(held)\n}",
            beside,
            "take take wait",
            "done",
        ),
        (
            "what a use gave",
            "action _use(whole: bytes, n: int) {\n  if n == 0 { return parts(whole) }\n  \
             take it=0\n  wait 1s\n  return 0\n}",
            beside,
            "take wait",
            "done",
        ),
        (
            "what a use gave after another one waited",
            "action _use(whole: bytes, n: int) {\n  \
             if n == 0 { take it=0; take it=0; return parts(whole) }\n  \
             wait 1s\n  take it=0\n  wait 1s\n  return 0\n}",
            beside,
            "take wait take take wait",
            "done",
        ),
        (
            "what a use failed with",
            "action _use(whole: bytes, n: int) {\n  if n == 0 { take it=0; wait 1s; return 0 }\n  \
             fail {code: \"mine\", result: parts(whole)}\n}",
            or_else,
            "take wait take",
            "done",
        ),
        (
            "what a use is given that is tried again",
            "action _use(held: list) { fail \"no\" }",
            "action main() {\n  \
             _use held=parts(whole) retry 1 wait 1s each n in [0] concurrent 2\n}",
            "wait",
            "failed",
        ),
        (
            "what the uses one after another gave",
            "action _use(whole: bytes, n: int) {\n  if n == 1 { return parts(whole) }\n  \
             wait 1s\n  return 0\n}",
            "action main() {\n  _use whole=whole n=n each n in [0, 0, 1, 2]\n}",
            "wait wait wait",
            "done",
        ),
        (
            "what a use returns while what it put off is done",
            "action _use(whole: bytes, n: int) {\n  if n == 0 { take it=0; wait 1s; return 0 }\n  \
             defer { take it=0 }\n  return parts(whole)\n}",
            beside,
            "take take wait",
            "done",
        ),
        (
            "what a use fails with while what it put off is done",
            "action _use(whole: bytes, n: int) {\n  if n == 0 { take it=0; wait 1s; return 0 }\n  \
             defer { take it=0 }\n  fail {code: \"mine\", result: parts(whole)}\n}",
            or_else,
            "take take wait take",
            "done",
        ),
    ];
    for (what, first, second, asks, ends) in cases {
        let with = |count| {
            let source = with_parts(count, &format!("{first}\n\n{second}"));
            let (asked, ended, _) = played(&source, false);
            (asked.join(" "), ended)
        };
        assert_eq!(with(5), (asks.to_owned(), ends.to_owned()), "{what}");
        let (asked, ended) = with(11);
        assert_eq!(ended, "limit", "{what}");
        // Nothing goes on after the wait at which the limit was passed.
        assert!(asks.starts_with(&asked), "{what}: {asked}");
    }
}

/// A limit that is passed at a wait inside two calls is passed once: the deferred steps have
/// their tenth.
#[test]
fn a_limit_at_a_wait_inside_two_calls_is_passed_once() {
    let main = "action _in(n: int) { wait 1s }\n\n\
                action _use(whole: bytes, n: int) {\n  let held = parts(whole)\n  \
                _in n=n each n in [0] concurrent 2\n  return len(held)\n}\n\n\
                action main() {\n  defer { take it=0 }\n  \
                _use whole=whole n=n each n in [0] concurrent 2\n}";
    for (count, ends) in [(5, "done"), (11, "limit")] {
        let (asked, ended, _) = played(&with_parts(count, main), false);
        assert_eq!(
            (asked.join(" ").as_str(), ended.as_str()),
            ("wait take", ends)
        );
    }
}

/// Where a run made no part of bytes, a wait changes nothing for the uses beside the one that
/// waits: a list that one of them holds is changed in place still.
#[test]
fn a_wait_leaves_the_lists_of_the_uses_beside_it() {
    let source = "action _use(n: int) {\n  \
                  if n == 0 { wait 1ms; take it=0; wait 1ms; return 0 }\n  \
                  let all = range(25000)\n  take it=0\n  set all += [1]\n  take it=0\n  \
                  set all += [1]\n  return len(all)\n}\n\n\
                  action main() {\n  _use n=n each n in [0, 1] concurrent 2\n}\n";
    let (asked, ended, units) = played(source, false);
    assert_eq!((asked.len(), ended.as_str()), (5, "done"), "{asked:?}");
    // A copy of the list would count 25,000 more.
    assert!(units < 30_000, "{units}");
}

/// What a function, an action or a use beside others gives stays in the run, which holds it as
/// part of the bytes that it was taken from: nothing is counted there.
#[test]
fn what_stays_in_a_run_is_not_counted_where_it_is_given() {
    let ways = [
        (
            "fn held(whole) {\n  let all = parts(whole)\n  return all\n}",
            "let all = held(whole)",
        ),
        (
            "action _use(whole: bytes) {\n  return parts(whole)\n}",
            "_use whole=whole as all",
        ),
        (
            "action _use(whole: bytes) {\n  take it=0\n  return parts(whole)\n}",
            "_use whole=whole as all",
        ),
        (
            "action _use(whole: bytes) {\n  return parts(whole)\n}",
            "_use whole=whole each n in [1, 2] concurrent 2 as all",
        ),
        (
            "action _use(whole: bytes) {\n  fail {code: \"mine\", result: parts(whole)}\n}",
            "let all = [1]\n  _use whole=whole else { take it=0 }",
        ),
    ];
    for (first, step) in ways {
        let main = format!("{first}\n\naction main() {{\n  {step}\n  return len(all)\n}}");
        // They would be 110,000 units, and the run has 100,000.
        let source = with_parts(11, &main);
        let loaded = load("bytes.cotl", &source, &desk(), &mut NoFiles);
        let loaded = loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}"));
        let runs = [
            loaded.start("main", Record::default()),
            loaded.start_by_reference("main", Record::default()),
        ];
        for run in runs {
            let (_, ended, units) = goes_on(run.expect("the action"), &source, false);
            assert!(ended.is_ok(), "{step}: {ended:?}");
            assert!(units < 50_000, "{step}: {units}");
        }
    }
}

/// What a call for each element gave is looked at once, however many of its uses wait.
#[test]
fn uses_that_all_wait_are_done_in_time_in_proportion_to_their_number() {
    for how in ["", " concurrent 8"] {
        let source = format!(
            "action _use(whole: bytes, n: int) {{\n  wait 1ms\n  return slice(whole, n % 9)\n}}\n\n\
             action main() {{\n  let whole = utf8.encode(pad(\"\", 100))\n  \
             _use whole=whole n=n each n in range(30000){how} as all\n  return len(all)\n}}\n"
        );
        let began = std::time::Instant::now();
        let (asked, ended, _) = played(&source, false);
        assert_eq!((asked.len(), ended.as_str()), (30_000, "done"), "{how}");
        // Going through all of it at each wait took more than a minute.
        let took = began.elapsed();
        assert!(took < std::time::Duration::from_secs(20), "{how}: {took:?}");
    }
}

/// What a run gives or fails with is counted where the step gives it, before what was put off
/// is done: a limit that is passed there is of that step, and the deferred steps have a tenth.
#[test]
fn what_a_run_ends_with_is_counted_before_what_it_put_off() {
    let run = |count, put_off: &str, ends: &str| {
        let main = format!("action main() {{\n  defer {{ {put_off} }}\n  {ends}\n}}");
        let (asked, ended, _) = ended(&with_parts(count, &main), false);
        let line = ended.as_ref().err().map(|failure| {
            let at = failure.at.as_ref().expect("a place");
            (failure.code.as_str().to_owned(), at.line)
        });
        (asked.join(" "), line)
    };
    let failed = |code: &str, line| Some((code.to_owned(), line));
    let ways = [
        ("return parts(whole)", None),
        ("if 1 < 2 {\n    return parts(whole)\n  }", None),
        ("fail {code: \"mine\", result: parts(whole)}", Some("mine")),
    ];
    for (ends, code) in ways {
        // The step in the block of the `if` stands one line below.
        let line = if ends.contains("\n") { 7 } else { 6 };
        let without = code.map(|code| (code.to_owned(), line));
        assert_eq!(
            run(5, "take it=0", ends),
            ("take".to_owned(), without),
            "{ends}"
        );
        let limit = failed("limit", line);
        assert_eq!(
            run(9, "take it=0", ends),
            ("take".to_owned(), limit.clone()),
            "{ends}"
        );
        // These are more than the tenth, and less than what the run had left before.
        let long = "for i in range(12000) { let n = i }; take it=0";
        assert_eq!(run(9, long, ends), (String::new(), limit), "{ends}");
    }
    // What a deferred step fails with is counted where the run ends with it, and is not where
    // the run had failed before.
    let fails = "fail {code: \"mine\", result: parts(whole)}";
    assert_eq!(run(5, fails, "return 1").1, failed("mine", 5));
    assert_eq!(run(9, fails, "return 1").1, failed("limit", 5));
    assert_eq!(run(9, fails, "fail \"first\"").1, failed("failed", 6));
}

/// A list whose parts passed the limit was handed to nobody: what a deferred step hands out of
/// it counts as before.
#[test]
fn a_list_that_passed_the_limit_counts_again_in_a_deferred_step() {
    let source = |last: &str| {
        format!(
            "action main() {{\n  let whole = utf8.encode(pad(\"\", 640000))\n  \
             let parts = [slice(whole, i) for i in range(1, 10)]\n  \
             defer {{ take it={last} }}\n  take it=parts\n}}\n"
        )
    };
    let (asked, ended, _) = played(&source("parts"), false);
    assert_eq!((asked.join(" ").as_str(), ended.as_str()), ("", "limit"));
    // What is small enough for the tenth of the deferred steps goes out.
    let (asked, ..) = played(&source("slice(parts[8], 0, 1000)"), false);
    assert_eq!(asked, ["take"]);
}

/// What a run gives as it ends leaves it, as what goes to an action does: a long part is copied
/// and counted, and the whole bytes are not. Where the count passes the limit, the run fails.
#[test]
fn a_part_that_a_run_gives_as_it_ends_counts_its_length() {
    let ended = |gives: &str| {
        let source = format!(
            "action main() {{\n  let whole = utf8.encode(pad(\"\", 640000))\n  \
             let parts = [slice(whole, i) for i in range(1, 9)]\n  {gives}\n}}\n"
        );
        let (_, ended, units) = played(&source, false);
        (ended, units)
    };
    let of = |gives: &str| match ended(gives) {
        (ended, units) if ended == "done" => units,
        (ended, _) => panic!("{gives}: {ended}"),
    };
    let whole = of("return whole");
    assert_eq!(of("return parts[0]") - of("return 1 + 1"), 10_000);
    assert_eq!(whole, of("return 1"));
    assert_eq!(ended("return parts").0, "limit");
}

/// The units of a run begin anew when one of its uses has waited, and what another use holds
/// is a part all the same.
#[test]
fn a_part_counts_where_another_use_has_waited() {
    let units = |from: u32| {
        let source = format!(
            "action _use(whole: bytes, n: int) {{\n  if n == 0 {{\n    wait 1s\n    return 0\n  }}\n  \
             let part = slice(whole, {from})\n  take it=0\n  take it=part\n  return 1\n}}\n\n\
             action main() {{\n  let whole = utf8.encode(pad(\"\", 640000))\n  \
             _use whole=whole n=n each n in [0, 1] concurrent 2\n}}\n"
        );
        let (asked, ended, units) = played(&source, false);
        assert_eq!(
            (asked.join(" ").as_str(), ended.as_str()),
            ("wait take take", "done")
        );
        units
    };
    // 639,999 bytes are 10,000 units, and 100 are two.
    assert_eq!(units(1) - units(639_900), 10_000 - 2);
}

/// A part that is kept is copied for that, and counts for it once: before the value is used
/// or after it.
#[test]
fn a_part_that_is_kept_counts_whichever_comes_first() {
    let units = |steps: &str| {
        let source = format!(
            "keep saved = x\"\"\n\naction main() {{\n  \
             let part = slice(utf8.encode(pad(\"\", 64000)), 1)\n  {steps}\n}}\n"
        );
        let (asked, ended, units) = played(&source, false);
        assert_eq!((asked.len(), ended.as_str()), (1, "done"), "{steps}");
        units
    };
    let kept_first = units("set saved = part\n  take it=part");
    assert_eq!(kept_first, units("take it=part\n  set saved = part"));
    // Beside the bytes as they are kept, in base64, it is the thousand units of the copy.
    let copied = units("take it=part");
    assert!(
        kept_first - copied >= 64_000 * 4 / 3 / 64,
        "{kept_first} {copied}"
    );
}

/// What `main` counts after it has made 64,000 bytes, `whole`.
fn after_whole(steps: &[&str]) -> u64 {
    let steps = steps.join("\n  ");
    let source =
        format!("action main() {{\n  let whole = utf8.encode(pad(\"\", 64000))\n  {steps}\n}}\n");
    let (_, ended, units) = played(&source, false);
    assert_eq!(ended, "done", "{steps}");
    units
}

/// What the last of some steps counts beside those before it.
fn last_of(steps: &[&str]) -> u64 {
    after_whole(steps) - after_whole(&steps[..steps.len() - 1])
}

/// A part holds what it was taken from until it is copied, and what is put at the end of either
/// counts the whole of it.
#[test]
fn a_part_holds_what_it_was_taken_from_until_it_is_copied() {
    let more = "set whole += x\"01\"";
    let to_part = "set part += x\"01\"";
    let alone = last_of(&[more]);
    // A part of 64 bytes is its own from the beginning.
    assert_eq!(last_of(&["let part = slice(whole, 0, 64)", more]), alone);
    // With a longer one, the 64,001 bytes are 1,001 units where the one was one.
    let long = "let part = slice(whole, 0, 6400)";
    assert_eq!(last_of(&[long, more]), alone + 1_000);
    let as_a_whole = "let part = bytes.part(whole, 0, 6400)";
    assert_eq!(last_of(&[as_a_whole, more]), alone + 1_000);
    // So also where the part was taken from a part that is gone.
    let inner = [
        "let part = slice(whole, 0, 8000)",
        "set part = slice(part, 0, 6400)",
        more,
    ];
    assert_eq!(last_of(&inner), alone + 1_000);
    // It is copied where something is put at its end, and holds nothing from then on.
    assert_eq!(last_of(&[long, to_part]), alone + 100);
    assert_eq!(last_of(&[long, to_part, more]), alone);
    assert_eq!(last_of(&[long, to_part, to_part]), alone);
    // Also where nothing else holds what it was taken from.
    assert_eq!(last_of(&[long, "set whole = x\"\"", to_part]), alone + 100);
    // Or where it leaves the run.
    assert_eq!(last_of(&[long, "take it=part", more]), alone);
}

/// The whole of bytes are those bytes, and no part of them.
#[test]
fn the_whole_of_bytes_is_no_part() {
    let own = "set whole = utf8.encode(pad(\"\", 100))";
    let taken = |part: &str| last_of(&[own, &format!("let part = {part}"), "take it=part"]);
    let whole = taken("whole");
    assert_eq!(taken("slice(whole, 0, 100)"), whole);
    assert_eq!(taken("split(whole, x\"0a\")[0]"), whole);
    // 99 bytes are two units.
    assert_eq!(taken("slice(whole, 0, 99)"), whole + 2);
    // The whole of a part is that part.
    let part = "let part = slice(whole, 0, 6400)";
    let twice = last_of(&[
        part,
        "let other = slice(part, 0, 6400)",
        "take it=[part, other]",
    ]);
    assert_eq!(
        twice,
        last_of(&[part, "let other = part", "take it=[part, other]"])
    );
}

/// What passes the limit where it would leave the run has not left it: none of it was copied
/// or handed to the host, and a deferred step counts by that.
#[test]
fn what_passed_the_limit_stays_in_the_run_as_it_was() {
    let units = |last: &str, deferred: &str| {
        let source = format!(
            "action main() {{\n  let small = utf8.encode(pad(\"\", 12800))\n  \
             let part = slice(small, 0, 6400)\n  let words = pad(\"\", 6400)\n  \
             let whole = utf8.encode(pad(\"\", 640000))\n  \
             let parts = [slice(whole, i) for i in range(1, 10)]\n  \
             defer {{\n    {deferred}\n  }}\n  {last}\n}}\n"
        );
        let (asked, ended, units) = played(&source, false);
        assert_eq!((asked.len(), ended.as_str()), (0, "limit"), "{last}");
        units
    };
    let counts = |last: &str, step: &str| units(last, step) - units(last, "let n = 0");
    for last in [
        "take it=[part, words] + parts",
        // The arguments of one use go together, and so does all that the run holds at a wait.
        "both it=[part, words] more=parts",
        "wait 1s",
    ] {
        for (step, units) in [
            // A text of its own gets one more.
            ("set words += \"x\"", 1),
            // The part still holds the 12,800 bytes, and is itself no copy yet.
            ("set small += x\"01\"", 201),
            ("set part += x\"01\"", 101),
        ] {
            // Beside the step and the sum.
            let counted = counts(last, step) - counts(last, "set words = \"x\"");
            assert_eq!(counted, 1 + units, "{last}: {step}");
        }
    }
}

/// Reading what is left again and again takes the time of the whole, and not the square of it.
#[test]
fn a_reader_of_a_mebibyte_counts_in_proportion_to_it() {
    let source = "fn records(b) {\n  let left = b\n  let n = 0\n  while left {\n    \
                  let size = bytes.int(slice(left, 0, 4), \"big\")\n    \
                  set left = slice(left, 4 + size)\n    set n += 1\n  }\n  return n\n}\n\
                  let one = x\"00 00 00 04 01 02 03 04\"\n\
                  let many = join([one for i in range(20000)], x\"\")\n\
                  let read = records(many)\n";
    let all = computed(source);
    let read = all[2].value.as_ref().expect("a number");
    assert!(same(read, &Value::Int(20000)));
    assert!(all[2].units < 1_000_000, "{}", all[2].units);
}

/// Bytes are sought in a time in proportion to what is gone through: a plain search would take
/// the one times the other, a minute for these.
#[test]
fn bytes_are_sought_in_proportion_to_their_length() {
    let source = "let zeros = utf8.encode(replace(pad(\"\", 1000000), \" \", \"\\u{0}\"))\n\
                  let half = slice(zeros, 0, 500000)\n\
                  let end = half + x\"01\" in zeros\nlet start = x\"01\" + half in zeros\n\
                  let cut = len(split(zeros, half + x\"01\"))\n";
    let all = computed(source);
    let given: Vec<String> = all[2..]
        .iter()
        .map(|computed| computed.value.as_ref().expect("a value").written())
        .collect();
    assert_eq!(given, ["false", "false", "1"]);
}

/// Bytes are at the most as long as a text is, however they are put together.
#[test]
fn bytes_that_are_put_together_pass_no_limit() {
    let ended = |value: &str| {
        let source = format!(
            "action main() {{\n  let whole = utf8.encode(pad(\"\", 600000))\n  \
             let half = slice(whole, 0, 300000)\n  return len({value})\n}}\n"
        );
        played(&source, false).1
    };
    for (value, how) in [
        ("join([whole, half], x\"\")", "done"),
        ("join([whole, whole], x\"\")", "limit"),
        ("join([x\"\", x\"\"], whole)", "done"),
        ("join([x\"\", x\"\", x\"\"], whole)", "limit"),
        ("whole + half", "done"),
        ("whole + whole", "limit"),
    ] {
        assert_eq!(ended(value), how, "{value}");
    }
}
