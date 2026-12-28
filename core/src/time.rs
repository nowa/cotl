//! A moment: its fields in the time zone of the host, and its text of RFC 3339
//! (RFC 0017, "The language: values").
//!
//! The language reads no clock and no table of zones. A host hands a moment over as a
//! value, and says how far its clocks stand ahead of UTC at a moment; the days, the
//! months and the years are counted here from that.

use std::rc::Rc;
use std::sync::Arc;

use crate::value::{Duration, Time};

/// The time zone of the host.
pub trait Zone {
    /// The seconds that the clocks of the zone are ahead of UTC at this moment.
    fn ahead(&self, at: Time) -> i32;
}

/// A zone that is held by several is a zone.
impl<Z: Zone + ?Sized> Zone for Rc<Z> {
    fn ahead(&self, at: Time) -> i32 {
        (**self).ahead(at)
    }
}

/// A zone that several threads hold is a zone.
impl<Z: Zone + ?Sized> Zone for Arc<Z> {
    fn ahead(&self, at: Time) -> i32 {
        (**self).ahead(at)
    }
}

/// UTC, and a zone that is always the same time ahead of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ahead(pub i32);

impl Zone for Ahead {
    fn ahead(&self, _: Time) -> i32 {
        self.0
    }
}

impl Time {
    /// The first moment that the language holds: the start of the year 0000 in UTC.
    pub const FIRST: Self = Self(-62_167_219_200 * Duration::SECOND);
    /// The last moment that the language holds: the end of the year 9999 in UTC. The
    /// years between are those that RFC 3339 writes.
    pub const LAST: Self = Self(253_402_300_800 * Duration::SECOND - 1);

    /// A moment so many microseconds from the start of 1970 in UTC, where the language
    /// holds it.
    pub fn at(micros: i64) -> Option<Self> {
        (Self::FIRST.0..=Self::LAST.0)
            .contains(&micros)
            .then_some(Self(micros))
    }

    /// The microseconds from the start of 1970 in UTC.
    pub const fn micros(self) -> i64 {
        self.0
    }
}

/// A moment as a zone's clocks and calendar show it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) year: i64,
    pub(crate) month: i64,
    pub(crate) day: i64,
    pub(crate) hour: i64,
    pub(crate) minute: i64,
    pub(crate) second: i64,
    /// The microseconds past the second.
    pub(crate) micros: i64,
    /// 1 for Monday, and 7 for Sunday.
    pub(crate) weekday: i64,
    /// The seconds that the clocks are ahead of UTC.
    pub(crate) ahead: i64,
}

/// The days from the start of 1970 to a day of the calendar.
fn days_to(year: i64, month: i64, day: i64) -> i64 {
    // The year is counted from March, so that the day that a leap year adds is its last.
    let year = if month <= 2 { year - 1 } else { year };
    let (era, of_era) = (year.div_euclid(400), year.rem_euclid(400));
    let of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// The day of the calendar that is so many days from the start of 1970.
fn day_at(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let (era, of_era) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let from_march = (5 * of_year + 2) / 153;
    let day = of_year - (153 * from_march + 2) / 5 + 1;
    let month = if from_march < 10 {
        from_march + 3
    } else {
        from_march - 9
    };
    let year = year_of_era + era * 400;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

fn days_of(year: i64, month: i64) -> i64 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// A moment as the clocks that are so far ahead of UTC show it.
fn shown_ahead(time: Time, ahead: i64) -> Shown {
    // A time lies within the years 0000 to 9999, far inside 64 bits, and a zone adds
    // 2^31 seconds at most: the sum is no number past them. It is taken so that it
    // could not pass them all the same, whatever the bits of a time were.
    let local = time.0.saturating_add(ahead * Duration::SECOND);
    let (days, of_day) = (
        local.div_euclid(Duration::DAY),
        local.rem_euclid(Duration::DAY),
    );
    let (year, month, day) = day_at(days);
    Shown {
        year,
        month,
        day,
        hour: of_day / Duration::HOUR,
        minute: of_day / Duration::MINUTE % 60,
        second: of_day / Duration::SECOND % 60,
        micros: of_day % Duration::SECOND,
        // The first day of 1970 was a Thursday.
        weekday: (days + 3).rem_euclid(7) + 1,
        ahead,
    }
}

/// A moment as the zone shows it. Where the zone would show a year that RFC 3339 does
/// not write, or stands ahead by a part of a minute, the moment is shown in UTC.
pub(crate) fn shown(time: Time, zone: &dyn Zone) -> Shown {
    let ahead = i64::from(zone.ahead(time));
    let local = shown_ahead(time, ahead);
    if ahead % 60 != 0
        || ahead.abs() >= Duration::DAY / Duration::SECOND
        || !(0..=9999).contains(&local.year)
    {
        return shown_ahead(time, 0);
    }
    local
}

/// The names of the fields of a time.
pub(crate) const FIELDS: [&str; 7] = [
    "year", "month", "day", "hour", "minute", "second", "weekday",
];

/// A field of a time, in the zone.
pub(crate) fn field(time: Time, name: &str, zone: &dyn Zone) -> Option<i64> {
    let shown = shown(time, zone);
    Some(match name {
        "year" => shown.year,
        "month" => shown.month,
        "day" => shown.day,
        "hour" => shown.hour,
        "minute" => shown.minute,
        "second" => shown.second,
        "weekday" => shown.weekday,
        _ => return None,
    })
}

/// Writes a moment as RFC 3339 writes it, in the zone: `2026-11-30T09:05:00+08:00`,
/// with `Z` for UTC, and with the part of a second where there is one.
pub(crate) fn write(time: Time, zone: &dyn Zone, out: &mut String) {
    use std::fmt::Write as _;
    let shown = shown(time, zone);
    let _ = write!(
        out,
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        shown.year, shown.month, shown.day, shown.hour, shown.minute, shown.second
    );
    if shown.micros != 0 {
        let part = format!("{:06}", shown.micros);
        out.push('.');
        out.push_str(part.trim_end_matches('0'));
    }
    if shown.ahead == 0 {
        out.push('Z');
    } else {
        let minutes = shown.ahead.abs() / 60;
        let sign = if shown.ahead < 0 { '-' } else { '+' };
        let _ = write!(out, "{sign}{:02}:{:02}", minutes / 60, minutes % 60);
    }
}

/// Reads so many digits as a number.
fn digits(bytes: &[u8], at: &mut usize, count: usize) -> Option<i64> {
    let part = bytes.get(*at..*at + count)?;
    if !part.iter().all(u8::is_ascii_digit) {
        return None;
    }
    *at += count;
    Some(
        part.iter()
            .fold(0, |sum, digit| sum * 10 + i64::from(digit - b'0')),
    )
}

fn mark(bytes: &[u8], at: &mut usize, marks: &[u8]) -> Option<u8> {
    let found = *bytes.get(*at)?;
    marks.contains(&found).then(|| {
        *at += 1;
        found
    })
}

/// What is said of a text that is read as a moment and says none.
pub(crate) const NO_TIME: &str = "the text is no time of RFC 3339, as `2026-11-30T09:05:00+08:00` and `2026-11-30T01:05:00Z` are";

/// Reads a moment from its text of RFC 3339: a date, `T` or a space, a time with or
/// without a part of a second, and `Z` or how far the clocks stand from UTC. A part of
/// a second finer than a microsecond is cut. The second 60, which a leap second is
/// written as, is read as the second after 59.
pub(crate) fn read(text: &str) -> Option<Time> {
    let (bytes, mut at) = (text.as_bytes(), 0);
    let year = digits(bytes, &mut at, 4)?;
    mark(bytes, &mut at, b"-")?;
    let month = digits(bytes, &mut at, 2)?;
    mark(bytes, &mut at, b"-")?;
    let day = digits(bytes, &mut at, 2)?;
    mark(bytes, &mut at, b"Tt ")?;
    let hour = digits(bytes, &mut at, 2)?;
    mark(bytes, &mut at, b":")?;
    let minute = digits(bytes, &mut at, 2)?;
    mark(bytes, &mut at, b":")?;
    let second = digits(bytes, &mut at, 2)?;
    let mut micros = 0;
    if mark(bytes, &mut at, b".").is_some() {
        let from = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            if at - from < 6 {
                micros = micros * 10 + i64::from(bytes[at] - b'0');
            }
            at += 1;
        }
        if at == from {
            return None;
        }
        for _ in (at - from)..6 {
            micros *= 10;
        }
    }
    let ahead = match mark(bytes, &mut at, b"Zz+-")? {
        b'Z' | b'z' => 0,
        sign => {
            let hours = digits(bytes, &mut at, 2)?;
            mark(bytes, &mut at, b":")?;
            let minutes = digits(bytes, &mut at, 2)?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            (hours * 3600 + minutes * 60) * if sign == b'-' { -1 } else { 1 }
        }
    };
    let in_range = (1..=12).contains(&month)
        && (1..=days_of(year, month)).contains(&day)
        && hour <= 23
        && minute <= 59
        && second <= 60;
    if at != bytes.len() || !in_range {
        return None;
    }
    let seconds = days_to(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - ahead;
    Time::at(seconds * Duration::SECOND + micros)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(time: Time, zone: &dyn Zone) -> String {
        let mut out = String::new();
        write(time, zone, &mut out);
        out
    }

    #[test]
    fn a_moment_outside_the_years_of_the_language_is_not_made() {
        assert_eq!(Time::at(Time::FIRST.0), Some(Time::FIRST));
        assert_eq!(Time::at(Time::LAST.0), Some(Time::LAST));
        for micros in [Time::FIRST.0 - 1, Time::LAST.0 + 1, i64::MIN, i64::MAX] {
            assert_eq!(Time::at(micros), None, "{micros}");
        }
        assert_eq!(Time::at(7).map(Time::micros), Some(7));
        // The first and the last are written as texts that are read back as they are,
        // in UTC and in a zone that would show a year before or after them.
        for (time, ahead) in [(Time::FIRST, -8 * 3600), (Time::LAST, 8 * 3600)] {
            for ahead in [0, ahead] {
                let written = text(time, &Ahead(ahead));
                assert_eq!(read(&written), Some(time), "{written}");
            }
        }
    }

    #[test]
    fn a_moment_at_the_end_of_what_64_bits_hold() {
        // No host makes such a moment, and the crate makes none. Were there one, a
        // zone ahead would add to it past 64 bits: the sum stays within them, and the
        // moment is shown in UTC, as the first of them is behind a zone.
        for (time, ahead) in [(Time(i64::MAX), 8 * 3600), (Time(i64::MIN), -8 * 3600)] {
            let there = shown(time, &Ahead(ahead));
            assert_eq!(there.ahead, 0);
            assert!(!(0..=9999).contains(&there.year));
            assert!(!text(time, &Ahead(ahead)).is_empty());
        }
    }

    #[test]
    fn a_moment_and_its_text() {
        let utc = Ahead(0);
        assert_eq!(text(Time(0), &utc), "1970-01-01T00:00:00Z");
        assert_eq!(text(Time::FIRST, &utc), "0000-01-01T00:00:00Z");
        assert_eq!(text(Time::LAST, &utc), "9999-12-31T23:59:59.999999Z");
        let moment = read("2026-11-30T09:05:07.25+08:00").unwrap();
        assert_eq!(text(moment, &utc), "2026-11-30T01:05:07.25Z");
        assert_eq!(
            text(moment, &Ahead(8 * 3600)),
            "2026-11-30T09:05:07.25+08:00"
        );
        assert_eq!(
            text(moment, &Ahead(-(3 * 3600 + 30 * 60))),
            "2026-11-29T21:35:07.25-03:30"
        );
        // Each text is read back as its moment.
        for micros in [
            0,
            1,
            -1,
            951_782_400_000_000,
            1_709_164_800_000_000,
            Time::FIRST.0,
            Time::LAST.0,
        ] {
            for ahead in [0, 3600, -5 * 3600, 14 * 3600, 5 * 3600 + 45 * 60] {
                let written = text(Time(micros), &Ahead(ahead));
                assert_eq!(read(&written), Some(Time(micros)), "{written}");
            }
        }
        // A part of a second finer than a microsecond is cut, a small letter and a
        // space are read, and a leap second is the second after.
        assert_eq!(read("1970-01-01t00:00:00.0000019z"), Some(Time(1)));
        assert_eq!(read("1970-01-01 00:00:01Z"), Some(Time(Duration::SECOND)));
        assert_eq!(read("2016-12-31T23:59:60Z"), read("2017-01-01T00:00:00Z"));
    }

    #[test]
    fn what_is_no_moment_is_not_read() {
        for wrong in [
            "",
            "2026-11-30",
            "2026-11-30T09:05:07",
            "2026-11-30T09:05:07+0800",
            "2026-11-30T09:05+08:00",
            "2026-13-01T00:00:00Z",
            "2026-02-29T00:00:00Z",
            "2026-11-31T00:00:00Z",
            "2026-11-30T24:00:00Z",
            "2026-11-30T09:60:00Z",
            "2026-11-30T09:05:61Z",
            "2026-11-30T09:05:07.Z",
            "2026-11-30T09:05:07+24:00",
            "2026-11-30T09:05:07Z ",
            "02026-11-30T09:05:07Z",
            "９９９９-11-30T09:05:07Z",
            // Before the first moment and after the last one.
            "0000-01-01T00:00:00+00:01",
            "9999-12-31T23:59:60Z",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
        assert!(read("2024-02-29T00:00:00Z").is_some());
        assert!(read("2000-02-29T00:00:00Z").is_some());
        assert!(read("1900-02-29T00:00:00Z").is_none());
    }

    #[test]
    fn the_fields_of_a_moment_in_a_zone() {
        // The last day of November 2026 is a Monday.
        let moment = read("2026-11-30T23:30:15Z").unwrap();
        let fields = |zone: &dyn Zone| FIELDS.map(|name| field(moment, name, zone).unwrap());
        assert_eq!(fields(&Ahead(0)), [2026, 11, 30, 23, 30, 15, 1]);
        assert_eq!(fields(&Ahead(3600)), [2026, 12, 1, 0, 30, 15, 2]);
        assert_eq!(field(moment, "zone", &Ahead(0)), None);
        assert_eq!(field(Time(0), "weekday", &Ahead(0)), Some(4));
        assert_eq!(field(Time(-1), "weekday", &Ahead(0)), Some(3));
        assert_eq!(
            field(read("2024-02-29T12:00:00Z").unwrap(), "day", &Ahead(0)),
            Some(29)
        );
        // A year that RFC 3339 does not write, and a zone that is ahead by a part of a
        // minute, are shown in UTC.
        assert_eq!(
            text(Time::LAST, &Ahead(3600)),
            "9999-12-31T23:59:59.999999Z"
        );
        assert_eq!(text(Time::FIRST, &Ahead(-3600)), "0000-01-01T00:00:00Z");
        assert_eq!(text(Time(0), &Ahead(53 * 60 + 28)), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn every_day_of_the_calendar_is_counted_once() {
        let mut days = days_to(0, 1, 1);
        for year in 0..=9999 {
            for month in 1..=12 {
                assert_eq!(days_to(year, month, 1), days, "{year}-{month}");
                assert_eq!(day_at(days), (year, month, 1));
                days += days_of(year, month);
                assert_eq!(day_at(days - 1), (year, month, days_of(year, month)));
            }
        }
        assert_eq!(days_to(1970, 1, 1), 0);
        assert_eq!(Time::FIRST.0, days_to(0, 1, 1) * Duration::DAY);
        assert_eq!(Time::LAST.0, days_to(10_000, 1, 1) * Duration::DAY - 1);
    }
}
