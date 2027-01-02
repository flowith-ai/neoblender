//! Temporal integration of evaluated snapshots. Accumulate in linear light
//! with premultiplied coverage. OIDN sees one film with matching guides.
use super::*;

type Plane = Vec<[f32; 3]>;

#[derive(Default)]
pub struct Exposure {
    size: (u32, u32),
    samples: u32,
    rgba: Vec<[f32; 4]>,
    guides: Option<(Plane, Plane)>,
    denoise: bool,
    save_guides: bool,
    extra: Vec<f32>,
    stride: usize,
    pub(super) capture: Option<(std::path::PathBuf, Spec)>,
    pub(super) step: usize,
    pub(super) programs: Option<Prepared>,
    pub(super) environment: Option<Environment>,
    pub(super) geometry: Option<(bool, Vec<As>)>,
    pub(super) textures: Option<(Vec<NodeTexture>, Vec<Obj<dyn MTLTexture>>)>,
    pub(super) pipelines: Option<(String, Vec<&'static str>, archive::Pipes)>,
    buffers: std::collections::BTreeMap<&'static str, Buffer>,
}

/// One captured environment per exposure. The table prefix contains BSDF
/// data and optional lamp maps. Never carry mesh light or walk tables
/// across poses. The GPU buffer is reusable only without such a suffix.
pub(super) struct Environment {
    pub(super) start: usize,
    pub(super) light: [f32; 4],
    pub(super) camera: Option<[f32; 4]>,
    pub(super) table: Vec<f32>,
    pub(super) uploaded: Option<Buffer>,
}

impl Environment {
    pub(super) fn matches(&self, prefix: &[f32]) -> bool {
        self.start == prefix.len() && self.table.iter().zip(prefix).all(|(a, b)| a.to_bits() == b.to_bits())
    }
}

/// Immutable within one capture until a patch changes a material.
/// Keep the atlas plan to pin the exact texture binding order.
pub(super) struct Prepared {
    pub(super) offsets: Vec<(usize, u32, u32)>,
    pub(super) layouts: Layouts,
    pub(super) shadows: Shadows,
    pub(super) features: features::Features,
    pub(super) max_regs: usize,
    pub(super) rows: usize,
    pub(super) atlas: Atlas,
    pub(super) buffer: Buffer,
}

pub(super) fn write_guides(dir: &Path, albedo: &Plane, normal: &Plane) -> Result<()> {
    for (name, plane) in [("albedo", albedo), ("normal", normal)] {
        let bytes: Vec<_> = plane.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("{name}.rgb")), bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Only data produced by the private project capture may update a stratum.
/// All file names are derived from the exposure index, never from the scene.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    camera: [[f32; 4]; 10],
    #[serde(default)]
    pub(super) world_map: bool,
    lamps: Vec<[[f32; 4]; 6]>,
    lamp_ranges: Vec<[f32; 4]>,
    placements: Vec<u32>,
    #[serde(default)]
    selections: Vec<(u32, u32, f32)>,
    pub(super) meshes: Vec<usize>,
    materials: std::collections::BTreeMap<String, Value>,
    #[serde(skip)]
    pub(super) edited: bool,
}

impl Step {
    pub(super) fn load(folder: &Path, step: usize, spec: &mut Spec) -> Result<Self> {
        let path = folder.join(format!("step-{step}.json"));
        let mut patch: Self =
            serde_json::from_slice(&std::fs::read(path).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        spec.camera = patch.camera;
        spec.lamps = std::mem::take(&mut patch.lamps);
        spec.lamp_ranges = std::mem::take(&mut patch.lamp_ranges);
        patch.edited = Self::apply_materials(&patch.materials, &mut spec.materials)?;
        Ok(patch)
    }

    fn apply_materials(changes: &std::collections::BTreeMap<String, Value>, materials: &mut [Value]) -> Result<bool> {
        let mut edited = false;
        for material in materials {
            let Some(name) = material["name"].as_str() else {
                continue;
            };
            if let Some(program) = changes.get(name) {
                if program["channels"] != material["channels"]
                    || program["node_graph"]["attribute"] != material["node_graph"]["attribute"]
                {
                    return Err(format!("{name}: attribute binding changed inside shutter"));
                }
                // Preserve per-object bounds, UV offsets and material IDs.
                // The normal program validator still runs after the patch.
                for (key, value) in program.as_object().ok_or("invalid time-varying shader")? {
                    if key != "channels" && material.get(key) != Some(value) {
                        edited = true;
                        material[key] = value.clone();
                    }
                }
            }
        }
        Ok(edited)
    }

    pub(super) fn update(
        &self,
        folder: &Path,
        step: usize,
        spec: &Spec,
        instances: &mut Buffer,
        corners: &mut Buffer,
    ) -> Result<()> {
        let file = File::open(folder.join(format!("step-{step}.bin"))).map_err(|e| e.to_string())?;
        let mut input = BufReader::new(file);
        for &index in &self.placements {
            if index >= spec.stats.placements {
                return Err("shutter placement out of bounds".into());
            }
            let dst = &mut region(instances, index, 1, 64)?[..48];
            input.read_exact(dst).map_err(|e| e.to_string())?;
            validate_positions(dst)?;
        }
        // A slot can select a different captured mesh while sharing its
        // immutable vertices and BLAS. Preserve the visibility and owner.
        // Each frame starts with a private copy of the original instances.
        for &(slot, asset, random) in &self.selections {
            if slot >= spec.stats.placements || !(0.0..=1.0).contains(&random) {
                return Err("invalid sequence instance".into());
            }
            let record = region(instances, slot, 1, 64)?;
            select_instance(record, &spec.assets, asset, random)?;
        }
        for &index in &self.meshes {
            let asset = spec.assets.get(index).ok_or("shutter mesh out of range")?;
            let count = asset.count.checked_mul(3).ok_or("shutter triangle count")?;
            if asset.stride != 0 || asset.base.checked_add(count).is_none_or(|end| end > spec.stats.corners) {
                return Err("shutter mesh outside corner stream".into());
            }
            let dst = region(corners, asset.base, count, 32)?;
            input.read_exact(dst).map_err(|e| e.to_string())?;
            validate_positions(dst)?;
        }
        if input.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
            return Err("overlong shutter stream".into());
        }
        Ok(())
    }
}

fn select_instance(record: &mut [u8], assets: &[Shape], asset: u32, random: f32) -> Result<()> {
    let source = f32::from_le_bytes(record[48..52].try_into().unwrap());
    let before = assets.get(source as usize).ok_or("unknown instance source")?;
    let after = assets.get(asset as usize).ok_or("unknown instance prototype")?;
    if before.stride != 0 || after.stride != 0 || before.count != after.count {
        return Err("incompatible sequence instance".into());
    }
    record[48..52].copy_from_slice(&(asset as f32).to_le_bytes());
    record[56..60].copy_from_slice(&random.to_le_bytes());
    Ok(())
}

impl Exposure {
    pub(super) fn stream(
        &mut self,
        d: &Device,
        dir: &Path,
        name: &'static str,
        count: u32,
        stride: u32,
    ) -> Result<Buffer> {
        if let Some(buffer) = self.buffers.get(name) {
            return Ok(buffer.clone());
        }
        let buffer = read_stream(d, dir, name, count, stride)?;
        self.buffers.insert(name, buffer.clone());
        Ok(buffer)
    }

    /// Reuse an immutable capture across independent output frames.
    /// Each frame writes its own camera film and guides through the ordinary
    /// still path. Nothing from the preceding frame enters its pixel sums.
    pub fn frame(&mut self, dir: &Path, spp: u32, seed: u32) -> Result<Value> {
        if !CAMERA_SPP.contains(&spp) || self.samples != 0 || !dir.join("shutter-cache").is_file() {
            return Err("invalid project sequence".into());
        }
        std::thread::scope(|scope| {
            autoreleasepool(|_| render_inner(scope, dir, spp, seed, 1, "combined", Input::Sequence(self)))
        })
    }

    pub fn sample(&mut self, dir: &Path, spp: u32, seed: u32) -> Result<Value> {
        if !CAMERA_SPP.contains(&spp) || !CAMERA_SPP.contains(&(self.samples + spp)) {
            return Err("invalid shutter sample budget".into());
        }
        std::thread::scope(|scope| {
            autoreleasepool(|_| render_inner(scope, dir, spp, seed, 1, "combined", Input::Exposure(self)))
        })
    }

    pub(super) fn add(
        &mut self,
        w: u32,
        h: u32,
        spp: u32,
        film: &[u8],
        denoise: bool,
        save_guides: bool,
    ) -> Result<()> {
        let n = w as usize * h as usize;
        let stride = film.len().checked_div(n).ok_or("empty shutter film")?;
        if !(48..=144).contains(&stride) || stride % 16 != 0 || film.len() != n * stride {
            return Err("invalid shutter film".into());
        }
        if self.samples == 0 {
            self.size = (w, h);
            self.rgba = vec![[0.; 4]; n];
            self.stride = stride;
            self.denoise = denoise;
            self.save_guides = save_guides;
            if stride != 48 {
                self.extra = vec![0.; n * (stride / 4 - 4)];
            }
            self.guides = (denoise || save_guides).then(|| (vec![[0.; 3]; n], vec![[0.; 3]; n]));
        }
        if self.size != (w, h) || self.denoise != denoise || self.save_guides != save_guides || self.stride != stride {
            return Err("resolution or denoising changed during exposure".into());
        }
        // Metal returns sums, including alpha. Never average a stratum twice.
        if stride != 48 {
            for (dst, px) in self
                .extra
                .chunks_exact_mut(stride / 4 - 4)
                .zip(film.chunks_exact(stride))
            {
                for (i, (out, bytes)) in dst.iter_mut().zip(px[16..].chunks_exact(4)).enumerate() {
                    // Z is an unfiltered first-sample distance, not radiance.
                    if i != 3 || self.samples == 0 {
                        *out += f32::from_le_bytes(bytes.try_into().unwrap());
                    }
                }
            }
        }
        for (acc, px) in self.rgba.iter_mut().zip(film.chunks_exact(stride)) {
            for (out, bytes) in acc.iter_mut().zip(px.chunks_exact(4)) {
                *out += f32::from_le_bytes(bytes.try_into().unwrap());
            }
        }
        self.samples += spp;
        Ok(())
    }

    pub(super) fn add_guides(&mut self, spp: u32, src: &(Plane, Plane)) -> Result<()> {
        let dst = self.guides.as_mut().ok_or("unexpected shutter guides")?;
        for (dst, src) in [(&mut dst.0, &src.0), (&mut dst.1, &src.1)] {
            if dst.len() != src.len() {
                return Err("invalid shutter guide size".into());
            }
            // guides::fold returns averages, unlike the Combined film.
            for (a, b) in dst.iter_mut().flatten().zip(src.iter().flatten()) {
                *a += *b * spp as f32;
            }
        }
        Ok(())
    }

    /// Complete one shutter without carrying film energy or guides into
    /// the next frame. Keep only the validated immutable capture resources.
    pub fn finish_frame(&mut self, dir: &Path, samples: u32) -> Result<Option<String>> {
        let mut film = std::mem::take(self);
        self.capture = film.capture.take();
        self.step = film.step;
        self.programs = film.programs.take();
        self.geometry = film.geometry.take();
        self.textures = film.textures.take();
        self.pipelines = film.pipelines.take();
        self.buffers = std::mem::take(&mut film.buffers);
        film.finish(dir, samples)
    }

    pub fn finish(self, dir: &Path, samples: u32) -> Result<Option<String>> {
        if samples == 0 || samples != self.samples {
            return Err("incomplete shutter exposure".into());
        }
        let out = File::create(dir.join("combined-0.film")).map_err(|e| e.to_string())?;
        let mut out = std::io::BufWriter::new(out);
        let mut bytes = vec![0; self.stride];
        let mut extra = self.extra.chunks_exact(self.stride / 4 - 4);
        for px in &self.rgba {
            let values = px.iter().chain(extra.next().unwrap_or_default());
            for (dst, value) in bytes.chunks_exact_mut(4).zip(values) {
                dst.copy_from_slice(&value.to_le_bytes());
            }
            out.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        out.flush().map_err(|e| e.to_string())?;
        let Some((mut albedo, mut normal)) = self.guides else {
            return Ok(None);
        };
        let inv = 1. / samples as f32;
        for v in albedo.iter_mut().chain(&mut normal).flatten() {
            *v *= inv;
        }
        if self.save_guides {
            write_guides(dir, &albedo, &normal)?;
        }
        if !self.denoise {
            return Ok(None);
        }
        let color: Plane = self.rgba.iter().map(|p| std::array::from_fn(|j| p[j] * inv)).collect();
        let (w, h) = self.size;
        let (rgb, device) = crate::oidn::denoise_camera_film(w as usize, h as usize, &color, &albedo, &normal)
            .ok_or("shutter denoising failed, check OIDN or pass --no-denoise")?;
        if rgb.len() != color.len() || !rgb.iter().flatten().all(|v| v.is_finite()) {
            return Err("invalid shutter denoiser output".into());
        }
        let bytes: Vec<_> = rgb.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join("denoised.rgb"), bytes).map_err(|e| e.to_string())?;
        Ok(Some(format!("oidn_{device}")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prototype_switch_keeps_placement_masks_pose_and_owner() {
        let shape = |count| Shape {
            base: 0,
            count,
            stride: 0,
            channel: 0,
            mat: 0,
            shadow_terminator_geometry_offset: 0.1,
        };
        let assets = [shape(12), shape(12), shape(15)];
        let mut record = [9; 64];
        record[48..52].copy_from_slice(&0f32.to_le_bytes());
        select_instance(&mut record, &assets, 1, 0.625).unwrap();
        assert_eq!(&record[48..52], &1f32.to_le_bytes());
        assert_eq!(&record[56..60], &0.625f32.to_le_bytes());
        assert_eq!(&record[..48], &[9; 48]);
        assert_eq!(&record[52..56], &[9; 4]);
        assert_eq!(&record[60..], &[9; 4]);
        assert!(select_instance(&mut record, &assets, 2, 0.).is_err());
        assert!(select_instance(&mut record, &assets, 3, 0.).is_err());
    }

    #[test]
    fn captured_world_requires_the_exact_prefix_including_lamp_bits() {
        let sky = super::Environment {
            start: 2,
            light: [0.; 4],
            camera: None,
            table: vec![1., -0., 9.],
            uploaded: None,
        };
        assert!(sky.matches(&[1., -0.]));
        assert!(!sky.matches(&[1., 0.]));
        assert!(!sky.matches(&[1.]));
        assert!(!sky.matches(&[1., -0., 9.]));
    }

    #[test]
    fn shutter_reuses_only_unchanged_programs_and_still_validates_bindings() {
        let mat = json!({"name":"A","channels":[],"node_graph":{"value":1}});
        let mut slots = [mat.clone(), mat.clone()];
        let patch = [(String::from("A"), mat)].into_iter().collect();
        assert!(!Step::apply_materials(&patch, &mut slots).unwrap());
        slots[1]["node_graph"]["value"] = json!(2);
        assert!(Step::apply_materials(&patch, &mut slots).unwrap());
        assert_eq!(slots[0], slots[1]);
        slots[0]["channels"] = json!(["uv"]);
        assert!(Step::apply_materials(&patch, &mut slots).is_err());
    }

    #[test]
    fn extended_shutter_accumulates_coverage_but_keeps_unfiltered_depth() {
        let mut exposure = Exposure::default();
        for z in [3_f32, 7.] {
            let mut film = [0u8; 80];
            film[28..32].copy_from_slice(&z.to_le_bytes());
            film[60..64].copy_from_slice(&0.25_f32.to_le_bytes());
            film[64..68].copy_from_slice(&0.5_f32.to_le_bytes());
            exposure.add(1, 1, 1, &film, false, true).unwrap();
        }
        assert_eq!(exposure.extra[3], 3.);
        assert_eq!(exposure.extra[11], 0.5);
        assert_eq!(exposure.extra[12], 1.);
        assert!(exposure.add(1, 1, 2, &[0; 64], false, true).is_err());
        assert_eq!(exposure.samples, 2);
    }

    #[test]
    fn combines_unequal_strata_and_fractional_coverage_before_denoising() {
        let mut exposure = Exposure::default();
        for (n, c) in [(1, 0.25_f32), (2, 0.5)] {
            let mut film = [0; 48];
            for x in film[..16].chunks_exact_mut(4) {
                x.copy_from_slice(&(c * n as f32).to_le_bytes());
            }
            exposure.add(1, 1, n, &film, true, false).unwrap();
            exposure.add_guides(n, &(vec![[c; 3]], vec![[-c; 3]])).unwrap();
        }
        assert_eq!(exposure.rgba[0], [1.25; 4]);
        assert_eq!(exposure.guides.as_ref().unwrap().1[0], [-1.25; 3]);
        assert!(exposure.add(1, 1, 1, &[0; 48], false, false).is_err());
        assert!(exposure.add(1, 2, 1, &[0; 96], true, false).is_err());
        assert_eq!(exposure.samples, 3);
    }
}
