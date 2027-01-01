"""Capture a Blender render graph and preview its expanded triangles on OptiX."""

import argparse
import json
import os
import subprocess
import time
from pathlib import Path

from height_fields import finish_capture

HERE = Path(__file__).resolve().parent
BINARY = HERE.parents[1] / "target/release/examples" / ("production.exe" if os.name == "nt" else "production")


def capture(blender, blend, out, height):
    job = json.dumps(dict(out=str(out), height=height))
    cmd = [
        blender, "-b", "--factory-startup", "-Y", blend,
        "--python-exit-code", "1", "--python", HERE / "capture.py", "--", job,
    ]
    log = out / "capture.log"
    with log.open("wb") as f:
        subprocess.run(
            cmd, stdout=f, stderr=subprocess.STDOUT, check=True,
            env=dict(os.environ, NB_BENCH_LAUNCH_NS=str(time.time_ns())),
        )
    rows = [json.loads(s[7:]) for s in log.read_bytes().splitlines() if s.startswith(b"RESULT ")]
    if len(rows) != 1:
        raise RuntimeError(f"missing or ambiguous capture result in {log}")
    row = rows[0]
    finish_capture(out, row["atlas_side"], row["tiles"])


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("blend", type=Path)
    p.add_argument("out", type=Path, help="new directory for the snapshot and preview.png")
    p.add_argument("--blender", default=os.getenv("NEOBLENDER_BLENDER", "blender"))
    p.add_argument("--renderer", type=Path, default=BINARY)
    p.add_argument("--height", type=int, default=1080)
    p.add_argument("--samples", type=int, default=256)
    p.add_argument("--seed", type=int, default=42)
    args = p.parse_args()
    if not args.blend.is_file() or not args.renderer.is_file():
        p.error("need a .blend and a CUDA build of the production example")
    if min(args.height, args.samples) < 1 or args.seed < 0:
        p.error("height and samples must be positive and the seed nonnegative")
    out = args.out.resolve()
    out.mkdir(parents=True, exist_ok=False)
    print(f"Capturing {args.blend} (see {out / 'capture.log'})", flush=True)
    capture(args.blender, args.blend.resolve(), out, args.height)
    subprocess.run(
        [args.renderer.resolve(), out, out / "preview.png", str(args.samples), str(args.seed)],
        check=True,
        env=dict(os.environ, NB_OPTIX_QUALITY="1", NB_DENOISER="optix", NB_ADAPTIVE="0.01", NB_ADAPTIVE_MIN="0"),
    )


if __name__ == "__main__":
    main()

