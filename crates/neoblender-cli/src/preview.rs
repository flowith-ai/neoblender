//! Animation review is isolated from delivery rendering. Stream each pose
//! once, using the same image for the movie, contact sheet and pulse test.
mod checks;
mod geometry;
mod sheet;

use base64::Engine;
use checks::{Findings, Flicker, Motion};
use geometry::Geometry;
use neoblender_ir::Scene;
use neoblender_render::pathtracer::playblast::{Clip, Lens, Quality};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

#[derive(Default)]
struct Options {
    accurate: bool,
    out: Option<PathBuf>,
    width: Option<u32>,
    height: Option<u32>,
    aspect: Option<String>,
    subject: Option<String>,
    allow: Vec<(String, String)>,
    no_cache: bool,
}

impl Options {
    fn dimensions(&self) -> Result<(u32, u32), String> {
        let size = match (self.width, self.height, self.aspect.as_deref()) {
            (Some(w), Some(h), None) => (w, h),
            (None, None, aspect) => {
                let (w, h) = aspect.unwrap_or("16:9").split_once(':').ok_or("--aspect expects W:H")?;
                let w = positive(w)?;
                let h = positive(h)?;
                let long = if self.accurate { 480. } else { 300. };
                let side = |x: u32| 2 * (long * 0.5 * x as f64 / w.max(h) as f64).round() as u32;
                (side(w), side(h))
            }
            _ => return Err("Use --aspect W:H or provide both -W and -H".into()),
        };
        if [size.0, size.1].iter().any(|x| !(8..=1024).contains(x) || x % 2 != 0) {
            return Err("Preview needs even dimensions from 8 to 1024. Use render for delivery sizes.".into());
        }
        Ok(size)
    }

    fn allow(&mut self, s: &str) -> Result<(), String> {
        let (a, b) = s.split_once(':').ok_or("Expected contact pair A:B")?;
        if [a, b]
            .iter()
            .any(|x| x.is_empty() || x.trim_end_matches('*').contains('*') || x.contains(':') || x.ends_with("**"))
        {
            return Err("Expected contact pair A:B with optional trailing * on each ID".into());
        }
        self.allow.push((a.into(), b.into()));
        Ok(())
    }
}

fn positive(s: &str) -> Result<u32, String> {
    s.parse()
        .ok()
        .filter(|&x| x > 0)
        .ok_or_else(|| format!("Expected positive integer, got {s}"))
}

pub(super) fn run(args: &[String]) -> Result<(), String> {
    let mut it = args.iter();
    let input = it.next().ok_or("usage: neoblender preview scene.json [--accurate]")?;
    let mut opts = Options::default();
    while let Some(flag) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{flag} requires a value"));
        match flag.as_str() {
            "--accurate" => opts.accurate = true,
            "--no-cache" => opts.no_cache = true,
            "--out" | "-o" => opts.out = Some(value()?.into()),
            "--subject" => opts.subject = Some(value()?.clone()),
            "--allow-contact" => opts.allow(value()?)?,
            "--aspect" => opts.aspect = Some(value()?.clone()),
            "-W" | "--width" => opts.width = Some(positive(value()?)?),
            "-H" | "--height" => opts.height = Some(positive(value()?)?),
            _ => return Err(format!("Unknown preview option {flag}")),
        }
    }
    let mut scene = crate::check::load_scene(input, None)?;
    neoblender_render::pathtracer::playblast::bind_images(&mut scene, Path::new(input))?;
    let result = review(&scene, Some(Path::new(input)), opts)?;
    if crate::json_mode() {
        crate::report_field("preview", result.report);
    } else {
        println!("{}", result.summary);
    }
    Ok(())
}

pub(super) fn mcp(scene: &Scene, args: &Value) -> Result<Vec<Value>, String> {
    use crate::requests::{flag, number};
    let text = |key: &str| {
        args.get(key)
            .map(|v| v.as_str().ok_or_else(|| format!("{key} must be a string")))
            .transpose()
    };
    let mut opts = Options {
        accurate: flag(args, "accurate", false)?,
        out: text("out")?.map(PathBuf::from),
        width: number(args, "width")?,
        height: number(args, "height")?,
        subject: text("subject")?.map(str::to_owned),
        ..Default::default()
    };
    if let Some(pairs) = args.get("allow_contact") {
        for pair in pairs.as_array().ok_or("allow_contact must be an array")? {
            opts.allow(pair.as_str().ok_or("Expected A:B")?)?;
        }
    }
    if let Some(key) = args.as_object().and_then(|map| {
        map.keys().find(|k| {
            !matches!(
                k.as_str(),
                "mode" | "out" | "width" | "height" | "subject" | "accurate" | "allow_contact"
            )
        })
    }) {
        return Err(format!("{key} is not supported in preview mode"));
    }
    let result = review(scene, None, opts)?;
    let data = base64::engine::general_purpose::STANDARD.encode(result.png);
    Ok(vec![
        json!({"type":"text","text":result.summary}),
        json!({"type":"text","text":result.report.to_string()}),
        json!({"type":"image","mimeType":"image/png","data":data}),
    ])
}

struct ResultSet {
    png: Vec<u8>,
    summary: String,
    report: Value,
}

fn review(scene: &Scene, input: Option<&Path>, opts: Options) -> Result<ResultSet, String> {
    let size = opts.dimensions()?;
    let timeline = scene.timeline;
    if timeline.end_frame < timeline.start_frame || !(1.0..=120.0).contains(&timeline.fps) {
        return Err("Preview needs an ordered timeline at 1–120 fps".into());
    }
    let geo = Geometry::new(scene);
    if let Some(id) = &opts.subject {
        if !geo.has_subject(id) {
            return Err(format!("No camera-visible mesh under subject '{id}'"));
        }
    }
    let mut subject = opts.subject.clone();
    let mode = if opts.accurate { "accurate" } else { "fast" };
    let quality = if opts.accurate {
        Quality::Accurate
    } else {
        Quality::Fast
    };
    let out = opts.out.unwrap_or_else(|| {
        input
            .unwrap_or(Path::new("neoblender"))
            .with_extension(format!("{mode}.mp4"))
    });
    if !out.extension().is_some_and(|s| s.eq_ignore_ascii_case("mp4")) {
        return Err("preview --out expects an .mp4 path".into());
    }
    let png_path = out.with_extension("sheet.png");
    let report_path = out.with_extension("checks.json");
    let mut files = crate::destinations::Files::default();
    if let Some(source) = input {
        files.add("input", source)?;
    }
    files.add("movie", &out)?;
    files.add("sheet", &png_path)?;
    files.add("report", &report_path)?;
    let _scope = neoblender_render::studio_render_scope(scene);
    neoblender_render::apply_render_settings(scene);
    let mut clip = Clip::new(scene, size, quality, (!opts.no_cache).then_some(input.unwrap_or(&out)));
    let mut sampler = neoblender_kernel::FrameSampler::new(scene);
    let mut sheet = sheet::Sheet::new(timeline, size);
    let mut motion = Motion::new(scene);
    let mut flicker = Flicker::default();
    let mut issues = Findings::default();
    let mut check_time = std::time::Duration::ZERO;
    let frames = (timeline.start_frame..=timeline.end_frame).enumerate().map(|(i, f)| {
        let pose = sampler.sample(f as f64);
        let lens = Lens::at(scene, pose, size.0 as f64 / size.1 as f64);
        let img = clip.frame(pose, i);
        let start = std::time::Instant::now();
        motion.inspect(pose, lens, &mut issues);
        geo.inspect(scene, pose, lens, &mut subject, &opts.allow, &mut issues)?;
        let tiles = flicker.pulses(&img);
        if !tiles.is_empty() {
            let surface = geo.pulse_surface(scene, f - 1, size.0 as f64 / size.1 as f64, &tiles)?;
            issues.add(
                f - 1,
                "flicker",
                &surface,
                None,
                &format!(
                    "One-frame luma pulse in {}/64 tiles; most frequent surface at tile centers",
                    tiles.len()
                ),
            );
        }
        check_time += start.elapsed();
        sheet.take(f, &img);
        Ok(img)
    });
    let count = neoblender_render::video::encode_rgba_video(frames, size.0, size.1, timeline.fps, &out)?;
    crate::artifact(
        &out,
        "mp4",
        json!({"frames":count,"width":size.0,"height":size.1,"mode":mode}),
    );
    let png = sheet.image.encode_png();
    std::fs::write(&png_path, &png).map_err(|e| format!("write {}: {e}", png_path.display()))?;
    crate::artifact(&png_path, "png", json!({"frames":sheet.frames}));
    issues.list.sort_by_key(|f| f.frame);
    let mut summary = format!(
        "{mode} preview: {} ({count} frames, {} rendered, {} cached, {} held)\nSheet: {}\nChecks: {}\nSubject: {} ({})",
        out.display(),
        clip.counts.rendered,
        clip.counts.cached,
        clip.counts.held,
        png_path.display(),
        report_path.display(),
        subject.as_deref().unwrap_or("none"),
        if opts.subject.is_some() {
            "explicit"
        } else {
            "automatic"
        }
    );
    if issues.list.is_empty() {
        summary.push_str("\nNo warnings from the sampled checks.");
    }
    for issue in &issues.list {
        let end = if issue.frame == issue.end_frame {
            String::new()
        } else {
            format!("-{}", issue.end_frame)
        };
        let other = issue.other.as_ref().map(|s| format!(" / {s}")).unwrap_or_default();
        summary.push_str(&format!(
            "\nF{}{} {} {}{}: {}",
            issue.frame, end, issue.kind, issue.object, other, issue.detail
        ));
    }
    let report = json!({"schema":"neoblender-preview-v1","mode":mode,"movie":out,"sheet":png_path,"report":report_path,
        "width":size.0,"height":size.1,"samples":quality.samples(),"frames":count,"fps":timeline.fps,"sheet_frames":sheet.frames,
        "cache_enabled":clip.caching(),"counts":clip.counts,"check_ms":check_time.as_secs_f64()*1000.,
        "subject":subject,"auto_subject":opts.subject.is_none(),"allow_contact":opts.allow,"issues":issues.list});
    std::fs::write(&report_path, serde_json::to_vec_pretty(&report).unwrap())
        .map_err(|e| format!("write {}: {e}", report_path.display()))?;
    crate::artifact(&report_path, "json", json!({"issues":issues.list.len()}));
    Ok(ResultSet { png, summary, report })
}

#[cfg(test)]
mod tests;
