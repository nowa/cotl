//! RFC 0019 as a test: the place that the specification writes is the place of this
//! host, and the rules that it shows for a plain source are read there with nothing
//! found. So the place as data and the specification cannot part unseen.

use cotl_core::{Files, Place, UseError, Used, check_file};
use cotl_run::PlaceError;

const RFC_0019: &str = include_str!("../../docs/en/rfcs/0019-cotl-serve-a-host-for-rules.md");

/// The blocks of a page that are fenced as a kind, each with the line on which it
/// begins.
fn blocks(page: &str, kind: &str) -> Vec<(usize, String)> {
    let fence = format!("```{kind}");
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String)> = None;
    for (at, line) in page.lines().enumerate() {
        match &mut open {
            None if line == fence => open = Some((at + 2, String::new())),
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

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

#[test]
fn the_place_of_the_specification_is_the_place_of_the_host() {
    // The other block of JSON is of lines, each an event or a fact that `cotl try` plays.
    let mut written = blocks(RFC_0019, "json");
    written.retain(|(_, block)| block.starts_with("{\"place\""));
    let [(_, place)] = written.as_slice() else {
        panic!("the specification writes one place: {}", written.len());
    };
    let written = Place::from_json(place).expect("the place of the specification");
    let ours = Place::from_json(cotl_run::SERVE).expect("the place of the host");
    assert_eq!(written, ours);
    assert_eq!(written.name(), "serve");
    assert_eq!(written.level(), 2);
}

#[test]
fn the_rules_of_a_plain_source_are_read_at_the_place() {
    // The blocks whose rules name the event of a plain source, with that name, or the event
    // of the host that takes no source.
    let mut read = 0;
    for (line, block) in blocks(RFC_0019, "text") {
        let names = ["journal", "build", "file.changed"];
        let Some(name) = names
            .into_iter()
            .find(|name| block.contains(&format!("on {name} ")))
        else {
            continue;
        };
        let pack = cotl_run::lines_pack(name).expect("a name of an event");
        let source = (name != "file.changed").then_some(&pack);
        let host = cotl_run::host_of_rules(None, source, false).expect("the place with a source");
        let found = check_file("rules.cotl", &block, &host, &mut NoFiles);
        assert!(
            found.is_empty(),
            "the block at line {line}: {found:#?}\n{block}"
        );
        read += 1;
    }
    // The number is written down, so that a block that is passed over is seen.
    assert_eq!(read, 3);
}

#[test]
fn a_plain_source_gives_one_event_beside_those_of_the_clock() {
    let pack = cotl_run::lines_pack("build.done").expect("a name with a dot");
    let host = cotl_run::host_of_rules(None, Some(&pack), false).expect("the place with a source");
    assert!(host.event_named("build.done").is_some());
    assert!(host.event_named("clock.tick").is_some());
    assert!(host.event_named("clock.at").is_some());
    assert!(!host.event_named("build.done").unwrap().takes_answers());
    // Without a source, the place has the events of the host alone.
    let alone = cotl_run::host_of_rules(None, None, false).expect("the place");
    assert!(alone.event_named("build.done").is_none());
    let changed = alone
        .event_named("file.changed")
        .expect("files that change");
    assert!(!changed.takes_answers());
    // A source that has this event keeps it: a line of it has any fields.
    let lines = cotl_run::lines_pack("file.changed").expect("a name with a dot");
    let own = cotl_run::host_of_rules(None, Some(&lines), false).expect("the source's own");
    assert_ne!(own.event_named("file.changed"), Some(changed));
    // A name of the host's own packs is no name for the lines of a source, and
    // neither is one that is no name.
    let clock = cotl_run::lines_pack("clock.tick").expect("a name");
    assert!(cotl_run::host_of_rules(None, Some(&clock), false).is_err());
    for name in [
        "",
        "Build",
        "build..done",
        "build.",
        "9lives",
        "a b",
        "a\"b",
    ] {
        let why = cotl_run::lines_pack(name).expect_err(name);
        // The error is of the whole pack that the name would make.
        assert_eq!(why.at, "", "{name}");
        let begins = format!("`{name}` is no name of an event: ");
        assert!(why.message.starts_with(&begins), "{why}");
    }
    // A place of a file may be of level 3 and leave the limits of work out, and
    // may mount no more.
    let wide = r#"{"place": "wide", "level": 3, "packs": ["clock", "env", "file", "files", "proc", "out", "script"],
                   "only": ["clock.*", "env", "file.*", "proc.*", "out.*", "script.path"], "parallel": 64,
                   "limits": {"text": 67108864, "list": 1000000}}"#;
    assert!(cotl_run::host_of_rules(Some(wide), Some(&pack), false).is_ok());
    let keeps = wide.replace("\"parallel\": 64", "\"parallel\": 64, \"keeps\": true");
    let why = cotl_run::host_of_rules(Some(&keeps), None, false).expect_err("a place that keeps");
    assert_eq!(why, PlaceError::Keeps);
    assert!(why.to_string().contains("--state FOLDER"), "{why}");
    // With a folder to keep in, the place keeps, whatever its file says of that.
    for place in [wide, keeps.as_str()] {
        let host = cotl_run::host_of_rules(Some(place), None, true).expect("a place that keeps");
        assert!(
            cotl_core::check("keep count = 0\n", &host)
                .iter()
                .all(|finding| !finding.is_error())
        );
    }
    let host = cotl_run::host_of_rules(None, None, true).expect("the place that keeps");
    assert!(
        cotl_core::check("keep count = 0\n", &host)
            .iter()
            .all(|finding| !finding.is_error())
    );
    let more = wide.replace("\"script.path\"", "\"script.*\"");
    let why = cotl_run::host_of_rules(Some(&more), None, false).expect_err("a place with more");
    let has = |why: &PlaceError, thing: &str| match why {
        PlaceError::MoreThanServe(more) => more.iter().any(|each| each == thing),
        _ => false,
    };
    assert!(has(&why, "it mounts `script.fail`"), "{why:?}");
    assert!(!has(&why, "it keeps"), "{why:?}");
    assert!(why.to_string().contains("it mounts `script.fail`"), "{why}");
    // A place that keeps and has more beside that is told all that it has more.
    let both = more.replace("\"parallel\": 64", "\"parallel\": 64, \"keeps\": true");
    let why = cotl_run::host_of_rules(Some(&both), None, false).expect_err("a place with more");
    assert!(has(&why, "it mounts `script.fail`"), "{why:?}");
    assert!(has(&why, "it keeps"), "{why:?}");
    // What is no place at all is an error of the data, which says where.
    let why = cotl_run::host_of_rules(Some("{"), None, false).expect_err("no place");
    assert!(matches!(why, PlaceError::Data(_)), "{why:?}");
}
