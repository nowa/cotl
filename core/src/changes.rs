//! What differs between the lists of two files, for a program that has the language
//! built in (RFC 0017, "A list that was approved"). `cotl effects --since` compares by
//! the same rules, which stand in [`compared`].

mod classes;
pub mod compared;

use compared::{At, Fails, From, Given, List, Part, Told, Use, Words};

use crate::sources::{Listed, ListedUse, Source, SourceKind};
use crate::value::Value;

/// How something in one of two lists stands to the other one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Since {
    /// Only the earlier list has it.
    Gone,
    /// Only the later one has it.
    Added,
    /// Both have it, and it takes a fact or an answer from another use.
    Other,
}

impl Since {
    /// The word for it in the lines of `cotl effects --since --json`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gone => "gone",
            Self::Added => "added",
            Self::Other => "other",
        }
    }
}

/// What differs between two lists: [`changes`].
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct Changes<'a> {
    /// The uses that differ, by action and rule in the order of the later file: of each
    /// first those that are gone.
    pub uses: Vec<ChangedUse<'a>>,
    /// What decides no longer, or decides now, whether an action or a rule fails, in the
    /// same order.
    pub fails: Vec<ChangedFails<'a>>,
    /// How many uses are the same.
    pub same: usize,
}

impl Changes<'_> {
    /// Whether the two lists are the same: neither a use nor what makes an action or a
    /// rule fail is another. The texts may still differ, in a condition, a number or the
    /// order of the steps, which no list says.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.uses.is_empty() && self.fails.is_empty()
    }
}

/// A use that differs.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ChangedUse<'a> {
    /// How it stands to the other list.
    pub since: Since,
    /// The use, with all that it comes from: that of the earlier list where it is gone,
    /// and that of the later one otherwise.
    pub listed: &'a ListedUse,
    /// Of a use with other answers, those of its sources in which such an answer stands.
    /// Empty for one that is gone or added: there the use itself says all.
    pub others: Vec<OtherSources<'a>>,
}

/// The sources of an argument, or of a use itself, of which one is another.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct OtherSources<'a> {
    /// The argument, and nothing where they are of the use itself.
    pub argument: Option<&'a str>,
    /// Whether they decide about it, as a list writes behind `by`. Otherwise its value
    /// is computed `from` them.
    pub decides: bool,
    /// All of them, also those that are the same.
    pub sources: &'a [Source],
}

/// The sources of what makes an action or a rule fail that only one of the lists has.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct ChangedFails<'a> {
    /// [`Since::Gone`] or [`Since::Added`].
    pub since: Since,
    /// The action or the rule, as the list has it that names these sources.
    pub listed: &'a Listed,
    /// The sources that only this list has. The answer of a use that differs itself is
    /// left out.
    pub sources: Vec<&'a Source>,
}

/// What differs between the lists of two files, as [`Loaded::listed`] gives them: the
/// earlier one is `before`, as a file that a user has approved, and the later one `now`.
///
/// Neither the file, the line nor the column of anything is compared, so a comment that
/// is added changes nothing. An answer is the same where the use that gives it is, with
/// everything that this one comes from. Nothing is taken for less than it was: a use of
/// which any part is another is one that is gone and one that is added.
///
/// Two files with one list may differ in what no list says. So compare the texts too,
/// and those of the files that they use. A file that is used is known by the name that
/// [`Files`] gave it: give it the same one for both.
///
/// [`Loaded::listed`]: crate::Loaded::listed
/// [`Files`]: crate::Files
#[must_use]
pub fn changes<'a>(before: &'a [Listed], now: &'a [Listed]) -> Changes<'a> {
    let mut words = Words::default();
    let [kept, new] = [before, now].map(|all| Side::of(all, &mut words));
    let differs = compared::compare(&kept.list, &new.list);
    let mut changes = Changes {
        uses: Vec::new(),
        fails: Vec::new(),
        same: differs.same,
    };
    let side = |since| if since == Since::Gone { &kept } else { &new };
    for part in differs.parts {
        match part {
            Part::Use { since, at, others } => {
                let listed = side(since).uses[at];
                let is_other = |of: &OtherSources<'_>| {
                    let way = of.way(&mut words);
                    others.binary_search(&way).is_ok()
                };
                changes.uses.push(ChangedUse {
                    since,
                    listed,
                    others: ways(listed).filter(is_other).collect(),
                });
            }
            Part::Fails { since, at, sources } => {
                let listed = side(since).fails[at];
                changes.fails.push(ChangedFails {
                    since,
                    listed,
                    sources: sources.into_iter().map(|at| &listed.fails[at]).collect(),
                });
            }
        }
    }
    changes
}

/// The sources of the arguments and those of the use itself, in the order in which a list
/// writes them.
fn ways(listed: &ListedUse) -> impl Iterator<Item = OtherSources<'_>> {
    let of = |argument, decides, sources| OtherSources {
        argument,
        decides,
        sources,
    };
    let args = listed.args.iter().flat_map(move |arg| {
        let name = Some(arg.name.as_str());
        [of(name, false, &*arg.from), of(name, true, &*arg.by)]
    });
    args.chain([of(None, true, &*listed.by)])
}

impl OtherSources<'_> {
    fn way(&self, words: &mut Words) -> compared::Word {
        let word = if self.decides { "by" } else { "from" };
        words.way(self.argument.unwrap_or(""), word)
    }
}

/// One of the lists, as it is compared, with what each number in it stands for.
struct Side<'a> {
    list: List,
    uses: Vec<&'a ListedUse>,
    fails: Vec<&'a Listed>,
}

impl<'a> Side<'a> {
    fn of(all: &'a [Listed], words: &mut Words) -> Self {
        let mut side = Self {
            list: List::default(),
            uses: Vec::new(),
            fails: Vec::new(),
        };
        // An action without a use is in no list, and what makes it fail is not either.
        for of in all.iter().filter(|of| !of.uses.is_empty()) {
            for listed in &of.uses {
                side.list.uses.push(one_use(of, listed, words));
                side.uses.push(listed);
            }
            if !of.fails.is_empty() {
                let way = words.way("", "");
                let sources = of.fails.iter().map(|one| given(of, one, way, words));
                let sources = sources.collect();
                side.list.fails.push(Fails {
                    within: words.within(&of.within),
                    sources,
                });
                side.fails.push(of);
            }
        }
        side
    }
}

fn one_use(of: &Listed, listed: &ListedUse, words: &mut Words) -> Use {
    let effect = &listed.effect;
    let mut sources = Vec::new();
    for all in ways(listed) {
        let way = all.way(words);
        sources.extend(all.sources.iter().map(|one| given(of, one, way, words)));
    }
    let within = Value::text(&*of.within);
    let said = effect.as_value();
    let said = said.iter().map(|(name, value)| (name.as_str(), value));
    Use {
        within: words.within(&of.within),
        said: words.said(said.chain([("in", &within)])),
        stands: words.stands(
            &of.within,
            At {
                file: &effect.file,
                line: i64::from(effect.line),
                nth: i64::from(listed.at),
            },
        ),
        sources,
    }
}

fn given(of: &Listed, source: &Source, way: compared::Word, words: &mut Words) -> Given {
    let place = source.place.as_ref();
    let from = match (source.kind, place) {
        // A kept value of the file itself is one, whatever the file is called.
        (SourceKind::Kept, Some(place)) if place.file == of.file => From::File(""),
        (SourceKind::Kept, Some(place)) => From::File(&place.file),
        (_, Some(place)) => From::Use(At {
            file: &place.file,
            line: i64::from(place.line),
            nth: i64::from(place.at),
        }),
        (_, None) => From::Caller,
    };
    let told = Told {
        kind: source.kind.as_str(),
        name: match source.kind {
            SourceKind::Any => "",
            _ => &source.name,
        },
        fields: source.fields.clone(),
        said: &source.said,
        from,
    };
    words.given(way, &of.within, &told)
}
