"""Check actual Metal shadow construction on the CPU, without a rendering device."""
from pathlib import Path
import os
import subprocess
import tempfile
import unittest

SOURCE = Path(__file__).resolve().parents[2] / 'crates/neoblender-render/src/huge/instanced.metal'

HOST = r"""
#include <cmath>
#include <algorithm>
#include <cassert>
#include <cstring>
#define thread
using uint = unsigned;
using float3 = float __attribute__((ext_vector_type(3)));
using mask3 = int __attribute__((ext_vector_type(3)));
using std::abs;
using std::min;
using std::max;
using std::copysign;
bool all(mask3 m){return m.x && m.y && m.z;}
bool any(mask3 m){return m.x || m.y || m.z;}
float saturate(float a){return std::clamp(a,0.f,1.f);}
float dot(float3 a,float3 b){return a.x*b.x+a.y*b.y+a.z*b.z;}
float length(float3 a){return std::sqrt(dot(a,a));}
float maxc(float3 a){return max(a.x,max(a.y,a.z));}
float3 abs(float3 a){return a<0.f?-a:a;}
template<class T,class U> T as_type(U a){
    static_assert(sizeof(T)==sizeof(U));T out;std::memcpy(&out,&a,sizeof(T));return out;
}
struct float3x3 {
    float3 x,y,z;
    float3x3(float3 a,float3 b,float3 c):x(a),y(b),z(c){}
    float3 operator*(float3 v)const{return v.x*x+v.y*y+v.z*z;}
};
struct ray {
    float3 origin,direction;
    float min_distance,max_distance;
    ray(float3 p,float3 d,float lo,float hi):origin(p),direction(d),min_distance(lo),max_distance(hi){}
};
enum class intersection_type {triangle,curve};
struct ProjectHit { intersection_type type;uint instance_id,primitive_id; };
struct ProjectPlacement { float3 x,y,z;float mesh; };
struct ProjectMesh {uint base,indices;};
struct NodePoint {float3 n,bary;};
struct SampledLamp {float3 dir;float dist;};
struct Corner {float3 p,n;};
struct SceneBuffers {ProjectPlacement *places;ProjectMesh *mesh;Corner *corners;};
"""

PROBE = r"""
void close3(float3 p,float3 v){assert(length(p-v)<.000015f);}
int main(){
    assert(shadow_blend(0.f,.05f,.05f)==0.f);
    assert(shadow_blend(.1f,.11f,.11f)==0.f);
    assert(std::abs(shadow_blend(.1f,.11f,.08f)-.2f)<1.e-5f);
    assert(std::abs(shadow_blend(.1f,.07f,.08f)-.5f)<1.e-5f);
    assert(shadow_blend(.1f,0.f,.02f)==1.f);
    float3 x={1,0,0}, y={0,1,0}, z={0,0,1}, zero={};
    float3 a={-.6f,0,.8f}, b={.6f,0,.8f}, w={.5f,.5f,0};
    ProjectPlacement inst{x,y,z,0};
    ProjectMesh mesh{0,as_type<uint>(.1f)};
    Corner face[]={{zero,a},{2.f*x,b},{2.f*y,z}};
    ProjectHit h{intersection_type::triangle,0,0};
    SceneBuffers scene{&inst,&mesh,face};
    NodePoint hit{z,w};
    SampledLamp sun{x*std::sqrt(1.f-.05f*.05f)+.05f*z,INFINITY};
    auto cast=[&](SampledLamp lamp,bool at_hit=true){
        return direct_shadow(scene,h,hit,x,z,lamp,at_hit);
    };
    // Midpoint between the two slanted normals. Quadratic height is .3,
    // the interpolated normal length is .8 and the envelope is zero.
    float3 lift=.24f*z;
    close3(cast(sun).origin,surface_offset(x+lift,z,sun.dir));
    close3(cast(sun).direction,sun.dir);
    assert(as_type<uint>(cast(sun).max_distance)==0x7f800000u);
    SampledLamp local{sun.dir,10.f};
    ray shifted=cast(local);
    close3(shifted.origin+shifted.direction*(shifted.max_distance/.99995f),x+10.f*sun.dir);
    close3(cast({z,10.f}).origin,surface_offset(x,z,z));
    close3(cast(sun,false).origin,surface_offset(x,z,sun.dir));
    // A zero override is genuinely disabled. Non-triangles never read corners.
    mesh.indices=as_type<uint>(0.f);
    close3(cast(sun).origin,surface_offset(x,z,sun.dir));
    mesh.indices=as_type<uint>(.1f);
    h.type=intersection_type::curve;scene.corners=nullptr;
    close3(cast(sun).origin,surface_offset(x,z,sun.dir));
    float3x3 scale(x,y,3.f*z);
    close3(smooth_shadow_lift(w,2.f*x,2.f*y,a,b,z,scale,z),3.f*lift);
    close3(smooth_shadow_lift(w,2.f*x,2.f*y,-a,-b,-z,scale,z),3.f*lift);
    close3(smooth_shadow_lift(w,2.f*x,2.f*y,z,z,z,scale,z),zero);
    close3(smooth_shadow_lift(x,2.f*x,2.f*y,a,b,z,scale,z),zero);
    // An inward bend exercises the other side of the envelope.
    close3(smooth_shadow_lift(w,2.f*x,2.f*y,b,a,z,scale,-z),-3.f*lift);
}
"""


def section(s, start, end):
    i = s.index(start)
    return s[i:s.index(end, i)]


def helpers(src):
    return (section(src, 'inline float3 surface_offset(', '__attribute__') +
            section(src, 'inline float plane_bound(', 'inline float3 visibility('))


class DirectShadow(unittest.TestCase):
    def test_lighting(self):
        src = SOURCE.read_text()
        self.assertIn('ray shadow=direct_shadow(b,h,q,p,n,light,receiverHit);', src)
        self.assertIn('ray shadow=direct_shadow(b,h,q,p,ng,lamp,receiverHit);', src)
        self.assertIn('packed_float3(shadow.origin),shadow.max_distance', src)
        self.assertIn('packed_float3(shadow.direction)', src)
        self.assertIn('receiverHit=false;', src)
        # Convert the one scalar vector initializer for the clang vector shim.
        shader = helpers(src).replace('return float3(0.f);', 'return float3{};')
        with tempfile.TemporaryDirectory(prefix='.shadow-', dir=Path.cwd()) as temp:
            exe = Path(temp) / 'test'
            subprocess.run(['clang++', '-std=c++17', '-O2', '-ffast-math', '-x', 'c++', '-', '-o', exe],
                           input=HOST + shader + PROBE, text=True, env=dict(os.environ, TMPDIR=temp), check=True)
            subprocess.run([exe], check=True)


if __name__ == '__main__':
    unittest.main()
