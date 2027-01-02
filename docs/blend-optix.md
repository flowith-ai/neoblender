# Render a Blender project on NVIDIA

On Windows with a CUDA-enabled NeoBlender binary, an OptiX-capable GPU and Blender 5.3, run

```powershell
neoblender render "scene.blend" --out x.png
neoblender render "scene.blend" --out preview.png --height 1080 --samples 256 --seed 1 --json
```

Choose a new PNG path. Use trusted files and keep linked assets in place. The CLI checks the Blender 5.3 installation under Program Files and then PATH. Set `NEOBLENDER_BLENDER` to the absolute path of blender.exe to override discovery. Allow several GB beside the output for the temporary snapshot and film.

To build locally, install the CUDA toolkit and OptiX SDK, set `CUDA_PATH` and `OPTIX_ROOT` (the directory containing `include`) if needed, and run

```powershell
cargo build --locked --release -p neoblender-cli --bin neoblender --features cuda
```

Check the build log. Missing headers or toolkit can produce a stub binary that reports an error when invoked. The project renderer never switches to Cycles or CPU tracing on failure.

## What runs

Blender evaluates the saved frame, camera, dependency graph and selected view layer with script auto-execution disabled. The same reader, material programs and finishing scripts serve [Metal](blend-render.md) and OptiX. The NVIDIA backend builds a geometry acceleration structure per local asset, then places references with transforms and ray masks in one instance acceleration structure. Triangle positions stay in local space. A separate importance table identifies emitting triangles by placement and primitive. Legacy strands use round Catmull–Rom curves.

The CLI defaults to 96 fixed samples and seed 17431. Use `--frame`, `--layer` and `--height` to override the saved view. The limit is 10 megapixels. The project uses Blender's color management. If the project requests denoising, OpenImageDenoise uses first-surface albedo and camera-space normal guides. Use `--no-denoise` if OIDN is unavailable.

The [shared importer](blend-render.md) tries UV-local baking where possible. It can approximate unsupported shaders, sockets or background inputs with warnings. OptiX also substitutes constants for specific Metal-only operations. `--strict` rejects these fallbacks. It does not guarantee pixel parity or disable the renderer's documented approximations. The terminal groups related messages. `--json` retains the individual warnings.

The saved compositor can use additional layers and the shared pass plan. The OptiX film includes depth, mist, normals, emission, environment, ambient occlusion and up to 16 selected matte masks. Unsupported dependencies can fall back to Combined with a warning. Use `--no-compositor` to skip the graph explicitly.

## Inspect the result

Check the material names in stderr or the JSON `warnings` array. Confirm `artifacts[0].details.engine` is `neoblender-optix`. The adjacent `timings` object reports capture, renderer preparation, pipeline, acceleration structures, GPU tracing, synchronized tracing and finishing in milliseconds. Preparation includes pipeline creation, acceleration builds and uploads. GPU and host trace times describe the same launches. Use elapsed process time through exit for the complete job.

The `optix` object gives the device and native `seconds`, including `upload`, `readback`, `trace` and `gpu`. For a still it also describes instances, geometry, lights and uploaded `input_bytes`. Memory for output, acceleration structures and scratch space is extra. A motion exposure records each snapshot in `optix.steps` and sums the native stage times. The layer total includes the final film write and any denoising.

On Windows, Ctrl+C or Ctrl+Break requests cancellation. The CLI waits for the next safe boundary, closes the writer and removes its working directory. A forced process termination can still leave a scratch directory.

- Unsupported geometry, directional lamp textures, zero-spread area lights, fisheye cameras, light linking, invalid material programs and graphs over 192 operations can stop rendering. A failed render leaves the destination unpublished.
- Saved motion blur shares the sample budget across the shutter. Compatible snapshots reuse one Blender capture and apply the reader's per-time updates for transforms, vertices, camera, lights, materials and sky maps. Incompatible snapshots require full captures. OptiX rebuilds its acceleration structures for each time. Linear color, premultiplied coverage and guides accumulate before denoising. Depth uses the first sample. Fast motion can show individual steps. A failed time sample can fall back to a named still with a warning unless `--strict` is active.
- Cropping uses full-frame camera coordinates, pixel footprints and sample streams. Box and Gaussian reconstruction are supported. Other filters use a box with a warning. The aperture is circular. Shadows, glass, glossy lobes, point and area lights, procedural textures, bump and texture filtering can differ from Cycles. There is no light tree.
- One closed mesh with zero-density Principled Volume can add uniform emission gated by the camera ray, including through transparent surfaces. This covers the warm glow in Barbershop. Scattering, absorption, overlapping media and general volume shaders remain unsupported.
- Principled lacks anisotropy, sheen and thin film. Subsurface scattering supports an isotropic approximation of legacy Random Walk. Other profiles use diffuse shading. Camera-facing ribbons become round curves. Legacy Hair BSDF uses directional reflection and transmission around the strand tangent. Principled Hair still uses a diffuse approximation. Translucent surfaces, fiber geometry and filtered highlights can differ.

## Validation

The Windows test set uses [Blender Benchmark scenes](https://download.blender.org/release/BlenderBenchmark2.0/scenes/) BMW27, Classroom, Monster, Fishy Cat, Pavillon Barcelona, Koro, Junkshop and Barbershop Interior. Victor also completed a separate smoke test on frame 2472 at 1289 × 540 and 16 samples. It placed 1,527,218 instances of 220 geometry structures. Warnings include approximate shaders and background lighting. The output is noisy and is excluded from the eight-image comparison.

For a comparison, use the second command above and render the same file with Cycles OptiX alone. Check the actual frame, camera, layer, sample count, seed, resolution, denoising and compositor state after frame evaluation. Classroom can animate the seed. The eight pairs use 256 fixed samples, seed 1, height 1080 at the project's aspect ratio and no denoising. Pavillon Barcelona uses `--no-compositor` on both sides to reproduce the earlier Combined pass comparison. Each engine is launched separately. Elapsed time includes startup, loading, rendering, finishing, PNG output and exit. NVML samples the entire board at a requested 20 ms interval. Report the observed peak and the increase from before launch. Other applications and sampling gaps affect both readings.

For local regression tests with the SDK, Blender and OIDN available, run

```powershell
cargo test --locked -p neoblender-render --features cuda --lib
cargo test --locked -p neoblender-cli --features cuda --test blend_render -- --include-ignored --test-threads=1
```
