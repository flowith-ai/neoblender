//! Integrate the reader's exposure in linear space. The first snapshot is
//! immutable. Per-step packets are relative to that snapshot, not each other.
use super::*;
use std::io::{BufReader, Read};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Step {
    camera: [Row; 10],
    #[serde(default)]
    pub world_map: bool,
    lamps: Vec<[Row; 6]>,
    lamp_ranges: Vec<Row>,
    placements: Vec<usize>,
    meshes: Vec<usize>,
    materials: std::collections::BTreeMap<String, Value>,
}
impl Step {
    pub fn load(dir: &Path, step: usize, spec: &mut Spec) -> Result<Self, String> {
        let file = fs::File::open(dir.join(format!("step-{step}.json"))).map_err(|e| e.to_string())?;
        let mut patch: Self = serde_json::from_reader(BufReader::new(file)).map_err(|e| e.to_string())?;
        spec.camera = patch.camera;
        spec.lamps = std::mem::take(&mut patch.lamps);
        spec.lamp_ranges = std::mem::take(&mut patch.lamp_ranges);
        // A shader update may not rebind geometry buffers or material IDs.
        for material in &mut spec.materials {
            let Some(name) = material["name"].as_str() else {
                continue;
            };
            let Some(program) = patch.materials.get(name) else {
                continue;
            };
            if program["channels"] != material["channels"]
                || program["node_graph"]["attribute"] != material["node_graph"]["attribute"]
            {
                return Err(format!("{name}: attribute binding changed inside shutter"));
            }
            for (key, value) in program.as_object().ok_or("invalid shutter material")? {
                if key != "channels" {
                    material[key] = value.clone();
                }
            }
        }
        Ok(patch)
    }

    pub fn apply(
        &self,
        mut input: impl Read,
        assets: &[Asset],
        placements: &mut [[f32; 16]],
        corners: &mut [[f32; 8]],
    ) -> Result<(), String> {
        let mut patch = |values: &mut [f32]| -> Result<(), String> {
            input
                .read_exact(bytemuck::cast_slice_mut(values))
                .map_err(|e| e.to_string())?;
            if values.iter().any(|v| !v.is_finite()) {
                return Err("nonfinite shutter coordinates".into());
            }
            Ok(())
        };
        for &index in &self.placements {
            let dst = placements.get_mut(index).ok_or("shutter placement out of range")?;
            patch(&mut dst[..12])?;
        }
        for &index in &self.meshes {
            let asset = assets.get(index).ok_or("shutter mesh out of range")?;
            let count = asset.count.checked_mul(3).ok_or("shutter triangle count overflow")?;
            let end = asset.base.checked_add(count).ok_or("shutter corner overflow")?;
            if asset.stride != 0 {
                return Err("curve in triangle shutter stream".into());
            }
            let dst = corners
                .get_mut(asset.base as usize..end as usize)
                .ok_or("shutter corners out of bounds")?;
            patch(dst.as_flattened_mut())?;
        }
        if input.read(&mut [0]).map_err(|e| e.to_string())? != 0 {
            return Err("overlong shutter stream".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Layout {
    pub w: usize,
    pub h: usize,
    pub planes: u32,
    pub denoise: bool,
    pub save_guides: bool,
    pub mattes: u32,
    pub normal: bool,
}

pub(super) struct Film {
    pub layout: Layout,
    pub samples: u32,
    pub data: Vec<Row>,
}

impl Film {
    fn add(&mut self, next: Self) -> Result<(), String> {
        if self.layout != next.layout || self.data.len() != next.data.len() {
            return Err("shutter film layout changed".into());
        }
        let planes = self.layout.planes as usize;
        let pixels = self.layout.w * self.layout.h;
        for (i, (a, b)) in self.data.iter_mut().zip(next.data).enumerate() {
            // Z is the first sample's depth. All other planes and both
            // guides are sums, including premultiplied color and coverage.
            let depth = planes > 3 && i < pixels * planes && i % planes == 1;
            for k in 0..if depth { 3 } else { 4 } {
                a[k] += b[k];
            }
        }
        self.samples += next.samples;
        Ok(())
    }

    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let Layout {
            w,
            h,
            planes,
            denoise,
            save_guides,
            ..
        } = self.layout;
        let samples = self.samples;
        let (film, aux) = self.data.split_at(w * h * planes as usize);
        fs::write(dir.join("combined-0.film"), cast_slice(film)).map_err(|e| e.to_string())?;
        if !denoise && !save_guides {
            return Ok(());
        }
        let guide = |i: usize| {
            aux.chunks_exact(2)
                .map(|p| std::array::from_fn::<_, 3, _>(|j| p[i][j] / samples as f32))
                .collect::<Vec<_>>()
        };
        let albedo = guide(0);
        let normal = guide(1);
        if save_guides {
            for (name, values) in [("albedo", &albedo), ("normal", &normal)] {
                fs::write(dir.join(format!("{name}.rgb")), cast_slice(values)).map_err(|e| e.to_string())?;
            }
        }
        if denoise {
            let rgb = film
                .iter()
                .step_by(planes as usize)
                .map(|v| std::array::from_fn(|i| v[i] / samples as f32))
                .collect::<Vec<_>>();
            let clean = crate::oidn::denoise(w, h, &rgb, Some(&albedo), Some(&normal), samples)
                .ok_or("project requires OpenImageDenoise; install OIDN or use --no-denoise")?;
            fs::write(dir.join("denoised.rgb"), cast_slice(&clean)).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

pub struct Exposure {
    strict: bool,
    cancelled: Option<extern "C" fn() -> i32>,
    shared: bool,
    film: Option<Film>,
    samples: u32,
    steps: usize,
}

impl Exposure {
    pub fn new(shared: bool, strict: bool, cancelled: Option<extern "C" fn() -> i32>) -> Self {
        Self {
            shared,
            strict,
            cancelled,
            film: None,
            samples: 0,
            steps: 0,
        }
    }

    pub fn sample(&mut self, dir: &Path, samples: u32, seed: u32) -> Result<Value, String> {
        if self.steps >= 32 || samples == 0 || samples > 8192 - self.samples {
            return Err("invalid shutter sample budget".into());
        }
        let step = if self.shared { self.steps } else { 0 };
        let (film, report) = trace(dir, samples, seed, self.strict, self.cancelled, step)?;
        if let Some(sum) = &mut self.film {
            sum.add(film)?;
        } else {
            self.film = Some(film);
        }
        self.steps += 1;
        self.samples += samples;
        Ok(report)
    }

    pub fn finish(self, dir: &Path, samples: u32) -> Result<Option<String>, String> {
        let film = self.film.ok_or("empty exposure")?;
        if film.samples != samples || film.data.iter().flatten().any(|v| !v.is_finite()) {
            return Err("incomplete or nonfinite exposure".into());
        }
        film.write(dir)?;
        Ok(film.layout.denoise.then(|| "oidn_guided".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accumulates_sums_and_guides_but_uses_first_depth() {
        let frame = |samples, u| Film {
            layout: Layout {
                w: 1,
                h: 1,
                planes: 4,
                denoise: true,
                save_guides: false,
                mattes: 0,
                normal: false,
            },
            samples,
            data: vec![[u; 4]; 6],
        };
        let mut v = frame(1, 2.);
        v.add(frame(3, 12.)).unwrap();
        assert_eq!(v.samples, 4);
        assert_eq!(v.data[0], [14.; 4]);
        assert_eq!(v.data[1], [14., 14., 14., 2.]);
        assert_eq!(v.data[5], [14.; 4]);
        let mut wrong = frame(1, 1.);
        wrong.layout.denoise = false;
        assert!(v.add(wrong).is_err());
    }

    #[test]
    fn validates_temporal_payload_and_preserves_object_binding() {
        let step = Step {
            placements: vec![0],
            meshes: vec![0],
            world_map: false,
            lamps: vec![],
            lamp_ranges: vec![],
            materials: Default::default(),
            camera: [[0.; 4]; 10],
        };
        let assets = [Asset {
            mat: 0,
            base: 0,
            count: 1,
            stride: 0,
            channel: 0,
        }];
        let mut instances = [[9.; 16]];
        let mut points = [[0.; 8]; 3];
        let apply = |bytes: &[u8], inst: &mut [[f32; 16]], p: &mut [[f32; 8]]| step.apply(bytes, &assets, inst, p);
        let mut data = [1_f32; 37];
        apply(cast_slice(&data[..36]), &mut instances, &mut points).unwrap();
        assert_eq!(&instances[0][12..], &[9.; 4]);
        assert_eq!(points[2], [1.; 8]);
        assert!(apply(cast_slice(&data[..35]), &mut instances, &mut points).is_err());
        assert!(apply(cast_slice(&data), &mut instances, &mut points).is_err());
        data[19] = f32::NAN;
        assert!(apply(cast_slice(&data[..36]), &mut instances, &mut points).is_err());
    }
}
