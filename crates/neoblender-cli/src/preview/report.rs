//! The terminal shows a bounded triage list. The sidecar remains complete.
use super::checks::Findings;
use std::path::Path;

// Keep measurements typed until presentation. Machine-readable reports
// have stable English details regardless of the terminal locale.
pub(super) enum Observation {
    Outside,
    Blocked(usize),
    Blur(f64),
    Speed(f64, f64),
    Opening(f64),
    Flip(f64),
    Jump { shift: f64, degrees: f64, ratio: f64 },
    Pulse(usize),
}

impl Observation {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Outside => "out_of_frame",
            Self::Blocked(_) => "occluded",
            Self::Blur(_) => "focus",
            Self::Speed(..) => "speed_change",
            Self::Opening(_) | Self::Jump { .. } => "camera_jump",
            Self::Flip(_) => "camera_flip",
            Self::Pulse(_) => "flicker",
        }
    }

    pub fn detail(&self, zh: bool) -> String {
        use Observation::*;
        match (self, zh) {
            (Outside, true) => "画面中找不到主体，请检查位置和可见性".into(),
            (Outside, false) => "Subject outside the camera frustum or absent".into(),
            (Blocked(p), true) => format!("主体上 {p}% 的取样点被挡住"),
            (Blocked(p), false) => format!("{p}% of subject rays blocked"),
            (Blur(p), true) => format!("主体最清晰处的模糊直径仍占画面高度的 {p:.1}%，请检查对焦距离"),
            (Blur(p), false) => format!("Even the sharpest sample blurs over {p:.1}% of frame height"),
            (Speed(old, new), true) => format!("相对画面的每帧运动量从 {old:.3} 变为 {new:.3}，请检查相邻关键帧"),
            (Speed(old, new), false) => {
                format!("Motion per frame changed from {old:.3} to {new:.3} (relative to view)")
            }
            (Opening(h), true) => format!("开头一帧移动了 {h:.2} 个画面高度，随即骤停或反向"),
            (Opening(h), false) => format!("Opening shift of {h:.2} view heights stops or reverses"),
            (Flip(deg), true) => format!("一帧内翻转了 {deg:.1}°，请检查相机朝向"),
            (Flip(deg), false) => format!("Camera basis flipped {deg:.1} degrees in one frame"),
            (Jump { shift, degrees, ratio }, true) => {
                format!("一帧内移动了 {shift:.2} 个画面高度，转动 {degrees:.1}°，变焦倍率 {ratio:.2}")
            }
            (Jump { shift, degrees, ratio }, false) => {
                format!("One-frame shift {shift:.2} view heights, turn {degrees:.1} degrees, zoom ratio {ratio:.2}")
            }
            (Pulse(n), true) => format!("画面 64 个区域中有 {n} 个只闪了一帧，所列物体在这些区域的中心最常出现"),
            (Pulse(n), false) => format!("One-frame luma pulse in {n}/64 tiles. Most frequent surface at tile centers"),
        }
    }
}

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
        let detail = match (&issue.contact, &issue.observation) {
            (Some(group), _) if zh => group.describe(true),
            (_, Some(event)) if zh => event.detail(true),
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
