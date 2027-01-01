# Render a Blender project

On a Mac with Metal ray tracing and Blender 5.3, run

```sh
neoblender render "scene.blend" --out frame.png
neoblender render "scene.blend" --frame 12 --layer "View Layer" --height 720 --samples 192 --seed 7 --out preview.png --json
```

Choose a new PNG path. Set `NEOBLENDER_BLENDER` to the absolute path of the Blender executable if it is outside the standard app location and PATH. Keep linked libraries, textures and simulation caches beside the project in their original relative locations. Only open projects you trust.

The command uses the saved scene, frame, perspective camera including roll, and render size including percentage. Select one enabled view layer if there are several. `--height` preserves the frame aspect ratio. The default is 96 samples with seed 17431. The frame limit is 10 megapixels.

Blender evaluates the render dependency graph with script auto-execution disabled. NeoBlender traces the geometry, instances, lights and materials on Metal. Blender then applies the project color settings to the native Combined film for an 8-bit RGBA PNG. This is the full camera frame before compositing or video editing. Temporary geometry and film files live next to the destination and can require several GB.

Read stderr or the JSON `warnings` for approximations and skipped post-processing. Unsupported active shader graphs, motion blur, external volume grids, modern hair curves and other unsupported geometry can stop the command. Legacy particle hair and supported material volumes are handled separately. A failed render never publishes a partial PNG.
