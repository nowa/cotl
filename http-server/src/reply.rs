//! What a request is answered with: what a rule said, or a status where none did.

use cotl_core::{Limits, Record, Value};
use cotl_http::{is_name, is_value, server};

/// An answer, without what is written by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Answer {
    pub(crate) status: u16,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Vec<u8>,
}

impl Answer {
    /// A status with its words, where no rule has an answer.
    pub(crate) fn of(status: u16) -> Self {
        Self {
            status,
            headers: vec![kind("text/plain; charset=utf-8")],
            body: server::reason(status).into(),
        }
    }

    /// What the host says that the rules answered to an event, with the pieces of bytes that
    /// stood behind its line.
    ///
    /// The error is what is wrong with the answer of the rule, in a sentence.
    pub(crate) fn read(said: &Record, pieces: &[Vec<u8>]) -> Result<Self, String> {
        if let (Some(Value::Text(_)), Some(Value::Record(with))) =
            (said.get_str("answer"), said.get_str("with"))
        {
            return given(with, pieces);
        }
        let is_said = |name: &str| said.get_str(name).is_some_and(Value::holds);
        // The first that is so. Where nothing is, the rules had nothing to say.
        let whys = [
            ("refused", 503),
            ("failed", 500),
            ("late", 504),
            ("busy", 503),
        ];
        let why = whys.into_iter().find(|(name, _)| is_said(name));
        Ok(Self::of(why.map_or(404, |(_, status)| status)))
    }
}

fn kind(kind: &str) -> (String, String) {
    ("content-type".to_owned(), kind.to_owned())
}

/// The answer of a rule: `respond(200, text="ok")`.
fn given(with: &Record, pieces: &[Vec<u8>]) -> Result<Answer, String> {
    let given = |name: &str| {
        with.get_str(name)
            .filter(|value| !matches!(value, Value::None))
    };
    let status = match given("status") {
        Some(Value::Int(status @ 200..=599)) => *status as u16,
        _ => return Err("its status is none from 200 to 599".to_owned()),
    };
    let bodies = ["text", "json", "bytes"].map(|name| given(name).map(|value| (name, value)));
    let mut bodies = bodies.into_iter().flatten();
    let (body, of_body) = match bodies.next() {
        None => (Vec::new(), None),
        Some(("text", Value::Text(text))) => {
            (text.as_str().into(), Some("text/plain; charset=utf-8"))
        }
        Some(("json", value)) => {
            let mut limits = Limits::default();
            (limits.text, limits.list) = (u64::MAX, u64::MAX);
            let json = value.to_json(&cotl_core::Ahead(0), limits);
            let json = json.map_err(|_| "its `json` cannot be written as JSON".to_owned())?;
            (json.into_bytes(), Some("application/json"))
        }
        Some(("bytes", Value::Record(at))) => {
            let piece = match at.get_str("$at") {
                Some(Value::Int(at)) => usize::try_from(*at).ok().and_then(|at| pieces.get(at)),
                _ => None,
            };
            let piece = piece.ok_or("its `bytes` did not come with it")?;
            (piece.clone(), Some("application/octet-stream"))
        }
        // The host writes no bytes as a piece of nothing.
        Some(("bytes", Value::Text(text))) if text.is_empty() => {
            (Vec::new(), Some("application/octet-stream"))
        }
        Some((name, _)) => return Err(format!("its `{name}` is none")),
    };
    if bodies.next().is_some() {
        return Err("it has more than one of `text`, `json` and `bytes`".to_owned());
    }
    if matches!(status, 204 | 205 | 304) && !body.is_empty() {
        return Err(format!("it has a body, and one with {status} has none"));
    }
    let mut headers = Vec::new();
    if let Some(Value::Record(of_rule)) = given("headers") {
        for (name, value) in of_rule.iter() {
            add(&mut headers, name.as_str(), value)?;
        }
    }
    let is_kind = |(name, _): &(String, String)| name.eq_ignore_ascii_case("content-type");
    if let Some(of_body) = of_body
        && !headers.iter().any(is_kind)
    {
        headers.push(kind(of_body));
    }
    Ok(Answer {
        status,
        headers,
        body,
    })
}

fn add(headers: &mut Vec<(String, String)>, name: &str, value: &Value) -> Result<(), String> {
    if !is_name(name) {
        return Err(format!("{name:?} is no name of a header"));
    }
    if server::is_own(name) {
        return Err(format!("the header `{name}` is written without it"));
    }
    match value {
        Value::Text(text) if is_value(text.as_str()) => {
            headers.push((name.to_owned(), text.as_str().to_owned()));
            Ok(())
        }
        Value::Text(_) => Err(format!("the header `{name}` has a control character")),
        Value::List(list) if list.iter().all(|one| matches!(one, Value::Text(_))) => {
            list.iter().try_for_each(|one| add(headers, name, one))
        }
        Value::None => Ok(()),
        _ => Err(format!("the header `{name}` is no text")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(said: &str) -> String {
        let said = Record::from_json(said, Limits::default()).expect("JSON");
        match Answer::read(&said, &[b"\x00\xff".to_vec()]) {
            Ok(Answer {
                status,
                headers,
                body,
            }) => {
                let headers: Vec<String> = headers
                    .iter()
                    .map(|(name, value)| format!(" {name}={value}"))
                    .collect();
                // A quote stands as it is.
                let body = body.escape_ascii().to_string().replace("\\\"", "\"");
                format!("{status}{} | {body}", headers.concat())
            }
            Err(why) => why,
        }
    }

    #[test]
    fn a_rule_answers_with_a_body_of_one_kind() {
        for (with, wanted) in [
            (r#""status": 200"#, "200 | "),
            (
                r#""status": 200, "text": "ok""#,
                "200 content-type=text/plain; charset=utf-8 | ok",
            ),
            (
                r#""status": 200, "text": """#,
                "200 content-type=text/plain; charset=utf-8 | ",
            ),
            (
                r#""status": 201, "json": {"a": [1, 2.5, null, "é"]}"#,
                "201 content-type=application/json | {\"a\": [1, 2.5, null, \"\\xc3\\xa9\"]}",
            ),
            (
                r#""status": 200, "json": false"#,
                "200 content-type=application/json | false",
            ),
            (
                r#""status": 200, "bytes": {"$at": 0}"#,
                "200 content-type=application/octet-stream | \\x00\\xff",
            ),
            (
                r#""status": 200, "text": null, "json": null, "headers": null"#,
                "200 | ",
            ),
            (
                r#""status": 200, "text": "<p>", "headers": {"Content-Type": "text/html", "set-cookie": ["a=1", "b=2"], "x": null, "y": []}"#,
                "200 Content-Type=text/html set-cookie=a=1 set-cookie=b=2 | <p>",
            ),
            (r#""status": 204"#, "204 | "),
            (
                r#""status": 304, "headers": {"etag": "\"a\""}"#,
                "304 etag=\"a\" | ",
            ),
            // What is wrong with an answer.
            (r#""text": "ok""#, "its status is none from 200 to 599"),
            (r#""status": 100"#, "its status is none from 200 to 599"),
            (r#""status": 600"#, "its status is none from 200 to 599"),
            (
                r#""status": 200, "text": "a", "json": 1"#,
                "it has more than one of `text`, `json` and `bytes`",
            ),
            (r#""status": 200, "text": 1"#, "its `text` is none"),
            (
                r#""status": 200, "bytes": {"$at": 1}"#,
                "its `bytes` did not come with it",
            ),
            (
                r#""status": 204, "text": "a""#,
                "it has a body, and one with 204 has none",
            ),
            (
                r#""status": 205, "json": {}"#,
                "it has a body, and one with 205 has none",
            ),
            (
                r#""status": 200, "headers": {"a b": "c"}"#,
                "\"a b\" is no name of a header",
            ),
            (
                r#""status": 200, "headers": {"Content-Length": "1"}"#,
                "the header `Content-Length` is written without it",
            ),
            (
                r#""status": 200, "headers": {"a": "b\r\nc: d"}"#,
                "the header `a` has a control character",
            ),
            (
                r#""status": 200, "headers": {"a": ["b", "\n"]}"#,
                "the header `a` has a control character",
            ),
            (
                r#""status": 200, "headers": {"a": 1}"#,
                "the header `a` is no text",
            ),
            (
                r#""status": 200, "headers": {"a": [["b"]]}"#,
                "the header `a` is no text",
            ),
        ] {
            let said = format!(r#"{{"answer": "respond", "with": {{{with}}}}}"#);
            assert_eq!(read(&said), wanted, "{with}");
        }
    }

    #[test]
    fn without_an_answer_the_status_says_why() {
        let of = |status: u16| {
            format!(
                "{status} content-type=text/plain; charset=utf-8 | {}",
                server::reason(status)
            )
        };
        for (said, status) in [
            (r#"{"event": 1}"#, 404),
            (r#"{"busy": 1}"#, 503),
            (r#"{"busy": 1, "late": 1}"#, 504),
            (r#"{"busy": 1, "failed": 2, "late": 1}"#, 500),
            (r#"{"failed": 1, "refused": true}"#, 503),
            (r#"{"failed": 0}"#, 404),
            // An answer goes before what other rules did.
            (
                r#"{"answer": "respond", "with": {"status": 200}, "failed": 1}"#,
                200,
            ),
        ] {
            let wanted = if status == 200 {
                "200 | ".to_owned()
            } else {
                of(status)
            };
            assert_eq!(read(said), wanted, "{said}");
        }
    }
}
