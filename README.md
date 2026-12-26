# Noonline

[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
![macOS 13 or later](https://img.shields.io/badge/macOS-13%2B-lightgrey.svg)
![Rust 1.88 or later](https://img.shields.io/badge/Rust-1.88%2B-orange.svg)

An ultra-lightweight, native macOS menu bar world clock built with Rust.

Noonline shows the time in the places you work with, and has a planner that
finds a meeting time across them. It is drawn with AppKit, works offline, and
uses about 14 MB of memory and 0.01% of one CPU core while it sits in the menu
bar ([measured](#performance)).

`🇱🇰 Colombo 15:30 | 🇨🇦 Toronto 06:00 | 🇦🇪 Dubai 14:00`

| Clocks | Planner |
| --- | --- |
| ![Clocks](docs/screenshots/clocks-light.png) | ![Planner](docs/screenshots/planner-light.png) |
| ![Clocks, dark](docs/screenshots/clocks-dark.png) | ![Planner, dark](docs/screenshots/planner-dark.png) |

<details><summary>Settings and editing</summary>

![General settings](docs/screenshots/settings-general-light.png)
![Menu bar settings](docs/screenshots/settings-menu-bar-dark.png)
![Add a clock](docs/screenshots/add-clock-light.png)
![Edit a clock](docs/screenshots/edit-clock-light.png)

</details>

The app draws these images itself (see [Testing](#testing)), so they leave out
the popover's arrow and translucency.

## Features

- **Menu bar:** any number of clocks, with names or short labels, flags, date,
  seconds, UTC offset, 12- or 24-hour time and four separators.
- **Clocks:** local time and date, UTC offset, difference from your time,
  day or night, and yesterday or tomorrow. Drag to reorder, pin, rename, remove.
- **Search:** by city, country or IANA identifier.
- **Planner:** choose a reference zone, date and time, or drag along a 24-hour
  timeline. It shows working hours, day and night, date changes and the best
  overlap, and marks times that fall at night for someone.
- **Working hours:** a default, plus different hours and days for any clock.
  Shifts may run past midnight.
- **Quick actions:** right-click the menu bar item to copy the time, every clock
  or the meeting times.
- **Settings:** launch at login, theme, import, export and restore defaults.

### Keyboard

| Where | Keys |
| --- | --- |
| Clock list | ↑ ↓ select, Return edit, Delete remove, ⌘C copy, ⌥↑ ⌥↓ move |
| Timeline | ← → 15 minutes, ⇧← ⇧→ one hour |
| Add Clock | type to search, ↑ ↓ choose, Return add, Esc cancel |
| Anywhere in Noonline | ⌘N add clock, ⌘, settings, ⌘W close, ⌘Q quit |

## macOS compatibility

| | |
| --- | --- |
| Minimum version | macOS 13 (Ventura) |
| Processors | Apple silicon and Intel; `scripts/build-app.sh --universal` builds for both |
| Tested on | macOS 27.2.1, Apple silicon |
| Intel build | Tested with Rosetta on the same Mac, not on an Intel Mac |
| macOS 13 to 26 | **Not tested** |

[What has been tested](#what-has-been-tested) has the details.

## Install

1. Download `Noonline-1.0.0.dmg` from the
   [latest release](https://github.com/chazool/noonline/releases/latest), open
   it and drag Noonline to Applications.
2. Open it. It appears in the menu bar and has no Dock icon.

The download is not notarized by Apple, so macOS blocks it the first time it is
opened. Try to open it once, then allow it in **System Settings › Privacy &
Security › Open Anyway**. An app that you build yourself runs on the Mac that
built it without this step.

### Build from source

You need the Xcode Command Line Tools (`xcode-select --install`) and Rust 1.88
or later.

```sh
git clone https://github.com/chazool/noonline.git
cd noonline
scripts/build-app.sh
open dist
```

Drag `Noonline.app` from `dist` to Applications. `scripts/build-dmg.sh` then
packs the app into `dist/Noonline-1.0.0.dmg`.

### Uninstall

Turn off **Launch Noonline at login**, quit, and move the app to the Trash. To
remove its data as well, delete:

- `~/Library/Application Support/Noonline`
- `~/Library/Logs/Noonline`
- `~/Library/Preferences/app.noonline.Noonline.plist`

## Build

A universal build needs both targets:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

| Task | Command |
| --- | --- |
| Debug build and run | `cargo run -p noonline` |
| Optimised binary only | `cargo build --release` |
| Optimised app for this Mac | `scripts/build-app.sh` |
| Universal app | `scripts/build-app.sh --universal` |
| Disk image, after either of those | `scripts/build-dmg.sh` |
| Redraw the icon | `scripts/make-icon.sh` |

Results go to `dist/`. "Launch at login" works only from the app bundle, not
from `cargo run`.

`NOONLINE_CONFIG_DIR` moves settings and logs to another directory.
`NOONLINE_LOG=debug` logs every refresh.

### Sign and notarize

This needs a paid Apple Developer account and has not been tried with this
project yet.

```sh
export SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)"
scripts/build-app.sh --universal
scripts/build-dmg.sh
xcrun notarytool store-credentials noonline   # once; asks for your details
xcrun notarytool submit dist/Noonline-1.0.0.dmg --keychain-profile noonline --wait
xcrun stapler staple dist/Noonline-1.0.0.dmg
```

`notarytool` and `stapler` come with full Xcode. The scripts turn on the
hardened runtime, which notarization requires. The app needs no entitlements.

## Architecture

```text
crates/core   noonline-core: no AppKit, no unsafe code
  zone, tzif    time zone lookup and conversion
  clock         what one clock reads
  planner       working hours, overlap, timeline
  ticker        when to redraw; sleep and wake
  config, store settings, validation, files
  places        city and country search
  format        all displayed text

crates/app    noonline: the macOS app
  app           lifecycle and the only place where state changes
  platform/     notifications, timer, login item, dialogs, logging
  ui/           menu bar item, ticking text, popover, planner, settings
```

A change goes through `App::update`, which validates it, saves it and refreshes
the views. The reasons behind the main choices are in
[docs/decisions.md](docs/decisions.md).

## Technology

| | |
| --- | --- |
| Language | Rust, 2024 edition, 1.88 or later |
| Interface | AppKit, called through [`objc2`](https://github.com/madsmtm/objc2) and its framework crates. No web view and no cross-platform toolkit |
| Menu bar seconds | Core Animation layers (`objc2-quartz-core`) |
| Launch at login | `SMAppService` (`objc2-service-management`) |
| Time | `chrono`; offsets from the zone files that macOS keeps up to date, with `chrono-tz` for the list of zones and as a fallback |
| Settings | `serde` and `serde_json` |
| Logging | `tracing` |
| Build | Cargo workspace; release profile with `opt-level = "s"`, fat LTO, one codegen unit and `panic = "abort"` |

The release binary is 1.96 MB for each processor type.

## Testing

```sh
cargo test --workspace
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo run --release -p noonline-core --example offsets | scripts/verify-zones.py
```

The last command compares every zone's offsets, every three hours for four
years, with Python's own time zone code.

Two more commands drive the running app. They use its real controls, so leave
the Mac alone for a few seconds; another app taking the focus closes the popover
and fails the test.

```sh
export NOONLINE_CONFIG_DIR=$(mktemp -d)
cargo run -p noonline --features dev-tools -- --self-test
cargo run -p noonline --features dev-tools -- --screenshots docs/screenshots
```

### What has been tested

| | Status |
| --- | --- |
| macOS 27.2.1, Apple silicon | Tested |
| Intel build | Tested with Rosetta on the same Mac, not on an Intel Mac |
| macOS 13 to 26 | **Not tested.** 13.0 is the build's minimum version |
| Launch at login | Adding and removing the login item is tested by a script (`--scenario login-item`, run inside the app bundle). Starting at a real login is **not tested** |
| Import and export panels | **Not tested** by a person or a script |
| Several displays | **Not tested**; the switch to the ordinary title is |
| Dragging rows with a mouse | **Not tested**; the code behind reordering is |
| VoiceOver | **Not tested** by ear. The self-test checks that every control has a name and that the menu bar text is passed on every second |
| Opening and closing the popover 1,000 times | Tested: no growth, no leaks |
| The real menu bar on screen | Looked at once by a person, which found text half hidden after a launch with seconds on. That is fixed and tested by pixels, and the fixed build was looked at again: right. Other things that only eyes can check may remain |

## Performance

Measured on an M1 Max with macOS 27.2.1, release build.
[docs/performance-audit.md](docs/performance-audit.md) and
[docs/performance-audit-phase-3.md](docs/performance-audit-phase-3.md) have the
method, the causes and what could not be improved. The numbers below are from
25 December 2026.

| | Measured |
| --- | --- |
| Launch | 0.12 s; 0.36 s for a copy that has never run |
| CPU, seconds off | 0.01% |
| CPU, seconds on | 0.09% with one or two clocks, 0.10% with three |
| Memory, never opened | 14 MB; 15 MB with seconds on |
| Memory, popover or settings open | 35–37 MB; planner 52 MB |
| Memory, 10 s after closing the popover | 28 MB; 40 MB after heavy use |

Opening the popover or planner briefly takes 60–136 MB, mostly graphics buffers
that macOS takes back.

With several displays, or with Increase Contrast on, seconds use the ordinary
menu bar title and about 1.2% CPU.

CPU shares are for one copy on an otherwise quiet Mac, which is the highest they
get: while the Mac is busy, its cores run faster and the same work takes less
CPU time. Compare only runs made in the same state.

```sh
scripts/bench.py dist/Noonline.app/Contents/MacOS/noonline warm idle:2 ticking:2
scripts/energy.py new=dist/Noonline.app/Contents/MacOS/noonline:2:1
scripts/soak.py dist/Noonline.app/Contents/MacOS/noonline --log soak.jsonl --hours 24
```

`energy.py` also reads the processes that draw the menu bar, the GPU and the
battery, to show that a saving in the app is not paid for elsewhere. `soak.py`
is a long run through sleep and wake; `--summary` reads its log.

## Privacy and security

- No network code, accounts, analytics or special permissions.
- Settings and logs stay in your Library folder. Logs hold no clock names or
  places.
- Imported files are limited to 1 MB and fully checked before anything changes.
- A settings file that cannot be read is kept, not overwritten.
- `noonline-core` forbids `unsafe`. In the app it is needed to call AppKit and to
  define Objective-C classes. Each block has a `SAFETY` comment, and Clippy fails
  the build without one.

`cargo audit` on 25 December 2026 found no known vulnerabilities in 54
dependencies. It gave two warnings: `chrono` (RUSTSEC-2026-0543) and `chrono-tz`
(RUSTSEC-2026-0555) are **no longer maintained**, so future problems in them may
not be fixed. Noonline does not use `chrono-tz` rules when macOS has its own.

## Known limitations

- macOS hides menu bar items that do not fit, for example beside the notch. Use
  short labels or fewer clocks. Opening Noonline again shows Settings.
- With seconds on, the copy of the item that macOS shows during some
  transitions is renewed once a minute, so its seconds can be up to a minute
  old. Minutes and hours are always right.
- Day and night mean 06:00–18:00 and 18:00–06:00, not the real sunrise.
- "Night" in the planner means 22:00–07:00 and cannot be changed.
- The interface is in English only.
- The city list has one or more cities per zone plus about 190 large ones. For
  other places, add the nearest city and rename it.

## Roadmap

- Replace `chrono` and `chrono-tz` with maintained crates.
- Test on macOS 13 to 26 and on an Intel Mac.
- Real sunrise and sunset.
- Translations.

## Contributing

Bug reports and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md)
has the set-up, the checks to run and the project's rules. Everyone taking part
is expected to follow the [code of conduct](CODE_OF_CONDUCT.md). Report security
problems privately, as [SECURITY.md](SECURITY.md) describes. Changes are listed
in [CHANGELOG.md](CHANGELOG.md).

## Licence

Noonline is released under the [MIT licence](LICENSE).

The crates it is built with, and the time zone tables in `crates/core/data`
(`zone.tab`, `iso3166.tab`, from the public-domain IANA database), keep their
own licences. [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) lists them.
