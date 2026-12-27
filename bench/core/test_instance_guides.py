"""Exercise the instanced Metal guide path on the CPU. Requires clang++, no Metal SDK."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest


HUGE = Path(__file__).resolve().parents[2] / "crates/neoblender-render/src/huge"

HOST = r"""
#include <algorithm>
#include <cassert>
#include <cmath>
#define thread
#define device
#define NB_NODES 1
#define NB_INSTANCED 1
#define NB_CAMERA_GUIDES 1
#define NB_ADAPTIVE 1
#define NB_WAVE 1
constexpr bool FC_FIXED_LOBES=false;
using uint = unsigned;
using float2 = float __attribute__((ext_vector_type(2)));
using float3 = float __attribute__((ext_vector_type(3)));
using float4 = float __attribute__((ext_vector_type(4)));
using int3 = int __attribute__((ext_vector_type(3)));
using packed_float3 = float3;
using std::max;
using std::sqrt;
bool any(int3 v) { return v.x || v.y || v.z; }
float3 abs(float3 v) { return v<0.f ? -v : v; }
float dot(float3 a,float3 b) { return a.x*b.x+a.y*b.y+a.z*b.z; }
float smoothstep(float a,float b,float x) {
    float t=std::clamp((x-a)/(b-a),0.f,1.f);
    return t*t*(3.f-2.f*t);
}
float3 vec(float x) { return {x,x,x}; }
float3 vec(int x) { return vec(float(x)); }
float3 vec(float3 v) { return v; }
float3 vec(float x,float y,float z) { return {x,y,z}; }
#define float3(...) vec(__VA_ARGS__)
#define float2(x) float2{x,x}
#define float4(x) float4{x,x,x,x}
"""

SURFACE = r"""
const float3 x={1,0,0}, y={0,1,0}, z={0,0,1}, zero={}, one={1,1,1};
struct CameraFeatures { float3 albedo, normal; };
struct Result { float3 alb, normal, deferred; bool follow; };
struct Surface {
    Closure cl={};
    Aov guides={};
    void add(uint kind,float alpha,float3 color,float3 n=z,float axis=0) {
        Lobe l={}; l.kind=kind; l.n=n; l.sw=.5f; l.axis.w=axis;
        push_lobe(cl,l,color,alpha,true,guides);
    }
    Result hit(float3 tr=zero,float3 featureTp=one) {
        CameraFeatures features[1]={};
        const int guideIndex=0;
        const float3 cam[]={zero,z,x,y}, tp=one;
        const float hitLimit=0;
        bool wantGuides=true;
"""

CASES = r"""
        return {features[0].albedo,features[0].normal,featureTp,wantGuides};
    }
};
void check(float3 a,float3 b) {
    for(int i=0;i<3;i++) assert(std::abs(a[i]-b[i])<1.e-5f);
}
int main() {
    // The old first-hit shortcut returned white at f=1, even for a half-specular lobe.
    auto gloss=[](float alpha,float axis=0) {
        Surface s; s.add(K_METAL,alpha,one,z,axis); return s.hit();
    };
    for(float r : {.074f,.076f,.26f,.34f}) {
        float t=r*r/.15f, d=t*t*(3-2*t), u=std::min(1.f,2*d), f=u*u*(3-2*u);
        Result g=gloss(r*r);
        check(g.alb,one*(d*f)); check(g.normal,z*f);
        check(g.deferred,one*((1-d)*(1-f)));
        assert(g.follow==(r<.3f));
    }
    check(gloss(.075f).alb,one*.5f);
    check(gloss(.0375f,.15f).alb,one*.5f); // geometric mean of anisotropic alphas
    assert(gloss(.076f).alb.x-gloss(.074f).alb.x<.021f);
    Surface mix;
    mix.add(K_SPEC,0,one*.75f,x);
    Result mirror=mix.hit();
    check(mirror.alb,zero); check(mirror.normal,zero); check(mirror.deferred,one*.75f);
    mix.add(K_DIFFUSE,0,one*.25f,y);
    Result m=mix.hit(one*.125f);
    check(m.alb,one*.125f); check(m.normal,(x*.75f+y*.25f)*(.5f/1.125f));
    check(m.deferred,one*.5f); assert(m.follow);
    Surface matte; matte.add(K_DIFFUSE,0,x);
    Result next=matte.hit(z*.25f,m.deferred);
    check(next.alb,x*.5f); check(next.deferred,z*.125f); assert(next.follow);
    check(Surface{}.hit(y).deferred,y);
    assert(!Surface{}.hit(one*1.e-5f).follow && !matte.hit().follow);
}
"""


class InstanceGuides(unittest.TestCase):
    def test_surface(self):
        base = (HUGE / "base.metal").read_text()
        shader = (HUGE / "instanced.metal").read_text()

        def section(src, start, end):
            i = src.index(start)
            return src[i:src.index(end, i)]

        shade = section(shader, "Closure cl=node_surface(", "#if NB_GUIDE_COVERAGE")
        self.assertNotIn("firstGuide", shade)
        legacy = section(shade, "#if !NB_PATH_FEATURES", "#endif")
        self.assertIn("guides.diff_alb+guides.spec_alb", legacy)
        self.assertIn("first_guide_normal(guides)", legacy)
        weighted = section(shade, "#if NB_PATH_FEATURES", "#endif") + "#endif"
        self.assertIn("deferred_albedo(", weighted)
        code = "\n".join([
            HOST, section(base, "inline float avg3(", "\n"),
            section(base, "inline float maxc(", "\n"),
            section(base, "#define K_DIFFUSE ", "inline float3 multi_tint("),
            section(shader, "inline float3 clipped(", "inline float3 lamp_hits("),
            SURFACE, weighted, CASES,
        ])
        with tempfile.TemporaryDirectory(prefix=".instance-guides-", dir=Path.cwd()) as temp:
            exe = Path(temp) / "guides"
            subprocess.run(["clang++", "-std=c++17", "-O2", "-ffast-math", "-x", "c++", "-", "-o", exe],
                           input=code, text=True, env=dict(os.environ, TMPDIR=temp), check=True)
            subprocess.run([exe], check=True)


if __name__ == "__main__":
    unittest.main()
