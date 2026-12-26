#!/usr/bin/env python3
"""What a running Noonline costs the whole Mac, not only its own process.

Usage: scripts/energy.py LABEL=BINARY[:CLOCKS[:SECONDS]] ... [--seconds N] [--rounds N]

  scripts/energy.py new=target/release/noonline:3:1 old=/Applications/Noonline.app/Contents/MacOS/noonline:3:1

Each round measures one window with no copy running and one for every copy
given (CLOCKS in the menu bar, SECONDS 1 to show seconds). Rounds start with a
different copy each time, so that slow drift does not favour one of them.

Measured in every window, without special rights:
  app        CPU and energy of the copy itself (proc_pid_rusage)
  WindowServer, MenuBarAgent, ControlCenter
             CPU of the processes that draw the menu bar (ps; rusage where allowed)
  GPU        mean "Device Utilization %" of the graphics driver (ioreg)
  system     mean power drawn by the whole Mac (battery gauge, ioreg). Only
             meaningful on battery, and far too coarse to see one small app:
             it shows whether anything large changed.
  load       the Mac's load average at the end of the window
  quiet      whether nobody touched the keyboard or pointer during the window

Leave the Mac alone while this runs: everything else on it is in these numbers
too. Other work even changes the copy's own CPU share, because a busy Mac runs
its cores faster: the same tick then takes less CPU time and more energy. The
summary therefore also gives the windows in which the Mac was left alone.
Windows in which the Mac slept or the display went off are left out.
"""
import argparse, ctypes, os, re, statistics, subprocess, time

from bench import Copy, usage

DRAWING = ("WindowServer", "MenuBarAgent", "ControlCenter")
graphics = ctypes.CDLL("/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")


def idle_seconds():
    """Time since the keyboard or pointer was last used."""
    listing = subprocess.run(["ioreg", "-c", "IOHIDSystem", "-d", "4"], capture_output=True, text=True).stdout
    return (number(listing, "HIDIdleTime") or 0) / 1e9


def processes():
    """pid and cumulative CPU seconds of the processes that draw the menu bar."""
    found = {}
    listing = subprocess.run(["ps", "-axo", "pid=,time=,comm="], capture_output=True, text=True).stdout
    for line in listing.splitlines():
        pid, spent, command = line.split(None, 2)
        name = os.path.basename(command.strip())
        if name in DRAWING:
            days, _, clock = spent.rpartition("-")
            parts = [float(part) for part in clock.split(":")]
            seconds = sum(part * 60 ** index for index, part in enumerate(reversed(parts)))
            found[name] = (int(pid), seconds + 86400 * int(days or 0))
    return found


def cpu_of(found):
    """CPU seconds: exact for the user's own processes, 0.01 s steps for the rest."""
    spent = {}
    for name, (pid, coarse) in found.items():
        try:
            spent[name] = usage(pid)["cpu"]
        except SystemExit:  # Another user's process, such as WindowServer.
            spent[name] = coarse
    return spent


def number(text, key):
    match = re.search(rf'"{re.escape(key)}"\s*=\s*(\d+)', text)
    return int(match.group(1)) if match else None


def gauges():
    gpu = subprocess.run(["ioreg", "-r", "-d", "1", "-w", "0", "-c", "IOAccelerator"],
                         capture_output=True, text=True).stdout
    battery = subprocess.run(["ioreg", "-r", "-n", "AppleSmartBattery", "-w", "0"],
                             capture_output=True, text=True).stdout
    return {
        "gpu": number(gpu, "Device Utilization %"),
        "load": number(battery, "SystemLoad"),
        "on_battery": '"ExternalConnected" = No' in battery,
        "display_on": not graphics.CGDisplayIsAsleep(graphics.CGMainDisplayID()),
    }


def window(binary, clocks, seconds, options):
    copy = Copy(binary, clocks, seconds) if binary else None
    try:
        time.sleep(options.settle)
        before, drawing = (usage(copy.pid) if copy else None), cpu_of(processes())
        began, ticks, samples = time.time(), time.monotonic(), []
        while time.time() - began < options.seconds:
            time.sleep(2)
            samples.append(gauges())
        span = time.time() - began
        # The monotonic clock stands still while the Mac sleeps.
        slept = span - (time.monotonic() - ticks) > 1
        after, drawn = (usage(copy.pid) if copy else None), cpu_of(processes())
        result = {name: (drawn[name] - drawing[name]) / span * 100 for name in drawing if name in drawn}
        result["app"] = (after["cpu"] - before["cpu"]) / span * 100 if copy else 0.0
        result["app mW"] = (after["energy_nj"] - before["energy_nj"]) / span / 1e6 if copy else 0.0
        wakeups = lambda u: u["interrupt_wakeups"] + u["idle_wakeups"]
        result["wakeups/s"] = (wakeups(after) - wakeups(before)) / span if copy else 0.0
        result["load"] = os.getloadavg()[0]
        result["quiet"] = idle_seconds() >= span
        result["valid"] = not slept and all(s["display_on"] for s in samples)
        result["GPU"] = statistics.mean(s["gpu"] for s in samples if s["gpu"] is not None)
        result["system W"] = statistics.mean(s["load"] for s in samples if s["load"] is not None) / 1000
        result["on battery"] = all(s["on_battery"] for s in samples)
        return result
    finally:
        if copy:
            copy.stop()
        time.sleep(2)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("copies", nargs="+", metavar="LABEL=BINARY[:CLOCKS[:SECONDS]]")
    parser.add_argument("--seconds", type=float, default=40)
    parser.add_argument("--settle", type=float, default=8)
    parser.add_argument("--rounds", type=int, default=3)
    options = parser.parse_args()
    conditions = [("none", None, 0, False)]
    for copy in options.copies:
        label, _, rest = copy.partition("=")
        binary, clocks, seconds = (rest.split(":") + ["3", "0"])[:3]
        conditions.append((label, os.path.abspath(binary), int(clocks), seconds == "1"))
    columns = ["app", "app mW", "wakeups/s", *DRAWING, "GPU", "system W", "load"]
    results = {label: [] for label, *_ in conditions}
    awake = subprocess.Popen(["caffeinate", "-dimu"])
    try:
        print(f"{'':12}" + "".join(f"{c:>14}" for c in columns) + "   (CPU in % of one core, GPU in %)", flush=True)
        for round_ in range(options.rounds):
            order = conditions[round_ % len(conditions):] + conditions[:round_ % len(conditions)]
            for label, binary, clocks, seconds in order:
                result = window(binary, clocks, seconds, options)
                note = "  quiet" if result["quiet"] else ""
                if not result["valid"]:
                    note += "  LEFT OUT: the Mac slept or the display went off"
                else:
                    results[label].append(result)
                if not result["on battery"]:
                    note += "  (on mains: system W is not the Mac's draw)"
                print(f"{label:12}" + "".join(f"{result.get(c, float('nan')):14.3f}" for c in columns) + note,
                      flush=True)
        for title, wanted in (("all windows", lambda r: True), ("windows with the Mac left alone", lambda r: r["quiet"])):
            chosen = {label: [r for r in rows if wanted(r)] for label, rows in results.items()}
            if not all(chosen.values()):
                print(f"\n{title}: not one for every copy")
                continue
            print(f"\n{title}: median of each, and its difference from no copy running")
            middle = {label: {c: statistics.median(r.get(c, float("nan")) for r in rows) for c in columns}
                      for label, rows in chosen.items()}
            for label, *_ in conditions:
                print(f"{label:12}" + "".join(f"{middle[label][c]:14.3f}" for c in columns) + f"  n={len(chosen[label])}")
                if label != "none":
                    print(f"{'':12}" + "".join(f"{middle[label][c] - middle['none'][c]:+14.3f}" for c in columns))
    finally:
        awake.terminate()


if __name__ == "__main__":
    main()
