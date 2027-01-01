"""CLI + worker lifecycle tests. Only the Blender data API and scene writer are doubles."""
import concurrent.futures
import json
import os
from pathlib import Path
import py_compile
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import unittest

CLI = Path(sys.argv.pop(1)).resolve()
WORKER = Path("neoblender_bridge/worker.py").resolve()
UNIX = os.name == "posix"

BPY = """
import atexit, os, socket, time
from pathlib import Path
from types import SimpleNamespace as NS
root = Path(os.environ["TMPDIR"])
pid = os.getpid()
(root / f"{pid}.started").touch()
atexit.register((root / f"{pid}.exited").touch)
app = NS(version_string="test")
context = NS(scene=NS(frame_start=1, frame_end=1))
data = NS(objects=[], meshes=[], materials=[], armatures=[], actions=[])
if os.environ.get("REFUSE_BIND"):
    class Denied(socket.socket):
        def bind(self, path):
            raise PermissionError("no local sockets")
    socket.socket = Denied
# Give concurrent cold starts a chance to overlap.
time.sleep(.08)
"""

COMPILER = """
import json, os, time
from pathlib import Path
def detect_gpu_info():
    return dict(gpu_available=False, gpu_backend="CPU", gpu_devices=[])
def compile_scene(scene, out_blend, output):
    path = Path(out_blend)
    if os.environ.get("TRACE_TRANSPORT"):
        with (path.parent / "transport").open("a") as log:
            print("file" if list(path.parent.glob("hb_scene_*.json")) else "inline", file=log)
    if path.stem == "slow":
        path.with_suffix(".busy").touch()
        until = time.monotonic() + 15
        while not path.with_suffix(".release").exists() and time.monotonic() < until:
            time.sleep(.01)
    path.write_text(json.dumps(["v1", os.getpid(), sorted(scene["objects"])]))
    return dict(objects=1, meshes=1, materials=0, rigs=0, actions=0, compile_ms=1.)
"""


def wait_for(condition, limit=6):
    end = time.monotonic() + limit
    while not condition():
        if time.monotonic() >= end:
            raise AssertionError("condition not reached before deadline")
        time.sleep(.03)


def request(path, method):
    with socket.socket(socket.AF_UNIX) as client:
        client.settimeout(3)
        client.connect(str(path))
        client.sendall((json.dumps(dict(method=method, id=1)) + "\n").encode())
        with client.makefile() as reader:
            return json.loads(reader.readline())["result"]


class Bridge(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory(prefix="nbw")
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name).resolve()
        self.src = self.root / "bridge"
        self.src.mkdir()
        shutil.copy(WORKER, self.src)
        for name, text in [("bpy", BPY), ("compiler", COMPILER), ("mathutils", ""), ("inspector", "")]:
            (self.src / (name + ".py")).write_text(text)
        self.env = {k: v for k, v in os.environ.items() if not k.startswith(("NEOBLENDER_", "HYPERBLEND_", "NB_DUMP_", "HB_DUMP_"))}
        self.env.update(TMPDIR=str(self.root), TEMP=str(self.root), TMP=str(self.root),
                        NEOBLENDER_DAEMON="0", NB_DISABLE_METAL="1", RAYON_NUM_THREADS="1",
                        NEOBLENDER_BLENDER_MODE="daemon", NEOBLENDER_BLENDER_IDLE="10",
                        NEOBLENDER_BPY_PYTHON=sys.executable, NEOBLENDER_BRIDGE_DIR=str(self.src))
        self.addCleanup(self.stop_workers)

    def sockets(self):
        return list(self.root.rglob("*.sock"))

    def starts(self):
        return list(self.root.glob("*.started"))

    def stop_workers(self):
        (self.root / "slow.release").touch()
        for path in self.sockets():
            if path.is_socket():
                try:
                    request(path, "shutdown")
                except OSError:
                    pass
        wait_for(lambda: all(p.with_suffix(".exited").exists() for p in self.starts()))

    def cli(self, *args, exe=CLI, **env):
        p = subprocess.run([exe, *args, "--json"], env=dict(self.env, **env),
                           capture_output=True, text=True, timeout=25)
        self.assertEqual(p.returncode, 0, (p.stdout, p.stderr))
        return json.loads(p.stdout)

    def export(self, name, **env):
        script = self.root / (name + ".nb")
        script.write_text(f"{name} = cube(1)\n")
        out = script.with_suffix(".blend")
        self.cli("eval", script, "--blend", out, **env)
        version, pid, objects = json.loads(out.read_text())
        self.assertEqual(objects, [name])
        return version, pid

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_cold_race_warm_reuse_and_idle_reap(self):
        self.env["NEOBLENDER_BLENDER_IDLE"] = "1"
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            results = list(pool.map(self.export, ["one", "two", "three", "four"]))
        self.assertEqual(len(set(results)), 1)
        self.assertEqual(self.export("warm"), results[0])
        self.assertEqual(len(self.starts()), 1)
        self.assertEqual(len(self.sockets()), 1)
        wait_for(lambda: not self.sockets() and len(list(self.root.glob("*.exited"))) == 1)
        self.assertNotEqual(self.export("again"), results[0])

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_warm_inline_large_and_debug_exports(self):
        self.env["TRACE_TRANSPORT"] = "1"
        first = self.export("cold")
        self.assertEqual(self.export("warm"), first)
        large = self.root / "cylinder.nb"
        large.write_text("part = cyl(1,1,segs=512)\n")
        out = large.with_suffix(".blend")
        self.cli("eval", large, "--out", out)
        self.assertEqual(json.loads(out.read_text())[2], ["part"])
        dump = self.root / "debug.json"
        self.assertEqual(self.export("debug", NB_DUMP_SCENE_JSON=str(dump)), first)
        self.assertIn("debug", json.loads(dump.read_text())["objects"])
        self.assertEqual((self.root / "transport").read_text().split(), ["file", "inline", "file", "file"])
        self.assertFalse(list(self.root.glob("hb_scene_*.json")))

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_replaced_socket_survives_old_exit_and_rejects_foreign_jobs(self):
        self.env["NEOBLENDER_BLENDER_IDLE"] = "1"
        _, original = self.export("original")
        path, = self.sockets()
        path.unlink()
        # Bind an independently managed worker at the old address. Its hello
        # carries no identity. Neither a compile nor a shutdown may reach it.
        _, replacement = self.export("replacement", NEOBLENDER_BLENDER_SOCKET=str(path))
        wait_for(lambda: (self.root / f"{original}.exited").exists())
        self.assertEqual(request(path, "ping")["pid"], replacement)
        for args in (["blender", "shutdown"], ["eval", self.root / "original.nb", "--blend",
                                              self.root / "wrong.blend"]):
            p = subprocess.run([CLI, *args], env=self.env, capture_output=True, text=True, timeout=5)
            self.assertNotEqual(p.returncode, 0)
            self.assertIn("identity mismatch", p.stderr)
        self.assertFalse((self.root / "wrong.blend").exists())
        self.assertEqual(request(path, "ping")["pid"], replacement)

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_stale_socket_and_unrelated_file(self):
        path = self.root / "manual.sock"
        self.env["NEOBLENDER_BLENDER_SOCKET"] = str(path)
        path.write_text("unrelated")
        p = subprocess.run([CLI, "blender", "ping"], env=self.env, capture_output=True, timeout=5)
        self.assertNotEqual(p.returncode, 0)
        self.assertEqual(path.read_text(), "unrelated")
        path.unlink()
        with socket.socket(socket.AF_UNIX) as abandoned:
            abandoned.bind(str(path))
        self.assertEqual(self.export("recovered")[0], "v1")

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_same_size_same_time_edit_in_cached_mcp_bridge(self):
        src = self.src / "compiler.py"
        stamp = src.stat().st_mtime_ns
        py_compile.compile(str(src), doraise=True, invalidation_mode=py_compile.PycInvalidationMode.TIMESTAMP)
        with subprocess.Popen([CLI, "mcp"], env=self.env, text=True,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as mcp:
            def compile_scene(version):
                path = self.root / (version + ".blend")
                args = dict(code="boxy = cube(1)", reset=True, out=[str(path)])
                msg = dict(jsonrpc="2.0", method="tools/call", id=version,
                           params=dict(name="nb_eval", arguments=args))
                print(json.dumps(msg), file=mcp.stdin, flush=True)
                reply = json.loads(mcp.stdout.readline())
                self.assertTrue(path.exists(), reply)
                actual, pid, objects = json.loads(path.read_text())
                self.assertEqual((actual, objects), (version, ["boxy"]))
                return pid

            old = compile_scene("v1")
            src.write_text(COMPILER.replace("v1", "v2"))
            os.utime(src, ns=(stamp, stamp))
            self.assertNotEqual(compile_scene("v2"), old)

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_checkout_runtime_and_executable_changes(self):
        first = self.export("first")
        other = shutil.copytree(self.src, self.root / "other")
        second = self.export("second", NEOBLENDER_BRIDGE_DIR=str(other))
        self.assertNotEqual(first, second)
        other_cli = shutil.copy(CLI, self.root / "cli")
        self.assertNotEqual(first, self.export("rebuilt", exe=other_cli))
        runtime = self.root / "python"
        runtime.symlink_to(sys.executable)
        self.env["NEOBLENDER_BPY_PYTHON"] = str(runtime)
        third = self.export("third")
        self.assertNotEqual(first, third)
        runtime.unlink()
        runtime.write_text(f'#!/bin/sh\nexec "{sys.executable}" "$@"\n')
        runtime.chmod(0o700)
        self.assertNotEqual(third, self.export("fourth"))

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_bpy_upgrade_with_unchanged_interpreter(self):
        old = self.export("before")
        (self.src / "bpy.py").write_text(BPY + '\napp.version_string = "upgraded"\n')
        new = self.export("after")
        self.assertNotEqual(new, old)
        self.assertEqual(self.cli("blender", "ping")["blender"]["blender_version"], "upgraded")
        wait_for(lambda: (self.root / f"{old[1]}.exited").exists())

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_live_export_outlasts_ping_and_idle_timeout(self):
        self.env["NEOBLENDER_BLENDER_IDLE"] = "2"
        with concurrent.futures.ThreadPoolExecutor(2) as pool:
            slow = pool.submit(self.export, "slow")
            wait_for(lambda: (self.root / "slow.busy").exists())
            queued = pool.submit(self.export, "queued")
            try:
                time.sleep(5.5)  # longer than the old readiness ping timeout
                self.assertFalse(queued.done())
                self.assertEqual(len(self.starts()), 1)
                (self.src / "compiler.py").write_text(COMPILER.replace("v1", "v2"))
                self.assertEqual(self.export("fresh")[0], "v2")
                self.assertFalse(slow.done())
            finally:
                (self.root / "slow.release").touch()
            self.assertEqual(slow.result()[0], "v1")
            self.assertEqual(slow.result(), queued.result())

    @unittest.skipUnless(UNIX, "Unix sockets")
    def test_manual_and_legacy_sockets(self):
        path = self.root / "neoblender_blender_daemon.sock"
        self.env["NEOBLENDER_BLENDER_IDLE"] = "1"
        pinned = self.export("manual", NEOBLENDER_BLENDER_SOCKET=str(path))
        self.assertEqual(self.sockets(), [path])
        self.assertNotEqual(self.export("auto"), pinned)
        time.sleep(1.6)
        self.assertEqual(self.export("legacy", HYPERBLEND_BLENDER_SOCKET=str(path)), pinned)

    def test_oneshot_and_socket_denial(self):
        for mode in ("oneshot", "auto"):
            self.env.update(NEOBLENDER_BLENDER_MODE=mode, REFUSE_BIND="1")
            self.assertEqual(self.cli("blender", "ping")["blender"]["bridge_mode"], "oneshot")
            self.assertEqual(self.export("isolated")[0], "v1")
            self.assertEqual(self.sockets(), [])
        if not UNIX:
            p = subprocess.run([CLI, "blender", "ping"], capture_output=True, text=True,
                               env=dict(self.env, NEOBLENDER_BLENDER_MODE="daemon"))
            self.assertNotEqual(p.returncode, 0)
            self.assertIn("not available on Windows", p.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
