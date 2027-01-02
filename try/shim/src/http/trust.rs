//! Which certificates of the keychains of macOS are roots, by what their settings say.
//!
//! The system has three lists: what the person has set, what an administrator has, and what it
//! has of itself. `SecTrustSettings.h` says what an entry means, and the source of `trustd`
//! how the lists are taken together. Where the two leave something open, or where an entry
//! holds for a part of the connections alone, the certificate is no root here.

/// One entry of the settings of a certificate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Setting {
    /// Whether it is about the server of a connection, and not about mail or the signature of
    /// a program alone. One that names no use is about all.
    pub(crate) is_of_servers: bool,
    /// Whether it holds for one host, one program or one use of the key alone, or has a bound
    /// that is not known here.
    pub(crate) is_bounded: bool,
    pub(crate) says: Says,
}

/// `SecTrustSettingsResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Says {
    /// A certificate that has signed itself is a root.
    Root,
    /// One that another has signed is taken as if it were a root.
    AsRoot,
    /// It is not trusted, whoever has signed it.
    Never,
    /// Neither of them. It is trusted where the one that has signed it is.
    Nothing,
}

impl Says {
    /// What the number of an entry says. An entry without one says that it is a root. One that
    /// cannot be read, or that means nothing, may have been meant as a refusal.
    pub(crate) const fn of(number: Option<Result<i64, ()>>) -> Self {
        match number {
            None | Some(Ok(1)) => Self::Root,
            Some(Ok(2)) => Self::AsRoot,
            Some(Ok(4)) => Self::Nothing,
            Some(Ok(_) | Err(())) => Self::Never,
        }
    }
}

/// What is known of a certificate of the person's list and of the administrator's.
#[derive(Debug, Default)]
pub(crate) struct Known {
    /// Whether it names itself as the one that has signed it.
    pub(crate) has_signed_itself: bool,
    /// Its settings in the list of the administrator, where it stands there.
    pub(crate) by_admin: Option<Vec<Setting>>,
    /// Those in the list of the person.
    pub(crate) by_person: Option<Vec<Setting>>,
    /// Whether the system has it among its own. It is trusted then, where nobody says no.
    pub(crate) is_of_system: bool,
}

impl Known {
    /// Whether it is a root for the server of a connection.
    pub(crate) fn is_root(&self) -> bool {
        let lists = [&self.by_admin, &self.by_person];
        // The system asks the list of the administrator first, and the other only where the
        // certificate is not in that one. A refusal counts in both.
        let mut said = lists.into_iter().flatten().map(|list| self.said(list));
        let first = said.next().unwrap_or(Says::Nothing);
        if first == Says::Never || said.any(|said| said == Says::Never) {
            return false;
        }
        self.is_of_system || matches!(first, Says::Root | Says::AsRoot)
    }

    /// What a list says of it.
    fn said(&self, list: &[Setting]) -> Says {
        let of_servers = || list.iter().filter(|setting| setting.is_of_servers);
        if of_servers().any(|setting| setting.says == Says::Never) {
            return Says::Never;
        }
        let said = match of_servers().find(|setting| !setting.is_bounded) {
            Some(setting) => setting.says,
            // An empty list is a word of its own: it is a root for everything.
            None if list.is_empty() => Says::Root,
            None => Says::Nothing,
        };
        match (said, self.has_signed_itself) {
            (Says::Root, true) | (Says::AsRoot, false) => said,
            // Each of the two words is for one kind alone.
            _ => Says::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Setting = Setting {
        is_of_servers: true,
        is_bounded: false,
        says: Says::Root,
    };

    fn said(says: Says) -> Setting {
        Setting { says, ..ALL }
    }

    const MAIL: Setting = Setting {
        is_of_servers: false,
        ..ALL
    };
    const ONE_HOST: Setting = Setting {
        is_bounded: true,
        ..ALL
    };

    fn is_root(has_signed_itself: bool, list: &[Setting]) -> bool {
        let of_admin = Known {
            has_signed_itself,
            by_admin: Some(list.to_vec()),
            ..Known::default()
        };
        let of_person = Known {
            has_signed_itself,
            by_person: Some(list.to_vec()),
            ..Known::default()
        };
        assert_eq!(of_admin.is_root(), of_person.is_root(), "{list:?}");
        of_admin.is_root()
    }

    #[test]
    fn the_settings_of_a_certificate_say_whether_it_is_a_root() {
        let never = said(Says::Never);
        let nothing = said(Says::Nothing);
        let never_for_mail = Setting {
            says: Says::Never,
            ..MAIL
        };
        let never_for_one = Setting {
            says: Says::Never,
            ..ONE_HOST
        };
        for (list, is) in [
            (&[][..], true),
            (&[ALL], true),
            (&[MAIL], false),
            (&[MAIL, MAIL], false),
            (&[MAIL, ALL], true),
            (&[nothing], false),
            // The first entry that holds decides, as in the system.
            (&[nothing, ALL], false),
            (&[ALL, nothing], true),
            (&[never], false),
            (&[ALL, never], false),
            (&[never_for_mail], false),
            (&[never_for_mail, ALL], true),
            // What holds for one host gives nothing, and refuses all.
            (&[ONE_HOST], false),
            (&[ONE_HOST, ALL], true),
            (&[ALL, never_for_one], false),
        ] {
            assert_eq!(is_root(true, list), is, "{list:?}");
        }
    }

    #[test]
    fn each_word_is_for_one_kind_of_certificate() {
        let as_root = said(Says::AsRoot);
        assert!(is_root(false, &[as_root]));
        assert!(!is_root(true, &[as_root]));
        assert!(!is_root(false, &[ALL]));
        // An empty list says `Root`.
        assert!(!is_root(false, &[]));
    }

    #[test]
    fn the_lists_are_taken_together() {
        let of = |by_admin: Option<&[Setting]>, by_person: Option<&[Setting]>, is_of_system| {
            let known = Known {
                has_signed_itself: true,
                by_admin: by_admin.map(<[_]>::to_vec),
                by_person: by_person.map(<[_]>::to_vec),
                is_of_system,
            };
            known.is_root()
        };
        let never = said(Says::Never);
        assert!(!of(None, None, false));
        assert!(of(None, None, true));
        // One of the system stays one where the others say nothing of servers.
        assert!(of(Some(&[MAIL]), None, true));
        assert!(of(None, Some(&[said(Says::Nothing)]), true));
        assert!(!of(Some(&[never]), None, true));
        assert!(!of(None, Some(&[never]), true));
        assert!(!of(Some(&[ALL]), Some(&[never]), true));
        // The administrator's list goes before the person's.
        assert!(of(Some(&[ALL]), Some(&[MAIL]), false));
        assert!(!of(Some(&[MAIL]), Some(&[ALL]), false));
        assert!(!of(Some(&[never]), Some(&[ALL]), false));
    }

    #[test]
    fn a_number_that_says_nothing_known_is_a_refusal() {
        assert_eq!(Says::of(None), Says::Root);
        let of = |number| Says::of(Some(Ok(number)));
        assert_eq!([1, 2, 3, 4].map(of), {
            [Says::Root, Says::AsRoot, Says::Never, Says::Nothing]
        });
        assert_eq!([0, 5, -1].map(of), [Says::Never; 3]);
        assert_eq!(Says::of(Some(Err(()))), Says::Never);
    }
}
