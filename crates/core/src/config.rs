//! User configuration: the data model, defaults and validation.

use std::fmt;

use chrono::Weekday;
use serde::{Deserialize, Serialize};

use crate::places;
use crate::zone::ZoneService;

pub const VERSION: u32 = 1;
pub const MAX_CLOCKS: usize = 100;
pub const MAX_NAME_CHARS: usize = 60;
pub const MAX_LABEL_CHARS: usize = 12;
const MINUTES_PER_DAY: u16 = 24 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Config {
    pub version: u32,
    pub clocks: Vec<Clock>,
    #[serde(default)]
    pub settings: Settings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clock {
    /// Stable handle for the interface; unique within a configuration.
    #[serde(default)]
    pub id: u32,
    /// IANA identifier.
    pub zone: String,
    pub name: String,
    pub short_label: String,
    /// ISO 3166 code, for the flag and country name.
    #[serde(default)]
    pub country: Option<String>,
    #[serde(default)]
    pub in_menu_bar: bool,
    /// Pinned clocks stay above the others.
    #[serde(default)]
    pub pinned: bool,
    /// `None` uses the default working hours from [`Settings`].
    #[serde(default)]
    pub working_hours: Option<WorkingHours>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub time_format: TimeFormat,
    pub show_seconds: bool,
    pub show_flags: bool,
    /// Menu bar only; the popup always shows the date.
    pub show_date: bool,
    /// Menu bar only; the popup always shows the offset.
    pub show_offset: bool,
    pub separator: Separator,
    pub label_style: LabelStyle,
    pub theme: Theme,
    pub working_hours: WorkingHours,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            time_format: TimeFormat::H24,
            show_seconds: false,
            show_flags: true,
            show_date: false,
            show_offset: false,
            separator: Separator::Bar,
            label_style: LabelStyle::Name,
            theme: Theme::System,
            working_hours: WorkingHours::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TimeFormat {
    H12,
    H24,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Separator {
    Bar,
    Dot,
    Slash,
    Space,
}

impl Separator {
    pub const ALL: [Separator; 4] = [Self::Bar, Self::Dot, Self::Slash, Self::Space];

    pub fn text(self) -> &'static str {
        match self {
            Self::Bar => " | ",
            Self::Dot => " · ",
            Self::Slash => " / ",
            Self::Space => "   ",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LabelStyle {
    Name,
    Short,
    None,
}

impl LabelStyle {
    pub const ALL: [LabelStyle; 3] = [Self::Name, Self::Short, Self::None];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

impl Theme {
    pub const ALL: [Theme; 3] = [Self::System, Self::Light, Self::Dark];
}

/// Daily working hours in local wall-clock minutes. When `end` is earlier than
/// `start` the shift runs past midnight and belongs to the day it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkingHours {
    pub start: u16,
    pub end: u16,
    /// Monday first.
    pub days: [bool; 7],
}

impl Default for WorkingHours {
    fn default() -> Self {
        WorkingHours { start: 9 * 60, end: 17 * 60, days: [true, true, true, true, true, false, false] }
    }
}

impl WorkingHours {
    pub fn works_on(&self, day: Weekday) -> bool {
        self.days[day.num_days_from_monday() as usize]
    }

    fn is_valid(&self) -> bool {
        self.start < MINUTES_PER_DAY && self.end < MINUTES_PER_DAY && self.start != self.end
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Invalid {
    Syntax(String),
    NewerVersion(u32),
    TooManyClocks,
    UnknownZone(String),
    BadName,
    BadCountry,
    BadWorkingHours,
}

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(e) => write!(f, "The file is not a Noonline configuration ({e})."),
            Self::NewerVersion(v) => {
                write!(f, "The file was made by a newer version of Noonline (format {v}).")
            }
            Self::TooManyClocks => write!(f, "The file has more than {MAX_CLOCKS} clocks."),
            Self::UnknownZone(z) => write!(f, "“{z}” is not a known time zone."),
            Self::BadName => write!(
                f,
                "Clock names need 1–{MAX_NAME_CHARS} characters and short labels 1–{MAX_LABEL_CHARS}, on one line."
            ),
            Self::BadCountry => write!(f, "A clock has an invalid country code."),
            Self::BadWorkingHours => {
                write!(f, "Working hours must start and end at different times of day.")
            }
        }
    }
}

impl std::error::Error for Invalid {}

impl Config {
    /// First-run configuration: home first, then three widely spaced cities.
    pub fn defaults(home_zone: &str) -> Config {
        let mut config = Config { version: VERSION, clocks: Vec::new(), settings: Settings::default() };
        config.add(places::for_zone(home_zone), false);
        for zone in ["Europe/London", "America/New_York", "Asia/Tokyo"] {
            if zone != home_zone {
                let in_menu_bar = zone != "Asia/Tokyo";
                config.add(places::for_zone(zone), in_menu_bar);
            }
        }
        config
    }

    pub fn from_json(json: &str) -> Result<Config, Invalid> {
        // Check the version first so a newer format gives a useful message.
        #[derive(Deserialize)]
        struct Version {
            version: u32,
        }
        let syntax = |e: serde_json::Error| Invalid::Syntax(e.to_string());
        let Version { version } = serde_json::from_str(json).map_err(syntax)?;
        if version > VERSION {
            return Err(Invalid::NewerVersion(version));
        }
        let mut config: Config = serde_json::from_str(json).map_err(syntax)?;
        config.validate()?;
        config.repair_ids();
        Ok(config)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("configuration is always serialisable")
    }

    pub fn validate(&self) -> Result<(), Invalid> {
        if self.clocks.len() > MAX_CLOCKS {
            return Err(Invalid::TooManyClocks);
        }
        let known = ZoneService::with_root(None);
        for clock in &self.clocks {
            if known.get(&clock.zone).is_none() {
                return Err(Invalid::UnknownZone(clock.zone.chars().take(40).collect()));
            }
            if !valid_text(&clock.name, MAX_NAME_CHARS) || !valid_text(&clock.short_label, MAX_LABEL_CHARS) {
                return Err(Invalid::BadName);
            }
            if clock.country.as_deref().is_some_and(|c| crate::format::flag(c).is_none()) {
                return Err(Invalid::BadCountry);
            }
            if clock.working_hours.is_some_and(|w| !w.is_valid()) {
                return Err(Invalid::BadWorkingHours);
            }
        }
        if !self.settings.working_hours.is_valid() {
            return Err(Invalid::BadWorkingHours);
        }
        Ok(())
    }

    /// Display order: pinned clocks first, otherwise as the user arranged them.
    pub fn ordered_clocks(&self) -> impl Iterator<Item = &Clock> {
        let pinned = self.clocks.iter().filter(|c| c.pinned);
        pinned.chain(self.clocks.iter().filter(|c| !c.pinned))
    }

    pub fn clock(&self, id: u32) -> Option<&Clock> {
        self.clocks.iter().find(|c| c.id == id)
    }

    pub fn clock_mut(&mut self, id: u32) -> Option<&mut Clock> {
        self.clocks.iter_mut().find(|c| c.id == id)
    }

    pub fn hours_for(&self, clock: &Clock) -> WorkingHours {
        clock.working_hours.unwrap_or(self.settings.working_hours)
    }

    /// Adds a clock and returns its id, or `None` when the list is full.
    pub fn add(&mut self, place: places::Place, in_menu_bar: bool) -> Option<u32> {
        if self.clocks.len() >= MAX_CLOCKS {
            return None;
        }
        let id = self.unused_id();
        let name: String = place.city.chars().take(MAX_NAME_CHARS).collect();
        self.clocks.push(Clock {
            id,
            zone: place.zone.into(),
            short_label: short_label(&name),
            name,
            country: place.country_code.map(Into::into),
            in_menu_bar,
            pinned: false,
            working_hours: None,
        });
        Some(id)
    }

    pub fn remove(&mut self, id: u32) {
        self.clocks.retain(|c| c.id != id);
    }

    /// Moves a clock to a position in display order. Pinned clocks stay above
    /// unpinned ones, so the position is limited to the clock's own group.
    pub fn move_to(&mut self, id: u32, position: usize) {
        let mut ordered: Vec<Clock> = self.ordered_clocks().cloned().collect();
        let Some(from) = ordered.iter().position(|c| c.id == id) else { return };
        let clock = ordered.remove(from);
        let pinned = ordered.iter().filter(|c| c.pinned).count();
        let range = if clock.pinned { 0..=pinned } else { pinned..=ordered.len() };
        ordered.insert(position.clamp(*range.start(), *range.end()), clock);
        self.clocks = ordered;
    }

    fn unused_id(&self) -> u32 {
        (1..).find(|id| self.clock(*id).is_none()).expect("fewer clocks than ids")
    }

    fn repair_ids(&mut self) {
        for i in 0..self.clocks.len() {
            let id = self.clocks[i].id;
            if id == 0 || self.clocks[..i].iter().any(|c| c.id == id) {
                self.clocks[i].id = self.unused_id();
            }
        }
    }
}

fn valid_text(text: &str, max: usize) -> bool {
    !text.trim().is_empty() && text.chars().count() <= max && !text.chars().any(char::is_control)
}

/// `New York` → `NY`, `Colombo` → `COL`.
pub fn short_label(name: &str) -> String {
    let words: Vec<&str> = name.split([' ', '-']).filter(|w| !w.is_empty()).collect();
    let label: String = match words.as_slice() {
        [] => "—".into(),
        [word] => word.chars().take(3).collect(),
        many => many.iter().take(4).filter_map(|w| w.chars().next()).collect(),
    };
    label.to_uppercase().chars().take(MAX_LABEL_CHARS).collect()
}
