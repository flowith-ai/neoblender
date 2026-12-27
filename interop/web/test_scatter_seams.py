"""Run with Python and numpy. A smooth, cut edge is shared in 3D only."""
import numpy as np

from scatter_seams import paired_edges, stitch

edges = np.array([0, 1, 2, 0, 3, 4])
vertices = np.array([0, 1, 2, 1, 0, 3])
normals = np.tile([0., 0., 1.], (6, 1))
uv = np.array([[1, 1], [1, 5], [0, 1], [5, 5], [5, 1], [6, 1]], dtype=float)
uv = (uv + 0.5) / 8
uv[:, 1] = 1 - uv[:, 1]


def pair(e=edges, v=vertices, n=normals, u=uv, m=(1, 1)):
    return paired_edges(e, v, np.arange(0, len(e), 3), n, u, np.array(m))


seams, owners = pair()
assert np.array_equal(seams[0], uv[[[0, 1], [4, 3]]])
assert not len(pair(m=(1, 2))[0]) and not len(pair(m=(0, 0))[0])
assert not len(pair(v=np.array([0, 1, 2, 0, 1, 3]))[0])
assert not len(pair(e=np.r_[edges, 0, 5, 6], m=(1, 1, 1))[0])
hard = normals.copy()
hard[4] = [1, 0, 0]
assert not len(pair(n=hard)[0])
uncut = uv.copy()
uncut[3:5] = uv[[1, 0]]
assert not len(pair(u=uncut)[0])

full = np.zeros((8, 8, 3), np.float32)
full[:, 4:] = [1., 0.5, 0.25]
irr = full * 2
share = np.ones((8, 8))
ids = np.ones_like(share)
before = full.copy()
for skip, mask in ((ids * 0, share), (ids * 2, share), (ids, share * 0)):
    stitch(full, irr, mask, skip, seams, owners)
    assert np.array_equal(full, before) and np.array_equal(irr, before * 2)
stitch(full, irr, share, ids, seams, owners)
assert np.abs(full[3, 1] - full[3, 5]).max() < 0.05
assert np.allclose(irr, full * 2)
untouched = np.ones_like(share, dtype=bool)
untouched[1:6, [1, 5]] = False
assert np.array_equal(full[untouched], before[untouched])
assert full.min() >= 0 and full.max() <= 1
# With one face unbaked, a padding texel cannot stand in for the missing material.
for value in (0, 2, 1.5):
    mixed = ids.copy()
    mixed[:, 4:] = value
    full = before.copy()
    stitch(full, irr, share, mixed, seams, owners)
    assert np.array_equal(full, before)
# The same slope on both sides must survive a bilinear read unchanged.
slope = np.broadcast_to(np.arange(8, dtype=np.float32)[:, None, None], before.shape).copy()
full, irr = slope.copy(), slope.copy()
stitch(full, irr, share, ids, seams, owners)
assert np.array_equal(full, slope) and np.array_equal(irr, slope)
print("scatter seams ok")
