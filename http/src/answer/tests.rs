use super::*;

/// What is read of an answer that comes in these pieces, and how many bytes are left behind
/// it. Where `closes`, the connection ends behind them.
fn read(pieces: &[&[u8]], asked: Asked, closes: bool) -> Result<(String, usize), Wrong> {
    let mut reader = Reader::new(asked);
    let mut all: Vec<u8> = Vec::new();
    let (mut said, mut body) = (String::new(), Vec::new());
    let mut ended = false;
    for piece in pieces {
        all.extend_from_slice(piece);
        while !ended {
            let (read, part) = reader.read(&all)?;
            let is_more = part == Part::More;
            let may_ask = part == Part::End || !reader.stays_open();
            assert!(may_ask, "the connection is not free within an answer");
            match part {
                Part::More => {
                    assert_eq!(read, all.len(), "all bytes are read where more must come");
                }
                Part::Head(answer) => {
                    said = answer.status.to_string();
                    for Header { name, value } in &answer.headers {
                        said += &format!(" {name}={}", value.escape_ascii());
                    }
                }
                Part::Body(more) => {
                    assert!(!more.is_empty());
                    body.extend_from_slice(more);
                }
                Part::End => ended = true,
            }
            all.drain(..read);
            if is_more {
                break;
            }
        }
    }
    if !ended {
        assert!(closes, "the answer has not ended: {said}");
        reader.closed()?;
    }
    let stays = if reader.stays_open() {
        "stays"
    } else {
        "closes"
    };
    Ok((
        format!("{said} | {} | {stays}", body.escape_ascii()),
        all.len(),
    ))
}

/// The same whole, cut in two at each place, and byte by byte.
fn read_each_way(answer: &[u8], asked: Asked) -> Result<(String, usize), Wrong> {
    let whole = read(&[answer], asked, true);
    for at in 0..=answer.len() {
        let (before, behind) = answer.split_at(at);
        assert_eq!(read(&[before, behind], asked, true), whole, "cut at {at}");
    }
    let bytes: Vec<&[u8]> = answer.chunks(1).collect();
    assert_eq!(read(&bytes, asked, true), whole, "byte by byte");
    whole
}

#[test]
fn an_answer_is_read_however_its_bytes_come() {
    for (answer, said, left) in [
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nhi",
            "200 content-length=2 | hi | stays",
            0,
        ),
        (
            "HTTP/1.1 200\r\ncontent-length:0\r\n\r\nHTTP",
            "200 content-length=0 |  | stays",
            4,
        ),
        (
            "HTTP/1.1 200 \r\n\r\nto the end",
            "200 | to the end | closes",
            0,
        ),
        ("HTTP/1.1 200 OK\r\n\r\n", "200 |  | closes", 0),
        (
            "HTTP/1.1 404 Not Found\r\nContent-Length: 1, 1\r\nContent-Length: 1\r\n\r\nx",
            "404 content-length=1, 1 content-length=1 | x | stays",
            0,
        ),
        (
            "HTTP/1.1 200 OK\r\nConnection: a, CLOSE\r\nContent-Length: 1\r\n\r\nx",
            "200 connection=a, CLOSE content-length=1 | x | closes",
            0,
        ),
        // No body comes with these, whatever the head says.
        ("HTTP/1.1 204 No Content\r\n\r\n", "204 |  | stays", 0),
        (
            "HTTP/1.1 304 Not Modified\r\nContent-Length: 9\r\n\r\n",
            "304 content-length=9 |  | stays",
            0,
        ),
        // What comes before the answer itself is passed over.
        (
            "HTTP/1.1 100 Continue\r\n\r\nHTTP/1.1 103 Early\r\nLink: a\r\n\r\nHTTP/1.1 200 OK\r\nContent-Length: 1\r\n\r\nx",
            "200 content-length=1 | x | stays",
            0,
        ),
        // In chunks.
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: Chunked\r\n\r\n3\r\nabc\r\n0A ;x=\"y\"\r\n0123456789\r\n0\r\n\r\nHTTP",
            "200 transfer-encoding=Chunked | abc0123456789 | stays",
            4,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n000\r\nDigest: a\r\nno header\r\n\r\n",
            "200 transfer-encoding=chunked |  | stays",
            0,
        ),
        // Version 1.0 closes the connection where it does not say otherwise.
        (
            "HTTP/1.0 200 OK\r\nContent-Length: 1\r\n\r\nx",
            "200 content-length=1 | x | closes",
            0,
        ),
        (
            "HTTP/1.0 200 OK\r\nConnection: keep-alive\r\nContent-Length: 1\r\n\r\nx",
            "200 connection=keep-alive content-length=1 | x | stays",
            0,
        ),
        (
            "HTTP/1.0 200 OK\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nx\r\n0\r\n\r\n",
            "200 connection=keep-alive transfer-encoding=chunked | x | closes",
            0,
        ),
        // A value goes on in a line that begins with white space, and lines may end with a line
        // feed alone.
        (
            "HTTP/1.1 200 OK\nA: \t b \t c \n  d\n\t\nB:\nC:\n e\nContent-Length: 0\n\n",
            "200 a=b \\t c d b= c=e content-length=0 |  | stays",
            0,
        ),
        (
            "HTTP/1.1 200 \u{fc}\r\nA: \u{fc}:\u{7}\r\nContent-Length: 0\r\n\r\n",
            "200 a=\\xc3\\xbc:\\x07 content-length=0 |  | stays",
            0,
        ),
    ] {
        let read = read_each_way(answer.as_bytes(), Asked::Get);
        assert_eq!(read, Ok((said.to_owned(), left)), "{answer:?}");
    }
}

#[test]
fn what_was_asked_decides_whether_a_body_comes() {
    for (asked, answer, said, left) in [
        (
            Asked::Head,
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\n",
            "200 content-length=9 |  | stays",
            0,
        ),
        (
            Asked::Connect,
            "HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nbytes",
            "200 content-length=9 |  | stays",
            5,
        ),
        (
            Asked::Connect,
            "HTTP/1.1 407 No\r\nContent-Length: 2\r\n\r\nno",
            "407 content-length=2 | no | stays",
            0,
        ),
    ] {
        assert_eq!(
            read_each_way(answer.as_bytes(), asked),
            Ok((said.to_owned(), left)),
            "{answer:?}"
        );
    }
}

#[test]
fn an_answer_that_could_be_read_in_two_ways_is_refused() {
    for (answer, why) in [
        ("", Wrong::Cut),
        ("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\nhi", Wrong::Cut),
        ("HTTP/1.1 200 OK\r\nContent-Length: 3\r\n", Wrong::Cut),
        ("HTTP/1.1 100 Continue\r\n\r\n", Wrong::Cut),
        ("\r\nHTTP/1.1 200 OK\r\n\r\n", Wrong::Start),
        ("HTTP/2 200 OK\r\n\r\n", Wrong::Start),
        ("HTTP/1.1  200 OK\r\n\r\n", Wrong::Start),
        ("HTTP/1.1 20 OK\r\n\r\n", Wrong::Start),
        ("HTTP/1.1 2000 OK\r\n\r\n", Wrong::Start),
        ("HTTP/1.1 099 OK\r\n\r\n", Wrong::Start),
        ("HTTP/1.1 +20 OK\r\n\r\n", Wrong::Start),
        ("HTTP/1.1 200 O\rK\r\n\r\n", Wrong::Start),
        ("http/1.1 200 OK\r\n\r\n", Wrong::Start),
        ("SSH-2.0-x\r\n", Wrong::Start),
        ("HTTP/1.1 101 Switching\r\n\r\n", Wrong::Switched),
        ("HTTP/1.1 200 OK\r\n a: b\r\n\r\n", Wrong::Header),
        ("HTTP/1.1 200 OK\r\na : b\r\n\r\n", Wrong::Header),
        ("HTTP/1.1 200 OK\r\na\r\n\r\n", Wrong::Header),
        ("HTTP/1.1 200 OK\r\n: b\r\n\r\n", Wrong::Header),
        ("HTTP/1.1 200 OK\r\na: b\rc: d\r\n\r\n", Wrong::Header),
        ("HTTP/1.1 200 OK\r\na: b\0\r\n\r\n", Wrong::Header),
        ("HTTP/1.1 200 OK\r\n\u{fc}: b\r\n\r\n", Wrong::Header),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nContent-Length: 2\r\n\r\nhi",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 1, 2\r\n\r\nhi",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: +1\r\n\r\nh",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 0x1\r\n\r\nh",
            Wrong::Length,
        ),
        ("HTTP/1.1 200 OK\r\nContent-Length:\r\n\r\nh", Wrong::Length),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 18446744073709551616\r\n\r\nh",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nContent-Length: 1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: gzip, chunked\r\n\r\n0\r\n\r\n",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n",
            Wrong::Length,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n 1\r\nx\r\n0\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n+1\r\nx\r\n0\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0x1\r\nx\r\n0\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\nx\r\n0\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nxy\r\n0\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nx\n0\r\n\r\n",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n10000000000000000\r\nx",
            Wrong::Chunk,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nx\r\n",
            Wrong::Cut,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1\r\nx\r\n0\r\n",
            Wrong::Cut,
        ),
        (
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n0\r\na\0\r\n\r\n",
            Wrong::Header,
        ),
    ] {
        assert_eq!(
            read_each_way(answer.as_bytes(), Asked::Get),
            Err(why),
            "{answer:?}"
        );
    }
}

/// The heads have a bound together, and a line before a chunk one of its own. A body has none.
#[test]
fn a_head_has_a_bound_and_a_body_has_none() {
    let start = "HTTP/1.1 200 OK\r\n";
    let end = "content-length: 0\r\n\r\n";
    let filled = |count: usize| {
        let line = count - start.len() - end.len() - "a: \r\n".len();
        format!("{start}a: {}\r\n{end}", "x".repeat(line))
    };
    assert!(read(&[filled(HEADS).as_bytes()], Asked::Get, false).is_ok());
    assert_eq!(
        read(&[filled(HEADS + 1).as_bytes()], Asked::Get, false),
        Err(Wrong::Heads)
    );
    // One that never ends a line is not kept either.
    let pieces = vec![[b'x'; 1024].as_slice(); HEADS / 1024 + 1];
    assert_eq!(read(&pieces, Asked::Get, false), Err(Wrong::Heads));
    // What comes before the answer counts as well, and what comes behind the last chunk.
    let many = "HTTP/1.1 102 Wait\r\n\r\n".repeat(HEADS / 21 + 1);
    assert_eq!(
        read(&[many.as_bytes()], Asked::Get, false),
        Err(Wrong::Heads)
    );
    let chunked = format!("{start}transfer-encoding: chunked\r\n\r\n");
    let trailer = format!("{chunked}0\r\n{}", "a: b\r\n".repeat(HEADS / 6));
    assert_eq!(
        read(&[trailer.as_bytes()], Asked::Get, false),
        Err(Wrong::Heads)
    );

    // The lines of many chunks have more than that together.
    let count = HEADS / 3;
    let chunks = format!("{chunked}{}0\r\n\r\n", "1\r\nx\r\n".repeat(count));
    let (said, left) = read(&[chunks.as_bytes()], Asked::Get, false).expect("an answer");
    assert_eq!((said.matches('x').count(), left), (count, 0));
    for (length, fits) in [(CHUNK_LINE, true), (CHUNK_LINE + 1, false)] {
        let line = format!("0;{}\r\n", "x".repeat(length - 4));
        let answer = format!("{chunked}{line}\r\n");
        let read = read(&[answer.as_bytes()], Asked::Get, false);
        assert_eq!(read.is_ok(), fits, "{length}");
    }
}

/// Answers that are damaged by chance are read the same however their bytes come, and none
/// ends the program.
#[test]
fn a_damaged_answer_is_read_the_same_however_it_comes() {
    let answers: [&[u8]; 3] = [
        b"HTTP/1.1 200 OK\r\nContent-Length: 12\r\nA: b\r\n\r\nhello, world",
        b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\nA;b\r\n0123456789\r\n0\r\nc: d\r\n\r\n",
        b"HTTP/1.1 100 Continue\r\n\r\nHTTP/1.0 200 OK\r\nConnection: keep-alive\r\n\r\nhello",
    ];
    let bytes = b"\r\n\0 \t:;,0123456789aAfFxX-+\xff";
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let mut below = |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        usize::try_from(state % bound as u64).expect("below the bound")
    };
    let (mut taken, mut refused) = (0, 0);
    for round in 0..3_000 {
        let mut answer = answers[round % answers.len()].to_vec();
        for _ in 0..=below(3) {
            let at = below(answer.len());
            match below(3) {
                0 => answer[at] = bytes[below(bytes.len())],
                1 => answer.insert(at, bytes[below(bytes.len())]),
                _ => drop(answer.remove(at)),
            }
        }
        match read_each_way(&answer, Asked::Get) {
            Ok(_) => taken += 1,
            Err(_) => refused += 1,
        }
    }
    assert!(taken > 300 && refused > 300, "{taken} {refused}");
}
