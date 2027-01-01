"""Run the scalar HDR selection code from all three device sources without a GPU."""
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
SRC = ROOT / "crates/neoblender-render/src"
CHECK = r"""
#include <algorithm>
#include <cassert>
#include <cstdint>
#include <cmath>
using uint = uint32_t;
using std::min;
using std::clamp;
#define clampf std::clamp
struct AliasEntry { float prob; uint alias; };
using NbAlias = AliasEntry;
struct Table { AliasEntry operator[](uint) const { return {.25f, 7u}; } };
struct { Table env_alias; } c;
#define ENV_ALIAS(i) c.env_alias[i]
uint sample(uint w, uint h, float u1, float u2, float coin) {
    /* sampler */
    assert(fx >= 0 && fx < 1 && u2 >= 0 && u2 < 1);
    return k;
}
/* portal */
int main() {
    /* check_portal */
    for (uint w : {1024u, 2048u, 4096u, 8192u, 16384u, 5000u}) {
        uint h = w / 2;
        for (uint i : {0u, 1u, w / 2, w - 1}) {
            // Include odd buckets above the old 24-bit index ceiling.
            float x = (float(i) + .25f) / float(w);
            float y = (float(h) - .25f) / float(h);
            uint hits = 0;
            for (uint j = 0; j < 256; ++j) {
                uint k = sample(w, h, x, y, (float(j) + .5f) / 256.f);
                assert(k == 7 || k == (h - 1) * w + i);
                hits += k != 7;
            }
            assert(hits == 64);
        }
    }
}
"""
for name in ("metal_pt.metal", "huge/base.metal", "cuda/nb_device.h"):
    code = (SRC / name).read_text()
    body = code.split("bool env_sample(", 1)[1].split("h = ", 1)[1].split(";", 1)[1]
    fragment = body.split("// Invert the Mapping rotation", 1)[0]
    if name.endswith("nb_device.h"):
        # Keep the original alias assertions inside the scope that owns
        # idx and k. Exercise the ordered path's actual search separately.
        fragment = fragment.split("} else {", 1)[1].split("j = k / w;", 1)[0].rstrip()
        # CUDA matches the CPU's two 24-bit draws. Encode the same target cell
        # and threshold as the axis/coin test, including buckets beyond 2^24.
        fragment = r"""
    float fx;
    const uint target = uint(u2 * h) * w + uint(u1 * w);
    const double bits = ((double(target) + coin) / double(w * h)) * 0x1p24;
    u1 = float(std::floor(bits) * 0x1p-24);
    const float extra = float(std::floor((bits - std::floor(bits)) * 0x1p24) * 0x1p-24);
""" + fragment + r"""
    assert(idx == target);
    const float expected = coin < .25f ? coin / .25f : (coin - .25f) / .75f;
    assert(std::abs(fx - expected) < 3e-6f);
"""
    test = CHECK.replace("/* sampler */", fragment)
    if name.endswith("nb_device.h"):
        invert = code[code.index("NB_INLINE uint32_t env_invert("):code.index("NB_INLINE bool env_sample(")]
        test = test.replace("/* portal */", """
#define NB_INLINE inline
struct uint2 { uint x, y; };
""" + invert).replace("/* check_portal */", """
    // Nine texels, three coarse intervals. Exercise dark bins and
    // boundaries with both a repeated endpoint and a very narrow bin.
    const double cdf[] = {0., .125, .25, .25, .5, .500001, .625, .75, 1.};
    const uint2 guide[] = {{0, 5}, {4, 8}, {7, 9}};
    for (uint i = 0; i < 65536u; ++i) {
        const float u = float(i) / 65536.f;
        float f;
        uint index = env_invert(cdf, guide, 3, u, f);
        uint expected = uint(std::upper_bound(cdf, cdf + 9, u) - cdf);
        assert(index == expected);
        double l = index ? cdf[index - 1] : 0.;
        assert(f == float((u - l) / (cdf[index] - l)));
    }
""")
    if name.endswith(".metal"):
        portal = next(line for line in code.splitlines() if "float coin = u.w < mass" in line)
        test = test.replace("/* portal */", """
struct Draw { float w; };
float conditioned(Draw u, float mass) {
""" + portal + """
    return coin;
}
""").replace("/* check_portal */", """
    for (float mass : {.5f, .85f}) {
        // Both the fallback from an empty portal and the upper interval
        // must cover the entire alias threshold range.
        for (float t : {.03125f, .375f, .875f}) {
            assert(std::abs(conditioned({mass * t}, mass) - t) < 1e-6f);
            assert(std::abs(conditioned({mass + (1.f - mass) * t}, mass) - t) < 1e-6f);
        }
    }
""")
    with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
        exe = Path(tmp) / "sampler"
        subprocess.run(["c++", "-std=c++17", "-x", "c++", "-", "-o", exe],
                       input=test, text=True, check=True)
        subprocess.run([exe], check=True)
    print(name, "passed")
