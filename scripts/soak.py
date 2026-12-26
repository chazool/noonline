#!/usr/bin/env python3
"""A long run of Noonline under everyday conditions: sleep, wake, display off.

Usage: scripts/soak.py BINARY --log FILE [--hours 24] [--clocks 1] [--no-seconds] [--watch] [--detach]
       scripts/soak.py --summary FILE

Starts one copy with temporary settings (CLOCKS in the menu bar, seconds on)
and writes one line a minute to FILE: CPU time, energy, wakeups, memory,
whether the display is on. Nothing keeps the Mac awake: a minute that took
much longer than a minute is time the Mac slept.

--watch is for a BINARY built with the dev-tools feature, which can check
itself: every 20 seconds it compares its menu bar text with the system clock,
which shows whether the clocks were right after every wake. The app stops its
timer while the display is dark, so an old text counts as wrong only with the
display on. The copy also reports when somebody opens its popover, a window
or a menu: the run sits in a real menu bar, and those minutes are kept apart.
The checks are in the numbers; they are a few string comparisons a minute.

--detach returns at once and leaves the run going after the terminal closes.
To stop a run early, send the process named in the first line of FILE a
SIGTERM (`kill PID`): it stops its copy and writes a last line.
"""
import argparse, ctypes, json, os, signal, statistics, subprocess, time

from bench import Copy, usage

graphics = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")


def display_is_on():
    return not graphics.CGDisplayIsAsleep(graphics.CGMainDisplayID())


def checks(text):
    """Counts what a copy that checks itself has printed so far."""
    found = dict(right=0, wrong=0, hidden=0, dark=0, paused=0, returns=0, right_after=0, used=0)
    was_dark, last = False, None
    for line in text.splitlines():
        words = line.split()
        if words[:1] == ["used"]:
            found["used"] += 1
        if words[:1] != ["check"]:
            continue
        at, result, is_dark = float(words[1]), words[-1], " display off " in line
        if is_dark:
            found["dark"] += 1
            found["paused"] += result == "paused"
        else:
            found["right"] += result == "ok"
            found["wrong"] += result == "WRONG"
            found["hidden"] += " hidden by macOS " in line
            # The first check with the display on again, after it was dark or the Mac slept.
            if last is not None and (was_dark or at - last > 60):
                found["returns"] += 1
                found["right_after"] += result == "ok"
        was_dark, last = is_dark, at
    return found


def run(options):
    if options.detach and os.fork():
        return
    if options.detach:
        os.setsid()
        # Nothing may hold the terminal that started this open.
        nothing = os.open(os.devnull, os.O_RDWR)
        for stream in (0, 1, 2):
            os.dup2(nothing, stream)
    watches = options.watch
    copy = Copy(os.path.abspath(options.binary), options.clocks, not options.no_seconds,
                ["--scenario", "watch"] if watches else [])
    log = open(options.log, "a", buffering=1)

    def write(**values):
        log.write(json.dumps(values) + "\n")

    def stop(*_):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, stop)
    write(start=time.time(), soak_pid=os.getpid(), app_pid=copy.pid, binary=options.binary,
          clocks=options.clocks, seconds=not options.no_seconds, checks_itself=watches,
          to_stop=f"kill {os.getpid()}")
    ended = "finished"
    try:
        time.sleep(10)
        until = time.time() + options.hours * 3600
        while time.time() < until:
            now = usage(copy.pid)
            write(t=round(time.time(), 1), on=display_is_on(), cpu=round(now["cpu"], 4),
                  mj=round(now["energy_nj"] / 1e6, 2), wakeups=now["interrupt_wakeups"] + now["idle_wakeups"],
                  mb=round(now["footprint"] / 2**20, 2), peak_mb=round(now["peak_footprint"] / 2**20, 2),
                  **(checks(open(copy.log.name).read()) if watches else {}))
            time.sleep(60)
        leaks = subprocess.run(["leaks", str(copy.pid)], capture_output=True, text=True).stdout
        write(leaks=next((line.strip() for line in leaks.splitlines() if "leaks for" in line), "unknown"))
    except KeyboardInterrupt:
        ended = "stopped early"
    except SystemExit as error:  # The copy is gone.
        ended = f"failed: {error}"
    finally:
        notes = [line for line in open(copy.log.name).read().splitlines()
                 if not line.startswith(("check ", "used "))]
        write(end=time.time(), ended=ended, output=notes[-12:])
        copy.stop()


def summary(path):
    lines = [json.loads(line) for line in open(path) if line.strip()]
    head = next(line for line in lines if "start" in line)
    rows = [line for line in lines if "t" in line]
    end = next((line for line in lines if "end" in line), None)
    if len(rows) < 2:
        raise SystemExit("not enough samples yet")
    span = rows[-1]["t"] - rows[0]["t"]
    print(f"{head['binary']}: {head['clocks']} clock(s), seconds {'on' if head['seconds'] else 'off'}")
    print(f"observed {span / 3600:.2f} h, {len(rows)} samples; "
          + (end["ended"] if end else "still running"))
    slept = [(a, b) for a, b in zip(rows, rows[1:]) if b["t"] - a["t"] > 90]
    asleep = sum(b["t"] - a["t"] - 60 for a, b in slept)
    print(f"the Mac slept {len(slept)} time(s), {asleep / 3600:.2f} h in all")
    # A minute in which somebody opened the popover, a window or a menu.
    is_use = [False] + [b.get("used", 0) > a.get("used", 0) for a, b in zip(rows, rows[1:])]
    minutes = [(a, b, used) for a, b, used in zip(rows, rows[1:], is_use[1:]) if b["t"] - a["t"] <= 90]
    for name, wanted in (("display on", lambda a, b, used: a["on"] and b["on"] and not used),
                         ("display off", lambda a, b, used: not a["on"] and not b["on"] and not used),
                         ("in use", lambda a, b, used: used)):
        pairs = [(a, b) for a, b, used in minutes if wanted(a, b, used)]
        if pairs:
            seconds = sum(b["t"] - a["t"] for a, b in pairs)
            cpu = sum(b["cpu"] - a["cpu"] for a, b in pairs)
            energy = sum(b["mj"] - a["mj"] for a, b in pairs)
            wakeups = sum(b["wakeups"] - a["wakeups"] for a, b in pairs)
            print(f"{name:12} {seconds / 3600:6.2f} h: CPU {cpu / seconds * 100:.3f}%, {energy / seconds:.3f} mW, "
                  f"{wakeups / seconds:.2f} wakeups/s")
    memory = [row["mb"] for row in rows]
    print(f"memory: first {memory[0]:.1f} MB, last {memory[-1]:.1f} MB, lowest {min(memory):.1f}, "
          f"highest {max(memory):.1f}, peak since launch {rows[-1]['peak_mb']:.1f} MB")
    # Memory moves when the app is used, so growth is looked for in the
    # stretches between: each from two minutes after a use to the next one.
    stretches, begin = [], 2
    for index in [i for i, used in enumerate(is_use) if used] + [len(rows)]:
        stretches.append(rows[begin:index])
        begin = index + 2
    if any(is_use):
        print(f"somebody used the app in {sum(is_use)} of the minutes")
    for number, stretch in enumerate(s for s in stretches if len(s) >= 10):
        hours = [(row["t"] - stretch[0]["t"]) / 3600 for row in stretch]
        slope = statistics.linear_regression(hours, [row["mb"] for row in stretch]).slope
        print(f"untouched stretch {number + 1}: {len(stretch)} samples over {hours[-1]:.2f} h, "
              f"{stretch[0]['mb']:.1f} to {stretch[-1]['mb']:.1f} MB, trend {slope:+.3f} MB an hour")
    if head["checks_itself"]:
        last = rows[-1]
        print(f"clock checks with the display on: {last['right']} right, {last['wrong']} wrong; in {last['hidden']} of "
              "them macOS had no room for the item in the menu bar and did not display it")
        if "dark" in last:
            print(f"with the display off: {last['dark']} checks, {last['paused']} of them found an old time, "
                  "which nobody can see")
            print(f"first check after the display came back: right {last['right_after']} of {last['returns']} times"
                  if last["returns"] else "the display has not come back from dark yet, so waking is untested")
    for line in lines:
        if "leaks" in line:
            print("leaks:", line["leaks"])
    if end and end["output"]:
        print("the copy printed:", *end["output"], sep="\n  ")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", nargs="?")
    parser.add_argument("--log")
    parser.add_argument("--summary")
    parser.add_argument("--hours", type=float, default=24)
    parser.add_argument("--clocks", type=int, default=1)
    parser.add_argument("--no-seconds", action="store_true")
    parser.add_argument("--watch", action="store_true")
    parser.add_argument("--detach", action="store_true")
    options = parser.parse_args()
    if options.summary:
        summary(options.summary)
    elif options.binary and options.log:
        run(options)
    else:
        parser.error("give a binary and --log, or --summary")


if __name__ == "__main__":
    main()
