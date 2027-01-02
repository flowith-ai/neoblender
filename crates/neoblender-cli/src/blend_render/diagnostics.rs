//! Present the most consequential issues first. Keep exact object and socket
//! paths in the JSON report, including diagnostics hidden by the line budget.

fn category(note: &str) -> (u8, &'static str) {
    for (index, (kind, markers)) in [
        (
            "Compositor",
            &[
                "skipping compositor",
                "empty mask",
                "Cryptomatte",
                "missing layer binding",
            ][..],
        ),
        (
            "Scene",
            &[
                "background only",
                "no active camera",
                "no enabled layer",
                "camera fallback",
            ],
        ),
        ("Shadow Catcher", &[" / Shadow Catcher"]),
        (
            "Visibility",
            &["object omitted", "missing linked library", "using saved value"],
        ),
        ("Motion", &["without motion blur", "camera cut"]),
        (
            "World",
            &[
                "using world color",
                "environment lighting",
                "world medium",
                "unsupported world",
            ],
        ),
        (
            "Geometry",
            &[
                "invalid components",
                "missing material slot",
                "using evaluated mesh",
                "Grease Pencil",
                "no free rest",
            ],
        ),
        (
            "Surface",
            &[
                "using default surface",
                "approximating shader",
                "no Cycles closure",
                "skipping bump derivatives",
            ],
        ),
        ("Engine", &["saved with EEVEE"]),
        ("Image", &["missing Image Texture", "image space"]),
        ("Bake", &["UV field bake"]),
        ("Shader input", &["approximating ", "using default", "unlinked value"]),
        ("Frame", &["render border", "video sequencer", "rendering only"]),
        ("Volume", &["Volume", "medium"]),
        ("Hair", &["hair", "strand"]),
        (
            "Lighting",
            &["light samples", "mesh lighting", "portal", "shadows may differ"],
        ),
        ("Sampling", &["shutter times", "Motion Blur", "Deformation"]),
        ("Denoising", &["OpenImageDenoise"]),
    ]
    .iter()
    .enumerate()
    {
        if markers.iter().any(|marker| note.contains(marker)) {
            return (index as u8, kind);
        }
    }
    (u8::MAX, "Detail")
}

pub(super) fn order(notes: &mut Vec<String>) {
    notes.sort_unstable();
    notes.dedup();
    notes.sort_by_cached_key(|s| category(s).0);
}

pub(super) fn summary(notes: &[String]) -> Vec<String> {
    let mut result = Vec::new();
    let mut remaining = notes;
    while let Some(example) = remaining.first() {
        let (rank, kind) = category(example);
        if rank == u8::MAX || result.len() >= 8 {
            break;
        }
        let count = remaining.partition_point(|s| category(s).0 == rank);
        let suffix = if count == 1 {
            String::new()
        } else {
            format!(" (+{} similar)", count - 1)
        };
        let line = example.replace(['\r', '\n'], " ");
        result.push(format!("{kind} — {line}{suffix}"));
        remaining = &remaining[count..];
    }
    if result.len() < notes.len() {
        result.push(format!(
            "{} diagnostics in total. Use --json for every object and node.",
            notes.len()
        ));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compositor_precedes_repeated_material_limits_without_hiding_json_paths() {
        let mut notes: Vec<_> = (0..500)
            .map(|n| format!("Obj {n} / Attribute: missing attr channel, using default values"))
            .collect();
        notes.push("Z / Grade: skipping compositor, unsupported inputs Render Layers.Vector".into());
        notes.push("AAA / Geometry > pointiness welds exactly coincident vertices".into());
        notes.push(notes[0].clone());
        order(&mut notes);
        let lines = summary(&notes);
        assert_eq!(notes.len(), 502);
        assert_eq!(lines.len(), 3);
        assert!(lines[0].contains("skipping compositor"));
        assert!(lines[1].contains("499 similar"));
        assert!(lines[2].contains("--json"));
    }
}
