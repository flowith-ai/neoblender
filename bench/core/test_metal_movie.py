"""Hardware regression for missed intersections across consecutive refits.

Run with a release CLI, ffmpeg and a ray-tracing Metal device:
    python3 bench/core/test_metal_movie.py target/release/neoblender

Pass --queue PATH to take a fresh FIFO ticket for each invocation.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


SCENE = """timeline(start=1,end=8,fps=24)
part=cube(.43)|move(-.5,0,0)|mat("gold")
plane(8)|move(0,0,-.45)
light_area("key",pos=(1,-4,4),energy=120)
cam("a",pos=(.6,-3,1),target=(0,0,0),lens=44)
anim(part,1..8,to_pos=(.6,0,.15),ease="linear")
"""


def movie(command, folder, run):
    path = folder / f"take-{run}.mp4"
    output = subprocess.check_output(
        [
            *command, "eval", folder / "moving.nb", "--device", "gpu",
            "--mp4", path, "--mp4-pathtrace", "--mp4-range", "1:8",
            "--shutter", "0.5", "--motion-steps", "8", "-W", "512", "-H", "384",
            "-s", "32", "--seed", "137", "--json",
        ],
        env=dict(os.environ, NEOBLENDER_DAEMON="0", NB_VIDEO_RGB="1", NB_CORE_PACED="1"),
    )
    info = json.loads(output)["artifacts"][0]["details"]
    if not info["gpu"] or info["cpu_frames"] or info["frames"] != 8 or info["resumed_frames"]:
        raise AssertionError(f"expected eight fresh GPU frames, got {info}")
    # Compare decoded RGB. Container metadata is allowed to change.
    data = subprocess.check_output(
        ["ffmpeg", "-v", "error", "-i", path, "-pix_fmt", "rgb24", "-f", "rawvideo", "pipe:1"]
    )
    size = 512 * 384 * 3
    if len(data) != 8 * size:
        raise AssertionError(f"wrong decoded size in run {run}: {len(data)}")
    return [hashlib.sha256(data[i:i + size]).hexdigest() for i in range(0, len(data), size)]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("cli", type=Path)
    parser.add_argument("--queue", type=Path)
    parser.add_argument("--runs", type=int, default=32)
    args = parser.parse_args()
    if args.runs < 2:
        parser.error("need at least two runs")
    command = [args.queue, "--run", args.cli] if args.queue else [args.cli]
    with tempfile.TemporaryDirectory() as tmp:
        folder = Path(tmp)
        (folder / "moving.nb").write_text(SCENE)
        reference = movie(command, folder, 1)
        for run in range(2, args.runs + 1):
            frames = movie(command, folder, run)
            for i, (expected, actual) in enumerate(zip(reference, frames), 1):
                if actual != expected:
                    raise AssertionError(f"run {run}, frame {i} differs from run 1: {actual} vs {expected}")
    print(f"Matched {args.runs} fresh renders of all eight frames")


if __name__ == "__main__":
    main()
