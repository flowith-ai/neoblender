# Render a Blender project

On Windows, see the [NVIDIA OptiX preview](blend-optix.md) for setup, diagnostics and limitations.

On a Mac with Metal ray tracing and Blender 5.3, run

```sh
neoblender render "scene.blend" --out frame.png
neoblender render "scene.blend" --frame 12 --layer "View Layer" --height 720 --samples 192 --seed 7 --out preview.png --json
```

Choose a new PNG path. Set `NEOBLENDER_BLENDER` to the absolute path of the Blender executable if it is outside the standard app location and PATH. Keep linked libraries, textures and simulation caches beside the project in their original relative locations. Only open projects you trust.

The command uses the saved scene, frame, camera (perspective, orthographic or equidistant fisheye), camera roll and render size including percentage. By default it renders the layers used by the active compositor. Without compositing it uses the active enabled layer or the first enabled layer. Combine `--layer` and `--no-compositor` to isolate a layer. `--height` preserves the frame aspect ratio. The default is 96 samples with seed 17431. The frame limit is 10 megapixels.

An EEVEE project produces a ray-traced image and a warning about lighting and effects. World shaders can use Light Path’s Is Camera Ray to separate the visible background from lighting and reflections. Directional worlds, including Hosek / Wilkie, Single Scattering and Multiple Scattering skies, are sampled into radiance maps. The multiple scattering model uses an angular mean for indirect light. Small sun discs, twilight colors and shadows can differ.

Motion blur uses the saved shutter position, duration and curve. NeoBlender traces up to 32 times across the exposure, evaluating the camera, objects and geometry at each subframe. The sample budget is shared across times. When the geometry layout stays compatible, one Blender process exports the base meshes once and records changes in transforms, deforming vertices, lamps, animated materials and the camera. Other scenes use complete subframe captures. Small single-layer exposures can load display settings while the native renderer traces the film. The JSON field `shutter_cache` records the chosen path. Linear radiance, alpha and guides are combined before denoising and compositing. Fast motion may show distinct steps. A single sample, rolling shutter or a failed subframe triggers a named warning and a still-frame render if possible.

Blender evaluates the render dependency graph with script auto-execution disabled. NeoBlender traces the geometry, instances, lights and materials on Metal. The command follows the saved scene and layer denoising switches. It applies Cycles film exposure to linear RGB before compositing. The separate display exposure still uses the saved view transform. OpenImageDenoise filters the native linear RGB with albedo and normal guides, preserving the film alpha. Blender runs the saved compositor on the native films and applies the project color settings. The result is a full-frame 8-bit RGBA PNG. File Output nodes and the video sequencer are disabled. Temporary geometry and film files live next to the destination and can require several GB.

For a raw comparison, add `--no-denoise --no-compositor`. Either flag works independently. Denoising samples the saved camera filter independently per pixel to keep adjacent noise uncorrelated. Raw renders can share a path across pixels, so the prefilter samples may differ even with the same seed. In JSON output, artifact details record `shared_filter`, `denoising`, the actual `denoiser` when enabled, and `compositing`.

The compositor can read Image, Alpha, Noisy Image, Depth, Mist, Ambient Occlusion, Normal, Denoising Albedo, Denoising Normal, Emission and Environment from multiple enabled view layers in the current scene. NeoBlender resolves up to 16 named object, material or asset Cryptomatte selections per layer from camera sample coverage. This supplies Matte and masked Image outputs. Numeric IDs, the Pick output, external mattes and cross-scene inputs are unsupported. Unsupported inputs produce the camera film with a warning. Inspect `pass_plan` in JSON to see the inputs used.

The importer can expand fixed Repeat Zones for float, color and vector state, subject to the material instruction budget. Each zone may run at most 64 iterations with 256 total iterations across nested zones. A world volume can combine scattering with absorption. Its finite boundary follows the camera clip range, so distant light can differ.

For unsupported nodes the default is to keep the surrounding shader. A bounded UV-only field can be evaluated by Blender on a temporary plane. Up to eight fields are baked per capture. The textures have finite resolution and can lose detail outside their chart. Other inputs use a named approximation such as the receiving socket’s unlinked value. Grease Pencil strokes use camera-facing ribbons and flat fills with approximate opacity. Layer blending, lighting and masks can differ. Masked blend overlays that would obscure unrelated geometry are omitted with a warning. External volume grids and modern hair curves can be omitted. Legacy particle hair and material volumes use native transport. Overlapping media and fine density detail can differ.

Use `--strict` to stop on unsupported nodes, geometry or compositor inputs instead of these fallbacks. Strict mode still reports numerical approximations in supported features. The terminal shows high-impact warnings first and groups similar items. Use `--json` for the full list, including object, material and node paths. Registered scripts and unsafe drivers stay disabled. Empty render geometry produces the background with a warning. A failed render never publishes a partial PNG.

For scenes lit by emissive meshes, small, distant or occluded light sources can leave dark or noisy regions at low sample counts. Inspect the named materials in the warnings. Increase `--samples` for a convergence check. Backlit strands, layered subsurface shaders and overlapping material volumes can retain differences even at high sample counts.
