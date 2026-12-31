"""Measure CLI launch through PNG write and exit. Require identical OptiX PNGs.

Pass two CUDA-enabled neoblender executables. Each trial starts a new process.
Only the test's own temporary directories are used for render caches.
"""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

from nvidia_stills import HD, ROOT


def run(binary, scene, root, cache):
    env = dict(os.environ, NEOBLENDER_DAEMON="0", NB_DENOISER="optix",
               NB_ADAPTIVE="0.01", NB_ADAPTIVE_MIN="0", HB_CUDA_WAVEFRONT="1")
    for key in ("OPTIX_CACHE_PATH", "CUDA_CACHE_PATH", "NB_CACHE_DIR"):
        path = cache / key
        path.mkdir(parents=True, exist_ok=True)
        env[key] = str(path)
    png = root / "frame.png"
    png.unlink(missing_ok=True)
    cmd = [binary, "eval", scene, "--pathtrace", png, "--device", "gpu", "--seed", "42",
           "-W", "1920", "-H", "1080", "--samples", "12", "--frame", "0", "--json"]
    start = time.perf_counter_ns()
    p = subprocess.run(cmd, capture_output=True, env=env)
    ms = (time.perf_counter_ns() - start) / 1e6
    if p.returncode:
        raise RuntimeError(f"{binary}: {p.stderr[-2000:]!r}")
    artifact, = json.loads(p.stdout)["artifacts"]
    info = artifact["details"]
    if (info["device"], info["denoiser"], info["requested_spp"]) != ("optix", "optix", 12):
        raise RuntimeError(f"Expected OptiX tracing and denoising: {info}")
    if not any(f.is_file() and f.stat().st_size for f in (cache / "OPTIX_CACHE_PATH").rglob("*")):
        raise RuntimeError(f"OptiX did not populate its private cache: {cache}")
    return ms, png.read_bytes()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reference", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--pairs", type=int, default=4)
    args = parser.parse_args()
    if args.pairs <= 0 or args.pairs % 2:
        parser.error("--pairs must be even and positive for balanced ordering")
    builds = (("reference", args.reference.resolve()), ("candidate", args.candidate.resolve()))
    scenes = [ROOT / name for name in (HD[0], HD[2], HD[3], HD[8], HD[4])]
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        expected = {}
        for scene in scenes:
            for name, binary in builds:
                _, image = run(binary, scene, root, root / name)
                if expected.setdefault(scene, image) != image:
                    raise RuntimeError(f"{scene.name}: PNG changed during priming")
        for trial in range(args.pairs):
            for index, scene in enumerate(scenes):
                for mode in ("primed", "empty"):
                    reverse = (trial + index + (mode == "empty")) % 2
                    for name, binary in (builds[::-1] if reverse else builds):
                        cache = root / name
                        if mode == "empty":
                            cache = root / f"{trial}-{index}-{name}"
                        ms, image = run(binary, scene, root, cache)
                        if image != expected[scene]:
                            raise RuntimeError(f"{scene.name}: PNG changed for {name} ({mode})")
                        print(json.dumps(dict(scene=scene.stem, trial=trial, cache=mode, build=name,
                                              ms=ms, sha256=hashlib.sha256(image).hexdigest())), flush=True)


if __name__ == "__main__":
    main()
