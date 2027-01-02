"""Re-evaluate changing shutter topology without restarting Blender.

The parent sends one request after consuming and dropping the previous
snapshot. Each iteration reopens the file with scripts disabled. Never
carry an evaluated mesh, frame state or module-level export cache over.
"""

import gc
import json
import runpy
import sys
from pathlib import Path

import bpy

root = Path(__file__).resolve().parent
initial = sys.path[:]
modules = set(sys.modules)
for line in sys.stdin.buffer:
    job = json.loads(line)
    out = Path(job["out"])
    sys.argv[-1] = line.decode()
    capture = runpy.run_path(str(root / "instanced.py"))
    bpy.utils.unregister_class(capture["Export"])
    del capture
    sys.path[:] = initial
    for name in set(sys.modules) - modules:
        source = getattr(sys.modules[name], "__file__", None)
        if source and Path(source).parent == root:
            del sys.modules[name]
    gc.collect()
    (out / "snapshot-ready").touch(exist_ok=False)
