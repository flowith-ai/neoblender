//! OptiX consumer for the evaluated project snapshot. The CLI owns the
//! capture/finish transaction. This module never opens a .blend file.
use serde_json::Value;
use std::path::Path;

#[cfg(not(nb_cuda_built))]
pub fn render(_: &Path, _: u32, _: u32, _: bool) -> Result<Value, String> {
    Err("this build lacks the CUDA toolkit or OptiX SDK; rebuild with both and --features cuda".into())
}

#[cfg(nb_cuda_built)]
mod native;
#[cfg(nb_cuda_built)]
pub use native::render;
