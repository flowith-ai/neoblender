"""Compare other clients' activity in two adjacent untimed FIFO leases.
Never estimate scene speed from these captures. No new Metal commands.
"""
from collections import Counter
from pathlib import Path
import json
import statistics
import sys

from command_windows import CLOCK, audit, data
from occupancy import bracket, counters


def external(samples, workers):
    # Exclude the launcher, native renderer and every known child. Attribute
    # nothing when the GPU registry, client set or sampling gap is ambiguous.
    bins = Counter()
    weights = Counter()
    pct = []
    for a, b in zip(samples, samples[1:]):
        quiet = bracket(a, b, workers)
        bins["unknown" if quiet is None else "quiet" if quiet else "busy"] += 1
        if quiet is None:
            continue
        first, last = counters(a, workers), counters(b, workers)
        elapsed = b["begin"]["uptime_ns"] - a["begin"]["uptime_ns"]
        total = 0
        for k, v in first.items():
            name = k[2] or ""
            family = ("Chrome" if name.startswith("Google Chrome") else
                      name if name in ("WindowServer", "Finder", "Blender", "ffmpeg") else "other")
            amount = sum(last[k]) - sum(v)
            weights[family] += amount
            total += amount
        pct.append(100 * total / elapsed)
    return dict(bins=dict(bins), median_external_counter_pct=round(statistics.median(pct), 2) if pct else None,
                contributors=[g for g, v in weights.most_common(4) if v])


def read(root):
    doc = data(root/"summary.json")
    metrics = audit(root)
    ticket, = (root/"tickets").glob("*-candidate/lease.json")
    lease = data(ticket)
    command, = lease["commands"]
    log = (ticket.parent/command["log"]).read_text(errors="replace")
    track = root/(lease["ticket"]+".jsonl")
    for key, field in [("observations_sha256", "observer_sha256"), ("lease_sha256", "lease_sha256")]:
        if doc[key] != metrics[field]:
            raise ValueError("changed evidence")
    workers = {command["pid"]} | {int(c[0]) for c in CLOCK.findall(log)}
    rows = [json.loads(line) for line in track.read_text().splitlines()]
    samples = [s for s in rows if s["kind"] == "sample"]
    clocks = CLOCK.findall(log)
    # Report the same cut of both tickets: the observable Metal window.
    # For a single observed command or no clock pair retain an unknown.
    if clocks:
        low = min(round(float(c[2])*1e9) for c in clocks)
        high = max(round(float(c[3])*1e9) for c in clocks)
        samples = [s for s in samples if s["begin"]["uptime_ns"] <= high and s["end"]["uptime_ns"] >= low]
    else:
        samples = []
    # A non-completed buffer can report a long interval. It is a
    # failure, never a slow success. Preserve the stop record.
    failed = metrics["stop"]["i"] if metrics.get("limits") else None
    view = external(samples, workers)
    view.update(status=doc["status"], source=metrics["sha"], device=metrics["device"],
                gaps=sum(s["kind"] == "gap" for s in rows),
                slow=dict(Counter(r["load_class"] for r in metrics["slow"] if r["i"] != failed)),
                single_row_ge10ms=metrics["one_row"]["count"],
                stopped=metrics["stop"], last=metrics["recorded"][-1:] if command["rc"] else [],
                command_rc=command["rc"], watchdog=lease.get("watchdog"),
                log_sha256=metrics["log_sha256"], png_sha256=doc.get("png_sha256"))
    return view, doc["settings"], (lease["take"], lease["end"])


def report(batch):
    rows, prior, end = {}, None, None
    for side in ("old", "new", "fixed"):
        if not (batch/side).exists():
            continue
        view, settings, (take, released) = read(batch/side)
        if prior is not None and (settings != prior or take < end):
            raise ValueError("different inputs or overlapping tickets")
        if end is not None:
            view["gap_from_previous_release_s"] = round(take-end, 2)
        prior, end = settings, released
        rows[side] = view
    if not rows:
        raise ValueError("no submitted worker")
    return rows


if __name__ == "__main__":
    print(json.dumps(report(Path(sys.argv[1])), indent=2, ensure_ascii=False))
