//! Reader for compiled time zone files (TZif, RFC 9636).
//!
//! `chrono-tz` freezes its rules at the version it was released with. macOS
//! updates `/usr/share/zoneinfo` as governments change their rules, so offsets
//! come from there whenever the file can be read.

use chrono::{Datelike, Days, NaiveDate};

const DAY: i64 = 86_400;
/// Real files are under 4 KB; anything larger is not a zone file.
pub const MAX_FILE_SIZE: u64 = 256 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offset {
    pub seconds: i32,
    pub is_dst: bool,
    pub abbreviation: String,
}

#[derive(Debug)]
pub struct Rules {
    /// Instants at which `kinds[index]` starts to apply, ascending.
    transitions: Vec<(i64, usize)>,
    kinds: Vec<Offset>,
    /// Rule for instants after the last transition.
    footer: Option<PosixRule>,
}

impl Rules {
    /// Returns `None` for anything malformed; callers then use `chrono-tz`.
    pub fn parse(data: &[u8]) -> Option<Rules> {
        let first = Header::parse(data)?;
        if first.version < b'2' {
            return None;
        }
        // Version 2+ files repeat the data with 64-bit instants after the
        // legacy 32-bit block.
        let body = data.get(Header::LEN + first.body_len(4)?..)?;
        let header = Header::parse(body)?;
        let mut cursor = Cursor(body.get(Header::LEN..)?);

        let times = cursor.take(header.times.checked_mul(8)?)?;
        let indices = cursor.take(header.times)?;
        let kinds = cursor.take(header.kinds.checked_mul(6)?)?;
        let names = cursor.take(header.name_bytes)?;
        cursor.take(header.leaps.checked_mul(12)?)?;
        cursor.take(header.std_flags)?;
        cursor.take(header.ut_flags)?;

        let kinds = kinds
            .as_chunks::<6>()
            .0
            .iter()
            .map(|k| {
                let name = names.get(k[5] as usize..)?;
                let end = name.iter().position(|b| *b == 0)?;
                Some(Offset {
                    seconds: i32::from_be_bytes(k[..4].try_into().ok()?),
                    is_dst: k[4] != 0,
                    abbreviation: std::str::from_utf8(&name[..end]).ok()?.to_owned(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        if kinds.is_empty() || kinds.iter().any(|k| i64::from(k.seconds).abs() > 26 * 3600) {
            return None;
        }

        let transitions = times
            .as_chunks::<8>()
            .0
            .iter()
            .zip(indices)
            .map(|(t, i)| {
                let at = i64::from_be_bytes(*t);
                (usize::from(*i) < kinds.len()).then_some((at, usize::from(*i)))
            })
            .collect::<Option<Vec<_>>>()?;
        if !transitions.is_sorted_by_key(|t| t.0) {
            return None;
        }

        let footer = cursor.0.strip_prefix(b"\n")?;
        let end = footer.iter().position(|b| *b == b'\n')?;
        let footer = std::str::from_utf8(&footer[..end]).ok()?;
        let footer = match footer {
            "" => None,
            text => Some(PosixRule::parse(text)?),
        };
        Some(Rules { transitions, kinds, footer })
    }

    pub fn offset_at(&self, utc: i64) -> Offset {
        let next = self.transitions.partition_point(|t| t.0 <= utc);
        if next == self.transitions.len()
            && let Some(rule) = &self.footer
        {
            return rule.offset_at(utc);
        }
        match next {
            0 => self.kinds[0].clone(),
            n => self.kinds[self.transitions[n - 1].1].clone(),
        }
    }
}

struct Header {
    version: u8,
    ut_flags: usize,
    std_flags: usize,
    leaps: usize,
    times: usize,
    kinds: usize,
    name_bytes: usize,
}

impl Header {
    const LEN: usize = 44;

    fn parse(data: &[u8]) -> Option<Header> {
        let head = data.get(..Self::LEN)?;
        if &head[..4] != b"TZif" {
            return None;
        }
        let count = |i: usize| {
            let at = 20 + i * 4;
            Some(u32::from_be_bytes(head[at..at + 4].try_into().ok()?) as usize)
        };
        Some(Header {
            version: head[4],
            ut_flags: count(0)?,
            std_flags: count(1)?,
            leaps: count(2)?,
            times: count(3)?,
            kinds: count(4)?,
            name_bytes: count(5)?,
        })
    }

    fn body_len(&self, time_size: usize) -> Option<usize> {
        self.times
            .checked_mul(time_size + 1)?
            .checked_add(self.kinds.checked_mul(6)?)?
            .checked_add(self.name_bytes)?
            .checked_add(self.leaps.checked_mul(time_size + 4)?)?
            .checked_add(self.std_flags)?
            .checked_add(self.ut_flags)
    }
}

struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(len)?;
        self.0 = tail;
        Some(head)
    }
}

/// The POSIX `TZ` string in the footer, e.g. `EST5EDT,M3.2.0,M11.1.0`.
#[derive(Debug)]
struct PosixRule {
    std: Offset,
    dst: Option<(Offset, Change, Change)>,
}

#[derive(Debug)]
struct Change {
    day: ChangeDay,
    /// Seconds after local midnight; may be negative or beyond one day.
    time: i64,
}

#[derive(Debug)]
enum ChangeDay {
    /// Month, week (5 = last), weekday (0 = Sunday).
    Weekday(u32, u32, u32),
    /// 1–365, never counting 29 February.
    JulianNoLeap(u32),
    /// 0–365, counting 29 February.
    Ordinal(u32),
}

impl PosixRule {
    fn parse(text: &str) -> Option<PosixRule> {
        let (name, rest) = posix_name(text)?;
        let (west, mut rest) = posix_time(rest)?;
        let offset = |name: &str, seconds: i64, is_dst| {
            (seconds.abs() <= 26 * 3600).then(|| Offset {
                seconds: seconds as i32,
                is_dst,
                abbreviation: name.to_owned(),
            })
        };
        let std = offset(name, -west, false)?;
        if rest.is_empty() {
            return Some(PosixRule { std, dst: None });
        }
        let (name, after) = posix_name(rest)?;
        rest = after;
        let mut seconds = -west + 3600;
        if !rest.starts_with(',') {
            let (west, after) = posix_time(rest)?;
            seconds = -west;
            rest = after;
        }
        let dst = offset(name, seconds, true)?;
        let (start, end) = rest.strip_prefix(',')?.split_once(',')?;
        Some(PosixRule { std, dst: Some((dst, Change::parse(start)?, Change::parse(end)?)) })
    }

    fn offset_at(&self, utc: i64) -> Offset {
        let Some((dst, start, end)) = &self.dst else {
            return self.std.clone();
        };
        let local_day = (utc + i64::from(self.std.seconds)).div_euclid(DAY);
        let Some(year) = date_from_days(local_day).map(|d| d.year()) else {
            return self.std.clone();
        };
        let (Some(start), Some(end)) = (start.local_seconds(year), end.local_seconds(year)) else {
            return self.std.clone();
        };
        let start = start - i64::from(self.std.seconds);
        let end = end - i64::from(dst.seconds);
        let in_dst = if start < end { (start..end).contains(&utc) } else { !(end..start).contains(&utc) };
        if in_dst { dst.clone() } else { self.std.clone() }
    }
}

impl Change {
    fn parse(text: &str) -> Option<Change> {
        let (day, time) = match text.split_once('/') {
            Some((day, time)) => {
                let (time, rest) = posix_time(time)?;
                if !rest.is_empty() {
                    return None;
                }
                (day, time)
            }
            None => (text, 2 * 3600),
        };
        let day = if let Some(spec) = day.strip_prefix('M') {
            let mut parts = spec.split('.').map(|p| p.parse::<u32>().ok());
            let (m, w, d) = (parts.next()??, parts.next()??, parts.next()??);
            if !(1..=12).contains(&m) || !(1..=5).contains(&w) || d > 6 || parts.next().is_some() {
                return None;
            }
            ChangeDay::Weekday(m, w, d)
        } else if let Some(n) = day.strip_prefix('J') {
            ChangeDay::JulianNoLeap(n.parse().ok().filter(|n| (1..=365).contains(n))?)
        } else {
            ChangeDay::Ordinal(day.parse().ok().filter(|n| *n <= 365)?)
        };
        Some(Change { day, time })
    }

    /// Local wall-clock seconds since 1970-01-01T00:00.
    fn local_seconds(&self, year: i32) -> Option<i64> {
        let jan1 = NaiveDate::from_ymd_opt(year, 1, 1)?;
        let date = match self.day {
            ChangeDay::Weekday(month, week, weekday) => {
                let first = NaiveDate::from_ymd_opt(year, month, 1)?;
                let skip = (7 + weekday - first.weekday().num_days_from_sunday()) % 7;
                let mut date = first + Days::new(u64::from(skip + (week - 1) * 7));
                if date.month() != month {
                    date = date - Days::new(7);
                }
                date
            }
            ChangeDay::JulianNoLeap(n) => {
                let leap_shift = u32::from(jan1.leap_year() && n >= 60);
                jan1 + Days::new(u64::from(n - 1 + leap_shift))
            }
            ChangeDay::Ordinal(n) => jan1 + Days::new(u64::from(n)),
        };
        Some(date.signed_duration_since(NaiveDate::default()).num_days() * DAY + self.time)
    }
}

fn date_from_days(days: i64) -> Option<NaiveDate> {
    // `NaiveDate::default()` is 1970-01-01.
    NaiveDate::default().checked_add_signed(chrono::TimeDelta::try_days(days)?)
}

/// Splits a zone abbreviation, bare or in angle brackets, from the front.
fn posix_name(text: &str) -> Option<(&str, &str)> {
    if let Some(quoted) = text.strip_prefix('<') {
        return quoted.split_once('>');
    }
    let end = text.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(text.len());
    (end >= 3).then(|| text.split_at(end))
}

/// Splits `[+-]h[h][h][:mm[:ss]]` from the front, in seconds.
fn posix_time(text: &str) -> Option<(i64, &str)> {
    let (sign, body) = match text.as_bytes().first()? {
        b'-' => (-1, &text[1..]),
        b'+' => (1, &text[1..]),
        _ => (1, text),
    };
    let end = body.find(|c: char| !c.is_ascii_digit() && c != ':').unwrap_or(body.len());
    let (number, rest) = body.split_at(end);
    let mut total = 0;
    let mut unit = 3600;
    for part in number.split(':') {
        let value: i64 = part.parse().ok()?;
        if unit == 0 || value > if unit == 3600 { 167 } else { 59 } {
            return None;
        }
        total += value * unit;
        unit /= 60;
    }
    Some((sign * total, rest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn at(y: i32, m: u32, d: u32, h: u32) -> i64 {
        Utc.with_ymd_and_hms(y, m, d, h, 0, 0).unwrap().timestamp()
    }

    #[test]
    fn northern_rule_switches_at_the_exact_second() {
        let rule = PosixRule::parse("EST5EDT,M3.2.0,M11.1.0").unwrap();
        // 2027: 14 March 07:00 UTC and 7 November 06:00 UTC.
        assert_eq!(rule.offset_at(at(2027, 3, 14, 7) - 1).seconds, -5 * 3600);
        assert_eq!(rule.offset_at(at(2027, 3, 14, 7)).seconds, -4 * 3600);
        assert_eq!(rule.offset_at(at(2027, 11, 7, 6) - 1).seconds, -4 * 3600);
        assert_eq!(rule.offset_at(at(2027, 11, 7, 6)).seconds, -5 * 3600);
    }

    #[test]
    fn southern_rule_wraps_around_new_year() {
        let rule = PosixRule::parse("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
        assert_eq!(rule.offset_at(at(2027, 1, 1, 0)).seconds, 11 * 3600);
        assert_eq!(rule.offset_at(at(2027, 7, 1, 0)).seconds, 10 * 3600);
        assert_eq!(rule.offset_at(at(2027, 12, 31, 23)).seconds, 11 * 3600);
    }

    #[test]
    fn quoted_names_fractional_and_negative_offsets() {
        let rule = PosixRule::parse("<+0530>-5:30").unwrap();
        assert_eq!(rule.offset_at(0).seconds, 19_800);
        assert_eq!(rule.offset_at(0).abbreviation, "+0530");
        // Greenland's change happens at 1 h before local midnight.
        let nuuk = PosixRule::parse("<-02>2<-01>,M3.5.0/-1,M10.5.0/0").unwrap();
        assert_eq!(nuuk.offset_at(at(2027, 3, 28, 1) - 1).seconds, -7200);
        assert_eq!(nuuk.offset_at(at(2027, 3, 28, 1)).seconds, -3600);
    }

    #[test]
    fn julian_days_skip_leap_day() {
        let change = Change::parse("J60/0").unwrap();
        let march_first = |y| at(y, 3, 1, 0);
        assert_eq!(change.local_seconds(2028), Some(march_first(2028)));
        assert_eq!(change.local_seconds(2027), Some(march_first(2027)));
    }

    #[test]
    fn malformed_input_is_rejected_not_panicking() {
        assert!(Rules::parse(b"").is_none());
        assert!(Rules::parse(b"not a zone file").is_none());
        let mut huge = b"TZif2".to_vec();
        huge.resize(44, 0xff);
        assert!(Rules::parse(&huge).is_none());
        for bad in ["", "E5", "EST", "EST5EDT", "EST5EDT,M13.1.0,M1.1.0", "EST999", "EST5EDT,J0,J5"] {
            assert!(PosixRule::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn every_truncation_of_a_real_file_is_safe() {
        let Ok(data) = std::fs::read("/usr/share/zoneinfo/Europe/London") else { return };
        assert!(Rules::parse(&data).is_some());
        for len in 0..data.len() {
            let _ = Rules::parse(&data[..len]);
        }
    }
}
