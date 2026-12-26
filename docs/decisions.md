# Design decisions

## 1. Offsets come from macOS, not from `chrono-tz`

`chrono-tz` compiles its rules in. Release 0.10.4 has tzdata 2025b. When it was
compared with macOS (2026f) for 2026–2029, 15 of 597 zones differed. In December
2026 it shows Vancouver, Edmonton and Winnipeg one hour wrong, because their
rules changed in 2026.

Noonline therefore reads `/usr/share/zoneinfo`, which Apple updates separately
from macOS releases. `crates/core/src/tzif.rs` is the reader. `chrono-tz` still
supplies the list of identifiers, and its rules are the fallback if a file is
missing or damaged. A zone that is newer than `chrono-tz` cannot be chosen until
that crate, or its replacement, knows the name.

## 2. Two crates

`noonline-core` has all time, planning and configuration logic, forbids
`unsafe`, and does not depend on AppKit. `noonline` is the interface. The
compiler enforces the split, and core tests need no screen.

## 3. One timer that stops

A single one-shot timer is set for the next visible change: the next minute, or
the next second only while something on screen shows seconds. There is no timer
while the display is asleep. The rules are in `crates/core/src/ticker.rs`.

## 4. Wall-clock date pickers

Date pickers run in GMT and hold only the wall-clock value on screen. All zone
conversion goes through the core, so times skipped or repeated by daylight
saving behave the same everywhere: a skipped time moves on by the gap, and a
repeated time means the first occurrence.

## 5. Theme is set per window

The Light and Dark choice is applied to Noonline's own windows, not to the whole
application, so the menu bar text always follows the menu bar.

## 6. Seconds are drawn with layers, not with the title

Setting a status item's title makes AppKit measure and lay out the text several
times, redraw it, and take new snapshots of the item. Every second, that cost
0.8% CPU with three clocks and 2.8% with twenty. `ui/ticking_text.rs` draws the
text once and gives each digit a layer, so a tick only swaps small images.

The ordinary title is still used when seconds are off, with several displays
(the copies on other displays follow only the title), and with Increase Contrast
(macOS then picks other colours). The self-test compares both versions pixel by
pixel, because the layers have to imitate where and how AppKit draws.

The images are drawn again only when the menu bar changes between light and
dark, and laid out again only when the text, the font or the display's scale
changes. This matters because macOS changes the button's appearance four times
whenever it takes its snapshots of the item, once a minute, each time to a
variant of the same light or dark look. Drawing everything on each of those cost
17 ms a minute with three clocks and 104 ms with twenty.

The title is empty while layers show the text, so the text is given to
VoiceOver on every tick through the button's accessibility title.

The layers are placed where AppKit would put a title, and AppKit's answer to
that is only final once macOS has given the item its place in the menu bar: at
launch the status bar's window has no height, and the answer is 11.5 points too
low. So the item shows an ordinary title until that window has a height. After
that, every tick compares the button's size and that window's height with what
the text was placed for, once a minute AppKit is asked again, and on a
difference the text is measured again. Asking AppKit on every tick was tried
first and took about a tenth more instructions per tick; the comparison of
sizes costs nothing that could be measured. The first versions asked once, at
launch, and showed half-hidden text after every launch with seconds on. No test
could see that; a person looking at the menu bar did.

macOS's snapshots, which it shows during some transitions, are taken once a
minute, so their seconds can be up to 59 s old. Taking them every second was
measured at 0.7% CPU, nearly the cost of the ordinary title.

## 7. A closed popover is freed after ten seconds

Its views cost about 8 MB. Opening it again within ten seconds takes 9 ms;
after that it is built again, which takes about 65 ms, and 80 ms of CPU time
and 120 mJ more than opening a kept one. The planner is built only when its tab is
chosen, and the main menu when the first window opens.

Freeing at once would save nothing after those ten seconds and make an
accidental close slower to undo. Never freeing costs 4–8 MB for as long as the
app runs. A lifetime that adapts to how often the popover is opened was not
built: a rebuild is too cheap to be felt or to matter to the battery.

What the user would notice is kept in `App` while no popover exists: the tab,
the planned time, the selected clock and how far both lists are scrolled
(`ui/popover.rs`, `Place`).

## 8. `chrono` and `chrono-tz` stay for now

Both have been marked unmaintained since September 2026 (RUSTSEC-2026-0543 and
-0555). These are notices, not vulnerabilities. Checked on 25 December 2026:
`chrono` 0.4.46 was released on 10 December 2026; `chrono-tz` has had no release
since July 2025 and will get no new zone data; `jiff`, the suggested
replacement, reached 1.0 in November 2026.

The frozen zone data does not reach users, because of decision 1. `chrono-tz`
costs 1.2 MB of each architecture's 1.96 MB file, and no memory: its tables are
read-only pages that are never counted against the app. Replacing either crate
would change every date calculation for no gain in speed or memory, so it is
left for a change of its own. The same small program built with `jiff` is 0.48 MB
with macOS's zone files and 0.75 MB with its own copy, against 1.51 MB.

`chrono` is built with `now` instead of `clock`: the app asks macOS for the home
zone, so the crates behind `clock` were never used. This removed 26 entries from
`Cargo.lock` and left the built file the same size.
