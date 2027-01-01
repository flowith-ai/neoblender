# Review the whole animation first

Run this as soon as the shot moves. Supply a native scene JSON or a DSL file.
The only extra runtime requirement is FFmpeg on PATH.

```sh
neoblender preview shot.nb
neoblender preview shot.json --aspect 4:5 --subject hero --allow-contact 'row1.*:row1.*' --json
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

Start with the first line. It gives the number of issues to review and
the three paths. The terminal prints up to five lines in total. If a likely
assembly overlap exists, the last line gives the count. The JSON file always
has the full list. Warnings leave the exit code unchanged. With `--json` the
same report is available in `preview` and the files in `artifacts`.

- `issues` ranks collisions between different sets of repeated parts first.
  `issue_count` counts groups, so one problem affecting many pins takes one line.
  Every finding includes `kind`, `object`, `other`, `frame`, `end_frame` and `detail`.
  Frame numbers are inclusive. Read `ranges` for exact intervals, including
  gaps. A jump's return speed or a simultaneous flash can appear in `related`.
- A penetration group names the deepest pair. `pair_count`, `peak_frame`,
  `tied_peaks`, `depth_mm` and `thickness_percent` describe its scale and
  timing. `additional_sat_pairs` counts pairs confirmed only by separating
  axes. Each entry in `pairs` has its own ranges, starting depth and peak.
  To try a correction at the peak, translate `move_object` by `depth` times
  `direction` in world space. Check the surrounding frames again. Moving a
  parent can affect other contacts.
- `depth` and `initial_depth` use scene units. The CLI shows millimeters for
  JSON with units or DSL with a `units(...)` declaration. Without units, it
  uses a percentage of the thinner part's estimated thickness. `depth_mm`
  and `mm_per_unit` are then null. An MCP scene with the default meter scale
  does not preserve whether meters were declared, so it uses percentages.
- Expand `assemblies` to check initial overlaps. Pairs whose keyed scale
  keeps a part smaller than one pixel for the entire contact appear in
  `subpixel_contacts`. Neither list counts toward the headline.
- `subjects` records the object and frame range at each handoff. `subject`
  is the last selection. `sheet_frames` lists the frames in the PNG.

For MCP, call `nb_eval`, then `nb_render` with these arguments. The result
includes text, JSON and the PNG inline. File paths are local to the server.

```json
{
  "mode": "preview", "out": "review.mp4", "width": 240, "height": 300,
  "subject": "hero", "allow_contact": ["row1.*:row1.*", "ball:holder"], "accurate": false
}
```

## What the checks measure

Automatic tracking scores parts or their animated parents by camera aim,
focus depth, screen position, size and motion. It prefers visible candidates
at acquisition. A sharp camera target is preferred. When the target falls
outside the depth of field, the tracker uses the center of the focus plane.
This also handles imported cameras with a direction marker close to the lens.
When the aim or relative focus shifts, another candidate
must win for two frames to take over. A fixed aim and focus retain the
subject even during an exit or occlusion. Use `--subject ID` to pin an object
and its children, especially for an entrance or an ensemble shot.

- **penetration** checks independently moving camera-visible meshes. For
  small closed convex pairs, separating axes confirm overlaps deeper than
  3% of the estimated thinner dimension, even when interior probes miss.
  For other pairs, up to 21 probes cover the center, axes, inset edges and
  facing extremal vertices. A sample must clear both surfaces by more than
  1.5% of the smaller minimum bounding-box extent. Exact touches, rigid
  assemblies and static pairs are skipped. An opening fit
  stays in `assemblies` unless its depth increases by more than two full contact
  bands (6% of the initial estimated thickness). A new contact after the first
  frame is actionable. A reseated opening fit retains its initial baseline.
- Small convex meshes (up to 256 triangles and 512 vertices) use face normals
  and edge cross products for a separating translation. For dense or concave
  shapes, `projection_bound` gives an upper bound along tested axes. A tighter
  `sphere_bound` can clear a compact part against nearby triangles, for
  example a ball moving through a curved channel.
  This can overestimate the local correction, particularly for hollow shapes.
- Numeric runs in the moving part IDs identify repeated parts. In
  `rack1.pin3` and `rack2.pin3` the outer index differs, so their overlap is
  ranked separately from `rack1.pin3` and `rack1.pin4`. Cross-group pairs at
  different positions are listed separately with `staggered: true`. Contacts between one
  moving assembly and stationary supports share a group. Grouping is a
  naming heuristic. Inspect each pair before making a blanket exception.
- Declare intentional intersections with `--allow-contact A:B`. The order
  doesn't matter. Each end can name an ancestor or use a trailing prefix
  wildcard. Repeat for more pairs. Use a narrow pattern such as
  `'row1.*:row1.*'` to keep collisions with other rows visible. This only
  suppresses penetration findings for matching pairs.
- **out_of_frame** means the subject is absent or its projected box is outside
  the image. **occluded** means at least 75% of sampled rays hitting the subject
  encounter an opaque object first. The report names the most common blocker.
  This uses a 9 by 9 grid over the projected subject. Glass transmits these rays.
- **focus** means even the sharpest visible sample has a predicted circle of
  confusion larger than 1.5% of the default 16:9 view height. The equivalent
  limit in sensor widths is fixed across aspect ratios. The message reports
  the blur as a percentage of the actual output height.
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
