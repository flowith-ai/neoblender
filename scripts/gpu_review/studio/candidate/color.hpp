#pragma once

// CPU display transforms for the sealed Blender 5.3 scene settings.
// Input: Linear Rec.709. Output: the sRGB display. The tables use the
// original grid and precision of the OCIO configuration, see color/NOTICE.txt.
#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <fstream>
#include <limits>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace nb72_color {
using RGB = std::array<float, 3>;

inline std::vector<float> table(const char* path, std::size_t entries) {
    static_assert(sizeof(float) == 4 && std::numeric_limits<float>::is_iec559,
                  "Color tables require binary32");
    const unsigned int one = 1;
    if (*reinterpret_cast<const unsigned char*>(&one) != 1)
        throw std::runtime_error("Expected a little-endian host for color tables");
    const auto n = static_cast<std::streamsize>(entries * sizeof(float));
    std::ifstream input(path, std::ios::binary);
    std::vector<float> values(entries);
    if (!input.read(reinterpret_cast<char*>(values.data()), n) ||
        input.peek() != std::char_traits<char>::eof() ||
        !std::all_of(values.begin(), values.end(),
                     [](float x) { return x >= 0.f && x <= 1.f; }))
        throw std::runtime_error(std::string("Missing or invalid display LUT: ") + path);
    return values;
}

// RGB curve controls from the original scene's CurveMapping, before display.
// Convert the two Bezier segments to the 256-interval linear lookup table.
struct Curve {
    float values[257],low,high;
    Curve(float mid,float x1,float y1,float x2,float y2,float x3,float y3,float x4,float y4,float l,float h):low(l), high(h) {
        auto bz=[](float a,float b,float c,float d,float t){
            float u=1.f-t;return a*u*u*u+3.f*b*u*u*t+3.f*c*u*t*t+d*t*t*t;
        };
        float x[65],y[65];
        for(int j=0;j<=32;j++){
            float t=j/32.f;
            x[j]=bz(0,x1,x2,.5f,t);y[j]=bz(0,y1,y2,mid,t);
            x[j+32]=bz(.5f,x3,x4,1,t);y[j+32]=bz(mid,y3,y4,1,t);
        }
        int k=0;
        for(int j=0;j<=256;j++){
            float u=j/256.f;
            while(k<63 && x[k+1]<u)++k;
            values[j]=y[k]+(u-x[k])/(x[k+1]-x[k])*(y[k+1]-y[k]);
        }
    }
    float at(float x)const{
        if (!std::isfinite(x)) throw std::runtime_error("nonfinite curve input");
        if(x<=0)return x*low;
        if(x>=1)return 1+(x-1)*high;
        float u=x*256;int i=int(u);return values[i]+(u-i)*(values[i+1]-values[i]);
    }
};
inline void controlRGB(RGB& v,bool monster,bool junk) {
    if(monster){
        static const Curve R(.65f,.169960255f,.271324013f,.268579184f,.428758899f,.672234217f,.814657954f,.792585727f,.882713195f,1.59639683f,.56547123f);
        static const Curve G(.55f,.188230077f,.220866740f,.294289357f,.345315351f,.686165800f,.735237310f,.799268860f,.830655466f,1.17338708f,.84363858f);
        v[0]=R.at(v[0]);v[1]=G.at(v[1]);
    } else if(junk) {
        v[0]*=1.1904761791f; v[1]*=.8403360844f; v[2]=(v[2]+.01f)*.99009901285f;
    }
}

inline float unit(float x) { return std::clamp(x, 0.f, 1.f); }

// OCIO ExponentWithLinear(gamma=2.4, offset=0.055), inverse.
// The linear segment is tangent to the power curve, as in config.ocio.
inline float srgb(float x) {
    return x <= 0.00303993464f ? 12.92321018f * x
                               : 1.055f * std::pow(x, 1.f / 2.4f) - 0.055f;
}

inline RGB egamut(const RGB& x) {
    // XYZ D65 -> Linear FilmLight E-Gamut times the inverse of
    // XYZ D65 -> Linear Rec.709, from the two config.ocio matrices.
    return {
        0.5593711333f*x[0] + 0.3047833466f*x[1] + 0.1358455605f*x[2],
        0.0762207055f*x[0] + 0.7879717701f*x[1] + 0.1358074662f*x[2],
        0.0655267118f*x[0] + 0.1645467546f*x[1] + 0.7699265017f*x[2]
    };
}

// LUT_3D_SIZE files use red-fastest order. Find the enclosing tetrahedron
// by sorting the three fractional coordinates. At the upper edge use the
// last complete cell and fraction one, so all four vertices are in bounds.
template<int N>
inline RGB tetrahedral(const float* lut, const RGB& rgb, float lo, float hi) {
    constexpr int stride[3] = {3, 3*N, 3*N*N};
    float t[3];
    int origin = 0;
    for (int c = 0; c != 3; ++c) {
        float value = std::log2(std::max(rgb[c], std::numeric_limits<float>::min()));
        float u = unit((value - lo) / (hi - lo)) * (N - 1);
        int k = std::min(static_cast<int>(u), N - 2);
        origin += k * stride[c];
        t[c] = u - k;
    }
    int a = 0, b = 1, c = 2;
    if (t[a] < t[b]) std::swap(a,b);
    if (t[b] < t[c]) std::swap(b,c);
    if (t[a] < t[b]) std::swap(a,b);
    const float* v0 = lut + origin;
    const float* v1 = v0 + stride[a];
    const float* v2 = v1 + stride[b];
    const float* v3 = v2 + stride[c];
    RGB out{};
    for (int i = 0; i != 3; ++i)
        out[i] = (1.f-t[a])*v0[i] + (t[a]-t[b])*v1[i]
               + (t[b]-t[c])*v2[i] + t[c]*v3[i];
    return out;
}

inline float filmic_curve(const float* curve, float v) {
    // Filmic Log's final uniform allocation is [0, 0.66]. Each look
    // cancels the inverse default 1D curve against Filmic sRGB's forward
    // curve. Sample the selected 4096-entry SPI1D directly.
    float x = unit(v / 0.66f) * 4095.f;
    int k = std::min(4094, static_cast<int>(x));
    return curve[k] + (x - k) * (curve[k+1] - curve[k]);
}

inline unsigned char quantize(float x) {
    return static_cast<unsigned char>(unit(x) * 255.f + 0.5f);
}
} // namespace nb72_color

// Both buffers are interleaved top-to-bottom RGB, with no row padding.
inline void display(const std::string& scene, const float* rgb, unsigned char* out, int w, int h) {
    using namespace nb72_color;
    if (w <= 0 || h <= 0 || !rgb || !out ||
        static_cast<std::size_t>(w) > std::numeric_limits<std::size_t>::max() /
            static_cast<std::size_t>(h) / 3 / sizeof(float))
        throw std::invalid_argument("Invalid linear image");
    const bool monster = scene == "monster" || scene == "monster-old";
    const bool agx = scene == "phone";
    const bool standard = scene == "classroom";
    const char* look = monster ? "color/high.f32" :
                       scene == "spring" ? "color/medium.f32" :
                       scene == "junk-shop" ? "color/medium-high.f32" : nullptr;
    if (!standard && !agx && !look)
        throw std::invalid_argument("Unsupported display profile: " + scene);
    std::vector<float> cube, curve;
    if (agx) cube = table("color/agx57.f32", 57*57*57*3);
    if (look) {
        cube = table("color/filmic33.f32", 33*33*33*3);
        curve = table(look, 4096);
    }
    const float exposure = monster ? std::exp2(0.30000001192092896f) : 1.f;
    const float exponent = monster ? 1.f / 1.149999976158142f : 1.f;
    const std::size_t count = static_cast<std::size_t>(w) * h;
    for (std::size_t p = 0; p < count; ++p) {
        RGB v = {rgb[3*p], rgb[3*p+1], rgb[3*p+2]};
        controlRGB(v,monster,scene=="junk-shop");
        for (float& x : v) {
            x *= exposure;
            if (!std::isfinite(x))
                throw std::runtime_error("Invalid linear pixel at " + std::to_string(p));
        }
        if (standard) {
            for (float& x : v) x = srgb(unit(x));
        } else if (agx) {
            v = tetrahedral<57>(cube.data(), egamut(v), -12.47393f, 12.5260688117f);
            // AgX_Base_sRGB.cube gives Rec.1886 values. Decode 2.4
            // before converting to the selected sRGB display.
            for (float& x : v) x = srgb(std::pow(unit(x), 2.4f));
        } else {
            v = tetrahedral<33>(cube.data(), v, -12.473931188f, 12.526068812f);
            for (float& x : v) {
                x = filmic_curve(curve.data(), x);
                if (monster) x = std::pow(unit(x), exponent);
            }
        }
        for (int k = 0; k != 3; ++k) out[3*p+k] = quantize(v[k]);
    }
}
