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

The CLI defaults to 96 fixed samples and seed 17431. Use `--frame`, `--layer` and `--height` to override the saved view. The limit is 10 megapixels. The project uses Blender's color management. If requested by the project, OpenImageDenoise filters RGB without guides. Use `--no-denoise` if OIDN is unavailable. Combined-only compositors can run on the native film. Unsupported pass dependencies produce a warning and a Combined image. Use `--no-compositor` to bypass compositing.

## Inspect the result

This is a preview. Read stderr or the JSON `warnings` array, including the material names. Check `artifacts[0].details.engine` for `neoblender-optix`. The adjacent `optix` object reports the device, geometry structures, instances, unique triangles, curve points and light records. `input_bytes` counts uploaded source data only. Acceleration structures, temporary storage, film and runtime memory also consume VRAM.

- Unsupported geometry, directional lamp textures, zero-spread area lights, fisheye cameras, light linking, unknown shader operations and graphs over 192 operations can stop rendering. A failed render leaves the destination unpublished.
- Motion blur falls back to one shutter instant with a warning. Camera filtering uses a box and the aperture is circular. Shadows, glass, glossy lobes, point and area lights, procedural textures, bump and texture filtering can differ from Cycles. There is no light tree or volume transport.
- Principled lacks anisotropy, sheen and thin film. Subsurface scattering supports an isotropic approximation of legacy Random Walk. Other profiles use diffuse shading. Camera-facing ribbons become round curves. Hair shading, strand random values and translucent surfaces are approximate.

## Validation

The Windows test set uses [Blender Benchmark scenes](https://download.blender.org/release/BlenderBenchmark2.0/scenes/) BMW27, Classroom, Monster, Fishy Cat, Pavillon Barcelona, Koro, Junkshop and Barbershop Interior. A ninth file, Victor, stops at the shared reader's unsupported Gamma input in the directional world. Keep that rejection visible when reviewing coverage.

For a comparison, use the second command above and render the same file with Cycles OptiX alone. Check the actual frame, camera, layer, sample count, seed, resolution, denoising and compositor state after frame evaluation. Classroom can animate the seed. The eight pairs use 256 fixed samples, seed 1, height 1080 at the project's aspect ratio and no denoising. Each engine is launched separately. Elapsed time includes startup, loading, rendering, finishing, PNG output and exit. NVML samples the entire board at a requested 20 ms interval. Report the observed peak and the increase from before launch. Other applications and sampling gaps affect both readings.

For local regression tests with the SDK, Blender and OIDN available, run

```powershell
cargo test --locked -p neoblender-render --features cuda --lib
cargo test --locked -p neoblender-cli --features cuda --test blend_render -- --include-ignored --test-threads=1
```
