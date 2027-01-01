//! Bounded baked video export from committed, authorized synchronized JPEGs.
//! The original camera rows remain authoritative. No input paths or encoder
//! executable are selected by MCP, and no shell is used.
use super::*;
use base64::Engine as _;
use folderstorm_mcp_bridge::recording::CameraFrame;
use folderstorm_mcp_bridge::server::Pending;
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::{
    fs, io,
    path::Path,
    process::{Command, Stdio},
};

const MAX_VIDEO_BYTES: usize = 4 * 1024 * 1024;
const MAX_VIDEO_US: u64 = 60_000_000;
const WORKER_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Format {
    Mp4,
    Webm,
}
impl Format {
    fn recorder(self) -> crate::recorder::Format {
        match self {
            Self::Mp4 => crate::recorder::Format::Mp4,
            Self::Webm => crate::recorder::Format::Webm,
        }
    }
    fn mime(self) -> &'static str {
        match self {
            Self::Mp4 => "video/mp4",
            Self::Webm => "video/webm",
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Args {
    viewer_session: String,
    recording_id: String,
    view_index: u8,
    start_us: u64,
    end_us: u64,
    format: Format,
}

#[derive(Debug, PartialEq, Serialize)]
struct Segment {
    start_us: u64,
    end_us: u64,
    source_sequence: Option<u64>,
    source_requested_us: Option<u64>,
}

fn plan(frames: &[Arc<CameraFrame>], start: u64, end: u64, period: u64) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut cursor = start;
    let gap = |start, end| Segment {
        start_us: start,
        end_us: end,
        source_sequence: None,
        source_requested_us: None,
    };
    let mut originals = frames
        .iter()
        .filter(|f| f.jpeg_base64.is_some() && f.requested_us >= start && f.requested_us < end)
        .peekable();
    while let Some(frame) = originals.next() {
        if frame.requested_us > cursor {
            segments.push(gap(cursor, frame.requested_us));
        }
        // Consecutive scheduled slots may carry timestamp jitter. Present the
        // real preceding image until the following observed one arrives, without
        // inserting a spurious black frame for fractional-period rounding.
        let next = originals.peek().map_or_else(
            || frame.requested_us.saturating_add(period).min(end),
            |following| {
                if following.scheduled_us.saturating_sub(frame.scheduled_us) <= period + 1 {
                    following.requested_us.min(end)
                } else {
                    frame.requested_us.saturating_add(period).min(following.requested_us).min(end)
                }
            },
        );
        segments.push(Segment {
            start_us: frame.requested_us,
            end_us: next,
            source_sequence: Some(frame.sequence),
            source_requested_us: Some(frame.requested_us),
        });
        cursor = next;
    }
    if cursor < end {
        segments.push(gap(cursor, end));
    }
    segments.retain(|segment| segment.start_us < segment.end_us);
    segments
}
fn duration_string(us: u64) -> String {
    format!("{}.{:06}", us / 1_000_000, us % 1_000_000)
}
#[cfg(windows)]
fn command(program: &Path) -> Command {
    use std::os::windows::process::CommandExt as _;
    let mut command = Command::new(program);
    command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
    command.stderr(Stdio::null());
    command
}
#[cfg(not(windows))]
fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.stderr(Stdio::null());
    command
}

fn run(mut command: Command, deadline: Instant) -> io::Result<bool> {
    let mut child = command.stdin(Stdio::null()).spawn()?;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(status.success());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "video encoder timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
fn configured_candidates() -> Vec<PathBuf> {
    let settings = crate::settings::Settings::load();
    let pack_only = crate::director_ffmpeg::pack_only();
    let chosen = if pack_only { None } else { settings.director_record.ffmpeg };
    let folders = if pack_only {
        Vec::new()
    } else {
        crate::director_ffmpeg::search_folders()
    };
    crate::director_ffmpeg::candidates(chosen, &folders, crate::director_ffmpeg::pack_program())
}
fn encoder(format: Format, dir: &Path, deadline: Instant, candidates: Vec<PathBuf>) -> io::Result<Option<(PathBuf, &'static str)>> {
    for candidate in candidates {
        let Ok(program) = candidate.canonicalize() else {
            continue;
        };
        if !program.is_file() {
            continue;
        }
        let listing = dir.join("encoders.txt");
        let mut probe = command(&program);
        probe.args(["-hide_banner", "-encoders"]).stdout(fs::File::create(&listing)?);
        if !run(probe, deadline)? {
            continue;
        }
        if fs::metadata(&listing)?.len() > 512 * 1024 {
            continue;
        }
        let encoders = crate::recorder::parse_encoders(&fs::read_to_string(&listing)?);
        if let Some(encoder) = format
            .recorder()
            .encoders()
            .iter()
            .copied()
            .find(|candidate| encoders.iter().any(|found| found.as_str() == *candidate))
        {
            return Ok(Some((program, encoder)));
        }
    }
    Ok(None)
}

fn bake(frames: Vec<Arc<CameraFrame>>, start: u64, end: u64, period: u64, format: Format) -> io::Result<Value> {
    let dir = tempfile::Builder::new()
        .prefix("cypher-camera-video-")
        .tempdir_in(crate::settings::config_dir())?;
    bake_in(frames, start, end, period, format, dir.path(), configured_candidates())
}
fn bake_in(
    frames: Vec<Arc<CameraFrame>>,
    start: u64,
    end: u64,
    period: u64,
    format: Format,
    root: &Path,
    candidates: Vec<PathBuf>,
) -> io::Result<Value> {
    let segments = plan(&frames, start, end, period);
    let source_frames: std::collections::BTreeMap<_, _> = frames.iter().map(|frame| (frame.sequence, frame)).collect();
    if !segments.iter().any(|segment| segment.source_sequence.is_some()) {
        return Ok(json!({"available":false,"reason":"no_committed_color_frames"}));
    }
    let size = frames
        .iter()
        .find(|frame| frame.jpeg_base64.is_some())
        .and_then(|frame| frame.size)
        .ok_or_else(|| io::Error::other("missing image size"))?;
    if size.iter().any(|edge| !(128..=512).contains(edge))
        || frames
            .iter()
            .filter(|frame| frame.jpeg_base64.is_some())
            .any(|frame| frame.size != Some(size))
    {
        return Ok(json!({"available":false,"reason":"incompatible_camera_image_dimensions"}));
    }
    let deadline = Instant::now() + WORKER_TIMEOUT;
    let Some((program, encoder)) = encoder(format, root, deadline, candidates)? else {
        return Ok(json!({"available":false,"reason":"compatible_ffmpeg_encoder_unavailable"}));
    };
    let mut black = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut black)
        .encode_image(&image::RgbImage::new(size[0], size[1]))
        .map_err(io::Error::other)?;
    fs::write(root.join("gap.jpg"), black)?;
    let mut concat = String::from("ffconcat version 1.0\n");
    let mut last_name = String::new();
    for (i, segment) in segments.iter().enumerate() {
        let name = if let Some(sequence) = segment.source_sequence {
            let name = format!("frame_{i:03}.jpg");
            let jpeg = source_frames
                .get(&sequence)
                .and_then(|frame| frame.jpeg_base64.as_ref())
                .ok_or_else(|| io::Error::other("missing source frame"))?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(jpeg).map_err(io::Error::other)?;
            if bytes.len() > 128 * 1024 {
                return Err(io::Error::other("source frame exceeds bound"));
            }
            fs::write(root.join(&name), bytes)?;
            name
        } else {
            "gap.jpg".into()
        };
        // The concat manifest is entirely generated here, with fixed local
        // file names and numeric durations. No external protocol is enabled.
        let duration = segment.end_us - segment.start_us;
        let duration = if i + 1 == segments.len() && duration > 1000 {
            duration - 1000
        } else {
            duration
        };
        concat.push_str(&format!(
            "file '{name}'\noption framerate 1000\nduration {}\n",
            duration_string(duration)
        ));
        last_name = name;
    }
    concat.push_str(&format!("file '{last_name}'\noption framerate 1000\n"));
    fs::write(root.join("frames.ffconcat"), concat)?;
    let output = format!("video.{}", format.recorder().extension());
    let mut process = command(&program);
    process.current_dir(root).args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-protocol_whitelist",
        "file",
        "-f",
        "concat",
        "-safe",
        "0",
        "-i",
        "frames.ffconcat",
        "-t",
        &duration_string(end - start),
        "-an",
        "-fps_mode",
        "vfr",
        "-enc_time_base",
        "1:1000",
        "-threads",
        "1",
        "-c:v",
        encoder,
        // 4:2:0 codecs need even dimensions; preserve original pixels by padding at the right/bottom.
        "-vf",
        "format=yuv444p,pad=ceil(iw/2)*2:ceil(ih/2)*2:0:0:black,format=yuv420p",
        "-pix_fmt",
        "yuv420p",
        "-b:v",
        "350k",
        "-maxrate",
        "350k",
        "-bufsize",
        "700k",
    ]);
    if matches!(format, Format::Mp4) {
        process.args(["-movflags", "+faststart", "-video_track_timescale", "1000"]);
    }
    process.arg(&output).stdout(Stdio::null());
    if !run(process, deadline)? {
        return Ok(json!({"available":false,"reason":"video_encoder_failed"}));
    }
    let path = root.join(output);
    let size_on_disk = fs::metadata(&path)?.len();
    if size_on_disk == 0 || size_on_disk > MAX_VIDEO_BYTES as u64 {
        return Ok(json!({"available":false,"reason":"video_output_exceeds_budget"}));
    }
    let bytes = fs::read(path)?;
    let digest = Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>();
    Ok(
        json!({"available":true,"mime_type":format.mime(),"sha256":digest,"bytes":bytes.len(),"video_base64":base64::engine::general_purpose::STANDARD.encode(bytes),"start_us":start,"end_us":end,"baked_timebase_us":1000,"source_size":size,"baked_size":size.map(|edge|edge.next_multiple_of(2)),"gap_policy":"black_until_next_original_frame","source_frames":segments.iter().filter(|segment|segment.source_sequence.is_some()).count(),"segments":segments}),
    )
}

impl Recordings {
    pub(crate) fn start_video_export(&mut self, call: Pending, objects: &mut Objects, cx: &Ctx, now: Instant, allow_camera: bool) {
        match self.prepare_video(&call.arguments, objects, cx, now, allow_camera) {
            Ok(mut work) => {
                work.call = Some(call);
                self.query = Some(work);
            }
            Err(error) => call.answer(Err(error)),
        }
    }
    fn prepare_video(
        &self,
        value: &Value,
        objects: &mut Objects,
        cx: &Ctx,
        now: Instant,
        allow_camera: bool,
    ) -> Result<super::query::QueryWait, ToolError> {
        let args: Args = decode(value)?;
        session(cx, &args.viewer_session)?;
        if !allow_camera {
            return Err(err(ErrorCode::PermissionDenied, "camera access is required"));
        }
        if self.query.is_some() {
            return Err(err(ErrorCode::Busy, "one recording query or export at a time"));
        }
        if args.end_us <= args.start_us || args.end_us - args.start_us > MAX_VIDEO_US || args.end_us > recording::MAX_DURATION_MS * 1000 {
            return Err(invalid("video window must be at most 60 seconds"));
        }
        let run = self
            .runs
            .get(&args.recording_id)
            .ok_or_else(|| err(ErrorCode::NotFound, "recording not found"))?;
        if !run.writer.status().finalized || run.deletion.is_some() {
            return Err(err(ErrorCode::Busy, "finalize the recording before video export"));
        }
        if run.retention_start().is_some_and(|cutoff| args.start_us < cutoff) {
            return Err(err(ErrorCode::NotReady, "video window contains evicted history"));
        }
        let duration = run
            .timeline
            .started_us
            .zip(run.timeline.stopped_us)
            .map(|(start, end)| end.saturating_sub(start))
            .ok_or_else(|| err(ErrorCode::NotReady, "recording has no completed interval"))?;
        if args.end_us > duration {
            return Err(invalid("video window exceeds the finalized recording"));
        }
        let camera = run
            .timeline
            .config
            .camera
            .as_ref()
            .ok_or_else(|| err(ErrorCode::NotFound, "recording has no camera"))?;
        if camera.view_at(args.view_index).is_none() || !camera.passes.contains(&recording::CameraPass::Color) {
            return Err(invalid("select a recorded color camera view"));
        }
        let world = cx.objects.world.ok_or_else(|| err(ErrorCode::NotReady, "viewer world not ready"))?;
        super::camera_track::config_access(objects, world, camera, now)?;
        let mut frames = run
            .camera
            .committed_shared(run.writer.status().camera_frames_written)
            .filter(|frame| frame.view_index == args.view_index && (args.start_us..args.end_us).contains(&frame.requested_us))
            .cloned()
            .collect::<Vec<_>>();
        frames.sort_by_key(|frame| frame.requested_us);
        let period = 1_000_000_u64.div_ceil(u64::from(camera.view_hz(args.view_index).unwrap_or(1).max(1)));
        let recording_id = args.recording_id.clone();
        let (send, receiver) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("cypher-recording-video".into())
            .spawn(move || {
                let _ = send.send(bake(frames, args.start_us, args.end_us, period, args.format));
            })
            .map_err(|_| err(ErrorCode::Internal, "could not start camera video worker"))?;
        Ok(super::query::QueryWait {
            recording_ids: vec![recording_id],
            call: None,
            tracks: vec![],
            camera: Some(camera.clone()),
            diagnostic_source: None,
            receiver,
            deadline: now + WORKER_TIMEOUT + Duration::from_secs(2),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(sequence: u64, requested_us: u64) -> Arc<CameraFrame> {
        frame_size(sequence, requested_us, [128, 128])
    }

    fn frame_size(sequence: u64, requested_us: u64, size: [u32; 2]) -> Arc<CameraFrame> {
        let mut image = image::RgbImage::new(size[0], size[1]);
        for pixel in image.pixels_mut() {
            *pixel = image::Rgb([(sequence as u8).wrapping_mul(40), 60, 100]);
        }
        let mut bytes = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut bytes).encode_image(&image).unwrap();
        Arc::new(CameraFrame {
            sequence,
            view_index: 1,
            scheduled_us: requested_us,
            requested_us,
            readback_us: Some(requested_us + 1),
            completed_us: Some(requested_us + 2),
            pose: None,
            held_from_us: None,
            size: Some(size),
            jpeg_base64: Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
            diagnostic_images: vec![],
            dropped_reason: None,
        })
    }
    #[test]
    fn video_timeline_tracks_original_elapsed_intervals_and_gaps() {
        let frames = vec![frame(1, 100_000), frame(2, 800_000), frame(3, 1_000_000)];
        let segments = plan(&frames, 0, 2_000_000, 500_000);
        assert_eq!(
            segments
                .iter()
                .map(|s| (s.start_us, s.end_us, s.source_sequence))
                .collect::<Vec<_>>(),
            vec![
                (0, 100_000, None),
                (100_000, 600_000, Some(1)),
                (600_000, 800_000, None),
                (800_000, 1_000_000, Some(2)),
                (1_000_000, 1_500_000, Some(3)),
                (1_500_000, 2_000_000, None)
            ]
        );
    }
    #[test]
    fn video_plan_keeps_consecutive_thirty_hz_slots_without_false_gaps() {
        let mut frames = Vec::new();
        for slot in 0..60_u64 {
            if slot == 20 {
                continue;
            }
            let due = (slot * 1_000_000).div_ceil(30);
            let mut frame = frame(slot + 1, due + (slot % 2) * 1000);
            Arc::get_mut(&mut frame).unwrap().scheduled_us = due;
            frames.push(frame);
        }
        let segments = plan(&frames, 0, 2_000_000, 33_334);
        assert_eq!(segments.iter().filter(|row| row.source_sequence.is_some()).count(), 59);
        let gaps: Vec<_> = segments.iter().filter(|row| row.source_sequence.is_none()).collect();
        assert_eq!(gaps.len(), 1);
        assert!(gaps[0].end_us - gaps[0].start_us > 30_000);
    }

    #[test]
    fn existing_ffmpeg_preserves_sixty_distinct_thirty_hz_observations() {
        let required = std::env::var_os("CYPHER_TEST_REQUIRE_FFMPEG").is_some();
        let Some(program) = std::env::var_os("PATH").as_deref().and_then(crate::recorder::find_on_path) else {
            assert!(!required, "Pinned FFmpeg fixture is missing");
            return;
        };
        for format in [Format::Mp4, Format::Webm] {
            let dir = tempfile::tempdir().unwrap();
            let frames = (0..60_u64).map(|slot| frame(slot + 1, (slot * 1_000_000).div_ceil(30))).collect();
            let result = bake_in(frames, 0, 2_000_000, 33_334, format, dir.path(), vec![program.clone()]).unwrap();
            if result["reason"] == "compatible_ffmpeg_encoder_unavailable" {
                assert!(!required, "Pinned codec unavailable");
                continue;
            }
            assert_eq!(result["available"], true, "{result}");
            assert_eq!(result["source_frames"], 60);
            assert_eq!(result["segments"].as_array().unwrap().len(), 60);
            let readback = dir.path().join("fps-timing.txt");
            let mut probe = command(&program);
            probe
                .current_dir(dir.path())
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "info",
                    "-i",
                    &format!("video.{}", format.recorder().extension()),
                    "-vf",
                    "showinfo",
                    "-an",
                    "-f",
                    "null",
                    "-",
                ])
                .stdout(Stdio::null())
                .stderr(fs::File::create(&readback).unwrap());
            assert!(run(probe, Instant::now() + Duration::from_secs(10)).unwrap());
            let log = fs::read_to_string(readback).unwrap();
            let times = log
                .lines()
                .filter_map(|line| {
                    line.split_once("pts_time:")
                        .and_then(|(_, rest)| rest.split_whitespace().next())
                        .and_then(|v| v.parse::<f64>().ok())
                })
                .collect::<Vec<_>>();
            for slot in 0..60 {
                let expected = slot as f64 / 30.0;
                assert!(
                    times.iter().any(|time| (*time - expected).abs() < 0.005),
                    "{} missing original 30 Hz timestamp {expected}",
                    format.mime()
                );
            }
            assert!(
                (60..=61).contains(&times.len()),
                "unexpected extra or missing encoded frames: {times:?}"
            );
            println!(
                "Verified actual {} 30 Hz video: 60 source observations, {} decoded frame timestamps, {} bytes",
                format.mime(),
                times.len(),
                result["bytes"]
            );
        }
    }

    #[test]
    fn existing_ffmpeg_encodes_both_timed_formats_when_available() {
        let required = std::env::var_os("CYPHER_TEST_REQUIRE_FFMPEG").is_some();
        let Some(program) = std::env::var_os("PATH").as_deref().and_then(crate::recorder::find_on_path) else {
            assert!(!required, "Pinned FFmpeg fixture is missing");
            eprintln!("Optional FFmpeg not installed; timed encoder fixture unavailable");
            return;
        };
        for format in [Format::Mp4, Format::Webm] {
            let dir = tempfile::tempdir().unwrap();
            let size = [129, 131];
            let frames = vec![frame_size(1, 0, size), frame_size(2, 700_000, size), frame_size(3, 1_500_000, size)];
            let result = bake_in(frames, 0, 2_000_000, 500_000, format, dir.path(), vec![program.clone()]).unwrap();
            if result["reason"] == "compatible_ffmpeg_encoder_unavailable" {
                assert!(!required, "Pinned {} encoder unavailable", format.mime());
                eprintln!("Optional {} encoder unavailable", format.mime());
                continue;
            }
            assert_eq!(result["available"], true, "{}", result);
            assert_eq!(result["source_size"], json!([129, 131]));
            assert_eq!(result["baked_size"], json!([130, 132]));
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(result["video_base64"].as_str().unwrap())
                .unwrap();
            assert_eq!(
                result["sha256"],
                Sha256::digest(&bytes).iter().map(|byte| format!("{byte:02x}")).collect::<String>()
            );
            match format {
                Format::Mp4 => assert_eq!(&bytes[4..8], b"ftyp"),
                Format::Webm => assert_eq!(&bytes[..4], &[0x1a, 0x45, 0xdf, 0xa3]),
            };
            // The pinned viewer pack deliberately excludes ffprobe, so
            // verify actual decoded source frame PTS using the same encoder's
            // showinfo filter. This exercises real timestamp/container behavior.
            let readback = dir.path().join("decoded-timing.txt");
            let mut probe = command(&program);
            probe
                .current_dir(dir.path())
                .args([
                    "-hide_banner",
                    "-loglevel",
                    "info",
                    "-i",
                    &format!("video.{}", format.recorder().extension()),
                    "-vf",
                    "showinfo",
                    "-an",
                    "-f",
                    "null",
                    "-",
                ])
                .stdout(Stdio::null())
                .stderr(fs::File::create(&readback).unwrap());
            assert!(run(probe, Instant::now() + Duration::from_secs(10)).unwrap());
            let log = fs::read_to_string(readback).unwrap();
            assert!(
                log.lines().any(|line| line.contains("pts_time:") && line.contains("s:130x132")),
                "expected padded decoded dimensions"
            );
            let times = log
                .lines()
                .filter_map(|line| {
                    line.split_once("pts_time:")
                        .and_then(|(_, rest)| rest.split_whitespace().next())
                        .and_then(|v| v.parse::<f64>().ok())
                })
                .collect::<Vec<_>>();
            for expected in [0.0, 0.5, 0.7, 1.2, 1.5, 1.999] {
                assert!(
                    times.iter().any(|time| (*time - expected).abs() < 0.005),
                    "{} missing timestamp {expected}; decoded {times:?}",
                    format.mime()
                );
            }
            println!(
                "Verified actual {} encoder, bytes {}, decoded frame timestamps {times:?}",
                format.mime(),
                bytes.len()
            );
        }
    }
}
