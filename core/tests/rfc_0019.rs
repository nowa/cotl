//! RFC 0019 as tests: every block of cotl in it is read at the place of its host, and
//! what it says of the rules of its example holds.

use cotl_core::{
    Ahead, Facts, Failure, FailureCode, Fallible, Files, Host, Loaded, Needs, Pack, Place, Record,
    UseError, Used, Value, answer_of, check, load,
};

const RFC_0019: &str = include_str!("../../docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md");

/// The names that the blocks use: those of `cotl run` that stand in them, and the
/// events, the answers and the action of the sources of the examples.
const SERVE: &str = include_str!("serve.json");

/// The blocks of the page that are fenced as `text`, each with the line on which it
/// begins.
fn blocks(page: &str) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (at, line) in page.lines().enumerate() {
        if open.is_some() && line.trim() == "```" {
            found.extend(open.take());
        } else if let Some((_, block)) = &mut open {
            block.push_str(line);
            block.push('\n');
        } else if line.trim() == "```text" {
            open = Some((at + 2, String::new()));
        }
    }
    found
}

/// Whether a block is a file of cotl: its first line that is no comment begins an
/// item. A transcript begins with who speaks.
fn is_cotl(block: &str) -> bool {
    let first = block
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'));
    let word = first.and_then(|first| first.split_whitespace().next());
    matches!(word, Some("fn" | "on" | "let" | "action" | "keep" | "use"))
}

/// The place of the host, as the RFC writes it, with the stand-in for its packs.
fn host() -> Host {
    let place = "{\"place\": \"serve\", \"level\": 2, \"packs\": [\"serve\"], \"keeps\": false, \"units\": 10000000, \"calls\": 10000, \"parallel\": 64}";
    let pack = Pack::from_json(SERVE).expect("the pack");
    Host::new(Place::from_json(place).expect("the place"), vec![pack]).expect("the host")
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// Every block of cotl finds its names at the place of the host, with no warning.
#[test]
fn every_block_of_cotl_is_read_at_the_place_of_the_host() {
    let host = host();
    let mut read = 0;
    for (line, block) in blocks(RFC_0019) {
        if !is_cotl(&block) {
            continue;
        }
        let found = check(&block, &host);
        assert!(
            found.is_empty(),
            "the block at line {line}: {found:#?}\n{block}"
        );
        read += 1;
    }
    // The number is written down, so that a block that is passed over is seen.
    assert_eq!(read, 3);
}

/// The file of the second example: the block that has `signed`.
fn hooks() -> Loaded {
    let block = blocks(RFC_0019)
        .into_iter()
        .map(|(_, block)| block)
        .find(|block| block.contains("fn signed"))
        .expect("the block of the hooks");
    load("hooks.cotl", &block, &host(), &mut NoFiles)
        .unwrap_or_else(|findings| panic!("{findings:#?}"))
}

/// The environment of the host: the token, where one is set.
struct Machine(Option<&'static str>);

impl Facts for Machine {
    fn fact(&mut self, name: &str, args: &[Value]) -> Fallible<Value> {
        match (name, args) {
            ("env", [Value::Text(name)]) if name.as_str() == "HOOK_TOKEN" => {
                Ok(self.0.map_or(Value::None, Value::text))
            }
            ("env", _) => Ok(Value::None),
            _ => Err(Failure::new(
                FailureCode::NotThere,
                format!("no fact `{name}`"),
            )),
        }
    }
}

fn record(fields: &[(&str, Value)]) -> Record {
    let mut record = Record::default();
    for (name, value) in fields {
        record.set((*name).into(), value.clone());
    }
    record
}

/// A request to the hook, with the token that its header carries, where it has one.
fn request(token: Option<&str>) -> Record {
    let headers = match token {
        Some(token) => record(&[("x-hook-token", Value::text(token))]),
        None => Record::default(),
    };
    let pushed = record(&[("ref", Value::text("refs/heads/main"))]);
    record(&[
        ("path", Value::text("/hooks/deploy")),
        ("headers", Value::Record(headers)),
        ("json", Value::Record(pushed)),
    ])
}

/// "No answer is no": the rule of the hook is set off by a request that carries the
/// token of the machine, and by no other. Each of the other cases ends with the rule
/// not set off, so nothing is done and nothing is answered.
#[test]
fn the_rule_that_lets_through_is_set_off_by_the_right_token_alone() {
    let hooks = hooks();
    let rules = hooks.rules();
    let deploy = rules
        .iter()
        .position(|rule| rule.events[0].event == "http.post")
        .expect("the rule of the hook");
    let holds = |machine: Option<&'static str>, token: Option<&str>| {
        hooks
            .holds(
                deploy,
                None,
                &request(token),
                &mut Machine(machine),
                &Ahead(0),
            )
            .expect("the rule")
    };
    // The right token.
    assert!(matches!(holds(Some("t"), Some("t")), Ok(true)));
    // A wrong one.
    assert!(matches!(holds(Some("t"), Some("u")), Ok(false)));
    // No token is set on the machine: no request is let in, whatever it carries.
    assert!(matches!(holds(None, Some("t")), Ok(false)));
    assert!(matches!(holds(None, None), Ok(false)));
    // No header: the condition fails, and a condition that fails does not hold.
    let failure = holds(Some("t"), None).expect_err("reading the header fails");
    assert_eq!(failure.code, FailureCode::NotThere);
}

/// The first exchange of the transcript: a request for `/health` is answered with
/// `respond`, 200 and the text `ok`.
#[test]
fn the_rule_of_the_health_check_answers_as_the_transcript_says() {
    let hooks = hooks();
    let rules = hooks.rules();
    let health = rules
        .iter()
        .position(|rule| rule.events[0].event == "http.get")
        .expect("the rule of the check");
    assert!(
        matches!(&rules[health].events[0].asked, Some(Value::Text(asked)) if asked.as_str() == "/health")
    );
    let event = record(&[("path", Value::text("/health"))]);
    let mut machine = Machine(None);
    assert!(matches!(
        hooks.holds(health, None, &event, &mut machine, &Ahead(0)),
        Some(Ok(true))
    ));
    let mut run = hooks.set_off(health, None, event).expect("the rule");
    let Needs::Done(gave) = run.go(None, &mut machine, &Ahead(0)) else {
        panic!("the rule gives its value at once");
    };
    let answer = answer_of(&gave).expect("an answer").expect("something");
    assert!(
        matches!(answer.get_str("answer"), Some(Value::Text(name)) if name.as_str() == "respond")
    );
    assert!(matches!(answer.get_str("status"), Some(Value::Int(200))));
    assert!(matches!(answer.get_str("text"), Some(Value::Text(text)) if text.as_str() == "ok"));
}
