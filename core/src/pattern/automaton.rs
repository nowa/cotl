//! Whether a pattern is found in a text, by an automaton whose states are made when a text
//! first needs them.
//!
//! A state is the set of the ways that are open between two characters. The matcher
//! ([`super::Machine`]) goes on with every way at every character. The automaton does so
//! once for each state and each class of characters, and keeps where that led: from then
//! on a character is one look into a table.
//!
//! A pattern may have more states than a text has characters, as `a.{20}b` has. So the
//! automaton keeps a bounded number of them, and begins anew where it would keep more.
//! Making a state costs more than a step of the matcher. Where a text needs a new one again
//! and again, the automaton gives up, and the matcher looks at the text.
//!
//! What it says, and how much of the text it looks at, are those of the matcher. A build
//! that checks itself holds the two against each other at every use.

use std::rc::Rc;

use super::{Code, Inst, Look, is_word};
use crate::failure::Fallible;
use crate::tables::HashMap;

/// The most states that are kept, which is also the length of a row of the table.
const MOST_STATES: usize = 256;

/// The most ways that the kept states hold together.
const MOST_WAYS: usize = 1 << 16;

/// The most instructions that tell characters apart: a class of characters is known by one
/// bit for each, beside the two that tell words and lines apart.
const MOST_ASKED: usize = 126;

/// The bytes of a text between two counts of the work.
const BLOCK: usize = 64;

/// How many characters that are not ASCII have a place where their class is kept.
const WIDE: usize = 1024;

/// The automaton gives up a text where it had to let its states go, and made one at more
/// than every so many bytes of the text.
const TOO_FEW: usize = 4;

/// No class, or none yet. The table has no row for it.
const NO_CLASS: u8 = u8::MAX;

/// The table does not know the state yet.
const UNKNOWN: u16 = u16::MAX;
/// The pattern is found, whatever follows.
const MATCHED: u16 = u16::MAX - 1;
/// The pattern is not found, whatever follows.
const DEAD: u16 = u16::MAX - 2;

/// What stands on one side of a place in a text, as far as a pattern can ask. The numbers
/// are those of the states in which nothing of the pattern was met yet.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Side {
    /// The edge of the text.
    Edge,
    /// A character that is none of the two below.
    Other,
    /// The end of a line.
    Line,
    /// A character of a word.
    Word,
}

impl Side {
    fn of(character: Option<char>) -> Self {
        match character {
            None => Self::Edge,
            Some('\n') => Self::Line,
            Some(character) if is_word(character) => Self::Word,
            Some(_) => Self::Other,
        }
    }
}

/// What a state is: what stands before the place, and the instructions that the open ways
/// are at, in order.
type Ways = (Side, Rc<[u32]>);

/// The automaton of a pattern, with the instructions that it goes by.
pub(super) struct Automaton {
    code: Rc<Code>,
    learned: Learned,
}

impl Automaton {
    /// The automaton of a pattern, without the states that a text will need. `None` for a
    /// pattern that tells more characters apart than a class has bits for.
    pub(super) fn new(code: Rc<Code>) -> Option<Self> {
        let learned = Learned::new(&code)?;
        Some(Self { code, learned })
    }

    /// Whether it may hold another number of bytes than [`Self::settled`] gave last.
    #[inline]
    pub(super) fn has_grown(&self) -> bool {
        self.learned.grown
    }

    /// How many bytes it holds.
    pub(super) fn settled(&mut self) -> usize {
        self.learned.grown = false;
        self.bytes()
    }

    /// How many bytes it holds, with the room that its tables have for more, and with the
    /// instructions that it goes by.
    pub(super) fn bytes(&self) -> usize {
        self.code.bytes() + self.learned.bytes()
    }

    /// Whether the pattern is found in a text. `look_to` is told how far the text was
    /// looked at, once at least. `None` where the automaton gives the text up.
    #[inline]
    pub(super) fn found(
        &mut self,
        text: &str,
        look_to: impl FnMut(usize) -> Fallible<()>,
    ) -> Fallible<Option<bool>> {
        self.learned.found(&self.code, text, look_to)
    }

    /// How many states are kept, and how often they were let go.
    #[cfg(test)]
    pub(super) fn kept(&self) -> (usize, u64) {
        (self.learned.states.len(), self.learned.anew - 1)
    }

    /// How many ways the states hold together.
    #[cfg(test)]
    pub(super) fn held(&self) -> usize {
        let states = &self.learned.states;
        let held = states.iter().map(|(_, ways)| ways.len()).sum();
        assert_eq!(self.learned.held, held);
        held
    }
}

/// What the automaton of a pattern learned of the texts that it looked at.
struct Learned {
    /// The instructions that tell characters apart, each once.
    asked: Vec<Inst>,
    /// The class of each ASCII character that was met. The characters of one class are the
    /// same to the pattern.
    ascii: [u8; 128],
    /// The classes of the characters that were met last and are not ASCII, each at the
    /// place that its number gives.
    wide: Vec<(char, u8)>,
    /// The classes by what `asked` says of their characters, in the order of that.
    classes: Vec<(u128, u8)>,
    /// The table: for each class a row with the next state of each state.
    next: Vec<u16>,
    states: Vec<Ways>,
    /// What each state says at the end of the text, where that was asked: [`MATCHED`],
    /// [`DEAD`], or else [`UNKNOWN`].
    ends: Vec<u16>,
    numbers: HashMap<Ways, u16>,
    /// The ways that the states hold together.
    held: usize,
    /// How often the states were let go.
    anew: u64,
    /// How often it went on with every way, as the matcher does.
    steps: usize,
    /// Whether it may hold more, or less, than when [`Automaton::settled`] was asked last.
    grown: bool,
    /// Whether the pattern asks what stands before a place, other than the edge.
    sides: bool,
    /// How many states there are in which nothing of the pattern was met yet: none where
    /// a match begins at the start of the text alone.
    idle: u16,
    /// The one such state behind the start of the text, where there is one only, and the
    /// bytes that are known to leave it as it is.
    rest: u16,
    rests: [bool; 256],
    // Used while a state is made.
    stack: Vec<u32>,
    reached: Vec<bool>,
}

impl Learned {
    /// Nothing but what the instructions say.
    fn new(code: &Code) -> Option<Self> {
        let mut asked: Vec<Inst> = Vec::new();
        for inst in &code.insts {
            if matches!(inst, Inst::Char(_) | Inst::Fold(_) | Inst::Class(_))
                && !asked.contains(inst)
            {
                if asked.len() == MOST_ASKED {
                    return None;
                }
                asked.push(*inst);
            }
        }
        let sides = code.insts.iter().any(|inst| {
            matches!(
                inst,
                Inst::Look(Look::LineStart | Look::WordEdge | Look::NotWordEdge)
            )
        });
        let mut this = Self {
            asked,
            ascii: [NO_CLASS; 128],
            wide: Vec::new(),
            classes: Vec::new(),
            next: Vec::new(),
            states: Vec::new(),
            ends: Vec::new(),
            numbers: HashMap::default(),
            held: 0,
            anew: 0,
            steps: 0,
            grown: true,
            sides,
            idle: match (code.at_start, sides) {
                (true, _) => 0,
                (false, true) => 4,
                (false, false) => 2,
            },
            rest: if code.at_start || sides { UNKNOWN } else { 1 },
            rests: [false; 256],
            stack: Vec::new(),
            reached: vec![false; code.insts.len()],
        };
        this.begin();
        Some(this)
    }

    /// Lets every state go and makes the first ones: the one at the start of a text, and
    /// behind it those in which nothing of the pattern was met yet.
    fn begin(&mut self) {
        self.next.fill(UNKNOWN);
        self.states.clear();
        self.ends.clear();
        self.numbers.clear();
        self.held = 0;
        self.anew += 1;
        self.state((Side::Edge, [0].into()));
        for side in [Side::Other, Side::Line, Side::Word] {
            if (side as u16) < self.idle {
                self.state((side, [0].into()));
            }
        }
    }

    /// How many bytes it holds, with the room that its tables have for more.
    fn bytes(&self) -> usize {
        fn table<T>(of: &Vec<T>) -> usize {
            of.capacity() * size_of::<T>()
        }
        size_of::<Self>()
            + table(&self.asked)
            + table(&self.wide)
            + table(&self.classes)
            + table(&self.next)
            + table(&self.reached)
            + table(&self.stack)
            + table(&self.states)
            + table(&self.ends)
            + self.numbers.capacity() * size_of::<(Ways, u16)>()
            // The ways of a state lie behind the two counts of an `Rc`.
            + self.states.len() * 2 * size_of::<usize>()
            + self.held * size_of::<u32>()
    }

    fn state(&mut self, ways: Ways) -> u16 {
        if let Some(number) = self.numbers.get(&ways) {
            return *number;
        }
        let number = self.states.len() as u16;
        self.held += ways.1.len();
        self.states.push(ways.clone());
        self.ends.push(UNKNOWN);
        self.numbers.insert(ways, number);
        number
    }

    /// What is told apart of what stands before a place that is not the start.
    fn before(&self, character: Option<char>) -> Side {
        if self.sides {
            Side::of(character)
        } else {
            Side::Other
        }
    }

    /// The class of a character that has none yet, kept for the next time. `NO_CLASS`
    /// where there are as many as there can be.
    fn class(&mut self, code: &Code, character: char) -> u8 {
        let mut says = u128::from(is_word(character)) | (u128::from(character == '\n') << 1);
        for (at, inst) in self.asked.iter().enumerate() {
            says |= u128::from(code.takes(*inst, character)) << (at + 2);
        }
        let count = self.classes.len() as u8;
        let class = match self.classes.binary_search_by_key(&says, |(says, _)| *says) {
            Ok(at) => self.classes[at].1,
            Err(_) if count == NO_CLASS => NO_CLASS,
            Err(at) => {
                self.classes.insert(at, (says, count));
                self.next.extend(std::iter::repeat_n(UNKNOWN, MOST_STATES));
                count
            }
        };
        if character.is_ascii() {
            self.ascii[character as usize] = class;
        } else {
            self.wide.resize(WIDE, ('\0', NO_CLASS));
            self.wide[character as usize % WIDE] = (character, class);
        }
        class
    }

    /// The class of a character that is not ASCII, where it is kept.
    fn wide(&self, character: char) -> u8 {
        match self.wide.get(character as usize % WIDE) {
            Some((kept, class)) if *kept == character => *class,
            _ => NO_CLASS,
        }
    }

    /// The state behind a character that the table does not know yet.
    #[cold]
    fn learn(&mut self, code: &Code, from: u16, character: char) -> u16 {
        // A class, a state or both come to it here, and nowhere else.
        self.grown = true;
        let class = self.class(code, character);
        // The class was not kept, and the state behind it is known.
        let known = usize::from(class) * MOST_STATES + usize::from(from);
        if let Some(next) = self.next.get(known)
            && *next != UNKNOWN
        {
            return *next;
        }
        let anew = self.anew;
        self.steps += 1;
        let next = self.step(code, from, Some(character));
        // Where the states were let go, `from` is no more.
        if class != NO_CLASS && anew == self.anew {
            self.next[known] = next;
            if from == self.rest && next == from && character.is_ascii() {
                self.rests[character as usize] = true;
            }
        }
        next
    }

    /// What a state says at the end of the text, kept for the next text that ends in it.
    #[cold]
    fn end(&mut self, code: &Code, from: u16) -> u16 {
        // Room to go the ways in may come to it here.
        self.grown = true;
        let end = self.step(code, from, None);
        self.ends[usize::from(from)] = end;
        end
    }

    /// Goes on with every way of a state: the state behind a character, or at the end of
    /// the text where there is none.
    fn step(&mut self, code: &Code, from: u16, character: Option<char>) -> u16 {
        let (before, ways) = self.states[usize::from(from)].clone();
        let after = Side::of(character);
        self.reached.fill(false);
        let mut on = Vec::new();
        for pc in &*ways {
            self.stack.push(*pc);
            while let Some(pc) = self.stack.pop() {
                if std::mem::replace(&mut self.reached[pc as usize], true) {
                    continue;
                }
                match code.insts[pc as usize] {
                    Inst::Match => {
                        self.stack.clear();
                        return MATCHED;
                    }
                    Inst::Jump(to) => self.stack.push(to),
                    Inst::Split(first, second) => self.stack.extend([second, first]),
                    Inst::Save(_) => self.stack.push(pc + 1),
                    Inst::Look(look) => {
                        let holds = match look {
                            Look::Start => before == Side::Edge,
                            Look::End => after == Side::Edge,
                            Look::LineStart => matches!(before, Side::Edge | Side::Line),
                            Look::LineEnd => matches!(after, Side::Edge | Side::Line),
                            Look::WordEdge => (before == Side::Word) != (after == Side::Word),
                            Look::NotWordEdge => (before == Side::Word) == (after == Side::Word),
                        };
                        if holds {
                            self.stack.push(pc + 1);
                        }
                    }
                    inst => {
                        if character.is_some_and(|character| code.takes(inst, character)) {
                            on.push(pc + 1);
                        }
                    }
                }
            }
        }
        if character.is_none() {
            return DEAD;
        }
        // A match may begin behind the character as well.
        if !code.at_start {
            on.push(0);
        }
        if on.is_empty() {
            return DEAD;
        }
        on.sort_unstable();
        on.dedup();
        if self.states.len() == MOST_STATES || self.held + on.len() > MOST_WAYS {
            self.begin();
        }
        self.state((self.before(character), on.into()))
    }

    /// Goes on through a text from a place of it to the place `to`, or to the end of the
    /// character that `to` lies in: the state there, and the place. Where the state says
    /// that nothing more is to be known, the place is the one where that was seen.
    fn go(
        &mut self,
        code: &Code,
        text: &str,
        mut at: usize,
        to: usize,
        mut state: u16,
    ) -> (u16, usize) {
        let bytes = text.as_bytes();
        while at < to {
            if state == self.rest {
                let on = &bytes[at..to];
                match on.iter().position(|byte| !self.rests[usize::from(*byte)]) {
                    Some(rested) => at += rested,
                    None => return (state, to),
                }
            }
            let byte = bytes[at];
            let (character, class, length) = if byte < 128 {
                (char::from(byte), self.ascii[usize::from(byte)], 1)
            } else {
                let character = text[at..].chars().next().expect("a character");
                (character, self.wide(character), character.len_utf8())
            };
            let known = usize::from(class) * MOST_STATES + usize::from(state);
            let next = match self.next.get(known) {
                Some(next) if *next != UNKNOWN => *next,
                _ => self.learn(code, state, character),
            };
            if next >= DEAD {
                return (next, at);
            }
            state = next;
            at += length;
        }
        (state, at)
    }

    fn found(
        &mut self,
        code: &Code,
        text: &str,
        mut look_to: impl FnMut(usize) -> Fallible<()>,
    ) -> Fallible<Option<bool>> {
        let (mut state, mut at) = (Side::Edge as u16, 0);
        let (anew, steps) = (self.anew, self.steps);
        while at < text.len() {
            // Where nothing was met and every match begins with one character, what lies
            // before that is stepped over.
            if state < self.idle
                && let Some(first) = code.first
            {
                let Some(before) = text[at..].find(first) else {
                    return look_to(text.len()).map(|()| Some(false));
                };
                if before > 0 {
                    // A match begins with that character, and asks nothing of what
                    // stands before it.
                    at += before;
                    state = Side::Other as u16;
                }
            }
            let to = (at + BLOCK).min(text.len());
            (state, at) = self.go(code, text, at, to, state);
            // It is told in one place, so that the telling can stand here itself.
            let (looked, found) = match state {
                MATCHED => (at, Some(true)),
                DEAD => (text.len(), Some(false)),
                _ => (at, None),
            };
            look_to(looked)?;
            if found.is_some() {
                return Ok(found);
            }
            if self.anew != anew && (self.steps - steps) * TOO_FEW > at {
                return Ok(None);
            }
        }
        let end = match self.ends[usize::from(state)] {
            UNKNOWN => self.end(code, state),
            end => end,
        };
        look_to(text.len()).map(|()| Some(end == MATCHED))
    }
}
