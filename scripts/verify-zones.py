#!/usr/bin/env python3
"""Check Noonline's zone-file reader against Python's zoneinfo.

Usage: cargo run --release -p noonline-core --example offsets | scripts/verify-zones.py
"""
import datetime as dt
import sys
import zoneinfo

zoneinfo.reset_tzpath(["/usr/share/zoneinfo"])
start = dt.datetime(2026, 1, 1, tzinfo=dt.timezone.utc)
instants = [start + dt.timedelta(hours=h) for h in range(0, 4 * 366 * 24, 3)]
compared = failed = 0
for line in sys.stdin:
    name, *offsets = line.split()
    zone = zoneinfo.ZoneInfo(name)
    assert len(offsets) == len(instants)
    for at, ours in zip(instants, offsets):
        compared += 1
        theirs = int(at.astimezone(zone).utcoffset().total_seconds())
        if theirs != int(ours):
            failed += 1
            print(f"{name} {at}: ours {ours}, zoneinfo {theirs}")
            break
print(f"{compared} offsets compared, {failed} zones differ")
sys.exit(bool(failed or not compared))
