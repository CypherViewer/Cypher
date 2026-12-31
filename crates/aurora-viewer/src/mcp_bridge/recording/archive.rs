//! Reopen bounded portable recording pages without accessing the original
//! viewer session, world objects, disk paths or external resources.
use super::{export::safe_observation, *};
use folderstorm_mcp_bridge::recording::{MAX_DURATION_MS, Severity};
use serde_json::Map;
use sha2::{Digest, Sha256};

const MAX_ARCHIVES: usize = 4;
pub(super) const MAX_PAYLOAD_BYTES: usize = 512 * 1024;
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
    events: Option<super::portable_events::PortableEvents>,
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
    if let Some(events) = &c.events {
        events.validate(h.start_us, h.end_us)?;
    }
    let markers:Vec<_>=c.markers.iter().map(|m|json!({"sequence":m.sequence,"elapsed_us":m.elapsed_us,"submitted_us":m.submitted_us,"has_exclusion":m.has_exclusion,"severity":m.severity})).collect();
    let mut result = json!({"manifest":{"schema_version":1,"format":"cypher_recording_page","context":{"cadence":c.cadence,"faces":c.faces,"fields":c.fields,"markers":markers,"viewer_version":c.viewer_version},"start_us":h.start_us,"end_us":h.end_us,"after_sequence":h.after_sequence,"last_sequence":h.last_sequence,"truncated":h.truncated,"privacy":"typed_values_only"},"samples":samples,"sha256":digest});
    if let Some(events) = &c.events {
        result["manifest"]["context"]["events"] = json!(events);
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
        use super::super::portable_events::{Diagnostic, EventPage, PortableEvents, Source};
        use folderstorm_mcp_bridge::recording::{ControlEvent, ControlState, ScriptDiagnostic, ScriptDiagnosticEvent};
        let diagnostic = ScriptDiagnostic::parse(r#"CYPHER_DIAG_V1 {"version":1,"link_number":1,"source_sequence":5,"source_clock_us":1200,"metric":"tick_interval","unit":"microseconds","value":100}"#).expect("typed source");
        let event = ScriptDiagnosticEvent {
            sequence: 2,
            elapsed_us: 1000,
            object_id: "secret-object-uuid".into(),
            diagnostic,
            missing_source_sequences: Some(1),
            sequence_nonmonotonic: false,
            source_clock_regressed: false,
            feed_lines_lost_before: 0,
        };
        archive["manifest"]["context"]["events"] = json!(PortableEvents {
            controls: EventPage::collect(
                Source::PreparedAgentUpdate,
                true,
                0,
                (1..=17).map(|sequence| ControlEvent {
                    sequence,
                    elapsed_us: sequence * 1000,
                    state: ControlState::default()
                }),
                |event| event.sequence
            ),
            script_diagnostics: EventPage::collect(
                Source::ScriptReported,
                true,
                0,
                std::iter::once(Diagnostic::from_event(&event)),
                Diagnostic::sequence
            ),
        });
        let (payload, sha) = encode(&archive);
        assert!(!payload.contains("secret-object-uuid"));
        let imported = validated(&payload, &sha).expect("anonymous portable events");
        let events = &imported["manifest"]["context"]["events"];
        assert_eq!(events["controls"]["events"].as_array().expect("control rows").len(), 16);
        assert_eq!(events["controls"]["next_after_sequence"], 16);
        assert_eq!(events["script_diagnostics"]["events"][0]["diagnostic"]["source_sequence"], 5);
        assert_eq!(events["script_diagnostics"]["events"][0]["missing_source_sequences"], 1);
        assert_eq!(events, &archive["manifest"]["context"]["events"]);
        let mut forged = archive.clone();
        forged["manifest"]["context"]["events"]["script_diagnostics"]["events"][0]["object_id"] = json!("private");
        let (payload, sha) = encode(&forged);
        assert!(validated(&payload, &sha).is_err());
        let mut forged = archive.clone();
        forged["manifest"]["context"]["events"]["controls"]["events"][0]["state"]["raw_text"] = json!("private");
        let (payload, sha) = encode(&forged);
        assert!(validated(&payload, &sha).is_err());
        let mut forged = archive.clone();
        forged["manifest"]["context"]["events"]["controls"]["events"][1]["sequence"] = json!(1);
        let (payload, sha) = encode(&forged);
        assert!(validated(&payload, &sha).is_err());
        let mut forged = archive.clone();
        forged["manifest"]["context"]["events"]["script_diagnostics"]["events"][0]["diagnostic"]["unit"] = json!("newtons");
        let (payload, sha) = encode(&forged);
        assert!(validated(&payload, &sha).is_err());

        archive["samples"][0]["fields"]["motion.speed"]["value"] = json!({"private":"opaque"});
        let (payload, sha) = encode(&archive);
        assert!(validated(&payload, &sha).is_err());
    }
}
