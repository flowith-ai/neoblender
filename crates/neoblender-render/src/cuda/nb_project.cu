// One ray per path through an instance AS over object-local triangle/curve
// GASes. Use the renderer's Owen-Sobol stream, BSDFs and microfacet tables.
#include <optix.h>
#include "nb_math.h"
#include "nb_project.h"

extern "C" {
__constant__ ProjectLaunch project;
}
#define params project.core
#include "nb_device.h"
#include "nb_project_shader.h"

extern "C" __global__ void __miss__project() {
    optixSetPayload_0(~0u);
}
NB_INLINE void save_hit(float u, float v) {
    optixSetPayload_0(optixGetInstanceId());
    optixSetPayload_1(optixGetPrimitiveIndex());
    optixSetPayload_2(__float_as_uint(optixGetRayTmax()));
    optixSetPayload_3(__float_as_uint(u));
    optixSetPayload_4(__float_as_uint(v));
}
extern "C" __global__ void __closesthit__mesh() {
    float2 uv = optixGetTriangleBarycentrics();
    save_hit(uv.x, uv.y);
}
extern "C" __global__ void __closesthit__strand() {
    save_hit(optixGetCurveParameter(), 0.f);
}

NB_INLINE ProjectHit nearest(float3 o, float3 d, float start, float end, unsigned mask) {
    unsigned i = ~0u, j = 0, t = 0, u = 0, v = 0;
    if (!project.info.placements) return {~0u, 0, 0, 0, 0};
    optixTrace(project.scene, o, d, start, end, 0.f, OptixVisibilityMask(mask), OPTIX_RAY_FLAG_DISABLE_ANYHIT, 0, 1, 0,
               i, j, t, u, v);
    return {i, j, __uint_as_float(t), __uint_as_float(u), __uint_as_float(v)};
}
NB_INLINE float3 environment_pixel(unsigned w, unsigned h, int x, int y, unsigned offset) {
    unsigned k = offset + unsigned(tile_index(x, w, 0)) + w * unsigned(tile_index(y, h, 1));
    return v3(project.buf.world + 3 * k);
}
NB_INLINE float3 environment_radiance(float3 d, bool camera, float2 uv) {
    const auto &info = project.info;
    unsigned w = info.world_w, h = info.world_h;
    if (!w) return v3(info.camera[5]);
    bool visible = camera && (info.flags & 2);
    unsigned offset = visible ? w * h : 0;
    float2 st = dir_to_uv(d);
    if (visible && (info.flags & 4)) st = uv;
    float ux = st.x * w - .5f, uy = (1.f - st.y) * h - .5f;
    int x = int(floorf(ux)), y = int(floorf(uy));
    return mix3(mix3(environment_pixel(w, h, x, y, offset), environment_pixel(w, h, x + 1, y, offset), ux - x),
                mix3(environment_pixel(w, h, x, y + 1, offset), environment_pixel(w, h, x + 1, y + 1, offset), ux - x),
                uy - y);
}
NB_INLINE float3 shift_origin(float3 p, float3 ng, float3 d) {
    return offset_ray(p, dot(ng, d) < 0.f ? -ng : ng, 0.f);
}
// A component-wise product of constant strand transmissions does not
// depend on traversal order. Never use this shortcut at a varying interface.
// Payload 0 is reserved for miss. Payload 1 is the interface count or status.
constexpr unsigned BLOCKED = ~0u, RETRACE = ~1u;
extern "C" __global__ void __anyhit__fiber_shadow() {
    auto m = project_mesh(optixGetInstanceId());
    if (!(m.flags & 1u)) {
        optixSetPayload_1(BLOCKED);
        optixTerminateRay();
        return;
    }
    if (!m.stride || !(m.flags & 8u)) {
        optixSetPayload_1(RETRACE);
        optixTerminateRay();
        return;
    }
    unsigned count = optixGetPayload_1() + 1;
    if (count > unsigned(project.info.camera[7][0])) {
        optixSetPayload_1(BLOCKED);
        optixTerminateRay();
        return;
    }
    float3 f = f3(__uint_as_float(optixGetPayload_2()), __uint_as_float(optixGetPayload_3()),
                  __uint_as_float(optixGetPayload_4()));
    f *= v3(project.buf.nodes + 4 * (m.shader - 1));
    optixSetPayload_1(count);
    optixSetPayload_2(__float_as_uint(f.x));
    optixSetPayload_3(__float_as_uint(f.y));
    optixSetPayload_4(__float_as_uint(f.z));
    optixIgnoreIntersection();
}
NB_INLINE float3 visibility(float3 o, float3 d, float limit, unsigned depth, float2 window) {
    float3 throughput = f3(1.f);
    if ((project.info.flags & 16u) && limit > 0.f && project.info.placements) {
        unsigned a = 0, count = 0, r = __float_as_uint(1.f), g = r, b = r;
        unsigned flags = OPTIX_RAY_FLAG_ENFORCE_ANYHIT | OPTIX_RAY_FLAG_DISABLE_CLOSESTHIT;
        optixTrace(project.scene, o, d, 0.f, limit, 0.f, 16, flags, 0, 1, 0, a, count, r, g, b);
        if (count == BLOCKED) return f3(0.f);
        if (count != RETRACE) {
            float3 tr = f3(__uint_as_float(r), __uint_as_float(g), __uint_as_float(b));
            return maxc(tr) < .0001f ? f3(0.f) : tr;
        }
    }
    float start = 0.f;
    for (unsigned k = 0; k <= unsigned(project.info.camera[7][0]) && k < 256; ++k) {
        if (start >= limit) return throughput;
        ProjectHit h = nearest(o, d, start, limit, 16u);
        if (h.inst == ~0u) return throughput;
        ProjectMesh m = project_mesh(h.inst);
        if (!(m.flags & 1)) return f3(0.f);
        if (m.flags & 8u) {
            throughput *= v3(project.buf.nodes + 4 * (m.shader - 1));
        } else {
            SurfacePoint q = project_point(h, o + d * h.t, -d, m);
            Surface s = project_surface(h, q, 2u, depth, 0.f, window, SHADOW);
            throughput *= s.pass;
        }
        if (maxc(throughput) < .0001f) return f3(0.f);
        start = h.t + fmaxf(1.e-6f, h.t * 2.e-6f);
    }
    return f3(0.f);
}

struct ProjectLight {
    float3 dir, energy;
    float distance, pdf;
    bool shadow;
    unsigned mask;
};
NB_INLINE float2 project_disk(float u, float v) {
    float r = sqrtf(u);
    return make_float2(r * cosf(TAU_F * v), r * sinf(TAU_F * v));
}
// The evaluated reader packs the distance response separately from
// radiance. Apply it to both light draws and BSDF hits.
NB_INLINE float lamp_attenuation(const float4 *l, float distance, float3 dir) {
    float4 m = l[6];
    float gain = 1.f;
    if (m.y < 0.f) {
        float d2 = distance * distance;
        gain = m.y == -1.f ? 1.f : m.y == -2.f ? distance : d2;
        if (m.x > 0.f) gain *= d2 / (m.x + d2);
    } else if (m.y > 0.f) {
        float t = sat((distance - m.x) * m.y);
        gain = sat(mixf(m.z, m.w, t * t * t * (t * (6.f * t - 15.f) + 10.f)));
    }
    float c = sat(dot(-dir, xyz(l[3])));
    if (l[5].w < 0.f) {
        float slope = sqrtf(fmaxf(0.f, 1.f - c * c)) / fmaxf(1.e-10f, c);
        gain *= fmaxf(0.f, (l[5].y - slope) * l[5].z);
    }
    if (l[0].w == 5.f) {
        float v = c - l[1].x;
        gain *= l[1].y > 0.f ? smooth01(v / l[1].y) : float(v > 0.f);
    }
    return gain;
}
NB_INLINE float lamp_area(const float4 *l) {
    unsigned k = unsigned(l[0].w);
    if (k == 1 || k == 5) return PI_F * l[1].w * l[1].w;
    return l[1].w * l[2].w * (k == 4 ? .25f * PI_F : 1.f);
}

NB_INLINE float lamp_weight(const float4 *l, float3 p, unsigned depth, bool uniform) {
    unsigned flags = unsigned(l[4].w), limit = flags >> 7;
    if (limit && depth >= limit) return 0;
    unsigned kind = unsigned(l[0].w);
    if (uniform) return 1.f;
    float power = maxc(xyz(l[4]));
    if (kind == 2) return power;
    float3 delta = xyz(l[0]) - p;
    float size = l[1].w;
    bool point = kind == 1 || kind == 5;
    float r2 = dot(delta, delta);
    float scale = point ? .25f : fmaxf(.02f, dot(-safe_normalize(delta), xyz(l[3])));
    return power * scale * INV_PI_F / fmaxf(.000001f, r2 + size * (point ? size : l[2].w));
}
NB_INLINE ProjectLight draw_lamp(float3 p, unsigned depth, float4 u, bool uniform) {
    ProjectLight sample = {};
    const float4 *lights = reinterpret_cast<const float4 *>(project.buf.lights);
    float total = uniform ? float(project.info.lamps) : 0.f;
    if (!uniform)
        for (unsigned i = 0; i < project.info.lamps; i++)
            total += lamp_weight(lights + 7 * i, p, depth, false);
    if (total <= 0.f) return sample;
    float draw = u.x * total;
    // Direct sampling of a uniform lamp index avoids two linear scans.
    unsigned first = uniform ? unsigned(fmaxf(ceilf(draw) - 1.f, 0.f)) : 0u;
    draw -= float(first);
    for (unsigned i = first; i < project.info.lamps; ++i) {
        const float4 *l = lights + 7 * i;
        float mass = lamp_weight(l, p, depth, uniform);
        // The index has already been sampled. If that light has reached
        // its bounce cap, skipping to the next index would bias its PDF.
        if (uniform && mass <= 0.f) return sample;
        draw -= mass;
        if (mass <= 0 || draw > 0.f) continue;
        sample.energy = xyz(l[4]) * (total / mass);
        sample.shadow = l[3].w > 0.f;
        sample.mask = unsigned(l[4].w);
        float measure = 0.f;
        unsigned kind = unsigned(l[0].w);
        float3 x = xyz(l[1]), y = xyz(l[2]), z = xyz(l[3]);
        float2 disk = project_disk(u.y, u.z);
        if (kind == 2) {
            sample.distance = 1.e20f;
            // Uniform spherical cap. The half-angle formula also works for small suns.
            float radius = 2.f * sinf(.25f * l[2].w);
            float dc = .5f * radius * radius * u.y;
            float scale = radius * sqrtf(fmaxf(0.f, 1.f - .5f * dc));
            sample.dir = safe_normalize(-z * (1.f - dc) + (x * disk.x + y * disk.y) * scale);
            measure = PI_F * radius * radius;
        } else {
            float3 delta = xyz(l[0]) - p;
            float factor;
            if (kind == 1 || kind == 5) {
                make_frame(safe_normalize(delta), x, y);
                float r = length(delta);
                delta += (x * disk.x + y * disk.y) * l[1].w;
                factor = .25f * r;
            } else {
                float a = kind == 4 ? .5f * disk.x : u.y - .5f;
                float b = kind == 4 ? .5f * disk.y : u.z - .5f;
                delta += x * (l[1].w * a) + y * (l[2].w * b);
                factor = fmaxf(0.f, -dot(z, delta));
            }
            sample.distance = fmaxf(.000001f, length(delta));
            sample.dir = delta / sample.distance;
            float jac = 1.f / (sample.distance * sample.distance * sample.distance);
            measure = lamp_area(l) * factor * jac * ((kind == 1 || kind == 5) ? 4.f : 1.f);
            sample.energy *= factor * INV_PI_F * jac * lamp_attenuation(l, sample.distance, sample.dir);
        }
        if (!(sample.mask & 64u) && measure > 0.f) sample.pdf = mass / (total * measure);
        break;
    }
    return sample;
}

// Matching solid-angle densities for a light draw and a BSDF hit. The
// emitter list is ordered both by cumulative mass and (instance,primitive).
NB_INLINE float mesh_pdf(unsigned i, float distance, float cosine) {
    const auto *e = project.buf.emitter;
    float mass = e[i].cdf - (i ? e[i - 1].cdf : 0.f);
    return mass * distance * distance / fmaxf(1.e-18f, e[i].area * fabsf(cosine));
}
NB_INLINE float mesh_competitor(ProjectHit h, float cosine) {
    unsigned lo = 0, hi = project.info.emitters;
    while (lo < hi) {
        unsigned mid = (lo + hi) / 2;
        auto e = project.buf.emitter[mid];
        if (e.placement < h.inst || (e.placement == h.inst && e.primitive < h.prim))
            lo = mid + 1;
        else if (e.placement == h.inst && e.primitive == h.prim)
            return mesh_pdf(mid, h.t, cosine);
        else
            hi = mid;
    }
    return 0.f;
}
NB_INLINE float power_mis(float a, float b) {
    if (b <= 0.f) return 1.f;
    float q = b / fmaxf(a, 1.e-20f);
    return 1.f / (1.f + q * q);
}
NB_INLINE ProjectLight draw_emitter(float3 p, unsigned depth, float4 u, float2 window) {
    ProjectLight sample = {};
    unsigned lo = 0, hi = project.info.emitters;
    while (lo + 1 < hi) {
        unsigned mid = (lo + hi) / 2;
        if (project.buf.emitter[mid - 1].cdf <= u.x)
            lo = mid;
        else
            hi = mid;
    }
    auto e = project.buf.emitter[lo];
    ProjectMesh m = project_mesh(e.placement);
    const float *a = project.buf.instance[e.placement].a;
    const float *v = project.buf.corners + 8 * (m.base + 3 * e.primitive);
    float t = sqrtf(u.y), b = t * (1.f - u.z), c = t * u.z;
    float3 target = position(a, v3(v) * (1.f - t) + v3(v + 8) * b + v3(v + 16) * c);
    sample.distance = length(target - p);
    if (sample.distance < 1.e-5f) return sample;
    sample.dir = (target - p) / sample.distance;
    ProjectHit h = {e.placement, e.primitive, sample.distance, b, c};
    SurfacePoint q = project_point(h, target, -sample.dir, m);
    sample.pdf = mesh_pdf(lo, h.t, dot(q.ng, q.wi));
    if (sample.pdf <= 0.f) return sample;
    Surface s = project_surface(h, q, 36u, depth + 1, u.w, window, EMISSION);
    sample.energy = s.emission / sample.pdf;
    sample.shadow = true;
    sample.mask = unsigned(a[13]);
    return sample;
}
NB_INLINE float3 project_clamp(float3 v, float limit) {
    float value = avg3(v);
    return limit > 0.f && value > limit ? v * (limit / value) : v;
}
// In the single-draw estimator the two source families each get half
// the unit interval. Apply the same density to an explicit light sample
// and to its reciprocal BSDF hit, including through null interfaces.
NB_INLINE bool mixed_draw() {
    const auto &info = project.info;
    return (info.features & PROJECT_ONE_DRAW) && info.lamps && info.emitters;
}
NB_INLINE float light_density(float conditional) {
    return mixed_draw() ? .5f * conditional : conditional;
}

// A BSDF can also see the emitting disk or rectangle, including through
// mirror reflections. Combine both proposals with the same area Jacobian.
NB_INLINE float3 lamp_radiance(float3 p, float3 d, float start, float end, bool miss, unsigned mask, unsigned depth,
                               float pdf, float3 throughput, float clamp, bool uniform) {
    const float4 *lights = reinterpret_cast<const float4 *>(project.buf.lights);
    float3 sum = f3(0.f);
    float total = 0.f;
    for (unsigned i = 0; i < project.info.lamps; i++) {
        const float4 *l = lights + 7 * i;
        unsigned flags = unsigned(l[4].w);
        if (!(flags & mask) || (depth && ((flags & 64) || ((flags >> 7) && depth > (flags >> 7))))) continue;
        unsigned kind = unsigned(l[0].w);
        float3 center = xyz(l[0]) - p;
        float area, jac, gain = INV_PI_F;
        if (kind == 2) {
            float c = dot(-d, xyz(l[3]));
            if (!miss || l[2].w <= 0 || c <= cosf(.5f * l[2].w)) continue;
            // The same cap solid angle and constant radiance as draw_lamp.
            float radius = 2.f * sinf(.25f * l[2].w);
            area = PI_F * radius * radius;
            if (area <= 0.f) continue;
            jac = 1.f;
            gain = 1.f;
        } else {
            bool point = kind == 1 || kind == 5;
            float3 normal = point ? -safe_normalize(center) : xyz(l[3]);
            float c = dot(normal, -d);
            if (c <= 0) continue;
            float distance = dot(-center, normal) / c;
            if (distance <= start || distance >= end) continue;
            float3 offset = d * distance - center;
            area = lamp_area(l);
            if (area <= 0.f) continue;
            if (point) {
                if (dot(offset, offset) > l[1].w * l[1].w) continue;
                gain *= .25f;
            } else {
                float x = dot(offset, xyz(l[1])) / l[1].w, y = dot(offset, xyz(l[2])) / l[2].w;
                if (kind == 4 ? x * x + y * y > .25f : fmaxf(fabsf(x), fabsf(y)) > .5f) continue;
            }
            jac = c / (distance * distance);
            gain *= lamp_attenuation(l, distance, d);
        }
        if (pdf > 0.f) {
            if (total == 0.f) {
                if (uniform)
                    total = float(project.info.lamps);
                else
                    for (unsigned j = 0; j < project.info.lamps; j++)
                        total += lamp_weight(lights + 7 * j, p, depth - 1, false);
            }
            if (total > 0.f) {
                float conditional = lamp_weight(l, p, depth - 1, uniform) / (total * area * jac);
                gain *= power_mis(pdf, light_density(conditional));
            }
        }
        sum += project_clamp(throughput * xyz(l[4]) * (gain / area), clamp);
    }
    return sum;
}

// Single-scatter Beckmann using the NDF proposal, including the reflected
// solid-angle Jacobian. Reject directions below the geometric horizon.
NB_INLINE float smith_beckmann(float cosine, float alpha) {
    float a = cosine / (alpha * sqrtf(fmaxf(1.e-12f, 1.f - cosine * cosine)));
    return a >= 1.6f ? 0.f : (1.f - 1.259f * a + .396f * a * a) / fmaxf(1.e-12f, 3.535f * a + 2.181f * a * a);
}
// Legacy Hair BSDF in huge/base.metal. Use its longitudinal truncated
// Cauchy and separate reflection and transmission azimuth distributions.
NB_INLINE float2 fiber_bounds(const Surface &s, float theta) {
    float center = .5f * theta - s.offset;
    return make_float2(atanf((center - .25f * PI_F) / s.rough), atanf((center + .25f * PI_F) / s.rough));
}
NB_INLINE float4 fiber_eval(const Surface &s, float3 wi, float3 wo, bool sampled) {
    float3 t = s.fiber;
    float a = clampf(dot(t, wi), -1.f, 1.f), b = clampf(dot(t, wo), -1.f, 1.f);
    float ci = sqrtf(fmaxf(0.f, 1.f - b * b));
    if (ci < .001f ||
        (!sampled && ((s.azimuth < 0.f) != (dot(s.n, wo) < 0.f) || (s.azimuth > 0.f && dot(wi - t * a, wo) < 0.f))))
        return f4(f3(0.f), 0.f);
    float phi = acosf(clampf(dot(safe_normalize(wi - t * a), safe_normalize(wo - t * b)), -1.f, 1.f));
    float width = fabsf(s.azimuth), az;
    if (s.azimuth > 0.f) {
        if (phi >= PI_F * width) return f4(f3(0.f), 0.f);
        az = .25f * cosf(.5f * phi / width) / width;
    } else {
        float p = PI_F - phi;
        az = width / (2.f * atanf(.5f * PI_F / width) * (p * p + width * width));
    }
    float incoming = asinf(a);
    float2 bounds = fiber_bounds(s, incoming);
    float delta = .5f * (incoming + asinf(b)) - s.offset;
    float pdf = az * s.rough / (2.f * ci * (delta * delta + s.rough * s.rough) * (bounds.y - bounds.x));
    return f4(s.base * pdf, pdf);
}
// Energy-preserving Oren-Nayar (EON) for the diffuse half of the fused
// Diffuse/GGX closure. Work in terms of lost directional energy to avoid
// subtracting nearly equal floats at small roughness. The rationalized
// form of (1 - sin^3)/cos is finite at grazing angles.
NB_INLINE float diffuse_loss(float mu) {
    float d = sqrtf(fmaxf(0.f, 1.f - mu * mu));
    return .5f * PI_F - 2.f / 3.f -
           d * (acosf(mu) - 2.f / 3.f - d * mu + 2.f / 3.f * mu * (d + 1.f / (1.f + d)));
}
// The shared closure already includes Lambert. Correct the response for
// both direct and sampled directions while keeping its cosine proposal.
NB_COLD float3 rough_diffuse_delta(const Closure &cl, const Surface &s, float3 wi, float3 wo) {
    float l = sat(dot(cl.n_diff, wo)), v = sat(dot(cl.n_diff, wi));
    if (l == 0.f || dot(cl.ng, wo) < 0.f) return f3(0.f);
    float tangent = dot(wi, wo) - l * v;
    if (tangent > 0.f) tangent /= fmaxf(v, l);
    constexpr float k = .5f * PI_F - 2.f / 3.f;
    float b = s.diffuse_sigma / (PI_F + s.diffuse_sigma * k);
    float avg_loss = b * (k - (TAU_F - 5.6f) / 3.f);
    float3 rho = clamp3(cl.wt[S_DIFF] / s.diffuse_weight, 0.f, 1.f);
    float3 recovery = divide3(rho, f3(1.f) - rho * avg_loss);
    float gain = INV_PI_F * (1.f - avg_loss) / avg_loss * (b * diffuse_loss(l)) * (b * diffuse_loss(v));
    return (cl.wt[S_DIFF] * l) * (f3(b * (tangent - k * INV_PI_F)) + recovery * gain);
}
NB_INLINE float4 project_eval(const Closure &cl, const Surface &s, float3 wi, float3 wo) {
    if (s.hair) return fiber_eval(s, wi, wo, false);
    if (s.velvet) {
        // Ashikhmin velvet uses an exponential in the squared cotangent of
        // the half angle. A cosine diffuse substitute brightens grazing floors.
        float3 h = safe_normalize(wi + wo);
        float ci = dot(s.n, wi), co = dot(s.n, wo), nh = dot(s.n, h), vh = dot(wi, h);
        if (ci <= 0 || co <= 0 || vh <= 1.e-5f || fabsf(nh) >= .99999f || dot(cl.ng, wo) < 0.f) return f4(f3(0.f), 0.f);
        float inv = 1.f / (1.f - nh * nh), variance = fmaxf(.0001f, s.rough * s.rough);
        float D = INV_PI_F * inv * inv * expf(-nh * nh * inv / variance) / variance;
        float G = sat(2.f * fmaxf(nh / vh, 1.e-5f) * fminf(ci, co));
        return f4(s.base * (.25f * D * G / ci), .5f * INV_PI_F);
    }
    if (!s.beckmann) {
        float4 value = eval_closure(cl, wi, s.translucent ? -wo : wo);
        if (s.diffuse_sigma >= 1.e-5f) value += f4(rough_diffuse_delta(cl, s, wi, wo), 0.f);
        return value;
    }
    float3 n = cl.n_spec, h = safe_normalize(wi + wo);
    float ci = dot(n, wi), co = dot(n, wo), ch = dot(n, h), vh = dot(wi, h);
    if (ci <= 0 || co <= 0 || ch <= 0 || vh <= 0 || dot(cl.ng, wo) <= 0) return f4(f3(0.f), 0.f);
    float alpha = fmaxf(.0005f, cl.alpha[S_METAL]);
    float tan2 = dot(cross(n, h), cross(n, h)) / (ch * ch);
    float D = expf(-tan2 / (alpha * alpha)) / (PI_F * alpha * alpha * ch * ch * ch * ch);
    float G = 1.f / (1.f + smith_beckmann(ci, alpha) + smith_beckmann(co, alpha));
    return f4(s.base * (D * G / (4.f * ci)), D * ch / (4.f * vh));
}
NB_INLINE bool project_sample(const Closure &cl, const Surface &s, float3 wi, float4 u, float3 &wo, float3 &f,
                              float &pdf, unsigned &label) {
    if (s.hair) {
        float z = clampf(dot(s.fiber, wi), -1.f, 1.f), incoming = asinf(z);
        float2 bounds = fiber_bounds(s, incoming);
        float theta = 2.f * (s.offset + s.rough * tanf(mixf(bounds.x, bounds.y, u.y))) - incoming;
        float width = fabsf(s.azimuth), r = 2.f * u.z - 1.f;
        float phi = s.azimuth > 0.f ? 2.f * width * asinf(r) : PI_F + width * tanf(atanf(.5f * PI_F / width) * r);
        float3 e = safe_normalize(wi - s.fiber * z);
        wo = s.fiber * sinf(theta) + (e * cosf(phi) + cross(s.fiber, e) * sinf(phi)) * cosf(theta);
        label = s.azimuth > 0.f ? L_GLOSSY : L_TRANSMIT;
        float4 v = fiber_eval(s, wi, wo, true);
        pdf = v.w;
        f = xyz(v);
        return pdf > 0.f && !is_zero(f);
    }
    if (s.velvet) {
        float3 t, b;
        make_frame(s.n, t, b);
        wo = s.n * u.y + (t * cosf(TAU_F * u.z) + b * sinf(TAU_F * u.z)) * sqrtf(fmaxf(0.f, 1.f - u.y * u.y));
        float4 val = project_eval(cl, s, wi, wo);
        pdf = val.w;
        f = xyz(val);
        label = L_DIFFUSE;
        return pdf > 0.f && !is_zero(f);
    }
    if (!s.beckmann) {
        if (!sample_closure(cl, wi, u, wo, f, pdf, label)) return false;
        if (s.diffuse_sigma >= 1.e-5f) f += rough_diffuse_delta(cl, s, wi, wo);
        return true;
    }
    float3 t, b;
    make_frame(cl.n_spec, t, b);
    float r = fmaxf(.0005f, cl.alpha[S_METAL]) * sqrtf(-logf(1.f - u.y));
    float3 h = safe_normalize(cl.n_spec + (t * cosf(TAU_F * u.z) + b * sinf(TAU_F * u.z)) * r);
    wo = h * (2.f * dot(wi, h)) - wi;
    float4 v = project_eval(cl, s, wi, wo);
    f = xyz(v);
    pdf = v.w;
    label = L_GLOSSY;
    return pdf > 0.f && !is_zero(f);
}

// Isotropic Random Walk. Match the evaluated legacy profile in
// huge/instanced.metal. Sample RGB extinction as a mixture, accounting for
// the discrete probability of reaching the exit before another collision.
NB_INLINE float project_albedo(float c) {
    float a = 1.8260524f * powf(atanf(5.112468f * c), 1.096861f);
    float b = .4963102f * powf(atanf(4.235009f * c), 2.40603f);
    return clampf(mixf(a, b, sqrtf(sqrtf(c))), 0.f, .999999f);
}
NB_INLINE ProjectHit same_object(ProjectHit entry, float3 start, float3 dir, float end, bool first) {
    float key = project.buf.instance[entry.inst].a[15];
    float t = 0.f;
    for (unsigned i = 0; i < 64 && t < end; ++i) {
        ProjectHit h = nearest(start, dir, t, end, 63);
        if (h.inst == ~0u) return h;
        if (!(first && h.inst == entry.inst && h.prim == entry.prim) &&
            (h.inst == entry.inst || (key != 0.f && project.buf.instance[h.inst].a[15] == key)) &&
            !project_mesh(h.inst).stride)
            return h;
        t = nextafterf(h.t, NB_INF);
    }
    return {~0u, 0, 0, 0, 0};
}
NB_COLD bool project_walk(ProjectHit entry, const Surface &s, SurfacePoint &q, float3 &tp, Sampler stream) {
    float3 n = ensure_valid_specular_reflection(q.ng, q.wi, s.n);
    float3 x, y;
    make_frame(n, x, y);
    float3 eye = to_local(q.wi, x, y, n);
    if (!(eye.z > 0.f)) return false;
    float4 u = next4(stream);
    float3 h = to_world(sample_vndf(eye, ggx_alpha(s.rough * s.rough), u.x, u.y), x, y, n);
    float eta = 1.f / clampf(s.eta, 1.01f, 3.8f), c = dot(q.wi, h);
    float3 dir = h * (c * eta - sqrtf(fmaxf(0.f, 1.f - eta * eta * (1.f - c * c)))) - q.wi * eta;
    if (dot(dir, q.ng) >= 0.f) return false;
    float3 color = clamp3(s.base, 0, 1);
    float3 alpha = f3(project_albedo(color.x), project_albedo(color.y), project_albedo(color.z));
    float3 extinction = f3(4.f * PI_F) / xyz(s.scatter);
    float3 weight = min3(f3(1.f), alpha * 5.f) / max3(color, f3(1.e-10f));
    alpha = max3(alpha, f3(.2f));
    // Mix an isotropic free flight with a Dwivedi proposal toward the
    // entry surface. The density includes both the direction and distance.
    float a = maxc(alpha);
    float L = fmaxf(1.00001f, rsqrtf(1.f - powf(a, 2.44294f - .0215813f * a + .578637f / a)));
    float ratio = logf((L + 1.f) / (L - 1.f));
    float3 origin = q.p;
    make_frame(q.ng, x, y);
    for (unsigned step = 0; step < 256; ++step) {
        float stretch = 1.f, relative = 1.f;
        bool guide = false;
        if (step) {
            u = next4(stream);
            guide = next1(stream) < .5f;
            float z = guide ? clampf(L - (L + 1.f) * expf(-u.x * ratio), -1.f, 1.f) : 2.f * u.x - 1.f;
            float ring = sqrtf(fmaxf(0.f, 1.f - z * z));
            dir = to_world(f3(ring * cosf(TAU_F * u.y), ring * sinf(TAU_F * u.y), z), x, y, q.ng);
            relative = 2.f / ((L - z) * ratio);
            stretch = 1.f - z / L;
        }
        float3 p = tp * weight * alpha;
        float sum = p.x + p.y + p.z;
        if (!(sum > 0.f)) return false;
        p = p / sum;
        float rate = u.z < p.x ? extinction.x : u.z < p.x + p.y ? extinction.y : extinction.z;
        float flight = -log1pf(-u.w) / (rate * (guide ? stretch : 1.f));
        ProjectHit hit = same_object(entry, origin, dir, flight, step == 0);
        bool escaped = hit.inst != ~0u;
        float distance = escaped ? hit.t : flight;
        float3 tr = exp3(extinction * -distance);
        if (!escaped) tr *= extinction;
        float pdf = dot(p, tr);
        if (step) {
            float3 guided = exp3(extinction * (-distance * stretch));
            if (!escaped) guided *= extinction * stretch;
            pdf = .5f * (pdf + relative * dot(p, guided));
        }
        if (!(pdf > 0.f)) return false;
        weight *= tr / pdf;
        if (escaped) {
            q = project_point(hit, origin + dir * distance, dir, project_mesh(hit.inst));
            tp *= weight;
            return finite3(tp);
        }
        weight *= alpha;
        if (maxc(weight) < 1.e-6f) return false;
        origin += dir * distance;
    }
    return false;
}

NB_INLINE bool scatter_surface(ProjectHit hit, const Surface &s, SurfacePoint &q, Closure &cl, float3 &tp,
                               Sampler &rng) {
    float portion = cl.sw[S_DIFF] * s.scatter.w;
    if (portion <= 0.f) return true;
    float prob = 3.f * portion / (cl.sw_sum + 2.f * portion);
    if (next1(rng) >= prob) {
        cl.sw_sum -= portion;
        cl.sw[S_DIFF] -= portion;
        cl.wt[S_DIFF] *= 1.f - s.scatter.w;
        tp *= 1.f / (1.f - prob);
        return true;
    }
    tp *= cl.wt[S_DIFF] * (s.scatter.w / prob);
    Sampler stream = rng;
    stream.pixel_seed = hash_combine(stream.pixel_seed, 0x6d3bd43u);
    if (!project_walk(hit, s, q, tp, stream)) return false;
    cl = {};
    cl.n = 1;
    cl.sw_sum = cl.sw[S_DIFF] = 1.f;
    cl.wt[S_DIFF] = f3(1.f);
    cl.n_diff = q.n;
    cl.ng = q.ng;
    return true;
}

// Zero-width standalone BSDFs and glass with matched indices have
// probability mass, not a solid-angle density (huge/base.metal).
// A sampled delta has no competing direct-light proposal.
NB_INLINE bool project_delta(const Surface &s) {
    return (s.glass && s.eta == 1.f) || ((s.glass || s.glossy) && s.rough == 0.f);
}
NB_INLINE bool delta_sample(const Surface &s, const SurfacePoint &q, float &draw, float3 &wo, float3 &f,
                            unsigned &label) {
    f = s.base;
    if (s.glass && s.eta == 1.f) {
        wo = -q.wi;
        label = L_TRANSMIT;
        return true;
    }
    float3 n = ensure_valid_specular_reflection(q.ng, q.wi, s.n);
    float mu = sat(dot(n, q.wi));
    if (s.glass) {
        float eta = q.back ? 1.f / s.eta : s.eta;
        float2 fc = fresnel_dielectric(mu, eta);
        if (s.refract && fc.y <= 0.f) return false;
        // A Glass BSDF applies the same tint to both Fresnel branches.
        // Sampling proportional to each term cancels it in throughput.
        if (s.refract || (fc.x < 1.f && draw >= fc.x)) {
            if (!s.refract) draw = (draw - fc.x) / (1.f - fc.x);
            wo = safe_normalize(n * (mu / eta - fc.y) - q.wi / eta);
            label = L_TRANSMIT;
            return dot(q.ng, wo) < 0.f;
        }
        draw /= fc.x;
    }
    wo = n * (2.f * mu) - q.wi;
    label = L_GLOSSY;
    return dot(q.ng, wo) > 0.f;
}

// The same film layout is consumed by the shared compositor for each view
// layer. Accumulate camera visibility before any transparent branch draw.
NB_INLINE float4 project_path(unsigned x, unsigned y, Sampler &rng, float4 *film, float4 *guide, bool first) {
    const auto &info = project.info;
    const auto &cam = info.camera;
    float4 r = next4(rng);
    if (info.flags & 32u) {
        // Gaussian sigma = width / 4. Match the finite inverse-CDF range of
        // the shared camera filter and keep the lens samples independent.
        float extent = cam[7][3] * .3535533905932738f;
        r.x = .5f + erfinvf((r.x - .5f) * (2.f * 1023.f / 1024.f)) * extent;
        r.y = .5f + erfinvf((r.y - .5f) * (2.f * 1023.f / 1024.f)) * extent;
    }
    float2 window = make_float2((x + r.x) / info.full_width, 1.f - (y + r.y) / info.full_height);
    float3 plane =
        v3(cam[2]) * mixf(cam[4][0], cam[4][2], window.x) + v3(cam[3]) * mixf(cam[4][1], cam[4][3], window.y);
    float2 disk = project_disk(r.z, r.w);
    float3 lens = (v3(cam[2]) * disk.x + v3(cam[3]) * disk.y) * cam[2][3];
    float3 o = v3(cam[0]) + lens, d = v3(cam[1]) - lens / fmaxf(.0001f, cam[1][3]);
    if (info.flags & 1)
        o += plane;
    else
        d += plane;
    d = safe_normalize(d);
    float camera_scale = 1.f / fmaxf(.0001f, dot(d, v3(cam[1])));
    float start = cam[0][3] * camera_scale, end = cam[3][3] * camera_scale;
    float3 tp = f3(1.f), radiance = f3(0.f);
    unsigned depth = 0, mask = 1, ray = 1, transparent = 0, counts[3] = {};
    constexpr float no_continuous_sample = 1.e20f;
    float min_pdf = no_continuous_sample;
    // The BSDF hit must compete with the very distribution used for
    // the last light draw, including through a chain of null interfaces.
    bool uniform = false;
    float previous = 0.f, coverage = 1.f;
    bool in_volume = info.camera_glow[3] > 0.f;
    // Keep the residual of one stratified variate along a chain of
    // null and delta interfaces. Independent decisions at every pane
    // destroy stratification of rare paths (e.g. Fresnel reflection
    // through a Transparent/Glass mix). Refresh after continuous draws.
    float branch = -1.f;
    bool extended = !(info.features & PROJECT_SIMPLE_FILM) && info.planes > 3;
    if (extended) film[3].w += 1.f;
    for (unsigned step = 0; step < 512; ++step) {
        ProjectHit hit = nearest(o, d, start, end, mask);
        // Group similarly sized interpreter loops, including primary rays
        // through silhouettes and repeated materials with different constants.
        // This scheduling hint never selects a shader or a random stream.
        unsigned key = hit.inst == ~0u ? 0u : 1u + ((project_mesh(hit.inst).flags >> 8) & 255u);
        // The short light loop benefits from keeping the camera tile
        // intact through null surfaces, especially on strands. For two
        // light families the extra work still pays for early regrouping.
        if (!(info.features & PROJECT_ONE_DRAW) || (depth && hit.inst != ~0u)) optixReorder(key, 8);
        radiance += lamp_radiance(o, d, start, hit.inst == ~0u ? end : hit.t, hit.inst == ~0u, mask, depth, previous,
                                  tp, cam[8][depth > 1 ? 1 : 0], uniform);
        // Integrate only to the first visible surface or the far clip.
        // Transparent surfaces retain the medium and update throughput.
        if (mask == 1 && in_volume) {
            float span = fmaxf(0.f, (hit.inst == ~0u ? end : hit.t) - start);
            radiance += project_clamp(tp * v3(info.camera_glow) * span, cam[8][0]);
        }
        if (hit.inst == ~0u) {
            float3 sky = project_clamp(tp * environment_radiance(d, mask == 1, window), cam[8][depth > 1 ? 1 : 0]);
            if (mask == 1 && extended) film[3] += f4(sky, 0);
            if (mask == 1 && cam[5][3] > 0)
                coverage -= avg3(tp);
            else
                radiance += sky;
            break;
        }
        ProjectMesh m = project_mesh(hit.inst);
        SurfacePoint q = project_point(hit, o + d * hit.t, -d, m);
        Surface s = project_surface(hit, q, ray, depth, next1(rng), window);
        if (mask == 1 && (m.flags & 16u)) in_volume = !q.back;
        bool provisional = false;
        if (mask == 1) {
            coverage -= avg3(tp) * sat(s.holdout);
            float3 opacity = clamp3(f3(1.f) - s.pass, 0, 1);
            float weight = avg3(tp * opacity);
            if (!(info.features & PROJECT_SIMPLE_FILM) && guide) {
                float3 n = s.n;
                guide[0] += f4(clamp3(s.base + s.diffuse, 0, 1) * weight, 0);
                guide[1] += f4(f3(dot(n, v3(cam[2])), dot(n, v3(cam[3])), dot(n, v3(cam[1]))) * weight, 0);
            }
            if (extended) {
                float3 delta = q.p - v3(cam[0]);
                if (first && film[1].w == 1.e10f) {
                    film[1].w = dot(delta, v3(cam[1]));
                    provisional = avg3(opacity) < info.alpha_cut;
                }
                film[1] += f4(tp * s.emission, 0);
                float mist = sat((length(delta) - info.passes[0]) * info.passes[1]);
                if (info.passes[2] == 2.f) mist *= mist;
                if (info.passes[2] == .5f) mist = sqrtf(mist);
                film[3].w -= weight * (1.f - mist);
                for (unsigned i = 0; i < info.mattes; i++)
                    if (m.flags & (1u << (16u + i))) reinterpret_cast<float *>(film + 4)[i] += weight;
                if (info.normal) film[info.planes - 1] += f4(q.n * weight, 0);
                if (info.passes[3] != 0 && weight > 0) {
                    Sampler ao = rng;
                    ao.pixel_seed ^= 0xd91c4965u;
                    float4 v = next4(ao);
                    float3 t, b;
                    make_frame(q.n, t, b);
                    float3 dir = to_world(sample_cos_hemisphere(v.x, v.y), t, b, q.n);
                    float3 tr = visibility(shift_origin(q.p, q.ng, dir), dir, cam[9][0], depth, window);
                    film[2] += f4(tp * opacity * tr, 0);
                }
            }
        }
        if (!is_zero(s.emission)) {
            float weight = previous > 0.f
                               ? power_mis(previous, light_density(mesh_competitor(hit, dot(q.ng, q.wi))))
                               : 1.f;
            radiance += project_clamp(tp * s.emission * weight, cam[8][depth > 1 ? 1 : 0]);
        }
        float pass = maxc(s.pass);
        if (pass > 0.f) {
            float probability = pass / (pass + s.surface_mass);
            if (branch < 0.f) branch = next1(rng);
            if (probability == 1.f || branch < probability) {
                branch /= probability;
                if (++transparent > unsigned(cam[7][0])) break;
                if (provisional) film[1].w = 1.e10f;
                tp *= s.pass / probability;
                // Keep the predecessor and its PDF at a null interface.
                start = hit.t + fmaxf(hit.t * 1.e-6f, 1.e-6f);
                continue;
            }
            branch = (branch - probability) / (1.f - probability);
            tp *= 1.f / (1.f - probability);
        }
        if (s.weight <= 0.f || depth >= unsigned(cam[6][0]) + 1) break;
        tp *= s.weight;
        float3 f, wo;
        float pdf = 1.f;
        unsigned label;
        // With both types of caustics disabled, regularize indirect glass
        // using Blender's Filter Glossy setting and the path's minimum PDF.
        // Leave intentional sharp caustics and index-matched glass alone.
        float blur = 0.f;
        if (s.glass && !cam[8][2] && !cam[8][3] && cam[7][2] > 0.f)
            blur = .5f * sqrtf(fmaxf(0.f, 1.f - min_pdf / cam[7][2]));
        bool delta = project_delta(s) && (!blur || (s.glass && s.eta == 1.f));
        if (delta) {
            if (branch < 0.f) branch = next1(rng);
            if (depth >= unsigned(cam[6][0]) || !delta_sample(s, q, branch, wo, f, label)) break;
        } else {
            branch = -1.f;
            NbMatG mat = {};
            mat.p1[1] = s.eta;
            mat.p1[2] = s.trans;
            mat.p1[3] = s.coat;
            mat.p2[0] = s.coat_rough;
            Aov aux;
            aov_clear(aux);
            Closure cl = build_closure(mat, s.base, s.rough, s.n, q.ng, q.wi, q.back, blur, false, aux, s.metal, f3(0.f),
                                       false, f3(1.f), s.coat_normal, s.spec_level);
            // Glossy has a constant reflectance. Principled metallic has a
            // view-dependent Fresnel term and a distinct multiscatter gain.
            if (s.glossy) {
                cl.metal_f0 = f3(1.f);
                cl.wt[S_METAL] =
                    s.base *
                    (s.multi ? energy_multiplier(s.rough * s.rough, sat(dot(q.wi, cl.n_spec)), s.base) : f3(1.f));
            }
            if (!is_zero(s.diffuse)) {
                cl.wt[S_METAL] = s.base;
                cl.wt[S_DIFF] = s.diffuse;
                cl.sw[S_DIFF] = avg3(s.diffuse);
                cl.sw[S_METAL] = avg3(cl.wt[S_METAL]);
                cl.sw_sum = cl.sw[S_METAL] + cl.sw[S_DIFF];
                cl.n = 2;
            }
            if (s.glass) {
                // Standalone glass uses the socket color for both reflection
                // and transmission. Only Principled takes its square root.
                cl.glass_tint = f3(1.f);
                cl.wt[S_GLASS] =
                    s.base * (s.multi ? glass_energy_multiplier(s.rough * s.rough, sat(dot(q.wi, cl.n_spec)),
                                                                cl.glass_eta, f3(1.f))
                                      : f3(1.f));
            }
            if (!(info.features & PROJECT_NO_WALK) && s.scatter.w > 0.f && !scatter_surface(hit, s, q, cl, tp, rng))
                break;
            bool single = info.features & PROJECT_ONE_DRAW;
            // A delta interface (e.g. a pane) cannot connect to a light.
            // For paired proposals, keep the camera distribution and split
            // the clamp at the first surface that can sample light. Only a
            // continuous sample has lowered min_pdf from its initial value.
            uniform = (info.flags & 64u) && (!depth || (!single && min_pdf == no_continuous_sample));
            for (unsigned index = 0; index < (single ? 1u : 2u); ++index) {
                unsigned light = single ? unsigned(!info.lamps) : index;
                if (!(light ? info.emitters : info.lamps)) continue;
                float4 u = next4(rng);
                if (mixed_draw()) {
                    light = unsigned(u.x >= .5f);
                    u.x = 2.f * u.x - float(light);
                    ++rng.group; // Keep subsequent BSDF dimensions aligned with two draws.
                }
                ProjectLight l = light ? draw_emitter(q.p, depth, u, window) : draw_lamp(q.p, depth, u, uniform);
                if (mixed_draw()) {
                    l.energy *= 2.f;
                    l.pdf *= .5f;
                }
                if (is_zero(l.energy)) continue;
                if (!(l.mask & 14u) || (s.translucent && !(l.mask & 8u))) continue;
                float4 f = project_eval(cl, s, q.wi, l.dir);
                if ((l.mask & 14u) != 14u) {
                    // Retain the full sampling PDF. Visibility affects radiance
                    // alone, so the competing light hit keeps the same weight.
                    if (s.hair || s.beckmann || s.velvet || s.translucent) {
                        unsigned bit = s.hair ? (s.azimuth > 0.f ? 4u : 8u) : s.beckmann ? 4u : s.velvet ? 2u : 8u;
                        if (!(l.mask & bit)) continue;
                    } else {
                        float3 visible = f3(0.f);
                        bool trans = dot(cl.ng, l.dir) < 0.f;
#pragma unroll
                        for (int i = 0; i < N_SLOTS; ++i) {
                            unsigned bit = trans ? 8u : i == S_DIFF ? 2u : 4u;
                            if ((l.mask & bit) && cl.sw[i] > 0.f) visible += xyz(eval_slot(cl, i, q.wi, l.dir, trans));
                        }
                        if (s.diffuse_sigma >= 1.e-5f && (l.mask & 2u))
                            visible += rough_diffuse_delta(cl, s, q.wi, l.dir);
                        f = f4(visible, f.w);
                    }
                }
                if (is_zero(xyz(f))) continue;
                float3 contribution = tp * xyz(f) * l.energy * (l.pdf > 0.f ? power_mis(l.pdf, f.w) : 1.f);
                if (l.shadow) {
                    float3 org = shift_origin(q.p, q.ng, l.dir);
                    float limit = l.distance - dot(org - q.p, l.dir) - fmaxf(.00001f, l.distance * 1.e-5f);
                    contribution *= visibility(org, l.dir, limit, depth, window);
                }
                float limit = cam[8][depth ? 1 : 0];
                if (!single && uniform) limit *= .5f;
                radiance += project_clamp(contribution, limit);
            }
            if (depth >= unsigned(cam[6][0])) break;
            if (!project_sample(cl, s, q.wi, next4(rng), wo, f, pdf, label)) break;
            if (s.translucent) {
                wo = -wo;
                label = L_TRANSMIT;
            }
        }
        if (++counts[label] > unsigned(cam[6][label + 1])) break;
        tp *= f / pdf;
        if (!finite3(tp) || maxc(tp) < 1.e-7f) break;
        if (++depth >= 3) {
            float survive = clampf(sqrtf(maxc(tp)), .05f, 1.f);
            if (next1(rng) >= survive) break;
            tp *= 1.f / survive;
        }
        if (!delta) min_pdf = fminf(min_pdf, pdf);
        previous = delta ? 0.f : pdf;
        mask = label == L_DIFFUSE ? 2 : label == L_GLOSSY ? 4 : 8;
        ray = mask == 2 ? 36 : mask == 4 ? 40 : 64;
        d = wo;
        o = shift_origin(q.p, q.ng, d);
        start = 0;
        end = 1.e20f;
    }
    return f4(radiance, sat(coverage));
}
extern "C" __global__ void __raygen__project() {
    uint3 id = optixGetLaunchIndex();
    unsigned x = id.x, y = id.y + project.first;
    const auto &info = project.info;
    // Swap two lane bits with two band-local row bits so groups of 32
    // cover 8 x 4 pixels. Permute only complete 32 x 4 rectangles within
    // this launch. Edge pixels stay put, even on the last cropped band.
    // Film, lens and sampler all use the same remapped coordinates.
    if ((info.features & PROJECT_ONE_DRAW) && (id.y | 3u) < project.rows && (id.x | 31u) < info.width) {
        unsigned dx = id.x & 31u, dy = id.y & 3u;
        x = x - dx + (dx & 7u) + 8u * dy;
        y = y - dy + dx / 8u;
    }
    unsigned pixel = y * info.width + x;
    float4 *buf = reinterpret_cast<float4 *>(project.film);
    float4 *film = buf + pixel * info.planes;
    float4 *guide = info.guides ? buf + info.width * info.height * info.planes + pixel * 2 : nullptr;
    if (!project.sample) {
        for (unsigned i = 0; i < info.planes; i++)
            film[i] = {};
        if (info.planes > 3) film[1].w = 1.e10f;
        if (guide) {
            guide[0] = {};
            guide[1] = {};
        }
    }
    // Film indexing is local. Match rays, random numbers and texture
    // differentials to the same pixels in an uncropped render.
    x += info.left;
    y += info.top;
    Sampler rng = sampler_new(x, y, info.seed, project.sample);
    film[0] += project_path(x, y, rng, film, guide, project.sample == 0);
}
