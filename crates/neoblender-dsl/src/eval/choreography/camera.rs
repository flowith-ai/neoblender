use super::{key, path::Rail, AnimChannel, EvalArgs, SceneSession, Start, Value, Vec3};
use neoblender_ir::{Easing, EvaluatedFrame, Quat};
use neoblender_kernel::{camera_at, FrameSampler};

fn point(v: &Value, pose: &EvaluatedFrame) -> Result<Vec3, String> {
    if let Value::ObjectRef(id) | Value::String(id) = v {
        if let Some(bounds) = pose.object_aabb.get(id) {
            return Ok(bounds.center());
        }
        return pose
            .object_world
            .get(id)
            .map(|m| m.transform_point(Vec3::ZERO))
            .ok_or_else(|| format!("unknown subject '{id}'"));
    }
    v.as_vec3("subject").map(Vec3::from_array)
}

fn turn(a: Vec3, b: Vec3) -> f64 {
    let flat = |v: Vec3| Vec3::new(v.x, v.y, 0.).normalized();
    let (incoming, outgoing) = (flat(a), flat(b));
    incoming.cross(outgoing).z
}

impl SceneSession {
    pub(super) fn camera_move(&mut self, name: &str, a: EvalArgs, start: f64, end: f64) -> Result<(), String> {
        let id = a.pos[0].as_str("camera")?;
        let index = self
            .scene
            .cameras
            .iter()
            .position(|c| c.id == id)
            .ok_or_else(|| format!("{name}: create cam(\"{id}\",...) first"))?;
        let camera = &self.scene.cameras[index];
        let steps = ((end - start) * 2.).ceil() as usize;
        if steps > 16384 {
            return Err(format!("{name}: limit each leg to 8192 frames"));
        }
        let dt = (end - start) / steps as f64;
        let follow = name == "follow_cam";
        let rail = if name == "rail_cam" { Some(Rail::new(&a)?) } else { None };
        let ease = a.timing(if rail.is_some() { "linear" } else { "smooth" })?;
        let lag = a.f64_or(99, "lag", 2.)?;
        let factor = a.f64_or(99, "factor", 0.5)?;
        let bank = a.f64_or(99, "bank", if rail.is_some() { 12. } else { 0. })?;
        let [roll0, roll1] =
            a.kw.get("roll")
                .map(|v| v.as_vec2("roll"))
                .transpose()?
                .unwrap_or([0.; 2]);
        if lag < 0. || factor <= 0. || bank.abs() > 90. {
            return Err(format!(
                "{name}: lag must be nonnegative, factor positive and bank within +/-90 degrees"
            ));
        }
        let mut sampler = FrameSampler::new(&self.scene);
        let mut eyes = Vec::new();
        let mut aims = Vec::new();
        let mut ups = Vec::new();
        let mut focus = Vec::new();
        let mut lenses = Vec::new();
        let mut smoothed: Option<Vec3> = None;
        let mut offset = None;
        let arg = |key: &str| a.kw.get(key).ok_or_else(|| format!("{name}: missing {key}"));
        let mut previous_up = Vec3::from_array(camera.up).normalized();
        for i in 0..=steps {
            let frame = if i == steps { end } else { start + i as f64 * dt };
            let t = ease.eval(i as f64 / steps as f64);
            let pose = sampler.sample(frame);
            let (eye, aim, lean) = if follow {
                let p = point(arg("target")?, pose)?;
                let off = if let Some(o) = offset {
                    o
                } else {
                    let initial = camera_at(&self.scene, pose, Some(&id)).unwrap();
                    let o = a.point("offset", Vec3::from_array(initial.position) - p)?;
                    offset = Some(o);
                    o
                };
                // Exact step of a first-order low-pass filter. Lag is in frames.
                let target = match smoothed {
                    Some(last) if lag > 0. => last.lerp(p, 1. - (-dt / lag).exp()),
                    _ => p,
                };
                smoothed = Some(target);
                (target + off, target, 0.)
            } else if let Some(path) = &rail {
                let eye = path.at(t);
                let aim = match a.kw.get("target") {
                    Some(v) => point(v, pose)?,
                    None => eye + (path.at(t + 0.01) - path.at(t - 0.01)).normalized(),
                };
                let lean = turn(eye - path.at(t - 0.06), path.at(t + 0.06) - eye);
                (eye, aim, lean)
            } else {
                let cam = camera_at(&self.scene, pose, Some(&id)).unwrap();
                let eye = Vec3::from_array(cam.position);
                let aim = Vec3::from_array(cam.target);
                if name == "rack_focus" {
                    // The focal plane is perpendicular to the view axis, even
                    // for off-centre subjects on a moving camera.
                    let from = point(arg("from")?, pose)?;
                    let to = point(arg("to")?, pose)?;
                    let depth = (from.lerp(to, t) - eye).dot((aim - eye).normalized());
                    if depth <= 0. || !(depth as f32).is_normal() {
                        return Err(format!("rack_focus: subject behind camera at frame {frame}"));
                    }
                    focus.push(key(frame, Vec3::new(depth, depth, depth)));
                    continue;
                }
                let scale = 1. + (factor - 1.) * t;
                let lens = cam.lens_mm * scale;
                if !(lens > 0. && (lens as f32).is_normal()) {
                    return Err("dolly_zoom: invalid focal length".into());
                }
                lenses.push(key(frame, Vec3::new(lens, lens, lens)));
                (aim + (eye - aim) * scale, aim, 0.)
            };
            if (aim - eye).length() < 1e-9 {
                return Err(format!("{name}: eye coincides with target at {frame}"));
            }
            eyes.push(key(frame, eye));
            aims.push(key(frame, aim));
            if rail.is_some() || a.kw.contains_key("roll") || a.kw.contains_key("bank") {
                let fwd = (aim - eye).normalized();
                let mut up = Vec3::from_array(camera.up);
                if up.cross(fwd).length() < 1e-5 {
                    up = previous_up;
                }
                if up.cross(fwd).length() < 1e-5 {
                    up = if fwd.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
                }
                let mut upright = fwd.cross(up.cross(fwd)).normalized();
                if upright.dot(previous_up) < 0. {
                    upright = -upright;
                }
                previous_up = upright;
                let roll = roll0 + (roll1 - roll0) * t + bank * lean;
                ups.push(key(
                    frame,
                    Quat::from_axis_angle(fwd, roll.to_radians()).rotate_vec3(upright),
                ));
            }
        }
        if follow && bank != 0. {
            let p = |i: usize| Vec3::from_array(eyes[i].value);
            let window = steps.div_ceil(16);
            for (i, k) in ups.iter_mut().enumerate() {
                let bend = turn(p(i) - p(i.saturating_sub(window)), p((i + window).min(steps)) - p(i));
                let fwd = Vec3::from_array(aims[i].value) - p(i);
                k.value = Quat::from_axis_angle(fwd, (bend * bank).to_radians())
                    .rotate_vec3(Vec3::from_array(k.value))
                    .to_array();
            }
        }
        if !focus.is_empty() {
            if a.kw.contains_key("fstop") {
                let fstop = a.f64_or(99, "fstop", 2.8)?;
                if fstop < 0.1 || !(fstop as f32).is_normal() {
                    return Err("rack_focus: fstop must be at least 0.1".into());
                }
                self.push_track(
                    &id,
                    AnimChannel::CameraFstop,
                    start,
                    [fstop; 3],
                    end,
                    [fstop; 3],
                    Easing::Linear,
                    Start::Explicit,
                );
            } else if camera.dof_fstop.is_none()
                && !self
                    .scene
                    .animations
                    .iter()
                    .any(|track| track.target_id == id && track.channel == AnimChannel::CameraFstop)
            {
                self.scene.cameras[index].dof_fstop = Some(2.8);
            }
            self.put_keys(&id, AnimChannel::CameraFocus, focus, Start::Explicit);
            return Ok(());
        }
        if !ups.is_empty() {
            let old = &mut self.scene.cameras[index].up_keys;
            let lo = old.partition_point(|k| k.frame < start);
            let hi = old.partition_point(|k| k.frame <= end);
            old.splice(lo..hi, ups);
        }
        self.put_keys(&id, AnimChannel::CameraPos, eyes, Start::Explicit);
        self.put_keys(&id, AnimChannel::CameraTarget, aims, Start::Explicit);
        self.put_keys(&id, AnimChannel::CameraLens, lenses, Start::Explicit);
        Ok(())
    }
}
