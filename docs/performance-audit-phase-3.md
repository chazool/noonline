# Noonline performance audit, phase 3

25 December 2026, version 1.0.0. For maintainers of this project.

This continues [performance-audit.md](performance-audit.md) ("phase 2"), whose
final numbers are the baseline here. "Phase 2" below means a frozen copy of that
source and its release build, measured again next to the new build.

## Summary

One change carries this phase. Once a minute, the menu bar text with seconds
was being measured and drawn four times over, because of how macOS takes its
snapshots of a menu bar item. It is now drawn only when the menu bar changes
between light and dark. With twenty clocks that takes CPU from 0.27% to 0.10%
and the app's energy from 4.9 to 0.29 mW; with three clocks from 0.10% to
0.07% and from 0.54 to 0.18 mW.

**One defect was found by a person looking, and it dates from phase 2.** After
every launch with seconds on, the menu bar text sat 11.5 points too low, so
that only its upper half showed. A screenshot from the user showed it on
25 December 2026; no test had. It is fixed, and a test now launches that way
(section 9). The user has since looked at the fixed build in the menu bar and
found it right.

Everything else that the brief asked about was measured, and most of it was
left alone, because what remains belongs to macOS or would save about 1%.
Two of the ten targets are met and one sits on the line. The targets were set
as aims, and each miss is explained in the section named.

| Target | Phase 2 | Phase 3 | | Section |
| --- | --- | --- | --- | --- |
| CPU, seconds on, 3 clocks ≤ 0.07% | 0.097% | **0.072%** | Just missed | 1 |
| CPU, seconds on, 20 clocks ≤ 0.20% | 0.268% | **0.102%** | Met | 1 |
| CPU, seconds off, 20 clocks ≤ 0.03% | 0.038% | 0.039% | Missed, unchanged | 1 |
| Memory, never opened ≤ 14 MB | 14.1 MB | 14.1 MB | At the line, unchanged | 5 |
| Memory, seconds on, 20 clocks ≤ 22 MB | 26.3 MB | **23.9 MB** | Missed | 2 |
| Memory, popover closed again ≤ 25 MB | 28.2 MB | 28.3 MB | Missed: what macOS keeps | 5 |
| Memory, planner ≤ 50 MB | 51.8 MB | 51.6 MB | Missed: what macOS uses | 4 |
| Memory, every window open ≤ 60 MB | 64.4 MB | 64.0 MB | Missed: what macOS uses | 4 |
| Warm launch ≤ 120 ms | 126 ms | 122 ms | Missed; an empty app takes 104 ms | below |
| No leaks, no unbounded growth | | 0 leaks; flat over 1,000 opens | Met so far; 24 hours still running | 8 |

Both columns were measured again in this phase, in the same runs. The CPU and
menu bar memory rows use phase 2's method, several copies at once. One copy
alone on a quiet Mac shows a higher CPU share for every version (0.09% for
phase 3 with one or two clocks); see Method. Twenty clocks cannot be displayed
in any menu bar, so those rows describe a stress case. The memory rows are what
the app settles at. For a second or two while the popover opens or changes
size it takes more, up to 136 MB in the tests, nearly all of it graphics memory
for the animation (section 4).

**Kept**

1. The minute redraw (section 1), and the fix for where the text sits after a
   launch (section 9).
2. A rebuilt popover comes back with the same clock selected and both lists
   scrolled as they were (section 5).
3. Unused dependency features removed: 26 fewer packages in `Cargo.lock`, the
   same program (section 7).
4. New measuring tools and tests: `scripts/energy.py`, `scripts/soak.py`, new
   self-test steps and scenarios (section 8).

**Measured and not kept:** a reused timer, snapshots every second, layers for
seconds off, a digit atlas, fewer digit positions, an optimised path for
several displays, an own 8-bit timeline buffer, opting out of responsive
scrolling, freeing the popover at once or never or adaptively, freeing the
hidden planner, replacing `chrono` now. Each has its numbers below.

**The most promising thing found is not in this build.** Letting the render
server step the seconds would let the app sleep for the whole minute: a
prototype used 0.002% CPU instead of 0.054%. It needs someone to look at the
menu bar, which was not possible here (section 1 and Recommendations).

**Corrections to phase 2.** Its ticking text was displayed half cut off after a
launch with seconds on (section 9). Its "100 open and close cycles" were 50
(section 5).
Its CPU shares are those of several copies on a busy Mac, and its "26.8 against
22.3 MB" overstated what the digit images cost (sections 1 and 2).

**Launch**, 25 warm and 12 cold launches of each, taking turns:

| | Phase 2 | Phase 3 | Empty Swift app |
| --- | --- | --- | --- |
| Warm, median (range) | 126 ms (103–145) | 122 ms (103–137) | 104 ms (79–120) |
| Cold, median (range) | 363 ms (301–393) | 355 ms (322–392) | |

Nothing in this phase touched launch, and the differences are inside the
spread. An app that does nothing needs 104 ms here, so 120 ms leaves 16 ms for
everything Noonline does; it takes 18.

## Method

The machine is the same: M1 Max, 32 GB, macOS 27.2.1, one built-in display with
a notch, on battery, Rust 1.100.1. Three things about measuring were learned in
this phase, and they change how every number should be read.

**1. macOS displays a menu bar item only if it has room.** The room is what is
left between the notch and the other items: about 345 pt on this Mac on the day
of the test. Noonline with one or two clocks and seconds fits (138 pt a clock).
Three clocks (414 pt) do not: the item ends up behind the notch, or, if there is
no room at all, on a window off every screen. Twenty clocks (2,757 pt) are wider
than the screen. The app keeps working in those states, so its cost can be
measured, but the user sees nothing. The tables say "displayed" or "not
displayed". For one clock, being displayed or behind the notch made no clear
difference to the app's own cost (0.081% and 0.094% CPU, one window each).

**2. Two copies cannot both be displayed.** Phase 2 ran old and new at the same
time. That is fair to both, but at most one of them was on screen. Displayed
numbers here come from one copy at a time, taking turns.
`scripts/bench.py` now works that way too.

**3. The CPU share of a small job depends on what else the Mac is doing.** A
tick is under a millisecond of work. On a quiet Mac it runs on a slow, frugal
core setting; while something else is busy, the cores run faster, and the same
tick takes less CPU time and more energy. During a build, the new app's share
fell from 0.06–0.08% to 0.03% while its energy rose from 0.13–0.26 mW to
0.37 mW. Only numbers taken in the same state can be compared, and a quiet
Mac gives the *highest* CPU share. The scripts now print the load and whether
the keyboard or pointer was used.

**Tools.** `scripts/bench.py` (kernel counters for one copy),
`scripts/energy.py` (new: the copy and the processes that draw the menu bar,
GPU use, power of the whole Mac), `scripts/soak.py` (new: a long run under
everyday conditions), `sample`, `vmmap`, `heap`, `leaks`, `malloc_history`, and
small Swift prototypes that isolate one behaviour of macOS.

**Not available:** Instruments (needs full Xcode), `powermetrics` and `dtrace`
(need administrator rights, which a guard on this Mac refuses), and screen
capture (not permitted). A second display, a non-Retina display, an Intel Mac
and other versions of macOS were not at hand.

## 1. The redraw at each minute

**Kept. This is the main change of this phase.**

With seconds on, the app changes one or two small images a second. Once a
minute it also asks macOS to redraw the item, so that the snapshots macOS keeps
of every menu bar item stay current. In phase 2 that minute cost far more than
it should: 17 ms with three clocks and 104 ms with twenty.

`sample` showed why. To take its snapshots (`-[NSStatusItem _updateReplicants]`
in the samples), AppKit sets the button's appearance four times: on a dark menu
bar to dark, vibrant dark, dark and vibrant dark again. `ticking_text.rs`
answered every one of those by laying out the whole text and drawing every
image again. Of 1,703 samples taken during such minutes with twenty clocks,
1,685 were in that work.

A title has only two looks, one for a light and one for a dark menu bar: the
vibrant and plain variants of each give the same pixels, which the self-test
checks. So the text now:

- draws its images again only when the menu bar changes between light and dark
  (`TickingText::viewDidChangeEffectiveAppearance`, `paint`, `is_dark`);
- measures and lays out again only when the text, the font or the display's
  scale changes (`viewDidChangeBackingProperties`, `rebuild`).

Phase 2 → phase 3. Eight copies at once, as phase 2 was measured: four
settings of each build, both as app bundles, two rounds of 60 s, nobody at the
Mac. None of these items was displayed (see Method).

| | CPU | Energy | Memory | Highest memory |
| --- | --- | --- | --- | --- |
| Seconds on, 3 clocks | 0.097% → 0.072% | 0.54 → 0.18 mW | 15.8 → 15.3 MB | 18.2 → 16.4 MB |
| Seconds on, 20 clocks | 0.268% → 0.102% | 4.87 → 0.29 mW | 26.3 → 23.9 MB | 38.0 → 30.2 MB |
| Seconds off, 3 clocks | 0.014% → 0.012% | 0.17 → 0.17 mW | 14.1 → 14.1 MB | 14.7 → 14.6 MB |
| Seconds off, 20 clocks | 0.038% → 0.039% | 0.70 → 0.70 mW | 21.8 → 21.3 MB | 25.0 → 23.9 MB |

Seconds off is the control: nothing changed there, and nothing moved.

One copy at a time on a quiet Mac, 60 s windows taking turns, medians of two
or three windows:

| Seconds on | Original (title) | Phase 2 | Phase 3 |
| --- | --- | --- | --- |
| 1 clock, displayed | 1.227%, 3.58 mW | 0.102%, 0.25 mW | 0.091%, 0.12 mW |
| 2 clocks, displayed | 1.190%, 4.99 mW | 0.114%, 0.36 mW | 0.085%, 0.12 mW |
| 3 clocks, not displayed | | 0.134%, 0.45 mW | 0.097%, 0.14 mW |

These shares are higher than in the first table, for the reason given under
Method: alone on a quiet Mac, the same tick takes more CPU time. The order and
the ratios agree. Single windows of phase 3 with one clock ranged from 0.071%
to 0.091%. Running the same build from its app bundle or as a bare program made
no difference to CPU (0.079% and 0.083%); the bundle adds about 1 MB of memory.

What remains at the minute is AppKit's own snapshot work, about 5–6 ms each
time. What remains each second is about 0.45 ms on the main thread: a third of
it is Core Animation sending the change, a fifth is setting the next timer.

**Tests.** Two new self-test steps count how often the text is drawn: not at
all when the appearance changes to a variant of the same look, once when it
changes between light and dark, and not at all during a real snapshot by macOS.
With the fix taken out, the first of them fails (4 drawings where 2 are
expected). The pixel comparison with the ordinary title now also keeps one text
in use across appearance changes, which covers drawing again, changing a digit
afterwards and laying out again.

**VoiceOver.** While layers show the text, the button's title is empty. The
text is now given to the accessibility title on every tick, not only each
minute, and the self-test checks it after every update.

**Snapshots.** macOS shows its snapshots during some transitions. They are
taken once a minute, so the seconds in one can be up to 59 s old; minutes and
hours are always right. Taking them every second was measured: 0.69% CPU with
three clocks and 1.0% with twenty, almost what the ordinary title costs (0.80%
and 2.8%). That would give the saving back, so it was not done.

### Tried and not kept

| Idea | Measured | Why not |
| --- | --- | --- |
| Keep one timer and move its fire date, instead of a new timer each tick | 0.0677% → 0.0633% CPU, the same in three pairs of runs | 6% of a small number, for a timer whose state would be harder to reason about |
| Snapshots every second | 0.69% CPU (3 clocks) | See above |
| The layer path for seconds off, to save the title update each minute | 20 clocks, hidden: about 24 ms a minute, 0.04% CPU | Only matters with more clocks than any menu bar can display |
| Let the render server change the seconds by itself (a discrete Core Animation keyframe animation), so that the app sleeps for the whole minute | Prototype item: 0.054% → 0.002% CPU, 1.06 → 0.10 wakeups a second, 0.057 → 0.004 mW. No change seen in the window server (9.6% → 9.2%), GPU (3.1% → 3.0%) or MenuBarAgent | Promising, but not in this phase. Nobody could look at the result on the real menu bar, and VoiceOver would no longer be told every second. See section 6 and Recommendations |

## 2. Memory of the drawn digits

Phase 2 reported 26.8 MB with twenty clocks and seconds, against 22.3 MB for
the old title. About half of that difference was not the kept images. It was
the drawing described above: four complete sets of new images every minute,
with the old sets freed a little later. With that gone, twenty clocks with
seconds use 23.9 MB (26.3 MB for phase 2 in the same run), and the highest point
fell from 38.0 to 30.2 MB. The same twenty clocks without seconds, which use
the ordinary title, take 21.3 MB. So the layers now cost about 2.5 MB at twenty
clocks and 1.2 MB at three (15.3 against 14.1 MB). The 22 MB aimed for is
missed by 1.9 MB.

What a twenty-clock item holds, from `malloc_history` and `vmmap`:

| Owner | What | Size |
| --- | --- | --- |
| AppKit | 7 buffers of the whole item (5,514 × 44 pixels): 4 for its two snapshots, 2 Core Animation backing stores, 1 surface | 7 × 960 KB |
| App | The text without its digits, drawn once | 960 KB (61 KB with 3 clocks) |
| App | 78 digit images | 480 KB |
| App | 125 layers | 4 KB |

The app's share is 1.4 MB of about 8 MB, and the item cannot be displayed at
that width anyway. With three clocks the app's images are about 0.2 MB. What
makes up the rest of the 1.2 MB between seconds on and off there was not taken
apart.

Not kept, because each would save about 1% of the footprint or less:

- **One shared image with all digits (an atlas), or cropping each digit's
  image:** at most 0.3 MB with twenty clocks.
- **Four positions between pixels instead of eight:** 0.1–0.2 MB. The pixel test
  still passed at 2x (largest difference 1 of 255), but it could not be checked
  on a display with one pixel per point, where it matters most.

Images are already shared: one image per digit, per position between pixels
and per look, used by every clock. Layers are not shared, because each shows a
different place.

## 3. Several displays

**No change: the ordinary title stays in use with more than one display.**

macOS shows the item on other displays from its snapshots. The app cannot learn
when a snapshot is on screen, so with a second display the seconds would stand
still there unless the snapshots were renewed every second. That costs 0.69%
CPU with three clocks, against 0.80% for the title: no real saving. Two displays
with different scales would also get an image made for the wrong one.

Nothing here could be checked on real hardware: there was one display. The
switch itself is tested with a simulated second display, as before.

## 4. Planner

**No change.** The planner's 52 MB were taken apart, and the app controls
little of it.

| Part | Size | Owner |
| --- | --- | --- |
| Popover background (glass), 1,080 × 1,036 pixels, 16-bit | 8.8 MB | macOS |
| Timeline's drawing buffer, 920 × 524 pixels, 16-bit | 3.8 MB | AppKit, for the app's view |
| Textures for it | about 1 MB | Graphics driver |
| AppKit and SwiftUI data for the controls | most of the rest | macOS |

- **Drawing only what is visible** already happens. With twenty clocks the
  timeline is taller than its scroll area, and its buffer is 920 × 716 pixels:
  the seven visible rows, not all twenty. The planner then uses 58.8 MB.
- **A smaller buffer.** AppKit gives every view that draws itself a 16-bit
  buffer on this display, and no public setting changes that. The app could
  draw the timeline into its own 8-bit layer and save 2–3 MB in its own process.
  That would give up the wide colour the display offers and add a second way of
  drawing to keep right, for memory that would partly reappear in the window
  server. Not done.
- **Opting out of responsive scrolling** made no difference to the footprint.
- **Building the planner late** was done in phase 2.

**Short-lived highs.** The numbers above are what the app settles at. On the
way there it is higher for a second or two, in both phases alike:

| | Settles at | Highest point | Phase 2's highest |
| --- | --- | --- | --- |
| Popover opened | 37.2 MB | 61.6 MB | 61.5 MB |
| Planner chosen | 51.6 MB | 104.4 MB | 104.5 MB |
| Every window open | 64.0 MB | 88.7 MB | 89.2 MB |
| Popover and planner opened and closed five times | 39.9 MB afterwards | 135.7 MB | 143.9 MB |

`footprint --sample` shows what the highs are made of. In one run the planner's
high was 112 MB, of which 74 MB was graphics memory (surfaces, and window
memory that the window server holds for the app). It stayed above 100 MB for
about a second, and once it had settled the graphics memory was 18 MB. The
heap was 23 MB at both moments. In the last row's scenario the high was 139 MB
with 103 MB of graphics memory, and 9 MB of it afterwards.

Most of this is macOS animating the popover. An empty popover in a bare Swift
app, with nothing in it, does the same:

| Empty Swift popover | Before | For about 1.2 s | Then |
| --- | --- | --- | --- |
| Opened | 11 MB | 31 MB | 21 MB |
| Made 110 points taller | 21 MB | 68 MB, 51 MB of it graphics | 22 MB |
| Made taller with its animation off | 20 MB | 36 MB | 22 MB |

Noonline's popover fits its content, so it grows when the planner is chosen.
Its content adds to the highs: on opening it is 24 MB above where it settles,
against the empty popover's 10 MB. For growing, the two cannot be compared as
exactly, because the scenario chooses the planner while the popover is still
opening. The numbers fit macOS holding more than one copy of the popover's
surfaces while it animates; that was not looked into further.

The app could turn the popover's animation off, which took the empty popover's
high from 68 to 36 MB, or give both tabs one height. Neither was tried in the
app: both change how the popover looks, for memory that is given back a second
later.

With every window open (63.9 MB), 37 MB is AppKit and SwiftUI data and 7.5 MB
the popover's background. Settings tabs that are not selected are not in the
window, so building them late would save little. That was reasoned from the
view tree, not measured.

## 5. Popover lifecycle

**The ten seconds stay. The place in the popover is now kept across a
rebuild.**

| Strategy | Memory 16 s after closing | Opening again | Cost of opening again |
| --- | --- | --- | --- |
| Free at once | 28.5 MB | 66 ms (45–100), always rebuilt | about 140 ms CPU, 140 mJ |
| Free after 10 s (**current**) | 28.7 MB | 10 ms (3–15) within 10 s, then 66 ms | 61 ms CPU, 22 mJ if kept |
| Never free | 32.3 MB; 36.5 MB once the planner was used | 10 ms | 61 ms CPU, 22 mJ |

Costs are per open and close: the kept one from 1,000 cycles, the difference
from 20 cycles of each kind. Opening times are from 30 of each. A rebuild
costs about 80 ms of CPU time and 120 mJ more than opening a kept popover, and
makes at least 21,000 allocations that live until the popover is freed again
(52,900 live blocks against 73,700). Counting short-lived allocations needs
`dtrace`; `malloc_history` on this macOS lists only live blocks.

- **Freeing at once** ends at the same memory as now, and makes an accidental
  close slower to undo.
- **Never freeing** costs 4–8 MB for as long as the app runs, to save 56 ms and
  120 mJ per opening after a pause. Fifty openings a day would be 6 J; the battery holds about
  360,000 J.
- **A lifetime that adapts** to how often the popover is opened would sit between
  the two. Neither end is worth much, so the extra state was not built.
- **Freeing the planner when the Clocks tab is chosen** would return 10 MB
  (47.5 against 37.3 MB) for the seconds the popover stays open, and cost about
  150 ms of CPU time whenever the planner is chosen again. Everything is freed
  10 s after closing anyway. Not done.

**What stays after closing.** A copy that never opened its popover uses 13.6
MB; one that opened and freed it, 28.2 MB. Nothing of the popover is left in
those 14.5 MB: `heap` finds none of its views. They are 4.7 MB of live data that
macOS made on first use (Swift type data, method caches, symbol images, Metal
pipelines), 4.8 MB of gaps the allocator keeps, 2.6 MB of graphics memory and
2.0 MB of framework data. The app cannot return any of it without the forced
purging that the brief rules out.

**State.** Until now a rebuilt popover came back on the right tab with the
planned time, but with no clock selected and both lists at the top. `App` now
also keeps the selected clock and how far the clock list and the timeline are
scrolled (`ui/popover.rs`: `Place`, `Popover::place`, `return_to_place`;
`App::free_popover`). A list is scrolled back the first time it is shown, since
a hidden list has no size. The self-test selects a clock, scrolls both lists,
waits for the popover to be freed and checks all of it, once with the planner
shown first and once with the clock list.

**A correction to phase 2.** macOS takes about 540 ms to close a popover. The
`cycle` scenario opened it again after 350 ms, found it still closing, and
closed it instead. "Opened and closed 100 times" in phase 2 was therefore 50
times. The scenario now waits, and fails if an open or close does not happen.

## 6. Energy of the whole Mac

The question: do the layers save CPU time in the app by giving the work to
another process? `scripts/energy.py` measures windows of 60 s in turn: no copy
running, then the original app (which sets the title every second), phase 2
and phase 3. One copy at a time, displayed, seconds on. Besides the copy it
reads the CPU time of the window server and of MenuBarAgent (which hosts menu
bar items on this macOS), the graphics driver's utilisation, and the power drawn
from the battery.

One clock, medians of three windows each:

| | App CPU | App energy | App wakeups | MenuBarAgent CPU | WindowServer CPU | GPU | Whole Mac |
| --- | --- | --- | --- | --- | --- | --- | --- |
| No Noonline | | | | 0.004% | 8.41% | 2.8% | 6.8 W |
| Original (title) | 1.227% | 3.58 mW | 7.9/s | 0.160% | 8.31% | 3.0% | 6.8 W |
| Phase 2 (layers) | 0.102% | 0.25 mW | 1.1/s | 0.007% | 8.20% | 2.9% | 7.5 W |
| Phase 3 (layers) | 0.091% | 0.12 mW | 1.1/s | 0.007% | 8.31% | 3.0% | 6.7 W |

Two clocks, medians of two windows each, nobody at the Mac:

| | App CPU | App energy | App wakeups | MenuBarAgent CPU | WindowServer CPU | GPU | Whole Mac |
| --- | --- | --- | --- | --- | --- | --- | --- |
| No Noonline | | | | 0.004% | 9.72% | 3.1% | 7.1 W |
| Original (title) | 1.190% | 4.99 mW | 8.0/s | 0.149% | 9.42% | 3.2% | 6.0 W |
| Phase 2 (layers) | 0.114% | 0.36 mW | 1.1/s | 0.003% | 9.38% | 3.2% | 6.1 W |
| Phase 3 (layers) | 0.085% | 0.12 mW | 1.1/s | 0.007% | 9.45% | 3.1% | 8.4 W |

What this shows:

- **MenuBarAgent.** Setting the title every second made it use 0.15% of a core,
  in every window. With layers it is within 0.003% of not running Noonline at
  all. The layers save work there too. App and MenuBarAgent together: 13.9 ms of
  CPU time a second for the title, 0.94 ms for the layers.
- **Window server.** It used 8–10% throughout for other things on screen. Its
  CPU time can only be read in steps of 0.01 s, and the three windows without
  Noonline differed by 1.7 points among themselves. No version raised it, but
  nothing smaller than about one point of a core could be seen.
- **GPU.** 2.8–3.2% in every window, with or without Noonline.
- **Whole Mac.** 6–9 W, moved by everything else that runs. The app's own
  0.1–5 mW cannot be seen in it.

So the CPU saving is not paid for elsewhere, as far as this Mac can tell without
administrator rights. An effect of under one point of a core in the window
server cannot be excluded. `powermetrics` or Instruments would settle that.

The original's 1.2% here, against 0.8% in phase 2, is the difference between one
copy on a quiet Mac and several on a busy one (see Method).

**What the window server pays for a change.** A prototype menu bar item whose
digits change 100 times a second, by an animation that the render server runs,
took the window server from 9.2% to 50.3% of a core and the GPU from about 3.5%
to 7.0%, while the prototype itself slept (0.003% CPU). Two things follow. First,
the render server does run animations for the layers of a menu bar item on
this macOS: the app need not wake for them. Second, the window server's cost
depends on how often the picture changes, not on who asked. Once a second it
was too small to see here: 9.0% with the animation, 9.2% without anything. A
menu bar that shows seconds makes the window server compose once a second
whichever way the app does it, the system's own clock included.


## 7. Dependencies and size

**`chrono` and `chrono-tz` stay for now. Two unused sets of features were
removed.**

Both crates carry "unmaintained" notices (RUSTSEC-2026-0543 and -0555, dated 14
September 2026). Checked on 25 December 2026 against rustsec.org, crates.io and
the maintainer's own issue (chronotope/chrono#1768, "Soft-deprecating chrono and
chrono-tz", opened 22 January 2026):

| | Status |
| --- | --- |
| Kind of notice | Informational. No vulnerability is reported for either crate. `cargo audit`: 0 vulnerabilities, these 2 warnings |
| `chrono` | Being wound down by its maintainer. Still released: 0.4.46 on 10 December 2026 |
| `chrono-tz` | Last release 0.10.4 on 11 July 2025. The maintainer confirmed in August 2026 that it will get no new zone data |
| `jiff`, the suggested replacement | 1.0.0 on 15 November 2026, 1.1.1 on 9 December 2026 |

Why this is not urgent for Noonline:

- **Stale zone data does not reach users.** Offsets come from macOS's own zone
  files, which Apple keeps current (decision 1 in
  [decisions.md](decisions.md)). `chrono-tz` supplies the list of zone
  names and a fallback for an unreadable file. All 597 zones were compared again
  with the system's data: 6,992,064 offsets, no difference.
- **It costs no memory or CPU.** `chrono-tz` is 1.2 MB of the 1.96 MB program
  (per architecture), measured with a small program built with and without it.
  Its tables are read-only pages loaded on demand: `vmmap` shows them as 0 KB
  of the footprint, even after asking every zone once. The clocks on screen are
  read through the app's own reader, not through `chrono-tz`.

What replacing would give, measured with the same small program and build
settings:

| Zone data from | Program size |
| --- | --- |
| `chrono` + `chrono-tz` (now) | 1.51 MB |
| `jiff`, reading macOS's zone files | 0.48 MB |
| `jiff`, with its own copy of the data | 0.75 MB |

So a move to `jiff` would make each architecture's program about 1 MB smaller
and end both notices. It would also touch every date calculation in both crates,
which is the part of this app that must not go wrong. It gives no speed or
memory, so it does not belong in a performance phase. It should be a change of
its own, checked with `verify-zones.py` and the daylight-saving tests.

**Unused features.** Every feature this project switches on was removed in turn
and the workspace checked again (116 features):

- `chrono` was built with `clock`, which finds the Mac's own time zone. The app
  asks macOS for that itself, so `now` is enough. `Cargo.lock` went from 80 to
  54 packages (`iana-time-zone` and what it brings for other platforms). The
  program is the same size, and all tests pass.
- Four AppKit features were not used at all: `NSButtonCell`, `NSImageCell`,
  `NSTabView`, `NSWindowController`. Removed; the program is the same size.
- 28 more are switched on by other crates anyway, so removing them here would
  change nothing. They stay, because this project uses those types directly.
- `std` on four `objc2` crates could also go without effect. Left alone.

Cargo profiles and allocators were not tried again: nothing measured in this
phase pointed at them.

## 8. Validation

| Check | Result |
| --- | --- |
| `cargo test`: zones, daylight saving, formatting, planner, settings | 43 passed |
| Clippy with and without `dev-tools`, `cargo fmt --check` | Clean |
| `verify-zones.py` | 6,992,064 offsets, 0 differences |
| Self-test on Apple silicon | 58 steps passed (39 in phase 2) |
| Self-test, Intel build under Rosetta | 58 steps passed. One run before it failed in a planner step, when another app took the focus and the popover closed |
| The real menu bar, by eye | The user looked once and found the defect of section 9, and looked again after the fix: right |
| Windows in light and dark | 16 images, same sizes as before; two looked at |
| `cargo audit` | 0 vulnerabilities, the 2 notices above, 54 packages (80 before) |
| Universal app and disk image | Built; signature valid (ad hoc); image verifies |
| 1,000 times open and close | Passed, see below |
| Launch at login | Adding and removing the login item works; a real login was not tried |
| Real sleep and wake | One sleep of 44 minutes: the clock was right at the first check after waking; see below |
| 24 hours | **Not finished.** Started on 25 December 2026 at 21:50 (EST) with the final build, and still running when this was written; see below |

**1,000 times open and close** (`--scenario cycle1000`, 20 minutes). Each open
and each close is checked. Memory while cycling stayed between 61.5 and 62.5 MB
from the first minute to the last (highest ever 63.0 MB). Afterwards:

| | After 1 cycle | After 100 | After 1,000 |
| --- | --- | --- | --- |
| Footprint once the popover is freed | 28.3 MB | 28.2 MB | 28.9 MB |
| Live allocations | 55,000–55,400 | | 55,577 |
| `leaks` | | | 0 leaks |
| Popover views left (`heap`) | | | none |

One cycle costs 61 ms of CPU time and 22 mJ. Building the popover 30 times in a
row ended at 29.4 MB.

**24 hours.** `scripts/soak.py` runs the test build with one clock and seconds
on, and writes a line a minute to `docs/phase3/soak-24h.jsonl`. That log is
added to the repository when the run has finished. Nothing keeps
the Mac awake, so sleep, wake and a dark display are part of it. The run sits
in the real menu bar, where somebody may click it. The result is not in this
document. To read it at any time, and after 21:51 on 26 December for the whole
day:

```sh
scripts/soak.py --summary docs/phase3/soak-24h.jsonl
```

It prints CPU, energy and wakeups with the display on, with it off, and for
the minutes in which somebody used the copy; memory, with its trend for each
stretch in which nobody touched it; how often the Mac slept; how many clock
checks were right and wrong; and `leaks` at the end. To stop it early, `kill`
the process named in the first line of the log; it then removes its clock from
the menu bar. The longest run finished so far is phase 2's hour.

**The first try, 54 minutes** (`docs/phase3/soak-first-run.jsonl`). It was
stopped because its summary called two things errors that were not. Both
changed the tools, and neither changed the app.

- A minute after the start the display went dark, and the Mac then slept for
  44 minutes. Twice in that time it woke without its display, and both times
  the check found the menu bar text old, by 10 and by 44 minutes. That is as
  designed: the app stops its timer while the display is dark, and nobody can
  see the text. The first check with the display on, 19 s after the Mac was
  woken, was right. The check now asks Core Graphics whether the display is
  dark, and such checks are counted apart.
- A minute after the wake the copy was used, most likely its popover opened:
  that minute had 0.84 s of CPU time and 918 wakeups, and afterwards the copy
  held the main menu, which the app builds when a popover or window first
  opens, and no popover or window. Nothing in this work clicked it. Memory
  went from 12.7 to 36.0 MB, with a highest point of 126.7 MB. Both agree with
  the scenarios (28 to 40 MB after use; highs of 104 to 136 MB), and the high
  is what led to the look at short-lived highs in section 4. The summary had
  reported it as growth of 87 MB an hour. The copy now reports each use, and
  the summary keeps those minutes apart.

**The second try, 10 minutes.** It was stopped when the user's screenshot of
that very copy showed the defect of section 9. Its few minutes are of no use:
the build was about to change, and the user was clicking the copy.

**Launch at login.** A copy of the app bundle with the test build inside it ran
`--scenario login-item`: the status was "off", registering returned success and
the status became "on", removing returned success and the status was "off"
again. The test refuses to run if the app is already a login item, so that it
cannot remove the user's own choice. Whether macOS then starts the app at login
was not tested: that needs logging out.

**Sleep and wake.** The self-test still only sends the app the notifications.
The long run adds the real thing: `scripts/soak.py` keeps nothing awake, and
the test build compares its menu bar text with the system clock every 20 s, so
the first check after each wake shows whether the clocks were right. So far
that is one real sleep, in the first try above: right at the first check after
waking. The 24-hour run will add more.

**Accessibility.** New in the self-test: every control in the popover (both
tabs) and in all four Settings tabs has a name that VoiceOver can speak, and
the menu bar text reaches the accessibility title on every tick. One thing it
found that is not new: the five colour swatches in the planner's legend are
unnamed boxes that VoiceOver can land on, next to labels that say what they
mean. They were left as they are. VoiceOver itself was not run: nobody could
listen. Increase Contrast was not switched on, since that would change the
user's display. It flips the same switch as a second display does
(`can_draw_ticks` in `app.rs`), and the self-test covers what the switch does,
not the detection.

**New scripts and scenarios**

| | |
| --- | --- |
| `scripts/energy.py` | The copy, MenuBarAgent, window server, GPU and battery power, in windows that take turns |
| `scripts/soak.py` | A long run; `--summary` reads its log |
| `scripts/bench.py` | Now one copy at a time; reports load, use of the Mac, and whether the item was displayed |
| `--scenario cycleN` | N real opens and closes (`cycle1000`) |
| `--scenario planner20` | The planner with 20 clocks |
| `--scenario watch` | Checks the menu bar text against the clock every 20 s, says whether the display was dark, and reports each use |
| `--scenario login-item` | Adds and removes the login item |
| `--scenario geometry` | Prints where the window, button, text view and layers of the menu bar item are, at launch and 2.5 s later, and compares the ticking text with an ordinary title |


## 9. The text sat too low after a launch

**Found by the user's screenshot, fixed, and now tested.** This is not a
performance change. It is here because the ticking text of phase 2 caused it
and this phase's measurements were made with it.

**What was seen.** With seconds on, the clock in the menu bar showed only the
upper half of its text, at the lower edge of the item. This was so after every
launch with seconds already on, in the builds of phase 2 and of this phase up
to then. Switching seconds on while the app ran gave the right place.

**Cause.** At launch the status bar's window has no height yet. Asked then
where a title goes, AppKit answers 14.0 points from the top of the 22-point
button. Once macOS has given the item its place (a window 39 points high on
this display) the answer is 2.5. The app asked once, in the first moment, and
kept the answer, so the text was drawn 11.5 points too low and cut off by the
button's edge. `--scenario geometry` prints these numbers.

**Why no test saw it.** The self-test switched seconds on a second after
launch, when the place was final, and its pixel test compares the text with
AppKit's own title at that moment. The screen itself could not be
photographed. Section "Limits" of this document said that nobody had looked;
that was the gap.

**Fix**, in `status_item.rs`:

1. Until the status bar's window has a height, the item shows an ordinary
   title, which AppKit places itself. The first tick after that starts the
   layers.
2. Every tick compares the button's size and the height of the status bar's
   window with what the text was placed for. Once a minute it also asks AppKit
   again where a title would be. On a difference the text is measured and
   drawn again. This also covers a change of display or of the display's mode.

**Cost.** None that can be measured. The first version of the fix asked AppKit
on every tick, and that was dearer than expected: a loop of 100,000 calls had
suggested 9 µs each, but a tick runs with cold caches, and there it was about a
tenth of the tick. So the final version asks once a minute. The three builds
were compared by the instructions they execute per second, which does not
depend on how fast the cores happen to run. One clock with seconds, 60 s
windows, one copy at a time:

| Release build | Windows | Million instructions a second | Lowest |
| --- | --- | --- | --- |
| Before the fix | 6 | 0.508–0.645 | 0.508 |
| Asking AppKit every tick | 3 | 0.561–0.953 | 0.561 |
| Final: sizes every tick, AppKit once a minute | 3 | 0.507–0.560 | 0.507 |

The Mac was in use during these runs, which is why the windows of one build
differ. Four more windows are left out because somebody clicked the copy in
them (they show as extra wakeups). CPU shares in the same windows were
0.059–0.100% before the fix and 0.060–0.097% for the final build.
The universal program grew by 16 bytes, to 3,947,568.

**Tests.**

- The self-test now begins by switching seconds on in the first moment after
  launch, and 1.4 s later compares the ticking text with an ordinary title by
  pixels. On the code before the fix, 40,562 of 149,248 colour values
  differed. With the fix the largest difference is 1 in 255.
- A later step checks that ticking on does not measure the text again.
- `--scenario geometry`, started with seconds on in its settings as a user's
  copy is, for one, two and three clocks: no layers in the first moment; 2.5 s
  later the text had been measured once and matched an ordinary title
  (largest difference 1 in 255).
- The user looked at the menu bar with the fixed build running: right.

**What it means for the numbers here.** The benchmark copies start with seconds
on, so every "seconds on" number of phases 2 and 3 was measured while the text
sat in the wrong place. The app's work per tick was the same: the same layers
and images, drawn a few points lower, and as many instructions a second as the
final build executes (table above).

**Still open.** The user's look was at the first version of the fix, which
asked AppKit on every tick. The final version asks less often and places the
text by the same rule; the pixel tests above are of the final version. Nobody
has reported on dark and light separately, or on the moment the minute changes.

## Limits

- **The screen.** The pixel tests compare what the views draw, and the real
  menu bar cannot be photographed from here (screen recording is not
  permitted). One look by the user found the defect of section 9, which the
  tests had missed. Other things that only eyes can check may remain.
- **Displayed clocks.** Only one and two clocks with seconds fit this Mac's
  menu bar. Numbers for three and twenty come from items that were not
  displayed.
- **Whole-Mac energy** was measured to the resolution described in section 6,
  without `powermetrics` or Instruments.
- **Short-lived allocations** were not counted (needs `dtrace`).
- **The 24-hour run** had not finished when this was written (section 8).
- **Not available, so not tested:** a second display, a display with one pixel
  per point, mixed scales, full-screen spaces on a second display, an Intel Mac
  (Rosetta only), macOS 13 to 26, VoiceOver by ear, Increase Contrast, a real
  login.
- **Snapshots of the item** can show seconds up to 59 s old (section 1).
- `ticking_text.rs` still imitates how AppKit places and colours a title. The
  self-test would show a change in a new macOS.

## Rolling back

This document was written before the project was under version control. The
repository's first commit is the state described here, so the phase 2 source is
not in its history. Phase 2 has the defect of section 9: there is no reason to
go back to it.

## Recommendations

1. **Look at the menu bar again** with seconds on, after a fresh launch, in
   light and dark: the text whole and in line with other items, digits in line
   with the rest of the text, no flicker at the minute. One look has already
   found a defect that no test here could see (section 9).
2. **Read the 24-hour result** (section 8) and add it to this document.
3. **Seconds from the render server.** This is the one idea left that would
   meet the CPU targets with room to spare. A design that keeps the time right:
   at every minute the app sets all digits and gives the two seconds digits an
   animation that runs for the rest of that minute and then holds its last
   picture, so that a late wake shows an old second and never a wrong minute.
   Wake, clock changes and a new text start it again, as they redraw now. Keep
   today's timer while VoiceOver is on, so that it still hears every second.
   It must be checked by eye on the menu bar, and with a second display.
4. **Move from `chrono` and `chrono-tz` to `jiff`** as a change of its own
   (section 7): about 1 MB less per architecture, and both notices gone.
5. **With more equipment:** a second display, a display with one pixel per
   point, an Intel Mac, older versions of macOS, and `powermetrics` or
   Instruments for the window server's share (section 6).
6. **Hide the planner's five legend swatches from VoiceOver**, as the flags
   already are (section 8).

## Where the code is

| Change | Place |
| --- | --- |
| Draw again only for light or dark, lay out only for scale | `crates/app/src/ui/ticking_text.rs`: `viewDidChangeEffectiveAppearance`, `viewDidChangeBackingProperties`, `rebuild`, `paint`, `is_dark` |
| VoiceOver text every tick | `crates/app/src/ui/status_item.rs`: `tick` |
| Text placed only once the item has its place, and again when that changes | `crates/app/src/ui/status_item.rs`: `Placement`, `placement`, `tick`, `start_ticking` |
| Place in the popover kept | `crates/app/src/ui/popover.rs`: `Place`, `place`, `return_to_place`; `crates/app/src/app.rs`: `free_popover`; `crates/app/src/ui/widgets.rs`: `scroll_offset`, `set_scroll_offset`; `crates/app/src/ui/clock_list.rs`: `select_id` |
| Features | `crates/core/Cargo.toml`, `crates/app/Cargo.toml` |
| Tests and scenarios | `crates/app/src/devtools.rs` |
| Measuring | `scripts/bench.py`, `scripts/energy.py`, `scripts/soak.py` |

