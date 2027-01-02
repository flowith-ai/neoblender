//! One retry at the output boundary. A fresh attempt owns its film, scene
//! cache lease, encoder and temporal state. Never replay individual kernels
//! across a reset or parse an arbitrary caller's error text.
pub(crate) struct Attempt {
    pub(crate) retrying: bool,
    #[cfg(target_os = "macos")]
    epoch: Option<crate::metal_work::Epoch>,
}

impl Attempt {
    pub(crate) fn disable(&mut self) {
        #[cfg(target_os = "macos")]
        {
            self.epoch = None;
        }
    }

    pub(crate) fn check(&self) -> Result<(), String> {
        #[cfg(target_os = "macos")]
        if self.epoch.is_some_and(|e| e.reset()) {
            return Err("macOS reset the GPU during rendering, discarding GPU output".into());
        }
        Ok(())
    }
}

pub(crate) fn run<T>(
    metal: bool,
    output: &str,
    json_progress: bool,
    mut render: impl FnMut(&mut Attempt) -> Result<T, String>,
) -> Result<T, String> {
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (metal, output, json_progress);
        render(&mut Attempt { retrying: false })
    }
    #[cfg(target_os = "macos")]
    {
        use crate::metal_work::{drain, Epoch};
        let mut first = Attempt {
            retrying: false,
            epoch: metal.then(Epoch::current),
        };
        let error = match render(&mut first) {
            Err(e) if first.check().is_err() => e,
            other => return other,
        };

        // The failed call has already dropped its writers and released
        // its locks. Retire late completions before sampling a fresh epoch.
        drain();
        if json_progress {
            eprintln!(
                "{}",
                serde_json::json!({"event": "video_retry", "reason": "gpu_reset", "retry": 1, "error": error})
            );
        } else {
            eprintln!("nb: macOS reset the GPU during {output}. Retrying once ({error})");
        }
        let mut retry = Attempt {
            retrying: true,
            epoch: Some(Epoch::current()),
        };
        render(&mut retry).map_err(|reason| {
            format!("macOS reset the GPU during {output}. The automatic retry failed: {reason}. Please run the render again.")
        })
    }
}
