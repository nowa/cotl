//! Looking through all ways to play.

use crate::game::{End, Game, Move, Place};
use std::collections::HashMap;

/// What a search through all ways to play has found.
#[derive(Clone, Debug)]
pub struct Solved {
    /// How many different states were looked at. Two ways to one state are looked at once.
    pub states: usize,
    /// How many ways to play there are, and how many of them win.
    pub all: u64,
    pub winning: u64,
    /// The first of the winning ways.
    pub ways: Vec<Vec<Move>>,
}

type Seen = HashMap<Place, (u64, u64)>;

/// Looks through all ways to play a game on from where it stands, and gives the winning ones, `most`
/// of them at the most. A card that goes past a limit is no way on.
pub fn solve(game: &Game, most: usize) -> Solved {
    let mut seen = Seen::new();
    let (all, winning) = count(game, &mut seen);
    let mut ways = Vec::new();
    gather(game, &seen, &mut Vec::new(), &mut ways, most);
    Solved {
        states: seen.len(),
        all,
        winning,
        ways,
    }
}

fn next(game: &Game) -> impl Iterator<Item = (Move, Game)> {
    game.open_moves().into_iter().filter_map(|one| {
        let mut after = game.clone();
        let step = after.make(one.clone()).ok()?;
        (!matches!(step.end, End::PastLimit(_))).then_some((one, after))
    })
}

fn count(game: &Game, seen: &mut Seen) -> (u64, u64) {
    let place = game.place();
    if let Some(found) = seen.get(&place) {
        return *found;
    }
    let (mut all, mut winning) = (0u64, 0u64);
    for (_, after) in next(game) {
        let (more, won) = count(&after, seen);
        (all, winning) = (all.saturating_add(more), winning.saturating_add(won));
    }
    if all == 0 {
        (all, winning) = (1, u64::from(game.waiting().is_none() && game.table().won()));
    }
    seen.insert(place, (all, winning));
    (all, winning)
}

fn gather(game: &Game, seen: &Seen, made: &mut Vec<Move>, ways: &mut Vec<Vec<Move>>, most: usize) {
    if ways.len() >= most
        || seen
            .get(&game.place())
            .is_none_or(|(_, winning)| *winning == 0)
    {
        return;
    }
    if game.waiting().is_none() && game.table().won() {
        ways.push(made.clone());
        return;
    }
    for (one, after) in next(game) {
        made.push(one);
        gather(&after, seen, made, ways, most);
        made.pop();
    }
}
