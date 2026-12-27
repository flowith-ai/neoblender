//! Bound work before encoding. A slow completion can change the next
//! submission, never the identity or order of the samples being rendered.
use super::{MTLAccelerationStructureInstanceDescriptor as Descriptor, Result, Shape};
use std::{collections::BTreeMap, ops::Range};

// A 56,644-triangle grass batch took 278 ms under contention despite
// using only 2.2 MiB of scratch. Bound meshes separately from hair so
// shrinking the former does not reject previously admissible strands.
pub(super) const TRIANGLES: u32 = 1 << 13;
pub(super) const SEGMENTS: u32 = 1 << 15;
const SCRATCH: usize = 16 << 20;
const BUILDS: usize = 8;
pub(super) const UPLOAD: usize = 32 << 20;

// Profiling replays the entire ray history in one dispatch. Reject an
// oversized frame instead of silently changing what the counters measure.
pub(super) fn check_serial(width: u32, rows: u32, lanes: u32, dense: bool) -> Result<()> {
    let paths = u64::from(width) * u64::from(rows);
    let cap = if dense {
        DENSE_PATHS as usize
    } else {
        crate::metal_budget::SERIAL_PATHS
    };
    if paths == 0 || lanes == 0 || paths.saturating_mul(u64::from(lanes)) > cap as u64 {
        return Err(format!(
            "serial Metal grid {width} x {rows} x {lanes} exceeds the {cap} path budget"
        ));
    }
    Ok(())
}

const DENSE_PATHS: u32 = 1 << 14;

pub(super) fn trace_rows(width: u32, lanes: u32) -> Result<u32> {
    DENSE_PATHS
        .checked_div(width)
        .and_then(|n| n.checked_div(lanes))
        .filter(|&n| n > 0)
        .ok_or_else(|| format!("dense Metal trace row {width} x {lanes} lanes does not fit the 16384 path limit"))
}

pub(super) fn upload_rows(row: usize) -> Result<usize> {
    UPLOAD
        .checked_div(row)
        .filter(|n| *n > 0)
        .ok_or_else(|| "texture row exceeds upload budget".into())
}

/// Relative limits for work that has not been encoded yet. The geometry,
/// sample lanes and row addresses remain fixed throughout a render.
#[derive(Clone, Copy, Default)]
pub(super) struct Throttle {
    trial: Option<f64>,
    cooldown: u8,
}

impl Throttle {
    // One smaller command, never a ratchet. A busy desktop is not
    // evidence that the next 32 commands must all be tiny.
    pub fn observe(&mut self, ms: f64, slow: bool) {
        if let Some(before) = self.trial.take() {
            if ms >= before {
                std::thread::yield_now();
            }
            self.cooldown = if ms >= before { 6 } else { 2 };
            return;
        }
        self.cooldown = self.cooldown.saturating_sub(1);
        if slow && self.cooldown == 0 {
            self.trial = Some(ms);
        }
    }

    pub fn retire(&mut self, ms: f64, slow: bool, queued: bool) {
        // Only serial submissions can be made at the trial size.
        if !queued || !self.active() {
            self.observe(ms, slow);
        }
    }

    pub fn active(self) -> bool {
        self.trial.is_some()
    }

    pub fn flush(self, batch: Batch) -> bool {
        self.active()
            && (batch.builds >= BUILDS / 2
                || batch.scratch >= SCRATCH / 2
                || batch.triangles * (SEGMENTS / TRIANGLES) + batch.segments >= SEGMENTS / 2)
    }

    pub fn strip_rows(self, pitch: usize, height: usize) -> Result<usize> {
        let rows = upload_rows(pitch)?.min(height);
        Ok(if self.active() && rows > 2 {
            rows.div_ceil(2)
        } else {
            rows
        })
    }

    pub fn trace(self, rows: u32, steps: usize, dense: bool) -> Work {
        let stages = if dense { steps.min(4) } else { steps };
        // Bands owns the row trial. Only split stages when that dimension
        // has no headroom. A hard one-row queue remains a one-row queue.
        if self.active() && rows <= 2 {
            Work {
                rows,
                stages: stages.div_ceil(2),
            }
        } else {
            Work { rows, stages }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Work {
    pub rows: u32,
    pub stages: usize,
}

/// A retry belongs to exactly one sample group. Once reconstruction
/// starts it may have updated persistent pixels, even on command failure.
pub(super) struct Retry {
    scratch_only: bool,
    cap: Option<Work>,
}

impl Retry {
    pub fn new(scratch_only: bool) -> Self {
        Self {
            scratch_only,
            cap: None,
        }
    }

    pub fn publish(&mut self) {
        self.scratch_only = false;
    }

    pub fn interrupt(&mut self, failed: Work) -> Result<Work> {
        if !self.scratch_only || failed.rows == 0 || failed.stages == 0 {
            return Err("no clean pre-reconstruction boundary".into());
        }
        if self.cap.is_some() {
            return Err("sample group already retried".into());
        }
        let cap = if failed.rows > 2 {
            Work {
                rows: failed.rows.div_ceil(2),
                ..failed
            }
        } else if failed.stages > 1 {
            // Never spread a one-row tail to the rest of the frame.
            Work {
                rows: 2,
                stages: failed.stages.div_ceil(2),
            }
        } else {
            return Err("no smaller safe row or stage batch".into());
        };
        self.cap = Some(cap);
        Ok(cap)
    }

    pub fn limit(&self, work: Work) -> Work {
        self.cap.map_or(work, |cap| Work {
            rows: work.rows.min(cap.rows),
            stages: work.stages.min(cap.stages),
        })
    }
}

/// Streamed equivalent of Atlas::read_span. Validate the floats as they
/// arrive, then consume the packed file padding and verify exact EOF.
pub(super) fn read_strip(
    input: &mut impl std::io::Read,
    dst: &mut [u8],
    packed: bool,
    tail: Option<usize>,
) -> Result<()> {
    input.read_exact(dst).map_err(|e| e.to_string())?;
    if !packed {
        super::validate_positions(dst).map_err(|_| "nonfinite node asset")?;
    }
    if let Some(n) = tail {
        let mut pad = [0; 16];
        let end = pad.get_mut(..n).ok_or("bad texture padding")?;
        input.read_exact(end).map_err(|e| e.to_string())?;
        if input.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
            return Err("node asset changed".into());
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Default)]
pub(super) struct Batch {
    pub triangles: u32,
    pub segments: u32,
    pub scratch: usize,
    pub builds: usize,
}

impl Batch {
    /// Returns true when this shape starts a new nonempty batch. A curve
    /// budget alone leaves triangle-only scenes completely unconstrained.
    pub fn push(&mut self, shape: Shape, scratch: usize) -> Result<bool> {
        let (tri, seg) = if shape.stride == 0 {
            (shape.count, 0)
        } else {
            let n = shape.stride.checked_sub(3).and_then(|s| s.checked_mul(shape.count));
            (0, n.ok_or("curve build span")?)
        };
        if tri > TRIANGLES || seg > SEGMENTS || scratch > SCRATCH {
            return Err(format!(
                "oversized BLAS: {tri} triangles, {seg} segments, {scratch} scratch bytes"
            ));
        }
        let split = self.builds == BUILDS
            || self.scratch + scratch > SCRATCH
            || u64::from(self.triangles + tri) * u64::from(SEGMENTS)
                + u64::from(self.segments + seg) * u64::from(TRIANGLES)
                > u64::from(TRIANGLES) * u64::from(SEGMENTS);
        if split {
            *self = Self::default();
        }
        self.triangles += tri;
        self.segments += seg;
        self.scratch += scratch;
        self.builds += 1;
        Ok(split)
    }
}

// Keep the source palette, per-corner tangents, UV layer strides, emitter
// CDF and motion patches in their original index space. Split only the
// driver's BLAS inputs. The first slice keeps its original BLAS index.
pub(super) struct Meshes {
    pub shapes: Vec<Shape>,
    pub extra: BTreeMap<usize, Range<usize>>,
}

impl Meshes {
    pub fn new(assets: &[Shape]) -> Result<Self> {
        let mut shapes = assets.to_vec();
        let mut extra = BTreeMap::new();
        for (id, &s) in assets.iter().enumerate() {
            if s.stride != 0 || s.count <= TRIANGLES {
                continue;
            }
            let start = shapes.len();
            if start + s.count.div_ceil(TRIANGLES) as usize - 1 > 32_768 {
                return Err("triangle BLAS count exceeds asset budget".into());
            }
            shapes[id].count = TRIANGLES;
            for first in (TRIANGLES..s.count).step_by(TRIANGLES as usize) {
                let offset = first.checked_mul(3).ok_or("triangle build span")?;
                shapes.push(Shape {
                    base: s.base.checked_add(offset).ok_or("triangle build offset")?,
                    count: (s.count - first).min(TRIANGLES),
                    ..s
                });
            }
            extra.insert(id, start..shapes.len());
        }
        Ok(Self { shapes, extra })
    }

    pub fn builds(&self, id: usize) -> impl Iterator<Item = usize> {
        std::iter::once(id).chain(self.extra.get(&id).cloned().unwrap_or_default())
    }

    pub fn expand(
        &self,
        descriptors: &mut Vec<Descriptor>,
        records: &mut Vec<u8>,
        copies: &mut Vec<(u32, u32)>,
    ) -> Result<()> {
        let original = descriptors.len();
        if records.len() != original * 64 {
            return Err("placement table size".into());
        }
        for src in 0..original {
            let mut desc = descriptors[src];
            let id = desc.accelerationStructureIndex as usize;
            let Some(range) = self.extra.get(&id) else { continue };
            if descriptors.len() + range.len() > 2_000_000 {
                return Err("triangle placement budget".into());
            }
            for child in range.clone() {
                copies.push((src as u32, descriptors.len() as u32));
                desc.accelerationStructureIndex = child as u32;
                descriptors.push(desc);
                // The actual mask stays in the hardware descriptor. Original
                // masks are nonnegative; a private copy instead stores a link
                // to its source and a triangle offset in mask/random. Both
                // integers are exact f32 (offsets are multiples of TRIANGLES).
                let first = (self.shapes[child].base - self.shapes[id].base) / 3;
                records.extend_from_within(src * 64..src * 64 + 52);
                records.extend_from_slice(&(-((src + 1) as f32)).to_le_bytes());
                records.extend_from_slice(&(first as f32).to_le_bytes());
                records.extend_from_within(src * 64 + 60..src * 64 + 64);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{instance, IDENTITY};
    use super::*;

    fn shape(count: u32, stride: u32) -> Shape {
        Shape {
            base: 6,
            count,
            stride,
            channel: 22,
            mat: 4,
            shadow_terminator_geometry_offset: 0.1,
        }
    }

    #[test]
    fn slow_commands_shrink_subsequent_work_without_repartitioning_assets() {
        let mut limit = Throttle::default();
        let mut load = Batch::default();
        assert!(!load.push(shape(1024, 0), 64).unwrap());
        assert!(!limit.flush(load));
        assert_eq!(limit.strip_rows(1024, 12).unwrap(), 12);
        assert_eq!(limit.trace(7, 13, true), Work { rows: 7, stages: 4 });
        limit.observe(131., true);
        assert!(!limit.flush(load));
        for _ in 1..4 {
            assert!(!load.push(shape(1024, 0), 64).unwrap());
        }
        assert!(limit.flush(load));
        assert!(!limit.flush(Batch::default()));
        assert_eq!(limit.trace(7, 13, true), Work { rows: 7, stages: 4 });
        assert_eq!(limit.trace(2, 13, true), Work { rows: 2, stages: 2 });
        assert_eq!(limit.trace(1, 13, false), Work { rows: 1, stages: 7 });
        assert_eq!(limit.trace(2, 1, false), Work { rows: 2, stages: 1 });
        assert_eq!(limit.strip_rows(1024, 12).unwrap(), 6);
        assert_eq!(limit.strip_rows(1024, 3).unwrap(), 2);
        assert_eq!(limit.strip_rows(1024, 2).unwrap(), 2);
        assert_eq!(limit.strip_rows(UPLOAD, 19).unwrap(), 1);
        assert!(limit.strip_rows(UPLOAD + 1, 1).is_err());
        let plan = Meshes::new(&[shape(8193, 0)]).unwrap();
        assert_eq!(plan.shapes.iter().map(|s| s.count).collect::<Vec<_>>(), [8192, 1]);
        assert!(!Batch::default().push(plan.shapes[0], SCRATCH).unwrap());
    }

    #[test]
    fn pressure_expires_even_if_every_command_is_busy() {
        let mut t = Throttle::default();
        t.observe(155., true);
        assert_eq!(t.trace(2, 8, false).stages, 4);
        t.observe(155., true);
        assert_eq!(t.trace(2, 8, false).stages, 8);
        let mut trials = 0;
        for _ in 0..40 {
            let prior = t.active();
            t.observe(115., true);
            assert!(!(prior && t.active()));
            trials += u32::from(t.active());
        }
        assert!((4..=7).contains(&trials));
        let mut t = Throttle::default();
        t.observe(145., true);
        t.observe(120., true);
        assert!(!t.active());
    }

    #[test]
    fn retry_only_once_before_footprint_reconstruction_with_real_headroom() {
        let failed = Work { rows: 7, stages: 4 };
        assert!(Retry::new(false).interrupt(failed).is_err());
        assert!(Retry::new(true).interrupt(Work { rows: 8, stages: 0 }).is_err());
        let mut film = Retry::new(true);
        film.publish();
        assert!(film.interrupt(failed).is_err());
        let mut retry = Retry::new(true);
        let cap = retry.interrupt(failed).unwrap();
        assert_eq!(cap, Work { rows: 4, stages: 4 });
        assert_eq!(retry.limit(Work { rows: 64, stages: 9 }), cap);
        assert_eq!(retry.limit(Work { rows: 1, stages: 1 }), Work { rows: 1, stages: 1 });
        assert!(retry.interrupt(failed).is_err());
        for rows in 1..=2 {
            assert!(Retry::new(true).interrupt(Work { rows, stages: 1 }).is_err());
            let cap = Retry::new(true).interrupt(Work { rows, stages: 3 }).unwrap();
            assert_eq!(cap, Work { rows: 2, stages: 2 });
        }
    }

    #[test]
    fn retry_rebuilds_every_active_lane_before_one_publish() {
        // A failure after camera writes or partial visibility must consume
        // neither another adaptive draw nor another round of accumulation.
        for fail_after in [1, 5, 9, 15] {
            let mut retry = Retry::new(true);
            let mut counts = [4, 0, 8, 4, 4, 0, 4, 8];
            let mut film = [0; 8];
            let mut scratch = [0; 8];
            let mut fail = Some(fail_after);
            'attempt: loop {
                let cap = retry.limit(Work { rows: 4, stages: 1 });
                let mut done = 0;
                for phase in 0..=1 {
                    for start in (0..8).step_by(cap.rows as usize) {
                        for p in start..(start + cap.rows as usize).min(8) {
                            if counts[p] != 0 {
                                if phase == 0 {
                                    scratch[p] = counts[p];
                                } else {
                                    scratch[p] += 1;
                                }
                            }
                            done += 1;
                            if fail == Some(done) {
                                retry.interrupt(cap).unwrap();
                                fail = None;
                                continue 'attempt;
                            }
                        }
                    }
                }
                retry.publish();
                for p in 0..8 {
                    if counts[p] != 0 {
                        counts[p] += 4;
                        film[p] += scratch[p];
                    }
                }
                break;
            }
            assert_eq!(counts, [8, 0, 12, 8, 8, 0, 8, 12]);
            assert_eq!(film, [5, 0, 9, 5, 5, 0, 5, 9]);
        }
    }

    #[test]
    fn pressure_mid_upload_keeps_every_row_and_the_original_staging_bound() {
        for (pitch, height) in [(1924, 317), (16384 * 16, 1671)] {
            let mut limit = Throttle::default();
            let mut y = 0;
            let mut spans = Vec::new();
            while y < height {
                let n = limit.strip_rows(pitch, height).unwrap().min(height - y);
                assert!(n > 0 && n * pitch <= UPLOAD);
                spans.extend(y..y + n);
                y += n;
                if y <= 3 * (UPLOAD / pitch) {
                    limit.observe(120., true);
                }
            }
            assert!(spans.into_iter().eq(0..height));
        }
    }

    #[test]
    fn queued_command_cannot_consume_stage_reduction() {
        for b in [15., 150.] {
            let mut t = Throttle::default();
            t.retire(150., true, true);
            t.retire(b, b > 100., true);
            assert!(t.active());
            assert_eq!(t.trace(2, 3, false).stages, 2);
            t.retire(15., false, false);
            assert!(!t.active());
        }
    }

    #[test]
    fn full_frame_profile_cannot_bypass_the_trace_limit() {
        assert!(check_serial(1920, 1080, 1, false).is_err());
        assert!(check_serial(256, 256, 1, false).is_ok());
        assert!(check_serial(256, 256, 1, true).is_err());
        assert!(check_serial(128, 128, 1, true).is_ok());
        assert!(check_serial(16384, 1, 4, false).is_ok());
        assert!(check_serial(16385, 1, 4, false).is_err());
        assert!(check_serial(u32::MAX, u32::MAX, 4, false).is_err());
    }

    #[test]
    fn dense_trace_budget_counts_sample_lanes() {
        for width in [1440, 1963, 2160, 2164, 8192, 16384] {
            for lanes in 1..=4 {
                let rows = trace_rows(width, lanes);
                if width * lanes > 1 << 14 {
                    assert!(rows.is_err());
                } else {
                    let rows = rows.unwrap();
                    assert!(rows >= 1 && rows * width * lanes <= 1 << 14);
                }
            }
        }
        assert!(trace_rows(0, 1).is_err());
        assert!(trace_rows(1, 0).is_err());
    }

    #[test]
    fn streamed_upload_preserves_pixels_and_checks_the_file_boundary() {
        let src: Vec<u8> = (0..32).collect();
        let mut input = &src[..];
        let mut dst = [0u8; 24];
        read_strip(&mut input, &mut dst[..12], true, None).unwrap();
        read_strip(&mut input, &mut dst[12..], true, Some(8)).unwrap();
        assert_eq!(dst.as_slice(), &src[..24]);
        for n in [7, 9] {
            assert!(read_strip(&mut &src[..], &mut dst, true, Some(n)).is_err());
        }
        let nan = f32::NAN.to_le_bytes();
        assert!(read_strip(&mut &nan[..], &mut dst[..4], false, Some(0)).is_err());
    }

    #[test]
    fn upload_limits_cover_even_oversized_images_once() {
        for (width, height, bytes) in [(2048, 2048, 4), (4096, 4096, 4), (16_384, 16_383, 16), (2379, 1141, 16)] {
            let pitch = width * bytes;
            let rows = upload_rows(pitch).unwrap();
            let mut height_done = 0;
            for y in (0..height).step_by(rows) {
                assert_eq!(y, height_done);
                let strip = rows.min(height - y);
                assert!(strip * pitch <= UPLOAD);
                height_done += strip;
            }
            assert_eq!(height_done, height);
        }
    }

    #[test]
    fn command_limits_apply_before_adding_the_next_blas() {
        let mut batch = Batch::default();
        assert!(!batch.push(shape(TRIANGLES / 2, 0), 1).unwrap());
        assert!(!batch.push(shape(SEGMENTS / 32, 19), 1).unwrap());
        assert!(batch.push(shape(1, 0), SCRATCH).unwrap());
        assert!(batch.push(shape(1, 0), 1).unwrap());
        for _ in 1..BUILDS {
            assert!(!batch.push(shape(1, 0), 1).unwrap());
        }
        assert!(batch.push(shape(1, 0), 1).unwrap());
        assert!(batch.push(shape(1, 0), SCRATCH + 1).is_err());
        assert!(batch.push(shape(SEGMENTS / 1024 + 1, 1027), 1).is_err());
    }

    #[test]
    fn grass_patch_batch_is_partitioned_before_encoding() {
        let counts = [20_160, 12_936, 23_548];
        let plan = Meshes::new(&counts.map(|n| shape(n, 0))).unwrap();
        let mut batch = Batch::default();
        let mut total = 0;
        for &part in &plan.shapes {
            batch.push(part, 1).unwrap();
            assert!(batch.triangles <= 8192);
            total += part.count;
        }
        assert_eq!(total, 56_644);
        assert_eq!(SEGMENTS, 32768);
    }

    #[test]
    fn triangle_slices_keep_original_instance_and_primitive_ids() {
        for n in [TRIANGLES, TRIANGLES + 1, 1_608_448, 1_696_128] {
            let source = shape(n, 0);
            let plan = Meshes::new(&[source, shape(5, 19)]).unwrap();
            let mut desc: Vec<_> = [0, 1, 0].map(|i| instance(i, [0.; 3], IDENTITY)).into();
            let mut records = vec![0; 64 * 3];
            let mut copies = Vec::new();
            plan.expand(&mut desc, &mut records, &mut copies).unwrap();
            assert_eq!(&records[..192], &[0; 192]);
            assert_eq!(desc.len(), 1 + 2 * n.div_ceil(TRIANGLES) as usize);
            assert_eq!(plan.builds(1).count(), 1);
            for src in [0, 2] {
                let mut end = 0;
                for (k, id) in plan.builds(0).enumerate() {
                    let part = plan.shapes[id];
                    assert!(part.count <= TRIANGLES);
                    assert_eq!(part.base, source.base + 3 * end);
                    if k != 0 {
                        let (_, copy) = copies
                            .iter()
                            .find(|&&(s, d)| s == src && desc[d as usize].accelerationStructureIndex as usize == id)
                            .unwrap();
                        let p = *copy as usize * 64;
                        let word = |i: usize| f32::from_le_bytes(records[p + i..p + i + 4].try_into().unwrap());
                        assert_eq!((-word(52)) as u32 - 1, src);
                        assert_eq!(word(56) as u32, end);
                    }
                    end += part.count;
                }
                assert_eq!(end, n);
            }
        }
    }
}
