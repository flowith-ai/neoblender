// Evaluated project ABI. Buffers below are copied from the same binary streams
// and validated material programs as the Metal instanced renderer.
#pragma once
#include "nb_shared.h"

struct ProjectMesh {
    uint32_t base, count, stride, channel;
    uint32_t shader, channels, flags, strand_start;
};
struct ProjectInstance {
    float a[16];
};
// Matched by project_features in cuda_pt/project/native.rs.
enum ProjectFeatures : uint32_t {
    PROJECT_ONE_DRAW = 1,
    PROJECT_SIMPLE_FILM = 2,
    PROJECT_NO_WALK = 4,
    PROJECT_NO_GLOW = 8,
    PROJECT_NO_LAMPS = 16,
};
struct ProjectInfo {
    float camera[10][4];
    uint32_t width, height, samples, seed;
    uint32_t world_w, world_h, lamps, emitters;
    uint32_t meshes, placements, flags, planes;
    float passes[4], alpha_cut;
    uint32_t mattes, normal, guides;
    uint32_t left, top, full_width, full_height;
    float camera_glow[4];
    uint32_t features;
};
struct ProjectEmitter {
    uint32_t placement, primitive;
    float cdf, area;
};
struct ProjectBuffers {
    const ProjectMesh *mesh;
    const ProjectInstance *instance;
    const float *corners, *points, *channels, *roots, *nodes, *atlas, *world, *lights;
    const ProjectEmitter *emitter;
    const float *arcs;
};
struct ProjectLaunch {
    NbLaunch core;
    ProjectInfo info;
    ProjectBuffers buf;
    uint64_t scene;
    float *film;
    uint32_t first, rows, sample;
};
static_assert(sizeof(ProjectInfo) == 276 && sizeof(ProjectMesh) == 32, "project ABI");
static_assert(sizeof(ProjectBuffers) == 12 * 8, "64-bit project pointers");
