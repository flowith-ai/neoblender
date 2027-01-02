"""A synthetic camera is used only for projects with no assigned camera."""


def fit(corners, aspect_x, aspect_y):
    """Center an oriented bounding box and fit both sides of the film gate.

    Input positions are in camera axes, before translation. The camera
    looks along -Z. Leave a margin even for geometry on the nearest face.
    """
    lo, hi = corners
    center = (hi + lo) * 0.5
    extent = (hi - lo) * 0.5
    half = max(extent[0] / aspect_x, extent[1] / aspect_y, 1e-4) * 1.1
    return center, half, extent[2]


def frame_bounds(camera, scene, graph):
    import numpy as np
    from mathutils import Vector

    axes = camera.rotation_euler.to_matrix()
    low, high = np.full(3, np.inf), np.full(3, -np.inf)
    for instance in graph.object_instances:
        o = instance.object
        if not instance.show_self or o.type not in {
            "MESH",
            "CURVE",
            "SURFACE",
            "FONT",
            "META",
            "CURVES",
            "POINTCLOUD",
            "GREASEPENCIL",
        }:
            continue
        if o.hide_render or not o.visible_camera:
            continue
        box = np.asarray(o.bound_box, dtype=float)
        if box.shape != (8, 3) or not np.isfinite(box).all() or np.all(box == box[0]):
            continue
        transform = np.asarray(axes.transposed().to_4x4() @ instance.matrix_world)
        points = box @ transform[:3, :3].T + transform[:3, 3]
        low = np.minimum(low, points.min(0))
        high = np.maximum(high, points.max(0))
    if not np.isfinite([low, high]).all():
        return False

    data = camera.data
    data.ortho_scale = 1
    frame = data.view_frame(scene=scene)
    x, y = (max(abs(p[i]) for p in frame) for i in (0, 1))
    scale = abs(frame[0].z) if data.type == "PERSP" else 1
    center, half, depth = fit((low, high), x / scale, y / scale)
    if data.type == "ORTHO":
        data.ortho_scale = half
    camera.location = axes @ Vector(center + (0, 0, depth + half))
    data.clip_start = min(data.clip_start, half * 0.1)
    data.clip_end = max(data.clip_end, 2 * (half + 2 * depth))
    return True


def ensure_camera(scene, strict, notes):
    import bpy
    from mathutils import Vector

    if scene.camera:
        return
    if strict:
        raise ValueError(f"scene {scene.name}: no active camera")
    cameras = [o for o in scene.objects if o.type == "CAMERA" and not o.hide_render]
    if cameras:
        scene.camera = cameras[0]
        notes.add(f"{scene.name}: no active camera, using {scene.camera.name_full}")
        return
    # Keep the saved orientation, but its pivot and zoom can be unrelated
    # to the visible geometry (especially for small imported assets).
    screen = bpy.context.screen
    regions = (
        (a.spaces.active.region_3d for a in screen.areas if a.type == "VIEW_3D")
        if screen
        else ()
    )
    view = next((v for v in regions if v and v.view_distance > 0), None)
    data = bpy.data.cameras.new("Preview")
    camera = bpy.data.objects.new("Preview", data)
    scene.collection.objects.link(camera)
    scene.camera = camera
    if view:
        camera.rotation_euler = view.view_rotation.to_euler()
        camera.location = view.view_location + view.view_rotation @ Vector(
            (0, 0, view.view_distance)
        )
        if view.view_perspective == "ORTHO":
            data.type = "ORTHO"
            data.ortho_scale = 1.5 * view.view_distance
    else:
        camera.location = (2, -3, 2)
        camera.rotation_euler = (-camera.location).to_track_quat("-Z", "Y").to_euler()
    fitted = frame_bounds(camera, scene, bpy.context.evaluated_depsgraph_get())
    framing = "evaluated bounds" if fitted else "viewport (no visible bounds)"
    notes.add(
        f"{scene.name}: no active camera, using {camera.name} with approximate {framing}"
    )


def render_window(render, width, height):
    """Convert Blender's bottom-left normalized region to a top-left film."""
    left = int(render.border_min_x * width)
    right = int(render.border_max_x * width)
    top = height - int(render.border_max_y * height)
    bottom = height - int(render.border_min_y * height)
    if not (0 <= left < right <= width and 0 <= top < bottom <= height):
        raise ValueError(f"empty or invalid render border at {width} x {height}")
    return left, top, right - left, bottom - top
