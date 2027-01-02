use super::*;

/// What is read of the requests that come in these pieces: each with its body, and at the end
/// what the last one lacks.
fn read(pieces: &[&[u8]], most: usize) -> Result<Vec<String>, Wrong> {
    let mut reader = Reader::new(most);
    let mut all: Vec<u8> = Vec::new();
    let (mut given, mut body) = (Vec::new(), Vec::new());
    for piece in pieces {
        all.extend_from_slice(piece);
        loop {
            let (read, part) = reader.read(&all)?;
            let is_more = part == Part::More;
            match part {
                Part::More => assert_eq!(read, all.len(), "all is read where more must come"),
                Part::Head(head) => {
                    assert!(reader.is_within());
                    given.push(said(&head));
                }
                Part::Body(more) => {
                    assert!(!more.is_empty() && reader.is_within());
                    body.extend_from_slice(more);
                }
                Part::End => {
                    assert!(!reader.is_within());
                    let last = given.last_mut().expect("its head");
                    *last += &format!(" | {}", body.escape_ascii());
                    body.clear();
                }
            }
            all.drain(..read);
            if is_more {
                break;
            }
        }
    }
    if reader.is_within() {
        given.push("more must come".to_owned());
    }
    Ok(given)
}

fn said(head: &Head) -> String {
    let mut said = format!("{} {}", head.method, head.target);
    for Header { name, value } in &head.headers {
        said += &format!(" {name}={}", value.escape_ascii());
    }
    said += &format!(" {:?}", head.body);
    for (is_so, word) in [
        (!head.is_one_one, " 1.0"),
        (head.waits, " waits"),
        (!head.stays_open, " closes"),
    ] {
        said += if is_so { word } else { "" };
    }
    said
}

/// The same whole, cut in two at each place, and byte by byte.
fn read_each_way(requests: &str) -> Result<Vec<String>, Wrong> {
    let requests = requests.as_bytes();
    let whole = read(&[requests], 1 << 20);
    for at in 0..=requests.len() {
        let (before, behind) = requests.split_at(at);
        assert_eq!(read(&[before, behind], 1 << 20), whole, "cut at {at}");
    }
    let bytes: Vec<&[u8]> = requests.chunks(1).collect();
    assert_eq!(read(&bytes, 1 << 20), whole, "byte by byte");
    whole
}

#[test]
fn a_request_is_read_however_its_bytes_come() {
    for (requests, wanted) in [
        (
            "GET / HTTP/1.1\r\nHost: a\r\n\r\n",
            vec!["GET / host=a None | "],
        ),
        // White space around a value is none of it, and one within it stays.
        (
            "GET /a?b=%20 HTTP/1.1\r\nhost:a:80\r\nX-Note: \t a \t b \r\nx-note:\r\n\r\n",
            vec!["GET /a?b=%20 host=a:80 x-note=a \\t b x-note= None | "],
        ),
        (
            "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 3\r\n\r\nabc",
            vec!["POST / host=a content-length=3 Bytes(3) | abc"],
        ),
        (
            "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 0\r\n\r\n",
            vec!["POST / host=a content-length=0 None | "],
        ),
        // Chunks, with what is for nobody: words behind a length, and headers at the end.
        (
            "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: Chunked\r\n\r\n3\r\nabc\r\n0a ;x=\"y\"\r\n0123456789\r\n0\r\nx: y\r\n\r\n",
            vec!["POST / host=a transfer-encoding=Chunked Chunks | abc0123456789"],
        ),
        (
            "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            vec!["POST / host=a transfer-encoding=chunked Chunks | "],
        ),
        // One behind another, and a line end between them that is of neither.
        (
            "POST /1 HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\n\r\nx\r\nGET /2 HTTP/1.1\r\nHost: b\r\n\r\nGET /3 HTTP/1.1\r\n",
            vec![
                "POST /1 host=a content-length=1 Bytes(1) | x",
                "GET /2 host=b None | ",
                "more must come",
            ],
        ),
        // Version 1.0 needs no host, and its connection is not kept.
        ("GET / HTTP/1.0\r\n\r\n", vec!["GET / None 1.0 closes | "]),
        (
            "GET / HTTP/1.0\r\nConnection: keep-alive\r\n\r\n",
            vec!["GET / connection=keep-alive None 1.0 closes | "],
        ),
        // A later minor version is read as 1.1.
        (
            "GET / HTTP/1.2\r\nHost: a\r\n\r\n",
            vec!["GET / host=a None | "],
        ),
        (
            "GET / HTTP/1.1\r\nHost: a\r\nConnection: x, Close\r\n\r\n",
            vec!["GET / host=a connection=x, Close None closes | "],
        ),
        (
            "PUT / HTTP/1.1\r\nHost: a\r\nExpect: 100-Continue\r\nContent-Length: 1\r\n\r\nx",
            vec!["PUT / host=a expect=100-Continue content-length=1 Bytes(1) waits | x"],
        ),
        // Nobody waits for leave to send nothing, and a client of 1.0 does not know it.
        (
            "PUT / HTTP/1.1\r\nHost: a\r\nExpect: 100-continue\r\n\r\n",
            vec!["PUT / host=a expect=100-continue None | "],
        ),
        (
            "PUT / HTTP/1.0\r\nExpect: 100-continue\r\nContent-Length: 1\r\n\r\nx",
            vec!["PUT / expect=100-continue content-length=1 Bytes(1) 1.0 closes | x"],
        ),
        (
            "OPTIONS * HTTP/1.1\r\nHost:\r\n\r\n",
            vec!["OPTIONS * host= None | "],
        ),
        (
            "GET / HTTP/1.1\r\nHost: [::1]:80\r\n\r\n",
            vec!["GET / host=[::1]:80 None | "],
        ),
        // A value need not be a text.
        (
            "GET / HTTP/1.1\r\nHost: a\r\nx: \u{e4}\r\n\r\n",
            vec!["GET / host=a x=\\xc3\\xa4 None | "],
        ),
        ("", vec![]),
        ("\r\n", vec![]),
    ] {
        let wanted: Vec<String> = wanted.into_iter().map(str::to_owned).collect();
        assert_eq!(read_each_way(requests), Ok(wanted), "{requests:?}");
    }
}

#[test]
fn a_request_that_could_be_read_in_two_ways_is_refused() {
    let with = |lines: &str| format!("POST / HTTP/1.1\r\nHost: a\r\n{lines}\r\n");
    let chunks = |body: &str| with("Transfer-Encoding: chunked\r\n") + body;
    for (requests, wrong) in [
        // The first line.
        (
            "\r\n\r\nGET / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        (
            "GET  / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        (
            "GET /\tHTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        (
            " GET / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        (
            "GET / HTTP/1.1 \r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        ("GET /\r\n\r\n".to_owned(), Wrong::Start),
        ("GET / HTTP/1.1\nHost: a\r\n\r\n".to_owned(), Wrong::Start),
        (
            "GET /\0 HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        (
            "GET /\u{e4} HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        (
            "GE:T / HTTP/1.1\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        ("GET / http/1.1\r\nHost: a\r\n\r\n".to_owned(), Wrong::Start),
        (
            "GET / HTTP/1.10\r\nHost: a\r\n\r\n".to_owned(),
            Wrong::Start,
        ),
        ("PRI * HTTP/2.0\r\n\r\n".to_owned(), Wrong::Version),
        ("GET / HTTP/0.9\r\n\r\n".to_owned(), Wrong::Version),
        // The headers.
        (with("a : b\r\n"), Wrong::Header),
        (with("a\r\n"), Wrong::Header),
        (with(": b\r\n"), Wrong::Header),
        (with("a: b\r\n c\r\n"), Wrong::Header),
        (with("a: b\r\n\tc: d\r\n"), Wrong::Header),
        (with("a: b\nc: d\r\n"), Wrong::Header),
        (with("a: b\rc: d\r\n"), Wrong::Header),
        (with("a: b\0\r\n"), Wrong::Header),
        (with("a: \u{1b}[2J\r\n"), Wrong::Header),
        (with("a: \u{7f}\r\n"), Wrong::Header),
        // The host.
        ("GET / HTTP/1.1\r\n\r\n".to_owned(), Wrong::Host),
        (with("Host: a\r\n"), Wrong::Host),
        (
            "GET / HTTP/1.0\r\nHost: a\r\nHost: b\r\n\r\n".to_owned(),
            Wrong::Host,
        ),
        (
            "GET / HTTP/1.1\r\nHost: a, b\r\n\r\n".to_owned(),
            Wrong::Host,
        ),
        (
            "GET / HTTP/1.1\r\nHost: a/b\r\n\r\n".to_owned(),
            Wrong::Host,
        ),
        (
            "GET / HTTP/1.1\r\nHost: a@b\r\n\r\n".to_owned(),
            Wrong::Host,
        ),
        // The length.
        (
            with("Content-Length: 1\r\nContent-Length: 1\r\n"),
            Wrong::Length,
        ),
        (with("Content-Length: 1, 1\r\n"), Wrong::Length),
        (with("Content-Length: +1\r\n"), Wrong::Length),
        (with("Content-Length: -1\r\n"), Wrong::Length),
        (with("Content-Length: 0x1\r\n"), Wrong::Length),
        (with("Content-Length:\r\n"), Wrong::Length),
        (
            with("Content-Length: 18446744073709551616\r\n"),
            Wrong::Length,
        ),
        (
            with("Content-Length: 1\r\nTransfer-Encoding: chunked\r\n"),
            Wrong::Length,
        ),
        (
            with("Transfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n"),
            Wrong::Length,
        ),
        (with("Transfer-Encoding: gzip, chunked\r\n"), Wrong::Length),
        (with("Transfer-Encoding: identity\r\n"), Wrong::Length),
        (with("Transfer-Encoding:\r\n"), Wrong::Length),
        (
            "POST / HTTP/1.0\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n".to_owned(),
            Wrong::Length,
        ),
        // The chunks.
        (chunks("\r\n"), Wrong::Chunk),
        (chunks("g\r\n"), Wrong::Chunk),
        (chunks("1 \r\n"), Wrong::Chunk),
        (chunks(" 1\r\n"), Wrong::Chunk),
        (chunks("0x1\r\n"), Wrong::Chunk),
        (chunks("1\na\r\n"), Wrong::Chunk),
        (chunks("1;a\rb\r\n"), Wrong::Chunk),
        (chunks("1\r\nab\r\n"), Wrong::Chunk),
        (chunks("1\r\na\n"), Wrong::Chunk),
        (chunks("10000000000000000\r\n"), Wrong::Chunk),
        (chunks("0\r\na\r\n\r\n"), Wrong::Header),
        (chunks("0\r\n\n"), Wrong::Header),
    ] {
        assert_eq!(read_each_way(&requests), Err(wrong), "{requests:?}");
    }
}

#[test]
fn a_head_has_a_bound() {
    let head = "GET / HTTP/1.1\r\nHost: a\r\n\r\n";
    let of_bytes = |count: usize| read(&[head.as_bytes()], count);
    assert!(of_bytes(head.len()).is_ok());
    assert_eq!(of_bytes(head.len() - 1), Err(Wrong::Long));
    // One without an end is refused as soon as it is too long.
    assert_eq!(read(&[&[b'a'; 101]], 100), Err(Wrong::Long));
    assert!(read(&[&[b'a'; 100]], 100).is_ok());
    // The next request has the whole bound again, and a body does not count.
    let all = format!("{head}{head}POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 99\r\n\r\n");
    let all = all + &"x".repeat(99) + head;
    assert_eq!(read(&[all.as_bytes()], 60).map(|all| all.len()), Ok(4));
    // The lines between chunks have a bound each, and the headers behind them one together.
    let chunked = "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n";
    let long = |lines: &str| read(&[(chunked.to_owned() + lines).as_bytes()], 100);
    assert!(long(&"1\r\na\r\n".repeat(10_000)).is_ok());
    assert_eq!(long(&format!("1;{}", "a".repeat(5000))), Err(Wrong::Chunk));
    assert!(long(&format!("0\r\na: {}\r\n\r\n", "b".repeat(93))).is_ok());
    assert_eq!(
        long(&format!("0\r\na: {}\r\n\r\n", "b".repeat(94))),
        Err(Wrong::Long)
    );
}

/// Bytes that were changed, left out or put in twice: the same is read of them however they
/// come, and the reader does not fail.
#[test]
fn a_damaged_request_is_read_the_same_however_it_comes() {
    let request = "POST /a HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\nExpect: 100-continue\r\n\r\n3\r\nabc\r\n0\r\n\r\nGET / HTTP/1.1\r\nHost: b\r\n\r\n";
    for at in 0..request.len() {
        for put in ["", "\r", "\n", "\0", " ", ":", "0", "\r\n", "\u{e4}"] {
            let changed = format!("{}{put}{}", &request[..at], &request[at + 1..]);
            let _ = read_each_way(&changed);
            let more = format!("{}{put}{}", &request[..at], &request[at..]);
            let _ = read_each_way(&more);
        }
    }
}

#[test]
fn each_refusal_has_its_status() {
    for (wrong, status) in [
        (Wrong::Start, 400),
        (Wrong::Header, 400),
        (Wrong::Host, 400),
        (Wrong::Length, 400),
        (Wrong::Chunk, 400),
        (Wrong::Long, 431),
        (Wrong::Version, 505),
    ] {
        assert_eq!(wrong.status(), status);
        assert!(!reason(status).is_empty());
    }
}

const OK: Reply<'_> = Reply {
    status: 200,
    headers: &[("content-type", "text/plain"), ("set-cookie", "a=1")],
    length: 2,
    now: 784_111_777,
    closes: false,
};

fn head(reply: Reply<'_>) -> Result<String, Unfit> {
    let head = reply.head()?;
    Ok(String::from_utf8(head).expect("a text"))
}

#[test]
fn the_head_of_an_answer_says_its_date_and_its_length() {
    let written = "HTTP/1.1 200 OK\r\ndate: Sun, 06 Nov 1994 08:49:37 GMT\r\ncontent-type: text/plain\r\nset-cookie: a=1\r\ncontent-length: 2\r\n";
    assert_eq!(head(OK), Ok(format!("{written}\r\n")));
    let closes = Reply { closes: true, ..OK };
    assert_eq!(
        head(closes),
        Ok(format!("{written}connection: close\r\n\r\n"))
    );
    for (status, line, has_length) in [
        (199, "HTTP/1.1 199 \r\n", false),
        (204, "HTTP/1.1 204 No Content\r\n", false),
        (205, "HTTP/1.1 205 Reset Content\r\n", true),
        (304, "HTTP/1.1 304 Not Modified\r\n", false),
        // The space behind a status stands there where no word follows as well.
        (299, "HTTP/1.1 299 \r\n", true),
    ] {
        let head = head(Reply { status, ..OK }).expect("a head");
        assert!(head.starts_with(line), "{head}");
        assert_eq!(head.contains("content-length"), has_length, "{head}");
    }
}

/// Nothing that is given can put in another header or another answer.
#[test]
fn what_could_be_read_as_another_answer_is_not_written() {
    for bad in [
        "",
        "a b",
        "a:",
        "a\r\nb",
        "Content-Length",
        "date",
        "connection",
    ] {
        let headers = [("a", "b"), (bad, "c")];
        let reply = Reply {
            headers: &headers,
            ..OK
        };
        assert_eq!(head(reply), Err(Unfit::Name(1)), "{bad:?}");
    }
    for bad in ["a\r\nb: c", "a\nb", "\0", "\u{7f}"] {
        let headers = [("a", bad)];
        let reply = Reply {
            headers: &headers,
            ..OK
        };
        assert_eq!(head(reply), Err(Unfit::Value(0)), "{bad:?}");
    }
}

#[test]
fn a_date_is_the_day_of_the_calendar() {
    for (seconds, wanted) in [
        (0, "Thu, 01 Jan 1970 00:00:00 GMT"),
        (68_169_599, "Mon, 28 Feb 1972 23:59:59 GMT"),
        (68_169_600, "Tue, 29 Feb 1972 00:00:00 GMT"),
        (951_782_400, "Tue, 29 Feb 2000 00:00:00 GMT"),
        (951_868_800, "Wed, 01 Mar 2000 00:00:00 GMT"),
        (1_798_761_599, "Thu, 31 Dec 2026 23:59:59 GMT"),
        (4_107_542_400, "Mon, 01 Mar 2100 00:00:00 GMT"),
    ] {
        assert_eq!(date(seconds), wanted);
    }
}
