//! The names of records that the parts of a `match` fit.

use super::records::lacks;
use super::{Finder, Lookup};
use crate::finding::Found;
use crate::host::nearest_within;
use crate::tree::{Case, Match, Name};

impl<'a> Finder<'a> {
    pub(super) fn cases<T>(&mut self, of: &'a Match<T>) {
        for case in of.cases() {
            match case {
                Case::Record(name) => self.names_a_record(name),
                Case::Written(value) => self.value(value),
            }
        }
    }

    fn names_a_record(&mut self, name: &'a Name) {
        let shown = name.text();
        if let Some(record) = self.records.named(name, self.used) {
            if record.elements().is_some() {
                let message = format!(
                    "`{shown}` is a list, and a part names a record that is declared with fields"
                );
                let hint = "`if kind(VALUE) == \"list\"` asks whether a value is one";
                self.report(Found::syntax(name.span(), message).hint(hint));
            } else if record.fields().is_none() {
                let message = format!(
                    "`{shown}` is itself one of several records, and a part names those that are declared with fields"
                );
                let hint = format!("the records of `{shown}`, in its place");
                self.report(Found::syntax(name.span(), message).hint(hint));
            }
            return;
        }
        let [word] = &*name.words else {
            if let Some(found) = lacks(name, self.used, &mut self.near) {
                self.report(found);
            }
            return;
        };
        // Of one whose declaration has an error it was told there.
        if self.declared.contains(&*word.text) {
            return;
        }
        let message = format!("`{shown}` is no record that the file declares");
        let found = Found::syntax(name.span(), message);
        let is_value = !matches!(
            self.lookup(&[&word.text]),
            Lookup::Nothing | Lookup::NotMounted(_)
        );
        let known = self.declared.iter().copied();
        let found = if is_value {
            let hint = format!(
                "a part names a record, or has a value as it is written: `if VALUE == {shown}` holds a value against one that has a name"
            );
            found.hint(hint)
        } else {
            found.nearest(nearest_within(&word.text, known, &mut self.near))
        };
        self.report(found);
    }
}
