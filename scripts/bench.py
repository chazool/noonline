#!/usr/bin/env python3
"""Benchmarks for a built Noonline binary, from the kernel's own counters.

Usage: scripts/bench.py BINARY SCENARIO [SCENARIO...] [--seconds N] [--repeat N]

Scenarios
  warm, cold                 launch until the menu bar text is set
  idle:N, ticking:N          N clocks, all in the menu bar, seconds off or on
  popover, planner, settings, add, all
                             with those windows open
  closed, cycleN, recreate, used
                             after closing the popover: once, N times (cycle100,
                             cycle1000), after building it 30 times, after using
                             both tabs 5 times
  planner20                  the planner with 20 clocks
  The last two lines need a binary built with the dev-tools feature. A closed
  popover is freed after 10 s, so use --settle 16 for the last line.

CPU time, wakeups, energy and footprint come from proc_pid_rusage, which needs
no special rights. Each copy gets temporary settings, and only copies started
here are stopped. The display must stay on: clocks stop while it sleeps.

Copies run one after another. macOS displays only the menu bar items it has
room for, and a second copy's item would often not be displayed at all.

Leave the Mac alone meanwhile, and compare only runs made in the same state. A
busy Mac runs its cores faster, so the same work takes less CPU time (and more
energy): the CPU share of a copy can halve while something else is building.
A line ends with "Mac in use" if the keyboard or pointer was used.
"""
import argparse, ctypes, datetime, json, os, re, shutil, statistics, subprocess, sys, tempfile, time

FIELDS = """user system idle_wakeups interrupt_wakeups pageins wired resident footprint start exit
child_user child_system child_idle child_interrupt child_pageins child_elapsed read written
q0 q1 q2 q3 q4 q5 q6 billed_system serviced_system logical_writes peak_footprint instructions cycles
billed_energy serviced_energy interval_peak runnable flags p_user p_system p_instructions p_cycles
energy_nj p_energy_nj""".split()
libc = ctypes.CDLL(None)


class Timebase(ctypes.Structure):
    _fields_ = [("numer", ctypes.c_uint32), ("denom", ctypes.c_uint32)]


timebase = Timebase()
libc.mach_timebase_info(ctypes.byref(timebase))


def usage(pid):
    buffer = (ctypes.c_uint64 * 80)()
    if libc.proc_pid_rusage(pid, 6, buffer) != 0:
        raise SystemExit(f"process {pid} is gone")
    values = dict(zip(FIELDS, buffer[2:]))
    values["cpu"] = (values["user"] + values["system"]) * timebase.numer / timebase.denom / 1e9
    return values


ZONES = """Asia/Colombo Colombo LK|America/Toronto Toronto CA|Asia/Dubai Dubai AE|Europe/London London GB
Asia/Tokyo Tokyo JP|America/New_York New~York US|Europe/Paris Paris FR|Australia/Sydney Sydney AU
Asia/Kolkata Mumbai IN|America/Sao_Paulo Sao~Paulo BR|Africa/Cairo Cairo EG|Asia/Singapore Singapore SG
America/Los_Angeles Seattle US|Europe/Berlin Berlin DE|Asia/Seoul Seoul KR|Africa/Nairobi Nairobi KE
America/Denver Denver US|Asia/Karachi Karachi PK|Pacific/Auckland Auckland NZ|Europe/Madrid Madrid ES"""


def configure(directory, clocks, seconds):
    rows = [z.split() for z in re.split(r"[|\n]", ZONES)][:clocks]
    json.dump({"version": 1, "settings": {"show_seconds": seconds}, "clocks": [
        {"zone": z, "name": n.replace("~", " "), "short_label": n[:3].upper(), "country": c, "in_menu_bar": True}
        for z, n, c in rows]}, open(f"{directory}/config.json", "w"))


class Copy:
    def __init__(self, binary, clocks=3, seconds=False, arguments=()):
        self.directory = tempfile.mkdtemp(prefix="noonline-bench-")
        configure(self.directory, clocks, seconds)
        self.log = open(f"{self.directory}/out.txt", "w+")
        self.began = time.time()
        self.process = subprocess.Popen([binary, *arguments], stdout=self.log, stderr=self.log,
                                        env={**os.environ, "NOONLINE_CONFIG_DIR": self.directory})
        self.pid = self.process.pid

    def wait_for(self, name, text, limit=120):
        while time.time() - self.began < limit:
            if self.process.poll() is not None:
                break
            path = f"{self.directory}/{name}"
            if os.path.exists(path) and text in open(path).read():
                return open(path).read()
            time.sleep(0.005)
        raise SystemExit(f"{text!r} did not appear: {open(self.log.name).read()}")

    def stop(self):
        self.process.kill()
        self.process.wait()
        shutil.rmtree(self.directory)


def launch(binary, cold):
    fresh = None
    if cold:  # A new copy has no cached signature check or launch data.
        fresh = tempfile.mkdtemp(prefix="noonline-cold-")
        app = binary.split("/Contents/")[0]
        if app != binary:
            subprocess.run(["ditto", app, f"{fresh}/Noonline.app"], check=True)
            binary = f"{fresh}/Noonline.app/Contents/{binary.split('/Contents/')[1]}"
        else:
            binary = shutil.copy(binary, f"{fresh}/noonline")
    copy = Copy(os.path.abspath(binary))
    try:
        # The app stamps its log line itself, so polling adds no error.
        stamp = copy.wait_for("noonline.log", "started").split(" ")[0]
        ready = datetime.datetime.fromisoformat(stamp.replace("Z", "+00:00")).timestamp()
        return (ready - copy.began) * 1000
    finally:
        copy.stop()
        if fresh:
            shutil.rmtree(fresh)


def summary(values, unit):
    return (f"median {statistics.median(values):.0f}, mean {statistics.mean(values):.0f}, "
            f"min {min(values):.0f}, max {max(values):.0f} {unit} (n={len(values)})")


def observe(copy, seconds, settle):
    time.sleep(settle)
    first, samples, slices = usage(copy.pid), [], []
    began = marked = time.time()
    before = first
    while time.time() - began < seconds:
        time.sleep(seconds / 10)
        now, at = usage(copy.pid), time.time()
        samples.append(now["footprint"] / 2**20)
        # Slices expose interference, such as someone clicking the item.
        slices.append((now["cpu"] - before["cpu"]) / (at - marked) * 100)
        before, marked = now, at
    last, elapsed = usage(copy.pid), time.time() - began
    per_second = lambda key: (last[key] - first[key]) / elapsed
    threads = len(subprocess.run(["ps", "-M", "-p", str(copy.pid)], capture_output=True, text=True).stdout.splitlines()) - 1
    hid = subprocess.run(["ioreg", "-c", "IOHIDSystem", "-d", "4"], capture_output=True, text=True).stdout
    untouched = re.search(r'"HIDIdleTime" = (\d+)', hid)
    in_use = "" if untouched and int(untouched.group(1)) / 1e9 >= elapsed else ", Mac in use"
    return (f"CPU {per_second('cpu') * 100:.3f}% "
            f"(median {statistics.median(slices):.3f}, max {max(slices):.3f}), wakeups {per_second('idle_wakeups'):.2f}/s idle "
            f"{per_second('interrupt_wakeups'):.2f}/s total, {per_second('energy_nj') / 1e6:.3f} mW, "
            f"footprint {statistics.median(samples):.1f} MB (max {max(samples):.1f}, "
            f"lifetime peak {last['peak_footprint'] / 2**20:.1f}), resident {last['resident'] / 2**20:.0f} MB, "
            f"{threads} threads, load {os.getloadavg()[0]:.1f}{in_use}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary")
    parser.add_argument("scenarios", nargs="+")
    parser.add_argument("--seconds", type=float, default=40)
    parser.add_argument("--settle", type=float, default=6)
    parser.add_argument("--repeat", type=int, default=10)
    options = parser.parse_args()
    awake = subprocess.Popen(["caffeinate", "-dimu", "-w", str(os.getpid())])
    try:
        for scenario in options.scenarios:
            if scenario in ("warm", "cold"):
                if scenario == "warm":
                    launch(options.binary, False)
                times = [launch(options.binary, scenario == "cold") for _ in range(options.repeat)]
                print(f"{scenario:12} {summary(times, 'ms')}", flush=True)
                continue
            name, _, count = scenario.partition(":")
            if name in ("idle", "ticking"):
                copy = Copy(options.binary, int(count or 3), name == "ticking")
                try:
                    print(f"{scenario:12} {observe(copy, options.seconds, options.settle)}", flush=True)
                finally:
                    copy.stop()
                continue
            copy = Copy(options.binary, 5, False, ["--scenario", name])
            try:
                printed = copy.wait_for("out.txt", "ready", limit=3600)
                spent = usage(copy.pid)
                # Newer builds say whether macOS had room to display the item.
                item = re.search(r"menu bar item (.+)", printed)
                print(f"{scenario:12} {observe(copy, options.seconds, options.settle)}; "
                      f"until ready: CPU {spent['cpu']:.2f} s, {spent['energy_nj'] / 1e6:.0f} mJ"
                      + (f"; item {item.group(1)}" if item else ""), flush=True)
            finally:
                copy.stop()
    finally:
        awake.terminate()


if __name__ == "__main__":
    main()
