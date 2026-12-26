//! Files that are written so that what they come from is slow to work out.

use std::fmt::Write as _;

/// Each with what it has many of, and so long as they say.
pub(crate) fn files(length: usize) -> Vec<(&'static str, String)> {
    let grown = |head: &str, line: &dyn Fn(usize, &mut String), end: &str| {
        let mut text = head.to_owned();
        for at in 0.. {
            if text.len() + end.len() > length {
                break;
            }
            line(at, &mut text);
        }
        text + end
    };
    let mut names = String::from("action main() {\n");
    for at in 0..1_000 {
        let _ = writeln!(names, "let n{at} = look({at})");
    }
    vec![
        (
            "names that two ways leave",
            grown(
                &names,
                &|at, out| {
                    let _ = writeln!(
                        out,
                        "if n{} == \"a\" {{ set n{} = n{} }}",
                        at % 1_000,
                        at * 7 % 1_000,
                        at * 13 % 1_000
                    );
                },
                "act n1 id=1\n}\n",
            ),
        ),
        (
            "a value of all before it",
            grown(
                "action main() {\nlet n0 = \"\"\n",
                &|at, out| {
                    let _ = writeln!(out, "let n{} = n{at} + look({at})\nact n{at} id=1", at + 1);
                },
                "}\n",
            ),
        ),
        ("actions that use one another", {
            let count = length / 100;
            let mut text = String::from("action main() { _a0 x=\"a\" y=\"b\" }\n");
            for at in 0..count {
                let (one, other) = ((at + 1) % count, at / 2);
                let _ = writeln!(
                    text,
                    "action _a{at}(x, y) {{\nif look({at}, y) == \"a\" {{ _a{one} x=y y=x }} else {{ _a{other} x=x y=y }}\nact x id=1\n}}"
                );
            }
            text
        }),
        ("loops in loops", {
            let mut text = String::from("action main() {\n");
            for at in 0..500 {
                let _ = writeln!(text, "let n{at} = look({at})");
            }
            for at in 0..58 {
                let _ = writeln!(text, "for e{at} in many({at}) {{");
            }
            for at in 0..500 {
                let _ = writeln!(text, "set n{at} = n{}", at + 1);
            }
            text = text.replace("set n499 = n500\n", "act n0 id=1\n");
            text + &"}\n".repeat(58) + "}\n"
        }),
        (
            "functions that use two before them",
            grown(
                "fn f0(x) = x\nfn f1(x) = look(1, x)\n",
                &|at, out| {
                    let _ = writeln!(
                        out,
                        "fn f{}(x) = {{a: f{}(x), b: f{at}(x)}}",
                        at + 2,
                        at + 1
                    );
                },
                "action main(p) { act f200(p) id=1 }\n",
            ),
        ),
        ("uses that come from two hundred", {
            let mut text = String::from("action main() {\n");
            for at in 0..250 {
                let _ = writeln!(text, "let n{at} = look({at})");
            }
            let sum = |from: usize, to: usize| {
                let all: Vec<String> = (from..to).map(|at| format!("n{at}")).collect();
                all.join(" + ")
            };
            let _ = writeln!(text, "let a = {}\nlet b = {}", sum(0, 200), sum(50, 250));
            while text.len() + 200 < length {
                text.push_str("if a == b { act a id=1 more=b }\nset a = \"x\"\nset a = b + n1\n");
                text.push_str("for e in split(a, \"b\") { act b id=1 more=e }\n");
            }
            text + "}\n"
        }),
        ("many uses that many actions reach", {
            // As many as a list may have.
            let count = 256;
            let mut text = String::new();
            for at in 0..count {
                let _ = writeln!(text, "action a{at}(p) {{ _all p }}");
            }
            text.push_str("action _all(p) {\n");
            for _ in 0..count {
                text.push_str("act p id=1\n");
            }
            text + "}\n"
        }),
        (
            "steps that are put off",
            grown(
                &names,
                &|at, out| {
                    let _ = writeln!(
                        out,
                        "defer {{ set n{} = n{} }}",
                        at * 7 % 1_000,
                        at * 13 % 1_000
                    );
                },
                "act n1 id=1\n}\n",
            ),
        ),
        ("kept values that come from one another", {
            let count = length / 60;
            let mut text = String::new();
            for at in 0..count {
                let _ = writeln!(text, "keep k{at} = \"\"");
            }
            text.push_str("action main() {\n");
            for at in 1..count {
                let _ = writeln!(text, "set k{at} = k{} + look({at})", at - 1);
            }
            let _ = writeln!(text, "act k{} id=1", count - 1);
            text + "}\n"
        }),
        (
            "records of many fields",
            grown(
                "action main() {\nlet r = {a: 1}\nfor e in many(1) {\n",
                &|at, out| {
                    let _ = writeln!(out, "set r.f{at} = {{a: r.f{}.a, b: look({at})}}", at / 2);
                },
                "}\nact r id=1\n}\n",
            ),
        ),
        (
            "a list for each element of a list",
            grown(
                "action main() {\n",
                &|at, out| {
                    let mut value = format!("look({at})");
                    for at in 0..20 {
                        value =
                            format!("[{value} for x{at} in many({at}) where look({at}) == \"a\"]");
                    }
                    let _ = writeln!(out, "act {value} id=1");
                },
                "}\n",
            ),
        ),
    ]
}
