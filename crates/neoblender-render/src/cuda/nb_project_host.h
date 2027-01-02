// Included once by nb_host.cpp. A project owns a short-lived pipeline and
// ASes, but shares the driver context, stream and lookup tables with stills.
#pragma once
#include "nb_project.h"
#include <chrono>

namespace {
using ProjectClock = std::chrono::steady_clock;
double project_seconds(ProjectClock::time_point since) {
    return std::chrono::duration<double>(ProjectClock::now() - since).count();
}
struct ProjectGpu {
    OptixModule module = nullptr, curves = nullptr;
    OptixProgramGroup group[4] = {};
    OptixPipeline pipeline = nullptr;
    DBuf input[12], film, records, params, temp, indices, placements, top;
    std::vector<DBuf> geometry;
    OptixShaderBindingTable sbt = {};

    ~ProjectGpu() {
        cu.cuStreamSynchronize(g.stream);
        if (pipeline) optixPipelineDestroy(pipeline);
        for (auto pg : group)
            if (pg) optixProgramGroupDestroy(pg);
        if (curves) optixModuleDestroy(curves);
        if (module) optixModuleDestroy(module);
        for (auto &b : input)
            b.free();
        for (auto &b : geometry)
            b.free();
        film.free();
        records.free();
        params.free();
        temp.free();
        indices.free();
        placements.free();
        top.free();
    }

    static constexpr unsigned build_flags = OPTIX_BUILD_FLAG_PREFER_FAST_TRACE;
    void compile(const char *ptx, size_t size, const ProjectInfo &info) {
        auto pco = pipeline_options();
        pco.traversableGraphFlags = OPTIX_TRAVERSABLE_GRAPH_FLAG_ALLOW_SINGLE_LEVEL_INSTANCING;
        pco.pipelineLaunchParamsVariableName = "project";
        // Share one pipeline between triangle-only and mixed scenes.
        // Only strand instances build a curve GAS or select its SBT record.
        pco.usesPrimitiveTypeFlags |= OPTIX_PRIMITIVE_TYPE_FLAGS_ROUND_CATMULLROM;
        OptixModuleCompileOptions mco = {};
        mco.optLevel = OPTIX_COMPILE_OPTIMIZATION_LEVEL_3;
        mco.debugLevel = OPTIX_COMPILE_DEBUG_LEVEL_NONE;
        // Bind only the light loop, auxiliary film and random walk.
        // Lamp count and camera glow remain data, not compiler options.
        OptixModuleCompileBoundValueEntry bound = {};
        bound.pipelineParamOffsetInBytes = offsetof(ProjectLaunch, info) + offsetof(ProjectInfo, features);
        bound.sizeInBytes = sizeof(info.features);
        bound.boundValuePtr = &info.features;
        bound.annotation = "project features";
        mco.boundValues = &bound;
        mco.numBoundValues = 1;
        char log[4096] = {};
        size_t len = sizeof log;
        auto r = optixModuleCreate(g.optix, &mco, &pco, ptx, size, log, &len, &module);
        if (r != OPTIX_SUCCESS) fail("project module: %s: %s", optixGetErrorName(r), log);
        {
            OptixBuiltinISOptions opts = {};
            opts.builtinISModuleType = OPTIX_PRIMITIVE_TYPE_ROUND_CATMULLROM;
            opts.buildFlags = build_flags;
            mco.boundValues = nullptr;
            mco.numBoundValues = 0;
            OX(optixBuiltinISModuleGet(g.optix, &mco, &pco, &opts, &curves));
        }
        OptixProgramGroupDesc d[4] = {};
        d[0].kind = OPTIX_PROGRAM_GROUP_KIND_RAYGEN;
        d[0].raygen.module = module;
        d[0].raygen.entryFunctionName = "__raygen__project";
        d[1].kind = OPTIX_PROGRAM_GROUP_KIND_MISS;
        d[1].miss.module = module;
        d[1].miss.entryFunctionName = "__miss__project";
        d[2].kind = OPTIX_PROGRAM_GROUP_KIND_HITGROUP;
        d[2].hitgroup.moduleCH = module;
        d[2].hitgroup.entryFunctionNameCH = "__closesthit__mesh";
        d[2].hitgroup.moduleAH = module;
        d[2].hitgroup.entryFunctionNameAH = "__anyhit__fiber_shadow";
        d[3] = d[2];
        d[3].hitgroup.moduleIS = curves;
        d[3].hitgroup.entryFunctionNameCH = "__closesthit__strand";
        constexpr unsigned n = 4;
        OptixProgramGroupOptions options = {};
        len = sizeof log;
        r = optixProgramGroupCreate(g.optix, d, n, &options, log, &len, group);
        if (r != OPTIX_SUCCESS) fail("project groups: %s: %s", optixGetErrorName(r), log);
        OptixPipelineLinkOptions link = {};
        link.maxTraceDepth = 1;
        len = sizeof log;
        r = optixPipelineCreate(g.optix, &pco, &link, group, n, log, &len, &pipeline);
        if (r != OPTIX_SUCCESS) fail("project pipeline: %s: %s", optixGetErrorName(r), log);
        SbtRecord rec[4] = {};
        for (unsigned i = 0; i < n; ++i)
            OX(optixSbtRecordPackHeader(group[i], rec + i));
        upload(records, rec, sizeof rec, g.stream);
        CK(cu.cuStreamSynchronize(g.stream));
        sbt.raygenRecord = records.ptr;
        sbt.missRecordBase = records.ptr + sizeof(SbtRecord);
        sbt.missRecordStrideInBytes = sizeof(SbtRecord);
        sbt.missRecordCount = 1;
        sbt.hitgroupRecordBase = records.ptr + 2 * sizeof(SbtRecord);
        sbt.hitgroupRecordStrideInBytes = sizeof(SbtRecord);
        sbt.hitgroupRecordCount = n - 2;
    }

    OptixTraversableHandle build(const OptixBuildInput &bi, DBuf &out) {
        OptixAccelBuildOptions ao = {};
        ao.buildFlags = build_flags;
        ao.operation = OPTIX_BUILD_OPERATION_BUILD;
        OptixAccelBufferSizes sz = {};
        OX(optixAccelComputeMemoryUsage(g.optix, &ao, &bi, 1, &sz));
        // Scratch is reused on the same stream. Never free a busy allocation.
        if (temp.ptr && temp.size < sz.tempSizeInBytes) CK(cu.cuStreamSynchronize(g.stream));
        temp.reserve(sz.tempSizeInBytes);
        out.reserve(sz.outputSizeInBytes);
        OptixTraversableHandle result = {};
        OX(optixAccelBuild(g.optix, g.stream, &ao, &bi, 1, temp.ptr, temp.size, out.ptr, out.size, &result, nullptr,
                           0));
        return result;
    }

    void scene(ProjectLaunch &p, const ProjectBuffers &src) {
        geometry.resize(p.info.meshes);
        std::vector<OptixTraversableHandle> gas(p.info.meshes);
        std::vector<unsigned> segments;
        for (unsigned i = 0; i < p.info.meshes; ++i) {
            const auto &m = src.mesh[i];
            if (!m.stride) continue;
            for (unsigned j = 0; j < m.count; ++j)
                for (unsigned k = 0; k + 3 < m.stride; ++k)
                    segments.push_back(j * m.stride + k);
        }
        upload(indices, segments.data(), segments.size() * 4, g.stream);
        size_t start = 0;
        for (unsigned i = 0; i < p.info.meshes; ++i) {
            const auto &m = src.mesh[i];
            bool uniformFiber = m.stride && (m.flags & 8u);
            unsigned flags = uniformFiber ? OPTIX_GEOMETRY_FLAG_REQUIRE_SINGLE_ANYHIT_CALL
                                          : OPTIX_GEOMETRY_FLAG_DISABLE_ANYHIT;
            if (uniformFiber) p.info.flags |= 16u;
            CUdeviceptr vb, width;
            OptixBuildInput bi = {};
            if (!m.stride) {
                vb = input[2].ptr + size_t(m.base) * 32;
                bi.type = OPTIX_BUILD_INPUT_TYPE_TRIANGLES;
                auto &t = bi.triangleArray;
                t.vertexFormat = OPTIX_VERTEX_FORMAT_FLOAT3;
                t.vertexStrideInBytes = 32;
                t.numVertices = 3 * m.count;
                t.vertexBuffers = &vb;
                t.flags = &flags;
                t.numSbtRecords = 1;
            } else {
                vb = input[3].ptr + size_t(m.base) * 16;
                width = vb + 12;
                bi.type = OPTIX_BUILD_INPUT_TYPE_CURVES;
                auto &c = bi.curveArray;
                c.curveType = OPTIX_PRIMITIVE_TYPE_ROUND_CATMULLROM;
                c.numPrimitives = m.count * (m.stride - 3);
                c.numVertices = m.count * m.stride;
                c.vertexBuffers = &vb;
                c.widthBuffers = &width;
                c.widthStrideInBytes = c.vertexStrideInBytes = 16;
                c.indexBuffer = indices.ptr + 4 * start;
                c.indexStrideInBytes = 4;
                c.flag = flags;
                start += c.numPrimitives;
            }
            gas[i] = build(bi, geometry[i]);
        }
        std::vector<OptixInstance> v(p.info.placements);
        for (unsigned i = 0; i < p.info.placements; ++i) {
            auto &inst = v[i];
            const float *a = src.instance[i].a;
            unsigned asset = unsigned(a[12]);
            for (int row = 0; row < 3; ++row)
                for (int col = 0; col < 4; ++col)
                    inst.transform[4 * row + col] = a[3 * col + row];
            inst.instanceId = i;
            inst.visibilityMask = unsigned(a[13]) & 63u;
            inst.sbtOffset = src.mesh[asset].stride ? 1u : 0u;
            inst.traversableHandle = gas[asset];
        }
        upload(placements, v.data(), v.size() * sizeof(OptixInstance), g.stream);
        OptixBuildInput bi = {};
        bi.type = OPTIX_BUILD_INPUT_TYPE_INSTANCES;
        bi.instanceArray.instances = placements.ptr;
        bi.instanceArray.numInstances = p.info.placements;
        p.scene = build(bi, top);
        CK(cu.cuStreamSynchronize(g.stream));
        temp.free();
    }

    void run(const ProjectInfo &info, const ProjectBuffers &src, const size_t *bytes, float *dst, double *seconds,
             ProjectClock::time_point setup, int (*cancelled)()) {
        ProjectLaunch p = {};
        p.core.tab = g.tab.ptr;
        p.core.sobol = g.sobol.ptr;
        p.core.ftab = g.ftab.ptr;
        p.core.fc_transmission = 1;
        p.info = info;
        auto start = ProjectClock::now();
        const void *host[12];
        CUdeviceptr device[12];
        memcpy(host, &src, sizeof host);
        for (int i = 0; i < 12; ++i) {
            upload(input[i], host[i], bytes[i], g.stream);
            device[i] = input[i].ptr;
        }
        memcpy(&p.buf, device, sizeof device);
        CK(cu.cuStreamSynchronize(g.stream));
        seconds[5] = project_seconds(start);
        start = ProjectClock::now();
        if (info.placements) scene(p, src);
        seconds[1] = project_seconds(start);
        const size_t total = size_t(info.width) * info.height * (info.planes + 2 * info.guides) * sizeof(float) * 4;
        film.reserve(total);
        p.film = reinterpret_cast<float *>(film.ptr);
        start = ProjectClock::now();
        seconds[4] += project_seconds(setup);
        // Give each lane exactly one path. Reordered lanes can finish
        // independently without carrying a second sample through traversal.
        // Start at the original watchdog budget. Tiny launches repeatedly
        // drain the GPU on the last few long paths, especially on strands.
        // Use measured device time to grow bands only on fast workloads.
        const unsigned initial = std::max(1u, 524288u / info.width);
        const unsigned cap = std::min(info.height, std::max(1u, 4194304u / info.width));
        unsigned rows = std::min(initial, cap);
        for (p.sample = 0; p.sample < info.samples; ++p.sample) {
            float longest = 0.f;
            for (p.first = 0; p.first < info.height; p.first += rows) {
                // All preceding launches have completed at this point.
                if (cancelled && cancelled()) fail("render interrupted");
                p.rows = std::min(rows, info.height - p.first);
                upload(params, &p, sizeof p, g.stream);
                // The global render lock protects the reusable timing events.
                CK(cu.cuEventRecord(g.ev[0], g.stream));
                OX(optixLaunch(pipeline, g.stream, params.ptr, sizeof p, &sbt, info.width, p.rows, 1));
                CK(cu.cuEventRecord(g.ev[1], g.stream));
                CK(cu.cuStreamSynchronize(g.stream));
                float ms = 0.f;
                CK(cu.cuEventElapsedTime(&ms, g.ev[0], g.ev[1]));
                seconds[3] += ms * .001;
                longest = std::max(longest, ms);
            }
            // Change only between complete samples. Keep the sync and
            // cancellation point after each launch. Back off on slow bands.
            if (longest > 0.f && longest < 120.f)
                rows = std::min(cap, 2u * rows);
            else if (longest > 300.f)
                rows = std::min(cap, std::max(initial, rows / 2u));
        }
        seconds[2] = project_seconds(start);
        start = ProjectClock::now();
        CK(cu.cuMemcpyDtoHAsync(dst, film.ptr, total, g.stream));
        CK(cu.cuStreamSynchronize(g.stream));
        seconds[6] = project_seconds(start);
    }
};
} // namespace

extern "C" int nbc_project(const char *ptx, size_t size, const ProjectInfo *info, const ProjectBuffers *src,
                           const size_t *bytes, float *film, double *seconds, int (*cancelled)(), char *err, int errlen) {
    auto setup = ProjectClock::now();
    std::lock_guard<std::mutex> lk(g.mu);
    try {
        if (cancelled && cancelled()) fail("render interrupted");
        make_current();
        ProjectGpu gpu;
        auto start = ProjectClock::now();
        gpu.compile(ptx, size, *info);
        seconds[0] = project_seconds(start);
        gpu.run(*info, *src, bytes, film, seconds, setup, cancelled);
        return 0;
    } catch (const Fail &f) {
        set_err(err, errlen, f.msg);
    } catch (const std::exception &e) {
        set_err(err, errlen, e.what());
    }
    return 1;
}
