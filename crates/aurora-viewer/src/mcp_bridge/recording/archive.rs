//! Reopen bounded portable recording pages without accessing the original
//! viewer session, world objects, disk paths or external resources.
use super::{export::safe_observation, *};
use base64::Engine as _;
use folderstorm_mcp_bridge::recording::{MAX_DURATION_MS, Severity};
use serde::Serialize;
use serde_json::Map;
use sha2::{Digest, Sha256};

const MAX_ARCHIVES: usize = 4;
const MAX_PAYLOAD_BYTES: usize = 512 * 1024;
const MAX_ROWS: usize = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    manifest: Header,
    samples: Vec<Row>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    schema_version: u32,
    format: String,
    context: Context,
    start_us: u64,
    end_us: u64,
    after_sequence: Option<u64>,
    last_sequence: Option<u64>,
    truncated: bool,
    privacy: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Context {
    cadence: Cadence,
    faces: Vec<u8>,
    fields: Vec<String>,
    markers: Vec<Marker>,
    viewer_version: String,
    camera: Option<PortableCameraPage>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortableCameraPage {
    frames: Vec<PortableFrame>,
    truncated: bool,
    next_after_sequence: Option<u64>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortableFrame {
    sequence: u64,
    #[serde(default = "default_view_index")]
    view_index: u8,
    scheduled_us: u64,
    requested_us: u64,
    readback_us: Option<u64>,
    completed_us: Option<u64>,
    pose: Option<PortablePose>,
    size: Option<[u32; 2]>,
    has_image: bool,
    jpeg_base64: Option<String>,
    dropped_reason: Option<String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PortablePose {
    position: [f32; 3],
    focus: [f32; 3],
    up: [f32; 3],
    fov_degrees: f32,
}
fn default_view_index() -> u8 {
    1
}
impl PortableCameraPage {
    fn validate(&self, start: u64, end: u64) -> Result<(), ToolError> {
        if self.frames.len() > 4 || self.truncated != self.next_after_sequence.is_some() {
            return Err(invalid("invalid camera archive page"));
        }
        let mut prior = 0;
        for frame in &self.frames {
            if frame.sequence <= prior
                || !(1..=2).contains(&frame.view_index)
                || !(start..=end).contains(&frame.requested_us)
                || frame.scheduled_us > frame.requested_us
                || frame.readback_us.is_some_and(|time| time < frame.requested_us)
                || frame
                    .completed_us
                    .is_some_and(|time| time < frame.readback_us.unwrap_or(frame.requested_us))
                || frame.dropped_reason.as_ref().is_some_and(|reason| {
                    reason.len() > 64 || !reason.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"_-".contains(&byte))
                })
            {
                return Err(invalid("invalid camera frame timestamp or status"));
            }
            prior = frame.sequence;
            if let Some(pose) = &frame.pose
                && (!pose.position.iter().chain(&pose.focus).chain(&pose.up).all(|v| v.is_finite())
                    || !(5.0..=120.0).contains(&pose.fov_degrees))
            {
                return Err(invalid("invalid camera pose"));
            }
            if let Some(size) = frame.size
                && size.iter().any(|edge| !(128..=512).contains(edge))
            {
                return Err(invalid("invalid camera frame dimensions"));
            }
            if frame.has_image
                && (frame.pose.is_none()
                    || frame.size.is_none()
                    || frame.readback_us.is_none()
                    || frame.completed_us.is_none()
                    || frame.dropped_reason.is_some())
            {
                return Err(invalid("image metadata incomplete"));
            }
            if let Some(encoded) = &frame.jpeg_base64 {
                if !frame.has_image || encoded.len() > 256 * 1024 {
                    return Err(invalid("camera image exceeds archive budget"));
                }
                let image = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|_| invalid("malformed camera image encoding"))?;
                let dimensions = image::ImageReader::with_format(std::io::Cursor::new(&image), image::ImageFormat::Jpeg)
                    .into_dimensions()
                    .map_err(|_| invalid("malformed camera JPEG"))?;
                if frame.size != Some([dimensions.0, dimensions.1]) {
                    return Err(invalid("camera JPEG size does not match metadata"));
                }
                image::load_from_memory_with_format(&image, image::ImageFormat::Jpeg).map_err(|_| invalid("invalid camera JPEG pixels"))?;
            }
        }
        if self.next_after_sequence.is_some_and(|sequence| sequence != prior) {
            return Err(invalid("camera archive cursor mismatch"));
        }
        Ok(())
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Marker {
    sequence: u64,
    elapsed_us: u64,
    submitted_us: u64,
    has_exclusion: bool,
    severity: Severity,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    elapsed_us: u64,
    sequence: u64,
    scheduled_us: Option<u64>,
    configuration_revision: Option<u64>,
    missed_intervals: Option<u64>,
    unavailable: Option<Availability>,
    fields: Map<String, Value>,
    faces: BTreeMap<String, Map<String, Value>>,
}

fn validated(payload: &str, sha256: &str) -> Result<Value, ToolError> {
    if payload.is_empty() || payload.len() > MAX_PAYLOAD_BYTES || sha256.len() != 64 {
        return Err(invalid("archive payload or integrity size outside limits"));
    }
    let digest: String = Sha256::digest(payload.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if sha256 != digest {
        return Err(err(ErrorCode::Conflict, "archive integrity mismatch"));
    }
    let archive: Archive = serde_json::from_str(payload).map_err(|_| invalid("invalid portable archive structure"))?;
    let h = &archive.manifest;
    let c = &h.context;
    if h.schema_version != 1
        || h.format != "cypher_recording_page"
        || h.privacy != "typed_values_only"
        || h.start_us > h.end_us
        || h.end_us > MAX_DURATION_MS * 1000
        || archive.samples.len() > MAX_ROWS
        || c.fields.is_empty()
        || c.fields.len() > recording::MAX_FIELDS
        || c.faces.len() > recording::MAX_FACES
        || c.markers.len() > recording::MAX_MARKERS
        || c.cadence.interval_us().is_err()
        || c.viewer_version.len() > 128
        || !c.viewer_version.bytes().all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b))
    {
        return Err(invalid("unsupported portable archive header or limits"));
    }
    let mut names = std::collections::HashSet::new();
    if c.fields.iter().any(|path| !super::export::safe_field(path) || !names.insert(path))
        || c.faces.iter().any(|face| *face >= 64)
        || c.faces.iter().collect::<std::collections::HashSet<_>>().len() != c.faces.len()
    {
        return Err(invalid("invalid archive field or face selection"));
    }
    let mut marker_sequences = std::collections::HashSet::new();
    if c.markers.iter().any(|m| {
        m.sequence == 0
            || !marker_sequences.insert(m.sequence)
            || m.elapsed_us < h.start_us
            || m.elapsed_us > h.end_us
            || m.submitted_us < m.elapsed_us
            || m.submitted_us > MAX_DURATION_MS * 1000
    }) {
        return Err(invalid("invalid anonymous marker timing"));
    }
    let mut previous_sequence = h.after_sequence.unwrap_or(0);
    let mut previous_time = h.start_us;
    let mut samples = Vec::new();
    for row in archive.samples {
        if row.sequence <= previous_sequence
            || row.elapsed_us < previous_time
            || row.elapsed_us > h.end_us
            || row.scheduled_us.is_some_and(|t| t > row.elapsed_us)
            || row.configuration_revision == Some(0)
        {
            return Err(invalid("invalid archive sample timing or sequence"));
        }
        let validate_fields = |fields: &Map<String, Value>, face: bool| -> Result<Map<String, Value>, ToolError> {
            let mut checked = Map::new();
            for (name, value) in fields {
                if !c.fields.contains(name)
                    || folderstorm_mcp_bridge::object_properties::field_spec(name).is_none_or(|spec| spec.face != face)
                {
                    return Err(invalid("unexpected archive field"));
                }
                let normalized = safe_observation(name, value).ok_or_else(|| invalid("invalid archive observation"))?;
                if &normalized != value {
                    return Err(invalid("archive contains invalid or unexpected observation data"));
                }
                checked.insert(name.clone(), normalized);
            }
            Ok(checked)
        };
        let fields = validate_fields(&row.fields, false)?;
        let mut faces = Map::new();
        for (key, values) in &row.faces {
            let face = key.parse::<u8>().map_err(|_| invalid("invalid archive face"))?;
            if !c.faces.contains(&face) || face.to_string() != *key {
                return Err(invalid("unexpected archive face"));
            }
            faces.insert(key.clone(), json!(validate_fields(values, true)?));
        }
        if row.unavailable.is_some() && (!fields.is_empty() || !faces.is_empty()) {
            return Err(invalid("unavailable sample contains observations"));
        }
        previous_sequence = row.sequence;
        previous_time = row.elapsed_us;
        samples.push(json!({"sequence":row.sequence,"elapsed_us":row.elapsed_us,"scheduled_us":row.scheduled_us,"configuration_revision":row.configuration_revision,"missed_intervals":row.missed_intervals,"unavailable":row.unavailable,"fields":fields,"faces":faces}));
    }
    if !samples.is_empty() && h.last_sequence != Some(previous_sequence) {
        return Err(invalid("archive page cursor mismatch"));
    }
    if let Some(camera) = &c.camera {
        camera.validate(h.start_us, h.end_us)?;
    }
    let markers:Vec<_>=c.markers.iter().map(|m|json!({"sequence":m.sequence,"elapsed_us":m.elapsed_us,"submitted_us":m.submitted_us,"has_exclusion":m.has_exclusion,"severity":m.severity})).collect();
    let mut result = json!({"manifest":{"schema_version":1,"format":"cypher_recording_page","context":{"cadence":c.cadence,"faces":c.faces,"fields":c.fields,"markers":markers,"viewer_version":c.viewer_version},"start_us":h.start_us,"end_us":h.end_us,"after_sequence":h.after_sequence,"last_sequence":h.last_sequence,"truncated":h.truncated,"privacy":"typed_values_only"},"samples":samples,"sha256":digest});
    if let Some(camera) = &c.camera {
        result["manifest"]["context"]["camera"] = json!(camera);
    }
    Ok(result)
}

impl Recordings {
    pub(super) fn archive_call(&mut self, args: &Value, cx: &Ctx) -> Result<Value, ToolError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Args {
            viewer_session: String,
            action: String,
            payload: Option<String>,
            sha256: Option<String>,
            archive_id: Option<String>,
        }
        let request: Args = decode(args)?;
        session(cx, &request.viewer_session)?;
        match request.action.as_str() {
            "open" => {
                let value = validated(
                    request.payload.as_deref().ok_or_else(|| invalid("payload required"))?,
                    request.sha256.as_deref().ok_or_else(|| invalid("sha256 required"))?,
                )?;
                if self.archives.len() >= MAX_ARCHIVES {
                    return Err(err(ErrorCode::Busy, "close a portable archive first"));
                }
                let id = receipts::new_operation_id()
                    .map_err(|_| err(ErrorCode::Internal, "cannot allocate archive id"))?
                    .replacen("op-", "arc-", 1);
                self.archives.insert(id.clone(), value.clone());
                Ok(json!({"archive_id":id,"archive":value,"historical":true,"world_objects_bound":false}))
            }
            "get" => {
                let id = request.archive_id.ok_or_else(|| invalid("archive_id required"))?;
                let value = self.archives.get(&id).ok_or_else(|| err(ErrorCode::NotFound, "archive not open"))?;
                Ok(json!({"archive_id":id,"archive":value,"historical":true,"world_objects_bound":false}))
            }
            "close" => {
                let id = request.archive_id.ok_or_else(|| invalid("archive_id required"))?;
                if self.replay.as_ref().is_some_and(|replay| replay.references(&id)) {
                    self.replay = None;
                }
                if self.archives.remove(&id).is_none() {
                    return Err(err(ErrorCode::NotFound, "archive not open"));
                }
                Ok(json!({"archive_id":id,"closed":true}))
            }
            _ => Err(invalid("unknown archive action")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_camera_page_checks_image_dimensions_and_preserves_timing() {
        use image::ExtendedColorType;
        use image::codecs::jpeg::JpegEncoder;
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .encode(&vec![90; 128 * 128 * 3], 128, 128, ExtendedColorType::Rgb8)
            .expect("synthetic JPEG");
        let encoded = base64::engine::general_purpose::STANDARD.encode(jpeg);
        let data = json!({"frames":[{"sequence":1,"scheduled_us":0,"requested_us":10,"readback_us":20,"completed_us":25,"pose":{"position":[1.0,2.0,3.0],"focus":[1.0,2.0,0.0],"up":[0.0,1.0,0.0],"fov_degrees":55.0},"size":[128,128],"has_image":true,"jpeg_base64":encoded,"dropped_reason":null}],"truncated":false,"next_after_sequence":null});
        let page: PortableCameraPage = serde_json::from_value(data.clone()).expect("page");
        page.validate(0, 100).expect("valid JPEG and pose");
        let mut normalized = data;
        normalized["frames"][0]["view_index"] = json!(1);
        assert_eq!(serde_json::to_value(&page).expect("legacy single-view normalization"), normalized);
        normalized["frames"][0]["view_index"] = json!(2);
        let page: PortableCameraPage = serde_json::from_value(normalized.clone()).expect("second view");
        page.validate(0, 100).expect("valid second-view frame");
        assert_eq!(serde_json::to_value(&page).expect("second-view roundtrip"), normalized);
        let mut bad = normalized.clone();
        bad["frames"][0]["view_index"] = json!(3);
        let page: PortableCameraPage = serde_json::from_value(bad).expect("typed page");
        assert!(page.validate(0, 100).is_err());
        let mut bad = normalized;
        bad["frames"][0]["size"] = json!([256, 256]);
        let page: PortableCameraPage = serde_json::from_value(bad).expect("typed page");
        assert!(page.validate(0, 100).is_err());
    }

    #[test]
    fn portable_page_validates_hash_schema_and_typed_values() {
        let mut archive = json!({"manifest":{"schema_version":1,"format":"cypher_recording_page","privacy":"typed_values_only","start_us":0,"end_us":200000,"after_sequence":null,"last_sequence":1,"truncated":false,"context":{"cadence":{"mode":"hz","hz":5},"faces":[],"fields":["motion.speed"],"markers":[{"sequence":1,"elapsed_us":0,"submitted_us":1000,"has_exclusion":false,"severity":"info"}],"viewer_version":"0.1.0"}},"samples":[{"elapsed_us":0,"sequence":1,"scheduled_us":0,"configuration_revision":1,"missed_intervals":0,"unavailable":null,"fields":{"motion.speed":{"availability":"available","value":1.0,"units":"m/s","source":"calculated","frame":null,"freshness":"cached"}},"faces":{}}]});
        let encode = |value: &Value| {
            let payload = value.to_string();
            let sha = Sha256::digest(payload.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            (payload, sha)
        };
        let (payload, sha) = encode(&archive);
        let reopened = validated(&payload, &sha).expect("archive");
        assert_eq!(reopened["samples"], archive["samples"]);
        assert_eq!(
            reopened["manifest"]["context"]["markers"],
            archive["manifest"]["context"]["markers"]
        );
        assert!(validated(&payload, &"0".repeat(64)).is_err());
        archive["samples"][0]["fields"]["motion.speed"]["value"] = json!({"private":"opaque"});
        let (payload, sha) = encode(&archive);
        assert!(validated(&payload, &sha).is_err());
    }
}
