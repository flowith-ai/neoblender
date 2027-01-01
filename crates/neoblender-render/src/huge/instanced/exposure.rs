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
}

pub(super) fn write_guides(dir: &Path, albedo: &Plane, normal: &Plane) -> Result<()> {
    for (name, plane) in [("albedo", albedo), ("normal", normal)] {
        let bytes: Vec<_> = plane.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("{name}.rgb")), bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Exposure {
    pub fn sample(&mut self, dir: &Path, spp: u32, seed: u32) -> Result<Value> {
        if !CAMERA_SPP.contains(&spp) || !CAMERA_SPP.contains(&(self.samples + spp)) {
            return Err("invalid shutter sample budget".into());
        }
        std::thread::scope(|scope| autoreleasepool(|_| render_inner(scope, dir, spp, seed, 1, "combined", Some(self))))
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
