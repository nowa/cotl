//! Which types of the interface go to another thread, held when the tests are compiled: a
//! host reads its packs once and has them in each thread, and has a file with its values and
//! its runs in the thread that made them.

use cotl_core::{
    About, ActionHead, Changes, Effect, Event, Failure, Finding, Host, Listed, Loaded, Misfit,
    Nearest, Origin, Pack, Place, Run, Schema, Source, StopWord, Time, UnfitHead, Value,
};
use cotl_rules::{Rules, State};

/// Compiles for a type that goes to another thread and is read in several.
const fn goes<T: Send + Sync>() {}

const _: () = {
    goes::<Host>();
    goes::<Pack>();
    goes::<Place>();
    goes::<Finding>();
    goes::<StopWord>();
    goes::<Schema>();
    goes::<Event>();
    goes::<ActionHead>();
    goes::<UnfitHead>();
    goes::<About>();
    goes::<Misfit>();
    goes::<Origin>();
    goes::<Source>();
    goes::<Time>();
    goes::<Nearest>();
};

/// Compiles for a type that stays in its thread alone: for one that is `Send` the two
/// functions `of` are the same good, and the compiler cannot choose.
trait Stays<A> {
    fn of() {}
}
impl<T: ?Sized> Stays<()> for T {}
struct IsSend;
impl<T: ?Sized + Send> Stays<IsSend> for T {}

#[test]
fn what_a_run_holds_stays_in_its_thread() {
    <Value as Stays<_>>::of();
    <Failure as Stays<_>>::of();
    <Loaded as Stays<_>>::of();
    <Effect as Stays<_>>::of();
    <Listed as Stays<_>>::of();
    <Changes<'static> as Stays<_>>::of();
    <Run as Stays<_>>::of();
    <Rules as Stays<_>>::of();
    <State as Stays<_>>::of();
}

#[test]
fn a_host_is_used_in_another_thread() {
    let place = r#"{"place": "desk", "level": 3, "packs": []}"#;
    let host = Host::new(Place::from_json(place).expect("the place"), Vec::new());
    let host = std::sync::Arc::new(host.expect("the host"));
    let other = std::sync::Arc::clone(&host);
    let found = std::thread::spawn(move || cotl_core::check("let a = b", &other));
    let found = found.join().expect("the thread");
    assert_eq!(found, cotl_core::check("let a = b", &host));
}
