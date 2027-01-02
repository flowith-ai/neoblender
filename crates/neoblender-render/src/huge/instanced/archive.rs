//! Process independent cache for a complete instanced pipeline family. A
//! source key only locates the file. Metal still checks the actual descriptors,
//! the driver ABI and every specialized entry point before we claim a hit.
use super::*;
use objc2_foundation::NSURL;
use std::{
    collections::BTreeMap,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

pub(super) type Pipes = BTreeMap<&'static str, Obj<dyn MTLComputePipelineState>>;
type Archive = Obj<dyn MTLBinaryArchive>;
type Entry = (&'static str, Obj<dyn MTLFunction>);

fn directory() -> Option<PathBuf> {
    match std::env::var_os("NB_INSTANCED_ARCHIVES") {
        Some(s) if s.is_empty() => None,
        Some(s) => Some(PathBuf::from(s)),
        None => Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/Caches/NeoBlender/instanced-v1")),
    }
}

fn url(path: &Path) -> Result<Retained<NSURL>> {
    Ok(NSURL::fileURLWithPath(&NSString::from_str(
        path.to_str().ok_or("archive path")?,
    )))
}

fn open(device: &ProtocolObject<dyn MTLDevice>, path: Option<&Path>) -> Result<Archive> {
    let desc = MTLBinaryArchiveDescriptor::new();
    if let Some(path) = path {
        desc.setUrl(Some(&*url(path)?));
    }
    device
        .newBinaryArchiveWithDescriptor_error(&desc)
        .map_err(|e| e.localizedDescription().to_string())
}

fn publish(archive: &Archive, path: &Path) -> Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(path.parent().ok_or("cache directory")?).map_err(|e| e.to_string())?;
    let tmp = path.with_extension(format!(
        "{}-{}.part",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let saved = archive
        .serializeToURL_error(&*url(&tmp)?)
        .map_err(|e| e.localizedDescription().to_string())
        .and_then(|_| fs::rename(&tmp, path).map_err(|e| e.to_string()));
    if saved.is_err() {
        let _ = fs::remove_file(tmp);
    }
    saved
}

pub(super) fn compile(
    device: &ProtocolObject<dyn MTLDevice>,
    source: &str,
    names: &[&'static str],
    project: bool,
) -> Result<(Pipes, Value)> {
    let start = Instant::now();
    let ms = || 1000. * start.elapsed().as_secs_f64();
    // Project-specific shader graphs have a high first-use cost.
    // Optimize these libraries for code size and keep their archives
    // separate. Other capture paths retain their original keys and flags.
    let key = format!(
        "{:016x}-{:032x}{}",
        device.registryID(),
        crate::metal_pt::fnv1a_128(&[source.as_bytes(), names.join(",").as_bytes()]),
        if project { "-size" } else { "" }
    );
    let path = directory().map(|dir| dir.join(format!("{key}.metalarc")));
    let options = project.then(|| {
        let opts = MTLCompileOptions::new();
        opts.setOptimizationLevel(MTLLibraryOptimizationLevel::Size);
        opts
    });
    let lib = device
        .newLibraryWithSource_options_error(&NSString::from_str(source), options.as_deref())
        .map_err(|e| e.localizedDescription().to_string())?;
    let mut functions = vec![];
    for &name in names {
        let f = lib
            .newFunctionWithName(&NSString::from_str(name))
            .ok_or_else(|| format!("missing {name}"))?;
        functions.push((name, f));
    }
    let ir_ms = ms();
    let descriptor = |f: &ProtocolObject<dyn MTLFunction>| {
        let desc = MTLComputePipelineDescriptor::new();
        desc.setComputeFunction(Some(f));
        desc
    };
    let build = |entries: &[Entry], archive: Option<&Archive>| -> Result<Pipes> {
        let mut pipes = Pipes::new();
        for (name, f) in entries {
            let desc = descriptor(f);
            let options = if let Some(a) = archive {
                desc.setBinaryArchives(Some(&NSArray::from_slice(&[&**a])));
                MTLPipelineOption::FailOnBinaryArchiveMiss
            } else {
                MTLPipelineOption::empty()
            };
            let pso = device
                .newComputePipelineStateWithDescriptor_options_reflection_error(&desc, options, None)
                .map_err(|e| format!("{name} {}", e.localizedDescription()))?;
            pipes.insert(*name, pso);
        }
        Ok(pipes)
    };
    let mut status = "disabled";
    let mut reason = Vec::new();
    let mut pipes = None;
    let mut write_ms = 0.;
    // Keep the device's non-Send archives on their creating threads.
    // The small film and queue kernels can compile in parallel with the
    // path tracer. Old, complete archives remain usable with the same key.
    let split = project && functions.len() > 1;
    let mut size = None;
    if let Some(path) = &path {
        let support = path.with_extension("support.metalarc");
        status = "empty";
        if path.is_file() {
            let restore = || -> Result<Pipes> {
                let main = open(device, Some(path))?;
                if !split || !support.is_file() {
                    return build(&functions, Some(&main));
                }
                let mut loaded = build(&functions[..1], Some(&main))?;
                let rest = open(device, Some(&support))?;
                loaded.extend(build(&functions[1..], Some(&rest))?);
                Ok(loaded)
            };
            match restore() {
                Ok(p) => {
                    pipes = Some(p);
                    status = "hit";
                }
                Err(e) => {
                    reason.push(e);
                    status = "stale";
                }
            }
        }
        if pipes.is_none() {
            let harvest = |entries: &[Entry], dst: &Path| -> Result<(Pipes, f64, Option<String>)> {
                let archive = open(device, None)?;
                for (_, f) in entries {
                    archive
                        .addComputePipelineFunctionsWithDescriptor_error(&descriptor(f))
                        .map_err(|e| e.localizedDescription().to_string())?;
                }
                let built = build(entries, Some(&archive))?;
                let before = ms();
                let error = publish(&archive, dst).err();
                Ok((built, ms() - before, error))
            };
            let compiled = if split {
                std::thread::scope(|scope| {
                    let helper = std::thread::Builder::new()
                        .name("film-pipelines".into())
                        .spawn_scoped(scope, || autoreleasepool(|_| harvest(&functions[1..], &support)))
                        .map_err(|e| e.to_string())?;
                    let main = harvest(&functions[..1], path);
                    let (rest, duration, warning) = helper.join().map_err(|_| "film pipeline worker failed")??;
                    let (mut main, time, message) = main?;
                    main.extend(rest);
                    reason.extend(warning);
                    Ok((main, time.max(duration), message))
                })
            } else {
                harvest(&functions, path)
            };
            match compiled {
                Ok((p, elapsed, warning)) => {
                    pipes = Some(p);
                    write_ms = elapsed;
                    reason.extend(warning);
                }
                Err(e) => reason.push(e),
            }
        }
        size = fs::metadata(path).ok().map(|m| {
            let extra = if split {
                fs::metadata(&support).map_or(0, |m| m.len())
            } else {
                0
            };
            m.len().saturating_add(extra)
        });
    }
    let fallback = pipes.is_none();
    let pipes = match pipes {
        Some(p) => p,
        None => build(&functions, None)?,
    };
    Ok((
        pipes,
        json!({"status":status,"key":key,"entries":names,"bytes":size,"ir_ms":ir_ms,"write_ms":write_ms,"total_ms":ms(),"fallback":fallback,"errors":reason}),
    ))
}
