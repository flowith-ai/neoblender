// Interpreter for a bounded subset of material_nodes.rs. Program offsets are
// in float4s, image offsets in 256-row pages. No project code is compiled.
#pragma once

struct ProjectHit {
    unsigned inst, prim;
    float t, u, v;
};
struct SurfacePoint {
    float3 p, local, n, ng, wi, uv, tangent, bitangent, bary, du, dv;
    float4 strand, color;
    float pixel;
    bool back;
};

NB_INLINE float3 direction(const float *a, float3 v) {
    return v3(a) * v.x + v3(a + 3) * v.y + v3(a + 6) * v.z;
}
NB_INLINE float3 position(const float *a, float3 p) {
    return direction(a, p) + v3(a + 9);
}

NB_INLINE ProjectMesh project_mesh(unsigned inst) {
    return project.buf.mesh[unsigned(project.buf.instance[inst].a[12])];
}

// The same camera differential and tangent plane as Metal's instanced
// NodePoint. Pixel size depends on the hit, even across transparent sheets.
NB_INLINE float project_pixel(float3 p) {
    const auto &c = project.info.camera;
    float dx = (c[4][2] - c[4][0]) / project.info.full_width, dy = (c[4][3] - c[4][1]) / project.info.full_height;
    if (project.info.flags & 1) return .5f * (dx + dy);
    float3 d = p - v3(c[0]);
    float3 v = f3(dot(d, v3(c[2])), dot(d, v3(c[3])), dot(d, v3(c[1])));
    float3 center = v / fmaxf(1.e-6f, fabsf(v.z));
    float3 axis = safe_normalize(center);
    return .5f * length(v) *
           (length(axis - safe_normalize(center + f3(dx, 0, 0))) +
            length(axis - safe_normalize(center + f3(0, dy, 0))));
}
NB_INLINE float3 bump_x(float3 ng) {
    float3 v = cross(f3(1.f), ng);
    return safe_normalize(is_zero(v) ? cross(f3(-1, 1, 1), ng) : v);
}
NB_INLINE float3 local_delta(const float *a, float3 v) {
    float3 x = v3(a), y = v3(a + 3), z = v3(a + 6), u = cross(y, z);
    float det = dot(x, u);
    return f3(dot(u, v), dot(cross(z, x), v), dot(cross(x, y), v)) / copysignf(fmaxf(1.e-30f, fabsf(det)), det);
}
NB_INLINE SurfacePoint project_point(ProjectHit h, float3 p, float3 wi, const ProjectMesh &m) {
    SurfacePoint q = {};
    q.p = p;
    q.wi = wi;
    q.pixel = project_pixel(p);
    const float *a = project.buf.instance[h.inst].a;
    if (m.stride) {
        unsigned strand = h.prim / (m.stride - 3), k = m.base + h.prim + 3 * strand + 1;
        const float4 *v = reinterpret_cast<const float4 *>(project.buf.points) + k;
        const float *r = project.buf.roots + 8 * (m.channel + strand);
        // The snapshot includes one tangent control at either end. Interpolate
        // position and radius with the same cubic basis as the built-in IS.
        float4 va = (v[1] - v[-1]) * .5f, vb = (v[2] - v[0]) * .5f;
        float4 c = (v[1] - v[0]) * 3.f - va * 2.f - vb, d = (v[0] - v[1]) * 2.f + va + vb;
        float4 point = v[0] + (va + (c + d * h.u) * h.u) * h.u;
        float4 deriv = va + (c * 2.f + d * (3.f * h.u)) * h.u;
        q.local = xyz(point);
        float3 tangent = direction(a, xyz(deriv));
        q.tangent = safe_normalize(tangent);
        float3 delta = p - position(a, q.local);
        float slope = deriv.w / fmaxf(1.e-8f, length(tangent));
        float3 radial = delta - q.tangent * dot(delta, q.tangent);
        q.n = q.ng = safe_normalize(safe_normalize(radial) - q.tangent * slope);
        if (dot(q.n, wi) < 0.f) q.n = q.ng = -q.n;
        q.bitangent = cross(q.n, q.tangent);
        q.uv = f3(r[0], r[1], 0);
        q.color = (m.flags & 4u) ? f4(q.uv, 1) : f4(v3(r + 4), r[7]);
        q.strand =
            make_float4(mixf(project.buf.arcs[k], project.buf.arcs[k + 1], h.u), r[2], 2 * point.w,
                        r[3] < 0.f ? float(hash_uint3(unsigned(-r[3]) - 1u - 4u, 0u - 4u, 0u - 4u)) / 4294967295.f
                                   : to_unit(hash_u32(unsigned(r[3]))));
        return q;
    }
    const float *v = project.buf.corners + 8 * (m.base + 3 * h.prim);
    q.bary = f3(1.f - h.u - h.v, h.u, h.v);
    float3 w = q.bary;
    q.local = v3(v) * w.x + v3(v + 8) * w.y + v3(v + 16) * w.z;
    q.p = position(a, q.local);
    q.uv = f3(v[6] * w.x + v[14] * w.y + v[22] * w.z, v[7] * w.x + v[15] * w.y + v[23] * w.z, 0);
    float3 e = direction(a, v3(v + 8) - v3(v)), f = direction(a, v3(v + 16) - v3(v));
    float3 u0 = cross(v3(a + 3), v3(a + 6)), u1 = cross(v3(a + 6), v3(a)), u2 = cross(v3(a), v3(a + 3));
    float sign = dot(v3(a), u0) < 0.f ? -1.f : 1.f;
    q.ng = safe_normalize(cross(e, f)) * sign;
    q.back = dot(q.ng, wi) < 0.f;
    if (q.back) {
        q.ng = -q.ng;
        sign = -sign;
    }
    float3 n = v3(v + 3) * w.x + v3(v + 11) * w.y + v3(v + 19) * w.z;
    q.n = safe_normalize(u0 * n.x + u1 * n.y + u2 * n.z) * sign;
    if (dot(q.n, wi) <= 0.f || is_zero(n)) q.n = q.ng;
    float det = (v[14] - v[6]) * (v[23] - v[7]) - (v[15] - v[7]) * (v[22] - v[6]);
    make_frame(q.n, q.tangent, q.bitangent);
    if (fabsf(det) > 1.e-14f) {
        q.du = (e * (v[23] - v[7]) - f * (v[15] - v[7])) / det;
        q.dv = (f * (v[14] - v[6]) - e * (v[22] - v[6])) / det;
        q.tangent = safe_normalize(q.du - q.n * dot(q.du, q.n));
        q.bitangent = cross(q.n, q.tangent);
        if (dot(q.bitangent, q.dv) < 0) q.bitangent = -q.bitangent;
    }
    return q;
}

NB_INLINE float sat(float v) {
    return clampf(v, 0.f, 1.f);
}
NB_INLINE float frac1(float x) {
    return x - floorf(x);
}
NB_INLINE float div0(float a, float b) {
    return b != 0.f ? a / b : 0.f;
}
NB_INLINE float3 divide3(float3 a, float3 b) {
    return f3(div0(a.x, b.x), div0(a.y, b.y), div0(a.z, b.z));
}
NB_INLINE float smooth01(float f) {
    f = sat(f);
    return f * f * (3.f - 2.f * f);
}
NB_INLINE int tile_index(int x, int n, unsigned mode) {
    if ((mode & 3) == 0) return (x % n + n) % n;
    if ((mode & 3) == 2) {
        x = (x % (2 * n) + 2 * n) % (2 * n);
        return x >= n ? 2 * n - 1 - x : x;
    }
    return max(0, min(n - 1, x));
}
NB_INLINE float4 project_texel(const float4 *table, int w, int h, int x, int y, unsigned mode) {
    if ((mode & 3) == 3 && (x < 0 || y < 0 || x >= w || y >= h)) return f4(f3(0.f), 0.f);
    unsigned i = tile_index(x, w, mode) + unsigned(w) * tile_index(y, h, mode);
    if ((mode & 128) == 0) return table[i];
    uchar4 v = reinterpret_cast<const uchar4 *>(table)[i];
    return make_float4(v.x, v.y, v.z, v.w) * (1.f / 255.f);
}
NB_INLINE float decode_channel(float a) {
    return a <= .04045f ? a / 12.92f : powf((a + .055f) / 1.055f, 2.4f);
}
NB_INLINE void project_cubic(float t, float w[4]) {
    float u = 1.f - t;
    w[0] = u * u * u / 6.f;
    w[1] = (4.f - 6.f * t * t + 3.f * t * t * t) / 6.f;
    w[2] = (4.f - 6.f * u * u + 3.f * u * u * u) / 6.f;
    w[3] = t * t * t / 6.f;
}
NB_INLINE float3 project_image(float3 uv, float4 img, unsigned mode) {
    const float4 *table = reinterpret_cast<const float4 *>(project.buf.atlas) + 256u * unsigned(img.x);
    int w = int(img.y), h = int(img.z);
    float ux = clampf(uv.x, -16384, 16384) * w - .5f, uy = clampf(uv.y, -16384, 16384) * h - .5f;
    int x = int(floorf(ux)), y = int(floorf(uy));
    float4 v;
    if (mode & 4)
        v = project_texel(table, w, h, int(floorf(ux + .5f)), int(floorf(uy + .5f)), mode);
    else if (mode & 256u) {
        float wx[4], wy[4];
        project_cubic(ux - x, wx);
        project_cubic(uy - y, wy);
        v = f4(f3(0.f), 0.f);
        for (int j = 0; j < 4; ++j)
            for (int i = 0; i < 4; ++i)
                v += project_texel(table, w, h, x + i - 1, y + j - 1, mode) * (wx[i] * wy[j]);
    } else {
        float tx = ux - x, ty = uy - y;
        v = (project_texel(table, w, h, x, y, mode) * (1 - tx) + project_texel(table, w, h, x + 1, y, mode) * tx) *
                (1 - ty) +
            (project_texel(table, w, h, x, y + 1, mode) * (1 - tx) +
             project_texel(table, w, h, x + 1, y + 1, mode) * tx) *
                ty;
    }
    if (mode & 16) return f3(v.w);
    float3 c = xyz(v);
    if ((mode & 32) && v.w > 0) c = c / v.w;
    return (mode & 64) ? f3(decode_channel(c.x), decode_channel(c.y), decode_channel(c.z)) : c;
}
// Match the per-face orientation and blend weights of node_box_weights.
NB_INLINE float3 project_box(float3 n, float blend) {
    n = max3(n, -n);
    n = n / fmaxf(n.x + n.y + n.z, 1.e-9f);
    float axis[3] = {n.x, n.y, n.z}, w[3] = {};
    float limit = .5f * (1.f + blend);
    for (int i = 0; i < 3; i++) {
        int j = (i + 1) % 3, k = (i + 2) % 3;
        if (axis[i] > limit * (axis[i] + fmaxf(axis[j], axis[k]))) {
            w[i] = 1.f;
            return v3(w);
        }
    }
    if (blend == 0.f) return f3(1, 0, 0);
    for (int i = 0; i < 3; i++) {
        int j = (i + 1) % 3, k = (i + 2) % 3;
        if (axis[k] < (1.f - limit) * (axis[i] + axis[j])) {
            w[i] = sat((axis[i] / (axis[i] + axis[j]) + limit - 1.f) / blend);
            w[j] = 1.f - w[i];
            return v3(w);
        }
    }
    return (n * (2.f - limit) + f3(limit - 1.f)) / blend;
}
// Channel offsets are part of the noise field, including when a texture
// drives a transparent layer. Keep the 2-input seed used by node_offset.
NB_INLINE float project_offset_component(float seed, float lane) {
    unsigned c = 0xdeadbeefu + 21u, a = c + __float_as_uint(seed), b = c + __float_as_uint(lane);
    c = (c ^ b) - rotl(b, 14);
    a = (a ^ c) - rotl(c, 11);
    b = (b ^ a) - rotl(a, 25);
    c = (c ^ b) - rotl(b, 16);
    a = (a ^ c) - rotl(c, 4);
    b = (b ^ a) - rotl(a, 14);
    c = (c ^ b) - rotl(b, 24);
    return 100.f + float(c) * (100.f / 4294967295.f);
}
NB_INLINE float3 project_offset(float seed) {
    return f3(project_offset_component(seed, 0.f), project_offset_component(seed, 1.f),
              project_offset_component(seed, 2.f));
}
NB_INLINE float3 rotate_map(unsigned mode, float3 v, float3 loc, float3 angle, float3 scale) {
    float3 a = f3(cosf(angle.x), cosf(angle.y), cosf(angle.z)), b = f3(sinf(angle.x), sinf(angle.y), sinf(angle.z));
    float3 x = f3(a.z * a.y, b.z * a.y, -b.y),
           y = f3(a.z * b.y * b.x - b.z * a.x, b.z * b.y * b.x + a.z * a.x, a.y * b.x);
    float3 z = cross(x, y);
    if (mode == 1) return divide3(f3(dot(v - loc, x), dot(v - loc, y), dot(v - loc, z)), scale);
    v = mode == 3 ? divide3(v, scale) : v * scale;
    float3 p = x * v.x + y * v.y + z * v.z;
    return mode == 3 ? safe_normalize(p) : mode == 0 ? p + loc : p;
}
// PCG3D as used by node_cell_jitter in material_nodes.metal. The
// intermediate xor is an arithmetic shift, including for negative cells.
NB_INLINE float3 cell_jitter(float3 cell) {
    unsigned x = unsigned(int(cell.x)) * 1664525u + 1013904223u, y = unsigned(int(cell.y)) * 1664525u + 1013904223u,
             z = unsigned(int(cell.z)) * 1664525u + 1013904223u;
    for (int i = 0; i < 2; i++) {
        x += y * z;
        y += z * x;
        z += x * y;
        if (!i) {
            x ^= int(x) >> 16;
            y ^= int(y) >> 16;
            z ^= int(z) >> 16;
        }
    }
    return f3(float(x & 0x7fffffffu), float(y & 0x7fffffffu), float(z & 0x7fffffffu)) / 2147483647.f;
}
NB_INLINE float3 cell_offset(int k) {
    return f3(float(k % 3 - 1), float(k / 3 % 3 - 1), float(k / 9 - 1));
}
NB_COLD float3 project_cells(float3 p, float scale, float randomness, unsigned mode) {
    float3 origin = f3(floorf(p.x), floorf(p.y), floorf(p.z)), delta = p - origin;
    float first = NB_INF, second = NB_INF, jitter = sat(randomness);
    float3 a = f3(0.f), b = f3(0.f);
    for (int k = 0; k < 27; ++k) {
        float3 d = cell_offset(k);
        float3 diff = delta - (d + cell_jitter(origin + d) * jitter);
        float t = mode & 16 ? fabsf(diff.x) + fabsf(diff.y) + fabsf(diff.z) : length(diff);
        if (t < first) {
            second = first;
            b = a;
            first = t;
            a = d;
        } else if (t < second) {
            second = t;
            b = d;
        }
    }
    float3 cell = origin + (mode & 4 ? b : a);
    if (mode == 8 || mode == 9) {
        float3 center = cell_jitter(cell) * jitter, nearest = a + center - delta;
        float edge = NB_INF;
        for (int k = 0; k < 27; ++k) {
            if (k == 13) continue;
            float3 d = cell_offset(k);
            float3 axis = d + cell_jitter(cell + d) * jitter - center;
            if (mode == 9)
                edge = fminf(edge, .5f * length(axis));
            else if (dot(axis, axis) > 1.e-4f)
                edge = fminf(edge, dot(nearest + axis * .5f, safe_normalize(axis)));
        }
        return f3(edge);
    }
    if ((mode & 3) == 1) return cell_jitter(cell);
    if ((mode & 3) == 2) return (cell + cell_jitter(cell) * randomness) * div0(1.f, scale);
    return f3(mode & 4 ? second : first);
}
NB_INLINE float3 project_coord(unsigned mode, const float4 *g, const SurfacePoint &q, const float *inst, float width) {
    float3 shift = f3(0.f);
    if (mode >= 32) {
        float3 x = bump_x(q.ng);
        shift = (mode < 64 ? x : cross(q.ng, x)) * q.pixel * width;
    }
    float3 local = mode < 32 ? q.local : q.local + local_delta(inst, shift);
    switch (mode % 32) {
    case 0: {
        float3 s = xyz(g[4]), p = (local - xyz(g[3])) * s;
        return f3(s.x == 0 ? .5f : p.x, s.y == 0 ? .5f : p.y, s.z == 0 ? .5f : p.z);
    }
    case 1:
        return local;
    case 2: {
        if (mode < 32) return q.uv;
        float3 d = cross(q.du, q.dv);
        return q.uv + f3(dot(d, cross(shift, q.dv)), dot(d, cross(q.du, shift)), 0) / fmaxf(1.e-20f, dot(d, d));
    }
    case 3:
        return q.p + shift;
    case 4:
        return q.n;
    case 5:
        return q.ng;
    case 6:
        return q.wi;
    case 7:
        return f3(float(q.back));
    case 8:
        return q.tangent;
    case 9:
        return q.n * (2.f * dot(q.n, q.wi)) - q.wi;
    case 10:
        return v3(inst + 9);
    case 11:
        return xyz(g[5]);
    case 12:
        return f3(g[5].w);
    case 13:
        return f3(g[6].w);
    case 14:
        return f3(g[7].x);
    case 15:
        return f3(inst[14]);
    default:
        return q.n;
    }
}
NB_INLINE float scalar_math(unsigned code, float a, float b, float c) {
    switch (code & 127) {
    case 0:
        return a + b;
    case 1:
        return a - b;
    case 2:
        return a * b;
    case 3:
        return div0(a, b);
    case 4:
        return a * b + c;
    case 5:
        return a < 0 && floorf(b) != b ? 0.f : powf(a, b);
    case 6:
        return a > 0 && b > 0 ? div0(logf(a), logf(b)) : 0.f;
    case 7:
        return sqrtf(fmaxf(0, a));
    case 8:
        return a > 0 ? rsqrtf(a) : 0.f;
    case 9:
        return fabsf(a);
    case 10:
        return expf(a);
    case 11:
        return fminf(a, b);
    case 12:
        return fmaxf(a, b);
    case 13:
        return float(a < b);
    case 14:
        return float(a > b);
    case 15:
        return float((a > 0) - (a < 0));
    case 16:
        return float(fabsf(a - b) <= fmaxf(1.e-7f, c));
    case 17:
        return floorf(a + .5f);
    case 18:
        return floorf(a);
    case 19:
        return ceilf(a);
    case 20:
        return truncf(a);
    case 21:
        return frac1(a);
    case 22:
        return b != 0 ? fmodf(a, b) : 0.f;
    default:
        return a;
    }
}
NB_INLINE float3 project_mix(unsigned mode, float t, float3 x, float3 y) {
    if (mode & 32) t = sat(t);
    switch (mode & 31) {
    case 1:
        y = x + y;
        break;
    case 2:
        y = x * y;
        break;
    case 3:
        y = x - y;
        break;
    case 4:
        y = x + y - x * y;
        break;
    case 5:
        y = divide3(x, y);
        break;
    case 6:
        y = max3(x - y, y - x);
        break;
    case 7:
        y = min3(x, y);
        break;
    case 8:
        y = max3(x, y);
        break;
    case 9: {
        float3 a = x * y * 2.f, b = f3(1.f) - (f3(1.f) - x) * (f3(1.f) - y) * 2.f;
        y = f3(x.x < .5f ? a.x : b.x, x.y < .5f ? a.y : b.y, x.z < .5f ? a.z : b.z);
        break;
    }
    case 10:
        return clamp3(x / max3(f3(1.f) - y * t, f3(1.e-8f)), 0.f, 1.f);
    case 11:
        return clamp3(f3(1.f) - (f3(1.f) - x) / max3(f3(1.f - t) + y * t, f3(1.e-8f)), 0.f, 1.f);
    case 12:
        y = x + y * 2.f - f3(1.f);
        break;
    case 13:
        y = (f3(1.f) - x) * y * x + x * (x + y - x * y);
        break;
    }
    float3 p = mix3(x, y, t);
    return mode & 64 ? clamp3(p, 0, 1) : p;
}
NB_INLINE float hue_val(float h) {
    return sat(fabsf(frac1(h) * 6.f - 3.f) - 1.f);
}
NB_INLINE float3 project_hsv(float hue, float satmul, float val, float factor, float3 rgb) {
    float hi = maxc(rgb), span = hi + maxc(-rgb);
    float angle = span == 0.f   ? 0.f
                  : hi == rgb.x ? (rgb.y - rgb.z) / span
                  : hi == rgb.y ? 2.f + (rgb.z - rgb.x) / span
                                : 4.f + (rgb.x - rgb.y) / span;
    float h = angle / 6.f + hue - .5f;
    float3 p = f3(hue_val(h), hue_val(h + 2.f / 3), hue_val(h + 1.f / 3));
    return max3(f3(0.f), mix3(rgb, mix3(f3(1.f), p, sat(satmul * div0(span, hi))) * (val * hi), factor));
}
NB_INLINE float3 project_sky(float3 dir, const float4 *r) {
    dir = safe_normalize(dir);
    float ct = fmaxf(dir.z, .001f), cg = clampf(dot(dir, xyz(r[0])), -1.f, 1.f);
    float3 g = xyz(r[9]), den = max3(f3(1.f) + g * g - g * (2.f * cg), f3(1.e-8f));
    float3 mie = f3(1.f + cg * cg) / (den * sqrt3(den));
    float3 grad = f3(1.f) + xyz(r[1]) * exp3(xyz(r[2]) / (ct + .01f));
    float3 v = grad * xyz(r[10]) *
               (xyz(r[3]) + xyz(r[4]) * exp3(xyz(r[5]) * acosf(cg)) + xyz(r[6]) * (cg * cg) + xyz(r[7]) * mie +
                xyz(r[8]) * sqrtf(ct));
    return max3(f3(0.f), f3(dot(v, f3(3.240970f, -1.537383f, -.498611f)), dot(v, f3(-.969244f, 1.875968f, .041555f)),
                            dot(v, f3(.055630f, -.203977f, 1.056972f))));
}
NB_INLINE float4 value_at(const float4 *values, unsigned prim, float3 w) {
    const float4 *v = values + 3 * prim;
    return v[0] * w.x + v[1] * w.y + v[2] * w.z;
}
struct Surface {
    float3 base, n, coat_normal, emission, pass, diffuse;
    float spec_level, surface_mass, diffuse_sigma, diffuse_weight;
    float3 fiber;
    float azimuth, offset;
    bool hair;
    float rough, metal, eta, trans, coat, coat_rough, weight, holdout;
    bool translucent, glossy, beckmann, multi, velvet, glass, refract;
    float4 scatter;
};

// Bits correspond to mark_dependencies in project/native.rs. Full hits
// always run the unfiltered program.
enum ProjectQuery : unsigned { FULL = 0, SHADOW = 1, EMISSION = 2 };
// The checked graph is topologically sorted. Evaluate once per hit and
// sample one closure from the weighted sum; transparent shadow queries
// instead use the sum of null components.
NB_COLD Surface project_surface(ProjectHit hit, const SurfacePoint &q, unsigned ray, unsigned depth, float draw,
                                float2 window, ProjectQuery query = FULL) {
    ProjectMesh m = project_mesh(hit.inst);
    const float *inst = project.buf.instance[hit.inst].a;
    const float4 *g = reinterpret_cast<const float4 *>(project.buf.nodes) + m.shader;
    const float4 *op = g + 12;
    float4 regs[192];
    for (unsigned i = 0; i < unsigned(g[11].x); i++) {
        const float4 *r = op + 4;
        unsigned code = unsigned(op[0].x), mode = unsigned(op[0].y), len = unsigned(op[0].z);
        const float *in = reinterpret_cast<const float *>(op + 1);
        bool skip = (unsigned(op->w) & query) != 0;
        op = r + len;
        if (skip) continue;
        if (code == 0) {
            regs[i] = *r;
            continue;
        }
#define ARG(k) regs[unsigned(in[k])]
        float3 a = xyz(ARG(0)), b = xyz(ARG(1)), c = xyz(ARG(2)), d = xyz(ARG(3));
        float3 v = a;
        switch (code) {
        case 1:
            v = project_coord(mode, g, q, inst, len ? r[0].x : .1f);
            break;
        case 2:
            v = f3(mode ? lum3(a) : avg3(a));
            break;
        case 3:
            v = f3(a.x * (mode ? sat(b.x) : 1.f - sat(b.x)));
            break;
        case 4: {
            float s = scalar_math(mode, a.x, b.x, c.x);
            v = f3(mode & 128 ? sat(s) : s);
            break;
        }
        case 5:
            switch (mode) {
            case 0:
                v = a + b;
                break;
            case 1:
                v = a - b;
                break;
            case 2:
                v = a * b;
                break;
            case 3:
                v = divide3(a, b);
                break;
            case 4:
                v = a * b + c;
                break;
            case 5:
                v = cross(a, b);
                break;
            case 6:
                v = b * div0(dot(a, b), dot(b, b));
                break;
            case 7:
                v = a - safe_normalize(b) * (2.f * dot(a, safe_normalize(b)));
                break;
            case 8:
                v = f3(dot(a, b));
                break;
            case 9:
                v = f3(length(a - b));
                break;
            case 10:
                v = f3(length(a));
                break;
            case 11:
                v = a * d.x;
                break;
            case 12:
                v = safe_normalize(a);
                break;
            case 13:
                v = max3(a, -a);
                break;
            case 14:
                v = min3(a, b);
                break;
            case 15:
                v = max3(a, b);
                break;
            }
            break;
        case 6:
            v = project_mix(mode, a.x, b, c);
            break;
        case 7:
            v = f3(mode == 0 ? a.x : mode == 1 ? a.y : mode == 2 ? a.z : ARG(0).w);
            break;
        case 8:
            v = f3(a.x, b.x, c.x);
            break;
        case 9:
            v = rotate_map(mode, a, b, c, d);
            break;
        case 10: {
            float4 value = r[1];
            for (unsigned j = 2; j < len; j += 2) {
                float f = sat(div0(a.x - r[j - 2].x, r[j].x - r[j - 2].x));
                if ((mode & 3) == 1) f = float(a.x >= r[j].x);
                if ((mode & 3) == 2) f = smooth01(f);
                value = r[j - 1] * (1.f - f) + r[j + 1] * f;
                if (a.x < r[j].x) break;
            }
            v = mode & 4 ? f3(value.w) : xyz(value);
            break;
        }
        case 11: {
            float mu = sat(fabsf(dot(safe_normalize(b), q.wi))), blend = clampf(a.x, 0, .99999f);
            float eta = mode ? 1.f / (1.f - blend) : fmaxf(a.x, .00001f);
            v = f3(mode == 2 ? 1.f - powf(mu, blend < .5f ? 2.f * blend : .5f / (1.f - blend))
                             : fresnel_dielectric(mu, q.back ? 1.f / eta : eta).x);
            break;
        }
        case 12:
        case 42: {
            float4 x = q.color;
            if (code == 12)
                x = value_at(g + unsigned(g[11].z), hit.prim, q.bary);
            else if (!m.stride)
                x = value_at(reinterpret_cast<const float4 *>(project.buf.channels) + m.channel +
                                 (mode / 8) * m.count * 3,
                             hit.prim, q.bary);
            else if (m.channels > 1) {
                unsigned strand = hit.prim / (m.stride - 3);
                x = reinterpret_cast<const float4 *>(
                    project.buf.channels)[m.strand_start + strand * m.channels + mode / 8];
            }
            unsigned field = mode % 8;
            v = field == 3 ? f3(x.w) : (field == 2 || field == 4) ? f3(avg3(xyz(x))) : xyz(x);
            break;
        }
        case 13: {
            float3 x = bump_x(q.ng), y = cross(q.ng, x);
            float3 du = cross(y, d), dv = cross(d, x);
            float det = dot(x, du) * q.pixel * (len ? r[0].x : .1f);
            if (fabsf(det) < 1.e-12f) {
                v = d;
                break;
            }
            float3 grad = (du * (b.x - a.x) + dv * (c.x - a.x)) / det;
            float amount = ARG(5).x * (mode & 1 ? -1.f : 1.f);
            if (mode & 2) amount *= length(f3(dot(xyz(g[8]), q.n), dot(xyz(g[9]), q.n), dot(xyz(g[10]), q.n)));
            v = safe_normalize(mix3(d, safe_normalize(d - grad * amount), sat(ARG(4).x)));
            break;
        }
        case 14: {
            float3 n = a * 2.f - f3(1.f);
            float strength = fmaxf(0, b.x);
            v = safe_normalize(mode ? mix3(q.n, n, strength)
                                    : q.n * mixf(1.f, n.z, sat(strength)) +
                                          (q.tangent * n.x + q.bitangent * n.y) * strength);
            break;
        }
        case 15:
            if (mode & 8u) {
                // With the world normal, the transpose of the placement's
                // linear part recovers the normal in texture space.
                float3 n = f3(dot(v3(inst), q.n), dot(v3(inst + 3), q.n), dot(v3(inst + 6), q.n));
                float3 w = project_box(n, r->w);
                v = f3(0.f);
                if (w.x > 0) v += project_image(f3(n.x < 0 ? 1.f - a.y : a.y, a.z, 0), *r, mode) * w.x;
                if (w.y > 0) v += project_image(f3(n.y > 0 ? 1.f - a.x : a.x, a.z, 0), *r, mode) * w.y;
                if (w.z > 0) v += project_image(f3(n.z > 0 ? 1.f - a.y : a.y, a.x, 0), *r, mode) * w.z;
            } else
                v = project_image(a, *r, mode);
            break;
        case 16:
            v = f3(mode == 1   ? sat(a.x) * sat(a.x)
                   : mode == 3 ? sat(.5f * (a.x + a.y))
                   : mode == 4 ? atan2f(a.y, a.x) / TAU_F + .5f
                   : mode == 2 ? smooth01(a.x)
                   : mode == 6 ? sat(1.f - length(a))
                   : mode == 5 ? powf(sat(1.f - length(a)), 2.f)
                               : sat(a.x));
            break;
        case 17: {
            float3 p = a * b.x;
            float t = float((int(floorf(p.x)) ^ int(floorf(p.y)) ^ int(floorf(p.z))) & 1);
            v = mode ? mix3(d, c, t) : f3(t);
            break;
        }
        case 18:
        case 44:
        case 48: {
            float3 x = a * b.x;
            if (code == 18 && ARG(5).x != 0.f)
                x += f3(snoise_3d(x + project_offset(0)), snoise_3d(x + project_offset(1)),
                        snoise_3d(x + project_offset(2))) *
                     ARG(5).x;
            float det = clampf(c.x, 0.f, 15.f), rough = fmaxf(0.f, d.x), lac = ARG(4).x;
            if (code == 18 && (mode & 2u)) {
                v = f3(0.f);
                float amp = 1.f;
                for (int i = 0; i <= int(ceilf(det)); i++) {
                    float3 z = f3(snoise_3d(x));
                    if (mode & 1u) {
                        z.y = snoise_3d(x + project_offset(3));
                        z.z = snoise_3d(x + project_offset(4));
                    }
                    v += z * (amp * sat(det + 1.f - i));
                    x = x * lac;
                    amp *= rough;
                }
                break;
            }
            float f = noise_fbm(x, det, rough, lac);
            v = mode & 1 ? f3(f, noise_fbm(x + project_offset(3), det, rough, lac),
                              noise_fbm(x + project_offset(4), det, rough, lac))
                         : f3(f);
            if (code == 44) v = f3(1.f - fabsf(2.f * f - 1.f));
            break;
        }
        case 19:
        case 45: {
            v = project_cells(a * b.x, b.x, c.x, mode);
            break;
        }
        case 20:
            v = f3(wave_sin(mode & 8 ? 0 : 1, a * b.x, c.x, d.x, ARG(4).x, ARG(5).x));
            break;
        case 22: {
            float3 t = a * ARG(4).x;
            float row = floorf(t.y * 4.f);
            bool grout = frac1(2.f * t.x + .5f * row) < .05f || frac1(4.f * t.y) < .1f;
            v = mode ? f3(float(grout)) : grout ? d : mix3(b, c, .5f);
            break;
        }
        case 23:
        case 51:
            v = f3(to_unit(hash_uint3(__float_as_uint(a.x), __float_as_uint(a.y), __float_as_uint(a.z))));
            break;
        case 24: {
            float3 x = clamp3(b, 0, 1) * 256.f;
            int u = min(int(x.x), 255), y = min(int(x.y), 255), z = min(int(x.z), 255);
            v = mix3(b,
                     f3(mixf(r[u].x, r[u + 1].x, x.x - u), mixf(r[y].y, r[y + 1].y, x.y - y),
                        mixf(r[z].z, r[z + 1].z, x.z - z)),
                     a.x);
            break;
        }
        case 25:
            v = project_hsv(a.x, b.x, c.x, d.x, xyz(ARG(4)));
            break;
        case 26:
            regs[i] = f4(max3(f3(0.f), a * b.x), sat(c.x));
            continue;
        case 27:
            v = max3(f3(0.f), a * (1.f + c.x) + f3(b.x - .5f * c.x));
            break;
        case 28:
            v = b.x == 0 ? f3(1.f)
                         : f3(a.x > 0 ? powf(a.x, b.x) : a.x, a.y > 0 ? powf(a.y, b.x) : a.y,
                              a.z > 0 ? powf(a.z, b.x) : a.z);
            break;
        case 29:
            v = d + divide3(a - b, c - b) * (xyz(ARG(4)) - d);
            break;
        case 30:
            v = max3(b, min3(a, c));
            break;
        case 32: {
            float3 delta = q.p - v3(project.info.camera[0]);
            float3 view = f3(dot(delta, v3(project.info.camera[2])), dot(delta, v3(project.info.camera[3])),
                             dot(delta, v3(project.info.camera[1])));
            v = mode == 0 ? safe_normalize(view) : f3(mode == 1 ? view.z : length(view));
            break;
        }
        case 33: {
            float d2 = hit.t * hit.t;
            v = f3(a.x * (mode == 0 ? 1.f : mode == 1 ? hit.t : d2) * (b.x > 0.f ? div0(d2, d2 + b.x) : 1.f));
            break;
        }
        case 36:
            v = f3(mode < 8 ? float((ray >> mode) & 1) : mode == 8 ? hit.t : float(depth));
            break;
        case 40:
            v = mode == 4 ? q.n
                          : f3(mode == 0   ? float(m.stride != 0)
                               : mode == 1 ? q.strand.x
                               : mode == 2 ? q.strand.y
                               : mode == 3 ? q.strand.z
                                           : q.strand.w);
            break;
        case 41:
            v = f3(window.x, window.y, 0);
            break;
        case 43:
            v = project_sky(a, r);
            break;
        case 46:
            v = b + rotate_map(2, a - b, f3(0.f), c, f3(1.f));
            break;
        case 47: {
            float3 n = safe_normalize(a * 2.f - f3(1.f));
            v = f3(.5f - atan2f(n.x, n.y) / TAU_F, 1.f - acosf(clampf(n.z, -1, 1)) / PI_F, 0);
            break;
        }
        }
        regs[i] = f4(v, 1.f);
#undef ARG
    }
    Surface s = {};
    s.n = q.n;
    const float4 *leaves = op;
    // A diffuse reflection sets both Is Diffuse Ray and Is Reflection Ray.
    // Suppress disabled caustic lobes before selection, including the fused
    // evaluation below. A transparent continuation keeps its ray flags.
    bool reflective = ray != 36u || project.info.camera[8][2] > 0.f;
    bool refractive = ray != 36u || project.info.camera[8][3] > 0.f;
    // Refraction is a transmission-only closure. Its companion mirror
    // gets its own weight from the graph. Thinning that mirror by tint
    // makes rare hits exceed the sample clamp even after PDF compensation.
    // Glass already contains both Fresnel branches and stays independent.
    bool thin_mirror = g[11].y > 1.f && !(m.flags & 64u);
    float total = 0.f;
    const float *choice = nullptr;
    bool mapped = false;
    unsigned kind = 0;
    for (unsigned i = 0; i < unsigned(g[11].y); ++i, op += 8) {
        unsigned k = unsigned(op->x);
        const float *in = reinterpret_cast<const float *>(op + 1);
#define SOCKET(k) regs[unsigned(in[k])]
        if (query == SHADOW) {
            if (k == 6)
                s.pass += max3(f3(0.f), xyz(SOCKET(1))) * fmaxf(0.f, SOCKET(0).x);
            else if (k == 0)
                s.pass += f3(fmaxf(0.f, SOCKET(0).x) * (1.f - sat(SOCKET(7).x)));
            else if (k >= 11 && k <= 13)
                s.pass += f3(fmaxf(0.f, SOCKET(0).x));
            continue;
        }
        if (query == EMISSION) {
            if (k == 7)
                s.emission += max3(f3(0.f), xyz(SOCKET(1))) * (fmaxf(0.f, SOCKET(0).x) * SOCKET(24).x);
            else if (k == 0)
                s.emission += xyz(SOCKET(23)) * (fmaxf(0.f, SOCKET(0).x) * sat(SOCKET(7).x) * SOCKET(24).x);
            continue;
        }
        float w = fmaxf(0, SOCKET(0).x);
        float3 base = max3(f3(0.f), xyz(SOCKET(1)));
        if (k == 10) {
            s.holdout += w;
            continue;
        }
        if (k == 6 || (k >= 11 && k <= 13)) {
            s.pass += (k == 6 ? base : f3(1.f)) * w;
            continue;
        }
        if (k == 7) {
            s.emission += base * (w * SOCKET(24).x);
            continue;
        }
        if (k == 0) {
            float alpha = sat(SOCKET(7).x);
            s.pass += f3(w * (1.f - alpha));
            w *= alpha;
            s.emission += xyz(SOCKET(23)) * (w * SOCKET(24).x);
        }
        // Keep the null-vs-surface split independent of lobe importance.
        // A dark perfect mirror in a mix needs fewer draws. Divide its
        // response by the same factor after reservoir selection.
        s.surface_mass += w;
        if (k == 2 && SOCKET(3).x == 0.f && thin_mirror) w *= avg3(base);
        if ((!reflective && k == 2) || (!refractive && k == 4) || (!reflective && !refractive && k == 3))
            continue;
        if (w <= 0) continue;
        total += w;
        // Reservoir selection with a remapped uniform variate.
        if (draw * total < w) {
            choice = in;
            kind = k;
            mapped = op->z != 0.f;
            s.glossy = k == 2;
            s.multi = op->y == 1;
            s.velvet = k == 8 && s.multi;
            s.beckmann = s.glossy && op->y == 2;
            draw = draw * total / w;
        } else
            draw = (draw * total - w) / fmaxf(total - w, 1.e-10f);
#undef SOCKET
    }
    s.weight = total;
    if (reflective && choice && g[11].y == 2.f) {
        // A diffuse/GGX pair with a common normal fits the existing closure.
        // Evaluate both lobes on every light draw. Selecting just the glossy
        // leaf occasionally gives rare mirror hits the full surface weight.
        const float4 *d = leaves[0].x == 1 ? leaves : leaves + 8;
        const float4 *glo = leaves[0].x == 1 ? leaves + 8 : leaves;
        if (d->x == 1 && glo->x == 2 && glo->y == 0) {
            const float *di = reinterpret_cast<const float *>(d + 1);
            const float *gi = reinterpret_cast<const float *>(glo + 1);
            float wd = regs[unsigned(di[0])].x, wg = regs[unsigned(gi[0])].x;
            if (wd > 0 && wg > 0 && di[2] == gi[2] && regs[unsigned(gi[3])].x > 0 &&
                regs[unsigned(di[27])].x == 0 && maxc(xyz(regs[unsigned(di[1])])) > 0) {
                s.diffuse = max3(f3(0.f), xyz(regs[unsigned(di[1])])) * wd;
                s.diffuse_sigma = sat(regs[unsigned(di[3])].x);
                s.diffuse_weight = wd;
                choice = gi;
                kind = 2;
                s.glossy = true;
                s.weight = 1.f;
            }
        }
    }
    if (choice) {
#define SOCKET(k) regs[unsigned(choice[k])]
        s.base = max3(f3(0.f), xyz(SOCKET(1)));
        if (!is_zero(s.diffuse)) s.base *= SOCKET(0).x;
        // Correct throughput, keeping the albedo guide in material space.
        if (kind == 2 && SOCKET(3).x == 0.f && thin_mirror && avg3(s.base) > 0.f)
            s.weight *= 1.f / avg3(s.base);
        s.rough = sat(SOCKET(3).x);
        s.metal = kind == 2 ? 1.f : kind == 0 ? sat(SOCKET(5).x) : 0.f;
        s.eta = kind == 0 || kind == 3 || kind == 4 ? fmaxf(.01f, SOCKET(4).x) : 1.f;
        s.trans = kind == 3 || kind == 4 ? 1.f : kind == 0 ? sat(SOCKET(6).x) : 0.f;
        s.coat = kind == 0 ? sat(SOCKET(8).x) : 0.f;
        s.coat_rough = sat(SOCKET(9).x);
        float3 cn = xyz(SOCKET(12));
        s.coat_normal = is_zero(cn) ? q.n : safe_normalize(cn);
        s.spec_level = kind == 0 ? SOCKET(16).x : .5f;
        if (kind == 0 && !reflective) {
            s.spec_level = 0.f;
            s.coat = 0.f;
        }
        float3 n = xyz(SOCKET(2));
        // A tangent-space normal can point below the smooth horizon at
        // grazing incidence. Replacing it with q.n erases dark texels.
        // Geometry and the specular reflection guard still use q.ng.
        if (!is_zero(n) && (mapped || (dot(n, q.wi) > 0.f && dot(n, q.ng) > 0.f))) s.n = safe_normalize(n);
        s.translucent = kind == 5;
        s.glass = kind == 3 || kind == 4;
        s.refract = kind == 4;
        s.hair = kind == 14;
        if (s.hair) {
            // Legacy Hair BSDF's Normal input denotes the tangent.
            s.n = q.n;
            s.fiber = is_zero(n) ? (m.stride ? q.tangent : q.bitangent) : safe_normalize(n);
            s.offset = is_zero(n) && !m.stride ? 0.f : -SOCKET(5).x;
            s.azimuth = clampf(SOCKET(4).x, .001f, 1.f) * (s.multi ? -1.f : 1.f);
            s.rough = fmaxf(s.rough, .001f);
        }
        float4 scatter = SOCKET(26), profile = SOCKET(27);
        if (kind <= 1 && !m.stride && profile.x == 1.f && profile.y == 0.f &&
            fminf(scatter.x, fminf(scatter.y, scatter.z)) >= 1.e-8f)
            s.scatter = scatter;
#undef SOCKET
    }
    return s;
}
