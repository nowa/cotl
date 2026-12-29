//! What an example says of the kept values: `example RECORD … keeps RECORD`, each kept value
//! that it names as it must be once the run has ended.

use super::calls::Bad;
use super::{UNITS, failed, not_compared, written};
use crate::Loaded;
use crate::failure::{Failure, Work};
use crate::ops;
use crate::reference::Facts;
use crate::time::Zone;
use crate::value::{Record, Value};

/// The most kept values that one finding names.
const SHOWN: usize = 12;

/// The kept values of the file after a run.
pub(super) struct Kept<'a> {
    pub(super) loaded: &'a Loaded,
    /// What the example gives.
    pub(super) given: &'a Record,
    /// What the run set, each as it then is.
    pub(super) set: &'a [(String, Value)],
}

impl Kept<'_> {
    /// Holds each kept value that the example names to what it says: it must be equal as a
    /// whole. Gives the parts of a finding, one for each that is otherwise, or nothing
    /// where all are as they were to be.
    pub(super) fn held(
        &self,
        wanted: &Record,
        nothing: &mut dyn Facts,
        zone: &dyn Zone,
        work: &mut Work,
    ) -> Result<Vec<String>, Bad> {
        let mut otherwise = Vec::new();
        let mut more = 0;
        for (name, wanted) in wanted.iter() {
            let kept = match self.value(name.as_str(), nothing, zone) {
                Ok(kept) => kept,
                Err(failure) => {
                    let message = format!("the `keep` of `{name}` fails with {}", failed(&failure));
                    return Err(Bad::from(message));
                }
            };
            match ops::equal(&kept, wanted, work) {
                Ok(true) => {}
                Ok(false) if otherwise.len() == SHOWN => more += 1,
                Ok(false) => otherwise.push(format!(
                    "`{name}` is kept as {}, and was to be {}",
                    written(&kept),
                    written(wanted)
                )),
                Err(failure) => return Err(Bad::from(not_compared(&failure))),
            }
        }
        if more > 0 {
            otherwise.push(format!("{more} more are not as they were to be"));
        }
        Ok(otherwise)
    }

    /// A kept value of the file: what the run set, else what the example gives, and else what
    /// its `keep` begins with.
    fn value(
        &self,
        name: &str,
        nothing: &mut dyn Facts,
        zone: &dyn Zone,
    ) -> Result<Value, Box<Failure>> {
        if let Some((_, value)) = self.set.iter().find(|(of, _)| of == name) {
            return Ok(value.clone());
        }
        if let Some(value) = self.given.get_str(name) {
            return Ok(value.clone());
        }
        let row = format!("keep {name}");
        let mut lets = self.loaded.main().lets.iter();
        // The names of the file were held to its kept values, and each has such a row.
        let Some(number) = lets.position(|(of, _)| **of == *row) else {
            return Ok(Value::None);
        };
        let units = Some(self.loaded.units.unwrap_or(UNITS));
        let computed = self.loaded.compute_number(number, units, nothing, zone);
        computed.value
    }
}

/// Where a run gave nothing, and a record after `gives` names a kept value of the file:
/// what says what is kept.
pub(super) fn meant(loaded: &Loaded, gave: &Value, wanted: &Value) -> Option<String> {
    let (Value::None, Value::Record(wanted)) = (gave, wanted) else {
        return None;
    };
    let mut keeps = loaded.main().keeps.iter();
    let named = keeps.find(|keep| wanted.get_str(&keep.name).is_some())?;
    Some(format!(
        "`gives` says what the run gives; for what it leaves in a kept value write `keeps {{{}: VALUE}}`",
        named.name
    ))
}

#[cfg(test)]
mod tests;
