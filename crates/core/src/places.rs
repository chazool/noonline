//! Searchable list of cities and time zones.
//!
//! Built from the public-domain `zone.tab` and `iso3166.tab`, extra large
//! cities that share another city's zone, and every remaining IANA identifier.

use std::sync::OnceLock;

const ZONE_TAB: &str = include_str!("../data/zone.tab");
const COUNTRY_TAB: &str = include_str!("../data/iso3166.tab");
const CITIES: &str = include_str!("../data/cities.tsv");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub city: String,
    pub country_code: Option<&'static str>,
    /// IANA identifier.
    pub zone: &'static str,
}

impl Place {
    pub fn country(&self) -> Option<&'static str> {
        self.country_code.and_then(country_name)
    }
}

fn rows(table: &'static str) -> impl Iterator<Item = Vec<&'static str>> {
    table.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).map(|l| l.split('\t').collect())
}

pub fn country_name(code: &str) -> Option<&'static str> {
    rows(COUNTRY_TAB).find(|r| r[0] == code).map(|r| r[1])
}

fn city_from_id(id: &str) -> String {
    id.rsplit('/').next().unwrap_or(id).replace('_', " ")
}

pub fn all() -> &'static [Place] {
    static PLACES: OnceLock<Vec<Place>> = OnceLock::new();
    PLACES.get_or_init(|| {
        let known = |id: &str| id.parse::<chrono_tz::Tz>().ok().map(|z| z.name());
        let mut places: Vec<Place> = rows(ZONE_TAB)
            .filter_map(|r| {
                Some(Place { city: city_from_id(r[2]), country_code: Some(r[0]), zone: known(r[2])? })
            })
            .collect();
        places.extend(
            rows(CITIES).filter_map(|r| {
                Some(Place { city: r[0].into(), country_code: Some(r[1]), zone: known(r[2])? })
            }),
        );
        // Aliases and fixed offsets such as `UTC` or `US/Pacific`.
        for zone in chrono_tz::TZ_VARIANTS {
            if !places.iter().any(|p| p.zone == zone.name()) {
                places.push(Place { city: city_from_id(zone.name()), country_code: None, zone: zone.name() });
            }
        }
        places
    })
}

/// The main city for an identifier; `UTC` if it is unknown.
pub fn for_zone(id: &str) -> Place {
    all().iter().find(|p| p.zone == id).cloned().unwrap_or(Place {
        city: "UTC".into(),
        country_code: None,
        zone: "UTC",
    })
}

/// Finds places whose city, country or identifier contain every search word,
/// best matches first.
pub fn search(query: &str, limit: usize) -> Vec<&'static Place> {
    let query = fold(query);
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found: Vec<(u32, &Place)> = all()
        .iter()
        .filter_map(|place| {
            let city = fold(&place.city);
            let country = fold(place.country().unwrap_or_default());
            let id = fold(place.zone);
            let mut score = u32::from(place.country_code.is_none());
            for word in &words {
                score += if city.starts_with(word) {
                    0
                } else if city.split(' ').any(|w| w.starts_with(word)) {
                    2
                } else if country.split(' ').any(|w| w.starts_with(word)) {
                    4
                } else if place.country_code.is_some_and(|c| fold(c) == *word) {
                    5
                } else if id.contains(word) {
                    6
                } else if city.contains(word) || country.contains(word) {
                    8
                } else {
                    return None;
                };
            }
            Some((score, place))
        })
        .collect();
    // Among equals, the city that names the zone comes before others in it,
    // and `UTC` before its alias `Etc/UTC`.
    let borrowed = |p: &Place| p.city != city_from_id(p.zone);
    found.sort_by(|(a_score, a), (b_score, b)| {
        (a_score, borrowed(a), &a.city, a.zone.len()).cmp(&(b_score, borrowed(b), &b.city, b.zone.len()))
    });
    found.into_iter().take(limit).map(|(_, p)| p).collect()
}

/// Lower-cases and removes common accents, so `são` finds `Sao Paulo`.
fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à'..='å' | 'ā' | 'ă' => 'a',
            'ç' | 'ć' | 'č' => 'c',
            'è'..='ë' | 'ē' | 'ė' => 'e',
            'ì'..='ï' | 'ī' | 'ı' => 'i',
            'ñ' | 'ń' => 'n',
            'ò'..='ö' | 'ø' | 'ō' => 'o',
            'ù'..='ü' | 'ū' => 'u',
            'š' | 'ş' | 'ș' => 's',
            'ž' | 'ź' | 'ż' => 'z',
            '_' => ' ',
            c => c,
        })
        .collect()
}
