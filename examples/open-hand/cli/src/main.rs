//! Open Hand without a page: `open-hand check FOLDER` looks at every level, and `open-hand talk`
//! answers questions, one on each line, as the page asks them.

use open_hand_rules::{Game, Level, Move, Solved, Talk, solve};
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::rc::Rc;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["check", folder] => check(Path::new(folder)),
        ["talk"] => talk().map_err(|why| why.to_string()),
        _ => Err("use: open-hand check FOLDER | open-hand talk".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("open-hand: {why}");
            ExitCode::FAILURE
        }
    }
}

fn talk() -> std::io::Result<()> {
    let (mut talk, mut out) = (Talk::default(), std::io::stdout().lock());
    for question in std::io::stdin().lock().lines() {
        writeln!(out, "{}", talk.ask(&question?))?;
        out.flush()?;
    }
    Ok(())
}

/// The most ways that win a level, of which [`check`] says whether they are one but for their order.
const MOST: usize = 1_000;

/// Looks through all ways to play each level of a folder. One way alone may solve it, but for the
/// order of cards that leave each other as they are.
fn check(folder: &Path) -> Result<(), String> {
    let read = |path: &Path| {
        std::fs::read_to_string(path).map_err(|why| format!("{}: {why}", path.display()))
    };
    let levels = folder.join("levels");
    let found = std::fs::read_dir(&levels).map_err(|why| format!("{}: {why}", levels.display()))?;
    let mut files: Vec<_> = found.filter_map(|file| Some(file.ok()?.path())).collect();
    files.sort();
    let mut wrong = 0;
    for file in &files {
        let mut card = |name: &str| read(&folder.join(format!("cards/{name}.cotl")));
        let level = Level::read(&read(file)?, &mut card)
            .map_err(|why| format!("{}: {why}", file.display()))?;
        let name = level.name.clone();
        let game = Game::new(Rc::new(level)).map_err(|found| {
            let all: Vec<String> = found.iter().map(ToString::to_string).collect();
            all.join("\n")
        })?;
        let Solved {
            all, winning, ways, ..
        } = solve(&game, MOST);
        if winning > ways.len() as u64 {
            println!("{name}: {winning} of {all} ways, and {MOST} are the most that are compared");
            wrong += 1;
            continue;
        }
        let different: BTreeSet<Vec<String>> = ways.iter().map(|way| without_order(way)).collect();
        let way: Vec<String> = ways
            .first()
            .into_iter()
            .flatten()
            .map(Move::to_string)
            .collect();
        println!(
            "{name}: {} of {all} ways, {} but for their order: {}",
            ways.len(),
            different.len(),
            way.join("; ")
        );
        wrong += usize::from(different.len() != 1);
    }
    match wrong {
        0 if !files.is_empty() => Ok(()),
        0 => Err(format!("{}: no level is there", levels.display())),
        _ => Err(format!("{wrong} levels are not solved in one way alone")),
    }
}

/// The cards of a way, each with its stack and what was picked, in the order of the letters. On which
/// stack `sweep` is played makes no difference.
fn without_order(way: &[Move]) -> Vec<String> {
    let mut cards: Vec<String> = Vec::new();
    for one in way {
        match (one, cards.last_mut()) {
            (Move::Choose(_), Some(last)) => *last += &format!(", {one}"),
            (Move::Play { card, .. }, _) if **card == *"sweep" => cards.push("sweep".into()),
            _ => cards.push(one.to_string()),
        }
    }
    cards.sort();
    cards
}
