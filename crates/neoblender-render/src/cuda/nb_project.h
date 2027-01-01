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
struct ProjectInfo {
    float camera[10][4];
    uint32_t width, height, samples, seed;
    uint32_t world_w, world_h, lamps, emitters;
    uint32_t meshes, placements, flags, reserved;
};
struct ProjectFilm {
    float rgba[4], emission[4], ao[4];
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
    ProjectFilm *film;
    uint32_t first, rows, sample, batch;
};
static_assert(sizeof(ProjectInfo) == 208 && sizeof(ProjectMesh) == 32 && sizeof(ProjectFilm) == 48, "project ABI");
static_assert(sizeof(ProjectBuffers) == 12 * 8, "64-bit project pointers");
