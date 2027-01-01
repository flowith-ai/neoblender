# Render a Blender project

On Windows, see the [NVIDIA OptiX preview](blend-optix.md) for setup, diagnostics and limitations.

On a Mac with Metal ray tracing and Blender 5.3, run

```sh
neoblender render "scene.blend" --out frame.png
neoblender render "scene.blend" --frame 12 --layer "View Layer" --height 720 --samples 192 --seed 7 --out preview.png --json
```

Choose a new PNG path. Set `NEOBLENDER_BLENDER` to the absolute path of the Blender executable if it is outside the standard app location and PATH. Keep linked libraries, textures and simulation caches beside the project in their original relative locations. Only open projects you trust.

The command uses the saved scene, frame, camera (perspective, orthographic or equidistant fisheye), camera roll and render size including percentage. It renders the active enabled layer or the first enabled layer. Use `--layer` to select another. `--height` preserves the frame aspect ratio. The default is 96 samples with seed 17431. The frame limit is 10 megapixels.

An EEVEE project produces a ray-traced image and a warning about lighting and effects. World shaders can use Light Path’s Is Camera Ray to separate the visible background from lighting and reflections. Directional worlds, including Hosek / Wilkie, Single Scattering and Multiple Scattering skies, are sampled into radiance maps. The multiple scattering model uses an angular mean for indirect light. Small sun discs, twilight colors and shadows can differ.

Motion blur uses the saved shutter position, duration and curve. NeoBlender traces up to 32 times across the exposure, evaluating the camera, objects and geometry at each subframe. The sample budget is shared across times. Linear radiance, alpha and guides are combined before denoising and compositing. Fast motion may show distinct steps. A single sample, rolling shutter or a failed subframe triggers a named warning and a still-frame render if possible.

Blender evaluates the render dependency graph with script auto-execution disabled. NeoBlender traces the geometry, instances, lights and materials on Metal. The command follows the saved scene and layer denoising switches. It applies Cycles film exposure to linear RGB before compositing. The separate display exposure still uses the saved view transform. OpenImageDenoise filters the native linear RGB with albedo and normal guides, preserving the film alpha. When the active compositor output needs only that layer’s Combined image, Blender runs the saved nodes on this film and applies the project color settings. The result is a full-frame 8-bit RGBA PNG. File Output nodes and the video sequencer are disabled. Temporary geometry and film files live next to the destination and can require several GB.

For a raw comparison, add `--no-denoise --no-compositor`. Either flag works independently. Denoising samples the saved camera filter independently per pixel to keep adjacent noise uncorrelated. Raw renders can share a path across pixels, so the prefilter samples may differ even with the same seed. In JSON output, artifact details record `shared_filter`, `denoising`, the actual `denoiser` when enabled, and `compositing`. A graph requiring another pass, layer or scene returns the uncomposited image with a warning naming the dependency.

Read stderr or the JSON `warnings` for approximations and skipped post-processing. The renderer integrates spatially varying emission inside material volumes. Overlapping media and very fine density detail can differ. Unsupported active shader graphs, external volume grids, modern hair curves and other unsupported geometry can stop the command. Registered text scripts stay disabled. A blocked script driver can also stop evaluation. Legacy particle hair and supported material volumes are handled separately. A failed render never publishes a partial PNG.

For scenes lit by emissive meshes, small, distant or occluded light sources can leave dark or noisy regions at low sample counts. Inspect the named materials in the warnings. Increase `--samples` for a convergence check. Backlit strands, layered subsurface shaders and overlapping material volumes can retain differences even at high sample counts.
