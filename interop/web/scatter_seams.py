"""Join the two samples of a smooth subsurface edge split by the atlas.

Each side was baked, extended and denoised separately. The viewer can cross
between those islands in a fraction of a screen pixel. Work in linear light
before separating the scattered colour into albedo and lightmap.
"""
import numpy as np

from scatter import MIN_SHARE


def paired_edges(edges, vertices, starts, normals, uv, materials):
    """Return two oriented UV segments per seam, with a common material ID."""
    order = np.argsort(edges, kind="stable")
    e = edges[order]
    first = np.flatnonzero(np.r_[True, e[1:] != e[:-1]]) if len(e) else np.empty(0, int)
    two = first[np.diff(np.r_[first, len(e)]) == 2]
    a, b = order[two], order[two + 1]
    ends = np.r_[starts[1:], len(edges)]
    face = np.repeat(np.arange(len(starts)), ends - starts)
    after = np.arange(len(edges)) + 1
    after[ends - 1] = starts
    keep = (face[a] != face[b]) & (materials[face[a]] > 0) & (materials[face[a]] == materials[face[b]])
    a, b = a[keep], b[keep]
    x, y = np.stack([a, after[a]], 1), np.stack([after[b], b], 1)
    # Require opposite winding, matching corner normals at each end and a UV cut.
    same = (vertices[x] == vertices[y]).all(axis=1)
    smooth = (np.sum(normals[x] * normals[y], axis=2) > 0.999).all(axis=1)
    split = (np.abs(uv[x] - uv[y]) > 1e-6).any(axis=(1, 2))
    finite = np.isfinite(uv[x]).all(axis=(1, 2)) & np.isfinite(uv[y]).all(axis=(1, 2))
    take = same & smooth & split & finite
    return np.stack([uv[x[take]], uv[y[take]]], 1), materials[face[a[take]]]


def _match(full, irr, share, ids, segments, owners, steps):
    # Half-texel intervals on the longer side, interpolated at the same
    # fraction on the shorter. Sample interval centres, not shared endpoints.
    index = np.repeat(np.arange(len(steps)), steps)
    offset = np.arange(len(index)) - np.repeat(np.cumsum(steps) - steps, steps)
    t = ((offset + 0.5) / steps[index])[:, None, None]
    xy = segments[index, :, 0] * (1 - t) + segments[index, :, 1] * t
    xy = xy[:, :, None, :]
    corners = np.floor(xy).astype(int) + [[0, 0], [1, 0], [0, 1], [1, 1]]
    h, w = ids.shape
    x = corners[..., 0].clip(0, w - 1)
    y = corners[..., 1].clip(0, h - 1)
    # IDs are baked with no margin. Allow the diffuse bake's own border
    # only beside a real sample of its material on both sides.
    hit = ids[y, x]
    owned = np.abs(hit - owners[index, None, None]) < 1e-3
    valid = (owned | (hit == 0)) & (share[y, x] > MIN_SHARE)
    weight = (1 - np.abs(xy - corners)).prod(axis=-1) * valid
    # Skip a footprint if it samples any other material.
    keep = (np.isclose(weight.sum(axis=-1), 1) & (owned & (weight > 0)).any(axis=-1)).all(axis=1)
    if not keep.any():
        return
    weight = weight[keep]
    weight /= weight.sum(axis=-1, keepdims=True)
    used, inverse = np.unique((y * w + x)[keep].ravel(), return_inverse=True)
    pixels = inverse.reshape(weight.shape)
    rows, cols = np.divmod(used, w)
    # Relax toward the sample across the cut. Each pass moves a texel
    # at most halfway, less if the footprints barely touch it. Average
    # all contributions in the batch before updating shared texels.
    for image in (full, irr):
        rgb = image[rows, cols]
        for iteration in range(6):
            samples = (rgb[pixels] * weight[..., None]).sum(axis=2)
            if iteration == 0:
                # Do not blur a gradient that already agrees across the cut.
                same = np.isclose(samples[:, 0], samples[:, 1]).all(axis=1)
                active = weight * ~same[:, None, None]
                count = np.bincount(inverse, active.ravel())
            other = samples[:, ::-1]
            for channel in range(3):
                values = other[:, :, None, channel] * active
                total = np.bincount(inverse, values.ravel())
                rgb[:, channel] += (total - count * rgb[:, channel]) / (2 * np.maximum(1, count))
        image[rows, cols] = rgb


def stitch(full, irr, share, ids, seams, owners):
    """Limit temporary bilinear footprints even on highly fragmented pages."""
    h, w = ids.shape
    segments = seams * [w, -h] + [-0.5, h - 0.5]
    lengths = np.linalg.norm(segments[:, :, 1] - segments[:, :, 0], axis=-1)
    steps = np.ceil(2 * lengths.max(axis=1)).astype(int).clip(1, 2 * max(w, h))
    total = np.cumsum(steps)
    start = 0
    while start < len(steps):
        stop = max(start + 1, int(np.searchsorted(total, total[start] - steps[start] + 65536, side="right")))
        _match(full, irr, share, ids, segments[start:stop], owners[start:stop], steps[start:stop])
        start = stop
