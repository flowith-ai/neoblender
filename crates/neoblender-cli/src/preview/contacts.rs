//! One history per unordered mesh pair. Keep the actual episodes even if
//! contacts stop for several frames or the moving bodies exchange sides.
use super::checks::{Finding, Findings};
use super::depth::{Depth, Method};
use std::collections::BTreeMap;

/// Clearance of an interior sample from each surface, relative to the thinner part.
pub(super) const CLEARANCE: f64 = 0.015;

#[derive(Clone, Copy)]
pub(super) struct Part<'a> {
    pub id: &'a str,
    pub group: &'a str,
    pub moving: bool,
    pub subpixel: bool,
}

// Numeric slots identify instances. In rack4.slot9 vs rack5.slot9 the
// OUTER index changed; rack4.slot9 vs rack4.slot10 is a local interaction.
fn pattern(name: &str) -> (String, Vec<&str>) {
    let mut key = String::new();
    let mut slots = vec![];
    let mut tail = name;
    while let Some(i) = tail.find(|c: char| c.is_ascii_digit()) {
        key.push_str(&tail[..i]);
        key.push('#');
        tail = &tail[i..];
        let end = tail.find(|c: char| !c.is_ascii_digit()).unwrap_or(tail.len());
        slots.push(&tail[..end]);
        tail = &tail[end..];
    }
    key.push_str(tail);
    (key, slots)
}

#[derive(Default, PartialEq, Eq, PartialOrd, Ord)]
struct Family {
    across: bool,
    staggered: bool,
    names: [String; 2],
}

fn family(a: Part, b: Part) -> Family {
    // Group the contacts of a moving assembly with its stationary mounts.
    fn key<'a>(part: Part<'a>, other: Part) -> (String, Vec<&'a str>) {
        if !part.moving && other.moving && other.group != other.id {
            (String::new(), Vec::new())
        } else {
            pattern(part.group)
        }
    }
    let (x, i) = key(a, b);
    let (y, j) = key(b, a);
    let across = x == y && i.len() == j.len() && i.len() > 1 && i[..i.len() - 1] != j[..j.len() - 1];
    let mut names = [x, y];
    names.sort();
    Family {
        across,
        staggered: across && i.last() != j.last(),
        names,
    }
}

#[derive(serde::Serialize, Clone)]
pub(super) struct Peak {
    pub peak_frame: u32,
    pub depth: f64,
    pub depth_mm: Option<f64>,
    pub thickness_percent: f64,
    pub direction: [f64; 3],
    pub move_object: String,
    pub method: Method,
}

impl Peak {
    fn new(frame: u32, value: Depth, a: Part, b: Part) -> Self {
        let (id, direction) = if !a.moving && b.moving {
            (b.id, -value.direction)
        } else {
            (a.id, value.direction)
        };
        Self {
            peak_frame: frame,
            depth: value.distance,
            depth_mm: None,
            thickness_percent: 100. * value.distance / value.thickness,
            direction: direction.to_array(),
            move_object: id.to_owned(),
            method: value.method,
        }
    }

    fn distance(&self, zh: bool) -> String {
        match self.depth_mm {
            Some(d) if d >= 0.01 => format!("{d:.2} mm"),
            Some(d) => format!("{d:.3e} mm"),
            None if zh => format!("较薄物体厚度的 {:.1}%", self.thickness_percent),
            None => format!("{:.1}% of the thinner part's thickness", self.thickness_percent),
        }
    }
    fn movement(&self) -> String {
        let (distance, suffix) = self.depth_mm.map_or((self.thickness_percent, "%"), |d| (d, " mm"));
        self.direction
            .iter()
            .zip(["X", "Y", "Z"])
            .filter(|(x, _)| x.abs() >= 0.005)
            .map(|(x, axis)| {
                let d = x * distance;
                if d.abs() < 0.01 {
                    format!("{axis} {d:+.2e}{suffix}")
                } else {
                    format!("{axis} {d:+.2}{suffix}")
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[derive(serde::Serialize)]
pub(super) struct Pair {
    pub object: String,
    pub other: String,
    pub ranges: Vec<[u32; 2]>,
    pub initial_depth: f64,
    pub sampled: bool,
    pub deepened_frame: Option<u32>,
    #[serde(skip)]
    subpixel: bool,
    #[serde(flatten)]
    pub peak: Peak,
    #[serde(skip)]
    thickness: f64,
    #[serde(skip)]
    family: Family,
}

#[derive(serde::Serialize)]
pub(super) struct Group {
    pub pair_count: usize,
    pub additional_sat_pairs: usize,
    pub across_groups: bool,
    pub staggered: bool,
    pub tied_peaks: usize,
    #[serde(flatten)]
    pub peak: Peak,
    pub pairs: Vec<Pair>,
}

impl Group {
    pub fn describe(&self, zh: bool) -> String {
        let n = self.pair_count;
        let f = self.peak.peak_frame;
        let id = &self.peak.move_object;
        let distance = self.peak.distance(zh);
        let movement = self.peak.movement();
        let ties = self.tied_peaks;
        let extra = self.additional_sat_pairs;
        let sampled = n - extra;
        let bound = self.peak.method != Method::SeparatingAxes;
        if zh {
            let scope = if self.staggered {
                "跨组错位 "
            } else if self.across_groups {
                "跨组同位置 "
            } else {
                ""
            };
            let supplement = if extra > 0 {
                format!("（内部采样 {sampled} 对，分离轴补检 {extra} 对）")
            } else {
                String::new()
            };
            let measure = match (bound, self.peak.depth_mm) {
                (true, Some(_)) => "估算上限为 ",
                (true, None) => "估算上限为",
                (false, Some(_)) => "深度约为 ",
                (false, None) => "深度约为",
            };
            let tie = if ties > 1 {
                format!("（{ties} 对并列）")
            } else {
                String::new()
            };
            format!(
                "{scope}{n} 对{supplement}，所列一对在 F{f} 最深{tie}，{measure}{distance}。建议 {id} 按世界轴移动 {movement}。"
            )
        } else {
            let label = if self.staggered {
                " at different positions across groups"
            } else if self.across_groups {
                " at matching positions across groups"
            } else {
                ""
            };
            let supplement = if extra > 0 {
                format!(" ({sampled} sampled, {extra} more by separating axes)")
            } else {
                String::new()
            };
            let measure = if bound { "at most " } else { "~" };
            let tie = if ties > 1 {
                format!(" ({ties} tied)")
            } else {
                String::new()
            };
            format!(
                "{n} pair{}{label}{supplement}. Peak{tie} {measure}{distance} at F{f}. Try moving {id} by {movement} in world space.",
                if n == 1 { "" } else { "s" }
            )
        }
    }
}

#[derive(Default)]
pub(super) struct Contacts {
    pairs: BTreeMap<(String, String), Pair>,
}

impl Contacts {
    pub fn record(&mut self, frame: u32, a: Part, b: Part, value: Depth, sampled: bool) {
        if !(value.distance > 0. && value.thickness > 0.) {
            return;
        }
        // Geometry supplies canonical ID order (including the move direction).
        let pair = self.pairs.entry((a.id.into(), b.id.into())).or_insert_with(|| Pair {
            object: a.id.into(),
            other: b.id.into(),
            ranges: vec![],
            initial_depth: value.distance,
            sampled,
            deepened_frame: None,
            subpixel: true,
            peak: Peak::new(frame, value, a, b),
            thickness: value.thickness,
            family: family(a, b),
        });
        pair.sampled |= sampled;
        pair.subpixel &= a.subpixel || b.subpixel;
        if value.distance - pair.initial_depth > 4. * CLEARANCE * pair.thickness {
            pair.deepened_frame.get_or_insert(frame);
        }
        if value.distance > pair.peak.depth {
            pair.peak = Peak::new(frame, value, a, b);
        }
        if let Some(last) = pair.ranges.last_mut().filter(|r| r[1].saturating_add(1) == frame) {
            last[1] = frame;
        } else {
            pair.ranges.push([frame, frame]);
        }
    }
}

impl Findings {
    pub fn finish(&mut self, start: u32, mm: Option<f64>) {
        let mut groups = BTreeMap::<_, Vec<Pair>>::new();
        for mut p in std::mem::take(&mut self.contacts.pairs).into_values() {
            p.peak.depth_mm = mm.map(|scale| scale * p.peak.depth);
            // Two contact bands of slack. Releasing an initial fit does
            // not make it a new collision, even if it later seats again.
            if p.ranges[0][0] != start {
                p.initial_depth = 0.;
                p.deepened_frame = None;
            }
            if p.ranges[0][0] == start && p.deepened_frame.is_none() {
                self.assemblies.push(p);
            } else if p.subpixel {
                self.subpixel.push(p);
            } else {
                groups.entry(std::mem::take(&mut p.family)).or_default().push(p);
            }
        }
        for (family, mut pairs) in groups {
            pairs.sort_by(|a, b| b.peak.depth.total_cmp(&a.peak.depth));
            // Sub-nanometric rounding from transforms must not move
            // the representative of a tied set around the timeline.
            let tied_peaks = pairs
                .iter()
                .take_while(|p| pairs[0].peak.depth - p.peak.depth <= 1e-9 * pairs[0].peak.depth)
                .count();
            pairs[..tied_peaks].sort_by(|a, b| {
                (a.peak.peak_frame, &a.object, &a.other).cmp(&(b.peak.peak_frame, &b.object, &b.other))
            });
            let group = Group {
                pair_count: pairs.len(),
                additional_sat_pairs: pairs.iter().filter(|p| !p.sampled).count(),
                tied_peaks,
                across_groups: family.across,
                staggered: family.staggered,
                peak: pairs[0].peak.clone(),
                pairs,
            };
            let pairs = &group.pairs;
            let top = &pairs[0];
            self.list.push(Finding {
                frame: pairs
                    .iter()
                    .map(|p| p.deepened_frame.unwrap_or(p.ranges[0][0]))
                    .min()
                    .unwrap(),
                end_frame: pairs.iter().map(|p| p.ranges.last().unwrap()[1]).max().unwrap(),
                kind: "penetration",
                object: top.object.clone(),
                other: Some(top.other.clone()),
                detail: group.describe(false),
                observation: None,
                ranges: vec![],
                related: vec![],
                contact: Some(group),
            });
        }
        // Independent sets colliding deserve attention before expected
        // neighbouring interactions. Do not rank by raw hit count.
        self.list.sort_by_key(|f| {
            let priority = match f.kind {
                "penetration" if f.contact.as_ref().is_some_and(|g| g.across_groups) => 0,
                "camera_flip" | "camera_jump" => 1,
                "penetration" => 2,
                "out_of_frame" | "occluded" | "focus" => 3,
                _ => 4,
            };
            (priority, f.contact.as_ref().is_some_and(|g| g.staggered), f.frame)
        });
        self.attach_symptoms();
    }
}
