"""Match guarded first-capture timestamps to other clients' observed submissions.

Uses relative offsets only. A busy interval is not proof of preemption.
"""
from pathlib import Path
from collections import defaultdict
from bisect import bisect_left, bisect_right
import hashlib
import json
import re
import sys

if __package__:
    from .occupancy import classify
else:
    from occupancy import classify

SCENES = ("spring", "phone_dark", "monster", "classroom", "junk-shop")
STAGE = re.compile(r"NB_REVIEW_STAGE i=(\d+) label=(.+?) ms=([0-9.]+)$", re.M)
CLOCK = re.compile(r"NB_REVIEW_CLOCK pid=(\d+) i=(\d+) start=([0-9.]+) end=([0-9.]+) completed_ns=(\d+)")


def group(client):
    name = client['creator'] or ''
    return ("Chrome" if name.startswith("Google Chrome") else name
            if name in ("WindowServer", "Finder", "ffmpeg", "Blender") else "other")


def data(path):
    return json.loads(path.read_text())


def native_pressure(text, ticket, events):
    """Classify a stopped sample offline, never override a lease or resume a worker."""
    if (ticket.get("events") != [] or ticket.get("watchdog") or "diagnostic_error" in ticket
            or ticket.get("valid") is not False or ticket.get("interrupted") or len(events) < 8):
        return False
    cmd, = ticket["commands"]
    if cmd["rc"] != 1 or cmd["log"] != "native.log":
        return False
    message = re.compile(
        r"^GPU benchmark failed before CPU fallback \(Metal still command (\d+): GPU is busy "
        r"\(8 consecutive slow Metal commands, last ([0-9.]+) ms\)\. "
        r"Close other GPU-intensive apps and try again\.\)$", re.M)
    matches = message.findall(text)
    if len(matches) != 1:
        return False
    clean = message.sub("", text)
    if re.search(r"GPU (?:failed|hang|benchmark failed|error)|device lost|error/recovery|"
                 r"CPU fallback|falling back|using CPU|retry|hardware exception|kIOGPU|"
                 r"out of GPU memory|MTLCommandBufferError|InnocentVictim|ImpactingInteractivity|"
                 r"Metal command buffer error|NB_(?:REVIEW|OIDN)_(?:BUSY|LIMIT)", clean, re.I):
        return False
    last = events[-1]
    if matches != [(str(last["i"] - 1), f"{last['ms']:.6f}")]:
        return False
    totals = re.findall(r"^NB_REVIEW_COMMANDS count=(\d+) peak_ms=([\d.]+) submitted=(\d+)$", text, re.M)
    tail = events[-8:]
    yields = re.findall(r"^Metal command slow: ([0-9.]+) ms, target 20 ms, streak (\d+), yield (\d+) ms$", text, re.M)
    return (totals == [(str(last["i"]), f"{max(r['ms'] for r in events):.6f}", str(last["i"]))]
            and [e['i'] for e in tail] == list(range(last["i"]-7, last["i"]+1))
            and all(20 <= e['ms'] < 250 and e['label'].startswith("wf spp ") for e in tail)
            and yields[-7:] == [(f"{e['ms']:.6f}", str(k+1), str(delay)) for k,(e,delay)
                                in enumerate(zip(tail[:-1], [0,0,16,32,64,128,250]))])


def interval_seconds(spans):
    """Union of recorded GPU intervals, without double counting overlap."""
    total = end = 0
    for a, b in sorted(spans):
        total += max(0, b-max(end, a))
        end = max(end, b)
    return total / 1e9


def audit(folder):
    meta = data(folder/"summary.json")
    opened = folder/"first-opening.json"
    admission = data(opened) if opened.is_file() else {}
    out = dict(scene=meta["scene"], sha=meta.get("revision") or meta["revisions"]["candidate"],
               admission_s=admission.get("wait_s"), last_load_pct=admission.get("load_pct", [])[-2:],
               status=meta["status"], workers=0, ticket_s=None, stop=None, recorded=[])
    receipts = list((folder/"tickets").glob("*-candidate/lease.json"))
    if not receipts:
        return out
    receipt, = receipts
    ticket = data(receipt)
    out.update(workers=len(ticket["commands"]), ticket_s=ticket["held"], ticket_valid=ticket["valid"],
               lease_sha256=hashlib.sha256(receipt.read_bytes()).hexdigest())
    if ticket["ticket"] != receipt.parent.name:
        raise ValueError("wrong ticket")
    evidence = meta.get("stop", {})
    if evidence.get("ticket") == ticket["ticket"] and evidence.get("sha256") != out["lease_sha256"]:
        raise ValueError("changed lease")
    proof = meta.get("tickets", {}).get(ticket["ticket"])
    if proof and proof["sha256"] != out["lease_sha256"]:
        raise ValueError("changed successful lease")
    if not out['workers']:
        out['stop'] = ticket.get('error')
        return out
    command, = ticket["commands"]
    log = receipt.parent/command["log"]
    raw = log.read_bytes()
    log_sha = hashlib.sha256(raw).hexdigest()
    if log_sha != ticket["files"][log.name]:
        raise ValueError("log changed")
    text = raw.decode(errors="replace")
    track = folder/(ticket["ticket"]+".jsonl")
    with track.open() as f:
        observations = list(map(json.loads, f))
    samples = [r for r in observations if r["kind"] == "sample"]
    if not samples:
        raise ValueError("missing GPU observations")
    stages = STAGE.findall(text)
    clocks = CLOCK.findall(text)
    out.update(log_sha256=log_sha, observer_sha256=hashlib.sha256(track.read_bytes()).hexdigest(),
               rc=command["rc"], registered_competitors=sorted(set(n for i,n in ticket["competitors"])),
               device=re.findall(r"NB_REVIEW_DEVICE rt=1 limit_ms=100 name=(.+?) registry=", text),
               limits=re.findall(r"NB_REVIEW_LIMIT ms=([0-9.]+) status=(\d+)", text))
    if proof and "observations_sha256" in proof and proof["observations_sha256"] != out["observer_sha256"]:
        raise ValueError("changed GPU observations")
    registries = set(re.findall(r"NB_REVIEW_DEVICE rt=1 limit_ms=100 name=.+? registry=(\d+)", text))
    if clocks and (len(registries) != 1 or any(str(s['registry']) not in registries for s in samples)):
        raise ValueError("monitor and renderer device mismatch")
    if (len(stages) != len(clocks) or len({i for _,i,*_ in clocks}) != len(clocks)
            or len({i for i,*_ in stages}) != len(stages)):
        raise ValueError("duplicate or missing stage clock")
    clocks_by_id = {c[1]: c for c in clocks}
    if clocks_by_id.keys() != {s[0] for s in stages}:
        raise ValueError("unpaired stage clock")
    pids = {command["pid"]} | {int(c[0]) for c in clocks}
    # Keep late observations of old submissions. Index the submission time,
    # not the time ioreg returned the latest counter value.
    arrivals = sorted((c['lastSubmittedTime'], group(c)) for s in samples for c in s["clients"]
                      if c['pid'] is not None and c['pid'] not in pids and c.get('lastSubmittedTime'))
    times = [t for t, _ in arrivals]
    mids = [s["begin"]["uptime_ns"] + s["end"]["uptime_ns"] for s in samples]
    if mids != sorted(mids):
        raise ValueError("unordered GPU samples")
    single = []
    short = []
    out["slow"] = []
    for n, label, ms in stages:
        pid, i, start, end, completed = clocks_by_id[n]
        lo, hi = round(float(start)*1e9), round(float(end)*1e9)
        if n!=i or not 0 < lo < hi <= int(completed) or abs((hi-lo)/1e6-float(ms)) > .00001:
            raise ValueError("invalid command times")
        if not samples[0]['begin']['uptime_ns'] <= lo <= hi <= samples[-1]['end']['uptime_ns']:
            raise ValueError("command outside observation period")
        seen = defaultdict(set)
        for t, label_group in arrivals[bisect_left(times, lo):bisect_right(times, hi)]:
            seen[label_group].add(round((t-lo)/1e6,3))
        pos = bisect_left(mids, lo+hi)
        ix = min(range(max(pos-1, 0), min(pos+1, len(mids))), key=lambda i: abs(mids[i]-lo-hi))
        nearest = samples[ix]
        middle = (nearest["begin"]["uptime_ns"]+nearest["end"]["uptime_ns"])/2
        row = dict(i=int(n), label=label, ms=float(ms), nearby_load_pct=nearest["utilization"],
                   sample_offset_ms=round((middle-(lo+hi)/2)/1e6,3),
                   submissions_ms={k:sorted(v) for k,v in seen.items()})
        if re.search(r"-stage[0-9]+-y[0-9]+x1-segment", label):
            single.append((lo, hi))
            if 10 <= float(ms) < 100:
                short.append((lo, hi))
        if float(ms) >= 100:
            row["load_class"] = classify(observations, pids, lo, hi)
            out["slow"].append(row)
        out["recorded"].append(row)
    out["one_row"] = dict(count=len(single), seconds=interval_seconds(single),
                          below_count=len(short), below_seconds=interval_seconds(short))
    if out['limits']:
        if not out['recorded'] or float(out["limits"][-1][0])!=out["recorded"][-1]["ms"]:
            raise ValueError("unknown offending command")
        out["stop"] = out["recorded"][-1]
    elif native_pressure(text, ticket, out["recorded"]):
        out["reason"] = "native_pressure"
        out["stop"] = dict(out["recorded"][-1], load_class=classify(observations, pids, lo, hi))
    elif command['rc']:
        out["stop"] = ticket.get('error')
    return out


if __name__ == "__main__":
    base = Path(sys.argv[1])
    results = [audit(base / name / "capture") for name in SCENES]
    (base/"windows.json").write_text(json.dumps(results, indent=2, ensure_ascii=False)+"\n")
    for x in results:
        print(x["scene"], x["status"], x["workers"], x["stop"])
