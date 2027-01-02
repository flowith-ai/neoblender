//! Intel Open Image Denoise, loaded at run time (no link-time dependency).
//!
//! Blender ships OIDN 2.x (CPU + Metal devices) and so does the `bpy` wheel, so on any machine that can
//! run the `.blend` bridge the same denoiser Cycles uses is available. The library is `dlopen`ed from
//! `$HB_OIDN_LIB`, the bundled Blender.app, or the project's `.venv-bpy` wheel. When it cannot be found,
//! callers fall back to the built-in A-Trous filter. GPU renders at preview sample counts run the same network
//! (OIDN's "fast" weights) as Metal compute kernels instead (`metal_nn.rs`); `HB_DENOISER=oidn` keeps OIDN.
//!
//! At 12–64 spp, standalone CPU stills from 64 Ki to 2 Mi pixels can use balanced guide
//! prefilters with high-quality colour. Pinhole CPU movies can select balanced colour with
//! noisy guides. Explicit `NB_OIDN_QUALITY`, `NB_OIDN_PREFILTER` and `NB_DENOISER` controls
//! take precedence. See docs/CPU_RENDERING.md for the size limits and fallbacks.

mod cpu_bands;
#[path = "still_band.rs"]
mod still_band;
mod tiles;

#[cfg(all(target_os = "macos", feature = "bench-oidn-commands"))]
pub(crate) mod commands {
    use objc2::runtime::ProtocolObject;
    use objc2_metal::MTLCommandBuffer;
    use std::ffi::c_void;
    use std::sync::Once;

    extern "C" {
        fn nb_oidn_watch_buffer(example: *const c_void);
        fn nb_oidn_window_begin() -> *mut c_void;
        fn nb_oidn_window_end(handle: *mut c_void);
    }

    // Verifying guides selects a different filter. Allow the benchmark
    // build to observe the default still path without changing that choice.
    pub(super) fn watching() -> bool {
        ["OIDN_VERIFY_GUIDES", "OIDN_OBSERVE_COMMANDS"]
            .iter()
            .any(|key| neoblender_ir::envvar::var(key).as_deref() == Ok("1"))
    }

    pub(crate) fn install(cb: &ProtocolObject<dyn MTLCommandBuffer>) {
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            if watching() {
                // SAFETY: the buffer is live for class lookup. No object pointer is retained.
                unsafe { nb_oidn_watch_buffer(std::ptr::from_ref(cb).cast()) }
            }
        });
    }

    pub(super) struct Window(*mut c_void);

    impl Window {
        pub(super) fn begin() -> Self {
            // SAFETY: private handle released once on all exit paths, including OIDN errors.
            Self(unsafe { nb_oidn_window_begin() })
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            // SAFETY: the observer owns the handle until the last callback has returned.
            unsafe { nb_oidn_window_end(self.0) }
        }
    }
}

use std::ffi::{c_char, c_void, CStr, CString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

#[cfg(not(windows))]
extern "C" {
    fn dlopen(filename: *const c_char, flag: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(filename: *const u16, file: Handle, flags: u32) -> Handle;
    fn GetProcAddress(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}
#[cfg(windows)]
unsafe fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void {
    GetProcAddress(handle, symbol)
}

// Both the CPU API and the CUDA shim retain function pointers for the lifetime of the process.
#[cfg(not(windows))]
pub(crate) fn open_library(path: &std::path::Path) -> Option<Handle> {
    const RTLD_NOW: i32 = 0x2;
    // 0x4 means RTLD_LOCAL on macOS but RTLD_NOLOAD on Linux.
    #[cfg(target_vendor = "apple")]
    const RTLD_LOCAL: i32 = 0x4;
    #[cfg(not(target_vendor = "apple"))]
    const RTLD_LOCAL: i32 = 0;
    let name = CString::new(path.to_string_lossy().as_bytes()).ok()?;
    let h = unsafe { dlopen(name.as_ptr(), RTLD_NOW | RTLD_LOCAL) };
    (!h.is_null()).then_some(h)
}

#[cfg(windows)]
pub(crate) fn open_library(path: &std::path::Path) -> Option<Handle> {
    use std::os::windows::ffi::OsStrExt;
    // Blender keeps OIDN, its core and TBB together in blender.shared. Resolve imports relative to
    // the selected DLL, including for non-ASCII install paths, without changing the process search path.
    const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x100;
    const LOAD_LIBRARY_SEARCH_DEFAULT_DIRS: u32 = 0x1000;
    let path = std::path::absolute(path).ok()?;
    let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let flags = LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS;
    let h = unsafe { LoadLibraryExW(name.as_ptr(), std::ptr::null_mut(), flags) };
    (!h.is_null()).then_some(h)
}

const OIDN_FORMAT_FLOAT3: i32 = 3;
const OIDN_DEVICE_TYPE_DEFAULT: i32 = 0;
const OIDN_DEVICE_TYPE_CPU: i32 = 1;
const OIDN_DEVICE_TYPE_METAL: i32 = 5;

type Handle = *mut c_void;

type DeviceCall = unsafe extern "C" fn(Handle);

#[allow(non_snake_case)]
struct Api {
    oidnNewDevice: unsafe extern "C" fn(i32) -> Handle,
    oidnCommitDevice: unsafe extern "C" fn(Handle),
    #[cfg(target_os = "macos")]
    oidnNewMetalDevice: Option<unsafe extern "C" fn(*const *mut c_void, i32) -> Handle>,
    oidnGetDeviceError: unsafe extern "C" fn(Handle, *mut *const c_char) -> i32,
    oidnNewBuffer: unsafe extern "C" fn(Handle, usize) -> Handle,
    oidnWriteBuffer: unsafe extern "C" fn(Handle, usize, usize, *const c_void),
    oidnReadBuffer: unsafe extern "C" fn(Handle, usize, usize, *mut c_void),
    oidnReleaseBuffer: unsafe extern "C" fn(Handle),
    oidnNewFilter: unsafe extern "C" fn(Handle, *const c_char) -> Handle,
    oidnSetFilterImage: unsafe extern "C" fn(Handle, *const c_char, Handle, i32, usize, usize, usize, usize, usize),
    oidnSetFilterBool: unsafe extern "C" fn(Handle, *const c_char, bool),
    oidnSetFilterInt: unsafe extern "C" fn(Handle, *const c_char, i32),
    /// Optional: only a fixed `inputScale` (region renders) needs it.
    oidnSetFilterFloat: Option<unsafe extern "C" fn(Handle, *const c_char, f32)>,
    oidnCommitFilter: unsafe extern "C" fn(Handle),
    oidnExecuteFilter: DeviceCall,
    // Optional pair. Do not queue any filter without a device fence.
    queued_filters: Option<(DeviceCall, DeviceCall)>,
    oidnReleaseFilter: unsafe extern "C" fn(Handle),
}

unsafe impl Send for Api {}
unsafe impl Sync for Api {}

struct Device {
    api: &'static Api,
    dev: Handle,
    kind: &'static str,
    /// Most recently used last; a few sizes are kept so alternating sizes do not recommit filters.
    plans: Vec<Plan>,
    // Only an admission hint. Never substitute this for checking both inputs.
    still_seed: Option<u64>,
}
unsafe impl Send for Device {}

fn candidate_libs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = neoblender_ir::envvar::var("OIDN_LIB") {
        v.push(PathBuf::from(p));
    }
    v.push(PathBuf::from(
        "/Applications/Blender.app/Contents/Resources/lib/libOpenImageDenoise.dylib",
    ));
    if let Ok(exe) = std::env::current_exe() {
        // target/release/neoblender -> project root
        for anc in exe.ancestors().skip(1).take(4) {
            let venv = anc.join(".venv-bpy/lib");
            if let Ok(rd) = std::fs::read_dir(&venv) {
                for e in rd.flatten() {
                    v.push(e.path().join("site-packages/bpy/lib/libOpenImageDenoise.dylib"));
                }
            }
        }
    }
    // The OIDN Blender ships next to the binary the bridge uses (Linux tarball / Windows install).
    for var in ["NEOBLENDER_BLENDER", "HYPERBLEND_BLENDER"] {
        if let Some(dir) = std::env::var_os(var).and_then(|b| PathBuf::from(b).parent().map(PathBuf::from)) {
            v.push(dir.join("lib/libOpenImageDenoise.so.2"));
            v.push(dir.join("blender.shared/OpenImageDenoise.dll"));
            v.push(dir.join("OpenImageDenoise.dll"));
        }
    }
    v.push(PathBuf::from("/usr/local/lib/libOpenImageDenoise.dylib"));
    v.push(PathBuf::from("/opt/homebrew/lib/libOpenImageDenoise.dylib"));
    v
}

fn load_api() -> Option<Api> {
    if neoblender_ir::envvar::var("OIDN")
        .map(|v| v == "0" || v.eq_ignore_ascii_case("off"))
        .unwrap_or(false)
    {
        return None;
    }
    for path in candidate_libs() {
        if !path.is_file() {
            continue;
        }
        let Some(h) = open_library(&path) else { continue };
        // OIDN loads the CPU plugin later, after the initial DLL search scope has ended. Preload
        // it with the same scope so its sibling tbb12.dll can be resolved. Some builds bundle it.
        #[cfg(windows)]
        let _ = open_library(&path.with_file_name("OpenImageDenoise_device_cpu.dll"));
        macro_rules! sym {
            ($name:ident) => {{
                let n = CString::new(stringify!($name)).unwrap();
                let p = unsafe { dlsym(h, n.as_ptr()) };
                if p.is_null() {
                    continue;
                }
                #[allow(clippy::missing_transmute_annotations)]
                unsafe {
                    std::mem::transmute::<*mut c_void, _>(p)
                }
            }};
        }
        return Some(Api {
            oidnNewDevice: sym!(oidnNewDevice),
            oidnCommitDevice: sym!(oidnCommitDevice),
            #[cfg(target_os = "macos")]
            oidnNewMetalDevice: {
                let n = CString::new("oidnNewMetalDevice").unwrap();
                let p = unsafe { dlsym(h, n.as_ptr()) };
                (!p.is_null()).then(|| unsafe {
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*const *mut c_void, i32) -> Handle>(p)
                })
            },
            oidnGetDeviceError: sym!(oidnGetDeviceError),
            oidnNewBuffer: sym!(oidnNewBuffer),
            oidnWriteBuffer: sym!(oidnWriteBuffer),
            oidnReadBuffer: sym!(oidnReadBuffer),
            oidnReleaseBuffer: sym!(oidnReleaseBuffer),
            oidnNewFilter: sym!(oidnNewFilter),
            oidnSetFilterImage: sym!(oidnSetFilterImage),
            oidnSetFilterBool: sym!(oidnSetFilterBool),
            oidnSetFilterInt: sym!(oidnSetFilterInt),
            oidnSetFilterFloat: {
                let n = CString::new("oidnSetFilterFloat").unwrap();
                let p = unsafe { dlsym(h, n.as_ptr()) };
                (!p.is_null()).then(|| unsafe {
                    std::mem::transmute::<*mut c_void, unsafe extern "C" fn(Handle, *const c_char, f32)>(p)
                })
            },
            oidnCommitFilter: sym!(oidnCommitFilter),
            oidnExecuteFilter: sym!(oidnExecuteFilter),
            queued_filters: {
                let optional = |name: &CStr| {
                    // SAFETY: the two optional OIDN functions both have
                    // signature void(opaque_handle). The library is pinned.
                    let p = unsafe { dlsym(h, name.as_ptr()) };
                    (!p.is_null()).then(|| unsafe { std::mem::transmute::<*mut c_void, DeviceCall>(p) })
                };
                optional(c"oidnExecuteFilterAsync").zip(optional(c"oidnSyncDevice"))
            },
            oidnReleaseFilter: sym!(oidnReleaseFilter),
        });
    }
    None
}

fn api() -> Option<&'static Api> {
    static API: OnceLock<Option<Api>> = OnceLock::new();
    API.get_or_init(load_api).as_ref()
}

fn new_device(api: &'static Api, ty: i32, kind: &'static str) -> Option<Mutex<Device>> {
    #[cfg(target_os = "macos")]
    let _worker = (kind != "cpu").then(crate::metal_work::worker).transpose().ok()?;
    let dev = unsafe { (api.oidnNewDevice)(ty) };
    finish_device(api, dev, kind)
}

fn finish_device(api: &'static Api, dev: Handle, kind: &'static str) -> Option<Mutex<Device>> {
    if dev.is_null() {
        return None;
    }
    unsafe { (api.oidnCommitDevice)(dev) };
    if !unsafe { setup_ok(api, dev, kind) } {
        return None;
    }
    Some(Mutex::new(Device {
        api,
        dev,
        kind,
        plans: Vec::new(),
        still_seed: None,
    }))
}

fn device() -> Option<&'static Mutex<Device>> {
    static DEV: OnceLock<Option<Mutex<Device>>> = OnceLock::new();
    DEV.get_or_init(|| {
        let pref = neoblender_ir::envvar::var("OIDN_DEVICE")
            .unwrap_or_default()
            .to_ascii_lowercase();
        let requested_metal = matches!(pref.as_str(), "metal" | "gpu");
        let Some(api) = api() else {
            if requested_metal {
                eprintln!("nb: requested OIDN Metal unavailable, could not load OIDN");
            }
            return None;
        };
        // OIDN can open its own device even if the tracer has no Metal
        // queue. Honor the process opt-out before querying it.
        #[cfg(target_os = "macos")]
        if crate::metal_pt::disabled() {
            if requested_metal {
                eprintln!("nb: requested OIDN Metal disabled, using CPU OIDN");
            }
            return new_device(api, OIDN_DEVICE_TYPE_CPU, "cpu");
        }
        if requested_metal {
            return new_device(api, OIDN_DEVICE_TYPE_METAL, "metal").or_else(|| {
                eprintln!("nb: OIDN Metal unavailable, using CPU OIDN");
                new_device(api, OIDN_DEVICE_TYPE_CPU, "cpu")
            });
        }
        let order: Vec<(i32, &'static str)> = match pref.as_str() {
            "cpu" => vec![(OIDN_DEVICE_TYPE_CPU, "cpu")],
            "default" => vec![(OIDN_DEVICE_TYPE_DEFAULT, "default")],
            _ => vec![(OIDN_DEVICE_TYPE_CPU, "cpu"), (OIDN_DEVICE_TYPE_DEFAULT, "default")],
        };
        order.into_iter().find_map(|(ty, kind)| new_device(api, ty, kind))
    })
    .as_ref()
}

/// Which OIDN device is in use (`None` when OIDN is unavailable).
pub fn device_kind() -> Option<&'static str> {
    device().map(|d| d.lock().map(|g| g.kind).unwrap_or("?"))
}

// ---------------------------------------------------------------------------------------------
// GPU assist for long-running processes
// ---------------------------------------------------------------------------------------------
//
// Persistent workers can denoise on the primary device while a new
// Metal plan warms up. The two-view Mac still path selects its device
// separately so a fresh CLI run, MCP and Studio make the same choice.

static GPU_ASSIST: AtomicBool = AtomicBool::new(false);

/// Let denoising move to OIDN's Metal device per image size once its plan has been built in the
/// background (never blocks a render). For long-running processes; no effect when `HB_OIDN_DEVICE` is set.
pub fn enable_gpu_assist() {
    if neoblender_ir::envvar::var_os("OIDN_DEVICE").is_none() {
        GPU_ASSIST.store(true, Ordering::Relaxed);
    }
}

/// Disable the persistent worker's background assist for subsequent renders.
pub fn disable_gpu_assist() {
    GPU_ASSIST.store(false, Ordering::Relaxed);
}

// Check both devices before bypassing the built-in Metal network. OIDN
// needs a primary device even for a plan that prefers its Metal backend.
#[cfg(target_os = "macos")]
pub(crate) fn resident_metal_available(explicit: bool) -> bool {
    (explicit || GPU_ASSIST.load(Ordering::Relaxed))
        && device().is_some()
        && gpu_device().is_some_and(|d| !explicit || d.lock().is_ok_and(|d| d.api.oidnSetFilterFloat.is_some()))
}

fn gpu_device() -> Option<&'static Mutex<Device>> {
    #[cfg(target_os = "macos")]
    if crate::metal_pt::disabled() {
        return None;
    }
    static DEV: OnceLock<Option<Mutex<Device>>> = OnceLock::new();
    DEV.get_or_init(|| {
        let api = api()?;
        // Share the path tracer's command queue when it exists, so both run as one GPU workload.
        #[cfg(target_os = "macos")]
        if neoblender_ir::envvar::var_os("OIDN_OWN_QUEUE").is_none() {
            if let (Some(f), Some(q)) = (api.oidnNewMetalDevice, crate::metal_pt::queue_ptr()) {
                let _worker = crate::metal_work::worker().ok()?;
                let dev = unsafe { f(&q, 1) };
                if let Some(d) = finish_device(api, dev, "metal") {
                    return Some(d);
                }
            }
        }
        new_device(api, OIDN_DEVICE_TYPE_METAL, "metal")
    })
    .as_ref()
}

// The colour network's cleanAux contract and the prefilter plan must be
// keyed together. Switching a request cannot reuse an incompatible plan.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Guides {
    Noisy,
    MovieUhd,
    Prefilter,
    BalancedPrefilter,
    // Same networks, different OIDN tiling. Keep the plan cache disjoint.
    MovieSymmetric,
    BalancedAlbedo,
    Joint,
    Clean,
}

// Limit OIDN's network scratch, not the film or the caller's buffers.
// On a UHD CPU film the default can spend several GiB on intermediates.
// OIDN handles tile overlap and exposure internally. Keep this decision
// a function of the device and plan key so a cached plan cannot go stale.
fn metered_metal_budget_mb(guides: Guides, pixels: usize) -> i32 {
    if guides == Guides::MovieSymmetric || pixels > 2_097_152 {
        384
    } else {
        768
    }
}

#[test]
fn symmetric_movie_tiles_both_guides_without_changing_the_still_plan() {
    let movie = Guides::MovieSymmetric;
    assert!(movie.prefilter(false) && movie.prefilter(true));
    assert_eq!(metered_metal_budget_mb(movie, 1920 * 1080), 384);
    assert_eq!(metered_metal_budget_mb(Guides::BalancedPrefilter, 1920 * 1080), 768);
    assert_eq!(metered_metal_budget_mb(Guides::BalancedPrefilter, 3840 * 2160), 384);
}

fn cpu_filter_budget_mb(kind: &str, key: Key) -> Option<i32> {
    if kind != "cpu" {
        return None;
    }
    match key {
        (_, _, _, Guides::BalancedPrefilter, ..) => Some(768),
        (w, h, _, Guides::Noisy | Guides::Prefilter, ..) if w.saturating_mul(h) >= 1536 * 1024 => Some(1024),
        _ => None,
    }
}

#[test]
fn cpu_scratch_policy_is_independent_of_exposure_and_keeps_small_plans() {
    let mut plan = (800, 600, 6, Guides::Prefilter, true, true, None);
    assert_eq!(cpu_filter_budget_mb("cpu", plan), None);
    plan.0 = 1920;
    plan.1 = 1080;
    assert_eq!(cpu_filter_budget_mb("cpu", plan), Some(1024));
    plan.6 = Some(0.125f32.to_bits());
    assert_eq!(cpu_filter_budget_mb("cpu", plan), Some(1024));
    plan.3 = Guides::BalancedPrefilter;
    assert_eq!(cpu_filter_budget_mb("cpu", plan), Some(768));
    assert_eq!(cpu_filter_budget_mb("metal", plan), None);
    plan = (3840, 2160, 4, Guides::Noisy, true, true, None);
    assert_eq!(cpu_filter_budget_mb("cpu", plan), Some(1024));
    assert_eq!(cpu_filter_budget_mb("metal", plan), None);
}

// Full-width diagnostic for textured stills with no compressible margins.
// Preserve the original dimensions, radiance and exposure in the RT plan.
fn full_joint(key: Key, policy: crate::pathtracer::OidnDevice, network: Option<&str>) -> Option<Key> {
    if policy != crate::pathtracer::OidnDevice::PreferMetalPacked
        || network != Some("joint-full")
        || !matches!(key, (_, _, 6, Guides::Prefilter, true, true, _))
    {
        return None;
    }
    let mut full = key;
    full.3 = Guides::Joint;
    Some(full)
}

#[test]
fn full_joint_requires_two_guides_and_preserves_exposure() {
    use crate::pathtracer::OidnDevice::*;
    let key = (1920, 1080, 6, Guides::Prefilter, true, true, Some(0.5f32.to_bits()));
    let plan = full_joint(key, PreferMetalPacked, Some("joint-full")).unwrap();
    assert!(plan.3 == Guides::Joint && plan.0 == key.0 && plan.1 == key.1 && plan.6 == key.6);
    assert!(full_joint(key, PreferMetalPacked, Some("joint")).is_none());
    assert!(full_joint(key, PreferMetal, Some("joint-full")).is_none());
    let mut missing = key;
    missing.5 = false;
    assert!(full_joint(missing, PreferMetalPacked, Some("joint-full")).is_none());
}

// Only the packed high-quality still plan for glass is eligible.
// Never change editing, full-frame fallback, explicit or CPU plans.
fn packed_guides(guides: Guides, request: Option<&str>) -> Guides {
    match (guides, request) {
        (Guides::BalancedPrefilter, Some("albedo")) => Guides::BalancedAlbedo,
        _ => guides,
    }
}

// The packed experiment runs a single RT filter. The unfiltered guides
// must be declared noisy. Never reuse the clean-aux plan or change a
// full-frame fallback's network. Keep the network in both cache key and
// public render statistics.
fn packed_network(request: Option<&str>) -> Option<(i32, &'static str)> {
    match request {
        Some("fast") => Some((4, "oidn-packed-fast-metal")),
        Some("balanced") => Some((5, "oidn-packed-balanced-metal")),
        Some("high") => Some((6, "oidn-packed-high-metal")),
        _ => None,
    }
}

// Resolve only a copy of the full-frame plan. A missing band, an incompatible
// exposure or a failed packed filter must leave the original plan untouched.
fn packed_plan(
    mut key: Key,
    width: usize,
    policy: crate::pathtracer::OidnDevice,
    glass_aux: Option<&str>,
    network: Option<&str>,
) -> (Key, &'static str) {
    use crate::pathtracer::OidnDevice;
    key.0 = width;
    key.3 = packed_guides(key.3, glass_aux);
    key.6 = Some(1.0_f32.to_bits());
    let mut backend = "metal";
    if policy == OidnDevice::PreferMetalAlbedo {
        key.3 = Guides::BalancedAlbedo;
        backend = "oidn-packed-albedo-metal";
    } else if policy == OidnDevice::PreferMetalPacked {
        if network == Some("joint") {
            // Local joint prefilter on both auxiliary planes. A separate
            // branch keeps raw guides on the noisy-input network.
            key.2 = 6;
            key.3 = Guides::Joint;
            backend = "oidn-packed-joint-metal";
        } else if let Some((quality, name)) = packed_network(network) {
            key.2 = quality;
            key.3 = Guides::Noisy;
            backend = name;
        }
    }
    (key, backend)
}

#[test]
fn packed_albedo_is_an_explicit_two_input_plan_with_an_accurate_fallback() {
    use crate::pathtracer::OidnDevice::*;
    let base: Key = (1280, 720, 6, Guides::Prefilter, true, true, None);
    for net in [None, Some("high"), Some("fast")] {
        let (plan, label) = packed_plan(base, 448, PreferMetalAlbedo, None, net);
        assert_eq!(label, "oidn-packed-albedo-metal");
        assert!(plan == (448, 720, 6, Guides::BalancedAlbedo, true, true, Some(1.0_f32.to_bits())));
        assert!(plan.3.prefilter(false) && !plan.3.prefilter(true));
        let (regular, _) = packed_plan(base, 448, PreferMetalPacked, Some("albedo"), net);
        assert!(regular.3 != plan.3);
        assert!(base.3 == Guides::Prefilter && base.0 == 1280 && base.6.is_none());
    }
}

#[test]
fn packed_joint_keeps_quality_and_the_ordinary_prefilter_fallback() {
    use crate::pathtracer::OidnDevice::*;
    let key: Key = (1280, 720, 6, Guides::Prefilter, true, true, None);
    let (plan, label) = packed_plan(key, 400, PreferMetalPacked, None, Some("joint"));
    assert_eq!(label, "oidn-packed-joint-metal");
    assert!(plan.2 == 6 && plan.3 == Guides::Joint && key.3 == Guides::Prefilter);
    assert!(!plan.3.prefilter(false) && !plan.3.prefilter(true));
    let (other, label) = packed_plan(key, 400, PreferMetalAlbedo, None, Some("joint"));
    assert!(other.3 == Guides::BalancedAlbedo && label == "oidn-packed-albedo-metal");
}

#[test]
fn packed_experiments_keep_unrequested_networks_and_identify_actual_backend() {
    for key in [None, Some(""), Some("default"), Some("0")] {
        assert_eq!(packed_network(key), None);
    }
    for (key, q) in [("fast", 4), ("balanced", 5), ("high", 6)] {
        let (quality, name) = packed_network(Some(key)).unwrap();
        assert_eq!(q, quality);
        assert!(name.contains(key) && name.ends_with("-metal"));
    }
    for g in [Guides::Noisy, Guides::MovieUhd] {
        assert!(!g.prefilter(false) && !g.prefilter(true));
    }
}

impl Guides {
    fn prefilter(self, normal: bool) -> bool {
        match self {
            Self::Prefilter | Self::BalancedPrefilter | Self::MovieSymmetric => true,
            Self::BalancedAlbedo => !normal,
            Self::Noisy | Self::MovieUhd | Self::Clean | Self::Joint => false,
        }
    }
}

#[test]
fn packed_glass_keeps_both_inputs_but_can_skip_one_network() {
    use Guides::*;
    for mode in [Prefilter, Noisy, Clean, BalancedPrefilter] {
        assert!(packed_guides(mode, None) == mode);
        assert!(packed_guides(mode, Some("other")) == mode);
        let selected = packed_guides(mode, Some("albedo"));
        assert_eq!(selected != mode, mode == BalancedPrefilter);
        assert_eq!(selected.prefilter(false), mode.prefilter(false));
        assert_eq!(selected.prefilter(true), mode == Prefilter);
    }
    assert!(BalancedPrefilter.prefilter(true));
    assert!(BalancedAlbedo.prefilter(false));
}

/// (width, height, quality, guide policy, albedo, normal, fixed input scale as f32 bits)
type Key = (usize, usize, i32, Guides, bool, bool, Option<u32>);
static BUILDING: Mutex<Vec<Key>> = Mutex::new(Vec::new());

/// Build + warm a Metal plan for `key` on a background thread (at most one per key).
fn spawn_gpu_build(key: Key) {
    #[cfg(target_os = "macos")]
    let Ok(worker) = crate::metal_work::worker() else {
        return;
    };
    {
        let Ok(mut b) = BUILDING.lock() else { return };
        if b.contains(&key) {
            return;
        }
        b.push(key);
    }
    std::thread::spawn(move || {
        #[cfg(target_os = "macos")]
        let _worker = worker;
        if let Some(gd) = gpu_device() {
            if let Ok(mut d) = gd.lock() {
                if !d.plans.iter().any(|plan| plan.key == key) {
                    // Every window of a tiled plan uses the same three compiled
                    // filters. Warm one window while retaining the full film key.
                    let (w, h) = tiles::Layout::new(d.kind, key).map_or((key.0, key.1), |layout| layout.shape());
                    let zero = vec![[0.0f32; 3]; w * h];
                    let aux = key.4.then_some(&zero[..]);
                    let nrm = key.5.then_some(&zero[..]);
                    // SAFETY: the device mutex is held and each input spans
                    // exactly the filter's physical buffer dimensions.
                    if unsafe { execute_plan(&mut d, false, key, &zero, aux, nrm, Execution::Warm) }.is_err() {
                        eprintln!("nb: OIDN Metal GPU failed during warmup");
                    }
                }
            }
        }
        if let Ok(mut b) = BUILDING.lock() {
            b.retain(|k| *k != key);
        }
    });
}

fn as_bytes(v: &[[f32; 3]]) -> (*const c_void, usize) {
    (v.as_ptr() as *const c_void, std::mem::size_of_val(v))
}

/// Buffers + committed filters for one image configuration. Committing an OIDN filter is the expensive
/// part (network setup; on GPU devices kernel compilation), so a persistent process (MCP / HTTP server,
/// MP4 frames) reuses the plan while the size and settings stay the same and only re-uploads pixels.
struct Plan {
    key: Key,
    // Setting inputScale sticks to the filter. Never hand a still's
    // explicit exposure to a movie plan with library autoexposure.
    meter_still: bool,
    // The key always identifies the full frame. Only the device buffers
    // and filter descriptors are local to a window.
    tiles: Option<tiles::Layout>,
    bands: Option<cpu_bands::Bands>,
    color: Handle,
    albedo: Option<Handle>,
    normal: Option<Handle>,
    output: Handle,
    /// prefilters (Accurate mode) first, main filter last
    filters: Vec<Handle>,
    guides: Option<GuideSnapshot>,
}
unsafe impl Send for Plan {}

// A full-frame plan retains its filtered planes on the device. A tiled
// plan only owns one window there, so keep its stitched planes together
// with the exact input snapshot and evict them as one unit.
struct GuideSnapshot {
    raw: GuideInputs,
    clean: Option<GuideInputs>,
}

impl GuideSnapshot {
    fn matches(&self, albedo: &[[f32; 3]], normal: &[[f32; 3]], tiled: bool) -> bool {
        (!tiled || self.clean.is_some()) && self.raw.matches(albedo, normal)
    }
}

struct GuideInputs {
    albedo: Vec<[f32; 3]>,
    normal: Vec<[f32; 3]>,
}

impl GuideInputs {
    fn matches(&self, albedo: &[[f32; 3]], normal: &[[f32; 3]]) -> bool {
        let same = |a: &[[f32; 3]], b: &[[f32; 3]]| {
            a.len() == b.len()
                && a.iter()
                    .flatten()
                    .zip(b.iter().flatten())
                    .all(|(x, y)| x.to_bits() == y.to_bits())
        };
        same(&self.albedo, albedo) && same(&self.normal, normal)
    }
}

#[cfg(test)]
#[test]
fn exact_relight_guides_only() {
    let a = [[0., 0.5, 0.25]];
    let b = [[0., 1., 0.]];
    let stored = GuideInputs {
        albedo: a.to_vec(),
        normal: b.to_vec(),
    };
    assert!(stored.matches(&a, &b));
    assert!(!stored.matches(&a, &[]));
    assert!(!stored.matches(&a, &[[-0., 1., 0.]]));
    assert!(!stored.matches(&[[0., 0.5, f32::from_bits(0.25f32.to_bits() + 1)]], &b));
}

#[test]
fn tiled_relight_requires_stitched_outputs_and_bit_exact_inputs() {
    let mut a = [[0.5; 3]; 2];
    let mut n = [[0., 0., 1.]; 2];
    let guide = || GuideInputs {
        albedo: a.to_vec(),
        normal: n.to_vec(),
    };
    let mut snapshot = GuideSnapshot {
        raw: guide(),
        clean: None,
    };
    assert!(snapshot.matches(&a, &n, false));
    assert!(!snapshot.matches(&a, &n, true));
    snapshot.clean = Some(guide());
    assert!(snapshot.matches(&a, &n, true));
    n[1][0] = -0.;
    assert!(!snapshot.matches(&a, &n, true));
    n[1][0] = 0.;
    a[0][2] = f32::from_bits(0.5f32.to_bits() + 1);
    assert!(!snapshot.matches(&a, &n, true));
}

impl Plan {
    unsafe fn release(self, api: &Api) {
        for f in self.filters {
            (api.oidnReleaseFilter)(f);
        }
        for b in [Some(self.color), self.albedo, self.normal, Some(self.output)]
            .into_iter()
            .flatten()
        {
            (api.oidnReleaseBuffer)(b);
        }
    }

    unsafe fn build(api: &Api, dev: Handle, key: Key, kind: &str, meter_still: bool) -> Option<Plan> {
        let (w, h, quality, guides, has_alb, has_nrm, input_scale) = key;
        let tiles = tiles::Layout::new(kind, key);
        if tiles.is_some() && api.oidnSetFilterFloat.is_none() {
            eprintln!("nb: OIDN Metal tiles require inputScale support");
            return None;
        }
        let (w, h) = tiles.as_ref().map_or((w, h), tiles::Layout::shape);
        let bands = cpu_bands::Bands::new(kind, key, api.oidnSetFilterFloat.is_some());
        let (w, h) = bands.map_or((w, h), cpu_bands::Bands::shape);
        let bytes = w * h * 12;
        let c = |s: &str| CString::new(s).unwrap();
        let (c_color, c_albedo, c_normal, c_output) = (c("color"), c("albedo"), c("normal"), c("output"));
        let (c_hdr, c_clean, c_rt, c_quality) = (c("hdr"), c("cleanAux"), c("RT"), c("quality"));
        let new_buf = || {
            let b = (api.oidnNewBuffer)(dev, bytes);
            if b.is_null() {
                // The first allocation can fail before there is a plan to
                // release. Consume its setup error on this same thread.
                let _ = setup_ok(api, dev, kind);
                return None;
            }
            Some(b)
        };
        let mut plan = Plan {
            key,
            meter_still,
            tiles,
            bands,
            color: new_buf()?,
            albedo: None,
            normal: None,
            output: std::ptr::null_mut(),
            filters: Vec::new(),
            guides: None,
        };
        let ok = (|| {
            plan.output = new_buf()?;
            if has_alb {
                plan.albedo = Some(new_buf()?);
                if has_nrm {
                    plan.normal = Some(new_buf()?);
                }
            }
            let set_quality = |f: Handle, level| {
                if level != 0 {
                    (api.oidnSetFilterInt)(f, c_quality.as_ptr(), level);
                }
                let budget = if kind == "metal" && meter_still {
                    // OIDN can otherwise hold several GiB per network
                    // at UHD. Let it tile the RT networks internally.
                    Some(metered_metal_budget_mb(guides, w * h))
                } else if kind == "metal" && guides == Guides::MovieUhd {
                    // Keep the balanced colour network, but let OIDN tile
                    // its intermediate storage. Cache this plan separately.
                    Some(384)
                } else {
                    cpu_filter_budget_mb(kind, key)
                };
                if let Some(mb) = budget {
                    (api.oidnSetFilterInt)(f, c"maxMemoryMB".as_ptr(), mb);
                }
            };
            for (name, buf, normal) in [(&c_albedo, plan.albedo, false), (&c_normal, plan.normal, true)] {
                if guides.prefilter(normal) {
                    let Some(buf) = buf else { continue };
                    let f = (api.oidnNewFilter)(dev, c_rt.as_ptr());
                    if f.is_null() {
                        return None;
                    }
                    plan.filters.push(f);
                    (api.oidnSetFilterImage)(f, name.as_ptr(), buf, OIDN_FORMAT_FLOAT3, w, h, 0, 0, 0);
                    (api.oidnSetFilterImage)(f, c_output.as_ptr(), buf, OIDN_FORMAT_FLOAT3, w, h, 0, 0, 0);
                    // A balanced guide plan keeps the colour network's
                    // requested quality independent of both RT prefilters.
                    set_quality(f, if guides == Guides::Prefilter { quality } else { 5 });
                    (api.oidnCommitFilter)(f);
                }
            }
            let f = (api.oidnNewFilter)(dev, c_rt.as_ptr());
            if f.is_null() {
                return None;
            }
            plan.filters.push(f);
            (api.oidnSetFilterImage)(f, c_color.as_ptr(), plan.color, OIDN_FORMAT_FLOAT3, w, h, 0, 0, 0);
            if let Some(b) = plan.albedo {
                (api.oidnSetFilterImage)(f, c_albedo.as_ptr(), b, OIDN_FORMAT_FLOAT3, w, h, 0, 0, 0);
            }
            if let Some(b) = plan.normal {
                (api.oidnSetFilterImage)(f, c_normal.as_ptr(), b, OIDN_FORMAT_FLOAT3, w, h, 0, 0, 0);
            }
            (api.oidnSetFilterImage)(f, c_output.as_ptr(), plan.output, OIDN_FORMAT_FLOAT3, w, h, 0, 0, 0);
            (api.oidnSetFilterBool)(f, c_hdr.as_ptr(), true);
            (api.oidnSetFilterBool)(
                f,
                c_clean.as_ptr(),
                !matches!(guides, Guides::Noisy | Guides::MovieUhd) && has_alb,
            );
            if let (Some(bits), Some(set_float)) = (input_scale, api.oidnSetFilterFloat) {
                // A fixed scale replaces OIDN's autoexposure (a region denoised with its full frame's value).
                set_float(f, c("inputScale").as_ptr(), f32::from_bits(bits));
            }
            set_quality(f, quality);
            // Commit variable-exposure plans with the full film available.
            if input_scale.is_some() || (plan.tiles.is_none() && !meter_still) {
                (api.oidnCommitFilter)(f);
            }
            Some(())
        })();
        // Drain the setup error even if allocation returned a null handle.
        // Otherwise it can be mistaken for a later execution failure.
        if !setup_ok(api, dev, kind) || ok.is_none() {
            plan.release(api);
            return None;
        }
        Some(plan)
    }
}

#[derive(Debug)]
enum PlanError {
    Unavailable,
    Device(String),
}

unsafe fn setup_ok(api: &Api, dev: Handle, _kind: &str) -> bool {
    let status = check_device(api, dev);
    #[cfg(target_os = "macos")]
    if _kind == "metal" {
        if let Err(PlanError::Device(message)) = &status {
            crate::metal_work::setup_error(message);
        }
    }
    status.is_ok()
}

unsafe fn check_device(api: &Api, dev: Handle) -> Result<(), PlanError> {
    let mut msg: *const c_char = std::ptr::null();
    let code = (api.oidnGetDeviceError)(dev, &mut msg);
    if code == 0 {
        return Ok(());
    }
    // OIDN owns the string. Copy it before releasing any failed plan.
    let error = if msg.is_null() {
        format!("device error {code}")
    } else {
        format!("device error {code}: {}", CStr::from_ptr(msg).to_string_lossy())
    };
    if neoblender_ir::envvar::var("OIDN_DEBUG").is_ok() {
        eprintln!("OIDN error: {error}");
    }
    Err(PlanError::Device(error))
}

fn quality_for(spp: u32) -> i32 {
    match neoblender_ir::envvar::var("OIDN_QUALITY")
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "fast" => 4,
        "balanced" => 5,
        "high" => 6,
        // Base plan for previews, explicit OIDN and fallback. The CPU
        // still / movie policies can request a different plan below.
        _ => {
            if spp <= 64 {
                4
            } else {
                0
            }
        }
    }
}

const MAX_PLANS: usize = 3;

/// Join on every return path, including a failed Metal render. Only the
/// opt-in overlap mode 2 also executes the exact plan on scratch inputs.
#[cfg(target_os = "macos")]
pub(crate) struct StillPlan(Option<std::thread::JoinHandle<Result<(), String>>>);

#[cfg(target_os = "macos")]
impl StillPlan {
    pub(crate) fn finish(&mut self) -> Result<(), String> {
        if let Some(job) = self.0.take() {
            match job.join() {
                Ok(result) => return result,
                Err(_) => eprintln!("nb: OIDN plan worker failed"),
            }
        }
        Ok(())
    }
}

#[cfg(target_os = "macos")]
impl Drop for StillPlan {
    fn drop(&mut self) {
        if let Err(e) = self.finish() {
            eprintln!("nb: {e}");
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) fn prepare_glass_plan(w: usize, h: usize) -> StillPlan {
    let Ok(worker) = crate::metal_work::worker() else {
        return StillPlan(None);
    };
    let job = std::thread::Builder::new()
        .name("oidn-still-plan".into())
        .spawn(move || {
            let _worker = worker;
            let start = std::time::Instant::now();
            let key: Key = (w, h, 6, Guides::BalancedPrefilter, true, true, None);
            if device().is_none() {
                return Ok(());
            }
            let Some(m) = gpu_device() else { return Ok(()) };
            let Ok(mut d) = m.lock() else { return Ok(()) };
            if d.plans.iter().any(|p| p.key == key) || d.plans.len() >= MAX_PLANS {
                return Ok(());
            }
            // Executing the exact shape forces lazy driver work into the
            // trace. Charge all of it to this frame. With edit=false run()
            // never retains guides, and all real inputs overwrite the scratch.
            if neoblender_ir::envvar::var("CAUSTICS_OVERLAP").as_deref() == Ok("2") {
                let zero = vec![[0.; 3]; w * h];
                // SAFETY: the shared mutex guards all access, each input
                // has exactly the shape specified in the filter key.
                if unsafe { run(&mut d, false, key, &zero, Some(&zero), Some(&zero), None, &Err) }?.is_none() {
                    eprintln!("nb: failed parallel OIDN execution");
                } else {
                    eprintln!(
                        "hb: parallel oidn  {:.2} ms (execute)",
                        start.elapsed().as_secs_f64() * 1e3
                    );
                }
                return Ok(());
            }
            // SAFETY: the device mutex excludes other builders and executions,
            // and a successful plan remains owned by this same device.
            if let Some(plan) = unsafe { Plan::build(d.api, d.dev, key, d.kind, false) } {
                d.plans.push(plan);
                if neoblender_ir::envvar::var_os("DEBUG").is_some() {
                    eprintln!("hb: parallel oidn  {:.2} ms", start.elapsed().as_secs_f64() * 1e3);
                }
            }
            Ok(())
        })
        .ok();
    StillPlan(job)
}

fn retain_guides(key: Key, edit: bool, metal_still: bool) -> bool {
    // At most one snapshot per device. Bound the pair of RGB32F inputs
    // to 24 MiB for edits, 48 MiB for explicitly requested Metal stills.
    key.3 == Guides::Prefilter
        && key.4
        && key.5
        && key.0.checked_mul(key.1).is_some_and(|px| {
            if edit {
                px <= 1_048_576
            } else {
                metal_still && key.2 == 6 && px <= 2_097_152
            }
        })
}

#[test]
fn exact_still_guide_limits() {
    let mut k: Key = (2048, 1024, 6, Guides::Prefilter, true, true, None);
    assert!(retain_guides(k, false, true));
    assert!(!retain_guides(k, false, false));
    assert!(!retain_guides(k, true, true));
    k.0 += 1;
    assert!(!retain_guides(k, false, true));
    k.0 = 1024;
    assert!(retain_guides(k, true, false));
    k.2 = 5;
    assert!(!retain_guides(k, false, true));
    k.2 = 6;
    k.3 = Guides::BalancedPrefilter;
    assert!(!retain_guides(k, false, true));
    k.3 = Guides::Prefilter;
    k.5 = false;
    assert!(!retain_guides(k, false, true));
}

// A stream of changing seeds would copy both large guide buffers on
// every miss. Don't even allocate a snapshot for a changed seed. After
// the stream settles the next frame can prime the cache again.
fn admit_still_seed(previous: &mut Option<u64>, seed: Option<u64>) -> bool {
    let Some(seed) = seed else { return false };
    previous.replace(seed).is_none_or(|old| old == seed)
}

#[test]
fn still_seed_switch_avoids_snapshots_until_input_settles() {
    let mut previous = None;
    assert!(!admit_still_seed(&mut previous, None));
    assert!(admit_still_seed(&mut previous, Some(5)));
    assert!(admit_still_seed(&mut previous, Some(5)));
    for seed in [4, 3, 2, 1, 0, 1 << 32, u64::MAX] {
        assert!(!admit_still_seed(&mut previous, Some(seed)));
    }
    assert!(admit_still_seed(&mut previous, Some(u64::MAX)));
}

#[test]
fn only_metal_execution_errors_can_abort_fallback() {
    fn attempt(
        kind: &str,
        plan: Result<u8, PlanError>,
        on_error: fn(String) -> Result<(), String>,
        retries: &mut usize,
    ) -> Result<u8, String> {
        Ok(checked_plan(kind, plan, &on_error)?.unwrap_or_else(|| {
            *retries += 1;
            7
        }))
    }
    let fault = || PlanError::Device("readback: device lost".into());
    let mut retries = 0;
    let err = attempt("metal", Err(fault()), Err, &mut retries).unwrap_err();
    assert!(err.contains("OIDN Metal") && err.contains("readback: device lost"));
    assert_eq!(attempt("metal", Ok(3), Err, &mut retries), Ok(3));
    assert_eq!(retries, 0);
    assert_eq!(attempt("metal", Err(PlanError::Unavailable), Err, &mut retries), Ok(7));
    assert_eq!(attempt("cpu", Err(fault()), Err, &mut retries), Ok(7));
    assert_eq!(attempt("metal", Err(fault()), |_| Ok(()), &mut retries), Ok(7));
    assert_eq!(retries, 3);
}

// Resolve each attempt before choosing another plan or device. The caller's
// Metal policy applies only once the filter has started transferring data.
fn checked_plan<T, E>(
    kind: &str,
    result: Result<T, PlanError>,
    on_error: &impl Fn(String) -> Result<(), E>,
) -> Result<Option<T>, E> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(PlanError::Device(error)) if kind == "metal" => {
            on_error(format!("OIDN Metal GPU failed, output rejected: {error}"))?;
            Ok(None)
        }
        Err(_) => Ok(None),
    }
}

/// Run `key` on device `d`, building (and caching) its plan if needed.
#[allow(clippy::too_many_arguments)]
unsafe fn run<E>(
    d: &mut Device,
    edit: bool,
    key: Key,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    still_seed: Option<u64>,
    on_error: &impl Fn(String) -> Result<(), E>,
) -> Result<Option<Vec<[f32; 3]>>, E> {
    let opt_in = !edit
        && d.kind == "metal"
        && still_seed.is_some()
        && neoblender_ir::envvar::var("STILL_EXACT_GUIDES").as_deref() == Ok("1");
    let mut retain = retain_guides(key, edit, opt_in);
    if opt_in && retain && !admit_still_seed(&mut d.still_seed, still_seed) {
        retain = false;
        if neoblender_ir::envvar::var_os("OIDN_DEBUG").is_some() {
            eprintln!("oidn[metal]: seed change, no guide snapshot");
        }
    }
    let execution = if meter_cpu_still(d.api, d.kind, key, still_seed.is_some()) {
        Execution::MeterStill
    } else if retain {
        Execution::Retain
    } else {
        Execution::Fresh
    };
    let out = execute_plan(d, edit, key, color, albedo, normal, execution);
    checked_plan(d.kind, out, on_error)
}

fn verify_guides(key: Key, kind: &str, filters: usize, reuse: bool, retain: bool) -> Option<()> {
    if neoblender_ir::envvar::var("OIDN_VERIFY_GUIDES").as_deref() == Ok("1") {
        if !matches!(key, (_, _, 6, Guides::Prefilter, true, true, _))
            || kind != "metal"
            || filters != 3
            || reuse
            || retain
        {
            eprintln!("nb: invalid measured OIDN plan");
            return None;
        }
        eprintln!("nb: OIDN Metal high accurate cleanAux albedo normal fresh");
    }
    Some(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Execution {
    Warm,
    Fresh,
    Retain,
    MeterStill,
    StillView { scale: u32, reverse: bool },
}

unsafe fn execute_plan(
    d: &mut Device,
    edit: bool,
    key: Key,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    execution: Execution,
) -> Result<Vec<[f32; 3]>, PlanError> {
    // OIDN submits its own Metal buffers. Hold an admission through its
    // synchronous execution (or explicit async fence), including readback.
    #[cfg(target_os = "macos")]
    let metal = if d.kind == "cpu" {
        None
    } else {
        Some((
            crate::metal_work::worker().map_err(PlanError::Device)?,
            crate::metal_work::Epoch::current(),
        ))
    };
    // Scope includes filter setup, transfers, both guide prefilters and colour.
    // Count one physical command window for the entire film, across all tiles.
    #[cfg(all(target_os = "macos", feature = "bench-oidn-commands"))]
    let _commands = (d.kind == "metal" && commands::watching()).then(commands::Window::begin);
    let api = d.api;
    let dev = d.dev;
    let dbg = neoblender_ir::envvar::var("OIDN_DEBUG").is_ok();
    let t0 = std::time::Instant::now();
    let meter_still = matches!(execution, Execution::MeterStill | Execution::StillView { .. });
    if matches!(execution, Execution::StillView { .. }) {
        // Leave one metered Metal plan resident when the user changes
        // film or region dimensions. Both orientations share it.
        let mut i = 0;
        while i < d.plans.len() {
            let p = &d.plans[i];
            if p.meter_still && p.key != key {
                d.plans.remove(i).release(api);
            } else {
                i += 1;
            }
        }
    }
    if let Some(i) = d
        .plans
        .iter()
        .position(|p| p.key == key && p.meter_still == meter_still)
    {
        let p = d.plans.remove(i);
        d.plans.push(p);
    } else {
        if d.plans.len() >= MAX_PLANS {
            d.plans.remove(0).release(api);
        }
        d.plans
            .push(Plan::build(api, dev, key, d.kind, meter_still).ok_or(PlanError::Unavailable)?);
        if dbg {
            eprintln!(
                "oidn[{}]: filter commit {:.1}ms",
                d.kind,
                t0.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
    // Even with a matching plan, check both complete inputs every time.
    // The caller can change lighting, geometry, material or seed in place.
    let retain = execution == Execution::Retain;
    let inputs = albedo.zip(normal).filter(|_| retain);
    let (plan, other) = d.plans.split_last_mut().ok_or(PlanError::Unavailable)?;
    if inputs.is_some() {
        for p in other {
            p.guides = None;
        }
    }
    let tiled = plan.tiles.is_some();
    let reuse = inputs.is_some_and(|(a, n)| plan.guides.as_ref().is_some_and(|g| g.matches(a, n, tiled)));
    if dbg && retain {
        eprintln!("oidn[{}]: exact guide reuse={reuse}", d.kind);
    }
    verify_guides(key, d.kind, if reuse { 1 } else { plan.filters.len() }, reuse, retain)
        .ok_or(PlanError::Unavailable)?;
    if !reuse {
        plan.guides = inputs.map(|(a, n)| GuideSnapshot {
            raw: GuideInputs {
                albedo: a.to_vec(),
                normal: n.to_vec(),
            },
            clean: None,
        });
    }
    let out = if tiled {
        tiles::execute(
            api,
            dev,
            plan,
            color,
            albedo.ok_or(PlanError::Unavailable)?,
            normal.ok_or(PlanError::Unavailable)?,
            execution == Execution::Warm,
        )
    } else {
        execute_full(
            api, dev, d.kind, plan, color, albedo, normal, reuse, edit, dbg, execution,
        )
    };
    #[cfg(target_os = "macos")]
    let out = if let Some((mut worker, epoch)) = metal {
        if let Err(PlanError::Device(message)) = &out {
            worker.device_error(message);
        }
        out.and_then(|pixels| {
            // Place the test notification after a real filter has finished
            // but before any cross-reset pixels could escape this plan.
            #[cfg(test)]
            crate::metal_work::oidn_completed();
            epoch.check().map_err(PlanError::Device)?;
            crate::metal_work::checked_rgb(pixels).map_err(PlanError::Device)
        })
    } else {
        out
    };
    // Discard the entire plan, including the guide snapshot, on failure.
    if out.is_err() {
        if let Some(p) = d.plans.pop() {
            p.release(api);
        }
    }
    out
}

// Synchronous calls have an individual completion point. In batch mode
// all filters share one fence and the device must retire them before
// readback or plan eviction.
fn run_filters<T: Copy>(
    filters: &[T],
    mut submit: impl FnMut(T),
    fence: Option<impl FnOnce()>,
    mut check: impl FnMut() -> Result<(), PlanError>,
) -> Result<(), PlanError> {
    for &filter in filters {
        submit(filter);
        if fence.is_none() {
            check()?;
        }
    }
    if let Some(sync) = fence {
        sync();
        check()?;
    }
    Ok(())
}

#[test]
fn synchronous_failure_stops_at_the_first_bad_filter_and_batches_fence_once() {
    use std::cell::RefCell;
    for batch in [false, true] {
        for fail_at in 0..=3 {
            let calls = RefCell::new(vec![]);
            let mut checks = 0;
            let result = run_filters(
                &["albedo", "normal", "color"],
                |filter| calls.borrow_mut().push(filter),
                batch.then_some(|| calls.borrow_mut().push("sync")),
                || {
                    checks += 1;
                    if fail_at == checks {
                        Err(PlanError::Device("test".into()))
                    } else {
                        Ok(())
                    }
                },
            );
            if result.is_ok() {
                calls.borrow_mut().push("read");
            }
            let expected = if batch {
                let mut v = vec!["albedo", "normal", "color", "sync"];
                if fail_at != 1 {
                    v.push("read");
                }
                v
            } else {
                vec!["albedo", "normal", "color", "read"][..if fail_at == 0 { 4 } else { fail_at }].to_vec()
            };
            assert_eq!(calls.into_inner(), expected);
            assert_eq!(
                checks,
                if batch {
                    1
                } else if fail_at == 0 {
                    3
                } else {
                    fail_at
                }
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn execute_full(
    api: &Api,
    dev: Handle,
    kind: &str,
    plan: &Plan,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    reuse: bool,
    edit: bool,
    dbg: bool,
    execution: Execution,
) -> Result<Vec<[f32; 3]>, PlanError> {
    let key = plan.key;
    let t = std::time::Instant::now();
    if plan.meter_still {
        // Use exactly the scale recorded for region edits. The library's
        // own reduction can round differently, enough to change an 8-bit
        // channel. Keep changing exposures out of the plan cache key.
        let scale = match execution {
            Execution::StillView { scale, .. } => f32::from_bits(scale),
            _ => crate::denoiser::oidn_autoexposure(key.0, key.1, color),
        };
        let f = *plan.filters.last().ok_or(PlanError::Unavailable)?;
        (api.oidnSetFilterFloat.ok_or(PlanError::Unavailable)?)(f, c"inputScale".as_ptr(), scale);
        (api.oidnCommitFilter)(f);
        check_device(api, dev)?;
    }
    // Upload the reverse view in bounded slices. At UHD this avoids
    // allocating three more full RGB planes on the host (~285 MiB).
    let mut scratch = Vec::new();
    let mut write = |b: Handle, v: &[[f32; 3]]| {
        let put = |offset, data: &[[f32; 3]]| {
            let (p, len) = as_bytes(data);
            (api.oidnWriteBuffer)(b, offset, len, p);
            check_device(api, dev)
        };
        if matches!(execution, Execution::StillView { reverse: true, .. }) {
            reverse_upload(v, &mut scratch, put)
        } else {
            put(0, v)
        }
    };
    if let Some(bands) = plan.bands {
        // Only CPU BalancedPrefilter plans use bands. These plans never
        // cache relighting guides and always run all three networks.
        let [alb, nrm, rgb] = plan.filters.as_slice() else {
            return Err(PlanError::Unavailable);
        };
        let a = plan.albedo.ok_or(PlanError::Unavailable)?;
        let n = plan.normal.ok_or(PlanError::Unavailable)?;
        let passes = [(*alb, a), (*nrm, n), (*rgb, plan.output)];
        // The device lock covers every synchronous call. Plan owns each
        // buffer, sized by bands.shape(), including the two in-place guides.
        let result = bands.execute(
            (color, plan.color),
            (albedo.ok_or(PlanError::Unavailable)?, a),
            (normal.ok_or(PlanError::Unavailable)?, n),
            write,
            |index, block| {
                let (filter, output) = passes[index];
                (api.oidnExecuteFilter)(filter);
                check_device(api, dev)?;
                (api.oidnReadBuffer)(output, 0, std::mem::size_of_val(block), block.as_mut_ptr().cast());
                check_device(api, dev)
            },
        );
        if dbg {
            eprintln!(
                "oidn[cpu]: bands {:?} execute {:.1}ms",
                bands.shape(),
                t.elapsed().as_secs_f64() * 1000.
            );
        }
        return result;
    }
    write(plan.color, color)?;
    if !reuse {
        if let (Some(b), Some(a)) = (plan.albedo, albedo) {
            write(b, a)?;
        }
        if let (Some(b), Some(nm)) = (plan.normal, normal) {
            write(b, nm)?;
        }
    }
    let first = if reuse { plan.filters.len() - 1 } else { 0 };
    let filters = &plan.filters[first..];
    let queued = api.queued_filters.filter(|_| {
        !edit
            && kind == "metal"
            && key.2 == 6
            && filters.len() > 1
            && crate::renderer_core_enabled()
            && neoblender_ir::envvar::var("CORE_OIDN_BATCH").as_deref() == Ok("1")
    });
    let n = key.0 * key.1;
    let mut out = vec![[0.0f32; 3]; n];
    // SAFETY: prefilters and colour share one ordered OIDN device. The
    // plan owns every input/output buffer. No borrowed host memory is
    // queued, and the fence precedes readback, error checks and eviction.
    let submit = queued.map_or(api.oidnExecuteFilter, |(enqueue, _)| enqueue);
    run_filters(
        filters,
        |f| submit(f),
        queued.map(|(_, sync)| move || sync(dev)),
        || check_device(api, dev),
    )?;
    if dbg && queued.is_some() {
        eprintln!("oidn[metal]: queued {} filters", filters.len());
    }
    (api.oidnReadBuffer)(plan.output, 0, n * 12, out.as_mut_ptr() as *mut c_void);
    check_device(api, dev)?;
    if dbg {
        eprintln!("oidn[{}]: execute {:.1}ms", kind, t.elapsed().as_secs_f64() * 1000.0);
    }
    Ok(out)
}

fn meter_cpu_still(api: &Api, kind: &str, key: Key, still: bool) -> bool {
    kind == "cpu"
        && (still || key.3 == Guides::BalancedPrefilter)
        && key.6.is_none()
        && api.oidnSetFilterFloat.is_some()
}

#[test]
#[ignore = "requires CPU OIDN 2 with inputScale support"]
fn cpu_still_metering_matches_fixed_region_scale_after_exposure_changes() {
    let mut d = device().expect("OIDN").lock().unwrap();
    assert_eq!(d.kind, "cpu");
    let (w, h) = (96, 80);
    for (quality, guides) in [
        (4, Guides::Noisy),
        (6, Guides::Prefilter),
        (6, Guides::BalancedPrefilter),
    ] {
        let mut key = (w, h, quality, guides, true, true, None);
        assert!(meter_cpu_still(d.api, d.kind, key, true));
        let a = vec![[0.5; 3]; w * h];
        let n = vec![[0., 0., 1.]; w * h];
        for exposure in [0.125, 16., 0.125] {
            let color: Vec<_> = (0..w * h).map(|i| [exposure * (i % 11) as f32; 3]).collect();
            let mut render = |k, seed| unsafe {
                run(&mut d, false, k, &color, Some(&a), Some(&n), seed, &Err::<(), String>)
                    .unwrap()
                    .expect("CPU still plan")
            };
            key.6 = None;
            let full = render(key, Some(0));
            key.6 = Some(crate::denoiser::oidn_autoexposure(w, h, &color).to_bits());
            let region = render(key, Some(0));
            assert!(full == region, "changed exposure was not applied to a reused plan");
            if guides == Guides::Noisy {
                key.6 = None;
                let _ = render(key, None);
                assert!(d.plans.iter().any(|p| p.key == key && !p.meter_still));
            }
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
#[test]
#[ignore = "requires an idle Metal GPU with OIDN"]
fn exact_still_metal_prefilters_match_fresh_filters_after_edits() {
    let mut dev = gpu_device().unwrap().lock().unwrap();
    let k: Key = (96, 64, 6, Guides::Prefilter, true, true, None);
    let mut color = vec![[0.4, 0.3, 0.2]; k.0 * k.1];
    let mut a = vec![[0.3, 0.6, 0.9]; color.len()];
    let mut n = vec![[0., 0., 1.]; color.len()];
    let mut last = None;
    for step in 0..6 {
        match step {
            1 => color.fill([1., 0.5, 0.25]),
            2 => a[17] = [1., 0., 0.],
            3 => a[17] = a[0],
            4 => n[17] = [0., 1., 0.],
            5 => n[17] = n[0],
            _ => (),
        }
        let matches = dev
            .plans
            .iter()
            .find(|p| p.key == k)
            .and_then(|p| p.guides.as_ref())
            .is_some_and(|inputs| inputs.matches(&a, &n, false));
        assert_eq!(matches, step == 1);
        let mut render = |retain| unsafe {
            let execution = if retain { Execution::Retain } else { Execution::Fresh };
            execute_plan(&mut dev, false, k, &color, Some(&a), Some(&n), execution).unwrap()
        };
        let got = render(true);
        assert_eq!(got, render(false));
        assert_eq!(got, render(true));
        if step == 1 {
            assert_ne!(last.as_ref(), Some(&got));
        }
        last = Some(got);
    }
}

/// Denoise `color` (linear HDR) with optional albedo/normal guides. Returns `None` if OIDN is missing
/// or reports an error, so callers can fall back.
pub fn denoise(
    w: usize,
    h: usize,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    spp: u32,
) -> Option<Vec<[f32; 3]>> {
    denoise_on(w, h, color, albedo, normal, spp, true).map(|(v, _)| v)
}

/// [`denoise`], also returning the OIDN device that ran it ("cpu" / "metal"). `gpu_ok = false` keeps
/// this call on the primary device even when the GPU assist is enabled.
pub fn denoise_on(
    w: usize,
    h: usize,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    spp: u32,
    gpu_ok: bool,
) -> Option<(Vec<[f32; 3]>, &'static str)> {
    denoise_on_profile(w, h, color, albedo, normal, spp, gpu_ok, false)
}

/// Prefilter both fresh camera guides before the high-quality colour pass.
#[cfg(feature = "huge-scenes")]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn denoise_camera_film(
    w: usize,
    h: usize,
    color: &[[f32; 3]],
    albedo: &[[f32; 3]],
    normal: &[[f32; 3]],
) -> Option<(Vec<[f32; 3]>, &'static str)> {
    let n = w.checked_mul(h)?;
    if n == 0 || color.len() != n || albedo.len() != n || normal.len() != n {
        return None;
    }
    let mut d = device()?.lock().ok()?;
    let key = (w, h, 6, Guides::Prefilter, true, true, None);
    let rgb = unsafe {
        run(
            &mut d,
            false,
            key,
            color,
            Some(albedo),
            Some(normal),
            None,
            &warn_filter_error,
        )
    }
    .ok()??;
    Some((rgb, d.kind))
}

fn warn_filter_error(error: String) -> Result<(), std::convert::Infallible> {
    eprintln!("nb: {error}");
    Ok(())
}

fn reverse_upload<E>(
    pixels: &[[f32; 3]],
    scratch: &mut Vec<[f32; 3]>,
    mut write: impl FnMut(usize, &[[f32; 3]]) -> Result<(), E>,
) -> Result<(), E> {
    let mut offset = 0;
    for block in pixels.rchunks(1 << 18) {
        scratch.clear();
        scratch.extend(block.iter().rev().copied());
        write(offset, scratch)?;
        offset += std::mem::size_of_val(block);
    }
    Ok(())
}

#[test]
fn reverse_upload_rotates_across_partial_blocks_and_preserves_normal_basis() {
    let input: Vec<_> = (0..(1 << 18) + 7).map(|i| [i as f32, -1., 0.5]).collect();
    let mut output = Vec::new();
    let mut scratch = Vec::new();
    reverse_upload(&input, &mut scratch, |offset, block| {
        assert_eq!(offset, output.len() * 12);
        assert!(block.len() <= 1 << 18);
        output.extend_from_slice(block);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert!(output.iter().eq(input.iter().rev()));
}

fn average_rotated(pixels: &mut [[f32; 3]], rotated: &[[f32; 3]]) {
    debug_assert_eq!(pixels.len(), rotated.len());
    for (p, q) in pixels.iter_mut().zip(rotated.iter().rev()) {
        for c in 0..3 {
            p[c] = 0.5 * (p[c] + q[c]);
        }
    }
}

#[test]
fn rotated_still_keeps_hdr_and_odd_center() {
    let mut pixels = [[1., 0., 0.], [2., 4., 8.], [8., 3., 7.]];
    average_rotated(&mut pixels, &[[4., 3., 1.], [2., 2., 4.], [0., 2., 0.]]);
    assert_eq!(pixels, [[0.5, 1., 0.], [2., 3., 6.], [6., 3., 4.]]);
}

/// Select the high-quality clean-guide network for difficult specular stills, without changing process environment.
#[allow(clippy::too_many_arguments)]
pub fn denoise_on_profile(
    w: usize,
    h: usize,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    spp: u32,
    gpu_ok: bool,
    quality: bool,
) -> Option<(Vec<[f32; 3]>, &'static str)> {
    use crate::pathtracer::OidnDevice;
    let policy = if gpu_ok {
        OidnDevice::Assist
    } else {
        OidnDevice::Primary
    };
    denoise_scaled(
        w,
        h,
        color,
        albedo,
        normal,
        spp,
        policy,
        quality,
        None,
        None,
        warn_filter_error,
    )
    .ok()
    .flatten()
}

/// [`denoise_on_profile`] with a fixed input scale (OIDN `inputScale`) instead of OIDN's autoexposure when
/// `input_scale` is set: a region of a frame must be denoised with the frame's scale (`crate::region`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn denoise_scaled<E>(
    w: usize,
    h: usize,
    color: &[[f32; 3]],
    albedo: Option<&[[f32; 3]]>,
    normal: Option<&[[f32; 3]]>,
    spp: u32,
    policy: crate::pathtracer::OidnDevice,
    quality: bool,
    input_scale: Option<f32>,
    still_seed: Option<u64>,
    on_error: impl Fn(String) -> Result<(), E>,
) -> Result<Option<(Vec<[f32; 3]>, &'static str)>, E> {
    let n = w * h;
    if color.len() != n || n == 0 {
        return Ok(None);
    }
    let albedo = albedo.filter(|a| a.len() == n);
    let normal = if albedo.is_some() {
        normal.filter(|a| a.len() == n)
    } else {
        None
    };
    let accurate = quality
        || neoblender_ir::envvar::var("OIDN_PREFILTER")
            .map(|m| m.eq_ignore_ascii_case("accurate"))
            .unwrap_or(false);
    let key: Key = (
        w,
        h,
        if quality { 6 } else { quality_for(spp) },
        if accurate { Guides::Prefilter } else { Guides::Noisy },
        albedo.is_some(),
        normal.is_some(),
        input_scale.map(f32::to_bits),
    );
    let Some(primary) = device() else { return Ok(None) };

    use crate::pathtracer::OidnDevice;
    // Interactive sessions reuse a fixed-size image. Compile its quality
    // filter once, without changing the device of any other request.
    if matches!(
        policy,
        OidnDevice::Edit
            | OidnDevice::PreferMetal
            | OidnDevice::PreferMetalMovie
            | OidnDevice::PreferMetalCleanGuides
            | OidnDevice::PreferMetalPlane
            | OidnDevice::PreferMetalBalancedGuides
            | OidnDevice::PreferMetalSymmetric
            | OidnDevice::PreferMetalPacked
            | OidnDevice::PreferMetalAlbedo
    ) && neoblender_ir::envvar::var_os("OIDN_DEVICE").is_none()
    {
        if let Some(gd) = gpu_device() {
            if let Ok(mut g) = gd.lock() {
                let mut gpu_key = key;
                // One resident colour pass with the balanced network.
                // Use the noisy-guide contract. Animated observations
                // never borrow a previous frame's guide prefilters.
                if policy == OidnDevice::PreferMetalMovie {
                    gpu_key.2 = 5;
                    gpu_key.3 = if w.saturating_mul(h) > 2_097_152 {
                        Guides::MovieUhd
                    } else {
                        Guides::Noisy
                    };
                }
                if quality && albedo.is_some() && normal.is_some() {
                    gpu_key.3 = match policy {
                        OidnDevice::PreferMetalCleanGuides | OidnDevice::PreferMetalPlane => Guides::Clean,
                        // Only stills pass a seed, including region edits.
                        OidnDevice::PreferMetalSymmetric if still_seed.is_none() => Guides::MovieSymmetric,
                        OidnDevice::PreferMetalBalancedGuides | OidnDevice::PreferMetalSymmetric => {
                            Guides::BalancedPrefilter
                        }
                        _ => key.3,
                    };
                }
                if quality && policy == OidnDevice::PreferMetalPacked {
                    if let Some(plan) =
                        full_joint(gpu_key, policy, neoblender_ir::envvar::var("CORE_NET").ok().as_deref())
                    {
                        let Some((a, n)) = albedo.zip(normal) else {
                            return Ok(None);
                        };
                        let mut alb = a.to_vec();
                        let mut nrm = n.to_vec();
                        still_band::joint(w, &mut alb, &mut nrm, 16.);
                        // Do not silently benchmark a second filter on failure.
                        let out = unsafe { run(&mut g, false, plan, color, Some(&alb), Some(&nrm), None, &on_error) }?;
                        return Ok(out.map(|out| (out, "oidn-full-joint-metal")));
                    }
                }
                if quality
                    && matches!(
                        policy,
                        OidnDevice::PreferMetalPlane
                            | OidnDevice::PreferMetalBalancedGuides
                            | OidnDevice::PreferMetalPacked
                            | OidnDevice::PreferMetalAlbedo
                    )
                {
                    let step = neoblender_ir::envvar::var("CORE_ROI").ok().and_then(|s| s.parse().ok());
                    if let (Some(step), Some(a), Some(n)) = (step, albedo, normal) {
                        let separate = matches!(policy, OidnDevice::PreferMetalPacked)
                            && neoblender_ir::envvar::var("CORE_ISLANDS").as_deref() == Ok("1");
                        if let Some(band) = still_band::Layout::detect(w, h, step, color, a, n, separate) {
                            // Autoexposure must be measured on the original
                            // frame. Scale before packing so a changing exposure
                            // never forces recompilation of the network.
                            let scale = input_scale.unwrap_or_else(|| crate::denoiser::oidn_autoexposure(w, h, color));
                            if g.api.oidnSetFilterFloat.is_some() && scale.is_finite() && (1e-6..=1e6).contains(&scale)
                            {
                                let (region, backend) = packed_plan(
                                    gpu_key,
                                    band.packed_width(),
                                    policy,
                                    neoblender_ir::envvar::var("CORE_GLASS_AUX").ok().as_deref(),
                                    neoblender_ir::envvar::var("CORE_NET").ok().as_deref(),
                                );
                                if neoblender_ir::envvar::var_os("DEBUG").is_some() {
                                    eprintln!(
                                        "nb: oidn region {band:?} network {}x{h} prefilter albedo={} normal={}",
                                        region.0,
                                        region.3.prefilter(false),
                                        region.3.prefilter(true)
                                    );
                                }
                                let rgb = band.pack(color, scale);
                                let mut alb = band.pack(a, 1.);
                                let mut nrm = band.pack(n, 1.);
                                if region.3 == Guides::Joint {
                                    still_band::joint(region.0, &mut alb, &mut nrm, 16.);
                                }
                                if let Some(filtered) = unsafe {
                                    run(&mut g, false, region, &rgb, Some(&alb), Some(&nrm), None, &on_error)
                                }? {
                                    if region.3 == Guides::Joint
                                        && neoblender_ir::envvar::var("CORE_TANGENT").as_deref() == Ok("1")
                                    {
                                        if neoblender_ir::envvar::var_os("DEBUG").is_some() {
                                            eprintln!("nb: tangent resolve within native band");
                                        }
                                        return Ok(Some((band.expand_guided(&filtered, scale, Some((a, n))), backend)));
                                    }
                                    return Ok(Some((band.expand_guided(&filtered, scale, None), backend)));
                                }
                                eprintln!("nb: region denoise failed, retrying full image");
                            }
                        }
                    }
                }
                if policy == OidnDevice::PreferMetalSymmetric
                    && matches!(gpu_key.3, Guides::BalancedPrefilter | Guides::MovieSymmetric)
                {
                    // Keep the frame meter fixed across crops and both
                    // orientations. The second network sees shadows one
                    // stop brighter. inputScale changes its noise model,
                    // not the units of the linear HDR output.
                    let scale = input_scale.unwrap_or_else(|| crate::denoiser::oidn_autoexposure(w, h, color));
                    gpu_key.6 = None;
                    let mut view = |reverse: bool| {
                        let exposure = if reverse { scale * 2.0 } else { scale };
                        let execution = Execution::StillView {
                            scale: exposure.to_bits(),
                            reverse,
                        };
                        let result = unsafe { execute_plan(&mut g, false, gpu_key, color, albedo, normal, execution) };
                        checked_plan(g.kind, result, &on_error)
                    };
                    if let Some(mut out) = view(false)? {
                        if let Some(second) = view(true)? {
                            average_rotated(&mut out, &second);
                            return Ok(Some((out, "metal")));
                        }
                    }
                } else if let Some(out) = unsafe {
                    run(
                        &mut g,
                        policy == OidnDevice::Edit,
                        gpu_key,
                        color,
                        albedo,
                        normal,
                        still_seed,
                        &on_error,
                    )
                }? {
                    return Ok(Some((out, "metal")));
                }
            }
        }
    } else if matches!(policy, OidnDevice::Assist | OidnDevice::StillCpu)
        && GPU_ASSIST.load(Ordering::Relaxed)
        && primary.lock().map(|d| d.kind == "cpu").unwrap_or(false)
    {
        if let Some(gd) = gpu_device() {
            // Busy = a background build is running: do not wait for it.
            if let Ok(mut g) = gd.try_lock() {
                if g.plans.iter().any(|p| p.key == key) {
                    if let Some(out) = unsafe { run(&mut g, false, key, color, albedo, normal, still_seed, &on_error) }?
                    {
                        return Ok(Some((out, "metal")));
                    }
                } else {
                    drop(g);
                    spawn_gpu_build(key);
                }
            }
        }
    }
    let Ok(mut d) = primary.lock() else { return Ok(None) };
    let kind = d.kind;
    if policy == OidnDevice::StillCpu && kind == "cpu" && key.2 == 4 && key.4 && key.5 {
        // Clean both guide planes at balanced quality, then reconstruct
        // colour at high quality. Reuse the existing per-plan cache key.
        // A failed plan must leave the ordinary OIDN path available.
        let mut still = key;
        still.2 = 6;
        still.3 = Guides::BalancedPrefilter;
        if let Some(out) = unsafe { run(&mut d, false, still, color, albedo, normal, still_seed, &on_error) }? {
            return Ok(Some((out, "oidn-still")));
        }
    }
    if policy == OidnDevice::BalancedCpu && kind == "cpu" && key.2 == 4 {
        // Keep the noisy auxiliary textures. Only the colour network changes.
        // Older OIDN builds may lack this plan. Retry the ordinary network
        // under its own cache key before falling back to a different filter.
        let mut movie = key;
        movie.2 = 5;
        if let Some(out) = unsafe { run(&mut d, false, movie, color, albedo, normal, still_seed, &on_error) }? {
            return Ok(Some((out, "oidn-balanced")));
        }
    }
    let out = unsafe { run(&mut d, false, key, color, albedo, normal, still_seed, &on_error) }?;
    Ok(out.map(|v| (v, kind)))
}
