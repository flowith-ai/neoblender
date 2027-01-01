"""blender -b -Y --factory-startup --python-exit-code 1 -P neoblender_bridge/test_scene_fidelity.py"""
import math
import sys
import tempfile
import warnings
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compiler import compile_scene


def track(kind, values, frames=(0, 2), ease="linear"):
    return {"target_id": "cam", "channel": {"kind": kind}, "keyframes": [
        {"frame": f, "value": v if isinstance(v, list) else [v] * 3, "easing": {"type": ease}}
        for f, v in zip(frames, values)
    ]}


def close(a, b):
    assert math.isclose(a, b, abs_tol=2e-5), (a, b)


def lens_at(frame):
    s = bpy.context.scene
    s.frame_set(int(frame), subframe=frame % 1)
    return s.camera.data.lens


def light(name, **kwargs):
    return {"id": name, "kind": dict(type=name, **kwargs), "color": [.2, .3, .6], "energy": 19}


spec = {
    "cameras": [dict(id="cam", sensor_width_mm=24, dof_fstop=2, position=[0, -4, 0], target=[0, 0, 0])],
    "timeline": {"end_frame": 10, "fps": 23.976},
    "animations": [track("camera_target", [[0, 0, 0], [0, 4, 0]]),
                   track("camera_lens", [30, 60, 42, 52], (0, 2, 8, 10), "catmull_rom")],
    "environment": {"preset": "solid", "strength": .7, "camera_background": [.2, .3, .4],
                    "grade": {"view": "neutral", "exposure": -1.5}},
    "lights": [light("point", radius=.43), light("area", size=[1, 3]),
               light("sun", angle_deg=3), light("spot", spot_deg=37, blend=.2)],
    "materials": {"test": {"metallic": .6, "anisotropic": .25, "graph": {
        "mapping_location": [0, 0, .3], "mapping_scale": [2, 3, 4], "noise_scale": 7, "detail": 3,
        "roughness": .45, "lacunarity": 2, "roughness_map": {
            "from_min": 0, "from_max": 1, "to_min": .2, "to_max": .8, "clamp": True},
        "bump": {"strength": .4, "distance": .1, "filter_width": .25}}}},
}
with tempfile.TemporaryDirectory() as folder:
    dest = str(Path(folder) / "shot.blend")
    stats = compile_scene(spec, dest, output={"width": 240, "height": 360, "shutter": .4})
    assert any("shutter" in n for n in stats["warnings"])
    bpy.ops.wm.open_mainfile(filepath=dest, use_scripts=False)
    scene = bpy.context.scene
    assert scene.view_settings.view_transform == "Khronos PBR Neutral"
    close(scene.view_settings.exposure, -1.5)
    r = scene.render
    assert (r.resolution_x, r.resolution_y, r.resolution_percentage) == (240, 360, 100)
    close(r.fps / r.fps_base, 23.976)
    assert r.use_motion_blur and r.motion_blur_position == "START"
    close(r.motion_blur_shutter, .4)
    cam = scene.camera.data
    assert cam.sensor_fit == "HORIZONTAL" and cam.dof.use_dof
    close(cam.sensor_width, 24)
    close(cam.dof.aperture_fstop, 2)
    # At t=.25 of [2,8], non-uniform Hermite slopes are 9 and -6.
    t = .25
    close(lens_at(3.5), 60 + (42-60)*t*t*(3-2*t) + 9*t*(1-t)**2 + 6*t*t*(1-t))
    lens_at(.75)
    close((scene.camera.location - cam.dof.focus_object.location).length, 5.5)
    backgrounds = [n for n in scene.world.node_tree.nodes if n.type == "BACKGROUND"]
    close(backgrounds[0].inputs["Strength"].default_value, .7)
    close(backgrounds[1].inputs["Color"].default_value[1], .3)
    close(backgrounds[1].inputs["Strength"].default_value, 1)
    lights = bpy.data.lights
    close(lights["area"].size_y, 3)
    close(lights["sun"].angle, math.radians(3))
    close(lights["point"].shadow_soft_size, .43)
    close(lights["spot"].spot_size, math.radians(37))
    close(lights["spot"].spot_blend, .2)
    close(lights["spot"].shadow_soft_size, 0.)
    for lamp in lights:
        close(lamp.energy, 19)
        close(lamp.color[2], .6)
    nodes = bpy.data.materials["test"].node_tree.nodes
    shader = next(n for n in nodes if n.type == "BSDF_PRINCIPLED")
    close(shader.inputs["Metallic"].default_value, .6)
    close(shader.inputs["Anisotropic"].default_value, .25)
    assert shader.inputs["Roughness"].links[0].from_node.type == "MAP_RANGE"
    bump = shader.inputs["Normal"].links[0].from_node
    close(bump.inputs["Height"].links[0].from_node.inputs["Scale"].default_value, 7)
    close(bump.inputs["Filter Width"].default_value, .25)

lens = track("camera_lens", [30, 60, 90], (0, 2, 4), "ease_in_out")
lens["keyframes"][0]["easing"] = dict(type="bezier", x1=1/3, x2=2/3, y1=.2, y2=.3)
spec["animations"][1:] = [lens, track("camera_focus", [3, 5])]
assert not compile_scene(spec, output={"exposure": 2, "shutter": 0})["warnings"]
close(lens_at(1), 30 + 30 * (.2*3 + .3*3 + 1) / 8)
close(lens_at(2.5), 60 + 30 * .25**2 * (3 - 2*.25))
assert not bpy.context.scene.render.use_motion_blur
assert bpy.context.scene.view_settings.view_transform == "Khronos PBR Neutral"
close(bpy.context.scene.view_settings.exposure, 2)
assert bpy.context.scene.camera.data.dof.focus_object is None
lens_at(.75)
close(bpy.context.scene.camera.data.dof.focus_distance, 3.75)
spec["animations"] = [track("camera_lens", [24, 30], ease="spring")]
spec["environment"]["hdri_path"] = "deliberately-absent.exr"
with warnings.catch_warnings(record=True) as emitted:
    warnings.simplefilter("always")
    notes = compile_scene(spec, output={"view": "reinhard", "motion_steps": 4})["warnings"]
    assert set(notes) <= {str(w.message) for w in emitted}
    for part in ("Spring", "motion_steps", "reinhard", "deliberately-absent"):
        assert any(part in n for n in notes), notes
# The background image must survive moving the output away from its source.
with tempfile.TemporaryDirectory() as folder:
    bg = bpy.data.images.new("test-background", 2, 2)
    bg.filepath_raw = str(Path(folder) / "pixel.png")
    bg.file_format = "PNG"
    bg.save()
    stats = compile_scene({"environment": {"preset": "solid", "camera_background_map": {
        "path": bg.filepath_raw, "srgb": False, "nearest": True, "flip_y": True
    }}})
    assert not stats["warnings"]
    assert bpy.context.scene.view_settings.view_transform == "AgX"
    texture = next(n for n in bpy.context.scene.world.node_tree.nodes if n.type == "TEX_IMAGE")
    assert texture.image.packed_file and texture.image.colorspace_settings.name == "Non-Color"
    assert texture.interpolation == "Closest"
    close(texture.inputs["Vector"].links[0].from_node.inputs["Scale"].default_value.y, -1.)
print("Scene fidelity checks passed")
