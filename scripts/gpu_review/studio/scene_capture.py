"""One untimed Spring, Junk Shop, Classroom or Phone still next to the sealed Cycles film.

Use --offline to verify the inputs and optionally a signed manifest package.
Use separate batch directories for the 16 and 96 spp passes. A launch is never retried.
"""
import argparse
from contextlib import contextmanager, nullcontext
import json
from pathlib import Path
import re
import tempfile

from monster_pair import GPU, INPUTS, SOURCE, observe, wait_free, shorten
import reuse_controls as rc
from reuse_controls import CONTEXT, PHONE, p, prod, s
from plan import check, data, digest, write
from engine import blender
from release_policy import camera_parameters, camera_plan
from PIL import Image, ImageDraw

SCENES = ("spring", "junk-shop", "classroom", PHONE)


def options(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--scene", required=True, choices=SCENES + ("phone",))
    cli.add_argument("--source", type=Path, default=SOURCE)
    cli.add_argument("--inputs", type=Path, default=INPUTS)
    cli.add_argument("--batch", type=Path, required=True)
    cli.add_argument("--artifacts", type=Path, help="absolute path to metal-pair")
    cli.add_argument("--spp", type=int, default=16, choices=(16, 96))
    cli.add_argument("--finish-by", type=int, help="optional earlier worker cutoff (Unix seconds)")
    cli.add_argument("--wait-free", type=int, default=0, help="wait outside FIFO for other active workers, in seconds")
    cli.add_argument("--offline", action="store_true")
    opt = cli.parse_args(argv)
    if opt.scene == "phone":
        opt.scene = PHONE
    check(opt.offline or opt.artifacts, "a live run requires the signed candidate package")
    return opt


def camera(t, cap):
    goal, minimum, pilot, _ = camera_parameters(t, cap)
    check(cap in (16, 96) and t["use_adaptive_sampling"] and abs(goal-.01) < 1e-7 and minimum == 64,
          "changed camera sampling")
    return dict(transport=t, cap=cap, pilot=pilot, minimum=minimum, can_stop_early=pilot < cap)


def plan(scene, original, cap):
    target = p.TARGETS[scene]
    t = dict(original, samples=cap)
    check(all(t[k] == target[k] for k in ("camera", "frame", "res", "view", "look", "exposure", "gamma", "compositor"))
          and t["use_denoising"] and camera_plan(t) == (cap, True)
          and [n for _, active, n in t["layers"] if active] == [0], "changed project or layer settings")
    return camera(t, cap)


def phone_plan(ctx, cap):
    check((ctx.w, ctx.h) == (1280, 720) and ctx.view["frame"] == 0 and ctx.view["camera"] == "shot"
          and ctx.view["view"] == "AgX", "changed Phone camera")
    ctx.job = dict(ctx.job, cycles=cap)
    ctx.cfg["cycles"] = cap
    ctx.sampling = dict(ctx.sampling, samples=cap)
    return camera(ctx.sampling, cap)


def scored(cap, baseline, contested):
    return cap == baseline == 96 and not contested


class OneShot:
    """The original lease remains invalid if a competitor enters after admission."""
    def __init__(self, ticket, tag):
        self.ticket, self.tag = ticket, tag
        self.path, self.meta = ticket.path, ticket.meta

    def call(self, tag, args, env):
        check(self.tag == tag and not self.meta["commands"], "one worker per ticket")
        try:
            log = self.ticket.call(tag, args, env)
        except ValueError as exc:
            if str(exc) != s.CONTEST:
                raise
            cmd, = self.meta["commands"]
            check(cmd["rc"] == 0 and cmd["log"] == tag + ".log" and self.meta["competitors"]
                  and not self.meta.get("device") and not self.meta.get("watchdog"),
                  "incomplete worker or device error")
            log = (self.path / cmd["log"]).read_text()
        check(not s.FAULT.search(log) and "NB_REVIEW_BUSY" not in log, "GPU failure or retry")
        return log


def receipt(meta, label, tag, contested, peak):
    cmd, = meta["commands"]
    seen = meta.get("observed_command_ms")
    check(meta["ticket"] == label and meta["limit_s"] == 570 and 0 < meta["held"] < 570
          and meta["device"] is False and not meta["events"] and meta["device_streak"] == 0
          and not meta.get("watchdog") and not meta.get("interrupted") and "diagnostic_error" not in meta
          and cmd["rc"] == 0 and cmd["log"] == tag + ".log"
          and meta["take"] <= cmd["start"] < cmd["end"] <= meta["end"]
          and all(cmd["flags"].get(k) == v for k, v in s.FLAGS.items()), "incomplete or failed worker")
    if tag == "display":
        check(peak is None and seen is None, "unexpected trace in display worker")
    else:
        check(peak and seen and 0 < seen <= peak + .001, "missing or inconsistent Metal peak")
    if contested:
        check(meta["valid"] is False and meta["error"] == "empty or contested ticket" and meta["competitors"],
              "missing contention evidence")
    else:
        check(meta["valid"] is True and not meta["competitors"], "invalid worker ticket")


class CaptureQueue(p.CheckedQueue):
    @contextmanager
    def take(self, label):
        r = self.report
        native = r["scene"] + "-000-1-candidate"
        phone = r["scene"] == PHONE
        display = label == native + "-display"
        check(r["phase"] == "capture" and r["timing_valid"] is False and label not in r["tickets"]
              and (label == native or (display and phone and native in r["tickets"])), "unregistered capture")
        tag = ("display" if display else "native") if phone else "post"
        track = self.out / (label + ".jsonl")
        done = False
        try:
            with super().take(label) as t:
                shorten(t, r.get("finish_by"))
                with nullcontext() if display else s.Monitor(track, interval=.15):
                    yield OneShot(t, tag)
                    done = True
        except ValueError as exc:
            if not done or str(exc) != "empty or contested ticket":
                raise
            contested = True
        else:
            contested = False
        path = rc.member(t.path, "lease.json")
        meta = data(path)
        log = rc.member(t.path, tag + ".log")
        check(digest(log) == meta["files"][log.name], "worker log changed")
        proof = dict(sha256=digest(path), contested=contested, valid=meta["valid"])
        guard = {} if display else observe(log.read_text())
        receipt(meta, label, tag, contested, guard.get("peak_ms"))
        if guard:
            with track.open() as stream:
                registries = {str(sample["registry"]) for line in stream if (sample := json.loads(line))["kind"] == "sample"}
            check(registries == {guard["registry"]}, "observer and worker device differ")
            proof.update(guard=guard, observations_sha256=digest(track))
        self.report["tickets"][label] = proof


def project_result(ctx, post, log, seed, profile, guard):
    t = profile["transport"]
    camera, = p.jsonlines(log, "REVIEW_CAMERA ")
    check(camera == ctx.summary["saved_camera"] and len(post["rows"]) == 1
          and all(post[k] == ctx.control[k] for k in ("configured", "project_device", "version"))
          and all(post[k] == t[k] for k in ("view", "look", "exposure", "gamma", "camera", "frame")),
          "changed Blender version, camera or display")
    cap = profile["cap"]
    if t["compositor"]:
        layer, = ctx.layers
        check(post["requested"] == "project" and all(set(post[k]) == {layer}
              for k in ("layer_traces", "layer_samples", "layer_passes"))
              and post["layer_samples"][layer] == cap and post["layer_traces"][layer] == post["trace"]
              and post["layer_passes"][layer] == post["passes"], "wrong compositor layer or samples")
    else:
        check(post["compositor"] is False and post["passes"] == [0], "changed project output")
    trace = post["trace"]
    sample = s.sampling(trace, t, cap, seed, 1)
    peak = s.still_parity.metal_max([trace["metal_commands"]])
    check(trace["device"] == GPU and not trace.get("border") and not trace.get("replay")
          and sample["pilot"] == profile["pilot"] and peak <= guard["peak_ms"] + .001, "wrong native receipt")
    return dict(sampling=sample, actual_mean_spp=sample["means"][0], trace_peak_ms=peak,
                command_guard=guard, passes=post["passes"])


def project_frame(ctx, dest, seed, arm):
    report = ctx.summary
    profile = report["sampling_plan"]
    t = profile["transport"]
    ticket = arm["ticket"]
    work = ctx.scratch / "one-frame"
    work.mkdir()
    ctx.cfg["scratch"] = ctx.env["TMPDIR"] = str(work)
    script = ctx.huge / ("composite.py" if t["compositor"] else "plain_output.py")
    job = dict(ctx.cfg, live=True, live_shared=True, denoise=True, guides=True, uniform=True,
               sampling_profile=t, use_denoising=True, seed=seed, width=ctx.w, height=ctx.h, spp=profile["cap"],
               count=1, layer_sources=ctx.layers, source=next(iter(ctx.layers.values())), out=str(work),
               compositor="project")
    try:
        with ctx.queue.take(ticket) as worker:
            s.check_build(report)
            post = blender(worker, p.BLENDER, "post", script, job, ctx.env, p.HERE / "projects_camera.py")
    finally:
        # Evidence survives even when Blender finishes but an audit check fails.
        for ext in ("rgb", "png"):
            path = work / ("0." + ext)
            if path.is_file():
                path.replace(dest / ("frame." + ext))
    proof = report["tickets"][ticket]
    info = project_result(ctx, post, (worker.path / "post.log").read_text(), seed, profile, proof["guard"])
    arm.update(controls=info, contested=proof["contested"], rgb_sha256=post["rows"][0]["sha"])


def phone_result(ctx, log, seed, film, guard):
    compare = prod.compare
    compare.require_effective(log, ctx.cfg["saved"])
    hot, = compare.jsonlines(log, "BENCH_HOT ")
    result, = [json.loads(x) for x in log.splitlines() if x.startswith("{") and '"first_ms"' in x]
    cap = ctx.job["cycles"]
    check(hot["seed"] == seed and hot["cap"] == cap and hot["ms"] == [] and result["frame"] == 0
          and result["mode"] == "still" and result["glass_samples"] == 0
          and result["png"] == str(film.with_suffix(".png")) and result["scene"] == ctx.source.stem
          and (result["w"], result["h"], result["spp"]) == (ctx.w, ctx.h, cap)
          and result["device"] == "metal" and result["denoiser"] == "oidn-quality-metal" and result["denoise"],
          "wrong Phone camera, frame or sample count")
    (limit, n, ms), = re.findall(r"^nb: trace tiles=[1-9]\d* path_cap=(\d+) .* max_paths=(\d+) max_ms=([\d.]+) ",
                                  log, re.M)
    check(0 < int(n) <= int(limit) <= 65536 and 0 < float(ms) <= guard["peak_ms"] + .000051,
          "invalid tile receipt")
    s.still_parity.oidn(log, 1)
    check(log.splitlines().count(s.still_parity.NATIVE_NORMAL) == 1, "invalid native guides")
    camera, = compare.jsonlines(log, "CAMERA_RECEIPT ")
    mean = compare.volume_camera.verify(camera, ctx.w, ctx.h, cap, sampling=ctx.sampling)
    cmd, = compare.jsonlines(log, "NB_METAL_COMMANDS ")
    peak = s.still_parity.metal_max([cmd])
    check(peak <= guard["peak_ms"] + .001, "inconsistent native Metal peak")
    return dict(command_guard=guard, actual_mean_spp=mean, sampling=ctx.sampling, trace_peak_ms=peak,
                denoiser=result["denoiser"])


def phone_frame(ctx, dest, seed, arm):
    report = ctx.summary
    ticket = arm["ticket"]
    ctx.temp = ctx.out = dest
    ctx.cfg["scratch"] = ctx.env["TMPDIR"] = str(dest)
    rgb = dest / "frame.rgb"
    with ctx.queue.take(ticket) as worker:
        s.check_build(report)
        for name, sha in report["inputs"].items():
            check(digest(ctx.source.parents[1] / name) == sha, "changed Phone input")
        with prod.compare.worker_home(ctx, ctx.cache_root / "1"):
            args, env = prod.visual.neo_command(ctx, "candidate", Path(report["binary"]["path"]), seed, 1)
            film = args[-1] / f"{ctx.source.stem}_{ctx.job['cycles']}spp.f32"
            log = worker.call("native", args, env)
            film.replace(rgb)
    proof = report["tickets"][ticket]
    info = phone_result(ctx, log, seed, film, proof["guard"])
    arm.update(rgb_sha256=digest(rgb), controls=info, contested=proof["contested"], display_ticket=ticket+"-display")
    p.read(rgb, ctx.shape, arm["rgb_sha256"])
    write(ctx.queue.out / "summary.json", report)
    with ctx.queue.take(arm["display_ticket"]) as worker:
        s.check_build(report)
        check(digest(rgb) == arm["rgb_sha256"], "changed Phone linear frame")
        ctx.display(worker, "display", [("frame", rgb)])
    arm["contested"] |= report["tickets"][arm["display_ticket"]]["contested"]


def detail(folder, boxes, row):
    """Place the registered 100% windows side by side. No numerical gate or resampling."""
    col = max(box[3] for box in boxes) + 8
    sheet = Image.new("RGB", (col * 2, sum(box[4]+26 for box in boxes)), "#161a21")
    draw = ImageDraw.Draw(sheet)
    for j, role in enumerate(("cycles", "candidate")):
        top = 0
        with Image.open(folder / role / "frame.png") as frame:
            for i, (_, x, y, w, h) in enumerate(boxes, 1):
                draw.text((col*j+2, top+2), f"{i} {role} {row['arms'][role]['cap']} spp / 100%", fill="white")
                sheet.paste(frame.crop((x, y, x+w, y+h)), (col*j, top+20))
                top += h+26
    path = folder / "detail-100.png"
    sheet.save(path)
    row.update(boxes=boxes, detail_sha256=digest(path), quality=None)


def prepare(opt, out, scratch, report):
    ctl = rc.control(opt)
    baseline = ctl[0]["cap"]
    ctx = rc.prepare(opt, out, scratch, ctl, report, observer_only=True,
                     score_controls=scored(opt.spp, baseline, False))
    phone = opt.scene == PHONE
    if phone:
        profile = phone_plan(ctx, opt.spp)
    else:
        # The independent reference is raw. Only the original Cycles control
        # supplies the adaptive sampling and denoising settings for this job.
        stable = p.cycles_policy.static_transport
        check(stable(ctx.transport) == stable(report["transport"])
              and ctx.control["transport"] == report["transport"], "changed project camera")
        profile = plan(opt.scene, ctx.control["transport"], opt.spp)
    report.update(cap=opt.spp, control_cap=baseline, sampling_plan=profile, quality=None, visual_audit=False,
                  observer_only=True, scope="One untimed candidate. Original Cycles sample cap shown separately.")
    row, = report["rounds"]
    row["arms"]["cycles"]["cap"] = baseline
    check(ctx.boxes and (ctx.w, ctx.h) == tuple(report["target"]["res"]), "missing crop or wrong size")
    return ctx


def capture(ctx, out, report):
    ctx.queue = CaptureQueue(CONTEXT, out)
    ctx.queue.report = report
    folder = out / "round-1"
    row, = report["rounds"]
    arm = row["arms"]["candidate"] = dict(status="incomplete", timing_valid=False, cap=report["cap"],
                                          ticket=ctx.label+"-1-candidate")
    dest = folder / "candidate"
    dest.mkdir()
    p.check_space(out)
    write(out / "summary.json", report)
    try:
        run = phone_frame if report["scene"] == PHONE else project_frame
        run(ctx, dest, row["seed"], arm)
    finally:
        for ext in ("rgb", "png"):
            frame = dest / ("frame." + ext)
            if frame.is_file():
                arm.setdefault(ext + "_sha256", digest(frame))
    p.check_space(out)
    pixels = p.read(dest / "frame.rgb", ctx.shape, arm["rgb_sha256"])
    with Image.open(dest / "frame.png") as im:
        check(im.mode == "RGB" and im.format == "PNG" and im.size == (ctx.w, ctx.h), "wrong display")
        im.load()
    report["registry"] = arm["controls"]["command_guard"]["registry"]
    arm["status"] = "captured"
    if scored(report["cap"], report["control_cap"], arm["contested"]):
        arm["linear"] = p.score(pixels, ctx.ref)
        s.inspect_images(ctx, folder, row)
    else:
        row["arms"]["cycles"].pop("linear", None)
        detail(folder, ctx.boxes, row)
    report.update(status="captured", quality=row["quality"], image_only=row["quality"] is None)


def main(argv=None):
    opt = options(argv)
    roots = [opt.source, opt.inputs, CONTEXT] + ([opt.artifacts] if opt.artifacts else [])
    check(all(d.is_absolute() and d.resolve() == d and d.is_dir() for d in roots), "absolute source roots required")
    out = opt.batch / opt.scene / "capture"
    check(out.is_absolute() and out.resolve() == out and not out.exists()
          and all(not opt.batch.is_relative_to(d) and not d.is_relative_to(opt.batch) for d in roots),
          "use a new independent output; never replay a ticket")
    parent = next(d for d in out.parents if d.is_dir())
    p.check_space(parent)
    report = {}
    with tempfile.TemporaryDirectory(dir=parent, prefix=".prepared-") as tmp:
        if opt.offline:
            prepare(opt, Path(tmp), Path(tmp), report)
            print(opt.scene, "control", report["control_cap"], "candidate", opt.spp, "preflight",
                  report.get("package_sha256", "no package"), flush=True)
            return
        out.mkdir(parents=True, exist_ok=False)
        try:
            ctx = prepare(opt, out, Path(tmp), report)
            wait_free(out, getattr(opt, "wait_free", 0))
            report["finish_by"] = getattr(opt, "finish_by", None)
            capture(ctx, out, report)
        except BaseException as exc:
            report.update(status="stopped", error=str(exc), stop=rc.stopped(out, exc))
            raise
        finally:
            write(out / "summary.json", report)
    print(opt.scene, "untimed", report["status"], out, flush=True)


if __name__ == "__main__":
    main()
