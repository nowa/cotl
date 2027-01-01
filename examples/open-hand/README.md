# Open Hand

*See it first. Then play it.* · [中文](README.zh.md)

A card puzzle with twelve levels, and a program with cotl inside. Each level has stacks of blocks, a few cards and a little force. Empty the stacks. Each level has one solution.

Each card is a file of cotl. Hold one over a stack and you see what it will do there, since the game has run that file on a copy of the table. Turn a card over and its file is on the back: change a number or write another card, and try it out.

## Play

With [Rust](https://rustup.rs), its target `wasm32-unknown-unknown`, and [cotl](https://cotl.dev/learn/):

```text
$ cotl run build.cotl page
$ xdg-open target/open-hand.html
```

The page is one file. It needs no server and loads nothing from elsewhere.

## What it shows of a program with cotl inside

| In the game | In cotl | Here |
|---|---|---|
| A card can read the table, and knock, add, draw, refund, roll and pick. It can do nothing else. | The facts and actions that the program gives, in two files of JSON | `rules/src/pack.json`, `rules/src/place.json` |
| What a card will do is shown before it is played, for each stack and each answer. | The same run, on a copy of the table: every change goes through an action of the program | `Game::preview` |
| A card asks for another stack and waits. Close the page, and it still waits when you are back. | `Run::written` gives a waiting run as a value, and `Loaded::resume` goes on with it | `card.rs`, `go_on` |
| A card that never ends does nothing at all, and costs nothing. | `units` and `calls` of the place. What goes past them fails with the code `limit`, and the program drops the copy | `card.rs`, `drive` |
| The front of `gift` keeps quiet about one thing. A changed card shows all that it can do. | `Loaded::effects` lists each use of an action that a file can reach, without running it | `Card::reach` |
| A mistake in a changed card is shown with its line while you write. | `cotl_core::load` gives each finding with its place and, often, the fix | `Card::read` |
| The dice fall alike on each machine, and a link plays a solution again. | A file has no clock and no chance of its own: all that it reads comes from the program | `random.rs` |

## The parts

| Folder | What it is |
|---|---|
| `cards/` | The cards, a file of cotl each |
| `levels/` | The levels: the heights of the stacks, the force, the hand, the pile and the seed of the dice |
| `rules/` | The rules in Rust, with no file, clock or network |
| `wasm/` | The rules for a page: three functions and JSON |
| `web/` | The page. It decides nothing about the game |
| `cli/` | The same without a page: `check` looks through all ways to play each level, and `talk` answers questions in JSON, one on each line |

`cotl run build.cotl check` runs the tests, and looks through all ways to play each level: one alone may solve it, but for the order of cards that leave each other as they are.

## A card of your own

A card has an action `play` with one parameter, the stack on which it is played. `let cost` says its force, and is 1 where it is left out.

```cotl
let cost = 2

action play(stack) {
  defer { refund 1 }
  knock 4 at=stack
  pick other_than=stack as next
  knock 2 at=next
}
```

Put it into `cards/`, name it in the `hand` of a level, and give it its words and its picture in `web/words.js`. Then `cotl run build.cotl check` says how many ways solve the level.

A card by itself is checked with what the game gives it, and `cotl effects` lists what it can do:

```text
$ cotl check --place rules/src/place.json --pack rules/src/pack.json cards/chain.cotl
$ cotl effects --place rules/src/place.json --pack rules/src/pack.json cards/chain.cotl
```
