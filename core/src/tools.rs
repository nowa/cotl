//! What the tools of cotl take beside the interface of the crate: the command `cotl`, its
//! language server, the playground of its site and its tests.
//!
//! **Nothing here is promised.** A name in this module may change or go with any version,
//! so a host does not build on it, or asks for one version exactly. Where a host needs one
//! of them, it can move to the root of the crate, which adds a name there and takes none
//! away.
//!
//! The one bound is within cotl itself: from 0.2.0 on, `cotl-rules` and `cotl-std` ask for
//! a compatible version of this crate and not for the same one, so what these two take from
//! here stays as it is while the version begins with `0.2`.

use crate::about::Spot;
use crate::fits;
use crate::host::Mounted;
use crate::reference::UsedBy;
use crate::{
    Act, Effect, Entry, Event, Failure, FailureCode, Fallible, Files, Finding, Host, ListedUse,
    Loaded, Needs, Origin, Pack, Place, Record, Reply, RuleHead, Run, Schema, Shape, Source,
    SourcePlace, Text, Tried, Value, Zone, examples, loaded, rules, token, uses,
};

pub use crate::assumed::{Assumed, failing, given_failure, given_name, name_and_value, read_given};
pub use crate::changes::compared;
pub use crate::effects::LIST_WRITTEN;
pub use crate::examples::Noting;
pub use crate::failure::{NOT_ASKED, Work};
pub use crate::finding::Fixed;
pub use crate::functions::{
    FUNCTIONS, Function, PI, Param, Takes, function_named, functions_near, whole_number,
};
pub use crate::gathered::Gathered;
pub use crate::host::nearest_line;
pub use crate::layout::laid_out_checked;
pub use crate::marks::{GivenAt, Item, Mark, Marks, MarksError, What, marks, marks_checked};
pub use crate::missing::{MissingParts, missing_parts};
pub use crate::pattern::{Pattern, PatternError};
pub use crate::public::{PublicKind, PublicName, PublicParam};
pub use crate::rules::MODE_WITHOUT_NUMBER;
pub use crate::said::said_checked;
pub use crate::sha256::{HmacSha256, Sha256, sha256};
pub use crate::shell::{ShellCode, shell_code};
pub use crate::sources::{Way, leave_out};

/// The functions of the language, as a table and as the functions of this crate.
pub mod functions {
    pub use crate::functions::*;
}

/// What the operators of the language do.
pub mod ops {
    pub use crate::ops::*;
}

/// The name of the event that set off a run of a rule, and the event, as long as the run
/// holds them.
pub fn event_of(run: &Run) -> Option<(&crate::Text, &Record)> {
    run.event()
}

/// Where a value ends that stands in braces inside a text of a host's own, as a
/// placeholder `{VALUE}` of a host's file of settings does: the byte of the `}` that
/// closes it, for a text that begins directly after the `{`. The language finds it
/// as it finds the end of a value in `f"{VALUE}"`: a brace of a record inside the
/// value is counted, and one inside a text in quotes or after `#` is none. Nothing
/// where no `}` closes it. The text is read up to that byte and no further, so a
/// host that reads many placeholders of one text reads the text once.
///
/// What stands before the `}` is not said to be a value: [`crate::read_text`] and
/// [`crate::check()`] say that of it.
pub fn closing_brace(text: &str) -> Option<usize> {
    token::closes(text)
}

/// Writes bytes as the text in base64 that stands for them in JSON, with `=`, `+` and `/`,
/// after what `out` holds.
pub fn write_base64(bytes: &[u8], out: &mut String) {
    functions::write_base64(bytes, false, out);
}

/// The bytes that such a text says, and nothing where it says none.
#[must_use]
pub fn read_base64(text: &str) -> Option<Vec<u8>> {
    functions::read_base64(text, false).ok()
}

/// A value that came as JSON, as [`Schema::read_wire`] reads it, with pieces of bytes that
/// followed its line: where the schema says that something is bytes, `{"$at": N}` is the piece
/// N, counted from 0. A text in base64 is taken there as well.
///
/// # Errors
///
/// Those of [`Schema::read_wire`], and `bad_input` for a piece that is not there.
pub fn read_wire_with(schema: &Schema, value: Value, pieces: &[Value]) -> Fallible<Value> {
    schema.read_wire_with(value, pieces)
}

/// Holds a value that came from another program to what the pack says of it. `words` say what
/// the value is, as "what `http.rows` gives".
///
/// # Errors
///
/// `bad_input` where the value is not of the type.
pub fn held_to(schema: &Schema, value: &Value, words: &str) -> Fallible<()> {
    let what = Spot::Said { words, name: words };
    match fits::refuses(schema, value, &what) {
        Some(misfit) => Err(Failure::new(FailureCode::BadInput, misfit.message)),
        None => Ok(()),
    }
}

/// The arguments of a fact, which a host is given in the order of the parameters, as a record
/// by the names of these. One that is `none`, as each that the use leaves out, is not in it.
pub fn by_name(params: &Schema, args: &[Value]) -> Record {
    let mut with = Record::default();
    for ((name, _), value) in params.properties.iter().zip(args) {
        if !matches!(value, Value::None) {
            with.set(Text::from(&**name), value.clone());
        }
    }
    with
}

/// The same for the fields of an event, as [`Event::read_wire`] reads them.
///
/// # Errors
///
/// As [`read_wire_with`].
pub fn event_with(event: &Event, fields: Record, pieces: &[Value]) -> Fallible<Record> {
    event.read_wire_with(fields, pieces)
}

/// The value as it goes as JSON with its bytes behind the line: as [`Schema::to_wire`] has it,
/// but for the bytes that the schema says to be some. These are put behind the other `pieces`,
/// and `{"$at": N}` stands for each.
pub fn to_wire_with(schema: &Schema, value: &Value, pieces: &mut Vec<Value>) -> Value {
    schema.to_wire_with(value, pieces)
}

/// The same for an answer to an event, as [`Event::answer_to_wire`] has it.
pub fn answer_with(event: &Event, answer: &Record, pieces: &mut Vec<Value>) -> Record {
    event.answer_to_wire_with(answer, pieces)
}

/// Whether two values are the same: of one kind, and equal, with the fields of each record in
/// one order. An `int` and a `num` of the same size are equal to `==`, and are not the same
/// here. What the two hold in one place is not looked at, so a value that was changed in one
/// field is compared in the time that goes through that part.
pub fn same(one: &Value, other: &Value) -> bool {
    crate::check::same(one, other)
}

/// Writes a value after what `out` holds, to the bytes that [`crate::Sent::write`] writes of
/// what [`crate::Sent::of`] makes of it. No text of the value is copied between. Whether it
/// holds bytes, which no version before 0.2 reads.
pub fn write_sent(value: &Value, out: &mut Vec<u8>) -> bool {
    crate::Sent::write_of(value, out)
}

/// Says how long a run is to wait in all that was made again by [`crate::Loaded::resume`],
/// for the text of [`crate::Run::save`].
pub fn is_to_wait(run: &mut crate::Run, time: crate::Duration) {
    run.is_to_wait(time);
}

/// What a value counts as where a place keeps it (RFC 0017, "The language: limits"):
/// the bytes of its JSON on one line, as `json.text` writes it, with a time in UTC.
/// `None` where that is more than `most`: the count ends there, so that a value which
/// holds one list many times over is counted in the time that `most` allows.
pub fn kept_size(value: &Value, most: u64) -> Option<u64> {
    functions::json_bytes(value, most)
}

/// The head of an action that a file gives, in the form of that of a rule: its line,
/// `action NAME`, no event, and nothing that bounds its runs. `cotl-rules` has the runs of
/// both in one list. `None` where the file gives no action of that name.
pub fn action_as_a_rule(loaded: &Loaded, action: &str) -> Option<RuleHead> {
    rules::head_of_action(loaded.main(), action)
}

/// Reads a file as [`crate::load`] does, and takes one whose values are of kinds that are never
/// taken where they are used: `bad_kind` and what `bad_arguments` says of a computed
/// value. Such a use fails while the file runs. It is here for what makes files by chance
/// and runs them, and for nothing that a person runs.
///
/// # Errors
///
/// The findings of a file with any other error.
pub fn load_of_any_kinds(
    name: &str,
    source: &str,
    host: &Host,
    files: &mut dyn Files,
) -> Result<Loaded, Vec<Finding>> {
    let reader = uses::Reader::new(host, Some(files)).of_any_kinds();
    loaded(name, source, reader, host)
}

/// The text with the fixes of several findings put in, and those whose fix was put in, in
/// the order of the text. A finding without a fix is passed over, and so is one whose part
/// a fix before it has changed: it is found again in the text that is given.
pub fn fixed_all<'f>(source: &str, findings: &[&'f Finding]) -> (String, Vec<&'f Finding>) {
    Finding::fixed_all(source, findings)
}

/// The text with the fixes of its errors put in, through as many readings as that takes,
/// and a bound of them. `read` is the check of a text at its place, with the most bytes
/// that a file of that place may have. The fix of a warning is not put in.
pub fn fixed_through(source: &str, read: impl FnMut(&str) -> (Vec<Finding>, u64)) -> Fixed {
    Finding::fixed_through(source, read)
}

/// The line of a finding whose fix a tool put in: with `fixed` where its level stands, as
/// `3:7: fixed raw_escape: …`.
pub fn fixed_line(finding: &Finding) -> String {
    finding.fixed_line()
}

/// The line of JSON of a finding whose fix a tool put in: that of [`Finding::to_json`],
/// with `fixed` as `true` after its other fields.
pub fn to_json_fixed(finding: &Finding, file: &str) -> String {
    finding.to_json_fixed(file)
}

/// The names that a file gives to one that uses it, each with what it takes and gives:
/// what `cotl describe FILE` prints. `source` is the text that was loaded.
pub fn public(loaded: &Loaded, source: &str, host: &Host) -> Vec<PublicName> {
    loaded.public(source, host)
}

/// Why an action that the file gives would not begin with these arguments, by their names:
/// the failure that its run would end with. Nothing where each fits its parameter, and
/// nothing of one that is not among them.
///
/// A host that takes the arguments from a person says it before a run, with how the action is
/// used. No step is done, and no value after a `=` is computed.
pub fn refused(loaded: &Loaded, action: &str, args: &Record) -> Option<Box<Failure>> {
    loaded.refused(action, args)
}

/// The answer that refuses what a run asks of its host, with a failure: what a host gives
/// that goes on with a run only to have it fail. `None` where the run asks nothing.
pub fn refusal(needs: &Needs, with: &Failure) -> Option<(u32, Reply)> {
    needs.refused(with)
}

/// Works out the action or the rule that stands on a line of the file, and does nothing:
/// what `cotl try` shows. `given` is what an example gives an action, as a record: its
/// arguments, the facts, and what each action gives, under their names. `None` where
/// nothing of the two stands on that line, or where [`Assumed::read`] finds something wrong
/// in `given`. `source` is the text that was loaded.
pub fn try_action(
    loaded: &Loaded,
    line: u32,
    given: &Record,
    source: &str,
    host: &Host,
    zone: &dyn Zone,
) -> Option<Tried> {
    loaded.try_action(line, given, source, host, zone)
}

/// Works out the action of the file that has a name, as [`try_action`] works out the one
/// on a line. An action of the file alone, whose name begins with `_`, is one as well.
pub fn try_named(
    loaded: &Loaded,
    name: &str,
    given: &Record,
    host: &Host,
    zone: &dyn Zone,
) -> Option<Tried> {
    loaded.try_named(name, given, host, zone)
}

/// The names of all actions of the file, in the order of the text, with those of the file
/// alone, which [`Loaded::actions`] does not have.
pub fn own_actions(loaded: &Loaded) -> impl Iterator<Item = &str> {
    loaded.own_actions()
}

/// Why the `event_name` in what a trial is given names no event of the rule on that line,
/// in a sentence, or nothing where it is not given or the rule names it.
pub fn no_event_on(loaded: &Loaded, line: u32, given: &Record) -> Option<String> {
    loaded.no_event_on(line, given)
}

/// The event by which a trial sets off the rule on that line: the one that the
/// `event_name` in what it is given names, and the first of the rule where none is given.
pub fn event_on<'l>(loaded: &'l Loaded, line: u32, given: &Record) -> Option<&'l str> {
    loaded.event_on(line, given)
}

/// The value after the `when` of a rule on one line, as the file writes it, or `None` where
/// the rule has none. `source` is the text that was loaded.
pub fn condition_text(loaded: &Loaded, rule: usize, source: &str) -> Option<String> {
    examples::condition_text(loaded, rule, source)
}

/// The entries of one kind that the place mounts, or the one of a name, as
/// [`Host::described_json`] writes them.
pub fn told_json(host: &Host, entry: Entry, name: Option<&str>) -> Vec<String> {
    host.told_json(entry, name)
}

/// What a place has that another has not, each as a few words: a name that it mounts, a
/// higher level, keeping, more uses side by side, a larger limit.
pub fn more_than(host: &Host, other: &Host) -> Vec<String> {
    host.more_than(other)
}

/// Whether the place mounts a fact or an action of this name that is of the run: one that
/// no action of the file reaches which a call with `parallel` uses.
pub fn of_run(host: &Host, name: &str) -> bool {
    host.of_run(name)
}

/// The names of the entries of one kind that the place mounts. One that ends with `.*` stands
/// for a family of facts.
pub fn mounted(host: &Host, entry: Entry) -> Vec<&str> {
    match entry {
        Entry::Fact => host.facts().map(|fact| &*fact.name).collect(),
        Entry::Action => host.actions().map(|action| &*action.name).collect(),
        Entry::Event => host.events().map(|event| &*event.name).collect(),
    }
}

/// What the pack says of the fields of an event, and of what a rule may ask it for, where a
/// rule may.
pub fn heard(event: &Event) -> (&Schema, Option<&Schema>) {
    (&event.fields, event.asked_for.as_ref())
}

/// Whether the place mounts a fact of this name that is a stream: its type is that of each
/// element.
pub fn is_stream(host: &Host, name: &str) -> bool {
    matches!(host.fact(name), Mounted::Here(fact) if fact.stream)
}

/// The failure of a use of an action that never gives, as `run.end`: one whose `gives` is
/// the schema that no value fits. `None` for every other name.
pub fn never_gives(host: &Host, name: &str, args: &Record) -> Option<Box<Failure>> {
    host.never_gives(name, args)
}

/// Whether an action, an event or a stream of this name is of a pack that the place has as a
/// source: the host of the place asks the source for such an action, and for each element of
/// such a stream.
pub fn of_source(host: &Host, name: &str) -> bool {
    host.of_source(name)
}

/// The pack that has an action or a stream of this name, where a program does its actions
/// which the host starts for a run.
pub fn from_program<'h>(host: &'h Host, name: &str) -> Option<&'h Pack> {
    host.pack_of_program(name)
}

/// The place with the pack of a source beside its own: the events and the actions of that
/// pack are mounted, and of its facts those that are streams (RFC 0019, "The place").
#[must_use]
pub fn with_source(place: Place, pack: &Pack) -> Place {
    place.with_source(pack)
}

/// The place without one of its packs, and why: a finding says it where a file uses an action
/// of the pack.
#[must_use]
pub fn without_pack(place: Place, pack: &Pack, why: &str) -> Place {
    place.without_pack(pack, why)
}

/// Every name of a pack: those of its facts, its actions and its events.
fn names_of(pack: &Pack) -> impl Iterator<Item = &str> {
    let facts = pack.facts.iter().map(|fact| fact.name.as_str());
    let actions = pack.actions.iter().map(|action| action.name.as_str());
    let events = pack.events.iter().map(|event| event.name.as_str());
    facts.chain(actions).chain(events)
}

/// Whether a pack has a fact, an action or an event of this name.
#[must_use]
pub fn has_name(pack: &Pack, name: &str) -> bool {
    names_of(pack).any(|one| one == name)
}

/// What a fact of a pack takes, where it takes arguments, and what it gives: of a stream, what
/// each of its elements is. `None` where the pack has no fact of this name.
pub fn fact_of<'p>(pack: &'p Pack, name: &str) -> Option<(Option<&'p Schema>, &'p Schema)> {
    let fact = pack.facts.iter().find(|fact| fact.name == name)?;
    Some((fact.params.as_ref(), &fact.kind))
}

/// The same of a fact that the place of a host mounts.
pub fn fact_in<'h>(host: &'h Host, name: &str) -> Option<(Option<&'h Schema>, &'h Schema)> {
    match host.fact(name) {
        Mounted::Here(fact) => Some((fact.params.as_ref(), &fact.kind)),
        _ => None,
    }
}

/// The first name that two packs have in common.
#[must_use]
pub fn shared_name<'p>(one: &'p Pack, other: &Pack) -> Option<&'p str> {
    names_of(one).find(|name| has_name(other, name))
}

/// Takes a name out of a pack.
pub fn without_name(pack: &mut Pack, name: &str) {
    pack.facts.retain(|fact| fact.name != name);
    pack.actions.retain(|action| action.name != name);
    pack.events.retain(|event| event.name != name);
}

/// The host, which says so much more where a fact of its source is missing: why the pack was
/// taken for that of a source, and what makes the place another. A tool that reads the files
/// of several hosts guesses whose place it is, and says here by what.
#[must_use]
pub fn saying_why_a_source(mut host: Host, why: String) -> Host {
    host.say_why_a_source(why);
    host
}

/// The host whose place keeps nothing: what waits when it ends is ended with it. A tool reads
/// a file at a place that keeps, and says so here where the host of the file has no folder to
/// keep in.
#[must_use]
pub fn keeping_nothing(mut host: Host) -> Host {
    host.keeps_nothing();
    host
}

/// The place with a pack whose program the host starts for a run, beside its own packs: the
/// actions of that pack are mounted, and none of its facts and its events (RFC 0018, "Packs
/// from a program").
#[must_use]
pub fn with_program(place: Place, pack: &Pack) -> Place {
    place.with_program(pack)
}

/// The place with the numbers of `limits` of another: what a host holds a place against that
/// may have any of them, as the place of a command line may (RFC 0018, "The place").
#[must_use]
pub fn with_limits_of(place: Place, other: &Place) -> Place {
    place.with_limits_of(other)
}

/// Ends the run where it has counted so many units of [`Run::units`], as it ends where it
/// finds the word of its host set, [`Run::stop_at`]: a host that does a run again ends it so
/// where [`stopped_at`] said that it was. Each of the numbers ends it once, and they take
/// the place of those that were said before.
pub fn end_at_units(run: &mut Run, units: Vec<u64>) {
    run.end_at_units(units);
}

/// The units that the run had counted each time that it found the word of its host set
/// while it computed.
pub fn stopped_at(run: &Run) -> &[u64] {
    run.stopped_at()
}

/// All that a list of effects says of a use but where it stands, under the names of the
/// fields of `cotl effects --json` and in their order.
#[must_use]
pub fn effect_as_value(effect: &Effect) -> Record {
    effect.as_value()
}

/// A shape as a value: a record with one field, whose name says which of them it is.
#[must_use]
pub fn shape_as_value(shape: &Shape) -> Value {
    shape.as_value()
}

/// Sources as a value, for a program that reads the list. `column` says of a place the
/// column that it has in the text of its file, which the host has at hand.
#[must_use]
pub fn sources_as_value(sources: &[Source], column: &dyn Fn(&SourcePlace) -> u32) -> Value {
    Source::all_as_value(sources, column)
}

/// The failure that `fail VALUE` makes: of a text, or of a record with `code` and `message`.
pub fn failure_of(value: &Value) -> Box<Failure> {
    Failure::from_value(value)
}

/// Asks a host for a use of an action at which its run has stopped already, as
/// [`Needs::Call`] says the use. `None` where the place has no such action.
pub fn asked_again<T>(
    host: &Host,
    (action, args): (&str, &Record),
    (at, deferred): (&Origin, bool),
    ask: impl FnOnce(&Act<'_>) -> T,
) -> Option<T> {
    let Mounted::Here(action) = host.action(action) else {
        return None;
    };
    Some(ask(&Act {
        values: args.values_held(),
        by: UsedBy::Told {
            action: &action.name,
            names: &args.names(),
            at,
        },
        deferred,
    }))
}

/// Which step makes the use of an action, as a number: what has one number is of one step,
/// whose arguments have the same names in the same order, for as long as the file is loaded. A
/// step may have two, one where a row of the engine does it and one where it is done alone.
/// `None` of a use that [`asked_again`] asks for.
pub fn step_of(act: &Act<'_>) -> Option<usize> {
    match act.by {
        // Both lie in what was loaded, and stay where they are.
        UsedBy::Step { call, .. } => Some(std::ptr::from_ref(call).addr()),
        UsedBy::Row { ask, .. } => Some(std::ptr::from_ref(ask).addr()),
        UsedBy::Told { .. } => None,
    }
}

/// The values of the arguments of the use, in the order of [`Act::iter`].
pub fn values_of<'a>(act: &Act<'a>) -> &'a [Value] {
    act.values
}

/// The names of the parameters of a fact, in the order of its pack. `None` where the place
/// mounts no fact of this name.
pub fn params_of_fact(host: &Host, name: &str) -> Option<Vec<Box<str>>> {
    match host.fact(name) {
        Mounted::Here(of) => Some(names_in(of.params.as_ref())),
        _ => None,
    }
}

/// The same of an action. A pack may give a fact and an action one name.
pub fn params_of_action(host: &Host, name: &str) -> Option<Vec<Box<str>>> {
    match host.action(name) {
        Mounted::Here(of) => Some(names_in(Some(&of.params))),
        _ => None,
    }
}

fn names_in(params: Option<&Schema>) -> Vec<Box<str>> {
    let names = params.into_iter().flat_map(Schema::properties);
    names.map(Box::from).collect()
}

/// Whether a pack has a fact or an action of this name: what a host may have a function for.
#[must_use]
pub fn is_used(pack: &Pack, name: &str) -> bool {
    let has_fact = pack.facts.iter().any(|fact| fact.name == name);
    has_fact || pack.actions.iter().any(|action| action.name == name)
}

/// A use with an effect as `cotl effects --json` writes it, as a record. `at` is the column of
/// the use, and `column` says that of a source.
pub fn use_as_record(
    listed: &ListedUse,
    host: &Host,
    at: u32,
    column: &dyn Fn(&SourcePlace) -> u32,
) -> Record {
    let effect = &listed.effect;
    let mut said = Record::default();
    let mut field = |name: &str, value: Value| said.set(name.into(), value);
    field("kind", Value::text("effect"));
    field("file", Value::text(&*effect.file));
    field("line", Value::Int(i64::from(effect.line)));
    field("column", Value::Int(i64::from(at)));
    field("in", Value::text(&*effect.within));
    field("said", Value::text(host.use_of(effect)));
    // How often it is made stands behind what it comes from.
    let of = effect_as_value(effect);
    let is_behind = |name: &str| matches!(name, "deferred" | "times");
    for (name, value) in of.iter().filter(|(name, _)| !is_behind(name.as_str())) {
        field(name.as_str(), value.clone());
    }
    if let Some(sources) = listed.sources(column) {
        field("sources", sources);
    }
    if !listed.by.is_empty() {
        field("by", sources_as_value(&listed.by, column));
    }
    for (name, value) in of.iter().filter(|(name, _)| is_behind(name.as_str())) {
        field(name.as_str(), value.clone());
    }
    said
}
