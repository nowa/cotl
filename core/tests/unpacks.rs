//! `gzip.decode`, `zlib.decode` and `zstd.decode` (RFC 0017, "The language: functions"): what
//! they take and refuse beside zlib and zstd, what ends them, and what they count.

use cotl_core::tools::{read_base64, sha256};
use cotl_core::{
    Ahead, Computed, Facts, FailureCode, Fallible, Files, Host, Loaded, Pack, Place, UseError,
    Used, Value, load,
};

/// A host whose fact gives the data.
struct Data(Value);

impl Facts for Data {
    fn fact(&mut self, _: &str, _: &[Value]) -> Fallible<Value> {
        Ok(self.0.clone())
    }
}

struct NoFiles;

impl Files for NoFiles {
    fn used(&mut self, _: &str, path: &str) -> Result<Used, UseError> {
        Err(format!("no file `{path}`").into())
    }
}

/// A function of the data, loaded once.
struct Of(Loaded);

impl Of {
    fn new(value: &str, limits: &str) -> Self {
        let pack = r#"{"pack": "the", "version": 1, "description": "Gives data.", "facts": [
            {"name": "the.data", "description": "The data.",
             "type": {"type": "string", "contentEncoding": "base64"}}]}"#;
        let place = format!("{{\"place\": \"run\", \"level\": 3, \"packs\": [\"the\"]{limits}}}");
        let pack = Pack::from_json(pack).expect("the pack");
        let place = Place::from_json(&place).expect("the place");
        let host = Host::new(place, vec![pack]).expect("the host");
        let source = format!("let b = the.data\nlet given = {value}\n");
        let loaded = load("unpacks.cotl", &source, &host, &mut NoFiles);
        Self(loaded.unwrap_or_else(|findings| panic!("{source}\n{findings:#?}")))
    }

    fn computed(&self, data: &[u8]) -> Computed {
        let mut facts = Data(Value::bytes(data));
        let computed = self.0.compute_checked("given", &mut facts, &Ahead(0));
        computed.expect("a `let` of the file")
    }

    fn of(&self, data: &[u8]) -> Result<Vec<u8>, (FailureCode, String)> {
        match self.computed(data).value {
            Ok(Value::Bytes(bytes)) => Ok(bytes.as_slice().to_vec()),
            Ok(other) => panic!("{other:?} is no sequence of bytes"),
            Err(failure) => Err((failure.code, failure.message.to_string())),
        }
    }
}

struct Case {
    format: String,
    data: Vec<u8>,
    /// The hash and the length of what the library makes of it, where it takes it.
    gives: Option<(String, usize)>,
}

const CASES: &str = include_str!("unpacks.jsonl");

fn field(line: &str, name: &str) -> Option<String> {
    let from = line.split_once(&format!("\"{name}\":"))?.1;
    let to = from.find([',', '}']).expect("the end of the field");
    Some(from[..to].trim_matches('"').to_owned())
}

fn cases() -> Vec<Case> {
    let lines = CASES.lines().filter(|line| !line.contains("\"flips\""));
    let case = |line: &str| Case {
        format: field(line, "format").expect("a format"),
        data: read_base64(&field(line, "data").expect("data")).expect("base64"),
        gives: field(line, "sha256").map(|hash| {
            let bytes = field(line, "bytes").expect("how many");
            (hash, bytes.parse().expect("a number"))
        }),
    };
    lines.map(case).collect()
}

const FORMATS: [&str; 3] = ["gzip", "zlib", "zstd"];

fn decode(format: &str) -> Of {
    let limits = ", \"limits\": {\"text\": 100000000}";
    Of::new(&format!("{format}.decode(b)"), limits)
}

/// Each case of `unpacks.jsonl`, which `unpacks.py` makes with the two libraries.
#[test]
fn data_is_taken_or_refused_as_the_references_do() {
    let cases = cases();
    let mut differ = Vec::new();
    for format in FORMATS {
        let decode = decode(format);
        let (mut taken, mut refused) = (0, 0);
        for case in cases.iter().filter(|case| case.format == format) {
            let given = decode.of(&case.data);
            let gives = given
                .as_ref()
                .ok()
                .map(|bytes| (sha256(bytes), bytes.len()));
            match &case.gives {
                Some(_) => taken += 1,
                None => refused += 1,
            }
            if gives != case.gives {
                let shown = &case.data[..case.data.len().min(48)];
                let said = given.as_ref().map(Vec::len);
                differ.push(format!(
                    "{format}: {said:?}, and not {:?}, of {shown:02x?}",
                    case.gives
                ));
            }
            if let Err((code, message)) = &given {
                assert_eq!(*code, FailureCode::BadInput, "{message}");
            }
        }
        assert!(taken > 40 && refused > 400, "{format}: {taken}, {refused}");
    }
    assert!(differ.is_empty(), "{}\n{}", differ.len(), differ.join("\n"));
}

/// Data of zstd with each of its bits turned, one at a time: no checksum hides what is read.
#[test]
fn each_bit_of_zstd_is_read_as_the_reference_reads_it() {
    let decode = decode("zstd");
    let (mut taken, mut refused) = (0, 0);
    for line in CASES.lines() {
        let Some(flips) = field(line, "flips") else {
            continue;
        };
        let data = read_base64(&field(line, "data").expect("data")).expect("base64");
        let mut bit = 0;
        let mut turned = |expected: Option<&str>| {
            let mut data = data.clone();
            data[bit / 8] ^= 1 << (bit % 8);
            let given = decode.of(&data);
            let hash = given.as_ref().ok().map(|bytes| sha256(bytes));
            let hash = hash.as_deref().map(|hash| &hash[..8]);
            assert_eq!(hash, expected, "bit {bit} of {line}: {given:?}");
            bit += 1;
        };
        for told in flips.split(' ') {
            if let Some(many) = told.strip_prefix('-') {
                let many: usize = many.parse().expect("how many");
                (0..many).for_each(|_| turned(None));
                refused += many;
            } else {
                turned(Some(told));
                taken += 1;
            }
        }
        assert_eq!(bit, data.len() * 8, "{line}");
    }
    assert!(taken > 1_000 && refused > 1_000, "{taken}, {refused}");
}

/// Data that is cut anywhere says that it breaks off, and data with a byte behind it that there
/// is something else: nothing of what was read is given.
#[test]
fn data_that_is_cut_or_has_more_behind_it_fails() {
    for format in FORMATS {
        let decode = decode(format);
        let all = cases();
        let whole = all.iter().filter(|case| {
            case.format == format && case.gives.is_some() && (20..400).contains(&case.data.len())
        });
        let mut cuts = 0;
        for case in whole.take(12) {
            for end in 0..case.data.len() {
                // What ends where a part of it does is whole.
                let Err((code, message)) = decode.of(&case.data[..end]) else {
                    continue;
                };
                assert_eq!(code, FailureCode::BadInput);
                let says = format!("`{format}.decode`: the data breaks off before its end");
                assert_eq!(message, says, "at {end}");
                cuts += 1;
            }
            let more = [&case.data[..], b"\0\0\0\0"].concat();
            let (code, message) = decode.of(&more).expect_err("more behind it");
            assert_eq!(code, FailureCode::BadInput);
            let says = format!("`{format}.decode`: the data has something else behind its end");
            assert_eq!(message, says);
        }
        assert!(cuts > 200, "{format}: {cuts}");
    }
}

/// A frame of zstd that gives a byte so often, in blocks that say so, with no size in its header.
fn packed(byte: u8, count: usize) -> Vec<u8> {
    let mut data = vec![0x28, 0xB5, 0x2F, 0xFD, 0, (23 - 10) << 3];
    let mut left = count;
    loop {
        let size = left.min(128 << 10);
        left -= size;
        let header = (size as u32) << 3 | 1 << 1 | u32::from(left == 0);
        data.extend(&header.to_le_bytes()[..3]);
        data.push(byte);
        if left == 0 {
            return data;
        }
    }
}

/// A result may be as large as the place lets a value be, and no larger than `most`.
#[test]
fn a_result_is_held_to_the_place_and_to_most() {
    let decode = Of::new("zstd.decode(b)", ", \"limits\": {\"text\": 1000000}");
    let given = decode.of(&packed(b'a', 1_000_000));
    assert!(given.is_ok_and(|bytes| bytes == vec![b'a'; 1_000_000]));
    for count in [1_000_001, 300 << 20] {
        let (code, message) = decode.of(&packed(b'a', count)).expect_err("too many");
        let says = "the result is over the limit of 1000000 bytes";
        assert_eq!((code, &*message), (FailureCode::Limit, says));
    }

    let all = cases();
    for format in FORMATS {
        let large = |case: &&Case| {
            case.format == format && case.gives.as_ref().is_some_and(|gives| gives.1 > 800)
        };
        for case in all.iter().filter(large) {
            let (_, bytes) = case.gives.clone().expect("what it gives");
            let within = Of::new(&format!("{format}.decode(b, most={bytes})"), "");
            assert!(
                within
                    .of(&case.data)
                    .is_ok_and(|given| given.len() == bytes)
            );
            for most in [0, 1, bytes / 2, bytes - 1] {
                let less = Of::new(&format!("{format}.decode(b, {most})"), "");
                let (code, message) = less.of(&case.data).expect_err("too many");
                let s = if most == 1 { "" } else { "s" };
                let says = format!(
                    "`{format}.decode`: the data gives more than {most} byte{s}, which is `most`"
                );
                assert_eq!((code, message), (FailureCode::OutOfRange, says));
            }
        }
    }
}

/// `most` above what the place allows is no way past it, and none below 0 is taken.
#[test]
fn most_is_no_way_past_the_place_and_not_below_zero() {
    let data = packed(b'a', 3_000);
    let of = |value: &str| Of::new(value, ", \"limits\": {\"text\": 2000}").of(&data);
    let limit = Err((
        FailureCode::Limit,
        "the result is over the limit of 2000 bytes".to_owned(),
    ));
    assert_eq!(of("zstd.decode(b, most=2500)"), limit);
    assert_eq!(of("zstd.decode(b, most=9223372036854775807)"), limit);
    assert_eq!(of("zstd.decode(b, most=none)"), limit);
    let (code, _) = of("zstd.decode(b, most=2000)").expect_err("too many");
    assert_eq!(code, FailureCode::OutOfRange);
    let (code, message) = of("zstd.decode(b, most=len(b) - 1000)").expect_err("below 0");
    assert_eq!(
        (code, &*message),
        (FailureCode::BadInput, "`zstd.decode`: `most` is 0 or more")
    );
    // What passes the limit of the place is final, and what passes `most` is not.
    for (most, is_final) in [(2_500, true), (2_000, false)] {
        let value = format!("zstd.decode(b, most={most})");
        let of = Of::new(&value, ", \"limits\": {\"text\": 2000}");
        let failure = of.computed(&data).value.expect_err("too many");
        assert_eq!(failure.is_final, is_final, "{most}");
    }
}

/// What data counts: a unit for each 64 bytes of it, four for each 64 bytes of what it gives,
/// and 64 for each block. A use that runs out of them has not written what is left.
#[test]
fn what_is_read_and_written_counts() {
    let decode = Of::new("zstd.decode(b)", ", \"limits\": {\"text\": 100000000}");
    let units = |data: &[u8]| decode.computed(data).units;
    let none = units(&packed(0, 0));
    for (count, blocks) in [(1, 1), (64, 1), (65, 1), (128 << 10, 1), (1 << 20, 8)] {
        let data = packed(0, count);
        let of_data = data.len().div_ceil(64) as u64 - 1;
        let gives = 4 * count.div_ceil(64) as u64;
        assert_eq!(
            units(&data) - none,
            of_data + gives + 64 * (blocks - 1),
            "{count}"
        );
    }
    // 90 MiB would be 5,898,240 units, and the run has a thousandth of it.
    let few = Of::new(
        "zstd.decode(b)",
        ", \"limits\": {\"text\": 100000000}, \"units\": 6000",
    );
    let (code, message) = few.of(&packed(0, 90 << 20)).expect_err("out of units");
    assert_eq!(
        (code, &*message),
        (
            FailureCode::Limit,
            "the work passed the limit of 6000 units"
        )
    );
    // The same for deflate, whose blocks may give any number of bytes.
    for case in cases() {
        let Some((_, bytes)) = case.gives else {
            continue;
        };
        if bytes != 70_000 || case.format == "zstd" {
            continue;
        }
        let of = |units: u64| {
            let value = format!("{}.decode(b)", case.format);
            Of::new(&value, &format!(", \"units\": {units}")).of(&case.data)
        };
        assert!(of(6_000).is_ok());
        let (code, _) = of(4_000).expect_err("out of units");
        assert_eq!(code, FailureCode::Limit);
    }
}

/// A header that declares more than there is asks for no memory, and is no reason to fail
/// where the limit is not passed.
#[test]
fn a_length_that_is_declared_is_no_length() {
    let decode = Of::new("zstd.decode(b)", ", \"limits\": {\"text\": 1000000000000}");
    // A frame that declares 900,000,000,000 bytes and a window of 8 MiB, and has one.
    let mut data = vec![0x28, 0xB5, 0x2F, 0xFD, 0xC0, (23 - 10) << 3];
    data.extend(900_000_000_000_u64.to_le_bytes());
    data.extend([1 | 1 << 3, 0, 0, b'a']);
    let (code, message) = decode.of(&data).expect_err("another size");
    assert_eq!(code, FailureCode::BadInput);
    assert!(message.contains("breaks a rule of zstd"), "{message}");
}

#[test]
fn each_failure_says_what_is_wrong() {
    let hello = |format: &str| {
        let all = cases().into_iter();
        let gives = Some((sha256(b"hello, hello, hello"), 19));
        let mut of = all.filter(|case| case.format == format && case.gives == gives);
        of.next().expect("the data of a greeting").data
    };
    let with = |mut data: Vec<u8>, at: usize, byte: u8| {
        data[at] = byte;
        data
    };
    let gzip = hello("gzip");
    let last = gzip.len() - 1;
    for (format, data, says) in [
        (
            "gzip",
            b"PK\x03\x04".to_vec(),
            "the data does not begin as gzip does",
        ),
        (
            "gzip",
            b"\x1f".to_vec(),
            "the data breaks off before its end",
        ),
        ("gzip", Vec::new(), "the data breaks off before its end"),
        ("zlib", Vec::new(), "the data breaks off before its end"),
        ("zstd", Vec::new(), "the data breaks off before its end"),
        ("zlib", gzip.clone(), "the data does not begin as zlib does"),
        ("zstd", gzip.clone(), "the data does not begin as zstd does"),
        (
            "gzip",
            with(gzip.clone(), last, 9),
            "the data gives something else than its checksum says",
        ),
        (
            "gzip",
            with(gzip.clone(), last - 7, gzip[last - 7] ^ 1),
            "the data gives something else than its checksum says",
        ),
        (
            "gzip",
            with(gzip.clone(), 2, 7),
            "the data breaks a rule of gzip: its method is other than deflate",
        ),
        (
            "zlib",
            b"\x78\xbb\0\0\0\x01".to_vec(),
            "the data needs a dictionary, and there is none",
        ),
        (
            "zstd",
            b"\x28\xb5\x2f\xfd\x01\x68\x07".to_vec(),
            "the data needs a dictionary, and there is none",
        ),
        (
            "zstd",
            b"\x28\xb5\x2f\xfd\x00\x70".to_vec(),
            "the data needs a window of more than 8 MiB",
        ),
    ] {
        let (code, message) = decode(format).of(&data).expect_err(says);
        assert_eq!(
            (code, message),
            (FailureCode::BadInput, format!("`{format}.decode`: {says}"))
        );
    }
}

/// Each rule that data can break, with data that breaks it and no other before it. Most is the
/// shortest that was found among changed data, and all of it is refused by zlib and zstd too.
#[test]
fn each_rule_of_a_format_has_data_that_breaks_it() {
    let decoders = ["gzip", "zlib", "zstd"].map(|format| (format, decode(format)));
    for line in include_str!("unpacks-refused.jsonl").lines() {
        let format = field(line, "format").expect("format");
        let data = read_base64(&field(line, "data").expect("data")).expect("base64");
        let says = line.split_once("\"says\":\"").expect("says").1;
        let says = says.strip_suffix("\"}").expect("the end of the line");
        let of = decoders.iter().find(|(name, _)| *name == format);
        let given = of.expect("a format").1.of(&data);
        let (code, message) = given.expect_err(says);
        assert_eq!(code, FailureCode::BadInput, "{line}");
        assert_eq!(message, format!("`{format}.decode`: {says}"));
    }
}
