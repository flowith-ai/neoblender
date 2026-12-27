"""Run the Metal guide arithmetic on the CPU with clang++. No Metal SDK required."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


SHADER = Path(__file__).resolve().parents[2] / "crates/neoblender-render/src/metal_pt.metal"

# Stand in for Metal address spaces, vector constructors and unused closure data.
HOST = r"""
#include <algorithm>
#include <cassert>
#include <cmath>
#define device
#define thread
#define constant const
using uint = unsigned;
using float3 = float __attribute__((ext_vector_type(3)));
using float4 = float __attribute__((ext_vector_type(4)));
using half3 = _Float16 __attribute__((ext_vector_type(3)));
using half4 = _Float16 __attribute__((ext_vector_type(4)));
float3 widen(float v) { return {v,v,v}; }
float3 widen(half3 v) { return __builtin_convertvector(v,float3); }
#define float3(v) widen(v)
#define half3(v) __builtin_convertvector((v),half3)
#define half4(v,w) half4{(v).x,(v).y,(v).z,(_Float16)(w)}
using std::max;
float3 min(float3 a,float3 b) { return a < b ? a : b; }
float smoothstep(float a,float b,float x) {
    float t=std::clamp((x-a)/(b-a),0.f,1.f);
    return t*t*(3.f-2.f*t);
}
constexpr bool FC_FIXED_LOBES=false, SIMPLE_SURFACES=false, NO_METAL=false;
struct Params { uint replay_stride_minus_one=0, guide_mode=0x800u, adaptive_min_spp=~0u, flight_guide=0; };
struct Lobe { uint kind; float3 n; float sw, intrinsic; };
struct Closure { Lobe lobes[5]; uint n; float sw_sum; };
"""

CASES = r"""
void check(float3 got,float3 expected) {
    for (int k=0;k<3;++k) assert(std::abs(got[k]-expected[k])<.0005f);
}
int main() {
    Params p;
    assert(weighted(p,false) && !weighted(p,true));
    p.adaptive_min_spp=80; assert(!weighted(p,false));
    p={}; p.flight_guide=1; assert(!weighted(p,false));
    p={}; p.guide_mode=0; assert(!weighted(p,false));
    p={};
    const float3 x={1,0,0}, z={0,0,1}, zero={}, one={1,1,1};
    const Lobe gloss={K_METAL,z,.01f}, diffuse={K_DIFFUSE,x,.99f};
    auto guide=[&](float alpha,float3 color) {
        Aov a={}; a.weighted=true;
        Closure c={};
        push_lobe(c,gloss,color,alpha,true,a);
        return a;
    };
    // Energy weights, independent of the deliberately reversed lobe sampling weights.
    Aov a=guide(0,one*.75f);
    Closure c={};
    push_lobe(c,diffuse,one*.25f,0,true,a);
    WfOut out={}; out.alb.w=9; out.nrm.w=37; out.L={1,2,3,4};
    float3 tp=one;
    assert(wf_weighted_surface(out,a,zero,tp));
    check(tp,one*.375f);
    check(widen(out.alb.xyz),one*.125f);
    check(widen(out.nrm.xyz),float3{.125f,0,.375f});
    // A mirror carries the remaining signal to a light or environment.
    assert(wf_weighted_surface(out,guide(0,float3{.5f,.25f,1}),zero,tp));
    WfOut terminal=out;
    wf_terminal_guide(p,terminal,true,tp,float3{8,2,1});
    check(widen(terminal.alb.xyz),float3{.875f,.3125f,.5f});
    check(widen(terminal.nrm.xyz),float3{.125f,0,.375f});
    assert(terminal.alb.w==9 && terminal.nrm.w==37 && terminal.L.w==4);
    // Alternatively hit a rough surface. Add its world normal and clamped emission.
    assert(!wf_weighted_surface(out,guide(.2f,one*.5f),float3{0,0,8},tp));
    check(widen(out.alb.xyz),float3{.21875f,.171875f,1.8125f});
    check(widen(out.nrm.xyz),float3{.125f,0,.59375f});
    assert(out.alb.w==9 && out.nrm.w==37);
    check(tp,zero);
    check(guide(.075f,one).diff_alb,one*.5f);
    check(guide(.0375f,one).spec_alb,one*.84375f);
    // The path continues only while at least one colour is above the cutoff.
    tp=one;
    assert(!wf_weighted_surface(out,guide(0,one*1.e-4f),zero,tp));
    tp=one;
    assert(wf_weighted_surface(out,guide(0,x*2.e-4f),zero,tp));
    out={}; tp=one;
    assert(!wf_weighted_surface(out,Aov{},zero,tp));
    check(widen(out.alb.xyz),zero); check(widen(out.nrm.xyz),zero);
    wf_add_albedo(out,one*70000.f); check(widen(out.alb.xyz),one*65504.f);
    wf_terminal_guide(p,out,false,one,float3{1,2,8}); check(widen(out.alb.xyz),float3{1,2,4});
}
"""


class WavefrontGuides(unittest.TestCase):
    def test_shader(self):
        src = SHADER.read_text()

        def section(start, end):
            i = src.index(start)
            return src[i:src.index(end, i)]

        shade = section("kernel void wf_shade(", "kernel void wf_prep_shadow(")
        self.assertRegex(shade, r"aov\.weighted\s*=\s*weighted_guides\s*;")
        self.assertRegex(shade, r"aov_open\s*=\s*wf_weighted_surface\(")
        self.assertEqual(shade.count("wf_terminal_guide("), 2)
        code = HOST + "\n".join([
            section("inline float avg3(", "\n"),
            section("inline float maxc(", "\n"),
            section("#define K_DIFFUSE ", "#define GUIDE_ROUGHNESS ") + section("#define GUIDE_ROUGHNESS ", "\n"),
            section("struct Aov {", "\n}\n") + "\n}",
            section("constant uint HDR_PATH_GUIDE =", "inline void record_limit(").replace("0.0h", "0.0f"),
            section("struct WfOut {", "struct WfShadow {"),
            "bool weighted(Params P, bool FC_HAS_VOLUME) {",
            section("bool weighted_guides =", ";") + "; return weighted_guides; }",
            CASES,
        ])
        with tempfile.TemporaryDirectory(prefix=".wf-guides-", dir=Path.cwd()) as temp:
            exe = Path(temp) / "guides"
            subprocess.run(["clang++", "-std=c++17", "-O2", "-ffast-math", "-x", "c++", "-", "-o", exe],
                           input=code, text=True, env=dict(os.environ, TMPDIR=temp), check=True)
            subprocess.run([exe], check=True)


if __name__ == "__main__":
    unittest.main()
