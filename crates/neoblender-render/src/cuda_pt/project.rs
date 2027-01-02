//! OptiX consumer for the evaluated project snapshot. The CLI owns the
//! capture/finish transaction. This module never opens a .blend file.
use serde_json::Value;
use std::path::Path;

pub fn render(dir: &Path, samples: u32, seed: u32, strict: bool) -> Result<Value, String> {
    render_interruptible(dir, samples, seed, strict, None)
}

#[cfg(not(nb_cuda_built))]
pub fn render_interruptible(
    _: &Path,
    _: u32,
    _: u32,
    _: bool,
    _: Option<extern "C" fn() -> i32>,
) -> Result<Value, String> {
    Err("this build lacks the CUDA toolkit or OptiX SDK; rebuild with both and --features cuda".into())
}

#[cfg(nb_cuda_built)]
mod native;
#[cfg(nb_cuda_built)]
pub use native::{render_interruptible, Exposure};

#[cfg(not(nb_cuda_built))]
pub struct Exposure;
#[cfg(not(nb_cuda_built))]
impl Exposure {
    pub fn new(_: bool, _: bool, _: Option<extern "C" fn() -> i32>) -> Self {
        Self
    }
    pub fn sample(&mut self, dir: &Path, samples: u32, seed: u32) -> Result<Value, String> {
        render(dir, samples, seed, false)
    }
    pub fn finish(self, _: &Path, _: u32) -> Result<Option<String>, String> {
        Err("this build lacks the CUDA toolkit or OptiX SDK".into())
    }
}
