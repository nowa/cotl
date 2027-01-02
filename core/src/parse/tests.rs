//! Tests of the reader: the tree that a text gives, and the findings with their fixes.

use super::parse;
use crate::FILE_LIMIT;
use crate::finding::{Code, Found, Level};
use crate::span::Span;
use crate::tree::{
    Compare, Else, File, FunctionBody, ItemKind, Mode, ModifierKind, Operator, Step, StepKind,
    Then, Value, ValueKind,
};

/// Reads a text that must have no finding.
fn tree(source: &str) -> File {
    let parsed = parse(source, FILE_LIMIT);
    assert!(
        parsed.findings.is_empty(),
        "{source}\n{:#?}",
        parsed.findings
    );
    parsed.file
}

fn findings(source: &str) -> Vec<Found> {
    parse(source, FILE_LIMIT).findings
}

/// The one finding of a text.
fn finding(source: &str) -> Found {
    let mut findings = findings(source);
    assert_eq!(findings.len(), 1, "{source}\n{findings:#?}");
    findings.remove(0)
}

/// The text with the fix of its one finding put in, which must then have no finding.
fn fixed(source: &str) -> String {
    let found = finding(source);
    let fix = found
        .fix
        .unwrap_or_else(|| panic!("no fix for: {}", found.message));
    let (start, end) = (found.span.start as usize, found.span.end as usize);
    let fixed = format!("{}{fix}{}", &source[..start], &source[end..]);
    let after = findings(&fixed);
    assert!(after.is_empty(), "{fixed}\n{after:#?}");
    fixed
}

/// The value of `let it = VALUE`.
fn value(source: &str) -> Value {
    let mut file = tree(&format!("let it = {source}\n"));
    match file.items.remove(0).kind {
        ItemKind::Let { value, .. } => value,
        other => panic!("{other:?}"),
    }
}

/// The steps of `action a() { STEPS }`.
fn steps(source: &str) -> Vec<Step> {
    let mut file = tree(&format!("action a() {{\n{source}\n}}\n"));
    match file.items.remove(0).kind {
        ItemKind::Action(action) => action.block.steps,
        other => panic!("{other:?}"),
    }
}

#[test]
fn chains_of_one_operator_lie_flat() {
    let ValueKind::Chain { rest, .. } = value("1 + 2 - 3 + 4").kind else {
        panic!()
    };
    assert_eq!(
        rest.iter()
            .map(|(operator, _)| *operator)
            .collect::<Vec<_>>(),
        [Operator::Add, Operator::Subtract, Operator::Add]
    );
    let ValueKind::Or(all) = value("a or b and c or d").kind else {
        panic!()
    };
    assert_eq!(all.len(), 3);
    assert!(matches!(all[1].kind, ValueKind::And(_)));
    let ValueKind::Default(all) = value("a ?? b ?? c").kind else {
        panic!()
    };
    assert_eq!(all.len(), 3);
    let ValueKind::If { arms, .. } =
        value("if a then 1 else if b then 2 else if c then 3 else 4").kind
    else {
        panic!()
    };
    assert_eq!(arms.len(), 3);
    let ValueKind::Not { times, .. } = value("not not job").kind else {
        panic!()
    };
    assert_eq!(times, 2);
}

#[test]
fn operators_bind_as_the_grammar_orders_them() {
    // a + b * c == d ?? e and not f  is  ((a + (b * c)) == (d ?? e)) and (not f)
    let ValueKind::And(all) = value("a + b * c == d ?? e and not f").kind else {
        panic!()
    };
    let ValueKind::Test {
        left,
        compare,
        right,
    } = &all[0].kind
    else {
        panic!()
    };
    assert_eq!(*compare, Compare::Equal);
    let ValueKind::Chain { rest, .. } = &left.kind else {
        panic!()
    };
    assert!(matches!(
        rest[0],
        (
            Operator::Add,
            Value {
                kind: ValueKind::Chain { .. },
                ..
            }
        )
    ));
    assert!(matches!(right.kind, ValueKind::Default(_)));
    assert!(matches!(all[1].kind, ValueKind::Not { times: 1, .. }));
    let ValueKind::Test { compare, .. } = value("\"x\" not in var.tags").kind else {
        panic!()
    };
    assert_eq!(compare, Compare::NotIn);
    assert_eq!(value("-9223372036854775808").kind, ValueKind::Int(i64::MIN));
}

#[test]
fn a_default_beside_arithmetic_says_which_it_means() {
    // `a + b ?? c` is read in two ways, and one loses `a` without a word.
    for source in [
        "1 + x ?? 2",
        "x ?? 0 + 1",
        "x * 2 ?? 0",
        "x ?? y % 2",
        "a ?? b ?? c - 1",
        "(a) + (b) ?? c",
    ] {
        let found = finding(&format!("let it = {source}\n"));
        assert_eq!(found.code, Code::Syntax, "{source}");
        assert!(found.message.starts_with("`??` stands beside"), "{source}");
        assert!(found.hint.is_some_and(|hint| hint.contains("(a + b) ?? c")));
        assert_eq!(found.fix, None, "{source}");
    }
    // Brackets say it, a `-` before a value is no such mark, and what binds looser
    // than `??` is not beside it.
    for source in [
        "(1 + x) ?? 2",
        "1 + (x ?? 2)",
        "(x ?? 0) + 1",
        "x ?? -1",
        "-x ?? 0",
        "x ?? 1 != 0",
        "x ?? y or z",
        "len(x + y) ?? 0",
        "[a + b][0] ?? c",
    ] {
        value(source);
    }
}

/// A row of bars is one thing that is wrong, and its one fix leaves none of them.
#[test]
fn a_row_of_bars_between_what_a_part_fits_is_one_bar() {
    for bars in ["||", "|||", "||||", "|| |", "|| || ||", &"|".repeat(29)] {
        let of = |bars: &str| format!("let a = match n {{ 1 {bars} 2 => 1; else => 2 }}\n");
        assert_eq!(fixed(&of(bars)), of("|"));
    }
}

#[test]
fn what_another_language_writes_is_put_right_by_its_fix() {
    // `if` where `where` stands: in a list that is built, in a search, in a loop and
    // in the list of a call.
    assert_eq!(
        fixed("let a = [x for x in xs if x > 0]\n"),
        "let a = [x for x in xs where x > 0]\n"
    );
    assert_eq!(
        fixed("let a = count x in xs if x > 0\n"),
        "let a = count x in xs where x > 0\n"
    );
    assert_eq!(
        fixed("action a() {\n  for x in xs if x { y }\n}\n"),
        "action a() {\n  for x in xs where x { y }\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  y x each x in xs if x take 2\n}\n"),
        "action a() {\n  y x each x in xs where x take 2\n}\n"
    );
    // A list that is built in round brackets, and one that is an argument.
    for (written, ours) in [
        ("(x for x in xs)", "[x for x in xs]"),
        (
            "( x * 2 for x in xs where x > 1 ) + ys",
            "[ x * 2 for x in xs where x > 1 ] + ys",
        ),
        ("sum(x.n for x in xs)", "sum([x.n for x in xs])"),
        (
            "join(f\"{x}\" for x in xs take 3, \", \")",
            "join([f\"{x}\" for x in xs take 3], \", \")",
        ),
        ("sum((x for x in xs))", "sum([x for x in xs])"),
        (
            "sort(xs, by=(x for x in xs))",
            "sort(xs, by=[x for x in xs])",
        ),
    ] {
        assert_eq!(
            fixed(&format!("let a = {written}\n")),
            format!("let a = {ours}\n")
        );
    }
    assert_eq!(
        fixed("action a() {\n  for x in (y for y in ys) { z x }\n}\n"),
        "action a() {\n  for x in [y for y in ys] { z x }\n}\n"
    );
    // A key in square brackets, where there is one value in them.
    assert_eq!(
        fixed("let a = {[k]: 1, b: 2}\n"),
        "let a = {(k): 1, b: 2}\n"
    );
    assert_eq!(
        fixed("let a = {[ f\"k{n}\" ]: 1}\n"),
        "let a = {(f\"k{n}\"): 1}\n"
    );
    // A key that can only be a computed one, without its brackets.
    for (key, brackets) in [
        ("p.id", "(p.id)"),
        ("p.id[0]", "(p.id[0])"),
        ("lower(p)", "(lower(p))"),
        ("p[0]", "(p[0])"),
        ("f\"a{p}\"", "(f\"a{p}\")"),
    ] {
        assert_eq!(
            fixed(&format!("let a = {{b: 1, {key}: 2}}\n")),
            format!("let a = {{b: 1, {brackets}: 2}}\n")
        );
        assert_eq!(
            fixed(&format!("let a = {{{key}: p for p in ps}}\n")),
            format!("let a = {{{brackets}: p for p in ps}}\n")
        );
    }
    // With `=` behind it, both are told, and the two fixes stand side by side.
    let source = "let a = {p.id = 1, b: 2}\n";
    let mut text = source.to_owned();
    let mut found = findings(source);
    found.sort_by_key(|found| std::cmp::Reverse(found.span.start));
    assert_eq!(found.len(), 2, "{found:#?}");
    for found in found {
        let fix = found.fix.expect("a fix");
        text.replace_range(found.span.start as usize..found.span.end as usize, &fix);
    }
    assert_eq!(text, "let a = {(p.id): 1, b: 2}\n");
    assert_eq!(
        fixed("let a = {k: 0 for k in ks where k != \"\" take 2}\n"),
        "let a = {(k): 0 for k in ks where k != \"\" take 2}\n"
    );
    let found = finding("let a = {[1, 2]: 3}\n");
    assert_eq!(found.fix, None);
    assert!(
        found
            .message
            .ends_with("where the name of a field was expected")
    );
    // Two comparisons of size with a name, a place or a number between them.
    assert_eq!(
        fixed("let a = 0 <= x < 10\n"),
        "let a = 0 <= x and x < 10\n"
    );
    assert_eq!(
        fixed("let a = lo < r.n[0] <= hi\n"),
        "let a = lo < r.n[0] and r.n[0] <= hi\n"
    );
    // A middle that is computed would be computed twice, and `==` after `==` may
    // compare what the first gave: those are told of, and not changed.
    for source in [
        "let a = 0 <= len(x) < 10\n",
        "let a = b == c == d\n",
        "let a = 1 < x == y\n",
    ] {
        let found = finding(source);
        assert_eq!(found.fix, None, "{source}");
        assert_eq!(
            found.message,
            "a comparison goes on with another: each compares two values"
        );
        assert!(found.hint.is_some(), "{source}");
    }
    // The list of a call, said with the word of a loop, and the parts of a call that
    // stand in another order.
    assert_eq!(
        fixed("action a() {\n  y x for x in xs concurrent 2\n}\n"),
        "action a() {\n  y x each x in xs concurrent 2\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  y x\n    for x in xs parallel 2\n}\n"),
        "action a() {\n  y x\n    each x in xs parallel 2\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  y x\n    for x in xs\n    as got\n}\n"),
        "action a() {\n  y x\n    each x in xs\n    as got\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  y x each x in xs retry 2 wait 1s\n}\n"),
        "action a() {\n  y x retry 2 wait 1s each x in xs\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  y x as got for x in xs\n}\n"),
        "action a() {\n  y x each x in xs as got\n}\n"
    );
    // A key that would be the same name for each element may be meant in two ways, and
    // the hint has both.
    for key in ["name", "\"name\"", "\"x\""] {
        let found = finding(&format!("let a = {{{key}: x for x in b.c where x > 1}}\n"));
        assert_eq!(found.fix, None, "{key}");
        let hint = found.hint.expect("a hint");
        let shown: Vec<&str> = hint.split('`').skip(1).step_by(2).collect();
        assert_eq!(
            shown,
            [
                format!("{{({key}): … for x in b.c}}"),
                format!("[{{{key}: …}} for x in b.c]")
            ]
        );
        for form in shown {
            let source = format!("let a = {}\n", form.replace('…', "1"));
            assert!(findings(&source).is_empty(), "{source}");
        }
    }
    // A record that is built has one field, and what it goes through is one list.
    let found = finding("let a = {b: 1, (x): 2 for x in xs}\n");
    assert_eq!(found.message, "`for` after more than one field");
    assert_eq!(
        finding("let a = {for x in xs}\n").message,
        "`x` where `:` after the name of a field was expected"
    );
    let found = finding("let a = {(x): y for x in xs for y in ys}\n");
    assert_eq!(found.message, "a second `for` in a record");
    // A list has one `for`, with a `where` before the second or without. What the hint
    // says to write is read without an error.
    for between in ["", " where x > 1", " take 2"] {
        let found = finding(&format!(
            "let a = [[x, y] for x in a{between} for y in b]\n"
        ));
        assert_eq!(found.message, "a second `for` in a list");
        let hint = found.hint.expect("a hint");
        let shown = hint.split('`').nth(1).expect("a form in the hint");
        assert!(
            findings(&format!("let a = {shown}\n")).is_empty(),
            "{shown}"
        );
    }
    // A `for` with no block is read in two ways, and the finding names both.
    let found = finding("action a() {\n  y 1\n  for x in xs\n  z x\n}\n");
    assert_eq!(found.fix, None);
    assert!(found.hint.is_some_and(|hint| hint.contains("`each`")));
    // A line that begins with `each` goes on a call, and stands under one.
    let call = &steps("y x\n  retry n\n  each x in xs concurrent 8\n  as got")[0];
    assert!(
        matches!(&call.kind, StepKind::Call(call) if call.each.is_some() && call.retry.is_some())
    );
    assert_eq!(
        finding("action a() {\n  let n = 1\n  each x in xs\n}\n").message,
        "`each` goes on the call before it, and no call that takes it stands there"
    );
    // Elsewhere `each` is a name as any other.
    steps("let each = 1\ny each\nfor each in xs { y each }");
}

/// One finding, and none that comes of it: what stands around the word is read.
#[test]
fn a_word_that_touches_a_quote_is_told_once() {
    // A word of the grammar: a space was left out.
    assert_eq!(
        fixed("let a = cwd starts\"/srv/\"\n"),
        "let a = cwd starts \"/srv/\"\n"
    );
    assert_eq!(
        fixed("action a() {\n  fail'no'\n}\n"),
        "action a() {\n  fail 'no'\n}\n"
    );
    assert_eq!(
        fixed("on command when event.command in[\"ls\"] and\"x\" == cwd => none\n"),
        "on command when event.command in[\"ls\"] and \"x\" == cwd => none\n"
    );
    // Any other: nothing is put right by itself.
    for source in [
        "let p = r\"abc\"\n",
        "let p = t matches r'\\d+'\n",
        "let xs = [\n  \"a\",\n  u\"b\",\n  \"c\"\n]\n",
        "let xs = join(b\"a\", \", \")\n",
        "let xs = {a: b\"x\"}\n",
        "let t = f\"{r\"a\"}\"\n",
        "action a() {\n  b\"hello\"\n}\n",
        "action a() { b'hello' }\n",
        "action a() {\n  out.print\"hello\" end=\"\"\n}\n",
        "action a() {\n  out.print u\"hello\"\n}\n",
    ] {
        let found = finding(source);
        assert_eq!(found.code, Code::Syntax, "{source}");
        assert!(found.fix.is_none() && found.hint.is_some(), "{source}");
    }
    // Of `x` the finding says which quotes it takes.
    assert_eq!(
        finding("let p = x'00'\n").message,
        "bytes are written in double quotes"
    );
}

#[test]
fn a_value_goes_on_where_it_is_not_complete() {
    let source = "let it = a +\n  b\n  + c\n  and d\nlet next = [1,\n  2]\n";
    let file = tree(source);
    assert_eq!(file.items.len(), 2);
    let ItemKind::Let { value, .. } = &file.items[0].kind else {
        panic!()
    };
    let ValueKind::And(all) = &value.kind else {
        panic!()
    };
    let ValueKind::Chain { rest, .. } = &all[0].kind else {
        panic!()
    };
    assert_eq!(rest.len(), 2);
}

#[test]
fn a_line_that_begins_with_minus_or_not_is_a_new_one() {
    let found = finding("action a() {\n  let n = 1\n  - 2\n}\n");
    assert_eq!(found.message, "`-` where a step was expected");
    let steps = steps("let a = b\nnotify not a");
    assert_eq!(steps.len(), 2);
}

#[test]
fn a_name_is_written_on_one_line() {
    // A dot is no operator that a value goes on after. The word on the next line is
    // what it is at the head of any line, and the name above it is half written:
    // the finding is at the dot, whatever the next line begins with.
    for text in [
        "let a = event.\nlet b = 2\n",
        "let a = event.\nnow\n",
        "let a = event. # which\nnow\n",
        "let a = event.\n\nnow\n",
        "let a = event.now.\nhour\n",
        "let a = [1][0].\nsize\n",
        "let a = event.\n\"x\"\n",
        "on desk.\nknock => open()\n",
        "action a() {\n  desk.\n  say \"m\"\n}\n",
        "action a() {\n  let n = {}\n  set n.\n  size = 2\n}\n",
        "action a() {\n  seen.\n  count = 1\n}\n",
        // What stands on the next line is no word.
        "on desk.\n\"m\" => open()\n",
        "action a() {\n  desk.\n  \"m\"\n}\n",
        "action a() {\n  desk.\n}\n",
    ] {
        let found = findings(text).remove(0);
        let message = "the end of the line where a name after the dot was expected";
        assert_eq!(found.message, message, "{text}");
        assert_eq!(found.span.of(text), ".", "{text}");
        assert!(
            found
                .hint
                .is_some_and(|hint| hint.contains("on the line of its dot")),
            "{text}"
        );
    }
    // The line after it is read as a line of its own: a whole item there has no
    // finding, so the one at the dot is the only one.
    for text in [
        "let a = event.\nlet b = 2\n",
        "action a() {\n  desk.\n  say \"m\"\n}\n",
    ] {
        finding(text);
    }
    // A dot at the head of a line goes on with nothing: not in a value, not in the
    // name of a call, and not in the places of a `set`.
    for (text, message) in [
        (
            "let a = event\n.now\n",
            "`.` where an item of a file was expected",
        ),
        (
            "action a() {\n  desk\n  .say \"m\"\n}\n",
            "`.` where a step was expected",
        ),
        (
            "action a() {\n  let n = {}\n  set n\n  .size = 2\n}\n",
            "`.` where `=` or `+=` was expected",
        ),
    ] {
        assert_eq!(findings(text).remove(0).message, message, "{text}");
    }
    // Inside brackets the end of a line means nothing, and on the line of the dot
    // white space may stand on either side of it.
    for text in [
        "let a = (event.\n  now)\n",
        "let a = (event\n  .now)\n",
        "let a = [event. # which\n  now]\n",
        "let a = {key: event.\n  now}\n",
        "let a = f\"{event.\n  now}\"\n",
        "let a = event. now\n",
        "let a = event .now\n",
        "let a = event . now\n",
        "action a() {\n  let n = {}\n  set n . size = 2\n  desk . say \"m\"\n}\n",
    ] {
        tree(text);
    }
    // At the end of the text there is no line after the dot.
    for text in [
        "let a = event.\n",
        "let a = event.",
        "on desk.\n",
        "on desk.",
    ] {
        let found = finding(text);
        let message = "the end of the file where a name after the dot was expected";
        assert_eq!(found.message, message, "{text}");
    }
}

#[test]
fn the_mark_of_an_argument_stands_on_the_line_of_its_name() {
    // A step is complete at the end of a line that ends with a name: a `=` on the
    // next line is no part of it.
    for text in [
        "action a() {\n  say x\n  =1\n}\n",
        "action a() {\n  say x\n\n  = 1\n}\n",
        "action a() {\n  say x # the name\n  =1\n}\n",
        "action a() {\n  say \"m\"\n    x\n    = 1\n}\n",
        "action a() {\n  say \"m\" y=2\n    x\n    = 1\n}\n",
    ] {
        let found = finding(text);
        assert_eq!(found.message, "`=` where a step was expected", "{text}");
        assert!(
            found
                .hint
                .is_some_and(|hint| hint.contains("on the line of its name")),
            "{text}"
        );
    }
    // On the line of the name it is, with space or without, and so on a line that
    // goes on the call.
    let steps = steps("say x =1\nsay \"m\"\n  x = 1\n  y=2\nsay each = 3");
    assert_eq!(steps.len(), 3);
    for (step, wanted) in steps.iter().zip([1, 2, 1]) {
        let StepKind::Call(call) = &step.kind else {
            panic!("{step:?}")
        };
        assert_eq!(call.arguments.len(), wanted);
        assert!(call.main.is_some() == (wanted == 2));
    }
    // Inside brackets the end of a line means nothing.
    assert!(findings("let v = f(1, a\n  = 2)\n").is_empty());
}

#[test]
fn a_call_has_its_parts() {
    let steps = steps(
        "command.run command=[\"make\", \"nightly\"] on=\"build\"\n    retry 3 wait 5m as done else {\n    fail failed\n  }",
    );
    let StepKind::Call(call) = &steps[0].kind else {
        panic!()
    };
    assert_eq!(call.name.text(), "command.run");
    assert!(call.main.is_none());
    assert_eq!(
        call.arguments
            .iter()
            .map(|(name, _)| &*name.text)
            .collect::<Vec<_>>(),
        ["command", "on"]
    );
    let retry = call.retry.as_ref().unwrap();
    assert!(matches!(retry.times.kind, ValueKind::Int(3)));
    assert!(retry.wait.is_some());
    assert_eq!(&*call.result.as_ref().unwrap().text, "done");
    assert!(matches!(call.otherwise, Some(Else::Steps(_))));
}

#[test]
fn a_call_for_each_element() {
    let steps = steps(
        "command.run command=[\"make\"] on=m each m in machines where m != \"old\" take 2 parallel 2 as done else pass",
    );
    let StepKind::Call(call) = &steps[0].kind else {
        panic!()
    };
    let each = call.each.as_ref().unwrap();
    assert_eq!(&*each.name.text, "m");
    assert!(each.filter.is_some() && each.take.is_some() && each.most.is_some());
    assert!(matches!(call.otherwise, Some(Else::Pass(_))));
}

#[test]
fn the_argument_without_its_name_comes_first() {
    let steps = steps("notify \"done\" title=\"build\"\n_say \"clean\"\ninbox.open");
    let StepKind::Call(call) = &steps[0].kind else {
        panic!()
    };
    assert!(call.main.is_some() && call.arguments.len() == 1);
    let StepKind::Call(call) = &steps[2].kind else {
        panic!()
    };
    assert!(call.main.is_none() && call.arguments.is_empty());
}

#[test]
fn words_are_read_by_their_place() {
    // `set`, `to`, `on`, `mode` and `first` are names where the grammar puts no word.
    let steps =
        steps("pane.zoom set=true\npane.focus to=mode\nlet first = wait.time\nnotify first");
    assert_eq!(steps.len(), 4);
    assert!(matches!(steps[0].kind, StepKind::Call(_)));
    let file = tree("on agent mode queue 5 when mode == \"resize\" and event.as != none => true\n");
    let ItemKind::Rule(rule) = &file.items[0].kind else {
        panic!()
    };
    assert!(matches!(
        rule.modifiers[0].kind,
        ModifierKind::Mode(Mode::Queue(Some(5)))
    ));
    assert!(matches!(rule.then, Then::Value(_)));
}

#[test]
fn steps_of_every_kind() {
    let steps = steps(
        "let n = 0\nset n += 1\nset seen[k].count = n\nif n > 1 { stop } else if n < 0 { fail \"low\" } else { return n }\n\
         for x in xs where x take 3 { break }\nwhile n < 3 { set n = n + 1 }\nwait 30s\n\
         wait until state == \"prompt\" up to 10m else pass\ndefer { pane.zoom set=false }\nnotify \"x\"",
    );
    let kinds: Vec<&str> = steps
        .iter()
        .map(|step| match step.kind {
            StepKind::Let { .. } => "let",
            StepKind::Set { add: true, .. } => "set +=",
            StepKind::Set { .. } => "set",
            StepKind::If { .. } => "if",
            StepKind::For { .. } => "for",
            StepKind::While { .. } => "while",
            StepKind::Wait(_) => "wait",
            StepKind::WaitUntil { .. } => "wait until",
            StepKind::Defer(_) => "defer",
            StepKind::Call(_) => "call",
            _ => "other",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "let",
            "set +=",
            "set",
            "if",
            "for",
            "while",
            "wait",
            "wait until",
            "defer",
            "call"
        ]
    );
}

#[test]
fn a_field_has_the_comment_lines_directly_above_it() {
    let source = "# Of the record.\nrecord a { b: int,\n  # Of c.\n  # And more.\n  c: int, d: int,\n\n  e: int, # Beside e.\n  f: int }\n";
    let file = tree(source);
    let ItemKind::Record(declared) = &file.items[0].kind else {
        panic!("a record");
    };
    let of = |spans: &[Span]| -> Vec<&str> { spans.iter().map(|span| span.of(source)).collect() };
    assert_eq!(of(&file.items[0].comment), [" Of the record."]);
    let comments: Vec<Vec<&str>> = declared
        .fields()
        .iter()
        .map(|of_one| of(&of_one.comment))
        .collect();
    assert_eq!(
        comments,
        [vec![], vec![" Of c.", " And more."], vec![], vec![], vec![]]
    );
}

#[test]
fn an_item_has_the_comment_lines_directly_above_it() {
    let source = "#!/usr/bin/env cotl\n# Not of the action.\n\n# Asks for a name.\n# And gives it to the tab.\naction name_tab() { stop }\nfn f() = 1\n";
    let file = tree(source);
    let comment: Vec<&str> = file.items[0]
        .comment
        .iter()
        .map(|span| span.of(source))
        .collect();
    assert_eq!(comment, [" Asks for a name.", " And gives it to the tab."]);
    assert!(file.items[1].comment.is_empty());
    let file = tree("#!/usr/bin/env cotl\naction main() { stop }\n");
    assert!(file.items[0].comment.is_empty());
}

#[test]
fn a_function_is_a_value_or_steps() {
    let file = tree(
        "fn a(x, n: int = 3, how: \"up\" | \"down\" = \"up\") = (let y = x + n\n y * 2)\nfn b(x) {\n  for y in x { if y { return y } }\n  fail \"none\"\n}\n",
    );
    let ItemKind::Function(a) = &file.items[0].kind else {
        panic!()
    };
    assert_eq!(a.params.len(), 3);
    assert!(
        matches!(&a.body, FunctionBody::Value(body) if matches!(body.value.kind, ValueKind::Body(_)))
    );
    let ItemKind::Function(b) = &file.items[1].kind else {
        panic!()
    };
    assert!(matches!(b.body, FunctionBody::Steps(_)));
}

#[test]
fn marks_and_words_of_other_languages_carry_their_fix() {
    assert_eq!(fixed("let it = a && b\n"), "let it = a and b\n");
    assert_eq!(fixed("let it = a || b\n"), "let it = a or b\n");
    assert_eq!(fixed("let it = !a\n"), "let it = not a\n");
    assert_eq!(fixed("let it = ! a\n"), "let it = not a\n");
    assert_eq!(
        fixed("action a() {\n  if x { stop } elif y { stop }\n}\n"),
        "action a() {\n  if x { stop } else if y { stop }\n}\n"
    );
    assert_eq!(fixed("def f(x) = x\n"), "fn f(x) = x\n");
    assert_eq!(fixed("fn f(x: string) = x\n"), "fn f(x: text) = x\n");
    assert_eq!(
        fixed("action a() {\n  if x = 1 { stop }\n}\n"),
        "action a() {\n  if x == 1 { stop }\n}\n"
    );
    assert_eq!(fixed("let it = {a = 1}\n"), "let it = {a: 1}\n");
    assert_eq!(fixed("let it = [1, 2,]\n"), "let it = [1, 2]\n");
    assert_eq!(fixed("let it = f(1, 2,)\n"), "let it = f(1, 2)\n");
}

#[test]
fn a_comma_after_the_last_one_stands_where_the_bracket_closes_on_a_later_line() {
    for (source, without) in [
        ("let a = [\n  1,\n  2,\n]\n", "let a = [\n  1,\n  2\n]\n"),
        ("let a = [1, 2,\n]\n", "let a = [1, 2\n]\n"),
        ("let a = [\n  1, # one\n]\n", "let a = [\n  1 # one\n]\n"),
        ("let a = [\r\n  1,\r\n]\r\n", "let a = [\r\n  1\r\n]\r\n"),
        ("let a = {\n  b: 1,\n}\n", "let a = {\n  b: 1\n}\n"),
        (
            "let a = f(\n  1,\n  b=2,\n)\n",
            "let a = f(\n  1,\n  b=2\n)\n",
        ),
        ("fn f(\n  a,\n  b,\n) = a\n", "fn f(\n  a,\n  b\n) = a\n"),
        ("action f(\n  a = 1,\n) {}\n", "action f(\n  a = 1\n) {}\n"),
        (
            "use \"a.cotl\" as a only [\n  \"b\",\n]\n",
            "use \"a.cotl\" as a only [\n  \"b\"\n]\n",
        ),
    ] {
        assert!(
            findings(source).is_empty(),
            "{source}{:#?}",
            findings(source)
        );
        let kinds = |source| format!("{:?}", crate::layout::shape(source));
        assert_eq!(kinds(source), kinds(without), "{source}");
    }
    // On the line of the bracket it is taken away; and it stands after an element, once,
    // and in no brackets that hold one value.
    for (source, wanted) in [
        ("let a = {b: 1,}\n", "let a = {b: 1}\n"),
        ("let a = [\n  1,\n  2,]\n", "let a = [\n  1,\n  2]\n"),
        ("fn f(a,) = a\n", "fn f(a) = a\n"),
    ] {
        assert_eq!(fixed(source), wanted);
    }
    for source in [
        "let a = [\n  ,\n]\n",
        "let a = [\n  1,,\n]\n",
        "let a = (\n  1,\n)\n",
        "let a = [\n  b for b in c,\n]\n",
        "on a,\n=> 1\n",
    ] {
        assert!(!findings(source).is_empty(), "{source}");
    }
}

#[test]
fn a_name_that_is_given_a_value_without_set() {
    let source = "action a() {\n  let n = 0\n  n += 1\n  counts[k] += 1\n}\n";
    let found = findings(source);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].fix.as_deref(), Some("set n +="));
    assert_eq!(found[1].fix.as_deref(), Some("set counts[k] +="));
    assert_eq!(found[1].span.of(source), "counts[k] +=");
    assert_eq!(
        fixed("action a() {\n  n -= 1\n}\n"),
        "action a() {\n  set n = n - 1\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  set total *= a + b\n}\n"),
        "action a() {\n  set total = total * (a + b)\n}\n"
    );
    let found = finding("action a() {\n  n = 1\n}\n");
    assert!(found.fix.is_none() && found.hint.is_some());
}

#[test]
fn a_call_with_brackets_of_another_language() {
    assert_eq!(
        fixed("action a() {\n  inbox.open()\n}\n"),
        "action a() {\n  inbox.open\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  notify(\"done\", title=\"build\")\n}\n"),
        "action a() {\n  notify \"done\" title=\"build\"\n}\n"
    );
    let found = finding("action a() {\n  notify(\"done\", \"build\")\n}\n");
    assert!(found.fix.is_none() && found.hint.is_some());
    // One value in brackets is an argument as any other.
    assert_eq!(
        steps("notify(\"done\")\nnotify (a + b) title=\"x\"").len(),
        2
    );
}

#[test]
fn what_belongs_before_as_is_put_there() {
    assert_eq!(
        fixed("action a() {\n  tests as r retry 2 wait 5s\n}\n"),
        "action a() {\n  tests retry 2 wait 5s as r\n}\n"
    );
    assert_eq!(
        fixed("action a() {\n  run on=m as done each m in ms parallel 2\n}\n"),
        "action a() {\n  run on=m each m in ms parallel 2 as done\n}\n"
    );
}

#[test]
fn a_modifier_after_when_is_put_before_it() {
    assert_eq!(
        fixed("on agent when agent.state == \"blocked\" held 2m mode restart { stop }\n"),
        "on agent held 2m mode restart when agent.state == \"blocked\" { stop }\n"
    );
    let found = finding("on agent held 2m { stop }\n");
    assert_eq!(
        found.message,
        "`held` needs a `when`: it is the condition whose time is kept"
    );
    let found = finding("on agent held 2 when x { stop }\n");
    assert_eq!(found.message, "`held` takes a duration, which has its unit");
}

#[test]
fn a_condition_of_one_word_before_the_value_of_a_rule() {
    // `zoomed => 1` is the condition and the rule's value, and no function that is given.
    let file = tree("on mode when zoomed => 1\non mode when true => 2\n");
    for item in &file.items {
        let ItemKind::Rule(rule) = &item.kind else {
            panic!("{item:?}")
        };
        assert!(rule.when.is_some() && matches!(rule.then, Then::Value(_)));
    }
    // Inside brackets it is a function, which no value is.
    assert_eq!(
        finding("on mode when (x => 1) => 2\n").message,
        "a function is no value"
    );
    assert_eq!(
        finding("let a = x => 1\n").message,
        "a function is no value"
    );
}

#[test]
fn what_a_defer_may_not_hold() {
    for (inside, word) in [
        ("wait 1s", "`wait` inside a `defer`"),
        ("return 1", "`return` inside a `defer`"),
        ("stop", "`stop` inside a `defer`"),
        ("defer { x }", "a `defer` inside a `defer`"),
        ("x retry 2 wait 1s", "`wait` inside a `defer`"),
        (
            "break",
            "`break` would leave the `defer`: it ends a loop inside it, and nothing else",
        ),
    ] {
        let source =
            format!("action a() {{\n  for y in ys {{\n    defer {{ {inside} }}\n    z\n  }}\n}}\n");
        let found = finding(&source);
        assert_eq!(
            (found.code, found.message.as_str()),
            (Code::Syntax, word),
            "{source}"
        );
    }
    assert_eq!(
        steps("defer { for x in xs { if x { break } } }\nz").len(),
        2
    );
}

#[test]
fn a_defer_without_its_brackets_is_given_them() {
    let source = |step: &str| format!("action a() {{\n  defer {step}\n  z\n}}\n");
    for step in [
        "x",
        "x y=1 retry 2",
        "if a { b }",
        "for x in xs {\n    y x\n  }",
    ] {
        let found = finding(&source(step));
        assert_eq!(found.code, Code::Syntax, "{step}");
        assert_eq!(found.message, "`defer` takes a block, `defer { STEP }`");
        assert_eq!(found.fix, Some(format!("{{ {step} }}")));
        steps(&format!("defer {{ {step} }}\nz"));
    }
    // What is wrong inside the step is said first, and what is no step has no brackets.
    assert_eq!(
        finding(&source("wait 1s")).message,
        "`wait` inside a `defer`"
    );
    for other in ["", "do x", "[1]"] {
        assert_eq!(finding(&source(other)).fix, None, "{other}");
    }
}

#[test]
fn a_defer_that_is_the_last_step_is_warned_of() {
    let found = finding("action a() {\n  x\n  defer { y }\n}\n");
    assert_eq!((found.code, found.level), (Code::DeferLast, Level::Warning));
}

#[test]
fn a_function_only_computes() {
    for inside in [
        "wait 1s",
        "defer { x }",
        "stop",
        "notify \"x\"",
        "command.run command=[\"ls\"]",
    ] {
        let found = finding(&format!("fn f(x) {{\n  {inside}\n  return x\n}}\n"));
        assert_eq!(found.code, Code::NotHere, "{inside}");
        assert!(found.hint.is_some_and(|hint| hint.contains("action")));
    }
}

#[test]
fn steps_that_are_not_whole() {
    assert_eq!(
        finding("action a() {\n  break\n}\n").message,
        "`break` outside a loop: it ends the `for` or the `while` that it stands in"
    );
    assert_eq!(
        fixed("action a() {\n  return\n}\n"),
        "action a() {\n  return none\n}\n"
    );
    assert_eq!(
        fixed("fn f() {\n  return\n}\n"),
        "fn f() {\n  return none\n}\n"
    );
    assert_eq!(
        finding("action a() {\n  retry 2\n}\n").message,
        "`retry` begins no step"
    );
    // `retry` takes a value, as every other bound of a step does: 0 is a count, a
    // number with a point is none, and something must stand after the word.
    steps("x retry 0\ny retry n as got\nz 1 retry (n + 1) wait 2s each k in ks");
    assert_eq!(
        finding("action a() {\n  x retry 1.5\n}\n").message,
        "`retry` takes a whole number"
    );
    assert_eq!(
        finding("action a() {\n  x retry\n}\n").message,
        "`retry` says how often, and nothing stands after it"
    );
    // And it is a word that is never a name.
    assert_eq!(
        finding("action a() {\n  let retry = 2\n}\n").code,
        Code::Syntax
    );
    assert_eq!(
        finding("action a() {\n  wait until x\n}\n").message,
        "the end of the file where `up to` was expected".replace("the end of the file", "`}`")
    );
    assert_eq!(
        finding("action a() {\n  for x in xs parallel 2 { y }\n}\n").code,
        Code::Syntax
    );
    assert_eq!(
        finding("action a() {\n  x \"a\" b=1 \"c\"\n}\n").message,
        "a text after the arguments with names"
    );
}

#[test]
fn words_of_other_languages_say_what_this_one_has() {
    let found = finding("action a() {\n  try {\n    x\n  }\n}\n");
    assert!(
        found.message.starts_with("there is no `try`"),
        "{}",
        found.message
    );
    let found = finding("action a() {\n  for x in xs {\n    if x: continue\n  }\n}\n");
    assert_eq!(found.hint.as_deref(), Some("a block stands in `{` and `}`"));
    // `continue` is this language's too, inside a loop: it would leave no `defer`.
    assert!(matches!(
        steps("for x in xs { if x { continue }\n y x }")[0].kind,
        StepKind::For { .. }
    ));
    assert_eq!(
        finding("action a() {\n  for x in xs {\n    defer { continue }\n    y\n  }\n}\n").message,
        "`continue` would leave the `defer`: it ends a turn of a loop inside it, and nothing else"
    );
    steps("defer { for x in xs { if x { continue } } }\nz");
    let found = finding("x = 1\n");
    assert!(
        found
            .hint
            .is_some_and(|hint| hint.contains("action main()"))
    );
    let found = finding("import os\n");
    assert!(
        found
            .hint
            .is_some_and(|hint| hint.contains("use \"FILE.cotl\" as NAME"))
    );
}

#[test]
fn after_an_error_the_reader_goes_on() {
    let source = "action a() {\n  let x = \n  notify \"one\"\n  let y = ]\n  notify \"two\"\n}\nfn f(x) = x +\nlet z = 1\n";
    let found = findings(source);
    // The `let` without a value takes the next line for it, and then that line's text is over.
    assert!(found.len() >= 2, "{found:#?}");
    let parsed = parse(source, FILE_LIMIT);
    assert!(
        parsed
            .file
            .items
            .iter()
            .any(|item| matches!(item.kind, ItemKind::Action(_)))
    );
}

#[test]
fn each_line_with_an_error_gives_its_finding() {
    let source = "action a() {\n  x &&\n  let a = )\n  let b = 2 2\n  notify \"ok\"\n}\nkeep = 3\nlet fine = 1\n";
    let parsed = parse(source, FILE_LIMIT);
    let lines: Vec<u32> = parsed
        .findings
        .iter()
        .map(|found| source[..found.span.start as usize].matches('\n').count() as u32 + 1)
        .collect();
    assert_eq!(lines, [2, 3, 4, 7], "{:#?}", parsed.findings);
    assert_eq!(parsed.file.items.len(), 2);
    // A step that was read stays, and what stands after it on its line is refused.
    let ItemKind::Action(action) = &parsed.file.items[0].kind else {
        panic!()
    };
    assert_eq!(action.block.steps.len(), 3);
}

#[test]
fn use_stands_at_the_head() {
    assert_eq!(
        tree("use \"lib/ver.cotl\" as ver\nuse \"b.cotl\" as b\nlet a = 1\n")
            .items
            .len(),
        3
    );
    let found = finding("let a = 1\nuse \"lib/ver.cotl\" as ver\n");
    assert_eq!(
        found.message,
        "`use` stands at the head of a file, before its other items"
    );
    assert_eq!(
        finding("use ver\n").hint.as_deref(),
        Some("`use \"lib/NAME.cotl\" as NAME`")
    );
}

#[test]
fn sixty_four_deep_and_no_deeper() {
    let deep = |n: usize| format!("let it = {}1{}\n", "(".repeat(n), ")".repeat(n));
    assert!(findings(&deep(60)).is_empty());
    let found = finding(&deep(70));
    assert_eq!(
        found.message,
        "values, steps and brackets stand more than 64 deep inside one another"
    );
    // A long chain is not deep.
    let long = format!("let it = 1{}\n", " + 1".repeat(5000));
    assert!(findings(&long).is_empty());
    let nots = format!("let it = {}x\n", "not ".repeat(5000));
    assert!(findings(&nots).is_empty());
    for part in [".a", " and 1", " or 1", " ?? 1", " - -1", "[0]"] {
        let long = format!("let it = x{}\n", part.repeat(5000));
        assert!(findings(&long).is_empty(), "{part}");
    }
    let elses = format!("let it = {}3\n", "if 0 then 1 else ".repeat(5000));
    assert!(findings(&elses).is_empty());
    let lets = format!("let it = ({}a)\n", "let a = 1; ".repeat(5000));
    assert!(findings(&lets).is_empty());
    // What stands in another with no bracket between them is deep all the same: a
    // search in the list of a search, in its `where`, and an `if` in an `if`.
    let deep = [
        format!("let it = {}[1]\n", "any x in ".repeat(5000)),
        format!("let it = {}1\n", "any x in [1] where ".repeat(5000)),
        format!(
            "let it = {}1{}\n",
            "if ".repeat(5000),
            " then 1 else 0".repeat(5000)
        ),
        format!(
            "let it = {}3{}\n",
            "if 1 then ".repeat(5000),
            " else 0".repeat(5000)
        ),
    ];
    for deep in deep {
        assert_eq!(
            finding(&deep).message,
            "values, steps and brackets stand more than 64 deep inside one another"
        );
    }
    let searches = format!("let it = {}[1]\n", "any x in ".repeat(60));
    assert!(findings(&searches).is_empty());
}

#[test]
fn an_operator_of_bits_is_told_its_function() {
    for (written, says) in [
        ("1 << 2", Some("bit.left")),
        ("1 >> 2", Some("bit.right")),
        ("1 & 2", Some("bit.and")),
        ("1 ^ 2", Some("bit.xor")),
        ("~1", Some("bit.not")),
        ("2 ** 3", Some("pow(")),
        // Two marks that stand apart are no operator of any language.
        ("1 < < 2", None),
    ] {
        let found = findings(&format!("let it = {written}\n"));
        let hint = found[0].hint.as_deref();
        assert_eq!(found[0].code, Code::Syntax, "{written}");
        assert_eq!(
            says.is_some_and(|says| hint.is_some_and(|hint| hint.contains(says))),
            says.is_some(),
            "{written}: {hint:?}"
        );
        assert!(says.is_some() || hint.is_none(), "{written}: {hint:?}");
    }
}

#[test]
fn a_number_or_a_duration_that_is_past_its_range() {
    use crate::value::{Duration, Num};
    let message = |value: &str| finding(&format!("let it = {value}\n")).message;
    // An int of 64 bits.
    assert_eq!(value("9223372036854775807").kind, ValueKind::Int(i64::MAX));
    assert_eq!(
        message("9223372036854775808"),
        "this number is past the range of an int"
    );
    // In each base the digits say its size: the sign stands before them.
    assert_eq!(
        value("0x7fff_ffff_ffff_ffff").kind,
        ValueKind::Int(i64::MAX)
    );
    for least in [
        "-0x8000_0000_0000_0000",
        "-0o1000000000000000000000",
        "-9_223_372_036_854_775_808",
    ] {
        assert_eq!(value(least).kind, ValueKind::Int(i64::MIN), "{least}");
    }
    for past in [
        "0x8000_0000_0000_0000",
        "0xffff_ffff_ffff_ffff",
        "0x1_0000_0000_0000_0000",
        "-0x8000_0000_0000_0001",
    ] {
        assert_eq!(
            message(past),
            "this number is past the range of an int",
            "{past}"
        );
    }
    // A num is a number that is finite: the largest has 309 digits before its point.
    let digits = |count: usize| format!("1{}.0", "0".repeat(count - 1));
    assert_eq!(
        value(&digits(309)).kind,
        ValueKind::Num(Num::new(1e308).unwrap())
    );
    assert_eq!(
        message(&digits(310)),
        "this number is past the range of a num"
    );
    assert_eq!(value("0.0").kind, ValueKind::Num(Num::new(0.0).unwrap()));
    // A duration counts microseconds in 64 bits, and is not cut to what fits.
    let duration = |written: &str| match value(written).kind {
        ValueKind::Duration(Duration(micros)) => micros,
        other => panic!("{other:?}"),
    };
    assert_eq!(duration("90m"), 90 * Duration::MINUTE);
    assert_eq!(duration("1_000.000_5ms"), 1_000_001);
    assert_eq!(duration("1.5ms"), 1_500);
    assert_eq!(duration("0.5h"), 30 * Duration::MINUTE);
    assert_eq!(duration("0.0004ms"), 0);
    assert_eq!(duration("106751991d"), 106_751_991 * Duration::DAY);
    assert_eq!(duration("9223372036854775ms"), 9_223_372_036_854_775_000);
    // Every duration is read as it is written: the microseconds are counted in whole
    // numbers, and half of one is the microsecond above.
    assert_eq!(duration("9223372036854775.807ms"), i64::MAX);
    assert_eq!(duration("-9223372036854775.808ms"), i64::MIN);
    assert_eq!(duration("-9223372036854.775808s"), i64::MIN);
    assert_eq!(
        duration("9007199254740993.001ms"),
        9_007_199_254_740_993_001
    );
    assert_eq!(duration("0.0005ms"), 1);
    assert_eq!(
        duration("0.00049999999999999999999999999999999999999999ms"),
        0
    );
    assert_eq!(
        duration("0.00050000000000000000000000000000000000000001ms"),
        1
    );
    assert_eq!(duration("1.9999996s"), 2_000_000);
    assert_eq!(duration("0.000000000005787037037037037037d"), 0);
    assert_eq!(duration("0.000000000005787037037037037038d"), 1);
    assert_eq!(
        duration("1.0000000000000000000000000000000000000000000000d"),
        Duration::DAY
    );
    let past = "this duration is past the range of a duration";
    for written in [
        "106751992d",
        "999999999999d",
        "9223372036854776ms",
        "99999999999999999999d",
        "99999999999999999999.5d",
        "106751991.5d",
        "9223372036854775.808ms",
    ] {
        assert_eq!(message(written), past, "{written}");
    }
    // The same where a duration stands after a word of a rule.
    let rule = "on tick every 999999999999d {\n  notify \"x\"\n}\n";
    assert_eq!(finding(rule).message, past);
}

#[test]
fn a_block_that_is_not_closed() {
    let found = findings("action a() {\n  notify \"x\"\n");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].message, "this `{` is not closed");
}

#[test]
fn a_file_over_the_limit_is_not_read() {
    let parsed = parse("let a = 1\n", 4);
    assert_eq!(parsed.findings.len(), 1);
    assert!(parsed.file.items.is_empty());
}

#[test]
fn no_text_makes_the_reader_fail() {
    // Pieces of the language in orders that mean nothing: the reader ends, and every
    // finding lies inside the text.
    let pieces = [
        "action",
        "fn",
        "on",
        "let",
        "set",
        "if",
        "else",
        "for",
        "in",
        "while",
        "wait",
        "until",
        "up",
        "to",
        "defer",
        "return",
        "retry",
        "as",
        "example",
        "gives",
        "given",
        "use",
        "keep",
        "{",
        "}",
        "(",
        ")",
        "[",
        "]",
        ",",
        ";",
        ":",
        ".",
        "=",
        "==",
        "+=",
        "-=",
        "=>",
        "??",
        "&&",
        "!",
        "+",
        "-",
        "x",
        "a.b",
        "1",
        "2.5",
        "3m",
        "\"t\"",
        "'r'",
        "f\"a{b}c\"",
        "f\"{",
        "re\"x\"",
        "\"",
        "'",
        "\n",
        "\n",
        "# c\n",
        "not",
        "and",
        "any",
        "held",
        "mode",
        "queue",
        "\u{a0}",
        "名",
    ];
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    for _ in 0..2000 {
        let mut source = String::new();
        for _ in 0..40 {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            source.push_str(pieces[(state % pieces.len() as u64) as usize]);
            source.push(' ');
        }
        for found in findings(&source) {
            assert!(
                found.span.start <= found.span.end && found.span.end as usize <= source.len(),
                "{source}"
            );
            assert!(
                source.is_char_boundary(found.span.start as usize)
                    && source.is_char_boundary(found.span.end as usize)
            );
        }
    }
}

#[test]
fn what_programs_of_the_measurements_got_wrong() {
    // An argument named with a word that is never a name.
    let found = finding("action a() {\n  file.temp dir=true in=\"/tmp\" as t\n}\n");
    assert_eq!(
        found.message,
        "`in` is a word of the language, and cannot be the name of an argument"
    );
    // A list after a value, which was meant as another argument.
    let found = finding("action a() {\n  _run \"unit\" [\"a\", \"b\"]\n}\n");
    assert!(found.hint.is_some_and(|hint| hint.contains("NAME=[…]")));
    // A second argument without its name.
    let found = finding("action a() {\n  _run \"unit\" timeout\n}\n");
    assert_eq!(found.message, "a second argument without its name");
    // A name that is a word of the language.
    let found = finding("let where = 1\n");
    assert_eq!(
        found.message,
        "`where` is a word of the language, and cannot be a name"
    );
}

#[test]
fn a_fix_that_is_put_in_takes_its_finding_away() {
    // Every finding with a fix, in texts with several of them: the fixes are put in one
    // at a time, from the last to the first, and nothing is left to find.
    let source = "def f(x: string) = x && !x || [1, 2,]\n\
                  action a() {\n  n += 1\n  notify(\"a\", title=\"b\")\n  inbox.open()\n\
                  \x20 if n = 1 { stop } elif n { stop }\n  tests as r retry 2\n  defer { x }\n  y\n}\n\
                  on agent when x mode restart { stop }\n";
    let mut text = source.to_owned();
    let mut rounds = 0;
    loop {
        let found = findings(&text);
        let Some(last) = found.iter().rev().find(|found| found.fix.is_some()) else {
            assert!(found.is_empty(), "{text}\n{found:#?}");
            break;
        };
        let (start, end) = (last.span.start as usize, last.span.end as usize);
        text = format!(
            "{}{}{}",
            &text[..start],
            last.fix.as_deref().unwrap_or(""),
            &text[end..]
        );
        rounds += 1;
        assert!(rounds < 50, "{text}");
    }
    assert_eq!(
        text,
        "fn f(x: text) = x and not x or [1, 2]\n\
         action a() {\n  set n += 1\n  notify \"a\" title=\"b\"\n  inbox.open\n\
         \x20 if n == 1 { stop } else if n { stop }\n  tests retry 2 as r\n  defer { x }\n  y\n}\n\
         on agent mode restart when x { stop }\n"
    );
}

/// More warnings than a file gives, each of them of the tokens.
fn warned() -> String {
    format!("let w = [{}]\n", vec![r"'\n'"; 150].join(", "))
}

#[test]
fn the_warnings_of_a_file_leave_its_errors_their_place() {
    let levels = |source: &str| {
        let parsed = parse(source, FILE_LIMIT);
        let errors = parsed
            .findings
            .iter()
            .filter(|found| found.level == Level::Error);
        let errors: Vec<String> = errors
            .map(|found| found.span.of(source).to_owned())
            .collect();
        (parsed.findings.len() - errors.len(), errors, parsed.whole)
    };
    assert_eq!(levels(&warned()), (100, Vec::new(), true));
    // An error of the tokens, two of the grammar, and one that carries its fix.
    for (wrong, part, whole) in [
        ("action a() {\n  wait 10min\n}\n", "min", false),
        ("action a() {\n  notify 1 )\n}\n", ")", true),
        ("let b =\n", "", false),
        ("let b = true && false\n", "&&", true),
    ] {
        let source = format!("{}{wrong}", warned());
        assert_eq!(
            levels(&source),
            (100, vec![part.to_owned()], whole),
            "{wrong}"
        );
    }
    // A hundred errors at the most, and a hundred warnings.
    let source = format!("{}{}", warned(), "let b = true && false\n".repeat(150));
    let (warnings, errors, whole) = levels(&source);
    assert_eq!((warnings, errors.len(), whole), (100, 100, true));
    // An error without a fix that stands behind them is not kept, and the text is not
    // taken for one that was read whole.
    let source = format!("{source}action a() {{\n  wait 10min\n}}\n");
    let (warnings, errors, whole) = levels(&source);
    assert_eq!((warnings, errors.len(), whole), (100, 100, false));
}

/// A search has no brackets, so square ones round what stands in them would be as wrong:
/// it is told of with what is meant, and with no fix.
#[test]
fn a_search_that_is_written_as_a_function_of_a_built_list_has_a_hint() {
    let general =
        |word: &str| format!("a search has no brackets: `{word} x in LIST where CONDITION`");
    let exact = |search: &str| format!("a search has no brackets: `{search}`");
    let long = "x".repeat(80);
    for (written, hint) in [
        ("any(x > 0 for x in xs)", exact("any x in xs where x > 0")),
        (
            "not all(x.n in ys for x in a.b)",
            exact("all x in a.b where x.n in ys"),
        ),
        (
            "first(x for x in xs if x > 0)",
            exact("first x in xs where x > 0"),
        ),
        (
            "count(x for x in xs where x > 0)",
            exact("count x in xs where x > 0"),
        ),
        // What is built of, and which are left out, is no one condition.
        ("any(x > 0 for x in xs where x < 9)", general("any")),
        ("all(x > 0 for x in xs take 2)", general("all")),
        ("first(x.n for x in xs where x > 0)", general("first")),
        ("count(x for x in xs)", general("count")),
        (&*format!("any({long} for x in xs)"), general("any")),
        ("any(\n  x\n  > 0 for x in xs)", general("any")),
    ] {
        // `if` in the place of `where` has a finding of its own behind this one.
        let all = findings(&format!("let a = {written}\n"));
        let others = usize::from(written.contains(" if "));
        assert_eq!(all.len(), 1 + others, "{written}");
        let found = &all[0];
        assert_eq!(found.code, Code::NoFunction, "{written}");
        assert_eq!(found.fix, None, "{written}");
        assert_eq!(found.hint.as_deref(), Some(&*hint), "{written}");
    }
}

/// What another language spreads into a list or a record.
#[test]
fn what_is_spread_has_a_hint() {
    for (written, marks, hint) in [
        ("[...xs]", "...", "`[0] + xs`"),
        ("[0, ...xs, 1]", "...", "`[0] + xs`"),
        ("[0, ..xs]", "..", "`[0] + xs`"),
        ("[*xs, 1]", "*", "`[0] + xs`"),
        ("{...r, b: 2}", "...", "`merge(r, {b: 2})`"),
        ("{b: 2, **r}", "**", "`merge(r, {b: 2})`"),
        ("{ ..r }", "..", "`merge(r, {b: 2})`"),
        // Marks with a space between them are two.
        ("[* *xs]", "*", "`[0] + xs`"),
    ] {
        let source = format!("let a = {written}\n");
        let found = finding(&source);
        assert_eq!(found.code, Code::Syntax, "{written}");
        assert_eq!(found.fix, None, "{written}");
        let span = found.span.start as usize..found.span.end as usize;
        assert_eq!(&source[span], marks, "{written}");
        assert!(
            found.message.starts_with(&format!("`{marks}` ")),
            "{}",
            found.message
        );
        assert!(
            found.hint.is_some_and(|said| said.contains(hint)),
            "{written}"
        );
    }
    // One dot is no such mark, and a product goes on from what stands before it.
    for written in ["[.x]", "[. .x]"] {
        let found = finding(&format!("let a = {written}\n"));
        assert!(
            found.message.contains("where a value was expected"),
            "{}",
            found.message
        );
    }
    value("[2 * x, x]");
}

/// The text with every fix put in, and how many there were.
fn all_fixed(source: &str) -> (String, usize) {
    let mut fixed = source.to_owned();
    let mut found = findings(source);
    found.retain(|found| found.fix.is_some());
    for found in found.iter().rev() {
        let (start, end) = (found.span.start as usize, found.span.end as usize);
        fixed.replace_range(start..end, found.fix.as_deref().unwrap_or_default());
    }
    (fixed, found.len())
}

#[test]
fn a_word_of_the_language_as_a_name_is_told_and_mended_at_each_place() {
    for (source, mended) in [
        (
            "let starts = 3\nlet a = starts + 1\nlet b = [starts, f\"{starts}\", {starts: starts}.starts]\n",
            "let starts_ = 3\nlet a = starts_ + 1\nlet b = [starts_, f\"{starts_}\", {starts: starts_}.starts]\n",
        ),
        // The operator of the same word stays, beside the name too.
        (
            "fn f(ends) = \"ab\" ends \"b\" and ends ends \"c\" and (ends) ends ends\n",
            "fn f(ends_) = \"ab\" ends \"b\" and ends_ ends \"c\" and (ends_) ends ends_\n",
        ),
        // Past the first error of a step the two tokens beside a word tell what it is.
        (
            "action a() {\n  let matches = 1\n  if matches > 2 and matches < 5 { log matches.x }\n  return matches\n}\n",
            "action a() {\n  let matches_ = 1\n  if matches_ > 2 and matches_ < 5 { log matches_.x }\n  return matches_\n}\n",
        ),
        // A name that the file has is taken, and so is the next one.
        (
            "let as = 1\nlet as_ = 2\nlet b = as__(as)\n",
            "let as___ = 1\nlet as_ = 2\nlet b = as__(as___)\n",
        ),
        (
            "action a(when) { log when }\naction b() { a when=1 }\n",
            "action a(when_) { log when_ }\naction b() { a when_=1 }\n",
        ),
        (
            "action a() {\n  for in in [1] { log in }\n  if 1 not in [2] { log 1 in [2] }\n}\n",
            "action a() {\n  for in_ in [1] { log in_ }\n  if 1 not in [2] { log 1 in [2] }\n}\n",
        ),
    ] {
        let found = findings(source);
        assert!(
            found.iter().all(|found| found
                .message
                .contains("is a word of the language, and cannot be ")),
            "{source}\n{found:#?}"
        );
        assert_eq!(all_fixed(source).0, mended, "{found:#?}");
        assert!(findings(mended).is_empty(), "{mended}");
    }
}

#[test]
fn a_word_that_is_a_value_itself_is_told_and_gets_no_other_name() {
    // With another name for the first alone each of them would be a file without a finding
    // that does something else: the function would always give `none`.
    for (source, message) in [
        ("fn f(none) = none\n", "`none` is a word of the language"),
        (
            "let true = 1\nlet a = [true]\n",
            "`true` is a word of the language",
        ),
        (
            "action a(false) { log false }\n",
            "`false` is a word of the language",
        ),
        (
            "fn not(a) = a\nlet b = not(true)\n",
            "`not` is a word of the language",
        ),
        ("let if = 1\n", "`if` is a word of the language"),
    ] {
        let found = finding(source);
        assert!(found.message.starts_with(message), "{found:?}");
        assert_eq!(found.fix, None, "{source}");
    }
}

#[test]
fn a_word_of_the_language_that_names_nothing_gets_no_other_name() {
    for (source, message) in [
        (
            "action a() {\n  if starts \"http\" { log 1 }\n}\n",
            "`starts` where a value was expected",
        ),
        ("let a = matches\n", "`matches` where a value was expected"),
        (
            "action a() {\n  log in=\"/tmp\"\n}\n",
            "`in` is a word of the language, and cannot be the name of an argument",
        ),
    ] {
        let found = finding(source);
        assert_eq!((found.message.as_str(), found.fix), (message, None));
    }
}
