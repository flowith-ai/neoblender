//! The terminal shows a bounded triage list. The sidecar remains complete.
use super::checks::Findings;
use std::path::Path;

fn chinese() -> bool {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|s| !s.is_empty())
        .is_some_and(|s| s.starts_with("zh"))
}

pub(super) fn summary(findings: &Findings, movie: &Path, sheet: &Path, checks: &Path) -> String {
    describe(findings, movie, sheet, checks, chinese())
}

pub(super) fn describe(findings: &Findings, movie: &Path, sheet: &Path, checks: &Path, zh: bool) -> String {
    let assemblies = findings.assemblies.len();
    let count = findings.list.len();
    let shown = count.min(if assemblies == 0 { 4 } else { 3 });
    let mut result = match (zh, count) {
        (true, 0) => "没发现问题".to_owned(),
        (true, n) => format!("有 {n} 处要复核"),
        (false, 0) => "No issues found".to_owned(),
        (false, 1) => "1 issue to review".to_owned(),
        (false, n) => format!("{n} issues to review"),
    };
    if shown < count {
        result.push_str(&if zh {
            format!("，另 {} 处见 JSON", count - shown)
        } else {
            format!(" ({} more in JSON)", count - shown)
        });
    }
    result.push_str(&format!(
        " · {} · {} · {}",
        movie.display(),
        sheet.display(),
        checks.display()
    ));
    for issue in findings.list.iter().take(shown) {
        let end = if issue.end_frame == issue.frame {
            String::new()
        } else {
            format!("–{}", issue.end_frame)
        };
        let id = &issue.object;
        let other = issue.other.as_ref().map_or(String::new(), |s| format!(" / {s}"));
        let what = match (zh, issue.kind) {
            (true, "penetration") => "穿模",
            (true, "focus") => "主体失焦",
            (true, "out_of_frame") => "主体出画",
            (true, "occluded") => "主体被挡住",
            (true, "camera_jump") => "镜头跳动",
            (true, "camera_flip") => "镜头翻转",
            (true, "speed_change") => "速度突变",
            (true, "flicker") => "闪烁",
            (_, kind) => kind,
        };
        let detail = match &issue.contact {
            Some(group) if zh => group.describe(true),
            _ => issue.detail.clone(),
        };
        result.push_str(&format!("\nF{}{end} {what} {id}{other} · {detail}", issue.frame));
    }
    if assemblies > 0 {
        result.push_str(&if zh {
            format!("\n另有 {assemblies} 处装配重合，详见 JSON 的 assemblies")
        } else {
            format!(
                "\n{assemblies} additional assembly overlap{} (see assemblies in JSON)",
                if assemblies == 1 { "" } else { "s" }
            )
        });
    }
    result
}
