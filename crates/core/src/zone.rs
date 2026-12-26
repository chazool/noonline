//! Time zone lookup and conversion.

use std::cell::RefCell;
use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::rc::Rc;

use chrono::{DateTime, NaiveDateTime, Offset as _, TimeDelta, TimeZone, Utc};
use chrono_tz::{OffsetComponents, OffsetName, Tz};

use crate::tzif::{self, Offset, Rules};

const SYSTEM_ZONEINFO: &str = "/usr/share/zoneinfo";

/// One IANA time zone. Cheap to clone.
#[derive(Clone)]
pub struct Zone {
    tz: Tz,
    rules: Option<Rc<Rules>>,
}

impl Zone {
    pub fn id(&self) -> &'static str {
        self.tz.name()
    }

    pub fn offset_at(&self, at: DateTime<Utc>) -> Offset {
        if let Some(rules) = &self.rules {
            return rules.offset_at(at.timestamp());
        }
        let offset = self.tz.offset_from_utc_datetime(&at.naive_utc());
        Offset {
            seconds: offset.fix().local_minus_utc(),
            is_dst: !offset.dst_offset().is_zero(),
            abbreviation: offset.abbreviation().unwrap_or_default().to_owned(),
        }
    }

    pub fn to_local(&self, at: DateTime<Utc>) -> NaiveDateTime {
        at.naive_utc() + TimeDelta::seconds(self.offset_at(at).seconds.into())
    }

    /// Converts a wall-clock time to an instant.
    ///
    /// A time that happens twice (clocks going back) gives the first one. A
    /// time that never happens (clocks going forward) moves on by the length
    /// of the gap, which is what macOS Calendar does too.
    pub fn to_utc(&self, local: NaiveDateTime) -> DateTime<Utc> {
        let as_utc = local.and_utc();
        // Offsets on either side of any change near this wall-clock time. No
        // zone is more than 26 hours from UTC.
        let before = self.offset_at(as_utc - TimeDelta::hours(26)).seconds;
        let after = self.offset_at(as_utc + TimeDelta::hours(26)).seconds;
        let instant = |offset: i32| as_utc - TimeDelta::seconds(offset.into());
        [before, after]
            .into_iter()
            .map(instant)
            .filter(|t| self.to_local(*t) == local)
            .min()
            .unwrap_or_else(|| instant(before))
    }
}

/// Resolves IANA identifiers, preferring the rules macOS keeps up to date.
pub struct ZoneService {
    root: Option<PathBuf>,
    cache: RefCell<HashMap<Tz, Zone>>,
}

impl Default for ZoneService {
    fn default() -> Self {
        Self::with_root(Some(PathBuf::from(SYSTEM_ZONEINFO)))
    }
}

impl ZoneService {
    /// `None` uses only the rules compiled into `chrono-tz`.
    pub fn with_root(root: Option<PathBuf>) -> Self {
        Self { root, cache: RefCell::default() }
    }

    pub fn get(&self, id: &str) -> Option<Zone> {
        let tz: Tz = id.parse().ok()?;
        Some(self.cache.borrow_mut().entry(tz).or_insert_with(|| self.load(tz)).clone())
    }

    /// Like [`get`](Self::get), falling back to UTC for unknown identifiers.
    pub fn get_or_utc(&self, id: &str) -> Zone {
        self.get(id).unwrap_or(Zone { tz: Tz::UTC, rules: None })
    }

    /// Forgets loaded rules so that updated system files are read again.
    pub fn reload(&self) {
        self.cache.borrow_mut().clear();
    }

    fn load(&self, tz: Tz) -> Zone {
        // `tz.name()` comes from a fixed list, so the path cannot escape root.
        let rules = self.root.as_ref().and_then(|root| {
            let mut data = Vec::new();
            std::fs::File::open(root.join(tz.name()))
                .and_then(|f| f.take(tzif::MAX_FILE_SIZE).read_to_end(&mut data))
                .ok()?;
            Rules::parse(&data)
        });
        if rules.is_none() && self.root.is_some() {
            tracing::warn!("system time zone rules unavailable; using built-in rules");
        }
        Zone { tz, rules: rules.map(Rc::new) }
    }
}
