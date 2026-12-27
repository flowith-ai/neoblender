"""One untimed Monster image per invocation. Run old, then new by hand.
Use a separate batch for 96 spp. The fixed side takes its executable via --new.
Preflight without Blender, FIFO or Metal by adding --offline.
"""
import argparse
import json
import os
from pathlib import Path
import re
import sys
import tempfile
import time

import reuse_controls as rc
from reuse_controls import CONTEXT, p, s
from engine import blender
from plan import check, data, digest, write
from release_policy import camera_parameters, camera_plan

REVISIONS = dict(old="e2d23cf8939f9a4574700ddb3b55cae71de57dbb",
                 new="01c4df816bc3728b7a03304f9478439bb1a55fff")
BASE = CONTEXT.parent
SOURCE = BASE / "NeoBlender-GPU-PR72/Studio-2/work-cbc69aa5"
INPUTS = BASE / ".worktrees/neo-gpu-integration/.integrate/blas-probe"


def options(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--batch", type=Path, required=True, help="absolute path to an independent output directory")
    cli.add_argument("--side", choices=("old", "new", "fixed"), required=True)
    for side in REVISIONS:
        cli.add_argument("--" + side, type=Path, help="absolute path to the signed instanced executable")
        cli.add_argument("--" + side + "-sha256", help="independently verified SHA-256 of that executable")
    cli.add_argument("--fixed-revision", help="optional full source commit for --side fixed")
    cli.add_argument("--source", type=Path, default=SOURCE, help="sealed work-cbc69aa5 directory")
    cli.add_argument("--inputs", type=Path, default=INPUTS, help="registered blas-probe directory")
    cli.add_argument("--spp", type=int, choices=(16, 96), default=16)
    cli.add_argument("--finish-by", type=int, help="optional earlier worker cutoff (Unix seconds)")
    cli.add_argument("--wait-free", type=int, default=0, help="wait outside FIFO for other active workers, in seconds")
    cli.add_argument("--offline", action="store_true", help="verify the setup without taking a ticket")
    cli.set_defaults(scene="monster")
    return cli.parse_args(argv)


LABEL = "monster-000-1-candidate"
GPU = "Apple M5 Max"


def sampling(original, cap):
    t = dict(original, samples=cap)
    check(cap in (16, 96) and t["res"] == [1080, 1080] and not t["compositor"]
          and t["layers"] == [["View Layer", True, 0]] and camera_plan(t) == (cap, True)
          and t["use_adaptive_sampling"] and t["use_denoising"], "not the original Monster configuration")
    goal, minimum, pilot, _ = camera_parameters(t, cap)
    return dict(transport=t, spp=cap, threshold=goal, minimum=minimum, pilot=pilot, can_stop_early=pilot < cap)


def observe(log):
    """Accept only the observation-only policy. Reject any device error or missing accounting."""
    check(not s.FAULT.search(log) and "NB_REVIEW_BUSY" not in log, "native guard or device failure")

    def rows(key, expr):
        prefix = "NB_REVIEW_" + key
        matches = re.findall("^" + prefix + " " + expr + "$", log, re.M)
        check(len(matches) == log.count(prefix), "invalid " + prefix)
        return matches

    registry, = rows("DEVICE", r"rt=1 limit_ms=100 name=Apple M5 Max registry=([1-9]\d*)")
    check(len(rows("POLICY", "audit_ms=100 hard_ms=none")) == 1, "wrong observation policy")
    (count, peak, submitted), = rows("COMMANDS", r"count=([1-9]\d*) peak_ms=(\d+\.\d+) submitted=(\d+)")
    total, = rows("AUDIT", r"slow=(\d+)")
    interrupted = rows("INTERRUPTED", r"i=([1-9]\d*)")
    resumed = re.findall("^nb: resumed interrupted Metal pass .+$", log, re.M)
    check(len(interrupted) == len(set(interrupted)) == len(resumed)
          and all(int(i) < int(count) for i in interrupted), "unrecovered submission")
    slow = rows("SLOW", r"i=([1-9]\d*) ms=(\d+\.\d+)")
    stages = rows("STAGE", r"i=([1-9]\d*) label=.* ms=(\d+\.\d+)")
    clocks = rows("CLOCK", r"pid=([1-9]\d*) i=([1-9]\d*) start=([\d.]+) end=([\d.]+) completed_ns=(\d+)")
    measured = dict(stages)
    check(count == submitted and 0 < float(peak) < float("inf")
          and set(measured).isdisjoint(interrupted) and len(stages) + len(interrupted) <= int(count)
          and len(stages) == len(measured) == len(clocks) > 0
          and {i for _, i, *_ in clocks} == set(measured) and len({pid for pid, *_ in clocks}) == 1
          and all(int(i) <= int(count) and 0 < float(ms) <= float(peak) for i, ms in stages)
          and len(slow) == len(dict(slow)) == int(total)
          and dict(slow) == {i: ms for i, ms in stages if float(ms) >= 100}
          and (float(peak) < 100 or max(float(ms) for _, ms in stages) == float(peak)),
          "incomplete command receipts")
    for _, i, first, last, completed in clocks:
        check(0 < float(first) < float(last) and round(float(last)*1e9) <= int(completed)
              and abs((float(last)-float(first))*1000 - float(measured[i])) < .001, "bad command clock")
    return dict(registry=registry, device=GPU, rt=True, count=int(count), submitted=int(submitted),
                peak_ms=float(peak), recovered=len(interrupted), slow=int(total), audit_ms=100, hard_ms=None)


def validate_lease(meta, contested, peak, *, imported=False):
    # The timing runner's completed() rejects >=100ms. Check the same ticket invariants
    # here against the independently verified physical peak, without claiming a timing result.
    cmd, = meta["commands"]
    check(meta["ticket"] == LABEL and meta["limit_s"] == 570 and 0 < meta["held"] < 570
          and meta["device"] is False and not meta["events"] and meta["device_streak"] == 0
          and not meta.get("watchdog") and "diagnostic_error" not in meta and not meta.get("interrupted")
          and cmd["rc"] == 0 and cmd["log"] == "post.log" and meta["take"] <= cmd["start"] < cmd["end"] <= meta["end"]
          and all(cmd["flags"].get(k) == v for k, v in s.FLAGS.items())
          and (imported and meta["observed_command_ms"] is None or not imported and 0 < meta["observed_command_ms"] <= peak + .001), "device, deadline or command failure")
    if imported:
        check(contested and meta["valid"] is False and meta["error"] == "failed worker or non-encoder contention"
              and {name.lower() for _, name in meta["competitors"]} == {"blender"},
              "only a concurrent Blender after admission can be imported")
    elif contested:
        check(meta["valid"] is False and meta["error"] == "empty or contested ticket"
              and {name.lower() for _, name in meta["competitors"]} == {"ffmpeg"}, "wrong contention")
    else:
        check(meta["valid"] is True and not meta["competitors"], "invalid ticket")


def check_result(out, report):
    for ext in ("png", "rgb"):
        check(digest(rc.member(out, "frame." + ext)) == report[ext + "_sha256"], "changed prior image")
    ticket = out / "tickets" / LABEL
    lease = rc.member(ticket, "lease.json")
    check(digest(lease) == report["lease_sha256"], "changed previous ticket")
    meta = data(lease)
    imported = report.get("image_only", False)
    for name in (("post.log",) if imported else ("post.log", "post.json")):
        check(digest(rc.member(ticket, name)) == meta["files"][name], "changed previous worker")
    guard = observe((ticket / "post.log").read_text())
    validate_lease(meta, report["contested"], guard["peak_ms"], imported=imported)
    check(guard == report["guard"] and digest(rc.member(out, LABEL + ".jsonl")) == report["observations_sha256"],
          "changed observer")


def image_only(out, control):
    """Decode the worker's original RESULT after a competing Blender arrived mid-ticket.
    Never change admission, turn a failed lease into a valid one or reuse it for timing.
    """
    doc = data(rc.member(out, "summary.json"))
    check(doc["status"] == "stopped" and doc["error"] == "failed worker or non-encoder contention"
          and doc["stop"]["rc"] == [0] and doc["timing_valid"] is False, "not a completed visual worker")
    log = rc.member(out / "tickets" / LABEL, "post.log").read_text()
    check("UNIFIED_BLENDER_02f0899d78e3" in log.splitlines(), "wrong Blender")
    post, = p.jsonlines(log, "RESULT ")
    doc.update(guard=observe(log), contested=True, image_only=True)
    check_result(out, doc)
    validate_frame(out, doc, log, post, control)
    return doc


def previous(opt, pins, settings, control=None):
    out = opt.batch / opt.side
    check(out.resolve() == out and not out.exists(), "already reserved; never replay a side")
    prior = {}
    for side in (*REVISIONS, "fixed"):
        folder = opt.batch / side
        if not folder.exists():
            continue
        path = rc.member(folder, "summary.json")
        doc = data(path)
        if control and doc["status"] == "stopped":
            doc = image_only(folder, control)
        sha = doc["binary"]["sha256"]
        check(doc["side"] == side and doc["status"] == "captured" and doc["timing_valid"] is False
              and doc["settings"] == settings and sha != pins["old" if opt.side == "old" else "new"]
              and (side != "old" or pins.get("old", sha) == sha),
              "previous failure, changed settings or repeated binary")
        if opt.side == "new":
            check(doc.get("planned_new_sha256") in (None, pins["new"]), "different planned new worker")
        check_result(folder, doc)
        prior[side] = digest(path)
    if opt.side == "old":
        check(not prior, "old must be first")
    if opt.side == "new":
        check(set(prior) == {"old"} or (opt.offline and not prior), "old must finish before new")
    return prior


def binaries(opt):
    pins = {}
    for side in REVISIONS:
        binary = getattr(opt, side)
        sha = getattr(opt, side + "_sha256")
        if binary is None and sha is None:
            continue
        check(binary and sha and binary.is_absolute() and binary.resolve() == binary and binary.is_file()
              and not binary.is_relative_to(opt.batch) and os.access(binary, os.X_OK) and digest(binary) == sha,
              "missing or changed " + side + " executable")
        raw = binary.read_bytes()
        check(raw.startswith(bytes.fromhex("cffaedfe0c000001")) and all(
            ("NB_REVIEW_" + tag).encode() in raw for tag in
            ("POLICY", "COMMANDS", "DEVICE", "LIMIT", "SLOW", "AUDIT", "STAGE", "CLOCK"))
            and b"hard_ms=none" in raw, "expected an observation-only arm64 worker")
        revision = binary.parent / "revision"
        if revision.is_file():
            actual = rc.member(binary.parent, "revision").read_text().strip()
            if side == "new" and opt.side == "fixed" and not opt.fixed_revision:
                opt.fixed_revision = actual
            expected = opt.fixed_revision if side == "new" and opt.side == "fixed" else REVISIONS[side]
            check(actual == expected, "wrong source revision for " + side)
        pins[side] = sha
    selected = "old" if opt.side == "old" else "new"
    check(selected in pins and len(set(pins.values())) == len(pins), "missing executable or duplicate SHA")
    if opt.fixed_revision:
        check(opt.side == "fixed" and re.fullmatch("[0-9a-f]{40}", opt.fixed_revision)
              and opt.fixed_revision not in REVISIONS.values(), "wrong fixed revision")
    return pins, selected


def prepare(opt, scratch):
    pins, key = binaries(opt)
    origin, folder, _, home, geometry = rc.control(opt)
    job = p.SCENES["monster"]
    ctx = s.Still(job, 0, scratch, scratch, None, p.BLENDER, scratch)
    ctx.target = p.TARGETS["monster"]
    ctx.source, inputs = p.project(CONTEXT, job, scratch)
    ctx.cfg.update(blend=str(ctx.source), scratch=str(scratch))
    ctx.env.update(s.FLAGS, NB_INSTANCED_ARCHIVES=str(scratch / "archives"), NB_CACHE_DIR=str(scratch / "cache"))
    row, = origin["rounds"]
    seed = row["seed"]
    cy = row["arms"]["cycles"]
    original = data(folder / "tickets" / cy["ticket"] / "cycles.json")
    _, sha, info = ctx.accept_cycles(original, seed)
    check(seed == 17431 and sha == cy["rgb_sha256"] and info == cy["controls"]
          and origin["target"] == ctx.target and inputs == origin["inputs"]
          and original["transport"] == origin["transport"] and ctx.transport["devices"] == [GPU+" (GPU - 40 cores)"],
          "not the registered camera, scene or device")
    plan = sampling(ctx.transport, opt.spp)
    settings = dict(plan, seed=seed, target=ctx.target, saved_camera=origin["saved_camera"], flags=s.FLAGS,
                    geometry_sha256=origin["admission"]["data"], inputs=inputs,
                    source_summary_sha256=digest(folder / "summary.json"),
                    blender_sha256=origin["blender_sha256"], oidn_sha256=origin["oidn_sha256"],
                    workers=origin["workers"])
    prior = previous(opt, pins, settings, ctx.control)
    binary = getattr(opt, key)
    artifact = scratch / "artifacts"
    copy = artifact / "candidate/instanced"
    rc.copy_checked(binary, copy, pins[key], geometry=True)
    worker = {}
    ctx.huge = p.worker(artifact, scratch, worker)
    for name, expected in origin["workers"].items():
        source = p.HERE if name == "projects_camera.py" else ctx.huge
        check(digest(source / name) == expected, "changed worker: " + name)
    for name, sha in geometry.items():
        rc.copy_checked(rc.member(home, name), scratch / name, sha, geometry=True)
    layer = scratch / "layer0"
    spec = data(layer / "native.json")
    check([spec["width"], spec["height"]] == [1080, 1080] and not spec.get("border"), "cropped Monster")
    report = dict(scene="monster", side=opt.side, phase="untimed", status="incomplete", timing_valid=False,
                  replay=False, revision=REVISIONS.get(opt.side, opt.fixed_revision), settings=settings,
                  prior_summary_sha256=prior, binary=dict(path=str(binary), sha256=pins[key]))
    if opt.side == "old":
        report["planned_new_sha256"] = pins.get("new")
    job = dict(ctx.cfg, live=True, live_shared=True, denoise=True, guides=True, uniform=True,
               sampling_profile=plan["transport"], use_denoising=True, seed=seed, width=1080, height=1080,
               spp=opt.spp, count=1, source=str(layer), layer_sources={"View Layer": str(layer)},
               out=str(scratch), compositor="project")
    return ctx, report, job


def shorten(ticket, deadline):
    if deadline is None:
        return
    # Never extend the ordinary FIFO deadline, even if admission took
    # longer than the worker allowance. Keep six seconds for cleanup.
    remaining = deadline - time.time() - 6
    check(remaining > 0, "capture deadline passed before first command")
    ticket.stop = min(ticket.stop, time.monotonic() + remaining)
    ticket.meta["earlier_deadline"] = deadline


def capture(ctx, out, job, report):
    scratch = Path(job["out"])
    settings = report["settings"]
    queue = p.CheckedQueue(CONTEXT, out)
    monitor = out / (LABEL + ".jsonl")
    done = False
    try:
        with queue.take(LABEL) as ticket:
            shorten(ticket, report.get("finish_by"))
            with s.Monitor(monitor, interval=.15):
                binary = scratch / "artifacts/candidate/instanced"
                check(digest(binary) == report["binary"]["sha256"] and digest(p.BLENDER) == settings["blender_sha256"]
                      and digest(s.OIDN) == settings["oidn_sha256"], "worker changed in the queue")
                post = blender(s.SingleWorker(ticket, True), p.BLENDER, "post", ctx.huge / "plain_output.py",
                               job, ctx.env, p.HERE / "projects_camera.py")
                done = True
    except ValueError as exc:
        if not done or str(exc) != "empty or contested ticket":
            raise
        contested = True
    else:
        contested = False
    finally:
        # Keep an incomplete frame and ticket even when subsequent checks fail.
        for ext in ("png", "rgb"):
            image = scratch / ("0." + ext)
            if image.is_file():
                dest = out / ("frame." + ext)
                image.replace(dest)
                report[ext + "_sha256"] = digest(dest)
        if monitor.is_file():
            report["observations_sha256"] = digest(monitor)
        lease = out / "tickets" / LABEL / "lease.json"
        if lease.is_file():
            report["lease_sha256"] = digest(lease)
    p.check_space(out)
    log = (ticket.path / "post.log").read_text()
    guard = observe(log)
    report.update(guard=guard, contested=contested)
    check_result(out, report)
    validate_frame(out, report, log, post, ctx.control)


def validate_frame(out, report, log, post, control):
    settings, guard = report["settings"], report["guard"]
    monitor = out / (LABEL + ".jsonl")
    camera, = p.jsonlines(log, "REVIEW_CAMERA ")
    check(camera == settings["saved_camera"] and post["compositor"] is False and post["passes"] == [0]
          and all(post[k] == control[k] for k in ("configured", "project_device", "version"))
          and all(post[k] == settings["transport"][k] for k in ("view", "look", "exposure", "gamma", "camera", "frame")),
          "camera, compositor, display or device changed")
    trace = post["trace"]
    info = s.sampling(trace, settings["transport"], settings["spp"], settings["seed"], 1)
    peak = s.still_parity.metal_max([trace["metal_commands"]])
    check(trace["device"] == GPU and not trace.get("border") and not trace.get("replay")
          and info["pilot"] == settings["pilot"] and peak <= guard["peak_ms"] + .001, "wrong native receipt")
    frame, = post["rows"]
    p.read(out / "frame.rgb", (1080, 1080, 3), frame["sha"])
    with p.Image.open(out / "frame.png") as image:
        check(image.mode == "RGB" and image.format == "PNG" and image.size == (1080, 1080), "invalid PNG")
        image.load()
    with monitor.open() as stream:
        registries = {str(row["registry"]) for line in stream if (row := json.loads(line))["kind"] == "sample"}
    check(registries == {guard["registry"]}, "observer and Metal devices differ")
    report.update(status="captured", sampling=info, trace_peak_ms=peak, actual_mean_spp=info["means"][0])


def wait_free(path, seconds):
    """Stage inputs before waiting. Take no ticket until the public check is clear.
    Queue.take independently checks admission again after acquiring the lock.
    """
    if not seconds:
        return
    check(0 < seconds <= 3600, "out of range")
    lease = p.studio_fifo(CONTEXT)
    end = time.monotonic() + seconds
    last = None
    while time.monotonic() < end:
        p.check_space(path)
        active = lease.competitors()
        if last != active:
            print(time.strftime("%T"), "before FIFO", active, flush=True)
            last = active
        if not active:
            return
        time.sleep(.25)
    raise TimeoutError("no admission, no ticket requested")


def run(opt):
    out = opt.batch / opt.side
    check(opt.batch.is_absolute() and out.resolve() == out and not out.exists()
          and all(root.resolve() == root and root.is_dir() and not opt.batch.is_relative_to(root)
                  and not root.is_relative_to(opt.batch) for root in (opt.source, opt.inputs, CONTEXT)),
          "use a new independent output for each side; no retries")
    parent = next(path for path in out.parents if path.is_dir())
    p.check_space(parent)
    with tempfile.TemporaryDirectory(dir=parent, prefix=".monster-") as temp:
        ctx, report, job = prepare(opt, Path(temp))
        p.check_space(parent)
        if opt.offline:
            print(opt.side, opt.spp, "preflight only", report.get("binary"), flush=True)
            return
        wait_free(parent, getattr(opt, "wait_free", 0))
        if getattr(opt, "finish_by", None) is not None:
            report["finish_by"] = opt.finish_by
            check(time.time()+6 < opt.finish_by, "deadline before FIFO")
        out.mkdir(parents=True, exist_ok=False)
        write(out / "summary.json", report)
        try:
            capture(ctx, out, job, report)
        except BaseException as exc:
            report.update(status="stopped", error=str(exc), stop=s.stopped(out, exc))
            raise
        finally:
            write(out / "summary.json", report)
    print(opt.side, report["status"], "untimed", out, flush=True)


if __name__ == "__main__":
    run(options())
