"""A synthetic camera is used only for projects with no assigned camera."""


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
    # Render the saved 3D view when possible, without opening a UI or
    # running a script from the file. Keep a deterministic bounds fallback.
    regions = (a.spaces.active.region_3d for a in bpy.context.screen.areas if a.type == "VIEW_3D")
    view = next((v for v in regions if v and v.view_distance > 0), None)
    data = bpy.data.cameras.new("Preview")
    camera = bpy.data.objects.new("Preview", data)
    scene.collection.objects.link(camera)
    scene.camera = camera
    if view:
        camera.rotation_euler = view.view_rotation.to_euler()
        camera.location = view.view_location + view.view_rotation @ Vector((0, 0, view.view_distance))
        data.lens = 25
        if view.view_perspective == "ORTHO":
            data.type = "ORTHO"
            data.ortho_scale = 1.5 * view.view_distance
        framing = "saved viewport orientation"
    else:
        corners = [
            o.matrix_world @ Vector(p)
            for o in scene.objects
            if o.type == "MESH" and not o.hide_render
            for p in o.bound_box
        ]
        center = sum(corners, Vector()) / max(len(corners), 1)
        radius = max((p - center).length for p in corners) if corners else 1
        camera.location = center + Vector((2, -3, 2)) * max(radius, 0.1)
        camera.rotation_euler = (center - camera.location).to_track_quat("-Z", "Y").to_euler()
        framing = "mesh bounds"
    notes.add(f"{scene.name}: no active camera, using {camera.name} with approximate {framing}")
