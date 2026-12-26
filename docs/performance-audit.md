# Noonline performance audit

25 December 2026, version 1.0.0. For maintainers of this project.

> **Continued and corrected in
> [performance-audit-phase-3.md](performance-audit-phase-3.md).** Three things
> below are not what they seemed. "The same picture on screen" was not true
> after a launch with seconds on: the text then sat 11.5 points too low and
> was half hidden, until a person looked at the menu bar in phase 3 (section 9
> there; fixed). "Opened and closed 100 times" was 50 times:
> the popover closes more slowly than the test assumed. And the CPU tables come
> from up to ten copies running at the same time. That compares old and new
> fairly, but a Mac that busy runs its cores faster, so every copy's CPU share
> is lower than that of one copy on a quiet Mac. One copy alone, with one clock
> and seconds, measured 0.09–0.12% for this version and 1.2–1.3% for the old one.

## Summary

Showing seconds now uses about a tenth of the CPU it did, and one sixteenth of
the energy, with the same picture on screen. Idle memory and launch improved a
little. Three targets are still missed, mostly because of what macOS itself uses.

| | Before | After | Target | |
| --- | --- | --- | --- | --- |
| CPU, seconds on, 3 clocks | 0.80% | **0.09%** | ≤ 0.3% | Met |
| CPU, seconds on, 20 clocks | 2.81% | **0.23%** | ≤ 0.3% | Met |
| CPU, seconds off | 0.013% | 0.014% | ≤ 0.03% | Met before and after |
| Memory, never opened | 15.5 MB | 14.0 MB | ≤ 15 MB | Met |
| Cold launch | 376 ms | 361 ms | ≤ 500 ms | Met before and after |
| Warm launch | 137 ms | 127 ms | ≤ 100 ms | **Missed**; an empty app takes 113 ms |
| Memory, popover closed again | 36.5 MB | 28.8 MB | ≤ 20 MB | **Missed** |
| Memory, one window open | 28–52 MB | 28–52 MB | ≤ 50 MB | Met, except planner at 51.7 MB |
| Memory, every window open | 66.7 MB | 63.9 MB | ≤ 50 MB | **Missed** |

All numbers are measured medians unless marked as estimates. CPU is a share of
one core.

## Method

- **Machine:** M1 Max, 32 GB, macOS 27.2.1 (26B131), one built-in display, on
  battery. Rust 1.100.1. "Before" is a frozen copy of the earlier source and its
  release build.
- **`scripts/bench.py`** reads the kernel's own counters (`proc_pid_rusage`): CPU
  time, wakeups, energy and memory footprint. It splits each run into ten parts,
  so that a disturbance shows up.
- **CPU:** old and new ran at the same time for 60 s, with 1, 3, 5, 10 and 20
  clocks.
- **Launch:** old, new and an empty Swift menu bar app took turns in random
  order; 25 warm and 12 cold launches each. "Cold" means a fresh copy of the app,
  not a restarted Mac. It ends when the menu bar text is set.
- **Memory:** `footprint`, `vmmap`, `heap` and `leaks`.
- **Causes:** `sample`, timestamps around each launch stage, and small Swift
  prototypes that isolate one behaviour of macOS.

Launch times changed by up to 40% between sessions, so only runs that took turns
are compared.

**Not available:** Instruments (needs full Xcode) and `powermetrics` (needs
administrator rights). GPU use was therefore not measured, and energy is the
kernel's estimate for the process, without the system's own drawing.

## How the app works

One process, one thread of its own, no polling. A single one-shot timer
(`platform/timer.rs`, `OneShot::set`) wakes for the next visible change and stops
while the display sleeps (`crates/core/src/ticker.rs`, `Ticker::handle`). Each
wake-up formats the text and updates the menu bar item, and the popover if it is
open (`app.rs`, `App::handle` and `redraw`).

This design was already sound. Formatting, time zone lookup, settings and
logging were too small to matter, and were left alone.

## Causes and changes

Paths are inside `crates/app/src`.

### 1. Setting the title every second (P1, CPU)

**Where:** `ui/status_item.rs`, `StatusItem::update`.

**Cause:** `setTitle:` makes AppKit measure the item, lay out the text several
times, redraw it, and take new snapshots of two hidden copies that it shows while
Spaces change. Prototypes with the same text showed that any redraw costs this:

| How the text is updated each second (5 clocks) | CPU |
| --- | --- |
| Title | 0.95% |
| Title, fixed width | 0.93% |
| Image | 1.13% |
| Custom drawing | 0.92% |
| Swapping digit layers | **0.05%** |

**Change:** new `ui/ticking_text.rs`. `TickingText::rebuild` draws the text once;
`update_digits` swaps only the digits that changed. Once a minute
`StatusItem::tick` redraws the button, which refreshes the snapshots. A prototype
confirmed that they stay out of date without this and are right with it.

`can_draw_ticks` in `app.rs` keeps the ordinary title with several displays or
Increase Contrast.

### 2. The popover was never freed (P1, memory)

**Where:** `app.rs`, `App::popover`, a `OnceCell` that lived until quit;
`ui/popover.rs`, `Popover::new`, which also built the planner every time.

**Change:** `App::popover_closed` frees it 10 s after closing.
`Popover::planner` builds the planner when its tab is first chosen.

**Cost:** the first opening after that takes 65 ms (43–132) instead of 9 ms. The
chosen tab and planned time are kept, but the selected row is not.

### 3. The main menu was built at launch (P2, launch and memory)

**Where:** `ui/menus.rs`, `install_main_menu`, called from `App::start`.

**Cause:** it took 9.7 ms and 1.4 MB, but only gives windows their keyboard
shortcuts.

**Change:** `App::need_main_menu` builds it when the first window opens.

### Tried and not kept

| Idea | Result |
| --- | --- |
| Popover without animation | 51.2 instead of 51.5 MB. Not worth losing it |
| 8-bit colour for the timeline | No change. Its layer already was; the 16-bit buffer belongs to Core Animation |
| Lower colour depth for the popover window | No change |
| Other Cargo profiles | See below |
| Forcing the allocator to give memory back | Ruled out: it changes the number, not the need |

## CPU and energy

Old and new at the same time, 60 s:

| | CPU before | CPU after | Wakeups/s | Energy (kernel estimate) |
| --- | --- | --- | --- | --- |
| Seconds on, 1 clock | 0.734% | 0.067% | 8.5 → 1.1 | 5.5 → 0.23 mW |
| 3 clocks | 0.797% | 0.085% | 8.2 → 1.1 | 7.0 → 0.44 mW |
| 5 clocks | 0.853% | 0.093% | 8.2 → 1.1 | 8.6 → 0.68 mW |
| 10 clocks | 1.595% | 0.126% | 6.8 → 1.1 | 13.5 → 1.7 mW |
| 20 clocks | 2.812% | 0.229% | 6.1 → 1.1 | 31.3 → 5.4 mW |
| Seconds off, 1 clock | 0.013% | 0.010% | 0.2 → 0.2 | 0.09 → 0.08 mW |
| 3 clocks | 0.013% | 0.014% | 0.2 → 0.2 | 0.11 → 0.11 mW |
| 5 clocks | 0.013% | 0.012% | 0.2 → 0.2 | 0.13 → 0.13 mW |
| 10 clocks | 0.017% | 0.016% | 0.2 → 0.2 | 0.19 → 0.19 mW |
| 20 clocks | 0.043% | 0.038% | 0.2 → 0.2 | 0.50 → 0.64 mW |

Earlier runs of the old version showed up to 1.4% with three clocks. The table
uses the lower, side-by-side number.

What is left with seconds on is mostly the redraw once a minute. A typical 6 s
without one uses 0.05–0.07%.

## Memory

| Footprint in MB (highest point) | Before | After |
| --- | --- | --- |
| Clocks tab open | 42.1 (70) | 37.6 (62) |
| Planner open | 51.6 (104) | 51.7 (105) |
| Settings open | 34.5 (35) | 34.9 (35) |
| Add Clock open | 27.7 (28) | 28.5 (29) |
| Everything open | 66.7 (91) | 63.9 (89) |
| Popover closed | 36.5 (65) | 28.8 (62) |
| Opened and closed 100 times | 36.7 (66) | 28.2 (63) |
| Popover and planner used 5 times, then closed | 44–45 | 40 (136) |
| Seconds on, 3 clocks | 15.5 (17) | 16.3 (19) |
| Seconds on, 10 clocks | 18.7 (24) | 19.5 (26) |
| Seconds on, 20 clocks | 22.3 (31) | **26.8 (36)** |

The last lines are the price of the CPU saving: the drawn digits are kept in
memory.

**No leaks.** `leaks` found 0 bytes before and after. After closing, `heap`
found no popover, table or timeline left. Building the popover 30 times
ended at 29.8 MB. Old memory use was retention, not a leak.

**Why 20 MB after closing is out of reach.** An empty Swift popover, opened and
closed, leaves 19 MB. One with this kind of content leaves 23 MB. Noonline adds
its menu bar text and time zones. In the heaviest case, 12 of the 40 MB are live
data, nearly all of it AppKit's, and 12 MB are gaps that the allocator keeps.
It did not change over the next 40 s.

**Why the planner needs 52 MB.** 8.8 MB is macOS's background for the popover and
3.8 MB is Core Animation's buffer for the scroll area. The app controls neither.
The short peaks are older copies of these buffers.

## Launch

| Stage, median of 10 | ms |
| --- | --- |
| macOS loads the program | 16 |
| `NSApplication` is created | 55 |
| AppKit starts, until it calls the app | 16 |
| Status item is created | 22 |
| Main menu (now later) | 9.7 |
| Settings, logging, notifications, first text | 2.4 |

The app's own work is about 2 ms. An empty Swift app needs 113 ms, so 100 ms
cannot be reached on this machine under these conditions. The 14 ms difference in
cold launch is smaller than the spread (291–410 ms) and is not claimed as a gain.

## Build settings

Launch and CPU did not differ beyond noise (84–90 ms, 0.105–0.114%), so size
decides. **The existing profile stays.**

| Profile, Apple silicon only | Size |
| --- | --- |
| `s`, fat LTO, abort, stripped (**current**) | 1.96 MB |
| `z` | 1.88 MB |
| `2` / `3` | 2.08 / 2.12 MB |
| Thin LTO / no LTO, 16 units | 2.19 / 2.28 MB |
| `panic = "unwind"` | 2.06 MB |
| Not stripped | 2.37 MB |
| `3` with `target-cpu=apple-m1` | 2.12 MB |

The universal app grew by 50 KB. Three small `objc2` crates were added for Core
Animation: `objc2-quartz-core`, `objc2-core-graphics` and, through it,
`objc2-io-surface`.

## Regression tests

| Check | Result |
| --- | --- |
| `cargo test`: zones, daylight saving, formatting, planner, settings | 43 passed |
| Clippy with and without `dev-tools`, `cargo fmt --check` | Clean |
| `verify-zones.py` | 6,992,064 offsets, 0 differences |
| Self-test on Apple silicon | 39 steps passed |
| Self-test, Intel build under Rosetta | 39 steps passed |
| Windows in light and dark | Same sizes; two of 16 images looked at |
| Universal app and disk image | Built, signature valid (ad hoc) |
| `cargo audit` | 0 vulnerabilities, 2 unmaintained crates as before |
| One hour of running | No growth, 0 leaks (below) |

One hour of the final app, two copies with 3 clocks, sampled every 2 minutes:

| | CPU, average | Wakeups/s | Footprint, minute 2 → 60 |
| --- | --- | --- | --- |
| Seconds on | 0.129% | 1.1 | 15.3 → 15.4 MB |
| Seconds off | 0.019% | 0.1 | 14.0 → 14.3 MB |

Other tests ran on the Mac for the first quarter of that hour. The CPU share is
higher than in the 60 s comparison, but inside both targets.

New self-test steps:

- The ticking text matches the ordinary title: four texts, light and dark,
  pressed and not. The largest difference is 1 of 255. This test found two real
  mistakes during development, in digit position and in colour.
- The ordinary title comes back with a second display (simulated), and VoiceOver
  text is set.
- The popover is freed, and opens again on the same tab.
- There is no main menu until a window needs it.

Run the self-test with nothing else taking the focus, or it fails.

## Limits

- **Look at it once:** the pixel test compares what the views draw. Nobody has
  yet compared the real menu bar on screen, as screen recording was not allowed.
- **Several displays** were only simulated. That case uses the old way, at the
  old CPU cost.
- **Not tested:** launch at login, a real sleep and wake (only its
  notifications), Intel hardware, macOS 13 to 26, and 8 to 24 hours of running.
- `ticking_text.rs` imitates how AppKit places and colours a title. A new version
  of macOS could change that; the self-test would show it.

## Recommendations

1. Run the self-test on every new major version of macOS.
2. Test with a second display before relying on it.
3. Measure 24 hours with `bench.py ... ticking:3 --seconds 86400`.
4. Look at GPU use in Instruments if full Xcode is available.
5. Replace `chrono` and `chrono-tz`, which are no longer maintained. This is about
   safety, not speed.
