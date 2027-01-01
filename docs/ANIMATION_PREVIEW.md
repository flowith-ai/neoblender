# Review the whole animation first

Run this as soon as the shot moves. Supply a native scene JSON or a DSL file.
The only extra runtime requirement is FFmpeg on PATH.

```sh
neoblender preview shot.nb
neoblender preview shot.json --aspect 4:5 --subject hero --allow-contact 'tile*:tile*' --json
neoblender preview shot.json --aspect 4:5 --subject hero --accurate -o lighting.mp4
```

Watch the full MP4. Inspect the contact sheet, especially the frames around
a reported issue. Make a small edit and rerun the same command. Check the
subject ID before acting on a warning. For delivery use `render --mp4` with
your final settings.

| Mode | Long edge | Samples | Best for |
| --- | ---: | ---: | --- |
| Default | 300 px | 8 | Blocking, camera motion, contact, framing |
| `--accurate` | 480 px | 16 | Lighting, reflections, depth of field, glass |

Both modes use the native path tracer and request denoising. They keep the
scene's lighting, camera background, focus, aperture, grade and look. The
default aspect is 16:9. Set the intended gate with `--aspect W:H` or pass
both `-W` and `-H` (even, 8 through 1024). Every source frame is included at
the original rate (1–120 fps), with a fixed sample seed and no shutter blur.
In fast mode, dense glass meshes (at least 1024 triangles) with zero emission
strength are omitted while their projected bounding sphere spans less than
a quarter pixel. The count of newly rendered frames with this shortcut is
`counts.simplified`. It can affect reflections. The checks and accurate mode
always use full geometry.

Low sample counts, denoising, fine texture and bright highlights can differ
from a final render. CPU fallback can be much slower. This step doesn't add
sound, cuts, titles or other compositing.

## Outputs

The defaults are `shot.fast.mp4`, `shot.fast.sheet.png` and
`shot.fast.checks.json`. Accurate uses `shot.accurate.*`. A custom MP4 name
sets the base name for all three files. Use a writable output directory.
The PNG labels up to nine evenly spaced frames with the source frame number
and elapsed seconds. For a single frame it shows one tile.

Text output lists inclusive ranges, object IDs, a second object where applicable
and a brief explanation. Warnings don't make the command fail. With `--json`,
the same report is in `preview`, with file paths in `artifacts`. A finding in
`preview.issues` looks like this.

```json
{
  "frame": 12, "end_frame": 15, "kind": "occluded",
  "object": "hero", "other": "screen", "detail": "100% of subject rays blocked"
}
```

The range combines consecutive hits on the same objects. The measurement in
`detail` is from the first hit. `sheet_frames` lists the frames in the PNG.
For MCP, call `nb_eval`, then `nb_render` with these arguments. The result
includes text, JSON and the PNG inline. File paths are local to the server.

```json
{
  "mode": "preview", "out": "review.mp4", "width": 240, "height": 300,
  "subject": "hero", "allow_contact": ["tile*:tile*", "ball:holder"], "accurate": false
}
```

## What the checks measure

The automatic subject is the first central hit or its animated parent, with
a fallback to a moving or visible mesh. The choice stays fixed. For an entrance,
rack focus, handoff, or a shot starting on scenery, set `--subject ID`. It
includes child meshes. Use stable IDs rather than display names.

- **penetration** checks camera-visible meshes moving independently. It uses
  world bounds to find candidates and tests up to seven points inside both
  meshes. A point must clear both surfaces by more than 1.5% of the smaller
  minimum bounding-box extent. Exact touch, rigid assemblies and static pairs
  are skipped. Use `--allow-contact A:B` for intended intersections. The order
  doesn't matter. Each end can name an ancestor or use a trailing prefix
  wildcard. Repeat for more pairs. This only suppresses penetration for those
  pairs. Use narrow patterns. For example, `'tile*:tile*'` also hides a deep
  intersection between matching tiles.
- **out_of_frame** means the subject is absent or its projected box is outside
  the image. **occluded** means at least 75% of sampled rays hitting the subject
  encounter an opaque object first. The report names the most common blocker.
  This uses a 9 by 9 grid over the projected subject. Glass transmits these rays.
- **focus** means even the sharpest visible sample has a predicted circle of
  confusion larger than 1.5% of the frame height.
- **camera_jump** checks for a large one-frame shift, turn or zoom.
  **camera_flip** detects a forward or up axis turning more than 100 degrees.
  **speed_change** looks for a greater than sixfold change in substantial
  camera or animated-object motion between successive frame intervals.
- **flicker** identifies a one-frame brightness pulse in at least four of 64
  image tiles, compared with both neighbours. The named object is the most
  common surface under those tile centres. Check lights and reflections as
  well. A passing highlight can produce the same signal.

Checks run at source frames, including reused frames. They are sampling
heuristics. Thin, open, partially clipped or fast-moving shapes can be missed.
Intentional exits, cuts, fast highlights and transfers of focus can be flagged.
Review the surrounding motion before changing the shot.

## Reuse during edits

Keep the source path stable (in MCP, the output path). Each mode stores the
latest image per frame index under the NeoBlender cache directory in `preview/`.
Set `NB_CACHE_DIR` to choose the cache root. The cache contains rendered pixels.
Pass `--no-cache` to skip reading and writing this preview cache.

A change to a camera, focal length or object track invalidates poses where the
evaluated camera or world transforms changed, including interpolation, parents
and bones. Held poses can reuse the preceding image in memory. An animated
renderer updates scene geometry within the run. Each invocation re-encodes
the movie, rebuilds the sheet and checks every frame. Inspect `counts.rendered`,
`counts.cached` and `counts.held`. Their sum is the output frame count.

A global lens edit may change the entire clip. Changes to geometry, materials,
lighting, scene settings, texture contents, renderer or resolution can invalidate
the whole cache. Persistent reuse is disabled for unstable external inputs
and clips exceeding 256 MiB of raw RGBA. Keep loose textures next to the scene
or in the working directory. A matching working-directory path wins.
