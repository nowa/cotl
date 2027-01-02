//! What the rules promise: a card does what its file says, waits for the player as long as it takes,
//! is shown before it is played, and can be taken back.

use open_hand_rules::{
    End, Event, Game, HIGHEST, Level, Move, Name, QUESTIONS, Refused, Talk, host, solve,
};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

fn file(path: &str) -> String {
    let path = format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|why| panic!("{path}: {why}"))
}

fn levels() -> Vec<Rc<Level>> {
    let folder = format!("{}/../levels", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
        .iter()
        .map(|name| {
            let level = Level::read(&file(&format!("levels/{name}")), &mut |card| {
                Ok(file(&format!("cards/{card}.cotl")))
            });
            Rc::new(level.unwrap())
        })
        .collect()
}

/// A game with stacks of 7 and 3, force 9, and a hand of these cards. A card is one of the game's,
/// or has its text here.
fn game(cards: &[(&str, &str)]) -> Game {
    let hand: Vec<String> = cards.iter().map(|(name, _)| format!("{name:?}")).collect();
    let json = format!(
        r#"{{"level": "bench", "force": 9, "stacks": [7, 3], "hand": [{}], "pile": ["hit"], "seed": 5}}"#,
        hand.join(", ")
    );
    let level = Level::read(&json, &mut |name| {
        let own = cards
            .iter()
            .find(|(card, text)| *card == name && !text.is_empty());
        Ok(own.map_or_else(
            || file(&format!("cards/{name}.cotl")),
            |(_, text)| (*text).into(),
        ))
    });
    Game::new(Rc::new(level.unwrap())).unwrap_or_else(|found| panic!("{found:?}"))
}

fn name(name: &str) -> Name {
    name.into()
}

fn heights(game: &Game) -> Vec<u32> {
    game.table()
        .stacks
        .iter()
        .map(|stack| stack.height)
        .collect()
}

fn knocked(at: &str, blocks: u32, height: u32) -> Event {
    let at = name(at);
    Event::Knocked { at, blocks, height }
}

/// Plays a card and answers its questions. All that happened, and how it ended.
fn play(game: &mut Game, card: &str, on: &str, answers: &[Option<&str>]) -> (Vec<Event>, End) {
    let step = game.play(card, on).unwrap();
    let (mut events, mut end) = (step.events, step.end);
    for answer in answers {
        assert!(matches!(end, End::Waits(_)), "{end:?}");
        let step = game.choose(*answer).unwrap();
        events.extend(step.events);
        end = step.end;
    }
    (events, end)
}

/// Each state that a game can come to, once.
fn reachable(from: &Game, see: &mut dyn FnMut(&Game)) {
    fn go(game: &Game, seen: &mut BTreeSet<Vec<u8>>, see: &mut dyn FnMut(&Game)) {
        if !seen.insert(game.to_bytes()) {
            return;
        }
        see(game);
        for one in game.open_moves() {
            let mut after = game.clone();
            if !matches!(after.make(one).unwrap().end, End::PastLimit(_)) {
                go(&after, seen, see);
            }
        }
    }
    go(from, &mut BTreeSet::new(), see);
}

#[test]
fn a_card_does_what_its_file_says_and_each_change_is_told() {
    let mut game = game(&[("chain", ""), ("hit", "")]);
    let step = game.play("chain", "round").unwrap();
    let played = Event::Played {
        card: name("chain"),
        on: name("round"),
        cost: 1,
        force: 8,
    };
    let of = vec![name("square")];
    assert_eq!(
        step.events,
        [
            played,
            knocked("round", 3, 4),
            Event::Asked { of: of.clone() }
        ]
    );
    assert_eq!(step.end, End::Waits(of));
    let step = game.choose(Some("square")).unwrap();
    let picked = Event::Picked {
        stack: Some(name("square")),
    };
    assert_eq!(step.events, [picked, knocked("square", 2, 1)]);
    assert_eq!((step.end, heights(&game)), (End::Done, vec![4, 1]));
}

#[test]
fn each_card_of_the_game() {
    let nothing: &[Option<&str>] = &[];
    for (card, on, answers, after, force) in [
        ("hit", "round", nothing, [4, 3], 8),
        ("halve", "round", nothing, [3, 3], 8),
        ("topple", "round", nothing, [2, 3], 8),
        ("topple", "square", nothing, [7, 2], 8),
        ("chain", "round", &[None], [4, 3], 9),
        ("hammer", "square", nothing, [8, 0], 8),
        ("flatten", "square", nothing, [3, 3], 8),
        ("sweep", "square", nothing, [5, 1], 8),
        ("deposit", "round", &[Some("square")], [3, 1], 8),
        ("deposit", "round", &[None], [3, 3], 8),
        ("momentum", "round", nothing, [6, 3], 8),
        ("die", "round", nothing, [4, 3], 8),
        ("gift", "square", nothing, [10, 3], 10),
        ("chisel", "round", nothing, [0, 3], 8),
    ] {
        let mut game = game(&[(card, "")]);
        play(&mut game, card, on, answers);
        assert_eq!(heights(&game), after, "{card} on {on}");
        assert_eq!(game.table().force, force, "{card} on {on}");
    }
    let names: BTreeSet<Name> = levels()
        .iter()
        .flat_map(|level| level.cards.iter().map(|(name, _)| name.clone()))
        .collect();
    let folder = format!("{}/../cards", env!("CARGO_MANIFEST_DIR"));
    let cards: BTreeSet<Name> = std::fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .map(|file| name(file.strip_suffix(".cotl").expect(&file)))
        .collect();
    assert_eq!(names, cards, "each card of the folder is in a level");
}

#[test]
fn what_cannot_be_played_changes_nothing() {
    let mut game = game(&[
        ("chain", ""),
        ("dear", "let cost = 9\naction play(stack) { refund 1 }"),
    ]);
    let before = game.to_bytes();
    let refused = |stack: &str| Err(Refused::NoSuchStack { stack: name(stack) });
    assert_eq!(game.play("chain", "leaf"), refused("leaf"));
    assert_eq!(
        game.play("sweep", "round"),
        Err(Refused::NoSuchCard {
            card: name("sweep")
        })
    );
    assert_eq!(
        game.play("hit", "round"),
        Err(Refused::NotInHand { card: name("hit") })
    );
    assert_eq!(game.choose(None), Err(Refused::WaitsForNothing));
    assert_eq!(game.to_bytes(), before);
    game.play("chain", "round").unwrap();
    let waits = game.to_bytes();
    assert_eq!(
        game.play("dear", "round"),
        Err(Refused::Waits {
            card: name("chain")
        })
    );
    let of = vec![name("square")];
    let stack = name("round");
    assert_eq!(
        game.choose(Some("round")),
        Err(Refused::NotOffered { stack, of })
    );
    assert_eq!(game.to_bytes(), waits);
    game.choose(Some("square")).unwrap();
    let (card, cost, force) = (name("dear"), 9, 8);
    assert_eq!(
        game.play("dear", "round"),
        Err(Refused::TooLittleForce { card, cost, force })
    );
}

/// In each level, in each state in which a card waits: the game is written and read again, and each
/// answer leads to the same bytes as in the game that went on.
#[test]
fn a_card_waits_as_long_as_it_takes() {
    let mut waits = 0;
    for level in levels() {
        let mut number = 0;
        reachable(&Game::new(level.clone()).unwrap(), &mut |game| {
            if game.waiting().is_none() {
                return;
            }
            number += 1;
            if number > 40 && number % 50 != 0 {
                return;
            }
            waits += 1;
            let bytes = game.to_bytes();
            let (read, changes) = Game::read(&bytes, &level).unwrap();
            assert!(changes.is_empty());
            assert_eq!(read.to_bytes(), bytes);
            for one in game.open_moves() {
                let (mut a, mut b) = (game.clone(), read.clone());
                assert_eq!(a.make(one.clone()), b.make(one));
                assert_eq!(a.to_bytes(), b.to_bytes());
            }
        });
    }
    assert!(waits > 50, "{waits}");
}

/// Times, lengths of time and bytes have no form of their own in JSON, and a card may hold them.
#[test]
fn values_of_each_kind_outlast_the_wait() {
    let text = "action play(stack) {\n  let all = {d: 90s, n: 0.1, b: utf8.encode(\"ab\"), l: [1, none]}\n  pick other_than=stack as next else { stop }\n  if all == {d: 90s, n: 0.1, b: utf8.encode(\"ab\"), l: [1, none]} { knock 1 at=next }\n}\n";
    for again in [false, true] {
        let mut game = game(&[("kinds", text)]);
        game.play("kinds", "round").unwrap();
        if again {
            game = Game::read(&game.to_bytes(), &game.level().clone())
                .unwrap()
                .0;
        }
        game.choose(Some("square")).unwrap();
        assert_eq!(heights(&game), [7, 2], "read again: {again}");
    }
}

#[test]
fn a_waiting_card_is_not_gone_on_with_in_another_text() {
    let mut game = game(&[("chain", ""), ("hit", "")]);
    game.play("hit", "round").unwrap();
    let before = game.table().clone();
    game.play("chain", "round").unwrap();
    let bytes = game.to_bytes();
    let with = |card: &str, change: &dyn Fn(&str) -> String| {
        let mut now = (**game.level()).clone();
        let text = &mut now
            .cards
            .iter_mut()
            .find(|(name, _)| **name == *card)
            .unwrap()
            .1;
        *text = change(text).into();
        now
    };
    // Another text that is in order, if only by a comment, is used from now on.
    for now in [
        with("chain", &|text| text.replace("knock 2", "knock 1")),
        with("chain", &|text| format!("{text}# more\n")),
    ] {
        let (read, changes) = Game::read(&bytes, &now).unwrap();
        let step = changes[0].1.as_ref().unwrap();
        assert_eq!(step.end, End::Changed { taken_back: true });
        assert_eq!((read.table(), read.waiting()), (&before, None));
        assert_eq!(read.card("chain").unwrap().text, now.cards[0].1);
    }
    // One with a mistake is not, and the card is taken back all the same.
    let now = with("chain", &|text| text.replace("knock 2", "knok 2"));
    let (read, changes) = Game::read(&bytes, &now).unwrap();
    assert!(matches!(&changes[0].1, Err(Refused::Mistakes(found)) if found[0].line == 7));
    assert_eq!((read.table(), read.waiting()), (&before, None));
    assert_eq!(
        read.card("chain").unwrap().text,
        game.card("chain").unwrap().text
    );
    // The text of another card is no reason.
    let now = with("hit", &|text| text.replace('3', "1"));
    let (mut read, _) = Game::read(&bytes, &now).unwrap();
    assert_eq!(read.choose(None).unwrap().end, End::Done);
}

#[test]
fn what_a_failed_card_did_stays_and_its_end_is_done() {
    let text = "action play(stack) {\n  defer { refund 2 }\n  knock 99 at=stack\n  knock 1 at=stack\n  knock 1 at=\"square\"\n}\n";
    let mut game = game(&[("overdone", text)]);
    let (events, end) = play(&mut game, "overdone", "round", &[]);
    assert_eq!(
        events[1..],
        [
            knocked("round", 7, 0),
            Event::Refunded { back: 2, force: 10 }
        ]
    );
    assert!(matches!(end, End::Failed(why) if why.contains("gone")));
    assert_eq!((heights(&game), game.table().hand.len()), (vec![0, 3], 0));
}

#[test]
fn nothing_stays_of_a_card_past_a_limit() {
    for (text, why) in [
        ("while true {\n    let _n = 1\n  }", "20000 units"),
        ("while true {\n    add 1 at=stack\n  }", "12 calls"),
        ("knock 1 at=stack\n  wait 1s", "no clock"),
        (
            "knock 1 at=stack\n  while true {\n    pick other_than=stack as _s else { refund 0 }\n  }",
            "more than 3 times",
        ),
    ] {
        let text = format!("action play(stack) {{\n  {text}\n}}\n");
        let mut game = game(&[("endless", &text), ("die", "")]);
        let before = game.to_bytes();
        let (mut end, mut asked) = (game.play("endless", "round").unwrap().end, 0);
        while matches!(end, End::Waits(_)) {
            end = game.choose(None).unwrap().end;
            asked += 1;
        }
        assert_eq!(asked, if why.contains("times") { QUESTIONS } else { 0 });
        assert!(
            matches!(&end, End::PastLimit(told) if told.contains(why)),
            "{why}: {end:?}"
        );
        assert_eq!(game.to_bytes(), before, "{why}");
    }
}

#[test]
fn a_question_that_cannot_wait_fails() {
    let text = "action play(stack) {\n  defer {\n    pick other_than=stack as _s\n  }\n  knock 1 at=stack\n}\n";
    let mut game = game(&[("late", text)]);
    let (_, end) = play(&mut game, "late", "round", &[]);
    assert!(
        matches!(&end, End::Failed(why) if why.contains("`defer`")),
        "{end:?}"
    );
    assert_eq!(heights(&game), [6, 3]);
}

/// What is shown before a card is played is what then happens, for each card of each level on each
/// stack with each answer; and to show it changes nothing.
#[test]
fn a_preview_is_what_then_happens() {
    let mut ways = 0;
    for level in levels() {
        let mut number = 0;
        reachable(&Game::new(level).unwrap(), &mut |game| {
            number += 1;
            if game.waiting().is_some() || number > 40 && number % 200 != 0 {
                return;
            }
            let before = game.to_bytes();
            for card in game.table().hand.iter().collect::<BTreeSet<_>>() {
                for way in game.preview(card).unwrap_or_default() {
                    let mut then = game.clone();
                    let answers: Vec<_> = way.answers.iter().map(Option::as_deref).collect();
                    let (events, end) = play(&mut then, card, &way.on, &answers);
                    assert_eq!(
                        (events, end, then.table()),
                        (way.events, way.end, &way.table)
                    );
                    ways += 1;
                }
            }
            assert_eq!(game.to_bytes(), before);
        });
    }
    assert!(ways > 400, "{ways}");
}

#[test]
fn a_preview_has_each_answer_and_none_among_them() {
    let game = game(&[("chain", "")]);
    let ways = game.preview("chain").unwrap();
    let ways: Vec<_> = ways
        .iter()
        .map(|way| (&*way.on, way.answers.clone()))
        .collect();
    assert_eq!(
        ways,
        [
            ("round", vec![Some(name("square"))]),
            ("round", vec![None]),
            ("square", vec![Some(name("round"))]),
            ("square", vec![None])
        ]
    );
}

#[test]
fn the_list_of_a_card_has_what_its_front_keeps_quiet_about() {
    let game = game(&[("gift", "")]);
    let reach = game.card("gift").unwrap().reach().unwrap();
    let uses: Vec<String> = reach.into_iter().flat_map(|one| one.uses).collect();
    assert_eq!(uses, ["add 3 at=…", "draw 1", "refund 1"]);
}

/// An action without words for its effect would be missing from that list.
#[test]
fn each_action_of_the_pack_says_what_it_does() {
    let pack = &host().packs()[0];
    assert_eq!(pack.without_effect(), [""; 0]);
    assert!(pack.not_held().is_empty() && pack.not_read().is_empty());
}

/// From each state of some games each number of moves is undone. It leads to the bytes of a game that
/// is played again from its start up to there, and so it does in a game that was written and read.
#[test]
fn undo_leads_to_what_was() {
    for level in levels() {
        let mut number = 0;
        reachable(&Game::new(level.clone()).unwrap(), &mut |game| {
            number += 1;
            if number % 97 != 1 {
                return;
            }
            let moves = game.moves();
            let (read, _) = Game::read(&game.to_bytes(), &level).unwrap();
            for left in 0..=moves.len() {
                let again = Game::replay(level.clone(), &moves[..left])
                    .unwrap()
                    .to_bytes();
                for of in [game, &read] {
                    let mut of = of.clone();
                    of.undo(moves.len() - left).unwrap();
                    assert_eq!(of.to_bytes(), again);
                }
            }
            let made = moves.len();
            assert_eq!(
                game.clone().undo(made + 1),
                Err(Refused::TooFewMoves { made })
            );
        });
    }
}

#[test]
fn a_change_of_a_card_is_a_move() {
    let mut game = game(&[("hit", ""), ("chain", "")]);
    let begin = game.to_bytes();
    let text = "action play(stack) { knock 1 at=stack }";
    game.play("chain", "round").unwrap();
    assert_eq!(
        game.change("hit", text).unwrap().end,
        End::Changed { taken_back: false }
    );
    let text_of_chain = game
        .card("chain")
        .unwrap()
        .text
        .replace("knock 2", "knock 1");
    let step = game.change("chain", &text_of_chain).unwrap();
    assert_eq!(step.end, End::Changed { taken_back: true });
    assert_eq!(heights(&game), [7, 3]);
    game.play("hit", "round").unwrap();
    assert_eq!(heights(&game), [6, 3]);
    game.undo(3).unwrap();
    assert_eq!(game.to_bytes(), begin);
}

#[test]
fn a_text_with_a_mistake_is_told_and_not_used() {
    let mut game = game(&[("hit", "")]);
    let before = game.to_bytes();
    for (text, line, code) in [
        ("action play(stack) {\n  knok 3 at=stack\n}", 2, "no_action"),
        (
            "action play(stack) { knock -1 at=stack }",
            1,
            "bad_arguments",
        ),
        ("action plai(stack) { knock 1 at=stack }", 1, "no_play"),
        ("action play() { refund 1 }", 1, "no_play"),
        (
            "let cost = 10\naction play(stack) { refund 1 }",
            1,
            "no_cost",
        ),
        (
            "let cost = len(stacks)\naction play(stack) { refund 1 }",
            1,
            "no_cost",
        ),
        ("action play(stack) {", 1, "syntax"),
        (
            "use \"other.cotl\" as other\naction play(stack) { refund 1 }",
            1,
            "",
        ),
        (
            "keep n = 1\naction play(stack) { knock n at=stack }",
            1,
            "not_here",
        ),
        (
            "action play(stack) { knock 1 at=stack }\nexample {stack: \"round\"} gives []",
            2,
            "bad_example",
        ),
    ] {
        let Err(Refused::Mistakes(found)) = game.change("hit", text) else {
            panic!("{text}")
        };
        let is_told = found
            .iter()
            .any(|one| one.is_error && one.line == line && one.code.contains(code));
        assert!(is_told, "{text}: {found:?}");
    }
    assert_eq!(game.to_bytes(), before);
}

#[test]
fn a_stack_grows_no_higher_than_it_can() {
    let text = "action play(stack) { add 99 at=stack }";
    let mut game = game(&[("tower", text)]);
    let (events, _) = play(&mut game, "tower", "round", &[]);
    let (at, blocks, height) = (name("round"), HIGHEST - 7, HIGHEST);
    assert_eq!(events[1], Event::Added { at, blocks, height });
}

#[test]
fn each_level_is_won_by_the_ways_that_are_found() {
    for level in levels() {
        let found = solve(&Game::new(level.clone()).unwrap(), 10);
        assert!(
            found.winning > 0 && found.winning < found.all.max(2),
            "{}",
            level.name
        );
        for way in found.ways {
            assert!(Game::replay(level.clone(), &way).unwrap().table().won());
        }
    }
}

/// The page asks in JSON. A game that goes on from a save after each move gives the same answers.
#[test]
fn a_page_goes_on_from_what_it_saved() {
    let cards = ["halve", "chain", "hammer"];
    let cards: BTreeMap<_, _> = cards
        .map(|card| (card, file(&format!("cards/{card}.cotl"))))
        .into();
    let cards: Vec<String> = cards
        .iter()
        .map(|(name, text)| {
            format!(
                "{name:?}: {}",
                cotl_core::Value::text(&**text)
                    .written()
                    .replace('\'', "\"")
            )
        })
        .collect();
    let open = |save: &str| {
        let level = file("levels/05.json");
        let cards = cards.join(", ");
        format!(r#"{{"do": "open", "level": {level}, "cards": {{{cards}}}{save}}}"#)
    };
    let (mut one, mut other) = (Talk::default(), Talk::default());
    let first = one.ask(&open(""));
    assert_eq!(first, other.ask(&open("")));
    assert!(first.contains(r#""stacks": [7, 4]"#), "{first}");
    let mut last = String::new();
    for question in [
        r#"{"do": "play", "card": "halve", "on": 0}"#,
        r#"{"do": "play", "card": "chain", "on": 0}"#,
        r#"{"do": "choose", "stack": null}"#,
        r#"{"do": "play", "card": "hammer", "on": 1}"#,
    ] {
        last = one.ask(question);
        assert_eq!(last, other.ask(question));
        let at = last.find(r#""save": "#).unwrap();
        let rest = &last[at..];
        let save = &rest[..rest.find("\", \"events\"").unwrap() + 1];
        other = Talk::default();
        other.ask(&open(&format!(", {save}")));
    }
    assert!(last.contains(r#""won": true"#), "{last}");
    for (question, wrong) in [
        ("{", "wrong"),
        (r#"{"do": "fly"}"#, "`fly` is nothing that can be asked"),
        (
            r#"{"do": "play", "card": "halve", "on": 9}"#,
            "no such stack",
        ),
        (r#"{"do": "undo", "moves": 1}"#, "stacks"),
    ] {
        let told = one.ask(question);
        assert!(told.contains(wrong), "{question}: {told}");
    }
    assert!(
        Talk::default()
            .ask(r#"{"do": "undo"}"#)
            .contains("no level is open")
    );
}

/// Whoever has the page can write what it saved: as many cards as a number has room for.
#[test]
fn a_saved_game_may_say_that_very_many_cards_were_played() {
    let level = r#"{"level": "one", "force": 9, "stacks": [7, 3], "hand": ["hit", "hit"], "pile": [], "seed": 1}"#;
    let card = cotl_core::Value::text(file("cards/hit.cotl")).written();
    let open = |save: &str| {
        let cards = format!("{{\"hit\": {}}}", card.replace('\'', "\""));
        format!(r#"{{"do": "open", "level": {level}, "cards": {cards}{save}}}"#)
    };
    let mut page = Talk::default();
    page.ask(&open(""));
    let first = page.ask(r#"{"do": "play", "card": "hit", "on": 0}"#);
    let at = first.find(r#""save": "#).unwrap();
    let save = &first[at..first.find("\", \"events\"").unwrap() + 1];
    let many = save.replace(r#"\"played\": 1,"#, r#"\"played\": 4294967295,"#);
    assert_ne!(save, many, "{save}");
    let mut page = Talk::default();
    page.ask(&open(&format!(", {many}")));
    let told = page.ask(r#"{"do": "play", "card": "hit", "on": 0}"#);
    assert!(told.contains(r#"\"played\": 4294967295"#), "{told}");
}

/// A page is told where the file of a card is another one than when the card began to wait.
#[test]
fn a_page_is_told_of_a_card_that_was_taken_back() {
    let open = |knocks: u32, save: &str| {
        let text = format!(
            "action play(stack) {{ knock {knocks} at=stack\\n pick other_than=stack as _s }}"
        );
        let level = r#"{"level": "one", "force": 1, "stacks": [7, 3], "hand": ["ask"], "pile": [], "seed": 1}"#;
        format!(r#"{{"do": "open", "level": {level}, "cards": {{"ask": "{text}"}}{save}}}"#)
    };
    let mut page = Talk::default();
    page.ask(&open(2, ""));
    let waits = page.ask(r#"{"do": "play", "card": "ask", "on": 0}"#);
    let at = waits.find(r#""save": "#).unwrap();
    let save = &waits[at..waits.find("\", \"events\"").unwrap() + 1];
    let save = format!(", {save}");
    for (knocks, stacks, taken_back) in [(2, "[5, 3]", "null"), (1, "[7, 3]", r#""ask""#)] {
        let told = Talk::default().ask(&open(knocks, &save));
        for has in [
            format!(r#""stacks": {stacks}"#),
            format!(r#""taken_back": {taken_back}"#),
        ] {
            assert!(told.contains(&has), "{has}: {told}");
        }
    }
}

#[test]
fn moves_are_written_as_they_are_read() {
    let all = [
        (Move::Choose(None), "choose -"),
        (Move::Choose(Some(name("arch"))), "choose arch"),
    ];
    for (one, written) in all {
        assert_eq!(one.to_string(), written);
    }
}
