//! Probe actual meshes in object space. The broad phase only rejects pairs.
//! A transparent surface can be a subject, but isn't an opaque blocker.
use super::{checks::Findings, report::Observation, subject::Subjects};
use super::{contacts::Part, depth::Solid};
use neoblender_ir::{Aabb, EvaluatedFrame, Mat4, Ray, RayVisibility, Scene, TriMesh, Vec3};
use neoblender_kernel::MeshBvh;
use neoblender_render::pathtracer::playblast::Lens;
use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};

struct Shape<'a> {
    mesh: Cow<'a, TriMesh>,
    tree: OnceCell<MeshBvh>,
    hull: OnceCell<Option<Solid>>,
    bounds: OnceCell<Aabb>,
}

impl Shape<'_> {
    // Validate once per unique mesh. Rigid instances share the same
    // face normals and edge directions before the world transform.
    fn hull(&self) -> Option<&Solid> {
        self.hull
            .get_or_init(|| {
                if !super::depth::small(&self.mesh) {
                    return None;
                }
                let solid = Solid::new(&self.mesh, Mat4::IDENTITY);
                solid.convex.then_some(solid)
            })
            .as_ref()
    }

    fn bounds(&self) -> Aabb {
        *self.bounds.get_or_init(|| self.mesh.aabb())
    }

    fn tree(&self) -> &MeshBvh {
        self.tree.get_or_init(|| MeshBvh::build(&self.mesh))
    }
}

pub(super) struct Object<'a> {
    id: &'a str,
    family: Vec<&'a str>,
    pub group: &'a str,
    pub moving: bool,
    scales: bool,
    skinned: bool,
    opaque: bool,
    mesh: usize,
}

pub(super) struct Geometry<'a> {
    shapes: Vec<Shape<'a>>,
    objects: Vec<Object<'a>>,
    height: u32,
    scaled: HashMap<&'a str, Vec<&'a str>>,
}

pub(super) struct Body<'a> {
    pub object: &'a Object<'a>,
    pub bounds: Aabb,
    shape: &'a Shape<'a>,
    world: Mat4,
    inverse: OnceCell<Option<Mat4>>,
    solid: OnceCell<Solid>,
    supports: OnceCell<[Vec3; 6]>,
}

impl Body<'_> {
    fn part(&self, lens: Lens, height: u32) -> Part<'_> {
        let o = self.object;
        let subpixel = o.scales && subpixel(self.bounds, lens, height);
        Part {
            id: o.id,
            group: o.group,
            moving: o.moving,
            subpixel,
        }
    }

    fn solid(&self) -> &Solid {
        self.solid.get_or_init(|| {
            self.shape.hull().map_or_else(
                || Solid::new(&self.shape.mesh, self.world),
                |h| h.transformed(self.world),
            )
        })
    }

    fn separated(&self, other: &Body) -> bool {
        let Some(inv) = self.inverse() else {
            return true;
        };
        let b = other.shape.bounds().transform(&inv.mul(&other.world));
        !self.shape.bounds().intersects(&b)
    }

    // For an oblique impact the overlap can sit entirely outside the
    // central cross. Sample just inside the extremal vertex facing the
    // other body on the shortest overlap axis. Cache the six vertices.
    fn inset(&self, axis: usize, positive: bool, margin: f64) -> Vec3 {
        let extremes = self.supports.get_or_init(|| {
            let mut vertices = self
                .shape
                .mesh
                .positions
                .iter()
                .map(|&p| self.world.transform_point(Vec3::from_array(p)));
            let mut supports = [vertices.next().unwrap_or(self.bounds.center()); 6];
            for p in vertices {
                for k in 0..3 {
                    if p.axis(k) < supports[k].axis(k) {
                        supports[k] = p;
                    }
                    if p.axis(k) > supports[k + 3].axis(k) {
                        supports[k + 3] = p;
                    }
                }
            }
            supports
        });
        let v = extremes[axis + if positive { 3 } else { 0 }];
        v + (self.bounds.center() - v).normalized() * (2. * margin)
    }
    // A curved guide can wrap around a compact part. A global
    // projection estimates the width of the whole bend. Try a tighter
    // exit by clearing an enclosing sphere against the actual triangles.
    fn sphere_exit(&self, other: &Body, limit: f64) -> Option<(f64, Vec3)> {
        let center = self.bounds.center();
        let radius = self.solid().radius(center);
        if radius > self.bounds.size().min_elem() || other.inside(center, 0.) {
            return None;
        }
        let mut at = center;
        for _ in 0..4 {
            let nearest = other.solid().closest(at, &other.shape.mesh)?;
            let distance = (at - nearest).length();
            if distance >= radius {
                let shift = at - center;
                if shift.length() > 0. && !other.inside(at, 0.) {
                    return Some((shift.length(), shift.normalized()));
                }
                return None;
            }
            if distance <= 0. {
                return None;
            }
            at = nearest + (at - nearest) * (radius * (1. + 1e-8) / distance);
            if (at - center).length() >= limit {
                return None;
            }
        }
        None
    }

    fn depth(&self, other: &Body) -> super::depth::Depth {
        let mut d = self.solid().separation(other.solid());
        if d.method != super::depth::Method::SeparatingAxes {
            if let Some((length, n)) = self.sphere_exit(other, d.distance) {
                d.method = super::depth::Method::SphereBound;
                d.distance = length;
                d.direction = n;
            }
            if let Some((length, n)) = other.sphere_exit(self, d.distance) {
                d.method = super::depth::Method::SphereBound;
                d.distance = length;
                d.direction = -n;
            }
        }
        d
    }

    fn inverse(&self) -> Option<Mat4> {
        *self.inverse.get_or_init(|| self.world.inverse())
    }

    fn hit(&self, ray: &Ray, far: f64) -> Option<f64> {
        self.bounds.intersect_ray(ray, 0., far)?;
        let inv = self.inverse()?;
        let d = inv.transform_vector(ray.dir);
        let local = Ray::new(inv.transform_point(ray.origin), d);
        let scale = d.length();
        let hit = self
            .shape
            .tree()
            .raycast(&self.shape.mesh, &local, 1e-8 * scale, far * scale)?;
        Some(hit.t / scale)
    }

    fn inside(&self, p: Vec3, margin: f64) -> bool {
        let Some(inv) = self.inverse() else { return false };
        let point = inv.transform_point(p);
        let tree = self.shape.tree();
        let b = tree.bounds();
        if (point - b.min).min(b.max - point).min_elem() <= 0. {
            return false;
        }
        // A common interior point with clearance on both surfaces.
        // Test both directions so a single open sheet isn't mistaken for a solid.
        let axis = Vec3::new(0.419, 0.731, 0.539);
        let odd = |dir| {
            let mut hits = Vec::new();
            tree.ray_hits_all(&self.shape.mesh, &Ray::new(point, dir), 0., |_, t| hits.push(t));
            hits.sort_unstable_by(f64::total_cmp);
            hits.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
            hits.len() % 2 == 1
        };
        odd(axis)
            && odd(-axis)
            && tree.closest_distance(&self.shape.mesh, point)
                > margin
                    * [Vec3::X, Vec3::Y, Vec3::Z]
                        .map(|v| inv.transform_vector(v).length())
                        .into_iter()
                        .fold(0., f64::max)
    }
}

fn penetration(a: &Body, b: &Body) -> bool {
    let margin = super::contacts::CLEARANCE * a.bounds.size().min_elem().min(b.bounds.size().min_elem());
    if margin <= 0. || a.bounds.signed_distance(&b.bounds) >= -2. * margin {
        return false;
    }
    let lo = a.bounds.min.max(b.bounds.min);
    let hi = a.bounds.max.min(b.bounds.max);
    let mid = (lo + hi) * 0.5;
    let delta = (hi - lo) * 0.35;
    let overlap = |p| a.inside(p, margin) && b.inside(p, margin);
    if [Vec3::ZERO, Vec3::X, -Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z, -Vec3::Z]
        .into_iter()
        .any(|v| overlap(mid + delta.mul_elem(v)))
    {
        return true;
    }
    // Also check the twelve edge midpoints of the inset volume.
    let k = (0..3).min_by(|&i, &j| delta.axis(i).total_cmp(&delta.axis(j))).unwrap();
    let positive = a.bounds.center().axis(k) < b.bounds.center().axis(k);
    overlap(a.inset(k, positive, margin))
        || overlap(b.inset(k, !positive, margin))
        || [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate().any(|(axis, u)| {
            let v = [Vec3::Y, Vec3::Z, Vec3::X][axis];
            [u + v, u - v, v - u, -v - u]
                .into_iter()
                .any(|offset| overlap(mid + delta.mul_elem(offset)))
        })
}

fn matches(pattern: &str, o: &Object) -> bool {
    o.family.iter().any(|id| {
        pattern
            .strip_suffix('*')
            .map_or(*id == pattern, |prefix| id.starts_with(prefix))
    })
}

fn collisions(
    parts: &mut [Body],
    lens: Lens,
    height: u32,
    allow: &[(String, String)],
    frame: u32,
    issues: &mut Findings,
) {
    parts.sort_unstable_by(|a, b| a.bounds.min.x.total_cmp(&b.bounds.min.x));
    for (i, a) in parts.iter().enumerate() {
        for b in &parts[i + 1..] {
            if b.bounds.min.x >= a.bounds.max.x {
                break;
            }
            let (oa, ob) = (a.object, b.object);
            // Only independently moving bodies. Rigid assemblies often
            // intentionally contain internal solids, fasteners and inlays.
            if !a.bounds.intersects(&b.bounds)
                || !(oa.moving || ob.moving)
                || oa.family.contains(&ob.group)
                || ob.family.contains(&oa.group)
            {
                continue;
            }
            if allow
                .iter()
                .any(|(u, v)| (matches(u, oa) && matches(v, ob)) || (matches(v, oa) && matches(u, ob)))
            {
                continue;
            }
            let (x, y) = if oa.id < ob.id { (a, b) } else { (b, a) };
            // Only closed convex polyhedra can establish a collision by
            // projection alone. A convex hull around a gap is not evidence.
            // Rotated arrays can have many overlapping world boxes.
            // Reject them in both object frames before constructing hulls.
            if x.separated(y) || y.separated(x) {
                continue;
            }
            let exact = x.shape.hull().is_some() && y.shape.hull().is_some();
            let (depth, sampled) = if exact {
                let d = x.depth(y);
                if d.distance <= 2. * super::contacts::CLEARANCE * d.thickness {
                    continue;
                }
                (d, penetration(x, y))
            } else if penetration(x, y) {
                (x.depth(y), true)
            } else {
                continue;
            };
            issues
                .contacts
                .record(frame, x.part(lens, height), y.part(lens, height), depth, sampled);
        }
    }
}

fn ray(lens: Lens, x: f64, y: f64) -> Ray {
    Ray::new(
        lens.eye,
        lens.forward + lens.right * (x * lens.half_width) + lens.up * (y * lens.half_height),
    )
}

fn nearest<'a>(parts: &'a [Body], ray: &Ray) -> Option<(&'a Object<'a>, f64)> {
    let mut best = None;
    let mut far = f64::INFINITY;
    for p in parts {
        if let Some(d) = p.hit(ray, far) {
            far = d;
            best = Some((p.object, d));
        }
    }
    best
}

fn projected(b: Aabb, l: Lens) -> [f64; 4] {
    let mut rect = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut behind = false;
    for i in 0..8 {
        let at = |n| {
            if i & (1 << n) == 0 {
                b.min.axis(n)
            } else {
                b.max.axis(n)
            }
        };
        let p = Vec3::new(at(0), at(1), at(2)) - l.eye;
        let z = l.forward.dot(p);
        if z <= 0. {
            behind = true;
            continue;
        }
        let x = l.right.dot(p) / (z * l.half_width);
        let y = l.up.dot(p) / (z * l.half_height);
        rect = [rect[0].min(x), rect[1].min(y), rect[2].max(x), rect[3].max(y)];
    }
    if behind && rect[0].is_finite() {
        [-1., -1., 1., 1.]
    } else {
        rect
    }
}

// Compare the whole projected box with a pixel. A thin but long object
// remains eligible. Off-axis bounds can be larger than a centered sphere.
fn subpixel(bounds: Aabb, lens: Lens, height: u32) -> bool {
    let [l, b, r, t] = projected(bounds, lens);
    l.is_finite() && (t - b).max((r - l) * lens.half_width / lens.half_height) * f64::from(height) < 2.
}

// The camera fixes sensor width. Opening or cropping the vertical gate
// should not change the subject or suppress the same optical focus error.
// Preserve 1.5% of the default 16:9 view height, expressed in sensor widths.
pub(super) const REFERENCE_ASPECT: f64 = 16. / 9.;
pub(super) const BLUR_LIMIT: f64 = 0.015 / REFERENCE_ASPECT;

pub(super) fn sensor_blur(lens: Lens, depth: f64) -> f64 {
    if lens.aperture > 0. && lens.focus > 0. && depth > 0. {
        lens.aperture * (depth.recip() - lens.focus.recip()).abs() / lens.half_width
    } else {
        0.
    }
}

pub(super) enum Visibility {
    Outside,
    Blocked(String, usize),
    Blurred(f64),
    Clear,
}

impl Visibility {
    pub fn report(self, issues: &mut Findings, frame: u32, id: &str) {
        match self {
            Self::Outside => issues.add(frame, id, None, Observation::Outside),
            Self::Blocked(other, percent) => issues.add(frame, id, Some(&other), Observation::Blocked(percent)),
            Self::Blurred(percent) => issues.add(frame, id, None, Observation::Blur(percent)),
            Self::Clear => {}
        }
    }
}

pub(super) fn visibility(parts: &[Body], lens: Lens, subject: &str) -> Visibility {
    let belongs = |o: &Object| o.family.contains(&subject);
    let targets: Vec<_> = parts.iter().filter(|p| belongs(p.object)).collect();
    let bounds = targets.iter().fold(Aabb::EMPTY, |a, p| a.merge(&p.bounds));
    let [left, bottom, right, top] = projected(bounds, lens);
    let offscreen = || left > 1. || bottom > 1. || right < -1. || top < -1.;
    if targets.is_empty() || offscreen() {
        return Visibility::Outside;
    }
    let mut hits = 0;
    let mut blockers = HashMap::<&str, usize>::new();
    let mut min_blur = f64::INFINITY;
    let mut visible = 0;
    // Stratify on the subject, not the whole film. Small subjects still
    // get the same visibility budget as close-ups.
    let span = |a: f64, b: f64| (0..9).map(move |i| a.max(-1.) + (b.min(1.) - a.max(-1.)) * (i as f64 + 0.5) / 9.);
    for y in span(bottom, top) {
        for x in span(left, right) {
            let r = ray(lens, x, y);
            let Some(d) = targets
                .iter()
                .filter_map(|p| p.hit(&r, f64::INFINITY))
                .min_by(f64::total_cmp)
            else {
                continue;
            };
            hits += 1;
            let mut first = None;
            let mut far = d * (1. - 1e-5);
            for part in parts {
                if part.object.opaque && !belongs(part.object) {
                    if let Some(t) = part.hit(&r, far) {
                        far = t;
                        first = Some(part.object.id);
                    }
                }
            }
            if let Some(id) = first {
                *blockers.entry(id).or_default() += 1;
            } else {
                visible += 1;
                let depth = d * lens.forward.dot(r.dir);
                if lens.focus > 0. && depth > 0. {
                    min_blur = min_blur.min(sensor_blur(lens, depth));
                }
            }
        }
    }
    if hits > 0 && visible * 4 <= hits {
        let (id, _) = blockers.into_iter().max_by_key(|&(id, n)| (n, id)).unwrap();
        Visibility::Blocked(id.to_owned(), (hits - visible) * 100 / hits)
    } else if min_blur.is_finite() && min_blur > BLUR_LIMIT {
        Visibility::Blurred(min_blur * lens.half_width / lens.half_height * 100.)
    } else {
        Visibility::Clear
    }
}

impl<'a> Geometry<'a> {
    pub fn new(scene: &'a Scene, height: u32) -> Self {
        let scales: HashSet<_> = scene
            .animations
            .iter()
            .filter(|t| matches!(t.channel, neoblender_ir::AnimChannel::Scale))
            .map(|t| t.target_id.as_str())
            .collect();
        let tracks: HashSet<_> = scene.animations.iter().map(|t| t.target_id.as_str()).collect();
        let mut shapes = vec![];
        let mut meshes = HashMap::new();
        let mut objects = vec![];
        for (id, o) in &scene.objects {
            if !o.visible || !scene.visibility(id).camera {
                continue;
            }
            let Some(mesh) = scene.meshes.get(&o.mesh_id).filter(|m| !m.indices.is_empty()) else {
                continue;
            };
            let mat = scene.materials.get(&o.material_id);
            if mat.is_some_and(|m| m.ray_hidden & RayVisibility::CAMERA != 0 || m.alpha < 0.01) {
                continue;
            }
            let mut family = vec![id.as_str()];
            let mut parent = o.parent.as_deref();
            while let Some(p) = parent {
                if family.contains(&p) {
                    break;
                }
                family.push(p);
                parent = scene.objects.get(p).and_then(|v| v.parent.as_deref());
            }
            let group = family.iter().copied().find(|id| tracks.contains(id));
            let skinned = o.rig_attach.as_ref().is_some_and(|r| r.bone_name.is_none());
            objects.push(Object {
                id,
                group: group.unwrap_or(id),
                scales: family.iter().any(|id| scales.contains(id)),
                family,
                skinned,
                moving: group.is_some() || o.rig_attach.is_some() || !scene.constraints.is_empty(),
                opaque: mat.is_none_or(|m| m.transmission < 0.5 && m.alpha >= 0.5),
                mesh: *meshes.entry(&o.mesh_id).or_insert_with(|| {
                    shapes.push(Shape {
                        mesh: Cow::Borrowed(mesh),
                        tree: OnceCell::new(),
                        hull: OnceCell::new(),
                        bounds: OnceCell::new(),
                    });
                    shapes.len() - 1
                }),
            });
        }
        let mut scaled: HashMap<_, Vec<_>> = HashMap::new();
        for o in &objects {
            if scales.contains(o.group) {
                scaled.entry(o.group).or_default().push(o.id);
            }
        }
        Self {
            scaled,
            shapes,
            objects,
            height,
        }
    }

    // A scale reveal starts a new motion history. Don't compare the
    // visible object's speed with its parked subpixel pivot.
    pub fn scaled_away(&self, id: &str, pose: &EvaluatedFrame, lens: Lens) -> bool {
        self.scaled.get(id).is_some_and(|ids| {
            ids.iter().all(|id| {
                pose.object_aabb
                    .get(*id)
                    .is_some_and(|b| subpixel(*b, lens, self.height))
            })
        })
    }

    pub fn has_subject(&self, id: &str) -> bool {
        self.objects.iter().any(|o| o.family.contains(&id))
    }

    fn bodies<'s>(
        &'s self,
        scene: &Scene,
        pose: &EvaluatedFrame,
        deformed: &'s mut HashMap<&'a str, Shape<'a>>,
    ) -> Result<Vec<Body<'s>>, String> {
        for o in self.objects.iter().filter(|o| o.skinned) {
            let mesh = neoblender_kernel::world_mesh(scene, pose, o.id)?;
            deformed.insert(
                o.id,
                Shape {
                    mesh: Cow::Owned(mesh),
                    tree: OnceCell::new(),
                    hull: OnceCell::new(),
                    bounds: OnceCell::new(),
                },
            );
        }
        let parts: Vec<_> = self
            .objects
            .iter()
            .filter_map(|o| {
                let bounds = *pose.object_aabb.get(o.id)?;
                let (world, shape) = if o.skinned {
                    (Mat4::IDENTITY, &deformed[o.id])
                } else {
                    (*pose.object_world.get(o.id)?, &self.shapes[o.mesh])
                };
                Some(Body {
                    object: o,
                    bounds,
                    shape,
                    world,
                    inverse: OnceCell::new(),
                    solid: OnceCell::new(),
                    supports: OnceCell::new(),
                })
            })
            .collect();
        Ok(parts)
    }

    /// Identify the surface under the changed pixels. It might be lit by
    /// another object, so report its location without assigning the cause.
    pub fn pulse_surface(&self, scene: &Scene, frame: u32, aspect: f64, tiles: &[usize]) -> Result<String, String> {
        let pose = neoblender_kernel::evaluate_frame(scene, frame as f64);
        let lens = Lens::at(scene, &pose, aspect);
        let mut deformed = HashMap::new();
        let parts = self.bodies(scene, &pose, &mut deformed)?;
        let mut votes = HashMap::new();
        for &i in tiles {
            let center = |c: usize| (c as f64 + 0.5) * 0.25 - 1.;
            let target = nearest(&parts, &ray(lens, center(i % 8), -center(i / 8))).map_or("background", |(o, _)| o.id);
            *votes.entry(target).or_insert(0usize) += 1;
        }
        Ok(votes
            .into_iter()
            .max_by_key(|&(name, count)| (count, name))
            .map_or("frame", |(name, _)| name)
            .to_owned())
    }

    pub fn inspect(
        &self,
        scene: &Scene,
        pose: &EvaluatedFrame,
        lens: Lens,
        subject: &mut Subjects,
        allow: &[(String, String)],
        issues: &mut Findings,
    ) -> Result<(), String> {
        let mut deformed = HashMap::new();
        let mut parts = self.bodies(scene, pose, &mut deformed)?;
        subject.follow(&parts, lens, pose, scene.timeline.end_frame, issues);
        let frame = pose.frame as u32;
        collisions(&mut parts, lens, self.height, allow, frame, issues);
        Ok(())
    }
}
