# Resuming a path-traced movie

For a native CPU or Metal timeline, run the same command after a stop. Keep
the input files and output path in place. Start with a timing probe to decide
on the resolution and sample budget.

```sh
neoblender render scene.json --mp4 clip.mp4 --mp4-pathtrace -W 1280 -H 720 -s 32 --device gpu --shutter 0.5 --estimate
neoblender render scene.json --mp4 clip.mp4 --mp4-pathtrace -W 1280 -H 720 -s 32 --device gpu --shutter 0.5 --allow-cpu-fallback --json
```

- `--estimate` times a few low-cost exposures and exits before writing the
  movie. The JSON report has a `video_estimate` object with `seconds`,
  `frames`, dimensions and `requested_spp`. Pilot samples never enter the film.
- A normal render reports an initial estimate and one line per completed
  frame on stderr. With `--json`, read the JSON objects with events
  `video_start` and `video_frame` there. Other diagnostics may be interleaved.
  Stdout remains one JSON document with artifact details including
  `resumed_frames` and `fallback_frames`.
- `frame` and the fallback list use the original timeline numbers.
  `done` counts delivered frames, including the restored prefix. The ETA
  covers the remaining frames, excluding final encoder flush. It uses the
  measured cost across the shot, calibrated by recent frame intervals.
  Longer GPU clips use the median of three passes at each probe location.
  The start event includes these per-frame estimates in `probe_seconds`.
  The forecast excludes isolated CPU replacements from the GPU rate.
  Each `video_frame` includes `eta_seconds` and a planning range in
  `eta_min_seconds` and `eta_max_seconds`. The range covers the central
  80% of up to 60 observed cost ratios and the recent pace, with a 15%
  allowance for forecast error. All three reach zero at completion.
  Unexpected stalls or camera cuts can take the actual time outside this range.
- With a positive shutter and a timeline evaluator, each GPU refit holds
  objects at the midpoint of its interval, just like CPU motion steps.
  GPU camera rays still interpolate between one-sided boundary poses.
  Metal video filtering mirrors color, albedo and normals beyond the frame.
  It measures exposure on the original image and preserves the output size.
- Metal retries interrupted fixed-rate trace commands in shorter row
  ranges. It restores the previous color, albedo, normal and count data
  before replay. A command initially targets at most one million expanded
  paths, down to the smallest legal row strip. Slow successful submissions
  also reduce the next strip size. Sample intervals, camera poses, weights and
  accumulation order stay fixed. A failed geometry update or filter cannot
  safely replay as a tracing command.
- Auto can finish a failed frame on CPU and open a fresh GPU session on
  the next frame. An explicit `--device gpu` remains strict unless
  `--allow-cpu-fallback` is present. Initial GPU capability checks still
  apply. CPU and GPU use different samplers and denoisers, so a switch can
  change pixels. Inspect the listed frames and their neighbors.

## Local checkpoint

The file beside the destination ends in `.nb-frames`. It holds uncompressed
RGBA (four bytes per pixel per frame) and two alternating history slots
(up to 144 additional bytes per pixel for Metal preview reuse). Leave
space for the encoded movie too. The file is locked during use. Every
commit includes checksums and is flushed before the progress event.
The writer replays the verified prefix through FFmpeg and resumes tracing
at the missing frame. An explicit CPU neighbor filter can also evaluate
one preceding observation to warm the filter.

The key covers scene data, texture and world image bytes, timeline range,
render settings, backend, renderer environment and executable. A change
starts a separate file. After successful encoding, the movie is published
atomically and its checkpoint is removed. Abandoned versions can be removed
manually when no render uses them. Treat checkpoints as private render data.

This workflow covers the normal path-traced timeline on CPU and Metal.
Studio rasterization, NVIDIA device history and experimental still-per-frame,
transport and shot reconstruction paths do not use this checkpoint format.
