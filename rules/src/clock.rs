//! The events of the clock, `clock.tick` and `clock.at` (RFC 0019, "Events and rules"),
//! reckoned by the times that the host tells.

use cotl_core::{Duration, Time, Value, Zone};

use crate::Now;

const SECOND: i64 = Duration::SECOND;
const DAY: i64 = 24 * 3600;

/// When an event of the clock comes next.
#[derive(Debug)]
pub(crate) enum Clock {
    /// `clock.tick`: each time so many microseconds have passed.
    Tick { every: i64, next: i64 },
    /// `clock.at`: at a time of each day, by the clocks of the zone.
    At {
        /// The seconds from midnight.
        of_day: i64,
        /// The moment, and how far ahead of UTC the zone was when it was worked out:
        /// where that is another by now, the moment is another as well.
        next: Time,
        ahead: i32,
        /// The last time of the wall that was looked at, from which the next moment
        /// is worked out.
        seen: Time,
    },
}

impl Clock {
    /// The clock of an event that a rule names, or what is wrong with what it asks the
    /// event for. `None` for an event that is none of the clock's.
    pub(crate) fn of(
        event: &str,
        asked: Option<&Value>,
        now: Now,
        zone: &dyn Zone,
    ) -> Option<Result<Self, &'static str>> {
        Some(match (event, asked) {
            ("clock.tick", Some(Value::Duration(every))) if every.0 > 0 => Ok(Self::Tick {
                every: every.0,
                next: now.passed.0.saturating_add(every.0),
            }),
            ("clock.tick", _) => {
                Err("`clock.tick` is asked for a duration of more than nothing, as `clock.tick 5m`")
            }
            ("clock.at", Some(Value::Text(text))) if time_of_day(text.as_str()).is_some() => {
                let of_day = time_of_day(text.as_str()).unwrap_or_default();
                Ok(Self::At {
                    of_day,
                    next: next_at(of_day, now.wall, zone),
                    ahead: zone.ahead(now.wall),
                    seen: now.wall,
                })
            }
            ("clock.at", _) => {
                Err("`clock.at` is asked for a time of day, as `clock.at \"08:30\"`")
            }
            _ => return None,
        })
    }

    /// Whether the two are asked for the same, so that one event stands for both.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Tick { every, .. }, Self::Tick { every: of, .. }) => every == of,
            (Self::At { of_day, .. }, Self::At { of_day: of, .. }) => of_day == of,
            _ => false,
        }
    }

    /// The time that has passed when the event comes next, as far as it is known now.
    pub(crate) fn due(&self, now: Now) -> i64 {
        match self {
            Self::Tick { next, .. } => *next,
            Self::At { next, .. } => {
                let left = next.micros().saturating_sub(now.wall.micros()).max(0);
                now.passed.0.saturating_add(left)
            }
        }
    }

    /// Whether the event came until now. However often its time passed since the last
    /// look, it comes once.
    pub(crate) fn came(&mut self, now: Now, zone: &dyn Zone) -> bool {
        match self {
            Self::Tick { every, next } => {
                let late = now.passed.0.saturating_sub(*next);
                if late < 0 {
                    return false;
                }
                let steps = late / *every + 1;
                *next = next.saturating_add(every.saturating_mul(steps));
                true
            }
            Self::At {
                of_day,
                next,
                ahead,
                seen,
            } => {
                let is = zone.ahead(now.wall);
                if is != *ahead {
                    // The clocks of the zone were put forward or back, or the host is
                    // in another zone.
                    (*ahead, *next) = (is, next_at(*of_day, *seen, zone));
                }
                let came = *next <= now.wall;
                if came {
                    *next = next_at(*of_day, now.wall, zone);
                }
                *seen = now.wall;
                came
            }
        }
    }
}

/// The seconds from midnight of a time of day as `clock.at` takes it: two digits, a
/// colon and two digits.
fn time_of_day(text: &str) -> Option<i64> {
    let two = |digits: &str, most: i64| {
        let is_two = digits.len() == 2 && digits.bytes().all(|byte| byte.is_ascii_digit());
        let number = digits.parse::<i64>().ok().filter(|_| is_two)?;
        (number <= most).then_some(number)
    };
    let (hour, minute) = text.split_once(':')?;
    Some(two(hour, 23)? * 3600 + two(minute, 59)? * 60)
}

/// The first moment after `after` at which the clocks of the zone show this time of a
/// day. On a day whose clocks pass over it, that is the moment at which they would have
/// shown it had they not been put forward; and on one that has it twice, the first.
fn next_at(of_day: i64, after: Time, zone: &dyn Zone) -> Time {
    let after = after.micros().div_euclid(SECOND);
    let moment = |seconds: i64| {
        let micros = seconds.saturating_mul(SECOND);
        Time::at(micros.clamp(Time::FIRST.micros(), Time::LAST.micros())).unwrap_or(Time::FIRST)
    };
    let ahead = |seconds: i64| i64::from(zone.ahead(moment(seconds)));
    let today = (after + ahead(after)).div_euclid(DAY);
    // Today, tomorrow, and the days after where a zone has none of the two.
    for day in today..=today + 3 {
        let shown = day * DAY + of_day;
        // Before and after the clocks of that day were put forward or back.
        let before = shown - ahead(shown - ahead(shown) - DAY);
        let behind = shown - ahead(shown - ahead(shown) + DAY);
        let shows = |at: &i64| at + ahead(*at) == shown;
        let first = before.min(behind);
        let last = before.max(behind);
        let at = [first, last].into_iter().find(shows).unwrap_or(before);
        if at > after {
            return moment(at);
        }
    }
    moment(after + DAY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cotl_core::Ahead;

    /// A zone whose clocks are put forward by an hour at one moment and back at another.
    struct Summer {
        from: i64,
        to: i64,
    }

    impl Zone for Summer {
        fn ahead(&self, at: Time) -> i32 {
            let summer = (self.from..self.to).contains(&(at.micros() / SECOND));
            if summer { 7200 } else { 3600 }
        }
    }

    /// 2026 in Berlin: the clocks go forward on 29 March and back on 25 October, both
    /// at 01:00 UTC.
    const BERLIN: Summer = Summer {
        from: 1_774_746_000,
        to: 1_792_890_000,
    };

    fn moment(seconds: i64) -> Time {
        Time::at(seconds * SECOND).expect("a moment")
    }

    fn next(of_day: &str, after: i64, zone: &dyn Zone) -> i64 {
        let of_day = time_of_day(of_day).expect("a time of day");
        next_at(of_day, moment(after), zone).micros() / SECOND
    }

    #[test]
    fn a_time_of_day_is_two_digits_a_colon_and_two_digits() {
        for (text, seconds) in [("00:00", 0), ("08:30", 30_600), ("23:59", 86_340)] {
            assert_eq!(time_of_day(text), Some(seconds), "{text}");
        }
        for text in [
            "",
            "8:30",
            "24:00",
            "08:60",
            "08:3",
            "+8:30",
            "08.30",
            "08:30:00",
            "０８:30",
        ] {
            assert_eq!(time_of_day(text), None, "{text}");
        }
    }

    #[test]
    fn the_next_time_of_a_day_is_after_the_moment_and_not_at_it() {
        let noon = 43_200;
        assert_eq!(next("12:00", 0, &Ahead(0)), noon);
        assert_eq!(next("12:00", noon - 1, &Ahead(0)), noon);
        assert_eq!(next("12:00", noon, &Ahead(0)), noon + DAY);
        // The day is that of the zone: at 20:00 UTC it is the next one in Shanghai.
        assert_eq!(next("08:30", 72_000, &Ahead(8 * 3600)), DAY + 1800);
        assert_eq!(next("23:00", 0, &Ahead(-5 * 3600)), 4 * 3600);
    }

    #[test]
    fn a_day_whose_clocks_change_has_each_time_once() {
        let shown = |at: i64| at + i64::from(BERLIN.ahead(moment(at)));
        // 02:30 is passed over on 29 March: 03:30 is what the clocks show by then.
        let day = 1_774_738_800; // 00:00 there
        let at = next("02:30", day, &BERLIN);
        assert_eq!(at - day, 9000);
        assert_eq!(shown(at).rem_euclid(DAY), 12_600);
        assert_eq!(shown(next("02:30", at, &BERLIN)).rem_euclid(DAY), 9000);
        assert_eq!(next("02:30", at, &BERLIN) - at, 23 * 3600);
        // 02:30 comes twice on 25 October, and the first counts.
        let day = 1_792_879_200;
        let at = next("02:30", day, &BERLIN);
        assert_eq!(at - day, 9000);
        assert_eq!(next("02:30", at, &BERLIN) - at, 25 * 3600);
        // A time that is no part of the change is a day of 23 and of 25 hours on.
        assert_eq!(
            next("12:00", 1_774_738_800 - 43_200, &BERLIN) - (1_774_738_800 - 43_200),
            23 * 3600
        );
    }

    #[test]
    fn a_clock_whose_time_passed_often_comes_once() {
        let now = |seconds: i64| Now {
            passed: Duration(seconds * SECOND),
            wall: moment(seconds),
        };
        let asked = Value::Duration(Duration(10 * SECOND));
        let tick = Clock::of("clock.tick", Some(&asked), now(5), &Ahead(0));
        let mut tick = tick.expect("a clock").expect("a duration");
        assert_eq!(tick.due(now(5)), 15 * SECOND);
        assert!(!tick.came(now(14), &Ahead(0)));
        assert!(tick.came(now(57), &Ahead(0)));
        assert!(!tick.came(now(64), &Ahead(0)));
        assert_eq!(tick.due(now(64)), 65 * SECOND);

        let asked = Value::text("00:01");
        let at = Clock::of("clock.at", Some(&asked), now(0), &Ahead(0));
        let mut at = at.expect("a clock").expect("a time of day");
        assert!(!at.came(now(59), &Ahead(0)));
        assert!(at.came(now(5 * DAY), &Ahead(0)));
        assert!(!at.came(now(5 * DAY + 59), &Ahead(0)));
        assert!(at.came(now(5 * DAY + 60), &Ahead(0)));
        // The host has gone to a zone an hour ahead: there it is 00:01 an hour before.
        assert!(!at.came(now(6 * DAY - 3600), &Ahead(3600)));
        assert!(at.came(now(6 * DAY - 3540), &Ahead(3600)));
    }
}
