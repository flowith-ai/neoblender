//! Transaction boundary for fixed-rate animation commands. Keep sample grouping
//! (including shutter weights and floating point addition order) unchanged.
//! Only split the image, so this works down to one sample per command.
use super::*;

impl ShutterGrid {
    // Use the same global probe lattice across retries. A strip can split a
    // tile, so the first probe never moves to the new strip's local origin.
    pub(super) fn probes(self, p: Params, row: usize, rows: usize) -> Option<Params> {
        let mut probes = self.params(p);
        let first = (self.height - 1) % Self::STRIDE;
        let before = |y: usize| (y as u32).saturating_sub(first).div_ceil(Self::STRIDE);
        let begin = before(row);
        probes.height = before(row + rows) - begin;
        probes.win_y += begin * Self::STRIDE;
        probes.replay_offset += begin * probes.width;
        probes.sample_group = 0;
        (probes.height > 0).then_some(probes)
    }
}

pub(super) const PATHS: usize = 1 << 20;

// Separate from still_sampling::ALL: only dense, fixed-rate movie strips.
// Keep at least sixteen expected continuations at the 1/4 probability floor.
const ROUGH_CONTINUATION: u32 = 1 << 6;

// The film sample count occupies the high bits above the sky, quality and
// continuation flags. Reserve four bits of the wavefront queue's 21-bit
// sample field for the pixel within a tile. Fall back above 131072 spp.
fn light_tile(samples: u32) -> u32 {
    if (64..=1 << 17).contains(&samples) {
        samples << 7
    } else {
        0
    }
}

#[test]
fn tiled_lighting_leaves_the_existing_movie_and_still_flags_alone() {
    for n in [0, 1, 16, 63, (1 << 17) + 1, 1 << 21, u32::MAX] {
        assert_eq!(light_tile(n), 0);
    }
    for n in [64, 65, 72, 96, 127, 128, 1 << 17] {
        let flags = light_tile(n);
        assert_eq!(flags >> 7, n);
        assert_eq!(flags & (ROUGH_CONTINUATION | still_sampling::ALL | 7), 0);
    }
}

#[cfg(test)]
fn shader_probe(name: &str, kernel: &str, inputs: &[[u32; 4]]) -> Option<Vec<[u32; 2]>> {
    let g = gpu().ok()?;
    objc2::rc::autoreleasepool(|_| {
        let mut source = generic_still_source(&g.shader_defines);
        source.push_str(kernel);
        let library = compile_still_library(&g.dev, &source, g.safe_math).unwrap();
        let function = library.newFunctionWithName(&NSString::from_str(name)).unwrap();
        let pso = g.dev.newComputePipelineStateWithFunction_error(&function).unwrap();
        let src = buf_with(&g.dev, inputs).unwrap();
        let dst = buf_with(&g.dev, &vec![[u32::MAX; 2]; inputs.len()]).unwrap();
        let cb = g.queue.commandBuffer().unwrap();
        let enc = cb.computeCommandEncoder().unwrap();
        enc.setComputePipelineState(&pso);
        // SAFETY: the uint4 input and uint2 output have one entry per thread.
        unsafe {
            enc.setBuffer_offset_atIndex(Some(&src), 0, 0);
            enc.setBuffer_offset_atIndex(Some(&dst), 0, 1);
        }
        let line = |width| MTLSize {
            width,
            height: 1,
            depth: 1,
        };
        enc.dispatchThreads_threadsPerThreadgroup(line(inputs.len()), line(32));
        enc.endEncoding();
        crate::metal_work::commit(&cb).unwrap();
        wait_auxiliary(&cb, "movie shader probe", &mut crate::metal_budget::Pressure::default()).unwrap();
        // SAFETY: completed shared output with the same stride and length.
        Some(unsafe { std::slice::from_raw_parts(dst.contents().as_ptr() as *const [u32; 2], inputs.len()) }.to_vec())
    })
}

#[test]
fn movie_lighting_tiles_cover_the_entire_sobol_interval() {
    // Check actual shader addresses. Duplicate samples can hide in a denoised image.
    let kernel = r#"
kernel void tile_addresses(device const uint4 *input [[buffer(0)]],
                           device uint2 *output [[buffer(1)]], uint i [[thread_position_in_grid]]) {
    uint4 row = input[i];
    uint index = lighting_index(row.xy, row.z, row.w);
    Sampler s = lighting_sampler(row.xy, 42u, index, row.w);
    output[i] = uint2(s.pixel_seed, s.sample_index);
}
"#;
    let counts = [63, 64, 65, 72, 96, 127, 128];
    let mut inputs = Vec::new();
    for n in counts {
        for y in 8..12 {
            for x in 4..8 {
                inputs.extend((0..n).map(|si| [x, y, si, strip_flags(n, true) | still_sampling::ALL | 2]));
            }
        }
    }

    let Some(result) = shader_probe("tile_addresses", kernel, &inputs) else {
        return;
    };
    let mut rows = result.as_slice();
    let seed = rows[0][0];
    for n in counts {
        let (tile, rest) = rows.split_at(16 * n as usize);
        rows = rest;
        if n < 64 {
            assert_ne!(tile[n as usize][0], seed);
            assert!(tile.iter().enumerate().all(|(i, p)| p[1] == i as u32 % n));
        } else {
            assert!(tile.iter().all(|p| p[0] == seed));
            let mut indices: Vec<_> = tile.iter().map(|p| p[1]).collect();
            indices.sort_unstable();
            assert!(indices.into_iter().eq(0..16 * n));
        }
    }
}

#[test]
fn grazing_shadow_uses_a_local_convex_patch_only() {
    // Same barycentrics on convex, concave, flat and sharply tilted patches.
    // Translating a tiny face far from the origin must not change its height.
    let kernel = r#"
kernel void shadow_patch(device const uint4 *input [[buffer(0)]],
                         device uint2 *output [[buffer(1)]], uint i [[thread_position_in_grid]]) {
    float slope = as_type<float>(input[i].x);
    float3 g = float3(0, 0, 1);
    TriG tri = {};
    tri.gn.xyz = g;
    tri.n0 = half4(half3(g), 0.h);
    tri.n1 = half4(half3(normalize(float3(slope, 0, 1))), 0.h);
    tri.n2 = half4(half3(normalize(float3(0, slope, 1))), 0.h);
    TriV face = {};
    face.e1.x = 0.01f;
    face.e2.y = 0.01f;
    float3 bary = float3(0.5f, 0.25f, 0.25f);
    MatG m = {};
    m.p1.w = float(input[i].y != 0u); // clearcoat
    m.flags = input[i].y; // procedural bump
    m.p1.x = float(input[i].z);
    m.p1.z = float(input[i].w == 1u);
    m.p2.y = float(input[i].w == 2u);
    if (!smooth_dielectric_receiver(m)) {
        output[i] = uint2(0);
        return;
    }
    // Isolate the patch fit with front light, then reverse it on the
    // same convex patch to verify that bump alone cannot grant visibility.
    float3 dir = input[i].w == 3u ? -g : g;
    float local_h = convex_shadow_height(tri, face, bary, dir);
    face.v0.xyz = float3(1.e6f);
    output[i] = as_type<uint2>(float2(local_h, convex_shadow_height(tri, face, bary, dir)));
}
"#;
    let slope = 0.2_f32.to_bits();
    let inputs = [
        [slope, 0, 0, 0],
        [slope, 1, 0, 0], // bare and painted with a bump
        [(-0.2_f32).to_bits(), 0, 0, 0],
        [0; 4],
        [1.0_f32.to_bits(), 0, 0, 0],
        [slope, 0, 1, 0],
        [slope, 0, 0, 1],
        [slope, 0, 0, 2], // metal, glass, alpha
        [slope, 1, 0, 3], // back light on a convex patch
    ];
    let Some(out) = shader_probe("shadow_patch", kernel, &inputs) else {
        return;
    };
    for v in &out {
        assert_eq!(v[0], v[1]);
    }
    let height = f32::from_bits(out[0][0]);
    let expected = 0.25 * 0.0075 * 0.2 / 1.04_f32.sqrt();
    assert!((height - expected).abs() < 1.0e-6_f32, "{height}");
    assert_eq!(out[0], out[1]);
    assert_eq!(out[2..], [[0; 2]; 7]);
}

pub(super) fn strip_flags(samples: u32, has_transmission: bool) -> u32 {
    // Only transmitting pipelines previously used the continuation lottery.
    // Specializing opaque shading must not change which paths survive.
    let lottery = has_transmission && samples >= 64;
    light_tile(samples) | if lottery { ROUGH_CONTINUATION } else { 0 }
}

#[test]
fn movie_continuation_never_selects_a_sky_or_still_sampler() {
    for spp in [63, 64, 72, 96, 1 << 21] {
        let opaque = strip_flags(spp, false);
        let glass = strip_flags(spp, true);
        assert_eq!(opaque, light_tile(spp));
        assert_eq!(opaque ^ glass, if spp >= 64 { ROUGH_CONTINUATION } else { 0 });
        assert_eq!(glass & (still_sampling::ALL | 7), 0);
    }
}

// A full-resolution film previously occupied one wavefront plane per
// sample. Process several planes of a shorter strip in the same space.
// Each plane still resolves separately and in increasing Sobol order.
pub(super) fn strip_batch(width: usize, height: usize, samples: u32) -> u32 {
    if width.saturating_mul(height) < PATHS || width > PATHS / (8 * 8) {
        return 1;
    }
    // Even a reduced strip must hold an aligned 8-row workgroup.
    samples.min(if width <= PATHS / (8 * 16) { 16 } else { 8 })
}

#[test]
fn grouped_movie_strips_fit_the_scratch_queue_and_cover_short_tails() {
    assert_eq!(strip_batch(1280, 720, 64), 1);
    assert_eq!(strip_batch(PATHS / 64 + 1, 96, 64), 1);
    for (width, height) in [(1920, 1080), (3840, 2160), (1971, 1081), (16384, 64)] {
        for samples in [1, 3, 8, 16, 31, 65, 71, 72, 96] {
            let step = strip_batch(width, height, samples);
            assert_eq!(step, samples.min(if width <= 8192 { 16 } else { 8 }));
            let mut film = Film::default();
            film.start(height);
            for start in (0..samples).step_by(step as usize) {
                let count = (samples - start).min(step);
                let params = Params {
                    width: width as u32,
                    height: height as u32,
                    sample_count: count,
                    ..Default::default()
                };
                film.row = 0;
                while film.row < height {
                    let (row, rows) = film.band(&params, true);
                    assert_eq!(row, film.row);
                    assert_eq!(row % 8, 0);
                    assert!(rows > 0 && row + rows <= height);
                    assert!(rows * width * count as usize <= PATHS.min(width * height));
                    film.row += rows;
                    film.primed |= film.row >= film.cap;
                }
                assert_eq!(film.row, height);
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Film {
    saved: Vec<u8>,
    cap: usize,
    row: usize,
    primed: bool,
    pressure: crate::metal_budget::Pressure,
}

fn initial_rows(row: usize, cap: usize, align: usize) -> usize {
    // Ramp up within the first strip. Keep the next strip at its usual
    // global offset, including the 8-row wavefront alignment.
    let quarter = (cap / (4 * align)) * align;
    if quarter == 0 || row >= cap {
        cap
    } else if row < 2 * quarter {
        quarter
    } else {
        cap - row
    }
}

#[test]
fn resident_movie_starts_with_aligned_subdivisions() {
    for align in [1, 8] {
        for cap in (align..=1080).step_by(align) {
            let mut row = 0;
            while row < cap {
                let rows = initial_rows(row, cap, align);
                assert!(rows > 0 && rows.is_multiple_of(align));
                row += rows;
            }
            assert_eq!(row, cap);
            assert_eq!(initial_rows(row, cap, align), cap);
        }
    }
    assert_eq!(
        [0, 136, 272, 544].map(|r| initial_rows(r, 544, 8)),
        [136, 136, 272, 544]
    );
}

impl Film {
    pub fn start(&mut self, height: usize) {
        self.cap = height;
        self.row = 0;
    }

    pub fn band(&mut self, params: &Params, wave: bool) -> (usize, usize) {
        // Keep even a first, uncalibrated command bounded. Divide into
        // roughly equal strips instead of leaving one tiny tail per pass.
        let height = params.height as usize;
        let per_row = params.width as usize * params.sample_count as usize;
        let align = if wave { 8 } else { 1 };
        let limit = ((PATHS / per_row) / align).max(1) * align;
        let bands = height.div_ceil(limit);
        self.cap = self.cap.min(height.div_ceil(bands).div_ceil(align) * align);
        let rows = self.cap.min(height - self.row);
        // Only subdivide the first full resident strip per session, not
        // every frame, shutter sample, or the separate ETA probe.
        let rows = if !self.primed
            && params.env_solid & still_sampling::QUALITY != 0
            && per_row.saturating_mul(self.cap) > (1 << 18)
        {
            initial_rows(self.row, self.cap, align).min(rows)
        } else {
            rows
        };
        (self.row, rows)
    }

    fn reduce(&mut self, rows: usize, alignment: usize) -> bool {
        // The wavefront ray generator launches complete 8x8 threadgroups.
        // Never generate rays across a non-final strip boundary.
        if rows <= alignment {
            return false;
        }
        self.cap = rows.div_ceil(2).div_ceil(alignment) * alignment;
        true
    }

    // Commit exactly one strip. False means the caller must encode the same
    // Sobol interval again at the current row (possibly a shorter strip).
    #[allow(clippy::too_many_arguments)]
    pub fn submit(
        &mut self,
        commands: &mut TraceCommands,
        cb: Retained<ProtocolObject<dyn MTLCommandBuffer>>,
        acc: &AccPool,
        params: &Params,
        rows: usize,
        wave: bool,
        replay: Option<&Params>,
        before_trace: impl FnOnce() -> Result<(), String>,
    ) -> Result<bool, TraceFailure> {
        let width = params.width as usize;
        let height = params.height as usize;
        let first = self.row * width;
        let pixels = rows * width;
        let (offset, count) = replay.map_or((0, 0), |p| {
            (p.replay_offset as usize, p.width as usize * p.height as usize)
        });
        let ranges = [(first, pixels), (offset, count)];
        let len = pixels + count;
        let planes = [&acc.acc_c, &acc.acc_a, &acc.acc_n];
        let start = params.sample_start;
        if start > 0 {
            self.saved.resize(3 * len * 16, 0);
            for (buf, dst) in planes.iter().zip(self.saved.chunks_exact_mut(len * 16)) {
                // SAFETY: the previous submission completed. This lease owns
                // the three shared planes and the optional sparse replay tail.
                let mut at = 0;
                for (index, n) in ranges {
                    let src = unsafe { bytes(buf, index, n) };
                    dst[at..at + src.len()].copy_from_slice(src);
                    at += src.len();
                }
            }
        }
        // Only idle film planes were copied above. Let that backup overlap
        // the independent geometry refit, then fence it before tracing.
        before_trace()?;
        crate::metal_work::commit(&cb)?;
        cb.waitUntilCompleted();
        let status = completed(&cb);
        let interrupted = crate::metal_budget::interrupted(&cb);
        // A successful status alone cannot certify a whole image. Check the
        // fresh path count before making this band the next rollback point.
        let expected = start + params.sample_count;
        let check = status.and_then(|_| {
            // SAFETY: completed command, checked lease extent, float4 storage.
            for (index, n) in ranges {
                let counts = unsafe { bytes(&acc.acc_a, index, n) };
                check_shutter_counts(bytemuck::cast_slice(counts), expected)?;
            }
            if let Some(probes) = replay {
                // A lost intersection can still advance the count. Certify its
                // radiance and guides before throwing away this rollback point.
                #[cfg(test)]
                if CORRUPT.get() == Some(start) {
                    CORRUPT.set(None);
                    // SAFETY: completed, exclusively owned replay buffer.
                    unsafe {
                        acc.acc_c
                            .contents()
                            .as_ptr()
                            .cast::<f32>()
                            .add(offset * 4)
                            .write(f32::NAN)
                    };
                }
                let stride = ShutterGrid::STRIDE as usize;
                let x0 = (probes.win_x - params.win_x) as usize;
                let y0 = (probes.win_y - params.win_y) as usize - self.row;
                for buf in planes {
                    // SAFETY: the film and this band's probe rows are now complete.
                    let film: &[[f32; 4]] = bytemuck::cast_slice(unsafe { bytes(buf, first, pixels) });
                    let refs: &[[f32; 4]] = bytemuck::cast_slice(unsafe { bytes(buf, offset, count) });
                    for (i, sample) in refs.iter().enumerate() {
                        let x = x0 + i % probes.width as usize * stride;
                        let y = y0 + i / probes.width as usize * stride;
                        if film[y * width + x] != *sample {
                            return Err(format!("shutter replay mismatch at ({x}, {})", self.row + y));
                        }
                    }
                }
            }
            Ok(())
        });
        #[cfg(test)]
        let (check, interrupted) = inject(check, interrupted, start, self.row, rows);
        if let Err(error) = check {
            if (!interrupted && cb.status() != MTLCommandBufferStatus::Completed)
                || !self.reduce(rows, if wave { 8 } else { 1 })
            {
                // Fatal to this film, not to the next frame. In particular,
                // do not let the legacy unverified-film guard rewind a shutter.
                return Err(TraceFailure::Fatal(error));
            }
            if start > 0 {
                for (buf, src) in planes.iter().zip(self.saved.chunks_exact(len * 16)) {
                    // SAFETY: same exclusive ranges as above, even a failed
                    // command has stopped writing before rollback.
                    let mut at = 0;
                    for (index, n) in ranges {
                        unsafe {
                            std::ptr::copy_nonoverlapping(
                                src.as_ptr().add(at),
                                buf.contents().as_ptr().cast::<u8>().add(index * 16),
                                n * 16,
                            );
                        }
                        at += n * 16;
                    }
                }
            }
            // Sample zero overwrites the entire band; never read its old bytes.
            eprintln!(
                "nb: Metal video sample {start}, row {}: {error}; retrying with {} rows",
                self.row, self.cap
            );
            return Ok(false);
        }
        // Timing only influences future work. A valid film is not invalidated
        // by unavailable driver timestamps or a temporarily busy desktop.
        if (rows == self.cap || !self.primed)
            && self
                .pressure
                .observe([cb.GPUStartTime(), cb.GPUEndTime()], crate::metal_budget::LIMIT_MS)
                .unwrap_or(false)
        {
            self.reduce(rows, if wave { 8 } else { 1 });
        }
        commands.push(cb);
        self.row += rows;
        self.primed |= self.row >= self.cap || self.row >= height;
        if self.row < height {
            return Ok(false);
        }
        self.row = 0;
        Ok(true)
    }
}

// SAFETY: caller holds an exclusive, idle film lease with initialized data.
unsafe fn bytes(buf: &Buffer, first: usize, len: usize) -> &[u8] {
    assert!(first + len <= buf.length() / 16);
    std::slice::from_raw_parts(buf.contents().as_ptr().cast::<u8>().add(first * 16), len * 16)
}

#[cfg(test)]
thread_local! {
    pub(crate) static CORRUPT: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) };
    pub(crate) static FAULTS: std::cell::RefCell<Vec<u32>> = const { std::cell::RefCell::new(Vec::new()) };
    pub(crate) static VISITS: std::cell::RefCell<Vec<(u32, usize, usize)>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
fn inject(
    result: Result<(), String>,
    interrupted: bool,
    start: u32,
    row: usize,
    rows: usize,
) -> (Result<(), String>, bool) {
    VISITS.with(|v| v.borrow_mut().push((start, row, rows)));
    if result.is_ok() && FAULTS.with(|f| f.borrow_mut().pop_if(|s| *s == start).is_some()) {
        // Report failure *after* writing. A missing rollback double counts.
        (Err("simulated Impacting Interactivity".into()), true)
    } else {
        (result, interrupted)
    }
}

// Preview mode reprojects previous primary hits and raw radiance in addition
// to display history. These two planes live in private GPU buffers. Rebuild
// vertices and camera from the matching timeline, never deserialize pointers,
// shader constants or acceleration structures.
impl GpuAnimSession {
    pub(crate) fn inherit_movie_profile(&mut self, previous: &GpuAnimProfile) {
        self.profile.add(previous);
    }

    pub(crate) fn save_radiance(&self, out: &mut Vec<u8>) -> Result<(), String> {
        let Some(hist) = &self.history else { return Ok(()) };
        let bytes = hist.cap * 16;
        let buffer = self
            .g
            .dev
            .newBufferWithLength_options(2 * bytes, MTLResourceOptions::StorageModeShared)
            .ok_or("movie history staging buffer")?;
        let cb = self.g.queue.commandBuffer().ok_or("movie readback")?;
        let blit = cb.blitCommandEncoder().ok_or("movie readback encoder")?;
        for (i, src) in [&hist.old_hits, &hist.old_c].into_iter().enumerate() {
            // SAFETY: both planes contain one 16-byte record per pixel.
            unsafe {
                blit.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(src, 0, &buffer, i * bytes, bytes);
            }
        }
        blit.endEncoding();
        crate::metal_work::commit(&cb)?;
        wait_anim_command(&cb, "history readback")?;
        self.epoch.check()?;
        out.extend(hist.frame_seq.to_le_bytes());
        // SAFETY: the completed blit initialized the entire shared buffer.
        out.extend_from_slice(unsafe {
            std::slice::from_raw_parts(buffer.contents().as_ptr().cast::<u8>(), 2 * bytes)
        });
        Ok(())
    }

    pub(crate) fn restore_radiance(&mut self, cam: &Camera, w: u32, h: u32, data: &[u8]) -> Result<(), String> {
        let n = w as usize * h as usize;
        let bytes = n * 16;
        if data.len() != 4 + 2 * bytes {
            return Err("invalid movie radiance size".into());
        }
        let seq = u32::from_le_bytes(data[..4].try_into().unwrap());
        let data = &data[4..];
        // The history kernel indexes geometry by the second word of a hit.
        for hit in data[..bytes].chunks_exact(16) {
            let tri = u32::from_ne_bytes(hit[4..8].try_into().unwrap());
            if tri != u32::MAX && tri as usize >= self.tri_to_slot.len() {
                return Err("invalid movie history triangle".into());
            }
        }
        let mut hist = AnimHistory::new(&self.g.dev, n, self.b_triv.length())?;
        hist.frame_seq = seq;
        hist.params = Some(self.animation_params(cam, None, crate::pathtracer::Window::full(w, h), 0, 1, 1, 0, 0.));
        let buffer = self
            .g
            .dev
            .newBufferWithLength_options(2 * bytes, MTLResourceOptions::StorageModeShared)
            .ok_or("movie history upload buffer")?;
        let cb = self.g.queue.commandBuffer().ok_or("movie history upload")?;
        let blit = cb.blitCommandEncoder().ok_or("movie history upload encoder")?;
        // SAFETY: sizes match the validated hit/color planes. The same trace
        // queue has already received the previous pose's vertex update.
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), buffer.contents().as_ptr().cast::<u8>(), data.len());
            for (i, dst) in [&hist.old_hits, &hist.old_c].into_iter().enumerate() {
                blit.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(&buffer, i * bytes, dst, 0, bytes);
            }
            blit.copyFromBuffer_sourceOffset_toBuffer_destinationOffset_size(
                &self.b_triv,
                0,
                &hist.old_triv,
                0,
                self.b_triv.length(),
            );
        }
        blit.endEncoding();
        crate::metal_work::commit(&cb)?;
        wait_anim_command(&cb, "history upload")?;
        self.finish_trace(&TraceCommands::default())
            .map_err(|e| e.to_string())?;
        self.history = Some(hist);
        Ok(())
    }
}
