//! The streams of a pack that a program gives, or the source of a host of rules (RFC 0019,
//! "The protocol"). The host asks for one element at a time, and the program gives no other, so
//! nothing gathers on either side, whoever is the slower one.
//!
//! What is here is the book of them: which streams are open, who waits for an element of which,
//! and what a line of the program is to them. The lines are said and read by the host.

use cotl_core::{Failure, Reply};

use crate::tables::HashMap;

/// The streams that are open, by the numbers under which the program knows them. `W` is who
/// waits for an element.
#[derive(Debug)]
pub(crate) struct AskedStreams<W> {
    open: HashMap<i64, Asked<W>>,
    /// How many there were: each has the next number.
    opened: i64,
}

#[derive(Debug)]
struct Asked<W> {
    /// The fact that gives it, by which the pack says what an element is.
    fact: Box<str>,
    /// Who waits for the next element, and where the line that asks for it ends among the
    /// bytes that the program was told.
    waits: Option<(W, u64)>,
    /// How it ended, where the program said so before it was asked for one more element.
    ended: Option<Reply>,
}

/// What a line is that the program says of a stream.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Heard<W> {
    /// It is what this one waits for, with the name of the fact.
    For(W, Box<str>),
    /// The stream is open, and nobody asked for an element.
    Unasked,
    /// The stream is over: the line and the end of it crossed on their way.
    Over,
    /// The host never opened it.
    Unknown,
}

impl<W> Heard<W> {
    /// Why such a line is passed over, where that is to be told.
    pub(crate) fn why_it_is_passed_over(&self) -> Option<&'static str> {
        match self {
            Self::For(..) | Self::Over => None,
            Self::Unasked => {
                Some("it gives an element of a stream, and the host has asked for none")
            }
            Self::Unknown => Some("it says something of a stream that the host did not open"),
        }
    }
}

impl<W> Default for AskedStreams<W> {
    fn default() -> Self {
        Self {
            open: HashMap::default(),
            opened: 0,
        }
    }
}

impl<W> AskedStreams<W> {
    /// One more stream is open, under the number that is given.
    pub(crate) fn opens(&mut self, fact: &str) -> i64 {
        self.opened += 1;
        let asked = Asked {
            fact: fact.into(),
            waits: None,
            ended: None,
        };
        self.open.insert(self.opened, asked);
        self.opened
    }

    /// The fact that gives a stream which is open.
    pub(crate) fn fact(&self, stream: i64) -> Option<&str> {
        self.open.get(&stream).map(|asked| &*asked.fact)
    }

    /// How a stream ended, where the program has said so already. It is over then, and the
    /// program is not asked.
    pub(crate) fn has_ended(&mut self, stream: i64) -> Option<Reply> {
        let ended = self.open.get_mut(&stream)?.ended.take()?;
        self.open.remove(&stream);
        Some(ended)
    }

    /// The program was asked for the next element, in a line that ends there.
    pub(crate) fn waits(&mut self, stream: i64, who: W, upto: u64) {
        if let Some(asked) = self.open.get_mut(&stream) {
            asked.waits = Some((who, upto));
        }
    }

    /// The line that asks for the next element was held back, and was said now.
    pub(crate) fn was_told(&mut self, stream: i64, upto: u64) {
        if let Some((_, at)) = self.open.get_mut(&stream).and_then(|of| of.waits.as_mut()) {
            *at = upto;
        }
    }

    /// The program gives an element, or what stands for one. Who waited waits no longer.
    pub(crate) fn heard(&mut self, stream: i64) -> Heard<W> {
        let Some(asked) = self.open.get_mut(&stream) else {
            let was = (1..=self.opened).contains(&stream);
            return if was { Heard::Over } else { Heard::Unknown };
        };
        match asked.waits.take() {
            Some((who, _)) => Heard::For(who, asked.fact.clone()),
            None => Heard::Unasked,
        }
    }

    /// The program said that a stream has no more elements, and how it ended. Where nobody
    /// waits for an element, it is told who asks for the next one.
    pub(crate) fn ends(&mut self, stream: i64, how: Reply) -> (Heard<W>, Option<Reply>) {
        let heard = self.heard(stream);
        match heard {
            Heard::For(..) => {
                self.open.remove(&stream);
                (heard, Some(how))
            }
            Heard::Unasked => {
                if let Some(asked) = self.open.get_mut(&stream) {
                    asked.ended.get_or_insert(how);
                }
                (heard, None)
            }
            Heard::Over | Heard::Unknown => (heard, None),
        }
    }

    /// A stream is not gone through any further. Whether the program is to be told: not where
    /// it said itself that the stream has ended.
    pub(crate) fn closes(&mut self, stream: i64) -> bool {
        self.open
            .remove(&stream)
            .is_some_and(|asked| asked.ended.is_none())
    }

    /// Takes out each stream that waits for an element and of which this holds, by where the
    /// line ends that asked for it: who waits, in the order in which the streams were opened.
    pub(crate) fn lost(&mut self, is_lost: impl Fn(u64) -> bool) -> Vec<(i64, W)> {
        let waits = |asked: &Asked<W>| asked.waits.as_ref().is_some_and(|(_, upto)| is_lost(*upto));
        let lost = self.open.iter().filter(|(_, asked)| waits(asked));
        let mut numbers: Vec<i64> = lost.map(|(number, _)| *number).collect();
        numbers.sort_unstable();
        let taken = numbers.into_iter().filter_map(|number| {
            let (who, _) = self.open.remove(&number)?.waits?;
            Some((number, who))
        });
        taken.collect()
    }

    /// Whether an element of one of them is waited for.
    pub(crate) fn is_waited_for(&self) -> bool {
        self.open.values().any(|asked| asked.waits.is_some())
    }

    /// None of them is open any more.
    pub(crate) fn clear(&mut self) {
        self.open.clear();
    }
}

/// The reply that a stream ends with.
pub(crate) fn end(failure: Option<Box<Failure>>) -> Reply {
    failure.map_or(Reply::Ended, Reply::Failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_end(reply: Option<Reply>) -> bool {
        matches!(reply, Some(Reply::Ended))
    }

    #[test]
    fn an_element_is_for_who_waits_for_it_and_for_nobody_else() {
        let mut streams = AskedStreams::default();
        let (one, two) = (streams.opens("a.rows"), streams.opens("a.lines"));
        assert_eq!((one, two), (1, 2));
        assert_eq!((streams.fact(1), streams.fact(3)), (Some("a.rows"), None));
        assert!(!streams.is_waited_for());
        streams.waits(two, "second", 10);
        streams.waits(one, "first", 20);
        assert!(streams.is_waited_for());
        assert_eq!(streams.heard(two), Heard::For("second", "a.lines".into()));
        // It is asked for one at a time.
        assert_eq!(streams.heard(two), Heard::Unasked);
        assert_eq!(streams.heard(one), Heard::For("first", "a.rows".into()));
        assert!(!streams.is_waited_for());
        // Once it is closed, what was on its way is no matter; and one that was never opened is.
        assert!(streams.closes(one));
        assert!(!streams.closes(one));
        assert_eq!(streams.heard(one), Heard::Over);
        for never in [0, -1, 3] {
            assert_eq!(streams.heard(never), Heard::Unknown);
        }
    }

    #[test]
    fn a_stream_that_has_ended_is_not_closed() {
        let mut streams = AskedStreams::default();
        let asked = streams.opens("a.rows");
        streams.waits(asked, 7, 0);
        let (heard, how) = streams.ends(asked, Reply::Ended);
        assert_eq!(heard, Heard::For(7, "a.rows".into()));
        assert!(is_end(how));
        assert!(!streams.closes(asked));
        // One that ends before it is asked for more says so to who asks next, once.
        let early = streams.opens("a.rows");
        let (heard, how) = streams.ends(early, Reply::Ended);
        assert!(heard == Heard::Unasked && how.is_none());
        // The first word of it stands.
        let (_, how) = streams.ends(early, Reply::Go);
        assert!(how.is_none());
        assert!(is_end(streams.has_ended(early)));
        assert!(streams.has_ended(early).is_none());
        assert_eq!(streams.ends(early, Reply::Ended).0, Heard::Over);
        // And where nobody asks any more, nobody is told of it.
        let left = streams.opens("a.rows");
        streams.ends(left, Reply::Ended);
        assert!(!streams.closes(left));
    }

    #[test]
    fn those_are_lost_whose_line_was_not_taken() {
        let mut streams = AskedStreams::default();
        for upto in [30, 10, 20] {
            let stream = streams.opens("a.rows");
            streams.waits(stream, upto, upto);
        }
        let idle = streams.opens("a.rows");
        assert_eq!(streams.lost(|upto| upto > 10), [(1, 30), (3, 20)]);
        assert!(streams.is_waited_for());
        streams.was_told(2, 40);
        assert_eq!(streams.lost(|upto| upto > 30), [(2, 10)]);
        assert!(streams.lost(|_| true).is_empty());
        assert_eq!(streams.fact(idle), Some("a.rows"));
        streams.clear();
        assert_eq!(streams.fact(idle), None);
    }
}
