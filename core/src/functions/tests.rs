//! Each function with what it is given and what it gives, written as JSON.

use super::*;
use crate::failure::{Failure, FailureCode};
use crate::json::Json;
use crate::pack::Limits;
use crate::time::Ahead;
use crate::value::{Duration, Kind, Record, Text, Time};

fn free() -> Work {
    Work::new(None, Limits::default())
}

/// A value, written as JSON.
fn value(json: &str) -> Value {
    Value::of_json(&Json::read(json).expect(json), &mut free()).expect(json)
}

/// A value as JSON, on one line.
fn written(value: &Value) -> String {
    let mut out = String::new();
    data::write_json(value, None, false, &Ahead(0), &mut out, &mut free()).unwrap();
    out
}

fn call(name: &str, args: &[Value]) -> Fallible<Value> {
    function_named(name)
        .expect(name)
        .call(args, None, &Ahead(0), &mut free())
}

/// What a function gives for arguments that are written as JSON, as JSON, or the code
/// of its failure.
fn gives(name: &str, args: &[&str]) -> String {
    let args: Vec<Value> = args.iter().map(|arg| value(arg)).collect();
    match call(name, &args) {
        Ok(given) => written(&given),
        Err(failure) => failure.code.as_str().to_owned(),
    }
}

/// What a function gives where a function was written for `by`: with the keys that it
/// gave for the elements.
fn gives_by(name: &str, args: &[&str], keys: &str) -> String {
    let args: Vec<Value> = args.iter().map(|arg| value(arg)).collect();
    let Value::List(keys) = value(keys) else {
        panic!("{keys}")
    };
    match function_named(name)
        .expect(name)
        .call(&args, Some(&keys), &Ahead(0), &mut free())
    {
        Ok(given) => written(&given),
        Err(failure) => failure.code.as_str().to_owned(),
    }
}

#[test]
fn the_functions_of_texts() {
    assert_eq!(gives("len", &[r#""naïve""#]), "5");
    assert_eq!(gives("len", &["[1, 2, 3]"]), "3");
    assert_eq!(gives("len", &[r#"{"a": 1}"#]), "1");
    assert_eq!(gives("len", &["12"]), "wrong_kind");
    assert_eq!(gives("len", &["null"]), "not_there");
    for (json, kind) in [
        ("null", "none"),
        ("true", "bool"),
        ("1", "int"),
        ("1.5", "num"),
        (r#""a""#, "text"),
        ("[]", "list"),
        ("{}", "record"),
    ] {
        assert_eq!(gives("kind", &[json]), format!("\"{kind}\""));
    }
    assert_eq!(
        written(&call("kind", &[Value::Duration(Duration(1))]).unwrap()),
        r#""duration""#
    );
    assert_eq!(
        written(&call("kind", &[Value::Time(Time(0))]).unwrap()),
        r#""time""#
    );
    assert_eq!(gives("lower", &[r#""Straße ÄB""#]), r#""straße äb""#);
    assert_eq!(gives("upper", &[r#""straße äb""#]), r#""STRASSE ÄB""#);
    assert_eq!(gives("upper", &["1"]), "wrong_kind");
    assert_eq!(gives("trim", &[r#""  a b\n""#]), r#""a b""#);
    assert_eq!(gives("trim", &[r#""a""#]), r#""a""#);
    assert_eq!(
        gives("split", &[r#""a,b,,c""#, r#"",""#]),
        r#"["a", "b", "", "c"]"#
    );
    assert_eq!(gives("split", &[r#""  a b\tc\n""#]), r#"["a", "b", "c"]"#);
    assert_eq!(gives("split", &[r#""""#]), "[]");
    assert_eq!(gives("split", &[r#""""#, r#"",""#]), r#"[""]"#);
    assert_eq!(gives("split", &[r#""añb""#, r#""""#]), r#"["a", "ñ", "b"]"#);
    assert_eq!(gives("split", &[r#""a::b""#, r#""::""#]), r#"["a", "b"]"#);
    assert_eq!(gives("split", &[r#""a""#, "1"]), "wrong_kind");
    // The last of `max` parts is the rest, whatever stands between them.
    for (text, sep, max, parts) in [
        ("a=b=c", r#""=""#, 2, r#"["a", "b=c"]"#),
        ("a=b=c", r#""=""#, 3, r#"["a", "b", "c"]"#),
        ("a=b=c", r#""=""#, 9, r#"["a", "b", "c"]"#),
        ("a==", r#""=""#, 2, r#"["a", "="]"#),
        ("a", r#""=""#, 2, r#"["a"]"#),
        ("", r#""=""#, 2, r#"[""]"#),
        ("a::b::c", r#""::""#, 2, r#"["a", "b::c"]"#),
        (" a  b  c ", "null", 2, r#"["a", "b  c"]"#),
        (" a  b  c ", "null", 3, r#"["a", "b", "c"]"#),
        (" a  b  c ", "null", 4, r#"["a", "b", "c"]"#),
        ("  ", "null", 2, "[]"),
        ("añb", r#""""#, 2, r#"["a", "ñb"]"#),
        ("añb", r#""""#, 3, r#"["a", "ñ", "b"]"#),
        ("añb", r#""""#, 4, r#"["a", "ñ", "b"]"#),
        ("", r#""""#, 2, "[]"),
    ] {
        let given = [format!("{text:?}"), sep.to_owned(), max.to_string()];
        let given: Vec<&str> = given.iter().map(String::as_str).collect();
        assert_eq!(gives("split", &given), parts, "{given:?}");
        // With as many parts as there are, it is what it is without a most.
        let given = [given[0], sep, "9223372036854775807"];
        assert_eq!(
            gives("split", &given),
            gives("split", &given[..2]),
            "{given:?}"
        );
    }
    for max in ["1", "0", "-1"] {
        assert_eq!(gives("split", &[r#""a=b""#, r#""=""#, max]), "out_of_range");
    }
    // Of two that are wrong the first is told, as of every function.
    assert_eq!(gives("split", &[r#""a=b""#, "1", "0"]), "wrong_kind");
    assert_eq!(gives("split", &[r#""a=b""#, "1", r#""2""#]), "wrong_kind");
    for (name, text, part, rest) in [
        ("strip_prefix", "v1.2", "v", "1.2"),
        ("strip_prefix", "vv1", "v", "v1"),
        ("strip_prefix", "1.2", "v", "1.2"),
        ("strip_prefix", "a", "", "a"),
        ("strip_prefix", "ñ", "ñ", ""),
        ("strip_suffix", "a.rs.rs", ".rs", "a.rs"),
        ("strip_suffix", "a.rs", ".r", "a.rs"),
        ("strip_suffix", "a", "", "a"),
        ("strip_suffix", "a", "ba", "a"),
    ] {
        let given = [format!("{text:?}"), format!("{part:?}")];
        assert_eq!(
            gives(name, &[&given[0], &given[1]]),
            format!("{rest:?}"),
            "{name} {given:?}"
        );
    }
    assert_eq!(gives("strip_prefix", &["1", r#""v""#]), "wrong_kind");
    assert_eq!(
        gives("join", &[r#"["zsh", "nvim"]"#, r#"", ""#]),
        r#""zsh, nvim""#
    );
    assert_eq!(gives("join", &[r#"["a", "b"]"#]), r#""ab""#);
    assert_eq!(
        gives("join", &[r#"["a", 1, 2.5, true]"#, r#""-""#]),
        r#""a-1-2.5-true""#
    );
    assert_eq!(gives("join", &["[]", r#"",""#]), r#""""#);
    assert_eq!(gives("join", &[r#"["a", null]"#]), "not_there");
    assert_eq!(gives("join", &[r#""ab""#]), "wrong_kind");
    assert_eq!(
        gives("lines", &[r#""a\nb\r\n\nc\n""#]),
        r#"["a", "b", "", "c"]"#
    );
    assert_eq!(gives("lines", &[r#""""#]), "[]");
    assert_eq!(
        gives("replace", &[r#""a-b-c""#, r#""-""#, r#""+""#]),
        r#""a+b+c""#
    );
    assert_eq!(
        gives("replace", &[r#""aaa""#, r#""aa""#, r#""b""#]),
        r#""ba""#
    );
    assert_eq!(
        gives("replace", &[r#""abc""#, r#""x""#, r#""y""#]),
        r#""abc""#
    );
    assert_eq!(
        gives("replace", &[r#""abc""#, r#""""#, r#""y""#]),
        "bad_input"
    );
    assert_eq!(gives("text", &["12"]), r#""12""#);
    assert_eq!(gives("text", &["0.5"]), r#""0.5""#);
    assert_eq!(gives("text", &["2.0"]), r#""2.0""#);
    assert_eq!(gives("text", &["true"]), r#""true""#);
    assert_eq!(gives("text", &[r#""a""#]), r#""a""#);
    assert_eq!(gives("text", &["null"]), "not_there");
    assert_eq!(gives("text", &["[1]"]), "wrong_kind");
    assert_eq!(
        written(&call("text", &[Value::Duration(Duration(90 * Duration::MINUTE))]).unwrap()),
        r#""90m""#
    );
}

#[test]
fn a_part_of_a_text_and_of_a_list() {
    let job = r#"["zsh", "nvim"]"#;
    assert_eq!(gives("slice", &[job, "0", "20"]), job);
    assert_eq!(gives("slice", &[job, "1"]), r#"["nvim"]"#);
    assert_eq!(gives("slice", &[job, "-1"]), r#"["nvim"]"#);
    assert_eq!(gives("slice", &[job, "0", "-1"]), r#"["zsh"]"#);
    assert_eq!(gives("slice", &[job, "5"]), "[]");
    assert_eq!(gives("slice", &[job, "1", "0"]), "[]");
    assert_eq!(gives("slice", &[job, "-9", "9"]), job);
    assert_eq!(gives("slice", &[r#""naïve""#, "1", "3"]), r#""aï""#);
    assert_eq!(gives("slice", &[r#""naïve""#, "-2"]), r#""ve""#);
    assert_eq!(gives("slice", &[r#""naïve""#, "0", "99"]), r#""naïve""#);
    assert_eq!(gives("slice", &[r#""abc""#, "1", "2"]), r#""b""#);
    assert_eq!(gives("slice", &[r#""abc""#, "3"]), r#""""#);
    assert_eq!(gives("slice", &["12", "0"]), "wrong_kind");
    assert_eq!(gives("slice", &[job, "null"]), "not_there");
    assert_eq!(gives("slice", &[job, "0", r#""2""#]), "wrong_kind");
}

#[test]
fn a_text_is_a_whole_number_by_its_digits() {
    for (text, int) in [
        ("4", 4),
        ("-4", -4),
        (" +4\n", 4),
        ("2.0", 2),
        ("1e3", 1000),
        ("1.25e2", 125),
        ("1200e-2", 12),
        ("-0.0", 0),
        ("9007199254740993.0", 9_007_199_254_740_993),
        ("9223372036854775807.0", i64::MAX),
        ("-9223372036854775808.000", i64::MIN),
    ] {
        assert_eq!(whole_number(text), Some(int), "{text}");
    }
    for text in [
        "1.9",
        "-0.5",
        "1.25e1",
        "1201e-2",
        "1e-1",
        "1e-99999999999999999999",
        "4503599627370496.5",
        "9223372036854775807.5",
        "9223372036854775808",
        "-9223372036854775809",
        "1e19",
        "",
        "-",
        "5.",
        ".5",
        "1e",
        "0x10",
        "4 4",
        "inf",
    ] {
        assert_eq!(whole_number(text), None, "{text}");
    }
}

#[test]
fn the_functions_of_numbers() {
    assert_eq!(gives("int", &["3.9"]), "3");
    assert_eq!(gives("int", &["-3.9"]), "-3");
    assert_eq!(gives("int", &[r#"" 42\n""#]), "42");
    assert_eq!(gives("int", &[r#""-007""#]), "-7");
    assert_eq!(gives("int", &[r#""3.7""#]), "3");
    assert_eq!(gives("int", &[r#""1e3""#]), "1000");
    assert_eq!(gives("int", &[r#""x""#]), "bad_input");
    assert_eq!(gives("int", &[r#""""#]), "bad_input");
    assert_eq!(gives("int", &[r#""12a""#]), "bad_input");
    assert_eq!(gives("int", &[r#""0x10""#]), "bad_input");
    assert_eq!(gives("int", &[r#""1_000""#]), "bad_input");
    assert_eq!(gives("int", &["1e30"]), "out_of_range");
    assert_eq!(gives("int", &[r#""99999999999999999999""#]), "bad_input");
    // No digit is lost on the way, as it is where the text is read as a num first.
    for (text, int) in [
        ("9007199254740993.9", "9007199254740993"),
        ("4503599627370496.5", "4503599627370496"),
        ("9223372036854775807.9", "9223372036854775807"),
        ("-9223372036854775808.9", "-9223372036854775808"),
        ("9.223372036854775807e18", "9223372036854775807"),
        ("-92233720368547758080e-1", "-9223372036854775808"),
        ("12.5e1", "125"),
        ("12.5e-1", "1"),
        ("12.5e-2", "0"),
        ("-12.5E+3", "-12500"),
        ("-0.9", "0"),
        ("0e99999999999999999999", "0"),
        ("0.00e19", "0"),
        ("0.01e2", "1"),
        ("7e-99999999999999999999", "0"),
        ("000000000000000000000001", "1"),
        ("9223372036854775808", "bad_input"),
        ("-9223372036854775809", "bad_input"),
        ("-9223372036854776000.0", "bad_input"),
        ("1e19", "bad_input"),
        ("1e400", "bad_input"),
        ("7e99999999999999999999", "bad_input"),
        ("18446744073709551617", "bad_input"),
    ] {
        assert_eq!(gives("int", &[&format!("\"{text}\"")]), int, "{text}");
    }
    assert_eq!(gives("int", &["true"]), "wrong_kind");
    assert_eq!(gives("num", &["3"]), "3.0");
    assert_eq!(gives("num", &[r#""2.50""#]), "2.5");
    assert_eq!(gives("num", &[r#""+1e-3""#]), "0.001");
    assert_eq!(gives("num", &[r#"".5""#]), "bad_input");
    assert_eq!(gives("num", &[r#""5.""#]), "bad_input");
    assert_eq!(gives("num", &[r#""inf""#]), "bad_input");
    assert_eq!(gives("num", &[r#""nan""#]), "bad_input");
    assert_eq!(gives("num", &[r#""1e999""#]), "bad_input");
    assert_eq!(gives("num", &["null"]), "not_there");
    assert_eq!(gives("bool", &[r#""""#]), "false");
    assert_eq!(gives("bool", &["[0]"]), "true");
    assert_eq!(gives("abs", &["-3"]), "3");
    assert_eq!(gives("abs", &["-0.5"]), "0.5");
    assert_eq!(gives("abs", &["-9223372036854775808"]), "out_of_range");
    assert_eq!(gives("abs", &[r#""-1""#]), "wrong_kind");
}

#[test]
fn a_number_rounded() {
    // Without `digits`, the nearest whole number as an int, a half away from 0.
    for (num, rounded) in [
        ("2.5", "3"),
        ("-2.5", "-3"),
        ("0.5", "1"),
        ("2.4", "2"),
        ("-0.4", "0"),
        ("7", "7"),
    ] {
        assert_eq!(gives("round", &[num]), rounded, "{num}");
    }
    assert_eq!(gives("round", &["1e30"]), "out_of_range");
    // With `digits`, a num stays a num. It is rounded by the digits that it has: 2.675
    // and 1.005 are a little less than they are written, and 0.125 is what it is.
    for (num, digits, rounded) in [
        ("2.675", "2", "2.67"),
        ("1.005", "2", "1.0"),
        ("0.125", "2", "0.13"),
        ("-0.125", "2", "-0.13"),
        ("2.5", "0", "3.0"),
        ("1.45", "1", "1.4"),
        ("0.25", "1", "0.3"),
        ("3.14159", "3", "3.142"),
        ("9.99", "1", "10.0"),
        ("0.04", "1", "0.0"),
        ("1234.5", "-2", "1200.0"),
        ("1250.0", "-2", "1300.0"),
        ("49.0", "-2", "0.0"),
        ("50.0", "-2", "100.0"),
        ("1.5", "5", "1.5"),
        ("1e300", "2", "1e+300"),
        ("1e-10", "3", "0.0"),
        ("5e-324", "400", "5e-324"),
    ] {
        assert_eq!(gives("round", &[num, digits]), rounded, "{num} at {digits}");
    }
    for (int, digits, rounded) in [
        ("1234", "2", "1234"),
        ("1250", "-2", "1300"),
        ("-1250", "-2", "-1300"),
        ("1249", "-2", "1200"),
        ("5", "-1", "10"),
        ("4", "-1", "0"),
        ("7", "-30", "0"),
    ] {
        assert_eq!(gives("round", &[int, digits]), rounded, "{int} at {digits}");
    }
    assert_eq!(
        gives("round", &["9223372036854775807", "-1"]),
        "out_of_range"
    );
    assert_eq!(gives("round", &["1.7e308", "-308"]), "out_of_range");
    assert_eq!(gives("round", &[r#""2.5""#]), "wrong_kind");
    assert_eq!(gives("round", &["2.5", "1.0"]), "wrong_kind");
}

#[test]
fn the_whole_numbers_beside_a_number() {
    for (number, floor, ceil) in [
        ("2.5", "2", "3"),
        ("-2.5", "-3", "-2"),
        ("2.0", "2", "2"),
        ("0.4", "0", "1"),
        ("-0.4", "-1", "0"),
        ("7", "7", "7"),
        ("-7", "-7", "-7"),
        (
            "9223372036854775807",
            "9223372036854775807",
            "9223372036854775807",
        ),
        // The least int is a num too, and the greatest num below 2^63 is an int.
        (
            "-9223372036854775808.0",
            "-9223372036854775808",
            "-9223372036854775808",
        ),
        (
            "9223372036854774784.0",
            "9223372036854774784",
            "9223372036854774784",
        ),
    ] {
        assert_eq!(gives("floor", &[number]), floor, "{number}");
        assert_eq!(gives("ceil", &[number]), ceil, "{number}");
    }
    for past in ["1e30", "-1e30", "9223372036854775808.0"] {
        assert_eq!(gives("floor", &[past]), "out_of_range", "{past}");
        assert_eq!(gives("ceil", &[past]), "out_of_range", "{past}");
    }
    for other in [r#""2.5""#, "true", "[2.5]"] {
        assert_eq!(gives("floor", &[other]), "wrong_kind", "{other}");
        assert_eq!(gives("ceil", &[other]), "wrong_kind", "{other}");
    }
}

#[test]
fn a_number_at_a_power() {
    for (x, y, power) in [
        // An int at a power that is not below 0 is an int, each digit of it.
        ("2", "10", "1024"),
        ("-2", "3", "-8"),
        ("7", "0", "1"),
        ("0", "0", "1"),
        ("0", "5", "0"),
        ("10", "18", "1000000000000000000"),
        ("2", "62", "4611686018427387904"),
        ("-2", "63", "-9223372036854775808"),
        ("1", "9223372036854775807", "1"),
        ("0", "9223372036854775807", "0"),
        ("-1", "9223372036854775807", "-1"),
        ("-1", "9223372036854775806", "1"),
        ("-1", "4294967297", "-1"),
        // Below 0 it is a num.
        ("2", "-1", "0.5"),
        ("10", "-2", "0.01"),
        ("10", "-3", "0.001"),
        ("3", "-5", "0.00411522633744856"),
        ("1", "-5", "1.0"),
        ("-2", "-3", "-0.125"),
        ("10", "-400", "0.0"),
        ("1", "-9223372036854775808", "1.0"),
        ("-1", "-9007199254740991", "-1.0"),
        // The nums are even from 2^53 on, and this int is taken as the nearest.
        ("-1", "-9223372036854775807", "1.0"),
        ("-1", "-9223372036854775808", "1.0"),
        ("2", "-9223372036854775808", "0.0"),
        // A num is a num.
        ("1.5", "2", "2.25"),
        ("-1.5", "3", "-3.375"),
        ("2.0", "10", "1024.0"),
        ("2.5", "0", "1.0"),
        ("0.0", "0", "1.0"),
        ("0.0", "3", "0.0"),
        ("0.5", "-2", "4.0"),
        ("10.0", "-3", "0.001"),
        ("1.1", "2", "1.2100000000000002"),
        ("1.1", "3", "1.3310000000000004"),
        ("1.0000001", "5", "1.0000005000001002"),
        ("0.1", "3", "0.0010000000000000002"),
        ("0.1", "-3", "999.9999999999999"),
        ("2.5", "7", "610.3515625"),
        ("3.0", "40", "12157665459056929000.0"),
        ("3.0", "-40", "8.225263339969959e-20"),
        // Multiplied out by squares, each of these is off by some last digits.
        ("1.1", "10", "2.5937424601000023"),
        ("1.1", "13", "3.452271214393104"),
        ("1.7", "13", "990.4578032905933"),
        ("1.1", "100", "13780.61233982238"),
        ("1.05", "20", "2.653297705144422"),
        ("10.0", "-400", "0.0"),
        ("1e-200", "2", "0.0"),
        // The least num above 0 is 2.0 at -1074.
        ("2.0", "-1023", "1.1125369292536007e-308"),
        ("2.0", "-1024", "5.562684646268003e-309"),
        ("2", "-1024", "5.562684646268003e-309"),
        ("2.0", "-1074", "5e-324"),
        ("2.0", "-1075", "0.0"),
        ("-2.0", "-1073", "-1e-323"),
        ("10.0", "-320", "1e-320"),
        ("1e200", "-3", "0.0"),
        // A power that is a num gives a num, for ints as well.
        ("2", "2.0", "4.0"),
        ("2", "0.5", "1.4142135623730951"),
        ("2.0", "-0.5", "0.7071067811865476"),
        ("8", "1.5", "22.627416997969522"),
        ("1.5", "2.5", "2.7556759606310752"),
        ("1000", "-0.3333333333333333", "0.10000000000000002"),
        ("-1.5", "3.0", "-3.375"),
        ("-2", "2.0", "4.0"),
        ("0", "0.5", "0.0"),
        ("0", "0.0", "1.0"),
        ("-7.5", "0.0", "1.0"),
        ("1", "1e300", "1.0"),
        ("-1", "1e300", "1.0"),
        ("0.5", "1e300", "0.0"),
        // Just between two nums, and the last bit of what is given is 0.
        ("1.5874099731445312", "3", "4.000067440246113"),
        ("2.5198704228387214", "1.5", "4.000067440246113"),
    ] {
        assert_eq!(gives("pow", &[x, y]), power, "{x} at {y}");
    }
    for (x, y) in [
        ("2", "63"),
        ("10", "19"),
        ("3", "4294967296"),
        ("-2", "9223372036854775807"),
        ("10.0", "400"),
        ("-10.0", "401"),
        // 1 divided by 0.
        ("0", "-1"),
        ("0.0", "-1"),
        ("0", "-0.5"),
        ("1e-200", "-2"),
        ("2", "1e300"),
        // The root of a number below 0, and what is no whole power of one.
        ("-8", "1.5"),
        ("-2.0", "0.5"),
    ] {
        assert_eq!(gives("pow", &[x, y]), "out_of_range", "{x} at {y}");
    }
    for (x, y) in [(r#""2""#, "2"), ("true", "2"), ("2.0", r#""2""#)] {
        assert_eq!(gives("pow", &[x, y]), "wrong_kind", "{x} at {y}");
    }
}

/// 1 divided by a power of 2 is a power of 0.5, down to the least `num` and past it.
#[test]
fn a_power_below_0_is_exact_for_the_powers_of_2() {
    for power in 1..1200 {
        let below = gives("pow", &["2.0", &format!("-{power}")]);
        assert_eq!(below, gives("pow", &["0.5", &power.to_string()]), "{power}");
    }
}

#[test]
fn an_int_in_the_digits_of_a_base() {
    let ones_place = format!("\"-1{}\"", "0".repeat(63));
    for (int, base, text) in [
        ("255", "16", r#""ff""#),
        ("-255", "16", r#""-ff""#),
        ("0", "2", r#""0""#),
        ("5", "2", r#""101""#),
        ("8", "8", r#""10""#),
        ("1234", "10", r#""1234""#),
        ("35", "36", r#""z""#),
        ("36", "36", r#""10""#),
        ("9223372036854775807", "16", r#""7fffffffffffffff""#),
        ("9223372036854775807", "36", r#""1y2p0ij32e8e7""#),
        ("-9223372036854775808", "36", r#""-1y2p0ij32e8e8""#),
        ("-9223372036854775808", "2", ones_place.as_str()),
    ] {
        assert_eq!(gives("text", &[int, base]), text, "{int} in {base}");
        // What was written is read back as the same int.
        assert_eq!(gives("int", &[text, base]), int, "{text} in {base}");
    }
    for (text, base, int) in [
        (r#""FF""#, "16", "255"),
        (r#""+ff""#, "16", "255"),
        (r#""-0""#, "16", "0"),
        (r#"" 101\n""#, "2", "5"),
        (r#""Zz""#, "36", "1295"),
        (r#""777""#, "8", "511"),
        (r#""007""#, "10", "7"),
        // A letter that is a digit of the base is no exponent.
        (r#""1e3""#, "16", "483"),
        (r#""-8000000000000000""#, "16", "-9223372036854775808"),
    ] {
        assert_eq!(gives("int", &[text, base]), int, "{text} in {base}");
    }
    for (text, base) in [
        (r#""""#, "16"),
        (r#""-""#, "16"),
        (r#""0x10""#, "16"),
        (r#""12""#, "2"),
        (r#""f f""#, "16"),
        (r#""1_0""#, "10"),
        (r#""1.5""#, "10"),
        (r#""1e3""#, "10"),
        (r#""--1""#, "10"),
        (r#""１""#, "10"),
        // Past the range of an int, by one.
        (r#""8000000000000000""#, "16"),
        (r#""-8000000000000001""#, "16"),
    ] {
        assert_eq!(gives("int", &[text, base]), "bad_input", "{text} in {base}");
    }
    // A base is from 2 to 36, and it is looked at before the value.
    for base in ["1", "37", "0", "-16", "9223372036854775807"] {
        assert_eq!(gives("int", &[r#""1""#, base]), "out_of_range", "{base}");
        assert_eq!(gives("text", &["1", base]), "out_of_range", "{base}");
        assert_eq!(gives("int", &["1", base]), "out_of_range", "{base}");
    }
    for base in [r#""16""#, "16.0", "true"] {
        assert_eq!(gives("int", &[r#""1""#, base]), "wrong_kind", "{base}");
        assert_eq!(gives("text", &["1", base]), "wrong_kind", "{base}");
    }
    // With a base, `int` reads a text alone and `text` writes an int alone.
    for other in ["255", "2.5", "true"] {
        assert_eq!(gives("int", &[other, "16"]), "wrong_kind", "{other}");
    }
    for other in [r#""ff""#, "2.5", "true", "[1]"] {
        assert_eq!(gives("text", &[other, "16"]), "wrong_kind", "{other}");
    }
    // A base that is `none` is one that is left out.
    assert_eq!(gives("int", &[r#""12""#, "null"]), "12");
    assert_eq!(gives("int", &["3.9", "null"]), "3");
    assert_eq!(gives("text", &["2.5", "null"]), r#""2.5""#);
}

#[test]
fn a_number_with_so_many_digits() {
    // What `text` gives for a value with `digits` and with `whole`, `null` for none.
    for (x, digits, whole, text) in [
        ("3.42", "3", "null", "3.420"),
        ("3.42", "1", "null", "3.4"),
        ("3.42", "0", "null", "3"),
        ("3", "3", "null", "3.000"),
        ("3", "0", "null", "3"),
        // A half goes away from 0, on the digits that the number has.
        ("2.5", "0", "null", "3"),
        ("-2.5", "0", "null", "-3"),
        ("0.125", "2", "null", "0.13"),
        ("2.675", "2", "null", "2.67"),
        ("9.999", "2", "null", "10.00"),
        ("0.5", "0", "null", "1"),
        ("0.4", "0", "null", "0"),
        // No sign before zeros alone.
        ("-0.001", "2", "null", "0.00"),
        ("-0.4", "0", "null", "0"),
        ("-0.0", "1", "null", "0.0"),
        ("-0.005", "2", "null", "-0.01"),
        // No exponent, however large or small the number is.
        ("1e21", "1", "null", "1000000000000000000000.0"),
        ("1e-7", "8", "null", "0.00000010"),
        ("1e-7", "2", "null", "0.00"),
        ("1e23", "0", "null", "99999999999999991611392"),
        ("0.1", "20", "null", "0.10000000000000000555"),
        // Zeros before it, which are counted after the rounding and without the sign.
        ("7", "null", "2", "07"),
        ("-7", "null", "2", "-07"),
        ("0", "null", "3", "000"),
        ("123", "null", "2", "123"),
        ("3.5", "null", "3", "003.5"),
        ("-3.0", "null", "2", "-03.0"),
        ("-0.0", "null", "2", "00.0"),
        ("1e21", "null", "2", "1000000000000000000000.0"),
        ("1.5e-7", "null", "2", "00.00000015"),
        ("123456.75", "null", "2", "123456.75"),
        ("1e23", "null", "1", "100000000000000000000000.0"),
        ("9.999", "2", "2", "10.00"),
        ("9.5", "0", "3", "010"),
        ("-0.001", "2", "2", "00.00"),
        ("5", "2", "2", "05.00"),
        ("-9223372036854775808", "1", "20", "-09223372036854775808.0"),
    ] {
        assert_eq!(
            gives("text", &[x, "null", digits, whole]),
            format!("\"{text}\""),
            "{x}, {digits} digits, {whole} whole"
        );
    }
    // With a base, the digits are those of the base.
    for (int, base, whole, text) in [
        ("10", "16", "2", "0a"),
        ("-10", "16", "2", "-0a"),
        ("5", "2", "8", "00000101"),
        ("255", "16", "1", "ff"),
        ("0", "2", "2", "00"),
    ] {
        let written = gives("text", &[int, base, "null", whole]);
        assert_eq!(written, format!("\"{text}\""), "{int} in {base}");
    }
    // What `round` gives has the same digits.
    for num in ["2.675", "-1.005", "0.05", "1234.5678", "1e-3", "0.99999"] {
        for digits in 1..6 {
            let digits = digits.to_string();
            let rounded = value(&gives("round", &[num, &digits]));
            let of_rounded = call("text", &[rounded, Value::None, value(&digits)]);
            let of_itself = gives("text", &[num, "null", &digits]);
            assert_eq!(written(&of_rounded.unwrap()), of_itself, "{num} {digits}");
        }
    }
    for (args, code) in [
        (["1", "null", "-1", "null"], "out_of_range"),
        (["1", "null", "null", "0"], "out_of_range"),
        (["1", "null", "null", "-3"], "out_of_range"),
        (["1", "16", "2", "null"], "bad_arguments"),
        (["\"1\"", "null", "2", "null"], "wrong_kind"),
        (["true", "null", "null", "2"], "wrong_kind"),
        (["null", "null", "2", "null"], "not_there"),
        (["2.5", "16", "null", "2"], "wrong_kind"),
        (["1", "null", "1.0", "null"], "wrong_kind"),
        (["1", "null", "null", "\"2\""], "wrong_kind"),
        // The length is known before the text is made.
        (["1", "null", "9223372036854775807", "null"], "limit"),
        (
            ["1.5", "null", "9223372036854775807", "9223372036854775807"],
            "limit",
        ),
        (["1", "2", "null", "9223372036854775807"], "limit"),
    ] {
        assert_eq!(gives("text", &args), code, "{args:?}");
    }
}

#[test]
fn a_text_of_a_width() {
    for (args, text) in [
        (&["\"ab\"", "5"][..], "ab   "),
        (&["\"ab\"", "5", "null"], "ab   "),
        (&["\"ab\"", "5", "false"], "ab   "),
        (&["\"ab\"", "5", "true"], "   ab"),
        (&["\"\"", "2"], "  "),
        // As it is, where it has the width or more, whatever the width is.
        (&["\"ab\"", "2"], "ab"),
        (&["\"ab\"", "1", "true"], "ab"),
        (&["\"ab\"", "0"], "ab"),
        (&["\"ab\"", "-9223372036854775808"], "ab"),
        // Characters are counted, as `len` counts them: not bytes, and not cells.
        (&["\"é中\"", "4"], "é中  "),
        (&["\"é中\"", "3", "true"], " é中"),
    ] {
        assert_eq!(gives("pad", args), format!("\"{text}\""), "{args:?}");
    }
    for (args, code) in [
        (&["1", "2"][..], "wrong_kind"),
        (&["\"a\"", "2.0"], "wrong_kind"),
        (&["\"a\"", "2", "\"0\""], "wrong_kind"),
        (&["\"a\"", "2", "1"], "wrong_kind"),
        (&["\"a\"", "null"], "not_there"),
        (&["null", "2"], "not_there"),
        (&["\"a\"", "9223372036854775807"], "limit"),
        (&["\"é\"", "9223372036854775807", "true"], "limit"),
    ] {
        assert_eq!(gives("pad", args), code, "{args:?}");
    }
    // The text that is made is counted, and may be as long as a text may be.
    let mut small = Work::new(
        None,
        Limits {
            text: 128,
            ..Limits::default()
        },
    );
    let mut pad = |width: i64| {
        let args = [Value::text("é"), Value::Int(width)];
        let function = function_named("pad").expect("pad");
        function.call(&args, None, &Ahead(0), &mut small)
    };
    assert!(pad(127).is_ok());
    assert_eq!(pad(128).unwrap_err().code.as_str(), "limit");
    // One unit to go through the text each time, and two for the 128 bytes.
    assert_eq!(small.units(), 1 + 2 + 1);
}

#[test]
fn the_bits_of_a_number() {
    const LEAST: &str = "-9223372036854775808";
    const MOST: &str = "9223372036854775807";
    for (name, x, with, bits) in [
        ("bit.and", "12", "10", "8"),
        ("bit.or", "12", "10", "14"),
        ("bit.xor", "12", "10", "6"),
        ("bit.and", "-1", "255", "255"),
        ("bit.or", LEAST, MOST, "-1"),
        ("bit.xor", "-1", MOST, LEAST),
        ("bit.left", "1", "0", "1"),
        ("bit.left", "1", "4", "16"),
        ("bit.left", "-3", "2", "-12"),
        // The 64 bits are moved as they are: the highest is reached, and what goes past
        // it is gone.
        ("bit.left", "1", "63", LEAST),
        ("bit.left", "3", "63", LEAST),
        ("bit.left", "2", "63", "0"),
        ("bit.left", MOST, "1", "-2"),
        ("bit.left", LEAST, "1", "0"),
        ("bit.right", "9", "2", "2"),
        ("bit.right", "9", "63", "0"),
        // The sign stays.
        ("bit.right", "-8", "1", "-4"),
        ("bit.right", "-1", "63", "-1"),
        ("bit.right", LEAST, "63", "-1"),
    ] {
        assert_eq!(gives(name, &[x, with]), bits, "{name}({x}, {with})");
    }
    assert_eq!(gives("bit.not", &["0"]), "-1");
    assert_eq!(gives("bit.not", &[MOST]), LEAST);
    for name in ["bit.left", "bit.right"] {
        for places in ["-1", "64", "4294967296", LEAST, MOST] {
            assert_eq!(gives(name, &["0", places]), "out_of_range", "{places}");
        }
    }
    // A num has no bits that a file could ask for, nor has a truth.
    for name in ["bit.and", "bit.or", "bit.xor", "bit.left", "bit.right"] {
        assert_eq!(gives(name, &["1.0", "1"]), "wrong_kind", "{name}");
        assert_eq!(gives(name, &["1", "1.0"]), "wrong_kind", "{name}");
    }
    assert_eq!(gives("bit.not", &["true"]), "wrong_kind");
}

#[test]
fn a_number_in_a_base_is_counted() {
    let units = |name: &str, args: &[Value]| {
        let mut work = free();
        function_named(name)
            .expect(name)
            .call(args, None, &Ahead(0), &mut work)
            .expect(name);
        work.units()
    };
    // A text that is read is counted by its length: a unit for each 64 bytes.
    let long = Value::text(format!("{}ff", " ".repeat(64 * 100)));
    assert_eq!(
        units("int", &[long, Value::Int(16)]) - units("int", &[Value::text("ff"), Value::Int(16)]),
        100
    );
    // A text that is written is counted too, and is no longer than a text may be.
    assert_eq!(units("text", &[Value::Int(255), Value::Int(16)]), 1);
    let mut small = Work::new(
        None,
        Limits {
            text: 8,
            ..Limits::default()
        },
    );
    let written = function_named("text").expect("text").call(
        &[Value::Int(i64::MIN), Value::Int(2)],
        None,
        &Ahead(0),
        &mut small,
    );
    assert_eq!(written.unwrap_err().code.as_str(), "limit");
}

#[test]
fn what_is_refused_with_a_base_says_why() {
    let says = |name: &str, args: &[&str]| {
        let args: Vec<Value> = args.iter().map(|arg| value(arg)).collect();
        call(name, &args).expect_err(name).message.clone()
    };
    assert_eq!(
        says("int", &[r#""8000000000000000""#, "16"]),
        "`int`: the number of the text is past the range of an int"
    );
    assert_eq!(
        says("int", &[r#""-8000000000000001""#, "16"]),
        "`int`: the number of the text is past the range of an int"
    );
    assert_eq!(
        says("int", &[r#""0x10""#, "16"]),
        "`int`: the text is no number in that base"
    );
    assert_eq!(
        says("int", &["255", "16"]),
        "`int` with a `base` takes a text as `x`, and this is an int"
    );
    assert_eq!(
        says("text", &["2.5", "16"]),
        "`text` with a `base` takes an int as `x`, and this is a num"
    );
    assert_eq!(says("text", &["1", "37"]), "`text`: a base is from 2 to 36");
    assert_eq!(
        says("pow", &["2", "63"]),
        "`pow`: the power is past the range of its kind"
    );
    assert_eq!(
        says("ceil", &["1e30"]),
        "`ceil`: the whole number is past the range of an int"
    );
}

#[test]
fn the_first_place_of_a_part_and_of_an_element() {
    let find = |x: &str, what: &str| gives("find", &[x, what]);
    let from = |x: &str, what: &str, from: &str| gives("find", &[x, what, from]);
    assert_eq!(find(r#""a=1;b=2""#, r#"";""#), "3");
    assert_eq!(from(r#""a=1;b=2""#, r#""=""#, "4"), "5");
    assert_eq!(find(r#""abc""#, r#""abc""#), "0");
    // The places of a text are those of its characters, and are counted from its start.
    assert_eq!(from(r#""é,é""#, r#""é""#, "1"), "2");
    assert_eq!(from(r#""日本語日本""#, r#""日""#, "-2"), "3");
    assert_eq!(from(r#""日本語日本""#, r#""本""#, "-9"), "1");
    // The first byte of `é` and of `è` is the same, and neither stands in the other.
    assert_eq!(find(r#""è""#, r#""é""#), "not_there");
    for (x, what, at) in [
        (r#""a,b,c""#, r#"",""#, ["-2", "3"]),
        (r#""abc""#, r#""c""#, ["-9", "2"]),
        (r#""abc""#, r#""a""#, ["1", "not_there"]),
        (r#""abc""#, r#""c""#, ["2", "2"]),
        (r#""abc""#, r#""c""#, ["3", "not_there"]),
        (r#""abc""#, r#""c""#, ["9223372036854775807", "not_there"]),
        (r#""abc""#, r#""a""#, ["-9223372036854775808", "0"]),
        (r#""éa""#, r#""a""#, ["9223372036854775807", "not_there"]),
        ("[1, 2, 1]", "1", ["1", "2"]),
        ("[1, 2, 1]", "1", ["-1", "2"]),
        ("[1, 2, 1]", "2", ["-9", "1"]),
        ("[1, 2, 1]", "2", ["2", "not_there"]),
        ("[1, 2, 1]", "2", ["9", "not_there"]),
    ] {
        assert_eq!(from(x, what, at[0]), at[1], "find({x}, {what}, {})", at[0]);
    }
    // Parts may overlap.
    assert_eq!(from(r#""aaa""#, r#""aa""#, "1"), "1");
    assert_eq!(find(r#""ab""#, r#""abc""#), "not_there");
    assert_eq!(find(r#""""#, r#""a""#), "not_there");
    // An element is one that `==` holds for.
    assert_eq!(find(r#"["a", "", "b"]"#, r#""""#), "1");
    assert_eq!(find("[1, 2.0]", "2"), "1");
    assert_eq!(find("[[1], []]", "[]"), "1");
    assert_eq!(find("[1, null]", "null"), "1");
    assert_eq!(find("[]", "1"), "not_there");
    // Nothing stands everywhere, wherever it is sought from.
    assert_eq!(from(r#""abc""#, r#""""#, "9"), "bad_input");
    // The kinds of all three come first.
    assert_eq!(from(r#""abc""#, r#""""#, r#""a""#), "wrong_kind");
    assert_eq!(find(r#""abc""#, "1"), "wrong_kind");
    assert_eq!(find(r#""abc""#, "null"), "not_there");
    assert_eq!(find("null", r#""a""#), "not_there");
    assert_eq!(find("12", "1"), "wrong_kind");
    // A field has no place, and the message says what is asked instead.
    let failure = call("find", &[value(r#"{"a": 1}"#), value(r#""a""#)]).unwrap_err();
    assert_eq!(failure.code, FailureCode::WrongKind);
    assert_eq!(
        failure.message,
        "`find` takes a text, bytes or a list as `x`, and this is a record: `\"a\" in r` asks whether a record has a field, and `keys(r)` gives the names of its fields"
    );
}

/// The places that `find` gives in a long text are those that a plain search gives, from
/// wherever it is asked.
#[test]
fn places_in_a_long_text_are_those_of_its_characters() {
    for of in ["日本語,", "a,bcd", "aaaaaaaaaaaaaaaaaaaaaaaaaé,"] {
        let text = of.repeat(5000 / of.len());
        let characters: Vec<char> = text.chars().collect();
        let given = Value::text(text.as_str());
        let mut next = characters.len();
        let mut last = "not_there".to_owned();
        while next > 0 {
            next -= 1;
            if characters[next] == ',' {
                last = next.to_string();
            }
            let args = [given.clone(), Value::text(","), Value::Int(next as i64)];
            let found = call("find", &args).map(|found| written(&found));
            let found = found.unwrap_or_else(|failure| failure.code.as_str().to_owned());
            assert_eq!(found, last, "{of} from {next}");
        }
    }
}

/// `find` counts from where it begins up to the end of what it finds, whatever the characters
/// of the text are: what is before and behind costs nothing.
#[test]
fn a_search_counts_what_it_goes_through() {
    let units = |x: &Value, what: &Value, from: i64| {
        let mut work = free();
        let args = [x.clone(), what.clone(), Value::Int(from)];
        let _ = function_named("find")
            .expect("a function")
            .call(&args, None, &Ahead(0), &mut work);
        work.units()
    };
    for (one, bytes) in [("a", 1), ("é", 2), ("日", 3)] {
        let text = Value::text(format!("{}, {}", one.repeat(1000), one.repeat(1000)));
        let comma = Value::text(",");
        // Up to the end of the comma, in bytes.
        assert_eq!(units(&text, &comma, 0), (1000 * bytes + 1u64).div_ceil(64));
        assert_eq!(units(&text, &comma, 990), (10 * bytes + 1u64).div_ceil(64));
        assert_eq!(units(&text, &comma, 1000), 1);
        // To the end without one.
        let rest = 1 + 1000 * bytes;
        assert_eq!(units(&text, &comma, 1001), rest.div_ceil(64));
        assert_eq!(
            units(&text, &Value::text("x".repeat(9000)), 1001),
            rest.div_ceil(64)
        );
        assert_eq!(units(&text, &comma, 5000), 0);
    }
    let bytes = Value::bytes([vec![0; 1000], vec![1; 1000]].concat());
    assert_eq!(
        units(&bytes, &Value::bytes(vec![1]), 0),
        1001u64.div_ceil(64)
    );
    assert_eq!(units(&bytes, &Value::bytes(vec![1]), 1999), 1);
    assert_eq!(
        units(&bytes, &Value::bytes(vec![0]), 1000),
        1000u64.div_ceil(64)
    );
    // One for each element through the one that is found, and what comparing them counts.
    let ints = value("[1, 2, 3, 4, 5]");
    assert_eq!(units(&ints, &Value::Int(4), 0), 4);
    assert_eq!(units(&ints, &Value::Int(4), 2), 2);
    assert_eq!(units(&ints, &Value::Int(9), 2), 3);
    let texts = value(r#"["a", 1, "b", "c"]"#);
    assert_eq!(units(&texts, &Value::text("b"), 0), 3 + 2);
}

/// A text that grows at its end and is searched from its last place takes no more time for
/// each piece than the piece asks for: the places that are known stay.
#[test]
fn a_text_that_grows_is_searched_from_place_to_place() {
    let mut text = Value::text("日本語".repeat(100_000));
    let mut at = 300_000;
    let mut units = 0;
    for turn in 0..20_000 {
        let piece = Value::text(if turn % 2 == 0 { "日\n" } else { "é\n" });
        let mut work = free();
        crate::ops::add_to(&mut text, &piece, &mut work).unwrap();
        let args = [text, Value::text("\n"), Value::Int(at)];
        let found = function_named("find")
            .expect("a function")
            .call(&args, None, &Ahead(0), &mut work)
            .expect("the end of the line");
        let Value::Int(found) = found else {
            panic!("a place")
        };
        assert_eq!(found, at + 1);
        at = found + 1;
        units += work.units();
        [text, ..] = args;
    }
    assert_eq!(units, 2 * 20_000);
}

#[test]
fn a_value_is_held_between_two_ends() {
    let clamp = |x: &str, low: &str, high: &str| gives("clamp", &[x, low, high]);
    assert_eq!(clamp("5", "0", "3"), "3");
    assert_eq!(clamp("-1", "0", "3"), "0");
    assert_eq!(clamp("2", "0", "3"), "2");
    assert_eq!(clamp("7", "3", "3"), "3");
    assert_eq!(clamp(r#""m""#, r#""a""#, r#""f""#), r#""f""#);
    // A `num` among the three makes the result one, whichever it is.
    assert_eq!(clamp("2", "0", "3.0"), "2.0");
    assert_eq!(clamp("2.5", "0", "2"), "2.0");
    assert_eq!(clamp("2", "0.5", "3"), "2.0");
    assert_eq!(clamp("0", "1", "3.0"), "1.0");
    assert_eq!(clamp("1", "3", "2"), "out_of_range");
    // 2^53 + 1 is above 2^53, and the `num` nearest to it is 2^53.
    assert_eq!(
        clamp("0", "9007199254740993", "9007199254740992.0"),
        "out_of_range"
    );
    assert_eq!(
        clamp("9007199254740993", "0", "9007199254740992.0"),
        "9007199254740992.0"
    );
    // The kinds of all three are looked at before the ends.
    assert_eq!(clamp(r#""a""#, "3", "2"), "wrong_kind");
    assert_eq!(clamp("1", "3", r#""a""#), "wrong_kind");
    assert_eq!(clamp("1", "null", "2"), "not_there");
    assert_eq!(clamp("null", "3", "2"), "not_there");
    assert_eq!(clamp("[1]", "0", "2"), "wrong_kind");
    // Texts are read as far as the longest of the three goes: a unit for 64 bytes.
    let units = |of: [&Value; 3]| {
        let mut work = free();
        let gave = function_named("clamp")
            .expect("clamp")
            .call(&of.map(Clone::clone), None, &Ahead(0), &mut work)
            .expect("the three are in order");
        assert!(gave.equals(of[0]));
        work.units()
    };
    let of = |character: &str, count: usize| Value::text(character.repeat(count));
    let (low, x, high) = (of("a", 1), of("b", 1), of("c", 1));
    let few = units([&x, &low, &high]);
    assert_eq!(units([&of("b", 6_400), &low, &high]) - few, 99);
    assert_eq!(units([&x, &of("a", 6_400), &high]) - few, 99);
    assert_eq!(units([&x, &low, &of("c", 6_400)]) - few, 99);
}

#[test]
fn the_least_the_greatest_and_the_sum() {
    assert_eq!(gives("min", &["[3, 1.5, 2]"]), "1.5");
    assert_eq!(gives("max", &["[3, 1.5, 2]"]), "3");
    assert_eq!(gives("min", &[r#"["b", "a", "c"]"#]), r#""a""#);
    assert_eq!(gives("max", &[r#"["b", "a", "c"]"#]), r#""c""#);
    assert_eq!(gives("min", &["[]"]), "not_there");
    assert_eq!(gives("max", &[r#"[1, "a"]"#]), "wrong_kind");
    assert_eq!(gives("min", &["[[1], [2]]"]), "wrong_kind");
    assert_eq!(gives("min", &["[null]"]), "wrong_kind");
    assert_eq!(gives("min", &["3"]), "wrong_kind");
    let files = r#"[{"name": "a", "size": 3}, {"name": "b", "size": 1}, {"name": "c", "size": 3}]"#;
    assert_eq!(
        gives("min", &[files, r#""size""#]),
        r#"{"name": "b", "size": 1}"#
    );
    // Of several that are the greatest, the first.
    assert_eq!(
        gives("max", &[files, r#""size""#]),
        r#"{"name": "a", "size": 3}"#
    );
    assert_eq!(
        gives_by("max", &[files], "[1, 5, 2]"),
        r#"{"name": "b", "size": 1}"#
    );
    assert_eq!(gives_by("max", &[files], "[1, 5]"), "wrong_kind");
    assert_eq!(gives("min", &[files, r#""age""#]), "not_there");
    assert_eq!(gives("sum", &["[1, 2, 3]"]), "6");
    assert_eq!(gives("sum", &["[1, 2.5]"]), "3.5");
    assert_eq!(gives("sum", &["[]"]), "0");
    assert_eq!(gives("sum", &[r#"[1, "2"]"#]), "wrong_kind");
    assert_eq!(gives("sum", &["[9223372036854775807, 1]"]), "out_of_range");
}

#[test]
fn a_list_in_order() {
    assert_eq!(gives("sort", &["[3, 1.5, 2, 1]"]), "[1, 1.5, 2, 3]");
    assert_eq!(gives("sort", &[r#"["b", "B", "a"]"#]), r#"["B", "a", "b"]"#);
    assert_eq!(gives("sort", &["[3, 1, 2]", "null", "true"]), "[3, 2, 1]");
    assert_eq!(gives("sort", &["[]"]), "[]");
    assert_eq!(gives("sort", &[r#"[1, "a"]"#]), "wrong_kind");
    assert_eq!(gives("sort", &["[1, null]"]), "wrong_kind");
    let users = r#"[{"user": {"id": 2}, "n": "a"}, {"user": {"id": 1}, "n": "b"}, {"user": {"id": 2}, "n": "c"}]"#;
    // Elements whose keys are equal keep their order, up and down.
    assert_eq!(
        gives("sort", &[users, r#""user.id""#]),
        r#"[{"user": {"id": 1}, "n": "b"}, {"user": {"id": 2}, "n": "a"}, {"user": {"id": 2}, "n": "c"}]"#
    );
    assert_eq!(
        gives("sort", &[users, r#""user.id""#, "true"]),
        r#"[{"user": {"id": 2}, "n": "a"}, {"user": {"id": 2}, "n": "c"}, {"user": {"id": 1}, "n": "b"}]"#
    );
    assert_eq!(gives("sort", &[users, r#""user.name""#]), "not_there");
    assert_eq!(gives("sort", &[users, "1"]), "wrong_kind");
    assert_eq!(
        gives_by("sort", &[r#"["bb", "a", "ccc"]"#], "[2, 1, 3]"),
        r#"["a", "bb", "ccc"]"#
    );
    assert_eq!(
        gives_by(
            "sort",
            &[r#"["bb", "a", "ccc"]"#, "null", "true"],
            "[2, 1, 3]"
        ),
        r#"["ccc", "bb", "a"]"#
    );
    assert_eq!(gives("reverse", &["[1, 2, 3]"]), "[3, 2, 1]");
    assert_eq!(gives("reverse", &[r#""abc""#]), "wrong_kind");
    // What a sort counts: each element and the bytes of its text, as many times as the
    // count of the elements has binary digits.
    let mut work = free();
    let list = value(r#"["a", "b", "c", "d", "e"]"#);
    function_named("sort")
        .unwrap()
        .call(&[list], None, &Ahead(0), &mut work)
        .unwrap();
    assert_eq!(work.units(), 5 * 2 * 3);
}

#[test]
fn lists_without_repeats_opened_and_grouped() {
    assert_eq!(
        gives(
            "unique",
            &[r#"[1, "a", 1.0, "a", 2, [1], [1], {"a": 1, "b": 2}, {"b": 2, "a": 1}]"#]
        ),
        r#"[1, "a", 2, [1], {"a": 1, "b": 2}]"#
    );
    assert_eq!(gives("unique", &["[]"]), "[]");
    let files = r#"[{"dir": "a", "n": 1}, {"dir": "b", "n": 2}, {"dir": "a", "n": 3}]"#;
    assert_eq!(
        gives("unique", &[files, r#""dir""#]),
        r#"[{"dir": "a", "n": 1}, {"dir": "b", "n": 2}]"#
    );
    assert_eq!(
        gives_by("unique", &["[1, 2, 3, 4]"], "[1, 0, 1, 0]"),
        "[1, 2]"
    );
    assert_eq!(
        gives("group", &[files, r#""dir""#]),
        r#"[{"key": "a", "items": [{"dir": "a", "n": 1}, {"dir": "a", "n": 3}]}, {"key": "b", "items": [{"dir": "b", "n": 2}]}]"#
    );
    assert_eq!(
        gives_by("group", &["[1, 2, 3, 4]"], "[true, false, true, false]"),
        r#"[{"key": true, "items": [1, 3]}, {"key": false, "items": [2, 4]}]"#
    );
    assert_eq!(gives("group", &[files]), "not_there");
    assert_eq!(gives("group", &[files, r#""size""#]), "not_there");
    assert_eq!(
        gives("flat", &[r#"[1, [2, [3]], [], "a", [4]]"#]),
        r#"[1, 2, [3], "a", 4]"#
    );
    assert_eq!(gives("flat", &["1"]), "wrong_kind");
    assert_eq!(gives("range", &["3"]), "[0, 1, 2]");
    assert_eq!(gives("range", &["2", "5"]), "[2, 3, 4]");
    assert_eq!(gives("range", &["0", "10", "3"]), "[0, 3, 6, 9]");
    assert_eq!(gives("range", &["5", "0", "-2"]), "[5, 3, 1]");
    assert_eq!(gives("range", &["5", "0"]), "[]");
    assert_eq!(gives("range", &["0"]), "[]");
    assert_eq!(gives("range", &["-2"]), "[]");
    assert_eq!(gives("range", &["0", "5", "0"]), "out_of_range");
    assert_eq!(gives("range", &["0", "9223372036854775807"]), "limit");
    assert_eq!(
        gives(
            "range",
            &[
                "-9223372036854775808",
                "9223372036854775807",
                "9223372036854775807"
            ]
        ),
        "[-9223372036854775808, -1, 9223372036854775806]"
    );
    assert_eq!(gives("range", &["1.5"]), "wrong_kind");
    assert_eq!(gives("keys", &[r#"{"b": 1, "a": 2}"#]), r#"["b", "a"]"#);
    assert_eq!(
        gives("entries", &[r#"{"b": 1, "a": [2]}"#]),
        r#"[{"key": "b", "value": 1}, {"key": "a", "value": [2]}]"#
    );
    assert_eq!(gives("entries", &["{}"]), "[]");
    assert_eq!(gives("entries", &["[1]"]), "wrong_kind");
    assert_eq!(gives("values", &[r#"{"b": 1, "a": [2]}"#]), "[1, [2]]");
    assert_eq!(gives("keys", &["[]"]), "wrong_kind");
    assert_eq!(
        gives("merge", &[r#"{"a": 1, "b": 2}"#, r#"{"b": 3, "c": 4}"#]),
        r#"{"a": 1, "b": 3, "c": 4}"#
    );
    assert_eq!(gives("merge", &[r#"{"a": 1}"#, "[]"]), "wrong_kind");
    let three = r#"{"b": 1, "a": 2, "c": 3}"#;
    for (names, left) in [
        (r#""a""#, r#"{"b": 1, "c": 3}"#),
        (r#"["c", "b"]"#, r#"{"a": 2}"#),
        (r#"["a", "a", "z"]"#, r#"{"b": 1, "c": 3}"#),
        (r#"["a", "b", "c"]"#, "{}"),
        (r#""z""#, three),
        (r#""""#, three),
        ("[]", three),
    ] {
        assert_eq!(gives("without", &[three, names]), left, "{names}");
    }
    assert_eq!(gives("without", &["{}", r#""a""#]), "{}");
    for wrong in ["1", r#"["a", 1]"#, r#"[["a"]]"#, "{}"] {
        assert_eq!(gives("without", &[three, wrong]), "wrong_kind", "{wrong}");
    }
    assert_eq!(gives("without", &[three, "null"]), "not_there");
    assert_eq!(gives("without", &[r#"["a"]"#, r#""a""#]), "wrong_kind");
    // A function that takes no `by` is not given keys.
    assert_eq!(gives_by("reverse", &["[1]"], "[1]"), "wrong_kind");
}

#[test]
fn the_functions_of_paths() {
    assert_eq!(gives("path.name", &[r#""/srv/app/api""#]), r#""api""#);
    assert_eq!(gives("path.stem", &[r#""src/main.rs""#]), r#""main""#);
    assert_eq!(gives("path.ext", &[r#""src/main.rs""#]), r#""rs""#);
    assert_eq!(
        gives("path.parent", &[r#""/srv/app/api""#]),
        r#""/srv/app""#
    );
    assert_eq!(gives("path.name", &["1"]), "wrong_kind");
    assert_eq!(
        gives("path.join", &[r#""/srv/app""#, r#""Cargo.toml""#]),
        r#""/srv/app/Cargo.toml""#
    );
    assert_eq!(
        gives("path.join", &[r#""/srv/app/""#, r#""a/b""#]),
        r#""/srv/app/a/b""#
    );
    assert_eq!(
        gives("path.join", &[r#""/srv/app""#, r#""/etc""#]),
        r#""/etc""#
    );
    assert_eq!(gives("path.join", &[r#""""#, r#""a""#]), r#""a""#);
    assert_eq!(gives("path.join", &[r#""a""#, r#""""#]), r#""a""#);
    assert_eq!(gives("path.join", &[r#""/""#, r#""a""#]), r#""/a""#);
    // The paths of a list, and one more after them.
    assert_eq!(
        gives("path.join", &[r#"["/srv", "app/", "", "src", "main.rs"]"#]),
        r#""/srv/app/src/main.rs""#
    );
    assert_eq!(
        gives("path.join", &[r#"["a", "/b", "c"]"#, r#""d""#]),
        r#""/b/c/d""#
    );
    assert_eq!(gives("path.join", &[r#"["a", "b"]"#, r#""/c""#]), r#""/c""#);
    assert_eq!(gives("path.join", &["[]"]), "\"\"");
    assert_eq!(gives("path.join", &[r#"["a"]"#]), r#""a""#);
    assert_eq!(gives("path.join", &[r#""a""#]), r#""a""#);
    assert_eq!(gives("path.join", &[r#"["a", 1]"#]), "wrong_kind");
    assert_eq!(gives("path.join", &["1", r#""a""#]), "wrong_kind");
    assert_eq!(
        gives("path.normal", &[r#""/srv/./app/../api/""#]),
        r#""/srv/api""#
    );
    assert_eq!(
        gives("path.ancestors", &[r#""/srv/app/api""#]),
        r#"["/srv/app", "/srv", "/"]"#
    );
    assert_eq!(gives("path.ancestors", &[r#""a/b""#]), r#"["a", "."]"#);
    assert_eq!(gives("path.ancestors", &[r#""/""#]), "[]");
    assert_eq!(gives("path.ancestors", &[r#"".""#]), "[]");
    assert_eq!(gives("path.ancestors", &[r#""""#]), "[]");
    for (path, root, within) in [
        ("/srv/app/api", "/srv/app", true),
        ("/srv/app", "/srv/app", true),
        ("/srv/app/../etc", "/srv/app", false),
        ("/srv/application", "/srv/app", false),
        ("/srv/app", "/", true),
        ("src/main.rs", "src", true),
        ("src/main.rs", ".", true),
        ("../x", ".", false),
        ("src", "/src", false),
        ("../a/b", "../a", false),
    ] {
        assert_eq!(
            gives(
                "path.within",
                &[&format!("\"{path}\""), &format!("\"{root}\"")]
            ),
            within.to_string(),
            "{path} in {root}"
        );
    }
    for (path, root, relative) in [
        ("/srv/app/api/x.rs", "/srv/app", "\"api/x.rs\""),
        ("/srv/app", "/srv/app/", "\".\""),
        ("/srv/etc", "/srv/app/api", "\"../../etc\""),
        ("a/b", "a", "\"b\""),
        ("a", "b/c", "\"../../a\""),
        ("/a", "b", "bad_input"),
        ("a", "../b", "bad_input"),
        ("../b/c", "../b", "\"c\""),
    ] {
        assert_eq!(
            gives(
                "path.relative",
                &[&format!("\"{path}\""), &format!("\"{root}\"")]
            ),
            relative,
            "{path} from {root}"
        );
    }
}

#[test]
fn the_words_of_a_command_line() {
    assert_eq!(
        gives(
            "shell.words",
            &[r#""git  commit -m 'a b' \"c \\\"d\\\"\" e\\ f""#]
        ),
        r#"["git", "commit", "-m", "a b", "c \"d\"", "e f"]"#
    );
    assert_eq!(gives("shell.words", &[r#""""#]), "[]");
    assert_eq!(gives("shell.words", &[r#""a '' b""#]), r#"["a", "", "b"]"#);
    assert_eq!(
        gives("shell.words", &[r#""a && b > c""#]),
        r#"["a", "&&", "b", ">", "c"]"#
    );
    assert_eq!(
        gives("shell.words", &[r#""echo \"$HOME\\n\"""#]),
        r#"["echo", "$HOME\\n"]"#
    );
    assert_eq!(gives("shell.words", &[r#""echo 'a""#]), "bad_input");
    assert_eq!(gives("shell.words", &[r#""echo \"a""#]), "bad_input");
    assert_eq!(gives("shell.words", &[r#""echo a\\""#]), "bad_input");
    assert_eq!(gives("shell.words", &["1"]), "wrong_kind");
}

/// The calls of a text as `program words…`, one for each call, with `|` between them.
fn calls(name: &str, text: &str) -> String {
    let text = Value::text(text);
    match call(name, &[text]) {
        Ok(Value::List(calls)) => {
            let words = calls.iter().map(|call| {
                let Value::Record(call) = call else { panic!() };
                let Some(Value::List(words)) = call.get_str("words") else {
                    panic!()
                };
                let words: Vec<&str> = words
                    .iter()
                    .map(|word| {
                        if let Value::Text(word) = word {
                            word.as_str()
                        } else {
                            "?"
                        }
                    })
                    .collect();
                assert_eq!(
                    call.get_str("program").map(written),
                    Some(written(&Value::text(words[0])))
                );
                words.join(" ")
            });
            words.collect::<Vec<_>>().join(" | ")
        }
        Ok(other) => panic!("{other:?}"),
        Err(failure) => failure.code.as_str().to_owned(),
    }
}

#[test]
fn the_plain_calls_of_a_command_line() {
    assert_eq!(calls("shell.calls", "cargo test --all"), "cargo test --all");
    assert_eq!(
        calls("shell.calls", "cd web && git push -f origin main"),
        "cd web | git push -f origin main"
    );
    assert_eq!(
        calls("shell.calls", "a | b || c; d\ne;"),
        "a | b | c | d | e"
    );
    assert_eq!(
        calls("shell.calls", "make &&\n  make install"),
        "make | make install"
    );
    assert_eq!(
        calls("shell.calls", "git commit -m 'a && b; $(c)' \"d > e\""),
        "git commit -m a && b; $(c) d > e"
    );
    assert_eq!(calls("shell.calls", "echo a\\ b \\$HOME"), "echo a b $HOME");
    // A carriage return is a part of its word, as for a shell.
    assert_eq!(
        calls("shell.calls", "ls a\rb\r\nls \r"),
        "ls a\rb\r | ls \r"
    );
    assert_eq!(
        calls("shell.calls", "/usr/bin/env python3 x.py"),
        "/usr/bin/env python3 x.py"
    );
    // What is more than plain calls.
    for more in [
        "",
        "   ",
        "ls > out",
        "cargo test > out",
        "ls 2>&1",
        "cat < in",
        "ls &",
        "a &",
        "(cd x && ls)",
        "{ ls; }",
        "echo $HOME",
        "echo \"$HOME\"",
        "echo ${HOME}",
        "echo $(date)",
        "echo `date`",
        "echo \"`date`\"",
        "rm *",
        "ls a?",
        "ls [ab]",
        "ls {a,b}",
        "cd ~/src",
        // A `~` that a shell reads as a home: after `=` and after `:`.
        "export PATH=~/bin",
        "export PATH=/usr/bin:~/bin",
        "ls --dir=~/x",
        "scp a host:~/b",
        "FOO=1 make",
        "PATH=. ls",
        "! true",
        "time ls",
        "coproc ls",
        "if true; then ls; fi",
        "for f in a b; do ls; done",
        "ls # all",
        "a && && b",
        "&& a",
        "a &&",
        "a |",
        "a |& b",
        "a ;; b",
        "echo 'a",
        "echo \"a",
        "ls\\",
        "cat <<EOF\n$x\nEOF",
        "diff <(ls a) <(ls b)",
        "tee >(wc -l)",
        "cat a<(ls)",
    ] {
        assert_eq!(calls("shell.calls", more), "bad_input", "{more}");
    }
    // A `~` anywhere else in a word stands for itself.
    assert_eq!(
        calls("shell.calls", "git reset HEAD~1 a~b"),
        "git reset HEAD~1 a~b"
    );
    assert_eq!(calls("shell.calls", "ls '~' \\~ a=\"~\""), "ls ~ ~ a=~");
    // The text of a call is as it is written.
    let Value::List(list) = call("shell.calls", &[Value::text("cd  'my web' && ls")]).unwrap()
    else {
        panic!()
    };
    assert_eq!(
        written(&list.as_slice()[0]),
        r#"{"program": "cd", "words": ["cd", "my web"], "text": "cd  'my web'", "input": null}"#
    );
}

#[test]
fn every_call_that_is_written_in_a_text() {
    assert_eq!(
        calls("shell.seen", "cd web && git push -f"),
        "cd web | git push -f"
    );
    assert_eq!(calls("shell.seen", ""), "");
    assert_eq!(calls("shell.seen", "ls > out 2>&1; cat < in"), "ls | cat");
    assert_eq!(calls("shell.seen", "FOO=1 BAR=2 make all &"), "make all");
    assert_eq!(
        calls("shell.seen", "(cd x && ls) | wc -l"),
        "cd x | ls | wc -l"
    );
    assert_eq!(calls("shell.seen", "{ a; b; }"), "a | b");
    assert_eq!(
        calls(
            "shell.seen",
            "if test -f x; then git push -f; else echo no; fi"
        ),
        "test -f x | git push -f | echo no"
    );
    assert_eq!(calls("shell.seen", "for f in a b; do rm $f; done"), "rm $f");
    assert_eq!(
        calls("shell.seen", "while ! ping -c1 h; do sleep 1; done"),
        "ping -c1 h | sleep 1"
    );
    assert_eq!(calls("shell.seen", "ls # git push -f"), "ls");
    // What the shell would run inside a word is seen before the call of the word.
    assert_eq!(
        calls("shell.seen", "echo $(git push -f) \"`rm x`\""),
        "git push -f | rm x | echo $(git push -f) `rm x`"
    );
    assert_eq!(
        calls("shell.seen", "echo \"a $(b $(c d))\""),
        "c d | b $(c d) | echo a $(b $(c d))"
    );
    // `<(…)` and `>(…)` are parts of the word that they stand in, and the call that
    // holds them stays one call.
    assert_eq!(
        calls("shell.seen", "diff <(ls a) <(ls b)"),
        "ls a | ls b | diff <(ls a) <(ls b)"
    );
    assert_eq!(
        calls("shell.seen", "cp <(cat a) /etc/passwd"),
        "cat a | cp <(cat a) /etc/passwd"
    );
    assert_eq!(
        calls("shell.seen", "tee >(grep x) a<(ls) 2>(wc)"),
        "grep x | ls | wc | tee >(grep x) a<(ls) 2>(wc)"
    );
    assert_eq!(calls("shell.seen", "ls > $(mktemp)"), "mktemp | ls");
    // A comment inside `$(…)` opens no quote and closes no bracket.
    assert_eq!(
        calls("shell.seen", "echo \"$(ls # it's\n)\"; git push -f"),
        "ls | echo $(ls # it's\n) | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "echo $(ls # :)\n); git push -f"),
        "ls | echo $(ls # :)\n) | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "echo $(\n# don't touch\ngit push -f\n) a#b"),
        "git push -f | echo $(\n# don't touch\ngit push -f\n) a#b"
    );
    // And quotes inside `$(…)` hold brackets that close nothing.
    assert_eq!(
        calls(
            "shell.seen",
            "echo \"$(echo \")\" '(' \\) `a )`)\"; git push"
        ),
        "a | echo ) ( ) `a )` | echo $(echo \")\" '(' \\) `a )`) | git push"
    );
    assert_eq!(
        calls("shell.seen", "echo \"$(a \"$(b \"$(c)\")\")\" d"),
        "c | b $(c) | a $(b \"$(c)\") | echo $(a \"$(b \"$(c)\")\") d"
    );
    // A program that runs a command.
    assert_eq!(
        calls("shell.seen", "bash -c 'cd web && git push -f'"),
        "bash -c cd web && git push -f | cd web | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "/bin/sh -lc \"git push -f\""),
        "/bin/sh -lc git push -f | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "eval git push '-f'"),
        "eval git push -f | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "sudo -u root git push -f"),
        "sudo -u root git push -f | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "sudo -- env A=1 nice -n 5 git push"),
        "sudo -- env A=1 nice -n 5 git push | env A=1 nice -n 5 git push | nice -n 5 git push | git push"
    );
    assert_eq!(
        calls("shell.seen", "timeout -k 5 10 git push"),
        "timeout -k 5 10 git push | git push"
    );
    // The options of such a program are read as `getopt` reads them: a value in the
    // word of its option or in the next, letters one after another, a word cut short.
    for (text, inner) in [
        ("env --unset=FOO git push", "git push"),
        ("env --unset FOO git push", "git push"),
        ("env --uns FOO git push", "git push"),
        ("env -uFOO -C /tmp A=1 git push", "git push"),
        ("env -uSOME git push", "git push"),
        ("env - A=1 git push", "git push"),
        ("sudo --user root --login git push", "git push"),
        ("sudo -iu root git push", "git push"),
        ("sudo -u", ""),
        ("nice --adjustment 5 git push", "git push"),
        ("nice -5 git push", "git push"),
        (
            "timeout --signal KILL --kill-after=5 10 git push",
            "git push",
        ),
        ("xargs --max-args 1 -P4 git push", "git push"),
        ("time -p git push", "git push"),
        ("/usr/bin/time -f %e -o out git push", "git push"),
        ("watch -n 5 -x git push", "git push"),
        ("watch --exec git push", "git push"),
    ] {
        let wanted = if inner.is_empty() {
            text.to_owned()
        } else {
            format!("{text} | {inner}")
        };
        assert_eq!(calls("shell.seen", text), wanted);
    }
    // `env -S` holds options and words of `env` once more, before the words after it.
    assert_eq!(
        calls("shell.seen", "env -S 'git push -f' origin"),
        "env -S git push -f origin | git push -f origin"
    );
    assert_eq!(
        calls(
            "shell.seen",
            "env -iS '-u B A=1 git push' -f && env --split-string='nice -n 5 make' all"
        ),
        "env -iS -u B A=1 git push -f | git push -f | env --split-string=nice -n 5 make all | nice -n 5 make all | make all"
    );
    assert_eq!(calls("shell.seen", "env -S"), "env -S");
    // `watch` hands its words to a shell as one text.
    assert_eq!(
        calls("shell.seen", "watch -n 5 'cd web && git push -f'"),
        "watch -n 5 cd web && git push -f | cd web | git push -f"
    );
    assert_eq!(
        calls("shell.seen", "watch git push '&&' ls"),
        "watch git push && ls | git push | ls"
    );
    // What `find` runs for each file.
    assert_eq!(
        calls(
            "shell.seen",
            "find . -name x -exec rm -rf {} + -o -execdir sh -c 'git push' \\; -print"
        ),
        "find . -name x -exec rm -rf {} + -o -execdir sh -c git push ; -print | rm -rf {} | sh -c git push | git push"
    );
    assert_eq!(calls("shell.seen", "find . -exec"), "find . -exec");
    // A word of the shell before a command.
    assert_eq!(calls("shell.seen", "coproc git push -f"), "git push -f");
    assert_eq!(
        calls("shell.seen", "find . -name x | xargs -n 1 rm -f"),
        "find . -name x | xargs -n 1 rm -f | rm -f"
    );
    assert_eq!(
        calls("shell.seen", "ssh -p 22 build 'cd /srv && git push -f'"),
        "ssh -p 22 build cd /srv && git push -f | cd /srv | git push -f"
    );
    assert_eq!(calls("shell.seen", "ssh build"), "ssh build");
    assert_eq!(calls("shell.seen", "sudo"), "sudo");
    // A text that is no command line of any shell still gives what is found.
    assert_eq!(calls("shell.seen", "echo 'a"), "echo a");
    assert_eq!(calls("shell.seen", "a && && b |"), "a | b");
    assert_eq!(
        calls("shell.seen", "echo $(git push"),
        "git push | echo $(git push"
    );
    // Brackets and quotes may be open as deep as the text is long.
    let deep = format!("echo {}", "\"$(".repeat(100_000));
    assert_eq!(calls("shell.seen", &deep), "limit");
    assert_eq!(calls("shell.calls", &deep), "bad_input");
}

/// A text that runs texts inside one another is looked into eight deep. Where one stands
/// deeper, the function fails: a rule that refuses would let through what it did not see.
#[test]
fn a_text_that_is_too_deep_is_no_text_without_a_call() {
    let quoted = |text: &str| written(&Value::text(text)).replace('$', "\\$");
    let ways: [&dyn Fn(&str) -> String; 9] = [
        &|text| format!("sh -c {}", quoted(text)),
        &|text| format!("env -S {}", quoted(text)),
        &|text| format!("eval {}", quoted(text)),
        &|text| format!("trap {} EXIT", quoted(text)),
        &|text| format!("echo $({text})"),
        &|text| format!("echo ${{ {text}; }}"),
        &|text| format!("cat <({text})"),
        &|text| format!("echo {} | sh", quoted(text)),
        &|text| format!("sudo env nice timeout 10 sh -c {}", quoted(text)),
    ];
    for way in ways {
        let mut nested = "git push".to_owned();
        for deep in 1..=12 {
            nested = way(&nested);
            let found = calls("shell.seen", &nested);
            if deep <= 8 {
                let parts: Vec<&str> = found.split(" | ").collect();
                assert!(parts.contains(&"git push"), "{deep}: {found}");
            } else {
                assert_eq!(found, "limit", "{deep}");
            }
        }
    }
    // Backticks are deeper in one another with more backslashes before each.
    let mut nested = "git push".to_owned();
    for deep in 1..=9 {
        let marks = ["\\", "`"];
        let kept = marks.iter().fold(nested.clone(), |text, mark| {
            text.replace(mark, &format!("\\{mark}"))
        });
        nested = format!("echo `{kept}`");
        let found = calls("shell.seen", &nested);
        assert_eq!(
            found.starts_with("git push | "),
            deep <= 8,
            "{deep}: {found}"
        );
        assert_eq!(found == "limit", deep > 8, "{deep}");
    }
    // The programs before a command are words of one text and no depth of it. Many of them
    // are not gone through one by one.
    assert_eq!(
        calls(
            "shell.seen",
            "sudo env nice nohup setsid time stdbuf -oL command exec git push"
        )
        .split(" | ")
        .last(),
        Some("git push")
    );
    assert!(
        calls("shell.seen", &format!("{}git push", "sudo ".repeat(16))).ends_with("| git push")
    );
    assert_eq!(
        calls("shell.seen", &format!("{}git push", "sudo ".repeat(17))),
        "limit"
    );
    let words = format!("{}{}", "sudo ".repeat(16), "a ".repeat(100_000));
    assert_eq!(calls("shell.seen", &words), "limit");
    assert_eq!(calls("shell.seen", &"sudo ".repeat(100_000)), "limit");
    assert_eq!(
        calls("shell.seen", &"find . -exec ".repeat(100_000)),
        "limit"
    );
    // What a word before them holds is found once.
    assert_eq!(
        calls("shell.seen", "sudo env ls $(pwd)"),
        "pwd | sudo env ls $(pwd) | env ls $(pwd) | ls $(pwd)"
    );
}

/// What `echo` and `printf` write is a command line where the text calls a shell.
#[test]
fn what_is_written_for_a_shell_is_read() {
    // What is found behind the calls that the text itself holds.
    let handed = |write: &str| {
        let found = calls("shell.seen", &format!("{write} | sh"));
        let (_, handed) = found.split_once(" | sh").expect("the call of the shell");
        handed.strip_prefix(" | ").unwrap_or(handed).to_owned()
    };
    for (write, found) in [
        ("echo git push", "git push"),
        ("echo 'git push'", "git push"),
        ("echo 'cd x; git push'", "cd x | git push"),
        ("echo -n 'git push'", "git push"),
        ("echo -neE -e 'git push'", "git push"),
        ("echo -nx git push", "-nx git push"),
        ("echo - git push", "- git push"),
        ("echo", ""),
        // A backslash is read in one shell, and kept in another.
        ("echo -e 'git\\x20push'", "gitx20push | git push"),
        ("echo -e 'a\\ngit push'", "angit push | a | git push"),
        (
            "echo 'echo \"\\\\\"; git push'",
            "echo \\ | git push | echo \"; git push |  | ; git push",
        ),
        ("echo 'git push\\c; ls'", "git pushc | ls | git push"),
        ("echo '\\0147it push'", "0147it push | git push"),
        ("echo '\\147it push'", "147it push"),
        // A format has the words in its places, as often as there are words.
        ("printf '%s\\n' 'git push'", "git push"),
        ("printf '%s ' git push -f", "git push -f"),
        ("printf 'git %s -f\\n' push", "git push -f"),
        ("printf 'git %s\\n' push pull", "git push | git pull"),
        ("printf '%s %s\\n' git push git", "git push | git"),
        ("printf 'git push\\n' ls", "git push"),
        ("printf -- 'git push'", "git push"),
        ("printf -v x 'git push'", "git push"),
        ("printf -vx 'git push'", "git push"),
        ("printf", ""),
        ("printf -v x", ""),
        // A backslash is read in the format and in a word for `%b`, and in no other.
        (
            "printf '%s\\n' 'echo \"\\\\\"; git push'",
            "echo \\ | git push | ",
        ),
        ("printf '%b' 'git\\x20push\\n'", "git push"),
        ("printf '%b' '\\147it \\0160ush'", "git push"),
        ("printf '%b ls' 'git push\\c'", "git push"),
        ("printf '\\147it \\x70ush \\\"-f\\\"'", "git push -f"),
        ("printf 'git \\u0070ush'", "git push"),
        ("printf 'g\\0it push'", "git push"),
        // Each kind of place.
        ("printf '%5s%-9s-f' git ' push'", "git push -f"),
        ("printf '%*s %-*s-f' 5 git 6 push", "git push -f"),
        ("printf '%*s%s' -5 git push", "git push"),
        ("printf '%.3s %.*s' gitx 4 pushx", "git push"),
        ("printf '%c%c%c push' gx ix tx", "git push"),
        ("printf 'git %q' 'a; b' 'it'\\''s'", "git a; bgit it's"),
        ("printf 'git %q'", "git "),
        (
            "printf 'git -%x %d %o %+i %#x %.3d' 15 0x1f 8 7 16 5",
            "git -f 31 10 +7 0x10 005",
        ),
        (
            "printf 'git %d %d %u %d' -017 \\'a -1 x",
            "git -15 97 18446744073709551615 0",
        ),
        ("printf 'git %.1f' 1.5", "git 1.5"),
        ("printf 'git 5%%'", "git 5%"),
        ("printf 'git push%n' x", "git push"),
        ("printf '%(git push)T' -1", "git push"),
        // It stops at a place that is none.
        ("printf 'git push %z' x", "git push"),
        ("printf 'git push %'", "git push"),
        ("printf 'git push %é'", "git push"),
        // A format that the shell computes may have a place for one word or for all.
        ("printf \"$x\" git push", "$x | git | push | git push"),
        (
            "printf \"$x\" 'git push' ls",
            "$x | git push | ls | git push ls",
        ),
    ] {
        assert_eq!(handed(write), found, "{write}");
    }
    // Where no shell is called, nothing runs it.
    assert_eq!(calls("shell.seen", "echo 'git push' >f"), "echo git push");
    for text in [
        "eval \"$(echo git push)\"",
        "sh -c \"$(printf 'git %s' push)\"",
        ". <(echo git push)",
        "echo git push >f; bash f",
        "command echo git push | sudo sh",
        "/usr/bin/printf 'git push' | ssh host",
        "echo 'echo \"git push\" | sh' | sh",
        "bash <<'EOF'\necho git push | sh\nEOF",
    ] {
        let found = calls("shell.seen", text);
        assert!(
            found.split(" | ").any(|call| call == "git push"),
            "{text}: {found}"
        );
    }
    // A text that writes itself, and one that writes more than a text may have.
    assert!(
        calls(
            "shell.seen",
            "printf '%s | sh' \"$0\" | sh; echo 'echo x | sh' | sh"
        )
        .contains("sh")
    );
    let many = format!(
        "printf '{}%s' {}| sh",
        "ls; ".repeat(20_000),
        "a ".repeat(20_000)
    );
    assert_eq!(calls("shell.seen", &many), "limit");
    // Also where the number is about the last that a machine of 32 bits counts to.
    for place in [
        "%999999999999999999999s",
        "%.999999999999d",
        "%4294967290s",
        "%.4294967290d",
        "%4294967296s",
        "%.4294967296x",
        "%-9223372036854775807s",
    ] {
        let text = format!("printf '{place}' x | sh");
        assert_eq!(calls("shell.seen", &text), "limit", "{text}");
    }
    for (place, number) in [
        ("%*s", "4294967290"),
        ("%*s", "-4294967290"),
        ("%.*d", "4294967296"),
    ] {
        let text = format!("printf '{place}' {number} 1 | sh");
        assert_eq!(calls("shell.seen", &text), "limit", "{text}");
    }
    // A precision below 0 is none, and one of a text cuts it where it is longer.
    for text in [
        "printf '%.*d' -9999999999 1 | sh",
        "printf '%.9999999999s' 1 | sh",
    ] {
        assert!(calls("shell.seen", text).ends_with("| 1"), "{text}");
    }
    let nothing = format!(
        "printf '%{}.0s' {}| sh",
        "-".repeat(20_000),
        "a ".repeat(20_000)
    );
    assert_eq!(calls("shell.seen", &nothing), "limit");
    // Each of these is short enough, and all of them are not.
    let one = |at| {
        format!(
            "printf '%s{}{at}' {}| sh; ",
            "x".repeat(300),
            "a ".repeat(300)
        )
    };
    assert!(calls("shell.seen", &one(0)).contains("sh"));
    let all: String = (0..20).map(one).collect();
    assert_eq!(calls("shell.seen", &all), "limit");
}

/// The first word of `trap` is a command line that is run later.
#[test]
fn what_a_trap_runs_is_read() {
    for (text, found) in [
        ("trap 'git push' EXIT", "trap git push EXIT | git push"),
        ("trap -- 'git push' 0", "trap -- git push 0 | git push"),
        (
            "trap 'ls; git push' INT TERM",
            "trap ls; git push INT TERM | ls | git push",
        ),
        ("trap 'git push'", "trap git push"),
        ("trap - EXIT", "trap - EXIT"),
        ("trap -- - EXIT", "trap -- - EXIT"),
        ("trap '' EXIT", "trap  EXIT"),
        ("trap -p 'git push' EXIT", "trap -p git push EXIT"),
        ("trap -l", "trap -l"),
        ("trap", "trap"),
    ] {
        assert_eq!(calls("shell.seen", text), found, "{text}");
    }
}

/// Between backticks a shell takes some backslashes away before it reads the text.
#[test]
fn backticks_stand_in_backticks() {
    for (text, found) in [
        ("echo `echo \\`git push\\``", "git push | echo `git push`"),
        (
            "echo `echo \\`echo \\\\\\`git push\\\\\\`\\``",
            "git push | echo `git push` | echo `echo \\`git push\\``",
        ),
        ("echo `echo \\$(git push)`", "git push | echo $(git push)"),
        // A backslash before a `"` goes away directly in double quotes alone.
        ("echo \"`echo \\\"; git push\\\"`\"", "echo ; git push"),
        ("echo `echo \\\"; git push`", "echo \" | git push"),
        ("echo \"${x:-`echo \\\"; git push`}\"", "echo \" | git push"),
        // bash passes over quotes in a quoted value here, and not in another.
        (
            "echo \"${x:-\"`echo \\\"; git push`\"}\"",
            "echo \" | git push",
        ),
        (
            "echo ${x:-\"`echo \\\"; git push\\\"`\"}",
            "echo ; git push",
        ),
        (
            "echo \"$(ls `echo \\\"; git push`)\"",
            "echo \" | git push | ls",
        ),
        (
            "cat <<E\n`echo \\\"; git push`\nE",
            "cat | echo \" | git push",
        ),
        // Two lines are joined before a `'` is read.
        ("echo `echo 'a\\\nb'`", "echo ab"),
    ] {
        let seen = calls("shell.seen", text);
        assert!(seen.starts_with(found), "{text}: {seen}");
    }
}

#[test]
fn the_options_of_a_call() {
    let pr = r#"{"program": "gh", "words": ["gh", "pr", "create", "--base", "main", "--draft", "-l", "bug", "-lcss", "--label=ui", "-xvf", "--", "--base", "x"]}"#;
    // Whether an option is given: with a value or without one, by either name.
    assert_eq!(gives("shell.flag", &[pr, r#""base""#]), "true");
    assert_eq!(gives("shell.flag", &[pr, r#""--base""#]), "true");
    assert_eq!(gives("shell.flag", &[pr, r#""draft""#]), "true");
    assert_eq!(gives("shell.flag", &[pr, r#""title""#]), "false");
    assert_eq!(gives("shell.flag", &[pr, r#""label""#, r#""l""#]), "true");
    // A letter among others counts as given, whatever the others are: which options
    // take a value is known to the program alone.
    assert_eq!(gives("shell.flag", &[pr, r#""colour""#, r#""c""#]), "true");
    assert_eq!(gives("shell.flag", &[pr, r#""force""#, r#""f""#]), "true");
    assert_eq!(
        gives("shell.flag", &[pr, r#""verbose""#, r#""-v""#]),
        "true"
    );
    // The value of an option, and every value of one that is given several times.
    assert_eq!(gives("shell.option", &[pr, r#""base""#]), r#""main""#);
    assert_eq!(gives("shell.option", &[pr, r#""--base""#]), r#""main""#);
    assert_eq!(gives("shell.option", &[pr, r#""title""#]), "null");
    assert_eq!(
        gives("shell.option", &[pr, r#""label""#, r#""l""#]),
        r#""ui""#
    );
    assert_eq!(
        gives("shell.options", &[pr, r#""label""#, r#""l""#]),
        r#"["bug", "css", "ui"]"#
    );
    assert_eq!(gives("shell.options", &[pr, r#""base""#]), r#"["main"]"#);
    assert_eq!(
        gives("shell.option", &[pr, r#""extract""#, r#""x""#]),
        r#""vf""#
    );
    assert_eq!(gives("shell.options", &[pr, r#""none""#]), "[]");
    // A list of words is a call as well, with its program first.
    let push = r#"["git", "push", "--force", "origin", "main"]"#;
    // A word after an option says nothing of whether the option is given.
    assert_eq!(gives("shell.flag", &[push, r#""force""#]), "true");
    assert_eq!(
        gives(
            "shell.flag",
            &[r#"["git", "push", "--force=now"]"#, r#""force""#]
        ),
        "true"
    );
    assert_eq!(
        gives("shell.flag", &[r#"["git", "push", "-f"]"#, r#""force""#]),
        "false"
    );
    assert_eq!(
        gives(
            "shell.flag",
            &[r#"["git", "push", "-f"]"#, r#""force""#, r#""f""#]
        ),
        "true"
    );
    // Another option that begins alike is another option, and a shortened name is
    // not seen.
    let lease = r#"["git", "push", "--force-with-lease", "--forc"]"#;
    assert_eq!(gives("shell.flag", &[lease, r#""force""#]), "false");
    assert_eq!(
        gives("shell.flag", &[lease, r#""force-with-lease""#]),
        "true"
    );
    // The words after `--` are no options.
    assert_eq!(
        gives("shell.flag", &[r#"["rm", "--", "--force"]"#, r#""force""#]),
        "false"
    );
    // The one that asks for a value says that the option takes one: the word after it
    // is its value whatever it begins with, and no option itself.
    let title = r#"["gh", "pr", "create", "--title", "--draft"]"#;
    assert_eq!(
        gives("shell.option", &[title, r#""title""#]),
        r#""--draft""#
    );
    assert_eq!(gives("shell.flag", &[title, r#""draft""#]), "true");
    assert_eq!(
        gives(
            "shell.options",
            &[r#"["gh", "--base", "--base", "main"]"#, r#""base""#]
        ),
        r#"["--base"]"#
    );
    assert_eq!(
        gives(
            "shell.options",
            &[
                r#"["tar", "-xvf", "--", "-f", "b.tar"]"#,
                r#""file""#,
                r#""f""#
            ]
        ),
        r#"["--", "b.tar"]"#
    );
    assert_eq!(
        gives(
            "shell.option",
            &[r#"["tar", "-xvf", "a.tar"]"#, r#""file""#, r#""f""#]
        ),
        r#""a.tar""#
    );
    // An option that stands last is given, and has no value.
    let last = r#"["gh", "pr", "create", "--base=dev", "--base"]"#;
    assert_eq!(gives("shell.flag", &[last, r#""base""#]), "true");
    assert_eq!(gives("shell.option", &[last, r#""base""#]), r#""dev""#);
    assert_eq!(gives("shell.options", &[last, r#""base""#]), r#"["dev"]"#);
    assert_eq!(
        gives("shell.option", &[r#"["gh", "--base"]"#, r#""base""#]),
        "null"
    );
    // The program is no option, and a dash alone is none.
    assert_eq!(
        gives(
            "shell.flag",
            &[r#"["--force", "-"]"#, r#""force""#, r#""f""#]
        ),
        "false"
    );
    for function in ["shell.flag", "shell.option", "shell.options"] {
        assert_eq!(
            gives(function, &[r#""git push""#, r#""force""#]),
            "wrong_kind"
        );
        assert_eq!(
            gives(function, &[r#"{"program": "git"}"#, r#""force""#]),
            "wrong_kind"
        );
        assert_eq!(gives(function, &[pr, "1"]), "wrong_kind");
    }
}

/// The short name of an option is one letter, and a reading of the words of a call
/// counts what it goes through.
#[test]
fn an_option_has_one_letter_and_a_reading_counts_its_words() {
    let find = r#"["find", ".", "-iname", "x"]"#;
    for function in ["shell.flag", "shell.option", "shell.options"] {
        // A name of several letters would be found inside another name.
        assert_eq!(
            gives(function, &[find, r#""name""#, r#""name""#]),
            "bad_input"
        );
        assert_eq!(
            gives(function, &[find, r#""name""#, r#""-na""#]),
            "bad_input"
        );
    }
    // A letter of any script is one letter.
    assert_eq!(
        gives("shell.flag", &[r#"["p", "-é"]"#, r#""e""#, r#""é""#]),
        "true"
    );
    // Without a long name the letter alone is looked for, and no word of two dashes
    // is the option.
    assert_eq!(
        gives("shell.flag", &[r#"["rm", "-rf"]"#, r#""""#, r#""f""#]),
        "true"
    );
    assert_eq!(
        gives("shell.flag", &[r#"["rm", "--=", "--x"]"#, r#""""#]),
        "false"
    );
    // A letter after `--` is no option.
    assert_eq!(
        gives(
            "shell.flag",
            &[r#"["rm", "-r", "--", "-f"]"#, r#""force""#, r#""f""#]
        ),
        "false"
    );
    // What stands behind the letter in its word is its value: an equals sign too,
    // and the letters behind a letter in the middle.
    assert_eq!(
        gives(
            "shell.option",
            &[r#"["gh", "-b=main"]"#, r#""base""#, r#""b""#]
        ),
        r#""=main""#
    );
    assert_eq!(
        gives(
            "shell.option",
            &[r#"["rm", "-rfv"]"#, r#""force""#, r#""f""#]
        ),
        r#""v""#
    );
    // A word is gone through for the name, so it counts by its length: a unit, and one
    // for each 64 bytes. The word that is taken as a value counts as a word.
    let units = |words: Value| {
        let mut work = Work::new(None, Limits::default());
        function_named("shell.flag")
            .unwrap()
            .call(
                &[words, Value::text("force"), Value::text("f")],
                None,
                &Ahead(0),
                &mut work,
            )
            .unwrap();
        work.units()
    };
    let long = format!("-{}", "x".repeat(6399));
    let long = Value::list(vec![Value::text("p"), Value::text(long.as_str())]);
    assert_eq!(units(long) - units(value(r#"["p", "-x"]"#)), 99);
    assert_eq!(
        units(value(r#"["p", "--force", "now"]"#)) - units(value(r#"["p", "--force"]"#)),
        1
    );
}

#[test]
fn between_a_value_and_json() {
    let text = r#"{"a": [1, 2.5, "x\ny", null, true], "b": {"c": {}, "d": []}}"#;
    assert_eq!(gives("json.parse", &[&written(&Value::text(text))]), text);
    assert_eq!(gives("json.parse", &[r#""[1, 2""#]), "bad_input");
    assert_eq!(gives("json.parse", &[r#""""#]), "bad_input");
    assert_eq!(gives("json.parse", &["1"]), "wrong_kind");
    assert_eq!(gives("json.text", &[text]), written(&Value::text(text)));
    let indented = call("json.text", &[value(text), Value::Int(2)]).unwrap();
    let Value::Text(indented) = indented else {
        panic!()
    };
    assert_eq!(
        indented.as_str(),
        "{\n  \"a\": [\n    1,\n    2.5,\n    \"x\\ny\",\n    null,\n    true\n  ],\n  \"b\": {\n    \"c\": {},\n    \"d\": []\n  }\n}"
    );
    assert_eq!(gives("json.text", &["[1]", "0"]), r#""[\n1\n]""#);
    assert_eq!(gives("json.text", &["[1]", "17"]), "out_of_range");
    assert_eq!(gives("json.text", &["[1]", "-1"]), "out_of_range");
    // A duration is its seconds as a number, and a time its text of RFC 3339.
    let times = Value::list(vec![
        Value::Duration(Duration(90 * Duration::SECOND)),
        Value::Duration(Duration(1_500_000)),
        Value::Time(Time(0)),
    ]);
    assert_eq!(
        written(&call("json.text", &[times]).unwrap()),
        r#""[90, 1.5, \"1970-01-01T00:00:00Z\"]""#
    );
    // A value that is too long as JSON fails before all of it is written.
    let mut small = Work::new(
        None,
        Limits {
            text: 16,
            ..Limits::default()
        },
    );
    let failed = function_named("json.text").unwrap().call(
        &[value("[1, 2, 3, 4, 5, 6, 7]")],
        None,
        &Ahead(0),
        &mut small,
    );
    assert_eq!(failed.unwrap_err().code.as_str(), "limit");
}

#[test]
fn a_time_and_its_text() {
    let moment = call("time.parse", &[Value::text(" 2026-11-30T09:05:00+08:00\n")]).unwrap();
    assert!(moment.equals(&Value::Time(Time(1_796_000_700 * Duration::SECOND))));
    assert_eq!(
        written(&call("time.text", &[moment]).unwrap()),
        r#""2026-11-30T01:05:00Z""#
    );
    assert_eq!(gives("time.parse", &[r#""yesterday""#]), "bad_input");
    assert_eq!(gives("time.parse", &["0"]), "wrong_kind");
    assert_eq!(
        gives("time.text", &[r#""2026-11-30T09:05:00Z""#]),
        "wrong_kind"
    );
}

/// A value of each kind, such that a function that takes the kind does not fail on
/// what is inside it.
fn sample(kind: Kind) -> Value {
    match kind {
        Kind::None => Value::None,
        Kind::Bool => Value::bool(true),
        Kind::Int => Value::Int(1),
        Kind::Num => Value::num(1.5).unwrap(),
        Kind::Duration => Value::Duration(Duration(Duration::SECOND)),
        Kind::Time => Value::Time(Time(0)),
        Kind::Text => Value::text("a"),
        Kind::Bytes => Value::bytes([1]),
        Kind::List => Value::list(Vec::new()),
        Kind::Record => value(r#"{"words": []}"#),
    }
}

#[test]
fn each_function_takes_the_kinds_that_the_table_says() {
    for function in FUNCTIONS {
        if matches!(function.run, Run::Pattern) {
            continue;
        }
        // Arguments that the function takes: of the first kind of each parameter, and
        // nothing for one that may be left out.
        let mut fine: Vec<Value> = function
            .params
            .iter()
            .map(|param| {
                if param.optional {
                    Value::None
                } else {
                    sample(param.kinds.kinds().next().unwrap_or(Kind::None))
                }
            })
            .collect();
        // With one of its other arguments, `text` takes a number.
        if function.name == "text" {
            fine[0] = sample(Kind::Int);
        }
        if function.name == "find" {
            fine[1] = fine[0].clone();
        }
        // The code of a failure. What is given `none` where none is taken fails as
        // what is not there, which is told from another `not_there` by its message.
        let code = |args: &[Value]| {
            function
                .call(args, None, &Ahead(0), &mut free())
                .err()
                .map(|failure| match failure.code.as_str() {
                    "not_there" if failure.message.contains("`none`") => "wrong_kind".to_owned(),
                    code => code.to_owned(),
                })
        };
        assert_ne!(
            code(&fine).as_deref(),
            Some("wrong_kind"),
            "{}",
            function.signature()
        );
        for (at, param) in function.params.iter().enumerate() {
            for kind in Kind::ALL {
                let mut args = fine.clone();
                args[at] = sample(kind);
                // Bytes are split at bytes, and a text at a text: one says what the other is.
                if function.name == "split" && at < 2 && kind == Kind::Bytes {
                    args[1 - at] = sample(kind);
                }
                // A part is of the kind of what it is sought in, and an element of any.
                if function.name == "find" && at < 2 {
                    args[1 - at] = sample(if at == 0 { kind } else { Kind::List });
                }
                // A value is held between two ends of its own kind.
                if function.name == "clamp" {
                    args.fill(sample(kind));
                }
                let taken = param.kinds.has(kind) || (param.optional && kind == Kind::None);
                let refused = code(&args).as_deref() == Some("wrong_kind");
                assert_eq!(
                    refused,
                    !taken,
                    "`{}` of {} with {}",
                    param.name,
                    function.signature(),
                    kind.with_article()
                );
            }
        }
    }
}

#[test]
fn what_is_done_with_a_pattern() {
    use crate::pattern::Pattern;
    let pattern = |text: &str| Pattern::new(text).unwrap();
    let shown = |given: Fallible<Value>| match given {
        Ok(given) => written(&given),
        Err(failure) => failure.code.as_str().to_owned(),
    };
    let folder = Value::text("/srv/app/api");
    assert!(patterns::matches(&folder, &pattern(r"^/srv/\w+/"), &mut free()).unwrap());
    assert!(!patterns::matches(&folder, &pattern(r"^/home/"), &mut free()).unwrap());
    assert!(
        patterns::matches(
            &Value::text(r#"say "hi""#),
            &pattern(r#"\"hi\""#),
            &mut free()
        )
        .unwrap()
    );
    assert_eq!(
        patterns::matches(&Value::Int(1), &pattern("1"), &mut free())
            .unwrap_err()
            .code
            .as_str(),
        "wrong_kind"
    );
    let tag = Value::text("v1.20.3 and v2.0");
    let version = pattern(r"v(\d+)\.(\d+)(?:\.(\d+))?");
    assert_eq!(
        shown(patterns::find(&tag, &version, &mut free())),
        r#"{"text": "v1.20.3", "groups": ["1", "20", "3"]}"#
    );
    assert_eq!(
        shown(patterns::find(&Value::text("none"), &version, &mut free())),
        "not_there"
    );
    assert_eq!(
        shown(patterns::find(&Value::None, &version, &mut free())),
        "not_there"
    );
    assert_eq!(
        shown(patterns::all(&tag, &version, &mut free())),
        r#"[{"text": "v1.20.3", "groups": ["1", "20", "3"]}, {"text": "v2.0", "groups": ["2", "0", null]}]"#
    );
    assert_eq!(
        shown(patterns::all(&Value::text("none"), &version, &mut free())),
        "[]"
    );
    // A text that replaces is put in as it is.
    let spaces = pattern(r"\s+");
    assert_eq!(
        shown(patterns::replace(
            &Value::text("a  b \n c"),
            &spaces,
            &Value::text("$1"),
            &Value::None,
            &mut free()
        )),
        r#""a$1b$1c""#
    );
    assert_eq!(
        shown(patterns::replace(
            &Value::text("abc"),
            &spaces,
            &Value::text("-"),
            &Value::None,
            &mut free()
        )),
        r#""abc""#
    );
    assert_eq!(
        shown(patterns::replace(
            &Value::text("ab"),
            &pattern(""),
            &Value::text("-"),
            &Value::None,
            &mut free()
        )),
        r#""-a-b-""#
    );
    assert_eq!(
        shown(patterns::replace(
            &Value::text("abc"),
            &spaces,
            &Value::Int(1),
            &Value::None,
            &mut free()
        )),
        "wrong_kind"
    );
    // What a function gave for each match, in their order.
    let Value::List(new) = value(r#"["one", 2]"#) else {
        panic!()
    };
    let digits = pattern(r"\d");
    let replaced = |text: &str, of: &str| {
        let matches = patterns::Matches::of(&Value::text(of), &digits, &mut free()).unwrap();
        shown(patterns::replace_each(
            &Value::text(text),
            &matches,
            &new,
            &Ahead(0),
            &mut free(),
        ))
    };
    assert_eq!(replaced("a1b2", "a1b2"), r#""aoneb2""#);
    // One text for each match, and the matches of the text itself.
    assert_eq!(replaced("a1b2c3", "a1b2c3"), "wrong_kind");
    assert_eq!(replaced("a", "a1b2"), "wrong_kind");
    assert_eq!(replaced("éé1", "a1b2"), "wrong_kind");
    // The text is gone through once: what the function costs is the values of the
    // matches and no second search.
    let long = Value::text("a1".repeat(640));
    let units = |run: &dyn Fn(&mut Work) -> Fallible<Value>| {
        let mut work = free();
        run(&mut work).unwrap();
        work.units()
    };
    let with_text =
        units(&|work| patterns::replace(&long, &digits, &Value::text("2"), &Value::None, work));
    let found = units(&|work| patterns::all(&long, &digits, work));
    let Value::List(twos) = Value::list(vec![Value::Int(2); 640]) else {
        panic!()
    };
    let with_function = units(&|work| {
        let matches = patterns::Matches::of(&long, &digits, work)?;
        matches.values(&long, &digits, work)?;
        patterns::replace_each(&long, &matches, &twos, &Ahead(0), work)
    });
    let made = 1280_u64.div_ceil(64);
    assert_eq!(with_text, 1280 / 64 * digits.size() + 640 + made);
    assert_eq!(with_function, found + made);
    // A text that grows past the limit of the place.
    let mut small = Work::new(
        None,
        Limits {
            text: 8,
            ..Limits::default()
        },
    );
    assert_eq!(
        shown(patterns::replace(
            &Value::text("a b c"),
            &spaces,
            &Value::text("----"),
            &Value::None,
            &mut small
        )),
        "limit"
    );
}

#[test]
fn a_function_that_makes_much_fails_at_the_limit_of_the_place() {
    let limited = |name: &str, args: &[Value], limits: Limits| {
        let mut work = Work::new(None, limits);
        function_named(name)
            .expect(name)
            .call(args, None, &Ahead(0), &mut work)
            .map(|given| written(&given))
            .map_err(|failure| failure.code.as_str().to_owned())
    };
    let small = Limits {
        text: 8,
        list: 3,
        ..Limits::default()
    };
    assert_eq!(
        limited("split", &[value(r#""a b c""#)], small).unwrap(),
        r#"["a", "b", "c"]"#
    );
    assert_eq!(
        limited("split", &[value(r#""a b c d""#)], small).unwrap_err(),
        "limit"
    );
    assert_eq!(
        limited(
            "replace",
            &[value(r#""aaaa""#), value(r#""a""#), value(r#""bbb""#)],
            small
        )
        .unwrap_err(),
        "limit"
    );
    assert_eq!(
        limited(
            "join",
            &[value(r#"["aaaa", "bbbb"]"#), value(r#""-""#)],
            small
        )
        .unwrap_err(),
        "limit"
    );
    assert_eq!(limited("range", &[value("4")], small).unwrap_err(), "limit");
    assert_eq!(
        limited("flat", &[value("[[1, 2], [3, 4]]")], small).unwrap_err(),
        "limit"
    );
    assert_eq!(
        limited(
            "merge",
            &[value(r#"{"a": 1, "b": 2}"#), value(r#"{"c": 3, "d": 4}"#)],
            small
        )
        .unwrap_err(),
        "limit"
    );
    // Three letters of two bytes that are three letters each in upper case.
    assert_eq!(
        limited(
            "upper",
            &[value(r#""ΐΐΐ""#)],
            Limits {
                text: 12,
                ..Limits::default()
            }
        )
        .unwrap_err(),
        "limit"
    );
    assert_eq!(
        limited("path.ancestors", &[value(r#""/a/b/c/d/e""#)], small).unwrap_err(),
        "limit"
    );
    assert_eq!(
        limited("lines", &[value(r#""a\nb\nc\nd""#)], small).unwrap_err(),
        "limit"
    );
    // And at the units of the place.
    let mut work = Work::new(Some(10), Limits::default());
    let failed =
        function_named("range")
            .unwrap()
            .call(&[Value::Int(11)], None, &Ahead(0), &mut work);
    assert_eq!(failed.unwrap_err().code.as_str(), "limit");
}

/// What an operation gave, as JSON or as the code of its failure, with what it counted.
fn outcome(gave: Fallible<Value>, work: &Work) -> (String, u64) {
    let gave = match gave {
        Ok(gave) => written(&gave),
        Err(failure) => failure.code.as_str().to_owned(),
    };
    (gave, work.units())
}

/// Something that is done with a list: what it gave, and what it counted.
type Done<'a> = Box<dyn Fn(Value) -> (String, u64) + 'a>;

/// A list that `split` or `lines` gave holds the text and the places of its parts, and
/// no text for a part before the part is read. Whatever is done with it, it gives what
/// a list of the same texts gives, and counts the same: also where an element is read
/// and then added to, which counts by whether something else holds the element.
#[test]
fn the_parts_of_a_text_are_a_list_as_any_other() {
    let zone = Ahead(0);
    let (long, longer) = ("x".repeat(200), "y".repeat(70));
    let made: [(&str, Vec<String>); 11] = [
        ("split", vec![r#""a,b,,c""#.into(), r#"",""#.into()]),
        ("split", vec![r#""  a b\tc\n""#.into()]),
        ("split", vec![r#""añb""#.into(), r#""""#.into()]),
        ("split", vec![r#""""#.into(), r#"",""#.into()]),
        ("split", vec![r#""""#.into()]),
        ("split", vec![r#""one::two::""#.into(), r#""::""#.into()]),
        (
            "split",
            vec![format!(r#""{long},b,{longer}""#), r#"",""#.into()],
        ),
        ("split", vec![format!(r#""{long} b  {longer}""#)]),
        ("lines", vec![r#""a\nb\r\n\nc\n""#.into()]),
        ("lines", vec![r#""""#.into()]),
        ("lines", vec![format!(r#""{long}\r\nb\n{longer}""#)]),
    ];
    let more = Value::text("y");
    let read =
        |list: &Value, at: i64| crate::ops::index(list, &Value::Int(at), &Ahead(0), &mut free());
    for (function, args) in &made {
        let args: Vec<Value> = args.iter().map(|arg| value(arg)).collect();
        let parts = || call(function, &args).unwrap();
        // The same texts as a list of values, which never held the text.
        let plain = || value(&written(&parts()));
        let Value::List(list) = parts() else {
            panic!("{function} gives a list")
        };
        let count = list.len() as i64;
        // What is done with a list, each time with a list that nothing was done with.
        let mut done: Vec<Done<'_>> = vec![
            Box::new(|list| outcome(Ok(list), &free())),
            Box::new(|list| {
                let mut work = free();
                let equal = crate::ops::equal(&list, &plain(), &mut work);
                outcome(equal.map(Value::bool), &work)
            }),
            Box::new(|list| {
                let mut work = free();
                outcome(crate::ops::add(&list, &list, &mut work), &work)
            }),
            Box::new(|list| {
                // A list with one holder is added to in place, and one with two is not.
                let (mut alone, mut work) = (list, free());
                let one = Value::list(vec![Value::Int(1)]);
                crate::ops::add_to(&mut alone, &one, &mut work).unwrap();
                let (kept, mut held) = (alone.clone(), alone);
                crate::ops::add_to(&mut held, &one, &mut work).unwrap();
                outcome(Ok(Value::list(vec![kept, held])), &work)
            }),
            Box::new(|list| {
                let (kept, mut changed, mut work) = (list.clone(), list, free());
                let set = crate::ops::put(
                    &mut changed,
                    &[Value::Int(0)],
                    &Value::text("z"),
                    false,
                    &mut work,
                );
                outcome(set.map(|()| Value::list(vec![kept, changed])), &work)
            }),
        ];
        for name in ["len", "join", "sort", "unique"] {
            done.push(Box::new(move |list| {
                let mut work = free();
                let function = function_named(name).expect(name);
                outcome(function.call(&[list], None, &Ahead(0), &mut work), &work)
            }));
        }
        for at in -count - 1..=count {
            done.push(Box::new(move |list| {
                let mut work = free();
                outcome(
                    crate::ops::index(&list, &Value::Int(at), &Ahead(0), &mut work),
                    &work,
                )
            }));
        }
        // An element that is read is held by the list and by what read it. So what is
        // added to it counts the whole of it, until the list is let go.
        let (read, more) = (&read, &more);
        for at in 0..count {
            // Read, and added to while the list holds it.
            done.push(Box::new(move |list| {
                let (mut element, mut work) = (read(&list, at).unwrap(), free());
                let added = crate::ops::add_to(&mut element, more, &mut work);
                outcome(added.map(|()| Value::list(vec![element, list])), &work)
            }));
            // Read twice: one text, with three holders.
            done.push(Box::new(move |list| {
                let (first, mut second) = (read(&list, at).unwrap(), read(&list, at).unwrap());
                drop(list);
                let mut work = free();
                let added = crate::ops::add_to(&mut second, more, &mut work);
                outcome(added.map(|()| Value::list(vec![first, second])), &work)
            }));
            // Read, and added to once the list is let go: in place.
            done.push(Box::new(move |list| {
                let mut element = read(&list, at).unwrap();
                drop(list);
                let mut work = free();
                let added = crate::ops::add_to(&mut element, more, &mut work);
                outcome(added.map(|()| element), &work)
            }));
            // Read, then every element asked for, then added to; and the other way.
            done.push(Box::new(move |list| {
                let mut element = read(&list, at).unwrap();
                let joined = call("join", std::slice::from_ref(&list)).unwrap();
                let mut work = free();
                let added = crate::ops::add_to(&mut element, more, &mut work);
                outcome(
                    added.map(|()| Value::list(vec![element, joined, list])),
                    &work,
                )
            }));
            done.push(Box::new(move |list| {
                let joined = call("join", std::slice::from_ref(&list)).unwrap();
                let mut element = read(&list, at).unwrap();
                let mut work = free();
                let added = crate::ops::add_to(&mut element, more, &mut work);
                outcome(
                    added.map(|()| Value::list(vec![element, joined, list])),
                    &work,
                )
            }));
            // The element of the list itself added to: with the list held once, held
            // twice, and with the element read before.
            done.push(Box::new(move |list| {
                let (mut list, mut work) = (list, free());
                let place = [Value::Int(at)];
                let added = crate::ops::put(&mut list, &place, more, true, &mut work);
                outcome(added.map(|()| list), &work)
            }));
            done.push(Box::new(move |list| {
                let (kept, mut list, mut work) = (list.clone(), list, free());
                let place = [Value::Int(at)];
                let added = crate::ops::put(&mut list, &place, more, true, &mut work);
                outcome(added.map(|()| Value::list(vec![kept, list])), &work)
            }));
            done.push(Box::new(move |list| {
                let (element, mut list, mut work) = (read(&list, at).unwrap(), list, free());
                let place = [Value::Int(at)];
                let added = crate::ops::put(&mut list, &place, more, true, &mut work);
                outcome(added.map(|()| Value::list(vec![element, list])), &work)
            }));
        }
        for (number, done) in done.iter().enumerate() {
            let plain = value(&written(&parts()));
            assert_eq!(done(parts()), done(plain), "{function} {args:?}: {number}");
        }
        // One element that is read makes no other, and the list is the same after it.
        let list = parts();
        for at in 0..count {
            let read = crate::ops::index(&list, &Value::Int(at), &zone, &mut free()).unwrap();
            let Value::List(same) = value(&written(&list)) else {
                panic!("a list")
            };
            assert_eq!(written(&read), written(&same.as_slice()[at as usize]));
        }
    }
    // The counts above are not all the same number: a part of 200 bytes that the list
    // still holds counts 4 units when a byte is added to it, and 1 once it is alone.
    let args = [Value::text(format!("{long},b")), Value::text(",")];
    let list = call("split", &args).unwrap();
    let mut element = read(&list, 0).unwrap();
    let mut work = free();
    crate::ops::add_to(&mut element, &more, &mut work).unwrap();
    assert_eq!(work.units(), 4);
    drop(list);
    let mut work = free();
    crate::ops::add_to(&mut element, &more, &mut work).unwrap();
    assert_eq!(work.units(), 1);
}

/// A list of the parts of a text holds the text, and a file cannot see that it does. So
/// a text that such a list holds is changed as one that nothing else holds: what is
/// added is counted, and not the whole.
#[test]
fn a_text_that_a_list_of_its_parts_holds_counts_as_one_that_nothing_else_holds() {
    let long = "x ".repeat(100);
    let more = Value::text("y");
    let added = |text: &mut Value| {
        let mut work = free();
        crate::ops::add_to(text, &more, &mut work).unwrap();
        work.units()
    };
    // Nothing else holds the text: one unit for the byte that is added.
    let mut alone = Value::text(long.as_str());
    assert_eq!(added(&mut alone), 1);
    // Another value holds it: the whole is counted, 202 bytes.
    let mut held = Value::text(long.as_str());
    let other = held.clone();
    assert_eq!(added(&mut held), 4);
    assert_eq!(written(&other), written(&Value::text(long.as_str())));

    // A list of its parts holds it: counted as alone, and the list has the text as it was.
    let mut line = Value::text(long.as_str());
    let parts = {
        let args = [line.clone(), Value::text(" ")];
        call("split", &args).unwrap()
    };
    assert_eq!(added(&mut line), 1);
    let Value::List(list) = &parts else {
        panic!("a list")
    };
    assert_eq!(list.len(), 101);
    assert_eq!(written(&list.get(99).unwrap()), r#""x""#);
    assert_eq!(written(&list.get(100).unwrap()), r#""""#);
    // The text is now one of its own, and is added to in place.
    assert_eq!(added(&mut line), 1);

    // A list of parts and another value: the whole.
    let mut line = Value::text(long.as_str());
    let parts = {
        let args = [line.clone(), Value::text(" ")];
        call("split", &args).unwrap()
    };
    let other = line.clone();
    assert_eq!(added(&mut line), 4);
    drop((parts, other));

    // The list is let go, or is changed and so holds the text no longer: alone again,
    // also where a copy of the list was made before.
    let mut line = Value::text(long.as_str());
    let (first, second) = {
        let args = [line.clone(), Value::text(" ")];
        let first = call("split", &args).unwrap();
        (first.clone(), first)
    };
    let (mut first, mut second) = (first, second);
    let one = Value::list(vec![Value::Int(1)]);
    crate::ops::add_to(&mut first, &one, &mut free()).unwrap();
    crate::ops::add_to(&mut second, &one, &mut free()).unwrap();
    let (Value::List(first), Value::List(second)) = (&first, &second) else {
        panic!("two lists")
    };
    assert_eq!((first.len(), second.len()), (102, 102));
    let Value::Text(text) = &line else {
        panic!("a text")
    };
    assert!(text.is_alone());
    assert_eq!(added(&mut line), 1);
}

/// The calls that `shell.seen` finds in a text, but for the calls of `cat` and `echo`.
fn seen_but(text: &str) -> String {
    let found = calls("shell.seen", text);
    let kept = found
        .split(" | ")
        .filter(|call| !matches!(call.split(' ').next(), Some("cat" | "echo" | "")));
    kept.collect::<Vec<_>>().join(" | ")
}

#[test]
fn the_lines_of_a_here_document_are_no_calls() {
    for (text, wanted) in [
        // What an agent writes for a message of more than one line.
        (
            "git commit -m \"$(cat <<'EOF'\nit's done\n\nrm the old one\nEOF\n)\" && git push -f",
            "git commit -m $(cat <<'EOF'\nit's done\n\nrm the old one\nEOF\n) | git push -f",
        ),
        ("cat <<'EOF' > a.txt\nit's\nEOF\ngit push", "git push"),
        ("cat <<EOF\nit's \"\nEOF\ngit push", "git push"),
        ("cat <<\\EOF\n$(rm x) it's\nEOF\ngit push", "git push"),
        ("cat <<E\"O\"F\n$(rm x)\nEOF\ngit push", "git push"),
        ("cat <<$'EOF'\n$(rm x)\nEOF\ngit push", "git push"),
        ("cat <<  EOF\nit's\nEOF\ngit push", "git push"),
        ("cat <<''\nit's\n\ngit push", "git push"),
        ("cat 3<<EOF\nit's\nEOF\ngit push", "git push"),
        // The rest of its line is the command line's, and two have their lines in turn.
        (
            "cat <<A - <<'B' && make\none's\nA\ntwo's\nB\ngit push",
            "make | git push",
        ),
        ("cat <<EOF; echo 'a\nb'\nbody's\nEOF\ngit push", "git push"),
        ("cat <<EOF $(ls\n)\nit's\nEOF\ngit push", "ls | git push"),
        // Only the line that is the word ends it. `<<-` takes tabs, and no spaces.
        ("cat <<EOF\nit's\nEOF \nrm x\nEOF\ngit push", "git push"),
        ("cat <<EOF\nit's\n\tEOF\nrm x\nEOF\ngit push", "git push"),
        ("cat <<-EOF\n\tit's\n\tEOF\ngit push", "git push"),
        ("cat <<-EOF\n\tit's\n EOF\nrm x\nEOF\ngit push", "git push"),
        // Inside `$(…)` a line that begins with the word ends it, where a bracket
        // stands behind it.
        ("x=$(cat <<'EOF'\nit's\nEOF )\ngit push", "git push"),
        ("x=$(cat <<'EOF'\nit's\nEOFx )\ngit push", "x | git push"),
        (
            "x=$(cat <<'EOF'\nit's\nEOF rm x; ls )\ngit push",
            "rm x | ls | git push",
        ),
        ("x=$(cat <<EOF\nit's\nEOF \\\n )\ngit push", "git push"),
        ("x=$(cat <<'EOF'\nit's\nEOFx\nEOF\n)\ngit push", "git push"),
        // Of several, the first in the text.
        (
            "x=$(cat <<'EOF'\nit's\nEOF z )\ngit push\ny=$(cat <<'EOF'\nit's\nEOF a )",
            "z | git push | a",
        ),
        // Of two on a line, the second has its lines behind the one that ends the first.
        (
            "echo \"$(cat <<'A'; cat <<'B'\none\nA git 1 )\" && git push\ntwo\nB\ngit 3",
            "git 1 | git push | two | B | git 3",
        ),
        (
            "echo \"$(cat <<''; cat <<'B'\ngit 1 )\" && git push\nB",
            "git 1 | git push | B",
        ),
        (
            "x=$(cat <<'A'; cat <<'B'\nit's\nA ( git 1 )\nit's\nB\n) && git push",
            "git 1 | git push",
        ),
        ("x=$(cat <<'EOF'\nit's\nEOF)\ngit push", "git push"),
        ("x=$(cat <<-'EOF'\n\tit's\n\tEOF)\ngit push", "git push"),
        ("cat <<EOF\nit's\nEOF)\nrm x\nEOF\ngit push", "git push"),
        // What the shell runs in the lines, where no part of the word is quoted.
        (
            "cat <<EOF\nit's $(rm x) `ls` \\$(no) ${y:-$(wc)}\nEOF\ngit push",
            "rm x | ls | wc | git push",
        ),
        // `<<` moves bits in arithmetic.
        ("echo $((1<<2))\ngit push\n2", "git push | 2"),
        ("echo $((1<<2\n+3))\ngit push\n2", "+3 | git push | 2"),
        ("((x = 1<<2))\ngit push\n2", "x = | git push | 2"),
        ("a[1<<2]=x\ngit push\n2]=x", "a[1 | git push | 2]=x"),
        ("echo $(echo ${a[1<<2]}\ngit push\n2]}\n)", "git push | 2]}"),
        (
            "[ -f x ] && cat <<EOF\nit's\nEOF\ngit push",
            "[ -f x ] | git push",
        ),
        // The quotes of a value close inside it, whatever stands in them.
        ("echo \"${x%'\"'}\"; git push", "git push"),
        ("echo \"${x:-\"it's\"}\"; git push", "git push"),
        ("echo ${x:-'a } b'}; git push", "git push"),
        ("echo ${x:-a; b}; git push", "git push"),
        ("echo \"${x%$'\"'}\"; git push", "git push"),
        ("echo ${x:-a\\}b\"}\"}; git push", "git push"),
        ("cat <<< \"${x:-\"it's\"}\"; git push", "git push"),
        ("x=$(echo \"${y%'\"'}\"); git push", "git push"),
        ("x=$(echo ${y:-)}); git push", "git push"),
        // A `'` of `"${x:-…}"` is a character in one shell, and a quote in another.
        ("echo \"${x:-it's}\"; git push", "git push"),
        ("echo \"${x:-'\"'}\"; git push", "git push"),
        ("echo \"${x:-${y:-it's}}\"; git push", "git push"),
        ("echo \"${a[1]:-it's}\"; git push", "git push"),
        ("echo \"${a[1]:-it's}\"; git push; echo 'x}\"", "git push"),
        ("echo \"${?-it's}\"; git push", "git push"),
        ("echo \"${x-it's${a[0]%'\"'}}\"; git push", "git push"),
        (
            "echo \"$(rm x; echo \"${x:-it's}\"; git push)\"",
            "rm x | git push",
        ),
        (
            "rm x; echo \"${x+it's}\"; rm x; git push",
            "rm x | rm x | git push",
        ),
        // What it holds is run, however deep it stands.
        ("echo ${x:-$(rm x)}; git push", "rm x | git push"),
        ("echo \"${x:-\"`rm x`\"}\"; git push", "rm x | git push"),
        ("echo \"${x:-${y:-$(rm x)}$(rm y)}\"", "rm x | rm y"),
        ("cat ${x:-<(rm x)}; git push", "rm x | git push"),
        ("echo \"${x%<(rm x)}\"; git push", "rm x | git push"),
        ("echo \"${x:-<(}\"; git push", "git push"),
        ("echo ${x:-$((1<<2))}\ngit push\n2))}", "git push | 2"),
        // `${ …; }` holds commands, as `$(…)` does.
        ("echo ${ rm x; }; git push", "rm x | git push"),
        (
            "echo \"${ rm x; echo \"it's }\"; }\"; git push",
            "rm x | git push",
        ),
        (
            "echo \"${| { rm x; }; rm y; }\"; git push",
            "rm x | rm y | git push",
        ),
        (
            "echo \"${ case x in x) rm x '\"'; esac; }\"; git push",
            "rm x \" | git push",
        ),
        ("echo \"${ echo a}'\"'; }\"; git push", "git push"),
        // A curly bracket is one only where a command may begin.
        ("echo \"${ echo {; }\"; git push", "git push"),
        ("echo \"${ echo }'\"'; }\"; git push", "git push"),
        ("echo \"${ echo }; echo '\"'; }\"; git push", "git push"),
        (
            "echo \"${ echo $(rm x)}'\"'; }\"; git push",
            "rm x | git push",
        ),
        ("echo \"${ >f echo }'\"'; }\"; git push", "git push"),
        ("echo \"${ echo >& }'\"'; }\"; git push", "git push"),
        ("echo \"${ a=(}); echo }'\"'; }\"; git push", "git push"),
        (
            "echo \"${ [[ a == } ]] }\"; git push",
            "[[ a == } | git push",
        ),
        ("echo \"${ {x }'\"'; }\"; git push", "{x }\" | git push"),
        (
            "echo \"${ a |time }; echo '\"'; }\"; git push",
            "a | time } | } | git push",
        ),
        (
            "echo \"${ a || time { rm x; }; }\"; git push",
            "a | time | rm x | git push",
        ),
        ("echo \"${ { rm x; } }\"; git push", "rm x | git push"),
        ("echo \"${ {(rm x)} }\"; git push", "rm x | git push"),
        (
            "echo \"${ if { rm x; } then rm y; fi }\"; git push",
            "rm x | rm y | git push",
        ),
        (
            "echo \"${ f() { rm x; } }\"; git push",
            "f | rm x | git push",
        ),
        (
            "echo \"${ function f { rm x; } }\"; git push",
            "rm x | git push",
        ),
        (
            "echo \"${ i\\\nf true; then { rm x; } fi }\"; git push",
            "true | rm x | git push",
        ),
        ("echo \"${ rm x; #}'\n}\"; git push", "rm x | git push"),
        // The shells differ in what `time -p` is.
        (
            "echo \"${ time -p }'\"'; }\"; git push",
            "time -p | time -p }\" | }\" | git push",
        ),
        (
            "echo \"${ time -p { rm x; }; }\"; git push",
            "time -p | rm x | git push",
        ),
        (
            "echo \"${ time -x }'\"'; }\"; git push",
            "time -x }\" | }\" | git push",
        ),
        // One that is an argument is a word of its call, as any other.
        ("git push } -f", "git push } -f"),
        ("{ git push { -f; }", "git push { -f"),
        (">f git push } -f", "git push } -f"),
        ("git push > } -f", "git push -f"),
        ("git push ]] -f", "git push ]] -f"),
        ("git push then -f", "git push then -f"),
        ("[[ a ]] && git push } -f", "[[ a | git push } -f"),
        // A command may stand directly behind any word of the shell that ends a part.
        ("if [[ a ]] then git push; fi", "[[ a | git push"),
        (
            "if [[ a && ( b || c )\n]] then git push; fi",
            "[[ a | b | c | git push",
        ),
        (
            "if if rm x; then rm y; fi then git push; fi",
            "rm x | rm y | git push",
        ),
        (
            "if case a in a) rm x;; esac then git push; fi",
            "rm x | git push",
        ),
        ("if case a\nin\nesac then git push; fi", "git push"),
        ("for x do git push; done", "git push"),
        (
            "while for x in }; do rm x; done do git push; done",
            "rm x | git push",
        ),
        (
            "function f while git push; do rm x; done",
            "git push | rm x",
        ),
        (
            "coproc N while git push; do rm x; done",
            "N | git push | rm x",
        ),
        ("time if git push; then rm x; fi", "time | git push | rm x"),
        (
            "case [[ in a) ;; [[) git push ]] -f;; esac",
            "[[ | git push ]] -f",
        ),
        (">[[ git push ]] -f", "git push ]] -f"),
        (
            "echo \"${ a |\ntime }; echo '\"'; }\"; git push",
            "a | time } | } | git push",
        ),
        ("echo \"${ a}'\"'; }\"; git push", "a}\" | git push"),
        ("echo \"${ a=(1) }'\"'; }\"; git push", "1 | }\" | git push"),
        (
            "echo \"${ [[ a =~ (case|x|in|y) ]]; echo '\"'; }\"; git push",
            "[[ a =~ | x | y | git push",
        ),
        // The bracket behind the patterns of a `case` closes nothing.
        (
            "echo \"$(a=(case x in y); echo ')\"')\"; git push",
            "git push",
        ),
        ("echo \"$(case a) it's\"; git push", "git push"),
        (
            "echo \"$(case a in a) echo '\"';; esac)\"; git push",
            "git push",
        ),
        (
            "echo \"$(case a in (b|c) rm x;; a) echo '\"' ;& *) esac)\"; git push",
            "b | c | rm x | a | * | git push",
        ),
        (
            "echo \"$(case a in\n# it's\na) case b in b) echo '\"';; esac; esac)\"; git push",
            "a | git push",
        ),
        (
            "echo \"$(echo case a in; echo ')\"')\"; git push",
            "git push",
        ),
        (
            "echo \"$(case a in a) ;; esac; echo ')\"')\"; git push",
            "git push",
        ),
        (
            "echo \"$(for case in a; do echo ')\"'; done)\"; git push",
            "git push",
        ),
        ("echo $(case a); git push", "git push"),
        ("echo $(( 2*(1<<2) ))\ngit push\n2))", "2* | git push | 2"),
        (
            "cat <<EOF\nit's ${ rm x; }\nEOF\ngit push",
            "rm x | git push",
        ),
        // One that does not close hides nothing.
        ("echo ${x\ngit push", "git push"),
        ("echo ${x \"${y\ngit push\"; rm x", "rm x"),
        // Without a line that ends it, what follows is read as calls, and as its lines.
        ("cat <<EOF\ngit push", "git push"),
        (
            "cat <<EOF\nit's $(git push)\nls",
            "git push | its $(git push)\nls",
        ),
        (
            "bash <<'EOF'\necho \"it's\"\ngit push '",
            "bash | git push  | its",
        ),
        ("cat <<\ngit push", "git push"),
    ] {
        assert_eq!(seen_but(text), wanted, "{text}");
    }
}

/// The inputs of the calls that a function finds, each as a file writes it, or its code.
fn inputs(name: &str, text: &str) -> String {
    match call(name, &[Value::text(text)]) {
        Ok(Value::List(calls)) => {
            let input = |call: &Value| match call {
                Value::Record(call) => match call.get_str("input") {
                    Some(Value::Text(input)) => format!("{:?}", input.as_str()),
                    Some(Value::None) => "none".to_owned(),
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            };
            calls.iter().map(input).collect::<Vec<_>>().join(" | ")
        }
        Ok(other) => panic!("{other:?}"),
        Err(failure) => failure.code.as_str().to_owned(),
    }
}

/// `shell.calls` gives what the program reads, and fails where the text does not say it.
#[test]
fn a_plain_call_has_the_input_that_is_written_for_it() {
    for (text, wanted) in [
        ("ls", "none"),
        ("sh <<'E'\nls\nE", r#""ls\n""#),
        ("sh <<'E'\nls\nE\n", r#""ls\n""#),
        ("cat <<E\nE", r#""""#),
        ("cat <<< x", r#""x\n""#),
        ("cat <<< 'a  $b' -n", r#""a  $b\n""#),
        ("cat <<< ''", r#""\n""#),
        ("cat <<<a=1", r#""a=1\n""#),
        // It may stand before the words, and what follows it on its line goes on.
        ("<<E cat -n\nx\nE", r#""x\n""#),
        ("cat <<E && ls\nx\nE\npwd", r#""x\n" | none | none"#),
        ("cat <<E | sh\nx\nE", r#""x\n" | none"#),
        ("cat <<E &&\nx\nE\nls", r#""x\n" | none"#),
        (
            "cat <<A; cat <<B\na\nA\nb\nB\nls",
            r#""a\n" | "b\n" | none"#,
        ),
        ("ls | cat; cat <<< x", r#"none | none | "x\n""#),
        ("cat <<\\\nE\nx\nE", r#""x\n""#),
        // A quote in the lines opens nothing, and a call in them is none.
        ("cat <<E\nit's && rm x\nE\nls", r#""it's && rm x\n" | none"#),
        // Where the word is quoted, the lines are as they are written.
        (
            "cat <<'E'\n$X `y` \\$ \\\\ \\\nz\nE",
            r#""$X `y` \\$ \\\\ \\\nz\n""#,
        ),
        ("cat <<\\E\n$X\nE", r#""$X\n""#),
        ("cat <<E''\n$X\nE", r#""$X\n""#),
        // Where it is not, the shell reads a backslash before three characters.
        ("cat <<E\n\\$X \\\\ \\n\nE", r#""$X \\ \\n\n""#),
        ("cat <<E\n\\`a\\` \\\" \\'\nE", r#""`a` \\\" \\'\n""#),
        ("cat <<E\na \\\nb\nE", r#""a b\n""#),
        ("cat <<E\na\\\nE\nE", r#""aE\n""#),
        ("cat <<E\na\\\\\nE", r#""a\\\n""#),
        // The tabs that `<<-` takes away, at the head of a line alone.
        ("cat <<-E\n\t\ta\tb\n\tE", r#""a\tb\n""#),
        ("cat <<-'E'\n\ta\\\n\tb\n\tE", r#""a\\\nb\n""#),
        ("cat <<E\n\ta\\\n\tb\nE", r#""\ta\tb\n""#),
        // The characters that bash keeps for itself are as others where it reads nothing.
        ("cat <<'E'\n\u{1}\\\u{7f}\nE", r#""\u{1}\\\u{7f}\n""#),
        ("cat '\r' <<E\nx\r\nE", r#""x\r\n""#),
        ("cat <<E\r\nx\r\nE\r\nls", r#""x\r\n" | none"#),
        // A carriage return is a part of the word.
        ("cat <<< x\r\n", r#""x\r\n""#),
        ("cat <<< a\rb", r#""a\rb\n""#),
        ("echo exec <<< x; exec ls", r#""x\n" | none"#),
    ] {
        assert_eq!(inputs("shell.calls", text), wanted, "{text}");
    }
    for more in [
        // The shell computes a part.
        "cat <<E\n$X\nE",
        "cat <<E\n$(ls)\nE",
        "cat <<E\n`ls`\nE",
        "cat <<E\n5$\nE",
        "cat <<E\n\\\\$X\nE",
        "cat <<< $X",
        "cat <<< \"$X\"",
        "cat <<< ~",
        "cat <<< *",
        "cat <<< $'a'",
        // The end is missing, or the word.
        "cat <<E\nx",
        "cat <<'E'\nx",
        "cat <<E",
        "cat <<E\nx\nE ",
        "cat <<E\nx\n E",
        "cat <<E\nx\\\nE",
        "cat <<A <<B\nx\nA",
        "cat <<",
        "cat <<<",
        "cat <<<\nls",
        "cat <<<; ls",
        "cat <<< && ls",
        // The shells do not agree on what the word is, or on what the call reads.
        "cat <<$'E'\nx\nE",
        "cat <<$E\nx\n$E",
        "cat <<`E`\nx\n`E`",
        "cat <<A <<B\na\nA\nb\nB",
        "cat <<A <<< b\na\nA",
        "cat <<< a <<A\na\nA",
        "cat <<< a <<< b",
        "cat 3<<E\nx\nE",
        "cat 0<<E\nx\nE",
        "cat 1\\\n2<<E\nx\nE",
        "cat 3<<< x",
        "cat {fd}<<E\nx\nE",
        "ls | sh <<E\nx\nE",
        "ls | <<E sh\nx\nE",
        "ls |\nsh <<< x",
        "ls || a | sh <<< x",
        "cat <<-E\na\\\n\tb\nE",
        "cat <<-E\n\\\n\tb\nE",
        "cat <<-E\n\ta\\\nb\n\tE",
        "cat <<-E\n\t\\\nb\n\tE",
        "cat <<-E\nx\n\t\\\n\tE\n",
        "cat <<-EOF\nx\nEO\\\n\tF\nEOF",
        // Not every shell takes a line that is joined from two for the end.
        "cat <<EOF\nx\nEO\\\nF\nEOF",
        "cat <<E\nx\nE\\\n\nE",
        "cat <<E\n\\\nE\nls",
        // bash hands these over in its own way, or does not find the end.
        "cat <<'\u{1}E'\nx\n\u{1}E\nls",
        "cat <<\\E\u{7f}\nx\nE\u{7f}\nls",
        "cat <<\u{1}\nx\n\u{1}",
        "cat <<E\n\\\u{7f}\nE",
        "cat <<E\n\u{1}\nE",
        "cat <<< \"\\\u{7f}\"",
        "cat <<< \u{1}",
        // The calls behind it read it too.
        "exec <<< x; cat",
        "exec <<'E'\nx\nE\ncotl run -",
        "command -p -- exec <<< x",
        "'exec' -a b <<< x",
        // A shell may leave this out, and then the line is the end.
        "cat <<'E'\nx\nE\0\nls\nE",
        // It stands beside no call, or beside a file.
        "<<E\nx\nE",
        "ls; <<< x",
        "cat <<E > f\nx\nE",
        "cat <<< x < f",
        "{ cat; } <<E\nx\nE",
        "(cat) <<< x",
        "X=1 cat <<< x",
        "cat <<E # x\nx\nE",
    ] {
        assert_eq!(inputs("shell.calls", more), "bad_input", "{more}");
    }
}

/// `shell.seen` gives the input as it is written, for a rule that refuses.
#[test]
fn a_call_that_is_seen_has_the_input_that_is_written_for_it() {
    for (text, wanted) in [
        ("ls", "none"),
        ("cat <<E\n$X\nE", r#""$X\n""#),
        ("cat <<E\n\\$X \\\\ a\\\nb\nE", r#""\\$X \\\\ a\\\nb\n""#),
        ("cat <<< $X", r#""$X\n""#),
        ("cat <<-E\n\ta\n\tE", r#""a\n""#),
        // Several follow one another, and `0` is the input too.
        ("cat <<A <<< b 0<<C\na\nA\nc\nC", r#""a\nb\nc\n""#),
        ("cat 3<<A <<B 4<<< c\na\nA\nb\nB", r#""b\n""#),
        // The command behind a program that runs one reads it too.
        ("sudo -u a timeout 5 cat <<< x", r#""x\n" | "x\n" | "x\n""#),
        ("find . -exec cat {} + <<< x", r#""x\n" | "x\n""#),
        ("env -S 'cat -n' <<< x", r#""x\n" | "x\n""#),
        ("ls | cat <<< x", r#"none | "x\n""#),
        // What stands at a group or a loop is given to no call, nor to the next.
        ("{ cat; } <<E\nx\nE\nls", "none | none"),
        ("while read a; do ls; done <<< x; ls", "none | none | none"),
        ("cat $(ls) <<< x", r#"none | "x\n""#),
        // Where its end is missing, the lines are the rest of the text, for the first.
        ("cat <<A; cat <<B\nx", r#""x" | none | none"#),
        // bash does not find this end, and the others do.
        (
            "cat <<'\u{1}E'\nx\n\u{1}E\nls",
            r#""x\n\u{1}E\nls" | none | none | none | "x\n""#,
        ),
        ("cat <<\u{1}E\nx\n\u{1}E\nls", r#""x\n" | none"#),
        // No stream has such a number.
        ("cat 2147483648<<E\nx\nE", r#""x\n""#),
        ("cat 2147483647<<E\nx\nE", "none"),
        ("cat <<< x\r\n", r#""x\n""#),
        ("cat <<< a\rb", r#""a\rb\n" | "a\n""#),
    ] {
        assert_eq!(inputs("shell.seen", text), wanted, "{text}");
    }
    // One call with two inputs is two, also where a shell reads the text of the first.
    let twice = "sh <<'E'\ncat <<< a\nE\ncat <<< b; cat <<< a";
    // The last two are `b` and `a`, which the shell might read as calls.
    let wanted = r#""cat <<< a\n" | "b\n" | "a\n" | none | none"#;
    assert_eq!(inputs("shell.seen", twice), wanted);
}

/// No `$` and no backtick stands in these lines, and yet the shell changes them: read as
/// they are written, the call is inside a text.
#[test]
fn the_input_of_a_plain_call_is_what_the_shell_hands_over() {
    let text = "cotl run - <<E\nlet a = \"hello\\\\\\\"\nfile.remove 'x'\n# \"\nE";
    let wanted = r##""let a = \"hello\\\\\"\nfile.remove 'x'\n# \"\n""##;
    assert_eq!(inputs("shell.calls", text), wanted);
}

/// A backslash before the end of a line joins two lines, wherever a shell reads it.
#[test]
fn a_line_that_a_backslash_joins_is_one_with_the_next() {
    for (text, wanted) in [
        ("git \\\n  push -f", "git push -f"),
        (
            "git push \\\n  --force \\\n  origin",
            "git push --force origin",
        ),
        ("\\\n  git push \\\n", "git push"),
        ("gi\\\nt pu\\\nsh", "git push"),
        ("git \"pu\\\nsh\"", "git push"),
        ("make &\\\n& git push |\\\n| ls", "make | git push | ls"),
    ] {
        assert_eq!(calls("shell.calls", text), wanted, "{text}");
        assert_eq!(calls("shell.seen", text), wanted, "{text}");
    }
    for (text, wanted) in [
        ("A\\\nB=1 git push", "git push"),
        ("{\\\n git push; }", "git push"),
        ("ls >\\\n> x git", "ls git"),
        ("ls >\\\n&1 git", "ls git"),
        ("echo \"$\\\n(git push) it's\"", "git push"),
        ("echo $\\\n(\\\n(1<<2))\ngit push\n2", "git push | 2"),
        ("echo $(echo $\\\n(ls) `git \\\n push`)", "ls | git push"),
        ("cat <\\\n(git push)", "git push"),
        // In brackets, a comment begins behind it, and a text to run in arithmetic.
        ("echo \"$(ls \\\n# it's\n)\" && git push", "ls | git push"),
        (
            "echo \"$((1 + $\\\n(cat <<EOF\nit's\nEOF\n)))\" && git push",
            "1 + $\\\n(cat <<EOF\nit's\nEOF\n) | git push",
        ),
        ("bash <\\\n<\\\n< 'git push'", "bash | git push"),
        // It joins nothing in single quotes and at the end of a comment.
        ("echo 'a\\\ngit push'", ""),
        ("ls # it's \\\ngit push", "ls | git push"),
        // The word of a here-document.
        (
            "cat <<\\\nEOF\nit's\n$(rm x)\nEOF\ngit push",
            "rm x | git push",
        ),
        (
            "cat <<EO\\\nF\nit's\n$(rm x)\nEOF\ngit push",
            "rm x | git push",
        ),
        (
            "cat << \\\n \\\nEOF\nit's\n$(rm x)\nEOF\ngit push",
            "rm x | git push",
        ),
        (
            "cat <<\"EO\\\nF\"\nit's\n$(rm x)\nEOF\ngit push",
            "git push",
        ),
        ("cat <<\\\n'EOF'\nit's\n$(rm x)\nEOF\ngit push", "git push"),
        ("cat <\\\n<EOF\nit's\nEOF\ngit push", "git push"),
        ("cat <<\\\n-EOF\nit's\n\tEOF\ngit push", "git push"),
        // Its lines: joined where no part of the word is quoted, and else not.
        ("cat <<EOF\na\\\nEOF\nit's\nEOF\ngit push", "git push"),
        ("cat <<'EOF'\nit's\na\\\nEOF\ngit push", "git push"),
        ("cat <<EOF\nit's\na\\\\\nEOF\ngit push", "git push"),
        ("cat <<EOF\nit's\nE\\\nO\\\nF\ngit push", "git push"),
        ("cat <<EOF\nit's\n\\\nEOF\ngit push", "git push"),
        (
            "cat <<'EOF'\nit's\nEO\\\nF\nrm x\nEOF\ngit push",
            "git push",
        ),
        ("cat <<-EOF\nit's\n\tEO\\\nF\ngit push", "git push"),
        (
            "cat <<-EOF\nit's\n\tEO\\\n\tF\nrm x\nEOF\ngit push",
            "git push",
        ),
        (
            "cat <<EOF\n$\\\n(rm x) it's\nEOF\ngit push",
            "rm x | git push",
        ),
        // A comment is over at the end of its line, and the lines begin there.
        (
            "cat <<EOF # so \\\nEOF\ngit push\ncat <<EOF\nit's\nEOF\nls",
            "git push | ls",
        ),
        (
            "cat <<EOF # so \\\nEO\\\nF\ngit push\ncat <<EOF\nit's\nEOF\nls",
            "git push | ls",
        ),
    ] {
        assert_eq!(seen_but(text), wanted, "{text}");
    }
}

/// The line that ends a here-document is its word and nothing else, whatever characters
/// it has, and in `$(…)` a bracket may stand behind it.
#[test]
fn a_here_document_ends_at_its_whole_word() {
    for word in [
        "END-DOC",
        "EOF.1",
        "A B",
        "A)B",
        "A)",
        "-",
        "\u{e9}\u{4e2d}",
        "\tE",
    ] {
        for text in [
            format!("cat <<'{word}'\nit's\n{word}\ngit push"),
            format!("echo $(cat <<'{word}'\nit's\n{word})\ngit push"),
            format!("echo \"$(cat <<'{word}'\nit's\n{word}x\nit's {word})\n{word})\" && git push"),
        ] {
            assert_eq!(seen_but(&text), "git push", "{text}");
        }
    }
    for (text, wanted) in [
        ("cat <<$'E\\x4fF'\nit's\n$(rm x)\nEOF\ngit push", "git push"),
        ("cat <<$(a b)\nit's\n$(a b)\ngit push", "git push"),
        ("cat <<$x\nit's\n$x\ngit push", "git push"),
        // The end of a line of Windows is a part of the word and of the line.
        ("cat <<EOF\r\nit's\r\nEOF\r\ngit push\r\n", "git push"),
        ("cat <<EOF\nEOF\r\nit's\nEOF\ngit push", "git push"),
        // Within a line it is a part of the word for a shell, and may be meant as a blank.
        ("echo a\r\ngit push\r", "git push"),
        ("<<< a\rb git push -f", "git push -f | b git push -f"),
        ("git push\r-f", "git push\r-f | git push -f"),
        // For some a blank ends a bracket that a word opened, and for bash not everywhere.
        (
            "echo a[b <<EOF\nit's\nEOF\ngit push",
            "its\nEOF\ngit push | git push",
        ),
        ("a[1 <<E]=x\ngit push\nE", "a[1 | git push | E | a[1"),
        ("a=([1 <<E]=x)\ngit push\nE", "[1 | git push | E | [1"),
        ("echo $[ 1 <<E ]\ngit push\nE", "git push | E"),
        // Inside `$(…)` too: read as a here-document alone, the quote goes on over the push.
        (
            "echo \"$(echo a[1 <<E]\n)\"; git push; echo \"\nE]\n)\"",
            "git push",
        ),
        // One that is closed again says nothing of what stands behind it.
        (
            "ls [a b]; [ x ] && cat <<E\nit's\nE\ngit push",
            "ls [a b] | [ x ] | git push",
        ),
    ] {
        assert_eq!(seen_but(text), wanted, "{text}");
    }
}

/// `$'…'` is a quote in which a backslash is read.
#[test]
fn a_quote_with_backslashes_ends_where_it_does_in_a_shell() {
    for (text, wanted) in [
        ("echo $'it\\'s' && git push", "git push"),
        ("echo $'\\\\' && git push", "git push"),
        ("echo \"$(echo $'it\\'s')\" && git push", "git push"),
        ("echo \"$'\" && git push", "git push"),
        // The end is found before what stands in it is read: `\c` takes no quote.
        ("echo $'\\c' && git push", "git push"),
        ("echo $'\\c\\'' \"it's\" && git push", "git push"),
        ("echo \"$(echo $'\\c')\" && git push", "git push"),
        ("cat <<$'E\\c'\nit's\nE\\c\ngit push", "git push"),
        (
            "git $'\\c' $'\\ca\\c?' $'\\c\\\\b' $'\\c\\'b'",
            "git \\c \u{1}\u{7f} \u{1c}b \u{1c}'b",
        ),
        ("git $'push' $\"-f\"", "git push -f"),
        ("git p$'u'sh", "git push"),
        (
            "git $'\\160\\x75\\u0073\\U00000068' $'\\t\\q\\x' $'a\\0b'c",
            "git push \t\\q\\x ac",
        ),
        ("git $'\\xc3\\xa9' $'\\?\\\"'", "git \u{e9} ?\""),
        // One that is left open takes the rest.
        ("echo $'a\\", ""),
        ("echo $'\\x", ""),
        ("echo $'\\c", ""),
    ] {
        assert_eq!(seen_but(text), wanted, "{text}");
    }
    // A shell that does not know the quote has another word there.
    assert_eq!(calls("shell.calls", "git $'push'"), "bad_input");
    assert_eq!(calls("shell.calls", "git $\"push\""), "bad_input");
}

#[test]
fn an_input_that_a_shell_may_run_is_a_command_line() {
    for (text, wanted) in [
        (
            "bash <<'EOF'\necho \"it's\"\ngit push\nEOF",
            "bash | git push | its",
        ),
        (
            "cat <<'EOF' | sudo sh\ngit push\nEOF",
            "sudo sh | sh | git push",
        ),
        ("bash -s <<-X\n\tgit push\n\tX", "bash -s | git push"),
        ("bash <<< 'git push'", "bash | git push"),
        ("cat <<< 'git push'", ""),
        ("cat <<< \"$(git push)\"", "git push"),
        (
            "docker exec -i web /bin/sh <<X\ngit push\nX",
            "docker exec -i web /bin/sh | git push",
        ),
        (". /dev/stdin <<X\ngit push\nX", ". /dev/stdin | git push"),
        ("ssh build <<X\ngit push\nX", "ssh build | git push"),
        (
            "cat > x <<'X'\ngit push\nX\nchmod +x x && bash x",
            "chmod +x x | bash x | git push",
        ),
        // An input in an input.
        (
            "bash <<'A'\nit() { :; }\nzsh <<'B'\ngit push\nB\nA",
            "bash | it | : | zsh | git push",
        ),
        ("python3 <<'X'\ngit push\nX", "python3"),
    ] {
        assert_eq!(seen_but(text), wanted, "{text}");
    }
    let whole = "eval \"$(cat <<'X'\ngit push\nX\n)\"";
    assert!(
        seen_but(whole).ends_with("| git push"),
        "{}",
        seen_but(whole)
    );
}

/// The texts of `tests/shell.jsonl`, each with the numbers that bash gave to `git` when it
/// ran it (`tests/shell.py`). More may be seen than was run, and never less.
#[test]
fn every_call_that_a_shell_makes_is_seen() {
    let (mut texts, mut too_deep, mut missed) = (0, 0, Vec::new());
    for line in include_str!("../../tests/shell.jsonl").lines() {
        let Value::Record(case) = value(line) else {
            panic!("{line}")
        };
        let (Some(Value::Text(text)), Some(Value::List(ran))) =
            (case.get_str("text"), case.get_str("ran"))
        else {
            panic!("{line}")
        };
        texts += 1;
        let seen = calls("shell.seen", text.as_str());
        if seen == "limit" {
            too_deep += 1;
            continue;
        }
        let given: Vec<u64> = seen
            .split(" | ")
            .filter(|call| call.starts_with("git "))
            .flat_map(|call| call.split(' '))
            .filter_map(|word| word.parse().ok())
            .collect();
        for number in ran.iter().map(written) {
            if !given.contains(&number.parse().expect("a number")) {
                missed.push(format!("{number} of\n{text}\n{seen}", text = text.as_str()));
            }
        }
    }
    assert!(texts > 2500 && too_deep < 20, "{texts}, {too_deep}");
    assert!(
        missed.is_empty(),
        "{} arguments are not seen: {}",
        missed.len(),
        missed[0]
    );
}

/// How long this thread has worked: what else the machine does adds next to nothing to it.
/// Where the system does not say so, it is the time on the wall.
fn worked() -> std::time::Duration {
    static BEGAN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let said = std::fs::read_to_string("/proc/thread-self/schedstat").ok();
    let said = said.and_then(|said| said.split(' ').next()?.parse().ok());
    said.map_or_else(
        || BEGAN.get_or_init(std::time::Instant::now).elapsed(),
        std::time::Duration::from_nanos,
    )
}

/// A text with many here-documents or many `${…}` that nothing ends, or that hold one
/// another, is read at once: looking for each end by itself would take minutes.
#[test]
fn what_nothing_ends_is_read_in_one_pass() {
    let shapes: [&dyn Fn(usize) -> String; 31] = [
        // What a shell may get, once for each of many calls or in one another.
        &|_| "echo 'echo a\\\\n' | sh; ".to_owned(),
        &|_| "printf '%s %s\\n' a b c | sh; ".to_owned(),
        &|_| "printf \"$x\" a b c | sh; ".to_owned(),
        &|at| if at == 0 { "sh; echo " } else { "a\\\\b " }.to_owned(),
        &|at| if at == 0 { "sh; printf '%s' " } else { "a " }.to_owned(),
        &|_| "trap a 0; sudo `a`; ".to_owned(),
        &|at| format!("a <<w{at}\n"),
        &|_| "a <<w\n".to_owned(),
        &|_| "a <<w ".to_owned(),
        &|at| format!("$(a <<w{at}\n)"),
        &|_| "((a <<w\n".to_owned(),
        // Lines that are joined, behind a comment and in the lines and the word.
        &|_| "a <<w # \\\n".to_owned(),
        &|at| {
            if at < 50_000 {
                "a <<w ".to_owned()
            } else {
                "\\\n".to_owned()
            }
        },
        &|at| match at {
            0..50_000 => "a <<w ".to_owned(),
            50_000 => "# \\\nw".to_owned(),
            _ => "\\\n".to_owned(),
        },
        // Words with brackets, and lines that begin as many of them do.
        &|at| format!("$(a <<'{}'\n{}\n", ")".repeat(at % 300), ")".repeat(at % 7)),
        &|_| "$(<<$(<<".to_owned(),
        &|_| "$'\\'".to_owned(),
        // Many on one line, each ended by a line with a bracket in it.
        &|at| match at {
            0 => "$(".to_owned(),
            1..50_000 => "a <<w ".to_owned(),
            50_000 => "\n".to_owned(),
            _ => "w ( )\n".to_owned(),
        },
        // Values that nothing closes, and that hold one another, quotes and commands.
        &|_| "${".to_owned(),
        &|_| "\"${x:-".to_owned(),
        &|_| "\"${x:-'".to_owned(),
        &|_| "${a[".to_owned(),
        &|_| "${x:-$(".to_owned(),
        &|_| "\"${x:-it's}\"; ".to_owned(),
        &|at| if at < 50_000 { "${x:-" } else { "}" }.to_owned(),
        // Words and commands in a bracket: one word with many brackets, and many a
        // `case` and many groups, which nothing ends or which one bracket ends.
        &|at| if at == 0 { "$(" } else { "a=()" }.to_owned(),
        &|at| if at == 0 { "$(" } else { "a=(" }.to_owned(),
        &|at| if at == 0 { "${ " } else { "{ " }.to_owned(),
        &|at| if at < 50_000 { "${ { " } else { "}" }.to_owned(),
        &|_| "$(case a in a) ".to_owned(),
        &|at| match at {
            0 => "$(".to_owned(),
            1..99_999 => "case a in a) ".to_owned(),
            _ => ")".to_owned(),
        },
    ];
    for (number, shape) in shapes.iter().enumerate() {
        let text: String = (0..100_000).map(shape).collect();
        let began = worked();
        drop(call("shell.seen", &[Value::text(text)]));
        let took = worked().saturating_sub(began);
        assert!(
            took < std::time::Duration::from_secs(20),
            "{number}: {took:?}"
        );
    }
}

#[test]
fn a_text_as_one_word_of_a_command_line() {
    for (text, word) in [
        ("a b", "'a b'"),
        ("", "''"),
        ("it's", r"'it'\''s'"),
        ("''", r"''\'''\'''"),
        ("$(rm x) `y` \\ \"", "'$(rm x) `y` \\ \"'"),
        ("A=1", "'A=1'"),
        ("if", "'if'"),
        ("一\n二", "'一\n二'"),
    ] {
        let quoted = call("shell.quote", &[Value::text(text)]).unwrap();
        assert_eq!(written(&quoted), written(&Value::text(word)));
        // What reads a command line gives the text back.
        let read = call("shell.words", &[Value::text(format!("{word} {word}"))]).unwrap();
        let twice = Value::list(vec![Value::text(text), Value::text(text)]);
        assert_eq!(written(&read), written(&twice));
    }
    let null = call("shell.quote", &[Value::text("a\0b")]).unwrap_err();
    assert_eq!(null.code.as_str(), "bad_input");
}

/// The message of a failure of a function that is given one text.
fn says(name: &str, text: &str) -> String {
    call(name, &[Value::text(text)])
        .expect_err(text)
        .message
        .clone()
}

/// What a function that takes a text gives for it, as JSON, or the code of its failure.
fn of_text(name: &str, text: &str) -> String {
    gives(name, &[&written(&Value::text(text))])
}

#[test]
fn csv_is_read_row_by_row() {
    let rows = |text: &str| of_text("csv.rows", text);
    assert_eq!(rows("a,b\n1,2\n"), r#"[["a", "b"], ["1", "2"]]"#);
    // The last line may end with the text, and a line ends in either of two ways.
    assert_eq!(rows("a,b\r\n1,2"), r#"[["a", "b"], ["1", "2"]]"#);
    assert_eq!(rows("a,\n,b"), r#"[["a", ""], ["", "b"]]"#);
    assert_eq!(rows("a,"), r#"[["a", ""]]"#);
    // An empty line is no row. One field that is empty stands in quotes.
    assert_eq!(rows(""), "[]");
    assert_eq!(rows("\n\r\n\n"), "[]");
    assert_eq!(rows("\na\n\n\"\"\nb\n"), r#"[["a"], [""], ["b"]]"#);
    // Quotes, with what they hold.
    assert_eq!(
        rows("\"a, b\",\"say \"\"hi\"\"\",\"l\nm\"\r\n"),
        r#"[["a, b", "say \"hi\"", "l\nm"]]"#
    );
    // A quote inside a field is a character, and so are spaces and a `\r` alone.
    assert_eq!(
        rows("5\" pipe, x ,a\rb\n"),
        r#"[["5\" pipe", " x ", "a\rb"]]"#
    );
    // A byte order mark is no part of the first field, in quotes or not.
    assert_eq!(rows("\u{feff}a,b"), r#"[["a", "b"]]"#);
    assert_eq!(rows("\u{feff}\"a\",b"), r#"[["a", "b"]]"#);
    // Another character between two fields, which may take more than a byte.
    assert_eq!(
        gives("csv.rows", &[r#""a\tb,c""#, r#""\t""#]),
        r#"[["a", "b,c"]]"#
    );
    assert_eq!(
        gives("csv.rows", &[r#""a·\"b·c\"""#, r#""·""#]),
        r#"[["a", "b·c"]]"#
    );
    for sep in [r#""""#, r#"",,""#, r#""\"""#, r#""\n""#, r#""\r""#] {
        assert_eq!(gives("csv.rows", &[r#""a""#, sep]), "bad_input", "{sep}");
    }
    assert_eq!(gives("csv.rows", &["1"]), "wrong_kind");
    assert_eq!(
        says("csv.rows", "a\n\"b\nc"),
        "`csv.rows`: the quote that opens a field on line 2 is not closed"
    );
    assert_eq!(
        says("csv.rows", "a\n\"b\nc\"d\n"),
        "`csv.rows`: on line 3, something stands behind the quote that closes a field: a quote inside a field in quotes is written twice"
    );
}

#[test]
fn csv_with_a_head_gives_records() {
    let parse = |text: &str| of_text("csv.parse", text);
    assert_eq!(
        parse("name,size\na,1\n\"b,c\",\n"),
        r#"[{"name": "a", "size": "1"}, {"name": "b,c", "size": ""}]"#
    );
    assert_eq!(parse(""), "[]");
    assert_eq!(parse("name,size\n"), "[]");
    // A name may be empty, as in the first column that some programs write.
    assert_eq!(parse(",a\n0,x\n"), r#"[{"": "0", "a": "x"}]"#);
    assert_eq!(
        gives("csv.parse", &[r#""a;b\n1;2\n""#, r#"";""#]),
        r#"[{"a": "1", "b": "2"}]"#
    );
    // The line is that of the text, over empty lines and lines within quotes.
    assert_eq!(
        says("csv.parse", "a,b\n\n\"1\n2\",3\n4\n"),
        "`csv.parse`: the row on line 5 has 1 field, and the head has 2"
    );
    assert_eq!(
        says("csv.parse", "a,b\n1,2,3\n"),
        "`csv.parse`: the row on line 2 has 3 fields, and the head has 2"
    );
    assert_eq!(
        says("csv.parse", "a,b,a\n"),
        "`csv.parse`: the head has the name `a` twice: `csv.rows` gives the rows as lists"
    );
}

#[test]
fn csv_is_written() {
    let text = |args: &[&str]| match call(
        "csv.text",
        &args.iter().map(|arg| value(arg)).collect::<Vec<_>>(),
    ) {
        Ok(Value::Text(text)) => text.as_str().to_owned(),
        Ok(other) => panic!("{other:?}"),
        Err(failure) => failure.code.as_str().to_owned(),
    };
    // Records, by the names of the first, in whatever order the others have them.
    assert_eq!(
        text(&[r#"[{"a": 1, "b": null}, {"b": "x,y", "a": true}]"#]),
        "a,b\n1,\ntrue,\"x,y\"\n"
    );
    assert_eq!(text(&[r#"[{"a": 1, "b": 2}]"#, r#"["b"]"#]), "b\n2\n");
    assert_eq!(text(&["[]", r#"["a", "b"]"#]), "a,b\n");
    assert_eq!(text(&["[]"]), "");
    // Lists, of any length, and with a row of names where one is given.
    assert_eq!(text(&[r#"[["a"], ["b", 1.5]]"#]), "a\nb,1.5\n");
    assert_eq!(text(&[r#"[["a", 1]]"#, r#"["x", "y"]"#]), "x,y\na,1\n");
    // What needs quotes has them, and nothing else has.
    assert_eq!(
        text(&[r#"[["a\"b", "c\nd", "e\rf", " g ", "\ufeffh", "it's;"]]"#]),
        "\"a\"\"b\",\"c\nd\",\"e\rf\", g ,\"\u{feff}h\",it's;\n"
    );
    assert_eq!(text(&[r#"[[""], [null], ["", ""]]"#]), "\"\"\n\"\"\n,\n");
    assert_eq!(
        text(&[r#"[["a;b", 1.5]]"#, "null", r#"";""#]),
        "\"a;b\";1.5\n"
    );
    assert_eq!(
        text(&[r#"[["a;b", 1.5]]"#, "null", r#"".""#]),
        "a;b.\"1.5\"\n"
    );
    // What would be lost, and what has no form.
    for (list, code) in [
        (r#"[{"a": 1}, {"b": 1}]"#, "not_there"),
        (r#"[{"a": 1}, {"a": 1, "b": 1}]"#, "not_there"),
        ("[[]]", "not_there"),
        ("[{}]", "not_there"),
        (r#"[{"a": 1}, ["b"]]"#, "wrong_kind"),
        (r#"[["b"], {"a": 1}]"#, "wrong_kind"),
        ("[[[1]]]", "wrong_kind"),
        (r#"["a"]"#, "wrong_kind"),
        ("[null]", "not_there"),
    ] {
        assert_eq!(text(&[list]), code, "{list}");
    }
    for (columns, code) in [
        (r#"["c"]"#, "not_there"),
        (r#"["a", "a"]"#, "bad_input"),
        ("[]", "bad_input"),
        ("[1]", "wrong_kind"),
    ] {
        assert_eq!(text(&[r#"[{"a": 1}]"#, columns]), code, "{columns}");
    }
    assert_eq!(text(&[r#"[["a", 1]]"#, r#"["x"]"#]), "not_there");
    // A duration and a time are written as in a text.
    let list = Value::list(vec![Value::list(vec![
        Value::Duration(Duration(90 * Duration::SECOND)),
        Value::Time(Time(0)),
    ])]);
    assert_eq!(
        written(&call("csv.text", &[list]).unwrap()),
        r#""90s,1970-01-01T00:00:00Z\n""#
    );
}

#[test]
fn csv_is_bounded_and_counts() {
    let units = |name: &str, args: &[Value], limits: Limits| {
        let mut work = Work::new(None, limits);
        let given = function_named(name)
            .unwrap()
            .call(args, None, &Ahead(0), &mut work);
        (
            work.units(),
            given.err().map(|failure| failure.code.as_str().to_owned()),
        )
    };
    let few = Limits {
        list: 3,
        text: 40,
        ..Limits::default()
    };
    let text = |text: &str| [Value::text(text)];
    // The text, four fields that hold something, and their two rows.
    assert_eq!(
        units("csv.rows", &text("a,b\nc,d\n"), few),
        (1 + 4 + 4 + 2, None)
    );
    let limit = Some("limit".to_owned());
    assert_eq!(units("csv.rows", &text("a,b,c,d\n"), few).1, limit);
    assert_eq!(units("csv.rows", &text("a\nb\nc\nd\n"), few).1, limit);
    let rows = value(r#"[["aaaaaaaaaaaaaaa"], ["aaaaaaaaaaaaaaa"], ["aaaaaaaaaaaaaaa"]]"#);
    assert_eq!(units("csv.text", &[rows], few).1, limit);
}

#[test]
fn toml_is_read_into_a_record() {
    let parse = |text: &str| of_text("toml.parse", text);
    assert_eq!(parse(""), "{}");
    assert_eq!(
        parse("\u{feff}# a comment\r\n\r\n a = 1 # another"),
        r#"{"a": 1}"#
    );
    // The names of keys: plain, in quotes, and with dots and spaces between them.
    assert_eq!(
        parse("a-b_1 = 1\n\"c d\" = 2\n'e\\' = 3\n1.2 = 4\n\"\" = 5\nf . \"g.h\" = 6\n"),
        r#"{"a-b_1": 1, "c d": 2, "e\\": 3, "1": {"2": 4}, "": 5, "f": {"g.h": 6}}"#
    );
    // Whole numbers, in four bases, and numbers with a point or an exponent.
    assert_eq!(
        parse(
            "a = [+1, -0, 1_000, 0xDEAD_beef, 0o755, 0b1010, 9223372036854775807, -9223372036854775808]"
        ),
        r#"{"a": [1, 0, 1000, 3735928559, 493, 10, 9223372036854775807, -9223372036854775808]}"#
    );
    assert_eq!(
        parse("a = [1.0, -0.5, 1e3, 5E+2, 1_0.2_5e-1, 0e0]"),
        r#"{"a": [1.0, -0.5, 1000.0, 500.0, 1.025, 0.0]}"#
    );
    // Texts.
    assert_eq!(
        parse(r#"a = "\b\t\n\f\r\e\"\\\x41\u00e9\U0001F600""#),
        written(&value(r#"{"a": "\b\t\n\f\r\u001b\"\\A\u00e9😀"}"#))
    );
    assert_eq!(parse(r"a = 'C:\new'"), r#"{"a": "C:\\new"}"#);
    assert_eq!(
        parse("a = \"\"\"\r\none\r\n  two \\  \n\n   three\"\"\"\nb = '''\nx\\\n'''"),
        r#"{"a": "one\n  two three", "b": "x\\\n"}"#
    );
    assert_eq!(
        parse("a = \"\"\"\"q\"\"\"\"\"\nb = ''''q'' '''''"),
        r#"{"a": "\"q\"\"", "b": "'q'' ''"}"#
    );
    // Arrays and inline tables, over several lines and with a last comma.
    assert_eq!(
        parse("a = [ 1, # one\n [\"x\", 2.5],\n true, ]\nb = { c.d = 1, # x\n c.e = {},\n}\n"),
        r#"{"a": [1, ["x", 2.5], true], "b": {"c": {"d": 1, "e": {}}}}"#
    );
}

#[test]
fn a_date_of_toml_is_a_time_only_with_its_distance_from_utc() {
    let parse = |text: &str| of_text("toml.parse", text);
    let time = |text: &str| {
        let Value::Record(record) =
            call("toml.parse", &[Value::text(format!("a = {text}"))]).unwrap()
        else {
            panic!("{text}")
        };
        let Some(Value::Time(time)) = record.get_str("a") else {
            panic!("{text}: {record:?}")
        };
        time.micros()
    };
    assert_eq!(time("1970-01-01T00:00:01Z"), 1_000_000);
    assert_eq!(time("1970-01-01 01:00:00.5+01:00"), 500_000);
    assert_eq!(time("1970-01-01t00:01z"), 60_000_000);
    // Without it, they are texts in one form, whatever form the file has.
    assert_eq!(
        parse(
            "a = 2026-12-25 07:32\nb = 2026-12-25t07:32:01.50\nc = 2026-12-25 # d\nd = 07:32\ne = 07:32:00.1"
        ),
        r#"{"a": "2026-12-25T07:32:00", "b": "2026-12-25T07:32:01.50", "c": "2026-12-25", "d": "07:32:00", "e": "07:32:00.1"}"#
    );
    for no in [
        "2026-13-01",
        "2026-02-29",
        "2026-12-25T",
        "2026-12-25T24:00:00",
        "2026-12-25T07",
        "07:60",
        "07:32Z",
        "2026-1-01",
        "2026-12-25T07:32:00+24:00",
        "2026-12-25T07:32:00.",
        "2026-12-25T07:32:00Zx",
    ] {
        assert_eq!(parse(&format!("a = {no}")), "bad_input", "{no}");
    }
    assert_eq!(
        says("toml.parse", "a = 0000-01-01T00:00:00+01:00"),
        "`toml.parse`: `0000-01-01T00:00:00+01:00` is outside the years 0000 to 9999 in UTC (line 1, column 5)"
    );
}

#[test]
fn what_may_be_added_to_a_table_of_toml() {
    let parse = |text: &str| of_text("toml.parse", text);
    assert_eq!(
        parse("[a.b.c]\nx = 1\n[a]\ny = 2\n[[a.d]]\nz = 1\n[a.d.e]\nw = 1\n[[a.d]]\n[f]"),
        r#"{"a": {"b": {"c": {"x": 1}}, "y": 2, "d": [{"z": 1, "e": {"w": 1}}, {}]}, "f": {}}"#
    );
    // Under a table that dots made, a header still declares one of its own.
    assert_eq!(
        parse("[a]\nb.c = 1\n[a.b.d]\ne = 1"),
        r#"{"a": {"b": {"c": 1, "d": {"e": 1}}}}"#
    );
    // The dots of a key go on in a table that stands above another header.
    assert_eq!(
        parse("[a.b.c]\nx = 1\n[a]\nb.d = 2"),
        r#"{"a": {"b": {"c": {"x": 1}, "d": 2}}}"#
    );
    for no in [
        "a = 1\na = 2",
        "a = 1\n\"a\" = 2",
        "[a]\n[a]",
        "[a]\nb = 1\n[a.b]",
        "a.b = 1\n[a]",
        "a.b = 1\na.b.c = 2",
        "a.b.c = 1\na.b = 2",
        "[a.b.c]\nx = 1\n[a]\nb.c.y = 1",
        "[a.b.c]\nx = 1\n[a]\nb.d = 2\n[a.b]",
        "a = {b = 1}\na.c = 2",
        "a = {b = 1}\n[a.c]",
        "a = {b.c = 1, b = 2}",
        "a = [{b = 1}]\n[[a]]",
        "a = [{b = 1}]\n[a.c]",
        "[[a]]\n[a]",
        "[a]\n[[a]]",
        "[a.b]\n[[a]]",
        "[[a.b]]\n[a]\nb.y = 2",
    ] {
        assert_eq!(parse(no), "bad_input", "{no}");
    }
}

#[test]
fn what_is_no_toml_is_told_with_its_place() {
    for (text, message) in [
        (
            "a = 1\nb 2",
            "the text is no TOML: `=` was expected behind the name (line 2, column 3)",
        ),
        (
            "a = 1 b = 2",
            "the text is no TOML: the end of the line was expected (line 1, column 7)",
        ),
        (
            "é = 1",
            "the text is no TOML: a name was expected (line 1, column 1)",
        ),
        (
            "a = 'é' x",
            "the text is no TOML: the end of the line was expected (line 1, column 9)",
        ),
        (
            "a =",
            "the text is no TOML: a value was expected (line 1, column 4)",
        ),
        (
            "a = yes",
            "the text is no TOML: `yes` is no value of TOML: a text stands in quotes (line 1, column 5)",
        ),
        (
            "[a.b",
            "the text is no TOML: `.` or `]` was expected (line 1, column 5)",
        ),
        (
            "[[a]",
            "the text is no TOML: `.` or `]]` was expected (line 1, column 4)",
        ),
        (
            "a = [1 2]",
            "the text is no TOML: `,` or `]` was expected (line 1, column 8)",
        ),
        (
            "a = {b = 1",
            "the text is no TOML: `,` or `}` was expected (line 1, column 11)",
        ),
        (
            "a = \"x\nb\"",
            "the text is no TOML: the quote that opens a text here is not closed on its line: three quotes at each end hold a text of more lines (line 1, column 5)",
        ),
        (
            "a = '''x",
            "the text is no TOML: the quote that opens a text here is not closed (line 1, column 5)",
        ),
        (
            "a = 1 # \u{1}",
            "the text is no TOML: a control character stands in a comment (line 1, column 9)",
        ),
        (
            "a = \"\\u12\"",
            "the text is no TOML: 4 hexadecimal digits were expected (line 1, column 6)",
        ),
        (
            "a = \"\\ud800\"",
            "the text is no TOML: no character has this number (line 1, column 6)",
        ),
        (
            "a.b = 1\n[a]",
            "the text is no TOML: the table `a` is declared twice (line 2, column 1)",
        ),
        ("a = nan", "`nan` is no `num` of cotl (line 1, column 5)"),
        ("a = +inf", "`+inf` is no `num` of cotl (line 1, column 5)"),
        ("a = -inf", "`-inf` is no `num` of cotl (line 1, column 5)"),
        (
            "a = 9223372036854775808",
            "`9223372036854775808` is past the range of an int (line 1, column 5)",
        ),
        (
            "a = 0x8000000000000000",
            "`0x8000000000000000` is past the range of an int (line 1, column 5)",
        ),
        (
            "a = 1e999",
            "`1e999` is past the range of a num (line 1, column 5)",
        ),
    ] {
        assert_eq!(says("toml.parse", text), format!("`toml.parse`: {message}"));
        assert_eq!(of_text("toml.parse", text), "bad_input", "{text}");
    }
    for no in [
        "a = 01",
        "a = 1_",
        "a = _1",
        "a = 1__0",
        "a = .5",
        "a = 1.",
        "a = 1.e5",
        "a = 1e",
        "a = +0x1",
        "a = 0X1",
        "a = 0b2",
        "a = 0x",
        "a = True",
        "a = [,]",
        "a = {,}",
        "a = [1,,2]",
        "a..b = 1",
        ".a = 1",
        "a. = 1",
        "= 1",
        "\"\"\"a\"\"\" = 1",
        "[]",
        "[a]]",
        "[ [a]]",
        "[a] b = 1",
        "a = \"\\q\"",
        "a = 'x\ny'",
        "a = \"\"\"\\ x\"\"\"",
        "a = \"\u{7f}\"",
        "a = 1\rb = 2",
        "a\n= 1",
        "a = {b = 1 c = 2}",
        "a = {b\n= 1}",
        "a = \"\"\"x\"\"\"\"\"\"",
    ] {
        assert_eq!(of_text("toml.parse", no), "bad_input", "{no}");
    }
}

#[test]
fn toml_is_read_and_written_64_deep() {
    let arrays = |levels: usize| format!("a = {}{}", "[".repeat(levels), "]".repeat(levels));
    let dots = |levels: usize| format!("{}a = 1", "a.".repeat(levels));
    let header = |levels: usize| format!("[{}a]", "a.".repeat(levels - 1));
    // The record of the whole text is the first level.
    for (fine, deeper) in [
        (arrays(63), arrays(64)),
        (dots(63), dots(64)),
        (header(63), header(64)),
        (
            format!("[[{}a]]", "a.".repeat(61)),
            format!("[[{}a]]", "a.".repeat(62)),
        ),
        (
            format!("{} = {{b = 1}}", ["a"; 63].join(".")),
            format!("{} = {{b = 1}}", ["a"; 64].join(".")),
        ),
    ] {
        let read = call("toml.parse", &[Value::text(fine.as_str())]).expect(&fine);
        let text = call("toml.text", std::slice::from_ref(&read)).expect(&fine);
        assert!(call("toml.parse", &[text]).unwrap().equals(&read), "{fine}");
        assert!(
            says("toml.parse", &deeper).contains("more than 64 deep"),
            "{deeper}"
        );
    }
    let mut value = Value::Int(1);
    for _ in 0..65 {
        let mut record = Record::default();
        record.set("a".into(), value);
        value = Value::Record(record);
    }
    let failure = call("toml.text", &[value.clone()]).unwrap_err();
    assert_eq!(failure.code.as_str(), "limit");
    // Inside an array the records are written in braces, and held to the same.
    let mut record = Record::default();
    record.set("a".into(), Value::list(vec![Value::Int(1), value]));
    let failure = call("toml.text", &[Value::Record(record)]).unwrap_err();
    assert_eq!(failure.code.as_str(), "limit");
}

#[test]
fn toml_is_written() {
    let text = |record: Value| match call("toml.text", &[record]) {
        Ok(Value::Text(text)) => text.as_str().to_owned(),
        Ok(other) => panic!("{other:?}"),
        Err(failure) => format!("{}: {}", failure.code.as_str(), failure.message),
    };
    assert_eq!(text(value("{}")), "");
    // The fields on a line first, then the tables. One that holds tables alone has no
    // header, and an empty one has.
    assert_eq!(
        text(value(
            r#"{"t": {"u": {"v": 1}}, "a b": 1, "": [1, "x", {"b": {}, "c": [true]}], "e": {}, "l": [{"m": 1, "n": {"o": 2.0}}, {}], "z": []}"#
        )),
        "\"a b\" = 1\n\"\" = [1, \"x\", { b = {}, c = [true] }]\nz = []\n\n[t.u]\nv = 1\n\n[e]\n\n[[l]]\nm = 1\n\n[l.n]\no = 2.0\n\n[[l]]\n"
    );
    assert_eq!(
        text(value(r#"{"a.b": {"c\"": 1}}"#)),
        "[\"a.b\"]\n\"c\\\"\" = 1\n"
    );
    assert_eq!(
        text(value(r#"{"a": "\"\\\b\t\n\f\r\u0000\u001b\u007fé"}"#)),
        "a = \"\\\"\\\\\\b\\t\\n\\f\\r\\u0000\\u001B\\u007Fé\"\n"
    );
    // A list that makes its line too long has one element to a line.
    let long = "x".repeat(48);
    let short = "x".repeat(40);
    assert_eq!(
        text(value(&format!(r#"{{"a": ["{long}", "{short}"]}}"#))),
        format!("a = [\"{long}\", \"{short}\"]\n")
    );
    assert_eq!(
        text(value(&format!(r#"{{"a": ["{long}", "{short}x"]}}"#))),
        format!("a = [\n    \"{long}\",\n    \"{short}x\",\n]\n")
    );
    let mut record = Record::default();
    record.set("at".into(), Value::Time(Time(1_500_000)));
    record.set(
        "wait".into(),
        Value::Duration(Duration(90 * Duration::SECOND)),
    );
    record.set("part".into(), Value::Duration(Duration(1_500_000)));
    record.set("big".into(), Value::num(1e21).unwrap());
    assert_eq!(
        text(Value::Record(record)),
        "at = 1970-01-01T00:00:01.5Z\nwait = 90\npart = 1.5\nbig = 1e+21\n"
    );
    for none in [
        r#"{"a": {"b": null}}"#,
        r#"{"b": [1, null]}"#,
        r#"{"a": [1, {"b": null}]}"#,
    ] {
        assert_eq!(
            text(value(none)),
            "not_there: `toml.text`: `b` holds `none`, for which TOML has no value: a field without a value is left out",
            "{none}"
        );
    }
    assert_eq!(gives("toml.text", &["[1]"]), "wrong_kind");
}

/// What was written as TOML or as CSV is read as what it was: values of each kind that
/// the format has, inside one another, with names and texts of any characters.
#[test]
fn what_is_written_is_read_again() {
    let odd = [
        "",
        " ",
        "a",
        "a b",
        "a.b",
        "\"",
        "''",
        "\\",
        ",",
        ";",
        "\n",
        "\r",
        "\r\n",
        "a\nb",
        "\t",
        "#",
        "=",
        "[x]",
        "\u{feff}",
        "\u{0}",
        "\u{1b}[31m",
        "\u{7f}",
        "é",
        "名",
        "😀",
        "true",
        "1",
    ];
    let record = |fields: Vec<(&str, Value)>| {
        let mut record = Record::default();
        for (name, value) in fields {
            record.set(name.into(), value);
        }
        Value::Record(record)
    };
    let plain = |text: &str| {
        vec![
            Value::text(text),
            Value::bool(true),
            Value::Int(i64::MIN),
            Value::Int(i64::MAX),
            Value::num(-0.5).unwrap(),
            Value::num(1e300).unwrap(),
            Value::num(5e-324).unwrap(),
            Value::Time(Time(1_500_000)),
            Value::list(Vec::new()),
            record(Vec::new()),
        ]
    };
    for text in odd {
        for value in plain(text) {
            let list = Value::list(vec![value.clone(), Value::list(vec![value.clone()])]);
            let table = record(vec![(text, value.clone()), ("b", list.clone())]);
            let tables = Value::list(vec![table.clone(), record(Vec::new()), table.clone()]);
            let whole = record(vec![
                ("a", value),
                (text, table.clone()),
                ("list", list),
                ("tables", tables.clone()),
                ("z", record(vec![("below", table), ("tables", tables)])),
            ]);
            let written = call("toml.text", std::slice::from_ref(&whole)).expect("TOML");
            let read = call("toml.parse", std::slice::from_ref(&written)).expect("TOML again");
            assert!(read.equals(&whole), "{written:?}");
        }
        for (other, sep) in odd.iter().flat_map(|other| [(other, ","), (other, ";")]) {
            let rows = Value::list(vec![
                Value::list([text, other].map(Value::text).to_vec()),
                Value::list([other, text, other].map(Value::text).to_vec()),
            ]);
            let written = call("csv.text", &[rows.clone(), Value::None, Value::text(sep)]);
            let read = call("csv.rows", &[written.expect("CSV"), Value::text(sep)]);
            assert!(read.expect("CSV again").equals(&rows), "{rows:?} {sep}");
        }
    }
}

/// A message writes of a long word of the data how it begins, and not all of it: the
/// count is of characters, so no character is cut in two.
#[test]
fn a_message_writes_a_long_word_in_short() {
    let long = "é".repeat(200_000);
    let digits = "9".repeat(200_000);
    let bare = "x".repeat(200_000);
    let text = |text: String| [Value::text(text)];
    let mut record = Record::default();
    record.set(long.as_str().into(), Value::None);
    let record = Value::Record(record);
    let rows = |fields: &str| value(&format!("[{{{fields}}}]"));
    let names = Value::list(vec![Value::text(&*long); 2]);
    for failed in [
        call("csv.parse", &text(format!("{long},{long}\n1,2\n"))),
        call(
            "csv.text",
            &[rows(r#""a": 1"#), Value::list(vec![Value::text(&*long)])],
        ),
        call("csv.text", &[rows(r#""a": 1"#), names]),
        call("toml.text", std::slice::from_ref(&record)),
        call("toml.parse", &text(format!("a = {bare}"))),
        call("toml.parse", &text(format!("'{long}' = 1\n'{long}' = 2"))),
        call("toml.parse", &text(format!("['{long}']\n['{long}']"))),
        call("toml.parse", &text(format!("['{long}']\n[['{long}']]"))),
        call("toml.parse", &text(format!("[['{long}']]\n['{long}']"))),
        call("toml.parse", &text(format!("'{long}' = 1\n['{long}']"))),
        call("toml.parse", &text(format!("'{long}' = 1\n[['{long}']]"))),
        call("toml.parse", &text(format!("'{long}' = 1\n['{long}'.a]"))),
        call(
            "toml.parse",
            &text(format!("[a.'{long}']\n[a]\n'{long}'.b = 1")),
        ),
        call(
            "toml.parse",
            &text(format!("[[a.'{long}']]\n[a]\n'{long}'.b = 1")),
        ),
        call("shell.calls", &text(format!("a \"$(b)\"{long}"))),
        call("shell.calls", &text(format!("a{bare}=1 b"))),
        crate::ops::index(
            &record,
            &Value::text(format!("{long}x")),
            &Ahead(0),
            &mut free(),
        ),
    ] {
        let failure = failed.expect_err("a failure");
        assert!(
            failure.message.len() < 1000,
            "{} bytes",
            failure.message.len()
        );
        assert!(failure.message.contains('…'), "{}", failure.message);
    }
    let twice = call("toml.parse", &text(format!("'{long}' = 1\n'{long}' = 2"))).unwrap_err();
    assert_eq!(
        twice.message,
        format!(
            "`toml.parse`: the text is no TOML: the name `{}…` stands twice in one table (line 2, column 1)",
            "é".repeat(100)
        )
    );
    for number in [
        digits.clone(),
        format!("1e{digits}"),
        format!("0x{digits}"),
        format!("9999-12-31T23:59:59.{digits}-01:00"),
    ] {
        let failure = call("toml.parse", &text(format!("a = {number}"))).unwrap_err();
        assert!(
            failure.message.len() < 1000,
            "{} bytes",
            failure.message.len()
        );
    }
    // One that is as long as a message takes is written whole.
    let whole = "x".repeat(100);
    let failure = call("toml.parse", &text(format!("a = {whole}"))).unwrap_err();
    assert!(
        failure.message.contains(&format!("`{whole}`")),
        "{}",
        failure.message
    );
}

#[test]
fn toml_is_bounded_and_counts() {
    let run = |name: &str, arg: Value, most: Option<u64>, limits: Limits| {
        let mut work = Work::new(most, limits);
        let given = function_named(name)
            .unwrap()
            .call(&[arg], None, &Ahead(0), &mut work);
        (
            work.units(),
            given.err().map(|failure| failure.code.as_str().to_owned()),
        )
    };
    let limit = Some("limit".to_owned());
    let few = Limits {
        list: 2,
        text: 64,
        ..Limits::default()
    };
    // The text, the names and the fields of `a` and `b`, and a text of its value.
    assert_eq!(
        run("toml.parse", Value::text("[a]\nb = 'x'"), None, few),
        (1 + 2 + 2 + 1, None)
    );
    for past in [
        "a = [1, 2, 3]",
        "a = 1\nb = 1\nc = 1",
        "[[a]]\n[[a]]\n[[a]]",
    ] {
        assert_eq!(
            run("toml.parse", Value::text(past), None, few).1,
            limit,
            "{past}"
        );
    }
    let long = value(&format!(
        r#"{{"a": "{}", "b": "{}"}}"#,
        "x".repeat(30),
        "x".repeat(30)
    ));
    assert_eq!(run("toml.text", long, None, few).1, limit);
    // A list that a record holds many times over is gone through each time, and each
    // time counts, before anything of it is written.
    let tables = Value::list(vec![value("{}"); 1000]);
    let mut record = Record::default();
    for name in 0..1000 {
        record.set(Text::new(format!("k{name}")), tables.clone());
    }
    let mut work = Work::new(Some(100_000), Limits::default());
    let given = function_named("toml.text").unwrap().call(
        &[Value::Record(record)],
        None,
        &Ahead(0),
        &mut work,
    );
    assert_eq!(
        given.unwrap_err().message,
        "the work passed the limit of 100000 units"
    );
}

/// What `json.parse` gives, and what it counts, within some limits.
fn parsed(text: &str, units: Option<u64>, limits: Limits) -> (Fallible<Value>, u64) {
    let mut work = Work::new(units, limits);
    let value = super::read_json(text, "", &mut work);
    (value, work.units())
}

/// The same by way of a tree, as every text was read before there was a shorter way.
fn parsed_by_tree(text: &str, units: Option<u64>, limits: Limits) -> (Fallible<Value>, u64) {
    let mut work = Work::new(units, limits);
    let value = work.through_text(text.len()).and_then(|()| {
        let tree = Json::read(text).map_err(|error| {
            Failure::by_language(
                FailureCode::BadInput,
                format!("the text is no JSON: {error}"),
            )
        })?;
        Value::of_json(&tree, &mut work)
    });
    (value, work.units())
}

#[test]
fn a_text_of_json_is_read_as_its_tree_is() {
    let many = |count: usize, twice: &str| {
        let members: Vec<String> = (0..count).map(|at| format!("\"n{at}\": {at}")).collect();
        format!("{{{}{twice}}}", members.join(", "))
    };
    let deep = |levels: usize| "[".repeat(levels) + &"]".repeat(levels);
    let long = "x".repeat(200);
    let texts = [
        "null".to_owned(),
        " [1, -2.5e3, true, false, null, \"\", \"a\\n\\u00e9\\ud83d\\ude00b\", 9223372036854775808] ".to_owned(),
        r#"[{"a": 1, "b": "x"}, {"a": 2, "b": "y"}, {"b": 1, "a": 2}, {"a": {"a": 1}}, {}]"#.to_owned(),
        r#"[{"a": 1, "b": "x"}, {"a": 2}, {}, {"a": 3, "b": 4, "c": 5}, {"a": 6, "b": 7}]"#.to_owned(),
        r#"{"a\u0062": 1, "ab": 2}"#.to_owned(),
        r#"{"a": 1, "b": {"a": 1}, "a": 3}"#.to_owned(),
        many(8, ""),
        many(9, ""),
        many(100, ""),
        many(100, ", \"n7\": 1"),
        many(9, ", \"n8\": 1"),
        deep(64),
        deep(65),
        format!("[\"{long}\", [1, 2, 3, 4, 5], \"{long}\"]"),
        format!("{{\"{long}\": [1, 2, 3, 4, 5]}}"),
        // Past the limits, and no JSON: the text is no JSON, wherever it stops being it.
        format!("[\"{long}\", [1, 2, 3, 4, 5], \"{long}\"] x"),
        format!("[[1, 2, 3, 4, 5], \"{long}\", tru]"),
        "[1, 2".to_owned(),
        "[1 2]".to_owned(),
        "{\"a\" 1}".to_owned(),
        "{a: 1}".to_owned(),
        "\"a\nb\"".to_owned(),
        "\"a\\x\"".to_owned(),
        "\"\\ud83d\"".to_owned(),
        "1e999".to_owned(),
        "01".to_owned(),
        String::new(),
    ];
    let narrow = [
        Limits::default(),
        Limits {
            text: 100,
            ..Limits::default()
        },
        Limits {
            list: 4,
            ..Limits::default()
        },
        Limits {
            text: 100,
            list: 4,
            ..Limits::default()
        },
    ];
    let mut failed = 0;
    for text in &texts {
        for limits in narrow {
            let free = parsed_by_tree(text, None, limits).1;
            for units in [None, Some(free), free.checked_sub(1), Some(free / 2)] {
                let (one, counted) = parsed(text, units, limits);
                let (other, by_tree) = parsed_by_tree(text, units, limits);
                match (&one, &other) {
                    (Ok(one), Ok(other)) => assert!(crate::check::same(one, other), "{text}"),
                    (Err(one), Err(other)) => {
                        failed += 1;
                        assert!(
                            crate::check::same_failure(one, other),
                            "{text}: {one:?} {other:?}"
                        );
                    }
                    _ => panic!("{text}: {one:?} and {other:?}"),
                }
                assert_eq!(counted, by_tree, "{text} with {units:?}");
            }
        }
    }
    assert!(failed > 100, "{failed}");
}

/// Where each field of each record of a list has its name.
fn places_of_names(list: &Value) -> Vec<Vec<*const u8>> {
    let Value::List(list) = list else {
        panic!("a list");
    };
    let names = |record: &Value| match record {
        Value::Record(record) => record
            .iter()
            .map(|(name, _)| name.as_str().as_ptr())
            .collect(),
        other => panic!("{other:?}"),
    };
    list.iter().map(names).collect()
}

#[test]
fn the_objects_of_a_list_hold_their_names_together() {
    let text = r#"[{"a": 1, "b": 2}, {"a": 3, "b": 4}, {"b": 5}, {"b": 6}, {"b": 7, "a": 8}, {}, {"b": 9, "c": 0}, {"b": 1, "b2": {"b": 1}}]"#;
    let (value, _) = parsed(text, None, Limits::default());
    let value = value.expect("a value");
    let names = places_of_names(&value);
    assert_eq!(names[0], names[1]);
    assert_ne!(names[1][1], names[2][0]);
    assert_eq!(names[2], names[3]);
    let counts: Vec<usize> = names.iter().map(Vec::len).collect();
    assert_eq!(counts, [2, 2, 1, 1, 2, 0, 2, 2]);
    assert_eq!(written(&value), text);
    // A record that gets one more field has names of its own, and the others have theirs.
    let Value::List(mut list) = value else {
        panic!("a list");
    };
    let Some(Value::Record(first)) = list.change().first_mut() else {
        panic!("a record");
    };
    first.set(Text::new("c"), Value::Int(1));
    first.set(Text::new("a"), Value::Int(9));
    let (first, second) = (list.get(0).unwrap(), list.get(1).unwrap());
    assert_eq!(written(&first), r#"{"a": 9, "b": 2, "c": 1}"#);
    assert_eq!(written(&second), r#"{"a": 3, "b": 4}"#);
}

#[test]
fn a_part_of_an_address_is_written_and_read() {
    for (text, part) in [
        ("", ""),
        ("AZaz09-._~", "AZaz09-._~"),
        ("a b/c?d=e&f#g", "a%20b%2Fc%3Fd%3De%26f%23g"),
        ("1+1=2 100%", "1%2B1%3D2%20100%25"),
        ("ä 中 💡", "%C3%A4%20%E4%B8%AD%20%F0%9F%92%A1"),
        ("a\0b\n", "a%00b%0A"),
    ] {
        let value = |text: &str| written(&Value::text(text));
        assert_eq!(of_text("url.encode", text), value(part));
        assert_eq!(of_text("url.decode", part), value(text));
        assert_eq!(
            of_text("url.decode", &part.to_lowercase()),
            value(&text.to_lowercase())
        );
    }
    // What needs no `%` may stand without it, and a plus is a plus.
    assert_eq!(of_text("url.decode", "a+b/中%2b"), r#""a+b/中+""#);
}

#[test]
fn what_is_no_part_of_an_address_is_refused() {
    let digits =
        |at| format!("`url.decode`: no two hexadecimal digits follow the `%` at character {at}");
    for (text, message) in [
        ("100%", digits(4)),
        ("%4", digits(1)),
        ("中%zz", digits(2)),
        ("%%41", digits(1)),
        ("%4中", digits(1)),
        ("a%+1b", digits(2)),
    ] {
        assert_eq!(says("url.decode", text), message);
        assert_eq!(of_text("url.decode", text), "bad_input");
    }
    // One byte of a character, a byte that begins none, half of a pair, and a longer form.
    for text in ["%E4%B8", "%FF", "%ED%A0%80", "%C0%AF"] {
        assert_eq!(
            says("url.decode", text),
            "`url.decode`: the bytes that the text stands for are not UTF-8"
        );
        assert_eq!(of_text("url.decode", text), "bad_input");
    }
    assert_eq!(gives("url.encode", &["1"]), "wrong_kind");
}

#[test]
fn roots_logarithms_powers_of_e_and_angles() {
    for (name, args, result) in [
        ("math.sqrt", &["16"][..], "4.0"),
        ("math.sqrt", &["2"], "1.4142135623730951"),
        ("math.sqrt", &["0"], "0.0"),
        ("math.sqrt", &["5e-324"], "2.2227587494850775e-162"),
        ("math.log", &["1"], "0.0"),
        ("math.log", &["10"], "2.302585092994046"),
        ("math.log", &["1000", "10"], "3.0"),
        ("math.log", &["0.001", "10"], "-3.0"),
        ("math.log", &["2", "4"], "0.5"),
        ("math.log", &["2", "8"], "0.3333333333333333"),
        ("math.log", &["8", "0.5"], "-3.0"),
        ("math.log", &["1", "0.5"], "0.0"),
        // Past 2^53 an int is the num nearest to it: these two are one num.
        ("math.log", &["9007199254740993", "2"], "53.0"),
        ("math.log", &["9223372036854775807", "2"], "63.0"),
        ("math.exp", &["0"], "1.0"),
        ("math.exp", &["1"], "2.718281828459045"),
        ("math.exp", &["-1"], "0.36787944117144233"),
        ("math.exp", &["0.5"], "1.6487212707001282"),
        ("math.exp", &["1e-17"], "1.0"),
        ("math.exp", &["2.302585092994046"], "10.000000000000002"),
        ("math.exp", &["709.782712893384"], "1.7976931348622732e+308"),
        ("math.exp", &["-745.1332191019411"], "5e-324"),
        ("math.exp", &["-745.1332191019412"], "0.0"),
        ("math.exp", &["-1000"], "0.0"),
        // An int is the num nearest to it here too, and the least nums are their own sines.
        ("math.sin", &["1"], "0.8414709848078965"),
        ("math.sin", &["9007199254740993"], "-0.848925964814655"),
        ("math.sin", &["5e-324"], "5e-324"),
        ("math.sin", &["0"], "0.0"),
        ("math.cos", &["0"], "1.0"),
        ("math.cos", &["1"], "0.5403023058681398"),
        ("math.cos", &["1.5707963267948966"], "6.123233995736766e-17"),
        ("math.atan2", &["1", "1"], "0.7853981633974483"),
        ("math.atan2", &["1", "-1"], "2.356194490192345"),
        ("math.atan2", &["-1", "-1"], "-2.356194490192345"),
        ("math.atan2", &["0", "0"], "0.0"),
        ("math.atan2", &["0", "-3"], "3.141592653589793"),
        ("math.atan2", &["5", "0"], "1.5707963267948966"),
    ] {
        assert_eq!(gives(name, args), result, "{name} {args:?}");
    }
    for (name, args) in [
        ("math.sqrt", &["-1"][..]),
        ("math.sqrt", &["-5e-324"]),
        ("math.log", &["0"]),
        ("math.log", &["-2.5"]),
        ("math.log", &["2", "1"]),
        ("math.log", &["2", "0"]),
        ("math.log", &["2", "-3"]),
        ("math.exp", &["1000"]),
        ("math.exp", &["709.7827128933841"]),
        ("math.exp", &["9223372036854775807"]),
    ] {
        assert_eq!(gives(name, args), "out_of_range", "{name} {args:?}");
    }
    assert_eq!(gives("math.sqrt", &[r#""4""#]), "wrong_kind");
    for name in ["math.sqrt", "math.sin", "math.cos"] {
        assert_eq!(gives(name, &["null"]), "not_there", "{name}");
    }
    assert_eq!(gives("math.log", &["4", r#""2""#]), "wrong_kind");
    for (name, args) in [
        ("math.exp", &[r#""1""#][..]),
        ("math.sin", &["[1]"]),
        ("math.cos", &["true"]),
        ("math.atan2", &["1", r#""1""#]),
        ("math.atan2", &[r#""1""#, "1"]),
    ] {
        assert_eq!(gives(name, args), "wrong_kind", "{name} {args:?}");
    }
}

/// What the text of RFC 0017 says beside its table of values, which `rfcs.rs` goes through.
#[test]
fn a_seed_draws_the_same_every_time() {
    let list = |text: &str| -> Vec<Value> {
        let Value::List(list) = value(text) else {
            panic!("{text} is no list");
        };
        list.iter().cloned().collect()
    };
    // The first two are the draws themselves, as SplitMix64 is published with them. The
    // third is past the bound, and is its rest.
    let bound = "9223372036854775807";
    assert_eq!(
        gives("random.numbers", &["3", bound, "1234567"]),
        "[6457827717110365317, 3203168211198807973, 594119895343594616]"
    );
    // A shorter list is how a longer one begins, and each number is below its bound.
    let long = list(&gives("random.numbers", &["200", "7", "3"]));
    for count in [0, 1, 2, 199] {
        let short = gives("random.numbers", &[&count.to_string(), "7", "3"]);
        assert_eq!(written(&Value::list(long[..count].to_vec())), short);
    }
    for number in 0..7 {
        assert!(long.iter().any(|one| one.equals(&Value::Int(number))));
    }
    assert!(long.iter().all(|one| matches!(one, Value::Int(0..7))));
    // The same elements stand in another order, equal ones as often as before.
    let given = "[3, 1, 2, 1, \"a\", null]";
    let mixed = gives("random.order", &[given, "5"]);
    assert_ne!(mixed, given);
    for one in list(given) {
        let often = |all: &[Value]| all.iter().filter(|other| other.equals(&one)).count();
        assert_eq!(often(&list(&mixed)), often(&list(given)), "{mixed}");
    }
    // Each order of three comes about as often as any other.
    let mut orders = crate::tables::HashMap::default();
    for seed in 0..6000 {
        let order = gives("random.order", &["[1, 2, 3]", &seed.to_string()]);
        *orders.entry(order).or_insert(0) += 1;
    }
    assert_eq!(orders.len(), 6);
    assert!(orders.values().all(|often| (850..1150).contains(often)));
}

/// What is wrong is told before anything is drawn, whatever the count is.
#[test]
fn a_draw_that_cannot_be_is_told() {
    for (args, says) in [
        (
            ["-1", "0", "1"],
            "`random.numbers`: a `count` is not below 0",
        ),
        (
            ["0", "0", "1"],
            "`random.numbers`: no number from 0 is below a `bound` of less than 1",
        ),
        (
            ["9223372036854775807", "-3", "1"],
            "`random.numbers`: no number from 0 is below a `bound` of less than 1",
        ),
    ] {
        let args = args.map(value);
        let failure = call("random.numbers", &args).expect_err(says);
        assert_eq!(failure.message, says);
        assert_eq!(failure.code, FailureCode::OutOfRange);
    }
    assert_eq!(
        gives("random.numbers", &["9223372036854775807", "2", "1"]),
        "limit"
    );
    for args in [["1.0", "2", "1"], ["1", "2.0", "1"], ["1", "2", "1.0"]] {
        assert_eq!(gives("random.numbers", &args), "wrong_kind", "{args:?}");
    }
    assert_eq!(gives("random.order", &["\"abc\"", "1"]), "wrong_kind");
    assert_eq!(gives("random.order", &["[1]", "\"1\""]), "wrong_kind");
}

/// A set gives the kinds that it holds, each once and in the order of all kinds.
#[test]
fn a_set_gives_the_kinds_that_it_holds_in_their_order() {
    for bits in 0..=KindSet::ANY.0 {
        let set = KindSet(bits);
        let held = Kind::ALL.into_iter().filter(|kind| set.has(*kind));
        assert!(set.kinds().eq(held), "{bits:#b}");
    }
}
