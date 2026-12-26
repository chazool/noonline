# Changelog

Notable changes to Noonline are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-25

First public release.

### Added

- World clocks in the menu bar, with names or short labels, flags, date,
  seconds, UTC offset, 12- or 24-hour time and a choice of separators.
- A clock list with the difference from your time, day or night, and yesterday
  or tomorrow. Clocks can be reordered, pinned, renamed and removed.
- Search by city, country or IANA identifier.
- A meeting planner with a 24-hour timeline, working hours for each clock, and
  the best overlap.
- Quick actions to copy the time, every clock or the meeting times.
- Settings for launch at login, theme, import, export and restoring defaults.
- Time zone offsets read from the zone files that macOS keeps up to date.
- Seconds drawn with one layer per digit, so that a tick does not redraw the
  menu bar item.
- A self-test, screenshot and benchmark tools behind the `dev-tools` feature.

[1.0.0]: https://github.com/chazool/noonline/releases/tag/v1.0.0
