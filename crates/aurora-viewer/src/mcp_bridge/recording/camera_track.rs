//! Bounded secondary-view camera tracks on the recording's monotonic clock.
use super::*;
use base64::Engine as _;
use folderstorm_mcp_bridge::recording::{
    CameraConfig, CameraDiagnostic, CameraFrame, CameraMode, CameraPass, CameraPose, CameraTargetLoss,
};
use glam::{Quat, Vec3};
use std::sync::atomic::{AtomicU64, Ordering};

pub const TAG_BIT: u64 = 1 << 62;
const DIAGNOSTIC_BIT: u64 = 1 << 61;
static NEXT_TAG: AtomicU64 = AtomicU64::new(1);
const ENCODE_LIMIT: usize = 128 * 1024;
const TIMEOUT_US: u64 = 5_000_000;

pub struct Capture {
    pub tag: u64,
    pub pose: CameraPose,
    pub size: [u32; 2],
    pub diagnostic_tag: Option<u64>,
}

#[derive(Debug, PartialEq)]
struct ResolvedPose {
    pose: CameraPose,
    held_from_us: Option<u64>,
}

impl From<CameraPose> for ResolvedPose {
    fn from(pose: CameraPose) -> Self {
        Self { pose, held_from_us: None }
    }
}

type ImagePixels = (u32, u32, Vec<u8>);
type EncodedImage = Result<([u32; 2], Option<String>, Vec<CameraDiagnostic>), &'static str>;

struct PendingFrame {
    tag: u64,
    frame: CameraFrame,
    jpeg_quality: u8,
    passes: Vec<CameraPass>,
    object_ids: Vec<String>,
    records: Vec<(u32, u8)>,
    aspect: f32,
    rgba: Option<ImagePixels>,
    raw: Option<ImagePixels>,
    encoding: Option<mpsc::Receiver<EncodedImage>>,
}

#[derive(Default)]
pub(super) struct Track {
    next_us: u64,
    attempted: u64,
    missed: u64,
    queue_drops: u64,
    busy_drops: u64,
    fixed_regions: [Option<u64>; recording::MAX_CAMERA_VIEWS],
    last_resolved: [Option<(u64, CameraPose)>; recording::MAX_CAMERA_VIEWS],
    smoothed: [Option<(u64, CameraPose)>; recording::MAX_CAMERA_VIEWS],
    frames: Vec<CameraFrame>,
    frame_ordinals: Vec<u64>,
    accepted_frames: u64,
    accepted_images: u64,
    accepted_per_view: [u64; recording::MAX_CAMERA_VIEWS],
    pending: Option<PendingFrame>,
}

fn allowed(world: &World) -> bool {
    !world.teleporting
        && world.main_region.is_some()
        && !world.rlva.second_camera_blocked()
        && !world.rlva.has("showloc")
        && !world.rlva.has("shownames")
        && !world.rlva.has("shownametags")
}

pub(super) fn target_access(objects: &mut Objects, world: &World, mode: &CameraMode, now: Instant) -> Result<(), ToolError> {
    if !allowed(world) {
        return Err(err(ErrorCode::PermissionDenied, "camera capture is restricted"));
    }
    if let Some(id) = mode.avatar_id() {
        let id = Uuid::parse_str(id).map_err(|_| invalid("avatar target must be a UUID"))?;
        if id != world.agent_id {
            if !super::super::distribution::resident_visible(world, id) || world.is_local_copy(&id) {
                return Err(err(ErrorCode::PermissionDenied, "avatar target is restricted"));
            }
            let loaded = world
                .objects
                .index_of_uuid(&id)
                .and_then(|idx| world.objects.get(idx))
                .is_some_and(|avatar| avatar.is_avatar() && Some(avatar.key.region) == world.main_region && avatar.full_update_serial > 0);
            if !loaded {
                return Err(err(ErrorCode::NotFound, "avatar target is not loaded in this region"));
            }
            if avatar_pose(world, id, world.main_region.unwrap_or_default())
                .is_some_and(|(position, _, _)| position.distance(world.agent.position) > 64.0)
            {
                return Err(err(ErrorCode::NotAllowed, "avatar target is out of capture reach"));
            }
        }
    }
    if let Some(object_id) = mode.target_id() {
        let track = folderstorm_mcp_bridge::recording::TrackConfig {
            track_id: "camera".into(),
            object_id: object_id.to_owned(),
            fields: vec!["transform.position".into()],
            faces: vec![],
            probes: vec![],
            cadence: Cadence::Hz { hz: 1 },
        };
        super::query::authorize(objects, world, &track, now)?;
    }
    Ok(())
}

pub(super) fn config_access(objects: &mut Objects, world: &World, config: &CameraConfig, now: Instant) -> Result<(), ToolError> {
    target_access(objects, world, &config.view, now)?;
    if let Some(view) = &config.secondary_view {
        target_access(objects, world, view, now)?;
    }
    selected_access(objects, world, config, now)?;
    Ok(())
}

fn selected_access(objects: &mut Objects, world: &World, config: &CameraConfig, now: Instant) -> Result<(), ToolError> {
    for id in &config.object_ids {
        let track = recording::TrackConfig {
            track_id: "camera-id".into(),
            object_id: id.clone(),
            fields: vec!["transform.position".into()],
            faces: vec![],
            probes: vec![],
            cadence: recording::Cadence::Hz { hz: 1 },
        };
        super::query::authorize(objects, world, &track, now)?;
    }
    Ok(())
}

fn target_pose(world: &World, object_id: &str, region: u64) -> Option<(Vec3, Quat, String, u64)> {
    let id = Uuid::parse_str(object_id).ok()?;
    let idx = world.objects.index_of_uuid(&id)?;
    let object = world.objects.get(idx)?;
    if object.key.region != region {
        return None;
    }
    let (position, rotation) = crate::build::replace::region_transform(world, idx)?;
    rotation
        .is_normalized()
        .then_some((position, rotation, id.to_string(), object.full_update_serial))
}

fn avatar_pose(world: &World, id: Uuid, region: u64) -> Option<(Vec3, Quat, Option<u64>)> {
    if id == world.agent_id {
        let position = world.agent.position;
        let rotation = world.agent.body_rotation();
        return (position.is_finite() && rotation.is_normalized()).then_some((position, rotation, None));
    }
    let object = world.objects.index_of_uuid(&id).and_then(|idx| world.objects.get(idx))?;
    if !object.is_avatar() || object.key.region != region || object.full_update_serial == 0 {
        return None;
    }
    let position = crate::world::radar::native_position(world, object)?;
    let rotation = if object.parent_id == 0 {
        object.rotation
    } else {
        let parent = world.objects.parent_of(object)?;
        crate::build::replace::region_transform(world, parent)?.1 * object.rotation
    };
    (position.is_finite() && rotation.is_normalized()).then_some((position, rotation, Some(object.full_update_serial)))
}

fn resolve(world: &World, config: &CameraConfig, elapsed_us: u64, view_index: u8) -> Option<CameraPose> {
    let region = world.main_region?;
    let orientation = |value: &[f32; 4]| Quat::from_array(*value).normalize();
    let positioned = |eye: Vec3, rotation: Quat| (eye, eye + rotation * Vec3::X, rotation * Vec3::Z, None, None);
    let mode = config.view_at(view_index)?;
    let (eye, focus, up, target, serial) = match mode {
        CameraMode::Fixed { position, focus } => (Vec3::from_array(*position), Vec3::from_array(*focus), Vec3::Z, None, None),
        CameraMode::FixedGlobal { position, focus } => {
            let origin = [(region >> 32) as f64, (region & 0xffff_ffff) as f64, 0.0];
            let region_point = |point: &[f64; 3]| Vec3::new((point[0] - origin[0]) as f32, (point[1] - origin[1]) as f32, point[2] as f32);
            (region_point(position), region_point(focus), Vec3::Z, None, None)
        }
        CameraMode::FixedPose { position, rotation } => positioned(Vec3::from_array(*position), orientation(rotation)),
        CameraMode::Tracked {
            object_id,
            camera_offset,
            focus_offset,
            inherit_rotation,
            horizon_lock,
        } => {
            let (position, rotation, id, serial) = target_pose(world, object_id, region)?;
            let frame = if *inherit_rotation { rotation } else { Quat::IDENTITY };
            let up = if *horizon_lock { Vec3::Z } else { frame * Vec3::Z };
            (
                position + frame * Vec3::from_array(*camera_offset),
                position + frame * Vec3::from_array(*focus_offset),
                up,
                Some(id),
                Some(serial),
            )
        }
        CameraMode::AvatarTracked {
            avatar_id,
            camera_offset,
            focus_offset,
            inherit_rotation,
            horizon_lock,
        } => {
            let (position, rotation, serial) = avatar_pose(world, Uuid::parse_str(avatar_id).ok()?, region)?;
            let frame = if *inherit_rotation { rotation } else { Quat::IDENTITY };
            let up = if *horizon_lock { Vec3::Z } else { frame * Vec3::Z };
            (
                position + frame * Vec3::from_array(*camera_offset),
                position + frame * Vec3::from_array(*focus_offset),
                up,
                None,
                serial,
            )
        }
        CameraMode::Mounted {
            object_id,
            camera_offset,
            rotation_offset,
            inherit_rotation,
            horizon_lock,
        } => {
            let (position, rotation, id, serial) = target_pose(world, object_id, region)?;
            let frame = if *inherit_rotation { rotation } else { Quat::IDENTITY };
            let eye = position + frame * Vec3::from_array(*camera_offset);
            let rotation = frame * orientation(rotation_offset);
            let up = if *horizon_lock { Vec3::Z } else { rotation * Vec3::Z };
            (eye, eye + rotation * Vec3::X, up, Some(id), Some(serial))
        }
        CameraMode::Orbit {
            object_id,
            radius,
            height,
            period_ms,
            initial_angle_degrees,
            focus_offset,
        } => {
            let (position, _, id, serial) = target_pose(world, object_id, region)?;
            let period_us = period_ms.saturating_mul(1000).max(1);
            let angle = initial_angle_degrees.to_radians() + std::f32::consts::TAU * (elapsed_us % period_us) as f32 / period_us as f32;
            let eye = position + Vec3::new(radius * angle.cos(), radius * angle.sin(), *height);
            (eye, position + Vec3::from_array(*focus_offset), Vec3::Z, Some(id), Some(serial))
        }
        CameraMode::Keyframed { keyframes } => {
            let at = elapsed_us as f64 / 1000.0;
            let next = keyframes.partition_point(|key| key.at_ms as f64 <= at);
            let before = keyframes.get(next.saturating_sub(1))?;
            let after = keyframes.get(next).unwrap_or(before);
            let alpha = if after.at_ms == before.at_ms {
                0.0
            } else {
                ((at - before.at_ms as f64) / (after.at_ms - before.at_ms) as f64).clamp(0.0, 1.0) as f32
            };
            positioned(
                Vec3::from_array(before.position).lerp(Vec3::from_array(after.position), alpha),
                orientation(&before.rotation).slerp(orientation(&after.rotation), alpha),
            )
        }
    };
    let forward = (focus - eye).try_normalize()?;
    if !eye.is_finite()
        || !focus.is_finite()
        || eye.distance(world.agent.position) > 64.0
        || focus.distance(world.agent.position) > 64.0
        || forward.cross(up).length_squared() < 1e-4
    {
        return None;
    }
    Some(CameraPose {
        region_handle: region,
        position: eye.to_array(),
        focus: focus.to_array(),
        up: up.to_array(),
        fov_degrees: config.fov_degrees,
        target_object_id: target,
        target_avatar_id: mode.avatar_id().map(str::to_owned),
        target_full_update_serial: serial,
        near_clip_m: config.near_clip_m,
    })
}

fn smoothed_pose(previous: &CameraPose, current: &CameraPose, elapsed_us: u64, time_constant_ms: u64, avatar: Vec3) -> Option<CameraPose> {
    let alpha = 1.0 - (-(elapsed_us as f64) / (time_constant_ms as f64 * 1000.0)).exp() as f32;
    let eye = Vec3::from_array(previous.position).lerp(Vec3::from_array(current.position), alpha);
    let focus = Vec3::from_array(previous.focus).lerp(Vec3::from_array(current.focus), alpha);
    let up = Vec3::from_array(previous.up)
        .lerp(Vec3::from_array(current.up), alpha)
        .try_normalize()?;
    let forward = (focus - eye).try_normalize()?;
    if !eye.is_finite()
        || !focus.is_finite()
        || eye.distance(avatar) > 64.0
        || focus.distance(avatar) > 64.0
        || forward.cross(up).length_squared() < 1e-4
    {
        return None;
    }
    Some(CameraPose {
        position: eye.to_array(),
        focus: focus.to_array(),
        up: up.to_array(),
        ..current.clone()
    })
}

impl Track {
    /// Reuse a pose only while the same view's target is currently authorized.
    /// A denied or missing target invalidates the saved pose.
    fn pose_at(
        &mut self,
        world: &World,
        config: &CameraConfig,
        elapsed: u64,
        view_index: u8,
        authorized: bool,
    ) -> Result<ResolvedPose, &'static str> {
        let view = config.view_at(view_index).ok_or("invalid_camera_view")?;
        let slot = usize::from(view_index - 1);
        let last = &mut self.last_resolved[slot];
        let smooth = &mut self.smoothed[slot];
        if !authorized {
            *last = None;
            *smooth = None;
            return Err("target_unavailable_or_restricted");
        }
        if let Some(mut pose) = resolve(world, config, elapsed, view_index) {
            if let Some(ms) = config.tracking_smoothing_ms.filter(|_| view.has_target()) {
                if let Some((previous_at, previous)) = smooth.as_ref().filter(|(_, previous)| {
                    previous.region_handle == pose.region_handle
                        && previous.target_object_id == pose.target_object_id
                        && previous.target_avatar_id == pose.target_avatar_id
                }) && let Some(filtered) = smoothed_pose(previous, &pose, elapsed.saturating_sub(*previous_at), ms, world.agent.position)
                {
                    pose = filtered;
                }
                *smooth = Some((elapsed, pose.clone()));
            }
            if view.has_target() && matches!(config.target_loss, CameraTargetLoss::HoldLastPose { .. }) {
                *last = Some((elapsed, pose.clone()));
            }
            return Ok(pose.into());
        }
        *smooth = None;
        if let CameraTargetLoss::HoldLastPose { max_age_ms } = config.target_loss
            && let Some((valid_at, pose)) = last
            && elapsed.saturating_sub(*valid_at) <= max_age_ms * 1000
            && Some(pose.region_handle) == world.main_region
            && pose.target_object_id.as_deref() == view.target_id()
            && pose.target_avatar_id.as_deref() == view.avatar_id()
            && Vec3::from_array(pose.position).distance(world.agent.position) <= 64.0
            && Vec3::from_array(pose.focus).distance(world.agent.position) <= 64.0
        {
            return Ok(ResolvedPose {
                pose: pose.clone(),
                held_from_us: Some(*valid_at),
            });
        }
        *last = None;
        Err("invalid_or_out_of_range_pose")
    }

    fn commit(&mut self, frame: CameraFrame, writer: &Writer) {
        if writer.enqueue(JournalEvent::Camera { frame: frame.clone() }) == Enqueue::Queued {
            self.accepted_frames = self.accepted_frames.saturating_add(1);
            self.accepted_images = self
                .accepted_images
                .saturating_add(u64::from(frame.jpeg_base64.is_some() || !frame.diagnostic_images.is_empty()));
            if let Some(count) = frame
                .view_index
                .checked_sub(1)
                .and_then(|index| self.accepted_per_view.get_mut(index as usize))
            {
                *count = count.saturating_add(1);
            }
            self.frame_ordinals.push(self.accepted_frames);
            self.frames.push(frame);
        } else {
            self.queue_drops = self.queue_drops.saturating_add(1);
        }
    }

    pub(super) fn cancel(&mut self, writer: &Writer, reason: &str) {
        if let Some(mut pending) = self.pending.take() {
            pending.frame.dropped_reason = Some(reason.into());
            self.commit(pending.frame, writer);
        }
    }

    fn is_due(&self, elapsed: u64) -> bool {
        elapsed >= self.next_us && self.attempted < recording::MAX_CAMERA_FRAMES
    }

    fn begin(&mut self, config: &CameraConfig, writer: &Writer, elapsed: u64, pose: Result<ResolvedPose, &'static str>) -> Option<Capture> {
        if elapsed < self.next_us || self.attempted >= recording::MAX_CAMERA_FRAMES {
            return None;
        }
        let interval = 1_000_000 / u64::from(config.hz);
        let missed = (elapsed - self.next_us) / interval;
        self.missed = self.missed.saturating_add(missed);
        let scheduled = self.next_us.saturating_add(missed * interval);
        self.next_us = scheduled.saturating_add(interval);
        self.attempted += 1;
        if self.pending.is_some() {
            self.busy_drops = self.busy_drops.saturating_add(1);
            return None;
        }
        let view_index = config.scheduled_view(scheduled);
        let mut frame = CameraFrame {
            sequence: self.attempted,
            view_index,
            scheduled_us: scheduled,
            requested_us: elapsed,
            readback_us: None,
            completed_us: None,
            pose: None,
            held_from_us: None,
            size: None,
            jpeg_base64: None,
            diagnostic_images: Vec::new(),
            dropped_reason: None,
        };
        match pose {
            Ok(resolved) => {
                let pose = resolved.pose;
                if config.view_at(view_index).is_some_and(CameraMode::region_local) {
                    self.fixed_regions[usize::from(view_index - 1)] = Some(pose.region_handle);
                }
                let tag = TAG_BIT | (NEXT_TAG.fetch_add(1, Ordering::Relaxed) & (DIAGNOSTIC_BIT - 1));
                frame.pose = Some(pose.clone());
                frame.held_from_us = resolved.held_from_us;
                self.pending = Some(PendingFrame {
                    tag,
                    frame,
                    jpeg_quality: config.jpeg_quality,
                    passes: config.passes.clone(),
                    object_ids: config.object_ids.clone(),
                    records: Vec::new(),
                    aspect: config.width as f32 / config.height as f32,
                    rgba: None,
                    raw: None,
                    encoding: None,
                });
                Some(Capture {
                    tag,
                    pose,
                    size: [config.width, config.height],
                    diagnostic_tag: config.diagnostics().then_some(tag | DIAGNOSTIC_BIT),
                })
            }
            Err(reason) => {
                frame.dropped_reason = Some(reason.into());
                self.commit(frame, writer);
                None
            }
        }
    }

    fn drawn(&mut self, tag: u64, pixels: Option<ImagePixels>, writer: &Writer, elapsed: u64) {
        let diagnostic = tag & DIAGNOSTIC_BIT != 0;
        let Some(pending) = self
            .pending
            .as_mut()
            .filter(|pending| pending.tag == (tag & !DIAGNOSTIC_BIT) && pending.encoding.is_none())
        else {
            return;
        };
        pending.frame.readback_us = Some(elapsed);
        let Some(pixels) = pixels else {
            self.cancel(writer, "render_unavailable");
            return;
        };
        if diagnostic {
            pending.raw = Some(pixels);
        } else {
            pending.rgba = Some(pixels);
        }
        if pending.rgba.is_none() || (pending.passes.iter().any(|pass| *pass != CameraPass::Color) && pending.raw.is_none()) {
            return;
        }
        let Some((width, height, rgba)) = pending.rgba.take() else {
            return;
        };
        let quality = pending.jpeg_quality;
        let passes = pending.passes.clone();
        let records = std::mem::take(&mut pending.records);
        let raw = pending.raw.take();
        let Some(pose) = pending.frame.pose.clone() else {
            self.cancel(writer, "invalid_diagnostic_pose");
            return;
        };
        let aspect = pending.aspect;
        let (send, receive) = mpsc::sync_channel(1);
        let worker = std::thread::Builder::new().name("cypher-camera-encode".into()).spawn(move || {
            let result = (|| {
                if width == 0 || height == 0 || width > recording::MAX_CAMERA_EDGE || height > recording::MAX_CAMERA_EDGE {
                    return Err("image_size_outside_budget");
                }
                let jpeg = if passes.contains(&CameraPass::Color) {
                    let image = image::RgbaImage::from_raw(width, height, rgba).ok_or("invalid_image_buffer")?;
                    let mut bytes = Vec::new();
                    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality)
                        .encode_image(&image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(image).to_rgb8()))
                        .map_err(|_| "jpeg_encoding_failed")?;
                    if bytes.len() > ENCODE_LIMIT {
                        return Err("encoded_image_budget");
                    }
                    Some(base64::engine::general_purpose::STANDARD.encode(bytes))
                } else {
                    None
                };
                let diagnostics = if let Some((rw, rh, raw)) = raw {
                    if [rw, rh] != [128, 128] {
                        return Err("diagnostic_size_outside_budget");
                    }
                    if [rw, rh] != [width, height] {
                        return Err("diagnostic_size_mismatch");
                    }
                    super::camera_diagnostics::encode(&raw, rw, rh, &pose, aspect, &passes, &records)?
                } else {
                    Vec::new()
                };
                let encoded_bytes =
                    jpeg.as_ref().map_or(0, String::len) + diagnostics.iter().map(|image| image.png_base64.len()).sum::<usize>();
                if encoded_bytes > 220 * 1024 {
                    return Err("encoded_image_budget");
                }
                Ok(([width, height], jpeg, diagnostics))
            })();
            let _ = send.send(result);
        });
        if worker.is_ok() {
            pending.encoding = Some(receive);
        } else {
            self.cancel(writer, "encoder_start_failed");
        }
    }

    fn poll(&mut self, writer: &Writer, elapsed: u64, permit: bool) {
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        if !permit {
            self.cancel(writer, "camera_permission_revoked");
            return;
        }
        if elapsed.saturating_sub(pending.frame.requested_us) > TIMEOUT_US {
            self.cancel(writer, "camera_timeout");
            return;
        }
        let Some(receive) = &pending.encoding else {
            return;
        };
        let answer = match receive.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("encoder_stopped"),
        };
        let Some(mut pending) = self.pending.take() else {
            return;
        };
        pending.frame.completed_us = Some(elapsed);
        match answer {
            Ok((size, jpeg, diagnostics)) => {
                pending.frame.size = Some(size);
                pending.frame.jpeg_base64 = jpeg;
                pending.frame.diagnostic_images = diagnostics;
            }
            Err(reason) => pending.frame.dropped_reason = Some(reason.into()),
        }
        self.commit(pending.frame, writer);
    }

    pub(super) fn prune_before(&mut self, cutoff: u64) {
        // Completion of an older pending frame can follow a newer busy-gap
        // record. Keep the original enqueue ordinal for commit accounting.
        let frames = &self.frames;
        let mut index = 0;
        self.frame_ordinals.retain(|_| {
            let keep = frames[index].requested_us >= cutoff;
            index += 1;
            keep
        });
        self.frames.retain(|frame| frame.requested_us >= cutoff);
    }

    pub(super) fn committed_frames(&self, committed: u64) -> impl Iterator<Item = &CameraFrame> {
        self.frames
            .iter()
            .zip(&self.frame_ordinals)
            .filter(move |(_, ordinal)| **ordinal <= committed)
            .map(|(frame, _)| frame)
    }

    pub(super) fn nearest_image(&self, time: u64, gap: u64, committed: u64, view_index: u8) -> Option<&CameraFrame> {
        self.committed_frames(committed)
            .filter(|frame| frame.view_index == view_index && frame.jpeg_base64.is_some())
            .min_by_key(|frame| frame.requested_us.abs_diff(time))
            .filter(|frame| frame.requested_us.abs_diff(time) <= gap)
    }
    pub(super) fn nearest_ref(&self, time: u64, gap: u64, committed: u64, view_index: u8) -> Option<Value> {
        let frame = self.nearest_image(time, gap, committed, view_index)?;
        (frame.requested_us.abs_diff(time)<=gap).then(||json!({"sequence":frame.sequence,"view_index":frame.view_index,"requested_us":frame.requested_us,"readback_us":frame.readback_us,"completed_us":frame.completed_us,"held_from_us":frame.held_from_us,"size":frame.size,"alignment_error_us":frame.requested_us.abs_diff(time)}))
    }

    pub(super) fn portable_page(&self, start: u64, end: u64, after: u64, include_images: bool, committed: u64) -> Value {
        let mut matches = self
            .committed_frames(committed)
            .filter(|frame| frame.sequence > after && (start..=end).contains(&frame.requested_us));
        let mut bytes = 0usize;
        let mut rows = Vec::new();
        for frame in matches.by_ref().take(4) {
            let image = frame
                .jpeg_base64
                .as_ref()
                .filter(|image| include_images && bytes.saturating_add(image.len()) <= 256 * 1024);
            bytes += image.map_or(0, String::len);
            let pose = frame
                .pose
                .as_ref()
                .map(|p| json!({"position":p.position,"focus":p.focus,"up":p.up,"fov_degrees":p.fov_degrees,"near_clip_m":p.near_clip_m}));
            let diagnostics = frame
                .diagnostic_images
                .iter()
                .map(|diagnostic| {
                    let image = if include_images && bytes.saturating_add(diagnostic.png_base64.len()) <= 256 * 1024 {
                        bytes += diagnostic.png_base64.len();
                        Some(&diagnostic.png_base64)
                    } else {
                        None
                    };
                    json!({"pass":diagnostic.pass,"encoding":diagnostic.encoding,"png_base64":image})
                })
                .collect::<Vec<_>>();
            let mut row = json!({"sequence":frame.sequence,"view_index":frame.view_index,"scheduled_us":frame.scheduled_us,"requested_us":frame.requested_us,"readback_us":frame.readback_us,"completed_us":frame.completed_us,"pose":pose,"size":frame.size,"has_image":frame.jpeg_base64.is_some(),"jpeg_base64":image,"dropped_reason":frame.dropped_reason});
            if !diagnostics.is_empty() {
                row["diagnostic_images"] = json!(diagnostics);
            }
            if let Some(held_from) = frame.held_from_us {
                row["held_from_us"] = json!(held_from);
            }
            rows.push(row);
        }
        let truncated = matches.next().is_some();
        let next = truncated.then(|| rows.last().and_then(|row| row["sequence"].as_u64())).flatten();
        json!({"frames":rows,"truncated":truncated,"next_after_sequence":next})
    }

    pub(super) fn status(&self) -> Value {
        json!({"attempted":self.attempted,"missed":self.missed,"queue_drops":self.queue_drops,"busy_drops":self.busy_drops,"frames":self.accepted_frames,"retained_frames":self.frames.len(),
            "images":self.accepted_images,"retained_images":self.frames.iter().filter(|frame|frame.jpeg_base64.is_some() || !frame.diagnostic_images.is_empty()).count(),"frames_per_view":self.accepted_per_view,"pending":self.pending.is_some()})
    }
}

impl Recordings {
    pub(crate) fn camera_enabled(&self) -> bool {
        self.runs
            .values()
            .any(|run| run.timeline.phase == Phase::Running && run.timeline.config.camera.is_some())
    }

    pub(crate) fn camera_due(
        &mut self,
        objects: &mut Objects,
        world: &World,
        now: Instant,
        permit: bool,
        renderer_available: bool,
    ) -> Option<Capture> {
        let clock = self.clock.as_ref()?;
        let elapsed = clock.elapsed(now);
        for run in self.runs.values_mut() {
            if let Some(config) = &run.timeline.config.camera
                && let Some(pending) = &run.camera.pending
            {
                let age = elapsed.saturating_sub(run.timeline.started_us.unwrap_or(elapsed));
                let access = permit
                    && config
                        .view_at(pending.frame.view_index)
                        .is_some_and(|view| target_access(objects, world, view, now).is_ok())
                    && selected_access(objects, world, config, now).is_ok();
                if !access {
                    let slot = usize::from(pending.frame.view_index - 1);
                    run.camera.last_resolved[slot] = None;
                    run.camera.smoothed[slot] = None;
                }
                run.camera.poll(&run.writer, age, access);
            }
        }
        let mut busy = self.runs.values().any(|run| run.camera.pending.is_some());
        let mut capture = None;
        for run in self.runs.values_mut().filter(|run| run.timeline.phase == Phase::Running) {
            let Some(config) = &run.timeline.config.camera else {
                continue;
            };
            if !permit {
                run.camera.last_resolved.fill(None);
                run.camera.smoothed.fill(None);
                continue;
            }
            let age = elapsed.saturating_sub(run.timeline.started_us.unwrap_or(elapsed));
            if !run.camera.is_due(age) {
                continue;
            }
            let view_index = config.scheduled_view(age);
            let Some(view) = config.view_at(view_index) else {
                continue;
            };
            let fixed_region = run.camera.fixed_regions[usize::from(view_index - 1)];
            let pose = if view.region_local() && fixed_region.is_some() && fixed_region != world.main_region {
                Err("fixed_region_changed")
            } else if !renderer_available || busy {
                Err("renderer_or_encoder_busy")
            } else {
                let authorized = target_access(objects, world, view, now).is_ok() && selected_access(objects, world, config, now).is_ok();
                run.camera.pose_at(world, config, age, view_index, authorized)
            };
            if let Some(job) = run.camera.begin(config, &run.writer, age, pose) {
                busy = true;
                capture = Some(job);
            }
        }
        capture
    }

    pub(crate) fn camera_object_ids(&self, tag: u64) -> Vec<Uuid> {
        self.runs
            .values()
            .filter_map(|run| run.camera.pending.as_ref())
            .find(|pending| pending.tag == tag)
            .map(|pending| {
                pending
                    .object_ids
                    .iter()
                    .map(|id| Uuid::parse_str(id))
                    .collect::<Result<Vec<_>, _>>()
                    .unwrap_or_default()
            })
            .unwrap_or_default()
    }
    pub(crate) fn camera_record_map(&mut self, tag: u64, records: Vec<(u32, u8)>) {
        if let Some(pending) = self
            .runs
            .values_mut()
            .filter_map(|run| run.camera.pending.as_mut())
            .find(|pending| pending.tag == tag)
        {
            pending.records = records;
        }
    }

    pub(crate) fn camera_drawn(&mut self, tag: u64, pixels: Option<(u32, u32, Vec<u8>)>) {
        let Some(clock) = self.clock.as_ref() else {
            return;
        };
        let elapsed = clock.elapsed(Instant::now());
        if let Some(run) = self.runs.values_mut().find(|run| {
            run.camera
                .pending
                .as_ref()
                .is_some_and(|pending| pending.tag == (tag & !DIAGNOSTIC_BIT))
        }) {
            run.camera.drawn(
                tag,
                pixels,
                &run.writer,
                elapsed.saturating_sub(run.timeline.started_us.unwrap_or(elapsed)),
            );
        }
    }

    pub(crate) fn camera_frames(&self, args: &Value, objects: &mut Objects, cx: &Ctx, now: Instant) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Args {
            viewer_session: String,
            recording_id: String,
            sequence: Option<u64>,
            view_index: Option<u8>,
            #[serde(default)]
            after_sequence: u64,
        }
        let args: Args = decode(args)?;
        session(cx, &args.viewer_session)?;
        if args.sequence.is_some() && args.after_sequence != 0 {
            return Err(invalid("choose a frame sequence or a page cursor"));
        }
        let run = self
            .runs
            .get(&args.recording_id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found"))?;
        let config = run
            .timeline
            .config
            .camera
            .as_ref()
            .ok_or_else(|| err(ErrorCode::NotFound, "camera track not found"))?;
        let world = cx
            .objects
            .world
            .ok_or_else(|| err(ErrorCode::NotReady, "viewer world unavailable"))?;
        let committed = run.writer.status().camera_frames_written;
        if let Some(sequence) = args.sequence {
            let frame = run
                .camera
                .committed_frames(committed)
                .find(|frame| frame.sequence == sequence && args.view_index.is_none_or(|index| index == frame.view_index))
                .ok_or_else(|| err(ErrorCode::NotFound, "committed camera frame not found"))?;
            target_access(
                objects,
                world,
                config.view_at(frame.view_index).ok_or_else(|| invalid("unknown camera view"))?,
                now,
            )?;
            selected_access(objects, world, config, now)?;
            return Ok(json!({"recording_id":args.recording_id,"frame":frame,"retained_start_us":run.retention_start()}));
        }
        if let Some(index) = args.view_index {
            target_access(
                objects,
                world,
                config.view_at(index).ok_or_else(|| invalid("unknown camera view"))?,
                now,
            )?;
        } else {
            config_access(objects, world, config, now)?;
        }
        selected_access(objects, world, config, now)?;
        let mut matches = run
            .camera
            .committed_frames(committed)
            .filter(|frame| frame.sequence > args.after_sequence && args.view_index.is_none_or(|index| index == frame.view_index));
        let mut frames = Vec::new();
        for frame in matches.by_ref().take(16) {
            let mut metadata = serde_json::to_value(frame).map_err(|_| err(ErrorCode::Internal, "camera frame metadata unavailable"))?;
            metadata["has_image"] = json!(frame.jpeg_base64.is_some());
            if let Some(object) = metadata.as_object_mut() {
                object.remove("jpeg_base64");
                if !frame.diagnostic_images.is_empty() {
                    object.insert(
                        "diagnostic_images".into(),
                        json!(
                            frame
                                .diagnostic_images
                                .iter()
                                .map(|image| json!({"pass":image.pass,"encoding":image.encoding,"has_image":true}))
                                .collect::<Vec<_>>()
                        ),
                    );
                }
            }
            frames.push(metadata);
        }
        let truncated = matches.next().is_some();
        let next = truncated
            .then(|| frames.last().and_then(|frame| frame["sequence"].as_u64()))
            .flatten();
        Ok(
            json!({"recording_id":args.recording_id,"frames":frames,"truncated":truncated,"next_after_sequence":next,"retained_start_us":run.retention_start()}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp_bridge::building_tests::plaza;

    #[test]
    fn tracked_camera_resolves_rotated_offsets_and_refuses_missing_target() {
        let mut world = plaza();
        let object_id = Uuid::from_u128(0xA0E0_0000_0000_0000_0000_0000_0000_0076);
        let idx = world.objects.index_of_uuid(&object_id).expect("fixture prim");
        let object = world.objects.get_mut(idx).expect("loaded prim");
        object.position = Vec3::new(8.0, 8.0, 20.0);
        object.rotation = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        world.agent.position = Vec3::new(8.0, 8.0, 20.0);
        let mut config = CameraConfig {
            view: CameraMode::Tracked {
                object_id: object_id.to_string(),
                camera_offset: [-3.0, 0.0, 1.0],
                focus_offset: [0.0, 1.0, 0.0],
                inherit_rotation: true,
                horizon_lock: true,
            },
            secondary_view: None,
            passes: recording::default_camera_passes(),
            object_ids: Vec::new(),
            target_loss: CameraTargetLoss::Gap,
            jpeg_quality: 75,
            hz: 1,
            width: 128,
            height: 128,
            fov_degrees: 45.0,
            near_clip_m: 0.05,
            tracking_smoothing_ms: None,
        };
        let pose = resolve(&world, &config, 0, 1).expect("resolved track");
        assert!(Vec3::from_array(pose.position).abs_diff_eq(Vec3::new(8.0, 5.0, 21.0), 1e-4));
        assert!(Vec3::from_array(pose.focus).abs_diff_eq(Vec3::new(7.0, 8.0, 20.0), 1e-4));
        assert_eq!(pose.up, Vec3::Z.to_array());
        if let CameraMode::Tracked { object_id, .. } = &mut config.view {
            *object_id = Uuid::nil().to_string();
        }
        assert!(resolve(&world, &config, 0, 1).is_none());
    }

    #[test]
    fn own_avatar_tracking_smoothing_and_projection_use_independent_pose() {
        let mut world = crate::mcp_bridge::building_tests::plaza();
        let mut objects = Objects::default();
        let now = Instant::now();
        let own = world.agent_id;
        let config: CameraConfig = serde_json::from_value(json!({"view":{"mode":"avatar_tracked","avatar_id":own,"camera_offset":[-3,0,1],"focus_offset":[0,0,0],"inherit_rotation":false,"horizon_lock":true},"hz":1,"width":128,"height":128,"fov_degrees":60,"near_clip_m":0.3,"tracking_smoothing_ms":1000,"target_loss":{"mode":"hold_last_pose","max_age_ms":2000}})).expect("avatar track");
        assert!(target_access(&mut objects, &world, &config.view, now).is_ok());
        let before = world.agent.position;
        let mut track = Track::default();
        let first = track.pose_at(&world, &config, 0, 1, true).expect("initial avatar pose").pose;
        assert_eq!(first.target_avatar_id.as_deref(), Some(own.to_string().as_str()));
        assert!(first.target_object_id.is_none());
        assert!(first.target_full_update_serial.is_none());
        assert_eq!(first.near_clip_m, 0.3);
        assert_eq!(Vec3::from_array(first.position), before + Vec3::new(-3.0, 0.0, 1.0));
        world.agent.position += Vec3::X * 4.0;
        let second = track.pose_at(&world, &config, 1_000_000, 1, true).expect("smoothed pose").pose;
        let delta = second.position[0] - first.position[0];
        assert!((delta - 4.0 * (1.0 - (-1.0_f32).exp())).abs() < 1e-4);
        assert_eq!(world.agent.position, before + Vec3::X * 4.0);
        assert!(track.pose_at(&world, &config, 1_100_000, 1, false).is_err());
        let acquired = track.pose_at(&world, &config, 1_200_000, 1, true).expect("fresh after denial").pose;
        assert_eq!(
            Vec3::from_array(acquired.position),
            world.agent.position + Vec3::new(-3.0, 0.0, 1.0)
        );
        let mut nonexistent = config.view.clone();
        if let CameraMode::AvatarTracked { avatar_id, .. } = &mut nonexistent {
            *avatar_id = Uuid::from_u128(0x123456).to_string();
        }
        assert!(target_access(&mut objects, &world, &nonexistent, now).is_err());
    }

    #[test]
    fn target_loss_holds_only_a_currently_authorized_in_range_pose_and_reacquires() {
        let mut world = plaza();
        let object_id = Uuid::from_u128(0xA0E0_0000_0000_0000_0000_0000_0000_0076);
        let idx = world.objects.index_of_uuid(&object_id).expect("fixture prim");
        world.agent.position = Vec3::new(8.0, 8.0, 20.0);
        let set_position = |world: &mut World, x| {
            let object = world.objects.get_mut(idx).expect("loaded prim");
            object.position = Vec3::new(x, 8.0, 20.0);
            object.rotation = Quat::IDENTITY;
        };
        let mut config: CameraConfig = serde_json::from_value(json!({
            "view":{"mode":"tracked","object_id":object_id,"camera_offset":[63.0,0.0,1.0],
                "focus_offset":[0.0,0.0,0.0],"inherit_rotation":false,"horizon_lock":true},
            "hz":2,"width":128,"height":128,"fov_degrees":45.0
        }))
        .expect("legacy config");
        assert_eq!(config.target_loss, CameraTargetLoss::Gap);
        let mut track = Track::default();
        set_position(&mut world, 8.0);
        track.pose_at(&world, &config, 0, 1, true).expect("initial camera");
        set_position(&mut world, 10.0);
        assert_eq!(
            track.pose_at(&world, &config, 100_000, 1, true),
            Err("invalid_or_out_of_range_pose")
        );

        config.target_loss = CameraTargetLoss::HoldLastPose { max_age_ms: 500 };
        set_position(&mut world, 8.0);
        let initial = track.pose_at(&world, &config, 200_000, 1, true).expect("resolved target");
        assert_eq!(initial.held_from_us, None);
        set_position(&mut world, 10.0);
        assert!(resolve(&world, &config, 400_000, 1).is_none());
        let held = track.pose_at(&world, &config, 400_000, 1, true).expect("bounded fallback");
        assert_eq!(held.pose.position, initial.pose.position);
        assert_eq!(held.pose.focus, initial.pose.focus);
        assert_eq!(held.held_from_us, Some(200_000));
        assert_eq!(held.pose.target_full_update_serial, initial.pose.target_full_update_serial);
        assert_eq!(
            track.pose_at(&world, &config, 700_001, 1, true),
            Err("invalid_or_out_of_range_pose")
        );

        set_position(&mut world, 8.5);
        let recovered = track.pose_at(&world, &config, 800_000, 1, true).expect("reacquired");
        assert_eq!(recovered.held_from_us, None);
        assert_ne!(recovered.pose.position, initial.pose.position);
        set_position(&mut world, 10.0);
        assert_eq!(
            track.pose_at(&world, &config, 900_000, 1, false),
            Err("target_unavailable_or_restricted")
        );
        assert_eq!(
            track.pose_at(&world, &config, 950_000, 1, true),
            Err("invalid_or_out_of_range_pose")
        );

        set_position(&mut world, 8.0);
        track.pose_at(&world, &config, 1_000_000, 1, true).expect("fresh valid pose");
        world.agent.position = Vec3::new(5.0, 8.0, 20.0);
        set_position(&mut world, 10.0);
        assert_eq!(
            track.pose_at(&world, &config, 1_100_000, 1, true),
            Err("invalid_or_out_of_range_pose")
        );
    }

    #[test]
    fn keyframed_and_mounted_cameras_use_monotonic_time_and_local_rotation() {
        use folderstorm_mcp_bridge::recording::CameraKeyframe;
        let mut world = plaza();
        let object_id = Uuid::from_u128(0xA0E0_0000_0000_0000_0000_0000_0000_0076);
        let idx = world.objects.index_of_uuid(&object_id).expect("fixture prim");
        let object = world.objects.get_mut(idx).expect("loaded prim");
        object.position = Vec3::new(8.0, 8.0, 20.0);
        object.rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        world.agent.position = Vec3::new(8.0, 8.0, 20.0);
        let mut config = CameraConfig {
            view: CameraMode::Keyframed {
                keyframes: vec![
                    CameraKeyframe {
                        at_ms: 0,
                        position: [4.0, 8.0, 20.0],
                        rotation: Quat::IDENTITY.to_array(),
                    },
                    CameraKeyframe {
                        at_ms: 1000,
                        position: [8.0, 8.0, 20.0],
                        rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2).to_array(),
                    },
                ],
            },
            secondary_view: None,
            passes: recording::default_camera_passes(),
            object_ids: Vec::new(),
            target_loss: CameraTargetLoss::Gap,
            jpeg_quality: 75,
            hz: 2,
            width: 128,
            height: 128,
            fov_degrees: 45.0,
            near_clip_m: 0.05,
            tracking_smoothing_ms: None,
        };
        assert!(config.validate(2000, &[]));
        assert!(!config.validate(500, &[]));
        let halfway = resolve(&world, &config, 500_000, 1).expect("interpolated pose");
        assert!(Vec3::from_array(halfway.position).abs_diff_eq(Vec3::new(6.0, 8.0, 20.0), 1e-4));
        let direction = Vec3::from_array(halfway.focus) - Vec3::from_array(halfway.position);
        assert!(direction.abs_diff_eq(Vec3::new(1.0, 1.0, 0.0).normalize(), 1e-4));
        let held = resolve(&world, &config, 1_500_000, 1).expect("hold last pose");
        assert_eq!(held.position, [8.0, 8.0, 20.0]);
        config.view = CameraMode::Mounted {
            object_id: object_id.to_string(),
            camera_offset: [0.0, 0.0, 1.0],
            rotation_offset: Quat::IDENTITY.to_array(),
            inherit_rotation: true,
            horizon_lock: false,
        };
        let mounted = resolve(&world, &config, 0, 1).expect("mounted pose");
        assert!(Vec3::from_array(mounted.position).abs_diff_eq(Vec3::new(8.0, 7.0, 20.0), 1e-4));
        assert!(Vec3::from_array(mounted.up).abs_diff_eq(-Vec3::Y, 1e-4));
        config.view = CameraMode::Orbit {
            object_id: object_id.to_string(),
            radius: 4.0,
            height: 1.0,
            period_ms: 4000,
            initial_angle_degrees: 0.0,
            focus_offset: [0.0; 3],
        };
        let orbit = resolve(&world, &config, 1_000_000, 1).expect("quarter orbit");
        assert!(Vec3::from_array(orbit.position).abs_diff_eq(Vec3::new(8.0, 12.0, 21.0), 1e-4));
        let handle = world.main_region.expect("fixture region");
        config.view = CameraMode::FixedGlobal {
            position: [(handle >> 32) as f64 + 4.0, (handle & 0xffff_ffff) as f64 + 8.0, 20.0],
            focus: [(handle >> 32) as f64 + 8.0, (handle & 0xffff_ffff) as f64 + 8.0, 20.0],
        };
        assert_eq!(resolve(&world, &config, 0, 1).expect("global pose").position, [4.0, 8.0, 20.0]);
    }

    #[test]
    fn stalled_camera_encoder_drops_due_work_and_cancels_without_waiting() {
        let root = tempfile::tempdir().expect("isolated journal");
        let camera = CameraConfig {
            view: CameraMode::Fixed {
                position: [4.0, 8.0, 20.0],
                focus: [8.0, 8.0, 20.0],
            },
            secondary_view: None,
            passes: recording::default_camera_passes(),
            object_ids: Vec::new(),
            target_loss: CameraTargetLoss::Gap,
            jpeg_quality: 75,
            hz: 2,
            width: 128,
            height: 128,
            fov_degrees: 45.0,
            near_clip_m: 0.05,
            tracking_smoothing_ms: None,
        };
        let config = serde_json::from_value(json!({
            "duration_ms":3000,
            "tracks":[{
                "track_id":"root",
                "object_id":"00000000-0000-0000-0000-000000000001",
                "fields":["transform.position"],
                "cadence":{"mode":"hz","hz":5}
            }],
            "camera":camera
        }))
        .expect("config");
        let mut writer = Writer::open(
            root.path().into(),
            Manifest {
                schema_version: recording::VERSION,
                recording_id: "rec-abc123".into(),
                viewer_session: "vs-test".into(),
                created_at_unix_ms: 1,
                clock_anchor_unix_ms: 1,
                config,
            },
        )
        .expect("writer");
        let pose = CameraPose {
            region_handle: 1,
            position: [4.0, 8.0, 20.0],
            focus: [8.0, 8.0, 20.0],
            up: [0.0, 0.0, 1.0],
            fov_degrees: 45.0,
            target_object_id: None,
            target_avatar_id: None,
            target_full_update_serial: None,
            near_clip_m: 0.05,
        };
        let mut track = Track::default();
        let initial = track.begin(&camera, &writer, 0, Ok(pose.clone().into())).expect("first frame");
        // An encoder that has received readback but cannot yet return a JPEG.
        let (sender, receiver) = mpsc::sync_channel(1);
        let pending = track.pending.as_mut().expect("pending frame");
        pending.frame.readback_us = Some(100_000);
        pending.encoding = Some(receiver);
        track.poll(&writer, 400_000, true);
        assert!(track.pending.is_some());
        assert!(track.begin(&camera, &writer, 500_000, Ok(pose.clone().into())).is_none());
        assert_eq!(track.busy_drops, 1);
        assert_eq!(track.pending.as_ref().expect("original pending").tag, initial.tag);

        track.poll(&writer, 600_000, false);
        assert!(track.pending.is_none());
        assert_eq!(track.frames[0].dropped_reason.as_deref(), Some("camera_permission_revoked"));
        assert!(sender.send(Err("late result")).is_err());
        let replacement = track
            .begin(&camera, &writer, 1_000_000, Ok(pose.into()))
            .expect("admission after cancel");
        assert_ne!(initial.tag, replacement.tag);
        track.cancel(&writer, "user_cancelled");
        assert_eq!(track.frames.len(), 2);
        assert_eq!(track.frames[1].dropped_reason.as_deref(), Some("user_cancelled"));
        writer.finish(Terminal {
            end_us: 1_100_000,
            reason: "user_cancelled".into(),
        });
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        while !writer.status().finalized && Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(writer.status().finalized);
        assert_eq!(writer.status().camera_frames_written, 2);
    }
}
