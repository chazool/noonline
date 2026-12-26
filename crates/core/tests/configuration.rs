//! Persistence, validation, ordering and place search.

use std::fs;

use noonline_core::config::*;
use noonline_core::places;
use noonline_core::store::{self, Error, Loaded, Store};

#[test]
fn saves_and_loads_everything() {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().join("nested/Noonline"));
    assert_eq!(store.load(), Loaded::Missing);

    let mut config = Config::defaults("Asia/Colombo");
    config.settings.theme = Theme::Dark;
    config.settings.time_format = TimeFormat::H12;
    config.clocks[1].name = "Équipe 日本 🇯🇵".into();
    config.clocks[1].pinned = true;
    config.clocks[1].working_hours = Some(WorkingHours { start: 60, end: 30, days: [true; 7] });
    store.save(&config).unwrap();
    assert_eq!(store.load(), Loaded::Existing(config));
    // No temporary files left behind.
    assert_eq!(fs::read_dir(dir.path().join("nested/Noonline")).unwrap().count(), 1);
}

#[test]
fn damaged_file_is_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("config.json"), "{ not json").unwrap();
    let store = Store::new(dir.path());
    let Loaded::SetAside(Some(kept)) = store.load() else { panic!("expected the file to be set aside") };
    assert_eq!(fs::read_to_string(kept).unwrap(), "{ not json");
    assert_eq!(store.load(), Loaded::Missing);
}

#[test]
fn older_files_without_optional_fields_load() {
    let config = Config::from_json(
        r#"{"version":1,"clocks":[
            {"zone":"Asia/Dubai","name":"Dubai","short_label":"DXB"},
            {"zone":"Asia/Tokyo","name":"Tokyo","short_label":"TYO","id":1}],
            "settings":{"show_seconds":true}}"#,
    )
    .unwrap();
    assert!(config.settings.show_seconds);
    assert_eq!(config.settings.separator, Separator::Bar);
    let ids: Vec<u32> = config.clocks.iter().map(|c| c.id).collect();
    assert!(ids[0] != ids[1] && !ids.contains(&0));
}

#[test]
fn invalid_configurations_are_rejected() {
    let broken = |change: fn(&mut Config)| {
        let mut config = Config::defaults("Asia/Colombo");
        change(&mut config);
        Config::from_json(&config.to_json()).unwrap_err()
    };
    assert_eq!(broken(|c| c.clocks[0].zone = "Mars/Base".into()), Invalid::UnknownZone("Mars/Base".into()));
    assert_eq!(broken(|c| c.version = 99), Invalid::NewerVersion(99));
    assert_eq!(broken(|c| c.clocks[0].name = "  ".into()), Invalid::BadName);
    assert_eq!(broken(|c| c.clocks[0].name = "a\nb".into()), Invalid::BadName);
    assert_eq!(broken(|c| c.clocks[0].name = "x".repeat(61)), Invalid::BadName);
    assert_eq!(broken(|c| c.clocks[0].short_label = "x".repeat(13)), Invalid::BadName);
    assert_eq!(broken(|c| c.clocks[0].country = Some("Sri Lanka".into())), Invalid::BadCountry);
    assert_eq!(broken(|c| c.settings.working_hours.end = 1440), Invalid::BadWorkingHours);
    assert_eq!(broken(|c| c.settings.working_hours.end = 540), Invalid::BadWorkingHours);
    assert_eq!(broken(|c| c.clocks = vec![c.clocks[0].clone(); 101]), Invalid::TooManyClocks);
    for json in ["", "[]", "null", "{}", r#"{"version":1}"#, r#"{"version":-1,"clocks":[]}"#] {
        assert!(matches!(Config::from_json(json), Err(Invalid::Syntax(_))), "{json}");
    }
}

#[test]
fn oversized_and_binary_files_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("import.json");
    fs::write(&path, " ".repeat(1024 * 1024 + 1)).unwrap();
    assert!(matches!(store::read(&path), Err(Error::TooLarge)));
    fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    assert!(matches!(store::read(&path), Err(Error::Invalid(Invalid::Syntax(_)))));
    assert!(matches!(store::read(&dir.path().join("missing")), Err(Error::Io(_))));
}

#[test]
fn defaults_do_not_repeat_the_home_city() {
    let config = Config::defaults("Europe/London");
    assert_eq!(config.clocks.iter().filter(|c| c.zone == "Europe/London").count(), 1);
    assert!(config.validate().is_ok());
    assert!(Config::defaults("Not/AZone").validate().is_ok());
}

#[test]
fn reordering_keeps_pinned_clocks_on_top() {
    let mut config = Config::defaults("Asia/Colombo");
    let names = |c: &Config| c.ordered_clocks().map(|c| c.name.clone()).collect::<Vec<_>>();
    let tokyo = config.clocks[3].id;
    config.clock_mut(tokyo).unwrap().pinned = true;
    assert_eq!(names(&config), ["Tokyo", "Colombo", "London", "New York"]);

    let new_york = config.clocks[2].id;
    config.move_to(new_york, 0);
    assert_eq!(names(&config), ["Tokyo", "New York", "Colombo", "London"]);
    config.move_to(tokyo, 9);
    assert_eq!(names(&config), ["Tokyo", "New York", "Colombo", "London"]);
    config.move_to(new_york, 99);
    assert_eq!(names(&config), ["Tokyo", "Colombo", "London", "New York"]);
    config.remove(tokyo);
    assert_eq!(config.clocks.len(), 3);
}

#[test]
fn clock_limit_is_enforced() {
    let mut config = Config::defaults("UTC");
    while config.add(places::for_zone("Asia/Tokyo"), false).is_some() {}
    assert_eq!(config.clocks.len(), MAX_CLOCKS);
    assert!(config.validate().is_ok());
}

#[test]
fn short_labels() {
    assert_eq!(short_label("New York"), "NY");
    assert_eq!(short_label("Colombo"), "COL");
    assert_eq!(short_label(""), "—");
}

#[test]
fn search_by_city_country_and_identifier() {
    let first = |q: &str| places::search(q, 10).first().map(|p| (p.city.as_str(), p.zone));
    assert_eq!(first("colom"), Some(("Colombo", "Asia/Colombo")));
    assert_eq!(first("san francisco"), Some(("San Francisco", "America/Los_Angeles")));
    assert_eq!(first("são paulo"), Some(("Sao Paulo", "America/Sao_Paulo")));
    assert_eq!(first("America/Toronto"), Some(("Toronto", "America/Toronto")));
    assert_eq!(first("sri lanka").unwrap().1, "Asia/Colombo");
    assert_eq!(first("utc").unwrap().1, "UTC");
    assert_eq!(first("us/pacific").unwrap().1, "US/Pacific");
    assert_eq!(first("zzzz"), None);
    assert_eq!(places::search("", 5).len(), 5);
}

#[test]
fn every_iana_zone_can_be_found() {
    for zone in chrono_tz::TZ_VARIANTS {
        assert!(places::all().iter().any(|p| p.zone == zone.name()), "{}", zone.name());
    }
    // Every row in the extra list names a real zone and country.
    let extra = include_str!("../data/cities.tsv").lines().filter(|l| !l.starts_with('#'));
    for row in extra {
        let columns: Vec<&str> = row.split('\t').collect();
        assert!(columns[2].parse::<chrono_tz::Tz>().is_ok(), "{row}");
        assert!(places::country_name(columns[1]).is_some(), "{row}");
    }
}
