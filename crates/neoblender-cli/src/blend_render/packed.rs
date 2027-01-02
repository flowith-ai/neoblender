//! Drain the reader's sequential, atomically renamed PNG requests.
//! Only the parent touches the native destination. The final reader fence
//! also joins all decoders, before the Metal upload or snapshot publication.
use std::collections::VecDeque;
use std::fs;
use std::io::{self, BufReader, Read, Write};
use std::path::Path;
use std::thread::{self, JoinHandle};

#[derive(Default)]
pub(super) struct Batch {
    next: usize,
    active: VecDeque<JoinHandle<Result<(), String>>>,
}

impl Batch {
    fn join_one(&mut self) -> Result<(), String> {
        self.active
            .pop_front()
            .unwrap()
            .join()
            .map_err(|_| "PNG decoder failed")?
    }

    pub(super) fn pump(&mut self, dir: &Path, finish: bool) -> Result<(), String> {
        while self.active.front().is_some_and(JoinHandle::is_finished) {
            self.join_one()?;
        }
        while finish || self.active.len() < 2 {
            let source = dir.join(format!("embedded-{}.png-job", self.next));
            if !source.try_exists().map_err(|e| e.to_string())? {
                break;
            }
            if self.active.len() == 2 {
                self.join_one()?;
            }
            self.next += 1;
            self.active.push_back(
                thread::Builder::new()
                    .name("packed-texture".into())
                    .spawn(move || decode(&source).map_err(|e| e.to_string()))
                    .map_err(|e| e.to_string())?,
            );
        }
        if finish {
            while !self.active.is_empty() {
                self.join_one()?;
            }
        }
        Ok(())
    }
}

impl Drop for Batch {
    fn drop(&mut self) {
        for worker in self.active.drain(..) {
            let _ = worker.join();
        }
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "unsupported packed PNG")
}

fn decode(source: &Path) -> io::Result<()> {
    let mut f = BufReader::new(fs::File::open(source)?);
    let mut header = [0; 5];
    f.read_exact(&mut header)?;
    let index = u32::from_le_bytes(header[..4].try_into().unwrap());
    let mut decoder = png::Decoder::new(f);
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info()?;
    let info = reader.info();
    if info.interlaced
        || info.animation_control.is_some()
        || info.trns.is_some()
        || info.bit_depth != png::BitDepth::Eight
        || !(1..=8192).contains(&info.width)
        || !(1..=8192).contains(&info.height)
        || header[4] > 2
    {
        return Err(invalid());
    }
    let (w, h) = (info.width as usize, info.height as usize);
    let channels = match info.color_type {
        png::ColorType::Grayscale => 1,
        png::ColorType::Rgb => 3,
        png::ColorType::Rgba => 4,
        _ => return Err(invalid()),
    };
    let mut image = vec![255; (w * h).next_multiple_of(4) * 4];
    image[w * h * 4..].fill(0);
    for line in image[..w * h * 4].rchunks_exact_mut(4 * w) {
        let row = reader.next_row()?.ok_or_else(invalid)?;
        let src = row.data();
        if src.len() != w * channels {
            return Err(invalid());
        }
        match channels {
            1 => {
                for (p, &v) in line.chunks_exact_mut(4).zip(src) {
                    p[..3].fill(v)
                }
            }
            3 => {
                for (p, rgb) in line.chunks_exact_mut(4).zip(src.chunks_exact(3)) {
                    p[..3].copy_from_slice(rgb)
                }
            }
            _ => {
                line.copy_from_slice(src);
                match header[4] {
                    // Exact rounding for byte colors. 255 is odd, so no ties.
                    1 => {
                        for p in line.chunks_exact_mut(4) {
                            let alpha = u16::from(p[3]);
                            if alpha != 255 {
                                for c in &mut p[..3] {
                                    *c = ((u16::from(*c) * alpha + 127) / 255) as u8;
                                }
                            }
                        }
                    }
                    2 => {
                        for p in line.chunks_exact_mut(4) {
                            p[3] = 255
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    reader.finish()?;
    drop(reader);
    let dest = source.with_file_name(format!("node{index}.rgba"));
    fs::File::create_new(dest)?.write_all(&image)?;
    fs::remove_file(source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn request(folder: &Path, index: u8, mode: u8, pixels: &[u8]) {
        let mut file = fs::File::create_new(folder.join(format!("embedded-{index}.png-job"))).unwrap();
        file.write_all(&[index, 0, 0, 0, mode]).unwrap();
        let mut enc = png::Encoder::new(file, 1, 2);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(pixels).unwrap();
    }

    #[test]
    fn final_fence_joins_flips_premultiplies_and_pads() {
        let dir = std::env::temp_dir().join(format!("nb-png-fence-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let pixels = [10, 20, 30, 255, 200, 7, 1, 128];
        for mode in 0..=2 {
            request(&dir, mode, mode, &pixels);
        }
        let mut batch = Batch::default();
        batch.pump(&dir, false).unwrap();
        batch.pump(&dir, true).unwrap();
        for (mode, lower) in [[200, 7, 1, 128], [100, 4, 1, 128], [200, 7, 1, 255]]
            .iter()
            .enumerate()
        {
            let got = fs::read(dir.join(format!("node{mode}.rgba"))).unwrap();
            assert_eq!(&got[..4], lower);
            assert_eq!(&got[4..8], &pixels[..4]);
            assert_eq!(&got[8..], &[0; 8]);
        }
        fs::write(dir.join("embedded-3.png-job"), b"truncated").unwrap();
        assert!(batch.pump(&dir, true).is_err());
        assert!(!dir.join("node3.rgba").exists());
        fs::remove_dir_all(dir).unwrap();
    }
}
