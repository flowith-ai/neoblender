use super::{Path, Value};
use crate::material_nodes::{Atlas, Program};
use bytemuck::{cast_slice, Pod, Zeroable};
use serde::Deserialize;
use serde_json::json;
use std::{collections::BTreeSet, fs};

mod exposure;
pub use exposure::Exposure;
use exposure::{Film, Layout, Step};

type Row = [f32; 4];
#[derive(Deserialize)]
struct Asset {
    mat: usize,
    base: u32,
    count: u32,
    stride: u32,
    channel: u32,
}
#[derive(Deserialize)]
struct Spec {
    border: Option<[u32; 4]>,
    camera_medium: Option<usize>,
    width: u32,
    height: u32,
    camera: [Row; 10],
    basis: String,
    round_strands: bool,
    assets: Vec<Asset>,
    materials: Vec<Value>,
    lamps: Vec<[Row; 6]>,
    #[serde(default)]
    lamp_ranges: Vec<Row>,
    environment: Option<[u32; 2]>,
    camera_environment: Option<[u32; 3]>,
    #[serde(default)]
    orthographic: bool,
    #[serde(default)]
    pixel_filter: String,
    #[serde(default)]
    light_tree: bool,
    #[serde(default)]
    equidistant: bool,
    #[serde(default)]
    light_links: bool,
    #[serde(default)]
    project_denoise: bool,
    #[serde(default)]
    project_guides: bool,
    #[serde(default)]
    project_normal: bool,
    #[serde(default)]
    project_mattes: u32,
    camera_passes: Option<Row>,
    depth_alpha_threshold: Option<f32>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Mesh {
    base: u32,
    count: u32,
    stride: u32,
    channel: u32,
    shader: u32,
    channels: u32,
    flags: u32,
    strand_start: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Emitter {
    placement: u32,
    primitive: u32,
    cdf: f32,
    area: f32,
}

fn film_window(width: u32, height: u32, border: Option<[u32; 4]>) -> Result<[u32; 4], String> {
    let window @ [left, top, w, h] = border.unwrap_or([0, 0, width, height]);
    if !(1..=65536).contains(&width)
        || !(1..=65536).contains(&height)
        || left >= width
        || top >= height
        || w == 0
        || h == 0
        || w > width - left
        || h > height - top
    {
        return Err("invalid OptiX film window".into());
    }
    Ok(window)
}

#[repr(C)]
struct Info {
    camera: [Row; 10],
    width: u32,
    height: u32,
    samples: u32,
    seed: u32,
    world: [u32; 2],
    lamps: u32,
    emitters: u32,
    meshes: u32,
    placements: u32,
    flags: u32,
    planes: u32,
    passes: Row,
    alpha_cut: f32,
    mattes: u32,
    normal: u32,
    guides: u32,
    // Local film, full sensor. The window origin is measured from top left.
    left: u32,
    top: u32,
    full_width: u32,
    full_height: u32,
    camera_glow: Row,
    features: u32,
}
const _: () = assert!(std::mem::size_of::<Info>() == 276);
const _: () = assert!(std::mem::size_of::<Mesh>() == 32);

unsafe extern "C" {
    fn nbc_project(
        ptx: *const u8,
        size: usize,
        info: *const Info,
        buffers: *const *const u8,
        bytes: *const usize,
        film: *mut f32,
        seconds: *mut f64,
        cancelled: Option<extern "C" fn() -> i32>,
        error: *mut u8,
        capacity: i32,
    ) -> i32;
}

fn read<const N: usize>(dir: &Path, file: &str) -> Result<Vec<[f32; N]>, String>
where
    [f32; N]: Pod,
{
    use std::io::Read;
    let mut f = fs::File::open(dir.join(file)).map_err(|e| format!("{file}: {e}"))?;
    let length = f.metadata().map_err(|e| e.to_string())?.len();
    let n = length / 4;
    if n % N as u64 != 0 || n > u32::MAX as u64 || length != n * 4 {
        return Err(format!("invalid project stream {file}"));
    }
    let mut data = vec![[0.; N]; n as usize / N];
    f.read_exact(bytemuck::cast_slice_mut(&mut data))
        .map_err(|e| format!("{file}: {e}"))?;
    if data.iter().flatten().any(|v| !v.is_finite()) {
        return Err(format!("nonfinite data in {file}"));
    }
    Ok(data)
}

fn index(x: f32, len: usize) -> Result<usize, String> {
    if x >= 0. && x.fract() == 0. && x < len as f32 {
        Ok(x as usize)
    } else {
        Err("invalid project placement index or visibility mask".into())
    }
}

// Only emitter references are repeated per placement. Geometry remains
// object-local even for an emissive object used thousands of times.
fn area(a: &[f32; 16], tri: &[[f32; 8]]) -> f32 {
    let edge = |k: usize| -> [f32; 3] {
        std::array::from_fn(|i| (0..3).map(|j| a[3 * j + i] * (tri[k][j] - tri[0][j])).sum())
    };
    let (u, v) = (edge(1), edge(2));
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    0.5 * cross.iter().map(|x| x * x).sum::<f32>().sqrt()
}

struct Material {
    offset: u32,
    flags: u32,
    attrs: usize,
    channels: usize,
    strand_channels: Option<[u32; 2]>,
    power: f32,
    glow: Option<Row>,
}

// Matched by ProjectFeatures in nb_project.h. Bind only discrete shader
// choices. Resolution, lights, materials and sample settings remain data.
const ONE_DRAW: u32 = 1;
const SIMPLE_FILM: u32 = 2;
const NO_WALK: u32 = 4;
const NO_GLOW: u32 = 8;
const NO_LAMPS: u32 = 16;

fn project_features(lamps: &[[Row; 6]], mesh_lights: bool, auxiliary: bool, scatter: bool, glow: bool) -> u32 {
    // Distant lights have no receiver-dependent distance falloff. For
    // finite lights keep a separate mesh draw to avoid adding selection
    // noise near a light. A single source family always takes one draw.
    let single = !mesh_lights || lamps.iter().all(|l| l[0][3] == 2.);
    u32::from(single) * ONE_DRAW
        | (u32::from(!auxiliary) * SIMPLE_FILM)
        | (u32::from(!scatter) * NO_WALK)
        | (u32::from(!glow) * NO_GLOW)
        | (u32::from(lamps.is_empty()) * NO_LAMPS)
}

// Project-only annotations on the validated program. Shadow rays consume
// null transmission, sampled mesh lights consume radiance. Mark the reverse
// dependency closure of those outputs in spare header components. Keep the
// shared program layout, register numbers and texture payloads intact.
// Also check whether any diffuse closure could enter the random walk.
// Only a constant profile that rules it out lets us drop that device code.
fn mark_dependencies(rows: &mut [Row]) -> bool {
    let mut scatter = false;
    const SHADOW: u8 = 1;
    const LIGHT: u8 = 2;
    let count = rows[11][0] as usize;
    let mut uses = [0_u8; 192];
    let mut headers = [0; 192];
    // Register zero also fills unused entries in the operand vectors.
    uses[0] = SHADOW | LIGHT;
    let mut i = 12;
    for header in &mut headers[..count] {
        *header = i;
        i += 4 + rows[i][2] as usize;
    }
    for _ in 0..rows[11][1] as usize {
        // Tag a direct Normal Map socket in the unused leaf header. Do
        // not change register alpha or infer the node type from RGB values.
        let normal = rows[i + 1][2] as usize;
        rows[i][2] = u8::from(rows[i][0] == 0. && normal < count && rows[headers[normal]][0] == 14.) as f32;
        if rows[i][0] <= 1. {
            let profile = headers[rows[i + 7][3] as usize];
            scatter |= rows[profile][0] != 0. || rows[profile + 4][..2] == [1., 0.];
        }
        let (shadow, light): (&[usize], &[usize]) = match rows[i][0] as u32 {
            0 => (&[0, 7], &[0, 7, 23, 24]),
            6 => (&[0, 1], &[]),
            7 => (&[], &[0, 1, 24]),
            11..=13 => (&[0], &[]),
            _ => (&[], &[]),
        };
        for (bit, sockets) in [(SHADOW, shadow), (LIGHT, light)] {
            for &k in sockets {
                uses[rows[i + 1 + k / 4][k % 4] as usize] |= bit;
            }
        }
        i += 8;
    }
    for (dst, &i) in headers[..count].iter().enumerate().rev() {
        let mask = uses[dst];
        rows[i][3] = f32::from((SHADOW | LIGHT) ^ mask);
        for &arg in rows[i + 1..i + 4].iter().flatten() {
            uses[arg as usize] |= mask;
        }
    }
    scatter
}

// A path switch can make shadow throughput constant even on a textured
// surface. Propagate only values proved independent of the intersection.
// Leave unrecognized data and nontrivial arithmetic to the device.
fn uniform_shadow(rows: &[Row]) -> Option<Row> {
    let mut regs: [Option<Row>; 192] = [None; 192];
    let mut i = 12;
    for dst in 0..rows[11][0] as usize {
        let arg = |n: usize| regs[rows[i + 1][n] as usize];
        let mode = rows[i][1] as u32;
        let value = match rows[i][0] as u32 {
            0 => Some(rows[i + 4]),
            36 if mode < 8 => Some([u32::from(mode == 1) as f32; 4]),
            3 => {
                let a = arg(0).map(|r| r[0]);
                let b = arg(1).map(|r| r[0].clamp(0., 1.));
                let factor = b.map(|x| if mode == 0 { 1. - x } else { x });
                match (a, factor) {
                    (Some(0.), _) | (_, Some(0.)) => Some([0.; 4]),
                    (Some(x), Some(y)) => Some([x * y; 4]),
                    _ => None,
                }
            }
            _ => None,
        };
        regs[dst] = value;
        i += 4 + rows[i][2] as usize;
    }
    let mut out = [0.; 4];
    for _ in 0..rows[11][1] as usize {
        let socket = |n: usize| regs[rows[i + 1 + n / 4][n % 4] as usize];
        let kind = rows[i][0] as u32;
        if matches!(kind, 0 | 6 | 11..=13) {
            let alpha = if kind == 0 {
                1. - socket(7)?[0].clamp(0., 1.)
            } else {
                1.
            };
            if alpha != 0. {
                let w = socket(0)?[0].max(0.) * alpha;
                if w > 0. {
                    let base = if kind == 6 { socket(1)? } else { [1.; 4] };
                    for c in 0..3 {
                        out[c] = base[c].max(0.).mul_add(w, out[c]);
                    }
                }
            }
        }
        i += 8;
    }
    out[..3].iter().all(|&v| (0. ..=1.).contains(&v)).then_some(out)
}

// The zero-density Principled Volume limit of the instanced renderer.
// Prove spatial constancy and the camera-ray gate from the validated graph.
// Other media must stay on the explicitly diagnosed fallback.
fn camera_glow(graph: &Value) -> Option<Row> {
    let [leaf] = graph["leaves"].as_array()?.as_slice() else {
        return None;
    };
    if leaf[0] != 13 {
        return None;
    }
    let ops = graph["ops"].as_array()?;
    let node = |r: &Value| ops.get(r.as_u64()? as usize);
    let constant = |r: &Value| -> Option<Row> {
        let op = node(r)?;
        if op[0] != "constant" {
            return None;
        }
        serde_json::from_value(op[3][0].clone()).ok()
    };
    let args = &leaf[2];
    if constant(&args[3])?[0] != 0. || constant(&args[0])?[0] != 1. {
        return None;
    }
    let mut color = constant(&args[23])?;
    let strength = node(&args[24])?;
    let camera = |op: &Value| op[0] == "path" && op[1] == 0;
    let scale = if camera(strength) {
        1.
    } else if strength[0] == "math" && strength[1] == 2 {
        let a = &strength[2][0];
        let b = &strength[2][1];
        if camera(node(a)?) {
            constant(b)?[0]
        } else if camera(node(b)?) {
            constant(a)?[0]
        } else {
            return None;
        }
    } else {
        return None;
    };
    for v in &mut color[..3] {
        *v *= scale;
        if !v.is_finite() || *v < 0. {
            return None;
        }
    }
    color[3] = 0.;
    Some(color)
}

// Keep diagnostics next to the interpreter's accepted subset. A node outside
// it cannot silently turn into a zero-valued socket.
fn material(
    dir: &Path,
    m: &Value,
    atlas: &mut Atlas,
    nodes: &mut Vec<Row>,
    notes: &mut BTreeSet<String>,
    strict: bool,
) -> Result<Material, String> {
    let mut replacements = Vec::new();
    let graph = &m["node_graph"];
    let ops = graph["ops"].as_array().ok_or("missing node operations")?;
    if ops.len() > 192 {
        return Err(format!("{} shader operations exceed the OptiX limit of 192", ops.len()));
    }
    let mut approximations = BTreeSet::new();
    for (i, op) in ops.iter().enumerate() {
        let name = op[0].as_str().ok_or("unlabelled node")?;
        let mode = op[1].as_u64().unwrap_or_default();
        let supported = match name {
            "math" => mode & 127 <= 22,
            "vector" => mode <= 15,
            "mix" => mode & 31 <= 13,
            "mapping" => mode <= 3,
            "gradient" => mode <= 6,
            "coord" => mode % 32 <= 16,
            "falloff" | "camera" => mode <= 2,
            "magic" | "spectrum" | "wire" | "tangent" | "occlusion" | "gabor" | "ies" | "to_hue" | "from_hue"
            | "voronoi4" | "raycast" => false,
            _ => true,
        };
        if !supported {
            if strict {
                return Err(format!("unsupported OptiX node {name}, mode {mode}"));
            }
            replacements.push(i);
            notes.insert(format!(
                "OptiX / {} / {name} [{i}]: approximating mode {mode} with a constant socket",
                m["name"]
            ));
            continue;
        }
        match name {
            "scatter" => {
                approximations.insert("subsurface (isotropic legacy Random Walk only, other profiles use diffuse)");
            }
            "constant" | "scalar" | "weight" | "combine" | "channel" | "attribute" | "fresnel" | "channel_data"
            | "gamma" | "brightness" | "ramp" | "window" => (),
            "image" | "image8" => (),
            "noise" if mode & 12 != 0 => {
                approximations.insert("1D or 2D noise (sampled as a 3D field)");
            }
            "bump" | "normal" | "noise" | "voronoi" | "wave" | "gradient" | "path" | "curves" | "coord" | "hue_sat"
            | "strand" | "mapping" | "mix" | "math" | "vector" | "hosek_sky" | "ridged" | "sphere_uv" | "falloff"
            | "brick" | "checker" | "clamp" | "range" | "rotate" | "white" | "white4" | "noise4_factor"
            | "smooth_voronoi" | "camera" => {
                approximations.insert(name);
            }
            other => return Err(format!("unsupported OptiX node {other}")),
        }
    }
    // Use #109's baker and per-socket approximations first. Some operations
    // implemented on Metal have no OptiX equivalent yet. Preserve every other
    // node and its index, including references from the output closures.
    let mut replacement;
    let input = if replacements.is_empty() {
        m
    } else {
        replacement = m.clone();
        for i in replacements {
            let op = &mut replacement["node_graph"]["ops"][i];
            let val = match op[0].as_str() {
                Some("occlusion" | "ies") => 1.,
                Some("wire" | "raycast") => 0.,
                _ => 0.5,
            };
            *op = json!(["constant", 0, [], [[val, val, val, 1.]]]);
        }
        &replacement
    };
    let mut program = Program::read_instanced(dir, input, atlas)?;
    let scatter = mark_dependencies(&mut program.rows);
    let glow = camera_glow(graph);
    let mut emissive = false;
    let mut explicit_refraction = false;
    for leaf in graph["leaves"].as_array().ok_or("missing surface closures")? {
        let kind = leaf[0].as_u64().ok_or("invalid surface")?;
        let limit = match kind {
            0 => "Principled (no anisotropy, sheen or thin film)",
            1 => "Diffuse (Lambert, rough diffuse in shared GGX pairs)",
            2 => "Glossy (isotropic GGX or Beckmann)",
            3 => "Glass (GGX)",
            4 => {
                explicit_refraction = true;
                "Refraction (GGX glass)"
            }
            5 => "Translucent (diffuse transmission)",
            6 => continue,
            7 => {
                emissive = true;
                continue;
            }
            8 if leaf[1] == 1 => "Velvet (Ashikhmin)",
            8 => "Sheen (diffuse)",
            9 => "Toon (diffuse)",
            10 => continue,
            13 if glow.is_some() => continue,
            11..=13 => "volume boundary (no scattering, extinction or general emission)",
            14 => continue,
            15 => "Principled Hair (diffuse fiber)",
            _ => return Err(format!("unsupported closure {kind}")),
        };
        approximations.insert(limit);
    }
    if !approximations.is_empty() {
        notes.insert(format!(
            "OptiX preview / {}: approximate {}",
            m["name"].as_str().unwrap_or("unnamed material"),
            approximations.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    let mask = m["matte_mask"].as_u64().unwrap_or(0);
    if mask > 65535 {
        return Err("invalid compositor mask".into());
    }
    let shadow = program.transparent.then(|| uniform_shadow(&program.rows)).flatten();
    if let Some(transmittance) = shadow {
        nodes.push(transmittance);
    }
    let offset = u32::try_from(nodes.len()).map_err(|_| "node offset overflow")?;
    let attrs = program.rows[11][3] as usize;
    let channels = m["channels"].as_array().map_or(0, Vec::len);
    // The checked interpreter is limited to 192 operations. Cache its
    // length in the mesh record to avoid a dependent global load at SER.
    let flags = ((mask as u32) << 16)
        | ((ops.len() as u32) << 8)
        | (u32::from(explicit_refraction) << 6)
        | (u32::from(scatter) << 5)
        | (u32::from(shadow.is_some()) << 3)
        | u32::from(program.transparent)
        | (u32::from(emissive) << 1)
        | (u32::from(m["channels"][0][0] == "uv") << 2);
    nodes.extend(program.rows);
    if nodes.len() >= 1 << 29 {
        return Err("OptiX program buffer too large".into());
    }
    // NONE removes the material from direct light sampling, not from
    // visible emission. In particular it must not take a share of a
    // clamped lamp draw or compete with BSDF hits in the light PDF.
    let power = if emissive && m["emission_sampling"] != "NONE" {
        m["emission_strength"].as_f64().unwrap_or(1.).max(0.001) as f32
    } else {
        0.
    };
    Ok(Material {
        offset,
        flags,
        attrs,
        channels,
        strand_channels: m
            .get("strand_channels")
            .map(|v| serde_json::from_value(v.clone()).map_err(|e| e.to_string()))
            .transpose()?,
        power,
        glow,
    })
}

fn mesh(s: &Asset, m: &Material, sizes: [usize; 4]) -> Result<Mesh, String> {
    let [corners, points, channels, roots] = sizes;
    let (base, count, stride, ch) = (s.base as usize, s.count as usize, s.stride as usize, s.channel as usize);
    if count == 0
        || m.channels > 8
        || if stride == 0 {
            base + count * 3 > corners
                || ch + count * 3 * m.channels > channels
                || (m.attrs != 0 && m.attrs != 3 * count)
        } else {
            stride < 4 || base + count * stride > points || ch + count > roots || m.attrs != 0
        }
    {
        return Err("invalid geometry span in evaluated project".into());
    }
    let strand_start = if let Some([start, first]) = m.strand_channels {
        let index = s.channel.checked_sub(first).ok_or("invalid strand ordinal")? as usize;
        let offset = start as usize + index * m.channels;
        if stride == 0 || m.channels < 2 || offset + count * m.channels > channels {
            return Err("invalid strand channel span".into());
        }
        offset as u32
    } else {
        if stride != 0 && m.channels > 1 {
            return Err("missing strand channels".into());
        }
        0
    };
    Ok(Mesh {
        base: s.base,
        count: s.count,
        stride: s.stride,
        channel: s.channel,
        shader: m.offset,
        channels: m.channels as u32,
        flags: m.flags,
        strand_start,
    })
}

/// Poll a non-blocking cancellation callback between bounded launches.
pub fn render_interruptible(
    dir: &Path,
    samples: u32,
    seed: u32,
    strict: bool,
    cancelled: Option<extern "C" fn() -> i32>,
) -> Result<Value, String> {
    let start = std::time::Instant::now();
    let (film, mut report) = trace(dir, samples, seed, strict, cancelled, 0)?;
    film.write(dir)?;
    report["optix"]["seconds"]["native"] = json!(start.elapsed().as_secs_f64());
    Ok(report)
}

fn trace(
    dir: &Path,
    samples: u32,
    seed: u32,
    strict: bool,
    cancelled: Option<extern "C" fn() -> i32>,
    step: usize,
) -> Result<(Film, Value), String> {
    let start = std::time::Instant::now();
    let file = fs::File::open(dir.join("native.json")).map_err(|e| e.to_string())?;
    let mut spec: Spec = serde_json::from_reader(std::io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let change = (step != 0).then(|| Step::load(dir, step, &mut spec)).transpose()?;
    let [left, top, width, height] = film_window(spec.width, spec.height, spec.border)?;
    let (w, h) = (width as usize, height as usize);
    if !cfg!(target_endian = "little")
        || !(1..=10_000_000).contains(&(w * h))
        || w > 65536
        || h > 65536
        || !(1..=8192).contains(&samples)
        || spec.project_mattes > 16
        || spec.assets.len() > 1 << 24
    {
        return Err("invalid or oversized OptiX project".into());
    }
    if spec.equidistant {
        return Err("OptiX project: fisheye camera is not supported".into());
    }
    if spec.light_links {
        return Err("OptiX project: light linking is not supported".into());
    }
    let device = super::super::gpu()?;
    let mut notes = BTreeSet::new();
    notes.insert("OptiX preview: fixed samples, circular lens, approximate light sampling and shadow offsets. Volume support is limited to homogeneous camera-only glow. No light tree or shadow terminator correction.".to_string());
    let mut atlas = Atlas::default();
    let mut nodes = Vec::new();
    let mut materials = Vec::new();
    for m in &spec.materials {
        materials.push(
            material(dir, m, &mut atlas, &mut nodes, &mut notes, strict).map_err(|e| format!("{}: {e}", m["name"]))?,
        );
    }
    let mut corners = read::<8>(dir, "corners.bin")?;
    let points = read::<4>(dir, "points.bin")?;
    let channels = read::<4>(dir, "channels.bin")?;
    let roots = read::<8>(dir, "roots.bin")?;
    let arcs = read::<1>(dir, "arcs.bin")?;
    if points.len() != arcs.len() || (!points.is_empty() && spec.basis != "catmull_rom") {
        return Err("unsupported strand basis or invalid arc lengths".into());
    }
    if !points.is_empty() {
        notes.insert("OptiX preview: Hair Info random and surface shading on fibers are approximate".into());
        if !spec.round_strands {
            notes.insert("OptiX preview: round Catmull-Rom curves replace camera-facing ribbons".into());
        }
    }
    let mut meshes = Vec::new();
    for asset in &spec.assets {
        meshes.push(mesh(
            asset,
            materials.get(asset.mat).ok_or("invalid material index")?,
            [corners.len(), points.len(), channels.len(), roots.len()],
        )?);
    }
    let mut placements = read::<16>(dir, "instances.bin")?;
    if let Some(delta) = &change {
        let packet = fs::File::open(dir.join(format!("step-{step}.bin"))).map_err(|e| e.to_string())?;
        delta.apply(
            std::io::BufReader::new(packet),
            &spec.assets,
            &mut placements,
            &mut corners,
        )?;
    }
    if placements.len() > 1 << 24 {
        return Err("invalid OptiX instance count".into());
    }
    let mut volume = None;
    let mut overlapping = false;
    let mut emitters = Vec::new();
    let mut total = 0_f64;
    for (i, a) in placements.iter().enumerate() {
        let id = index(a[12], meshes.len())?;
        index(a[13], 64)?;
        let b = &meshes[id];
        let mat = &materials[spec.assets[id].mat];
        if let Some(mut glow) = mat.glow {
            glow[3] = u8::from(spec.camera_medium == Some(i)) as f32;
            overlapping |= volume.replace((id, glow)).is_some();
        }
        let power = mat.power;
        if b.stride > 0 || power == 0. || (a[13] as u32) & 14 == 0 {
            continue;
        }
        for j in 0..b.count {
            let k = (b.base + j * 3) as usize;
            let surface = area(a, &corners[k..k + 3]);
            if surface > 0. {
                total += f64::from(surface) * f64::from(power);
                emitters.push(Emitter {
                    placement: i as u32,
                    primitive: j,
                    cdf: total as f32,
                    area: surface,
                });
            }
        }
    }
    if !total.is_finite() || total > f32::MAX as f64 || emitters.len() > 1 << 26 {
        return Err("invalid mesh light distribution".into());
    }
    for light in &mut emitters {
        light.cdf /= total as f32;
    }
    let sampled_world = change
        .filter(|c| c.world_map)
        .map(|_| dir.join(format!("world-{step}")));
    let sky = sampled_world.as_deref().unwrap_or(dir);
    let size = spec.environment.unwrap_or_default();
    let mut world = if spec.environment.is_some() {
        read::<3>(sky, "world.rgb")?
    } else {
        vec![]
    };
    if world.len() != size[0] as usize * size[1] as usize || world.len() > 1 << 26 {
        return Err("invalid world map".into());
    }
    let mut flags = u32::from(spec.orthographic);
    // Sample clamping depends on proposal probabilities. Preserve the
    // uniform direct-light distribution of projects without a light tree.
    if !spec.light_tree && spec.camera[8][0] > 0. {
        flags |= 64;
    }
    if spec.pixel_filter == "GAUSSIAN" {
        flags |= 32;
    } else if !matches!(spec.pixel_filter.as_str(), "" | "BOX") {
        notes.insert(format!(
            "OptiX preview: {} pixel filter is unsupported. Using a box filter.",
            spec.pixel_filter
        ));
    }
    if let Some([x, y, screen]) = spec.camera_environment {
        let visible = read::<3>(sky, "camera-world.rgb")?;
        if size != [x, y] || visible.len() != world.len() || screen > 1 {
            return Err("unsupported camera/lighting map layout".into());
        }
        flags |= 2 | (screen << 2);
        world.extend(visible);
    }
    if spec.lamps.iter().any(|l| l[0][3] > 2. || l[5][3] < 0.) {
        notes.insert("OptiX preview: spot cones and lamp profiles/spread are approximate".to_owned());
    }
    if !spec.lamp_ranges.is_empty() && spec.lamp_ranges.len() != spec.lamps.len() {
        return Err("invalid lamp range count".into());
    }
    let mut lights = Vec::with_capacity(7 * spec.lamps.len());
    for (index, lamp) in spec.lamps.iter().enumerate() {
        let profile = spec.lamp_ranges.get(index).copied().unwrap_or([0., 0., 1., 1.]);
        if profile[1] == -4. {
            return Err(format!(
                "lamp {index}: directional light textures are unsupported on OptiX"
            ));
        }
        if lamp[5][3] < 0. && lamp[5][1] == 0. {
            return Err(format!("lamp {index}: zero spread is unsupported on OptiX"));
        }
        lights.extend_from_slice(lamp);
        lights.push(profile);
    }
    // The first three float4 planes are always present. Extra passes
    // follow finish.py's layout, then any auxiliary guides in a separate tail.
    let planes = if spec.camera_passes.is_some() {
        4 + spec.project_mattes.div_ceil(4) + u32::from(spec.project_normal)
    } else {
        if spec.project_mattes != 0 || spec.project_normal {
            return Err("missing camera pass settings".into());
        }
        3
    };
    let guides = u32::from(spec.project_guides || spec.project_denoise);
    // A single closed domain needs one inside/outside bit per camera path.
    // Do not guess ordering or add emission twice in overlapping domains.
    let mut camera_glow = [0.; 4];
    if let Some((id, glow)) = volume {
        if overlapping || meshes[id].stride != 0 {
            let reason = "OptiX preview: camera volume emission skipped, requires one closed mesh domain";
            if strict {
                return Err(reason.into());
            }
            notes.insert(reason.to_owned());
        } else {
            meshes[id].flags |= 16;
            camera_glow = glow;
        }
    }
    let info = Info {
        features: project_features(
            &spec.lamps,
            !emitters.is_empty(),
            guides != 0 || planes > 3,
            meshes.iter().any(|m| m.flags & 32 != 0),
            camera_glow.iter().any(|&x| x != 0.),
        ),
        camera_glow,
        camera: spec.camera,
        width,
        height,
        left,
        top,
        full_width: spec.width,
        full_height: spec.height,
        samples,
        seed,
        world: size,
        lamps: spec.lamps.len() as u32,
        emitters: emitters.len() as u32,
        meshes: meshes.len() as u32,
        placements: placements.len() as u32,
        flags,
        planes,
        passes: spec.camera_passes.unwrap_or_default(),
        alpha_cut: spec.depth_alpha_threshold.unwrap_or(0.),
        mattes: spec.project_mattes,
        normal: u32::from(spec.project_normal),
        guides,
    };
    let buffers: [&[u8]; 12] = [
        cast_slice(&meshes),
        cast_slice(&placements),
        cast_slice(&corners),
        cast_slice(&points),
        cast_slice(&channels),
        cast_slice(&roots),
        cast_slice(&nodes),
        cast_slice(&atlas.rows),
        cast_slice(&world),
        cast_slice(&lights),
        cast_slice(&emitters),
        cast_slice(&arcs),
    ];
    let ptrs = buffers.map(<[u8]>::as_ptr);
    let bytes = buffers.map(<[u8]>::len);
    let mut film = vec![[0_f32; 4]; w * h * (planes + 2 * guides) as usize];
    let mut error = [0; 4096];
    // Compile, acceleration, synchronized trace, device events, time to
    // first launch, input transfers and film readback. Setup includes this
    // Rust reader as well as the native pipeline and acceleration work.
    let mut seconds = [0_f64; 7];
    seconds[4] = start.elapsed().as_secs_f64();
    let ptx = include_bytes!(concat!(env!("OUT_DIR"), "/nb_project.ptx"));
    // SAFETY: fixed-width POD ABI, spans checked above. nbc_project waits for
    // all copies and launches before returning, including on error.
    let rc = unsafe {
        nbc_project(
            ptx.as_ptr(),
            ptx.len(),
            &info,
            ptrs.as_ptr(),
            bytes.as_ptr(),
            film.as_mut_ptr().cast(),
            seconds.as_mut_ptr(),
            cancelled,
            error.as_mut_ptr(),
            error.len() as i32,
        )
    };
    if rc != 0 {
        return Err(super::super::err_string(&error));
    }
    if film.iter().flatten().any(|v| !v.is_finite()) {
        return Err("nonfinite OptiX film".into());
    }
    let layout = Layout {
        w,
        h,
        planes,
        denoise: spec.project_denoise,
        save_guides: spec.project_guides,
        mattes: spec.project_mattes,
        normal: spec.project_normal,
    };
    if spec.project_denoise {
        notes.insert("OptiX preview: OIDN with first-surface albedo and camera-space normals".into());
    }
    Ok((
        Film {
            layout,
            samples,
            data: film,
        },
        json!({"warnings":notes,"denoiser":if spec.project_denoise{"oidn_guided"}else{"none"},"shared_filter":false,
            "pipeline_ready_ms":seconds[0]*1000., "bvh_ready_ms":seconds[1]*1000.,
            "load_ms":seconds[4]*1000., "trace_ms":[seconds[3]*1000.], "ms":[seconds[2]*1000.],
        "optix":{"device":device,"geometry_structures":meshes.len(),"instances":placements.len(),
            "unique_triangles":corners.len()/3,"curve_points":points.len(),"mesh_lights":emitters.len(),
            "input_bytes":bytes.iter().sum::<usize>(),
            "seconds":{"compile":seconds[0],"acceleration":seconds[1],"trace":seconds[2],
                "gpu":seconds[3],"setup":seconds[4],"upload":seconds[5],"readback":seconds[6],
                "native":start.elapsed().as_secs_f64()}}}),
    ))
}

#[cfg(test)]
mod tests;
