//! Estimate a translation that clears two solids after the interior probe
//! confirms a hit. Use separating axes for small convex parts. For large
//! or concave meshes the projection is an upper bound on the required move.
use neoblender_ir::{Mat4, TriMesh, Vec3};

#[derive(Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Method {
    SeparatingAxes,
    ProjectionBound,
    SphereBound,
}

#[derive(Clone, Copy)]
pub(super) struct Depth {
    pub distance: f64,
    pub direction: Vec3,
    pub thickness: f64,
    pub method: Method,
}

struct Edge {
    point: Vec3,
    tangent: Vec3,
}

pub(super) struct Solid {
    vertices: Vec<Vec3>,
    axes: Vec<Vec3>,
    edges: Vec<Edge>,
    convex: bool,
}

fn extent(points: &[Vec3], n: Vec3) -> (f64, f64) {
    points.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
        let d = p.dot(n);
        (lo.min(d), hi.max(d))
    })
}

impl Solid {
    pub fn new(mesh: &TriMesh, world: Mat4) -> Self {
        let vertices: Vec<_> = mesh
            .positions
            .iter()
            .map(|&p| world.transform_point(Vec3::from_array(p)))
            .collect();
        let normal = world.normal_matrix();
        let mut axes = [Vec3::X, Vec3::Y, Vec3::Z]
            .map(|v| normal.transform_vector(v).normalized())
            .to_vec();
        let mut edges = Vec::new();
        // Cap the quadratic edge search. Object axes always give a useful
        // conservative answer for a dense shell or a non-convex solid.
        let mut convex = mesh.indices.len() <= 256 && vertices.len() <= 512;
        if convex {
            let tolerance = mesh.aabb().transform(&world).diagonal() * 1e-7;
            for indices in &mesh.indices {
                let [a, b, c] = indices.map(|i| vertices[i as usize]);
                let n = (b - a).cross(c - a).normalized();
                if n.length_sq() == 0. {
                    continue;
                }
                let (lo, hi) = extent(&vertices, n);
                let d = a.dot(n);
                if (hi - d).min(d - lo) > tolerance {
                    convex = false;
                    break;
                }
                if !axes.iter().any(|axis| axis.dot(n).abs() > 1. - 1e-12) {
                    axes.push(n);
                }
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    let tangent = (q - p).normalized();
                    if !edges.iter().any(|e: &Edge| e.tangent.dot(tangent).abs() > 1. - 1e-12) {
                        edges.push(Edge { point: p, tangent });
                    }
                }
            }
        }
        Self {
            vertices,
            axes,
            edges,
            convex,
        }
    }

    pub fn radius(&self, center: Vec3) -> f64 {
        self.vertices
            .iter()
            .map(|v| (*v - center).length_sq())
            .fold(0., f64::max)
            .sqrt()
    }

    pub fn closest(&self, p: Vec3, mesh: &TriMesh) -> Option<Vec3> {
        mesh.indices
            .iter()
            .filter_map(|tri| {
                let [a, b, c] = tri.map(|i| self.vertices[i as usize]);
                let q = neoblender_kernel::closest_point_on_triangle(p, a, b, c);
                (q - p).length_sq().is_finite().then_some(q)
            })
            .min_by(|a, b| (*a - p).length_sq().total_cmp(&(*b - p).length_sq()))
    }

    /// The sign is the direction to move self, keeping other fixed. Use
    /// both exit distances, including when one interval encloses the other.
    pub fn separation(&self, other: &Self) -> Depth {
        let mut best = Depth {
            distance: f64::INFINITY,
            direction: Vec3::ZERO,
            thickness: f64::INFINITY,
            method: if self.convex && other.convex {
                Method::SeparatingAxes
            } else {
                Method::ProjectionBound
            },
        };
        for &n in self.axes.iter().chain(&other.axes).chain(&[Vec3::X, Vec3::Y, Vec3::Z]) {
            if n.length_sq() == 0. {
                continue;
            }
            let (a, b) = extent(&self.vertices, n);
            let (c, d) = extent(&other.vertices, n);
            best.thickness = best.thickness.min((b - a).min(d - c));
            for (distance, direction) in [(b - c, -n), (d - a, n)] {
                if distance < best.distance {
                    best.distance = distance;
                    best.direction = direction;
                }
            }
        }
        if best.method == Method::SeparatingAxes {
            for a in &self.edges {
                for b in &other.edges {
                    let n = a.tangent.cross(b.tangent).normalized();
                    if n.length_sq() == 0. {
                        continue;
                    }
                    // Each projected interval contains its edge's point.
                    // Stop as soon as neither sign can improve the result.
                    for sign in [n, -n] {
                        let mut far = a.point.dot(sign);
                        let mut near = b.point.dot(sign);
                        if far - near >= best.distance {
                            continue;
                        }
                        for v in &self.vertices {
                            far = far.max(v.dot(sign));
                            if far - near >= best.distance {
                                break;
                            }
                        }
                        if far - near >= best.distance {
                            continue;
                        }
                        for v in &other.vertices {
                            near = near.min(v.dot(sign));
                            if far - near >= best.distance {
                                break;
                            }
                        }
                        if far - near < best.distance {
                            best.distance = far - near;
                            best.direction = -sign;
                        }
                    }
                }
            }
        }
        best
    }
}
