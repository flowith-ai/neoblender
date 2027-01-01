# Blender projects on NVIDIA

This work starts at the local integration of #103 (evaluated Blender snapshots) and #104 (NVIDIA stills). It is independent of #110. The source PRs stay open for separate review.

The NVIDIA path uses the same capture, diagnostics, shutter plan and finish scripts as Metal. Geometry is submitted in mesh-local space and shared by placements in an OptiX instance acceleration structure. No scene archive, snapshot, texture or rendered film belongs in the repository.
