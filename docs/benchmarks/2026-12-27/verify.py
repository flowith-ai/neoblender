"""Recompute the December 27 timings, check the PNGs and optionally score their pixels."""

import argparse
import csv
import hashlib
import json
import math
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
# The published image is the first repeat. The Cycles reference comes from an
# earlier run with the same Blender build, outside the 137 timed processes.
VARIANTS = {
    "neo": "still/{}/neo",
    "cycles": "still/{}/cycles",
    "nh": "match/12/{}/neo",
    "n16": "match/16/{}/neo",
    "more": "more/{}/24",
    "n128": "match/128/{}/neo",
    "c128": "match/128/{}/cycles",
    "nr": "more/{}/512",
    "cr": None,
}


def read_csv(name, index):
    with (HERE / name).open(encoding="utf-8-sig", newline="") as file:
        rows = list(csv.DictReader(file))
    by_id = {r[index]: r for r in rows}
    if len(by_id) != len(rows):
        raise ValueError(f"Duplicate {index} in {name}")
    return by_id


def check(label, actual, expected, tol=1e-8):
    if isinstance(expected, str):
        ok = actual == expected
    else:
        ok = math.isclose(actual, expected, abs_tol=tol, rel_tol=tol)
    if not ok:
        raise ValueError(f"{label}: got {actual}, expected {expected}")


def timings(rows, group, result):
    series = [row for key, row in rows.items() if key.rpartition("/")[0] == group]
    check(group + " count", len(series), result["n"])
    ms = [float(r["wall_ms"]) for r in series]
    rss = [float(r["peak_mib_process"]) for r in series]
    for key, value in (("ms", median(ms)), ("mem", median(rss)), ("lo", min(ms)), ("hi", max(ms))):
        check(group + " " + key, value, result[key])
    if "profile" in result:
        for row in series:
            check(group + " profile", row["profile"], result["profile"])
    return median(ms)


def pixels(scene, results):
    import numpy as np
    from PIL import Image
    from scipy.ndimage import gaussian_filter

    def load(name):
        with Image.open(HERE / "images" / f"{scene}-{name}.png") as im:
            if im.size != (800, 600):
                raise ValueError(f"Wrong image size for {scene}-{name}")
            return np.array(im.convert("RGB"), dtype=np.float32)

    def luma(rgb):
        return rgb[..., 0] * 0.2126 + rgb[..., 1] * 0.7152 + rgb[..., 2] * 0.0722

    def rms(diff):
        return float(np.mean(diff * diff, dtype=np.float64) ** 0.5)

    neo, cycles = load("nr"), load("cr")
    for name in VARIANTS:
        if name in ("nr", "cr"):
            continue
        row = results[name]
        ref = cycles if name in ("cycles", "c128") else neo
        image = load(name)
        delta = luma(image) - luma(ref)
        check(name + " luma", rms(delta), row["luma"], 1e-5)
        check(name + " RGB", rms(image - ref), row["rgb"], 1e-5)
        check(name + " shared", rms(luma(image) - luma(cycles)), row["common"], 1e-5)
        high = np.abs(delta - gaussian_filter(delta, 1, mode="reflect", truncate=3))
        for label, region in row["regions"].items():
            x0, y0, x1, y1 = region["rect"]
            check(name + " " + label, 100 * np.mean(high[y0:y1, x0:x1] > 10), region["pct"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pixels", action="store_true", help="Requires NumPy, Pillow and SciPy")
    args = parser.parse_args()
    rows = read_csv("metrics.csv", "task")
    images = read_csv("images.csv", "png")
    data = json.loads((HERE / "results.json").read_text(encoding="utf-8"))
    check("processes", sum(bool(r["wall_ms"]) for r in rows.values()), 137)
    check("warm-ups", sum(r["profile"] == "warmup" for r in rows.values()), 18)
    check("retained", sum(r["profile"] == "kept" for r in rows.values()), 36)
    check("image count", len(images), 27)
    timings(rows, "dsl", data["dsl"])
    check("plate GLB", hashlib.sha256((HERE / "plate.glb").read_bytes()).hexdigest(),
          rows["dsl/0"]["sha256_first"])
    for name, job in data["geometry"].items():
        neo = timings(rows, f"geo/{name}/neo", job["neo"])
        blender = timings(rows, f"geo/{name}/blender", job["blender"])
        warm = [float(r["in_process_script_ms"]) for task, r in rows.items()
                if r["profile"] == "kept" and task.split("/")[2] == name]
        check(name + " repetitions", len(warm), 6)
        check(name + " warm", median(warm), job["warm"])
        check(name + " cold ratio", blender / neo, job["cold_ratio"])
        check(name + " warm ratio", median(warm) / neo, job["warm_ratio"])
        print(f"{name:20}  {neo:5.1f} vs {blender:5.1f} ms  {blender / neo:.2f}x fresh")
    for scene, job in data["stills"].items():
        for name, pattern in VARIANTS.items():
            png = f"{scene}-{name}.png"
            digest = hashlib.sha256((HERE / "images" / png).read_bytes()).hexdigest()
            check(png, digest, images[png]["sha256"])
            if pattern:
                group = pattern.format(scene)
                check(png + " source", images[png]["source_sha256"], rows[group + "/0"]["sha256_first"])
                if name != "nr":
                    timings(rows, group, job[name])
        for arm in ("neo", "cycles"):
            ms = float(rows[f"match/next/{scene}/{arm}/0"]["wall_ms"])
            check(scene + " next", ms, job["next_frame"][arm]["ms"])
        if args.pixels:
            pixels(scene, job)
        before, after = job["c128"], job["n128"]
        saving = 100 * (1 - after["mem"] / before["mem"])
        print(f"{scene:20}  {before['ms'] / after['ms']:.2f}x at 128 spp, {saving:.1f}% less peak RSS")
    print("Timings and digests passed." + (" Image metrics passed." if args.pixels else ""))


if __name__ == "__main__":
    main()
