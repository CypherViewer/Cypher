//! Portable export of an authorized bounded page, with a deliberately typed
//! privacy filter. No raw object IDs, free text, opaque metadata or paths.
use super::*;
use folderstorm_mcp_bridge::object_properties::{Observation, ValueKind, field_spec};
use serde::Deserialize;
use serde_json::Map;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Format {
    Archive,
    Jsonl,
    Csv,
}

pub(super) fn safe_field(path: &str) -> bool {
    field_spec(path).is_some_and(|spec| {
        matches!(
            spec.kind,
            ValueKind::Bool
                | ValueKind::Integer
                | ValueKind::Number
                | ValueKind::Vec2
                | ValueKind::Vec3
                | ValueKind::QuatXyzw
                | ValueKind::Rgba
        )
    })
}

pub(super) fn safe_observation(path: &str, value: &Value) -> Option<Value> {
    let spec = field_spec(path)?;
    if !safe_field(path) {
        return None;
    }
    let obs: Observation = serde_json::from_value(value.clone()).ok()?;
    let finite = |number: &Value| number.as_f64().is_some_and(f64::is_finite);
    let valid = |value: &Value| match spec.kind {
        ValueKind::Bool => value.is_boolean(),
        ValueKind::Integer => value.as_i64().is_some() || value.as_u64().is_some(),
        ValueKind::Number => finite(value),
        ValueKind::Vec2 | ValueKind::Vec3 | ValueKind::QuatXyzw | ValueKind::Rgba => {
            let len = match spec.kind {
                ValueKind::Vec2 => 2,
                ValueKind::Vec3 => 3,
                _ => 4,
            };
            value
                .as_array()
                .is_some_and(|values| values.len() == len && values.iter().all(finite))
        }
        _ => false,
    };
    let available = obs.availability == Availability::Available && obs.value.as_ref().is_some_and(valid);
    Some(
        json!({"availability":if available {obs.availability} else if obs.availability==Availability::Available {Availability::Unknown} else {obs.availability},
        "value":if available {obs.value} else {None},"units":spec.units,"source":if available {obs.source} else {None},"frame":if available {obs.frame} else {None},"freshness":obs.freshness}),
    )
}

fn csv_cell(value: &Value) -> String {
    let text = if value.is_null() {
        String::new()
    } else if let Some(s) = value.as_str() {
        s.to_owned()
    } else {
        value.to_string()
    };
    format!("\"{}\"", text.replace('"', "\"\""))
}

pub(super) fn encode(page: Value, format: Format, context: Value) -> std::io::Result<Value> {
    let retained_start = page["retained_start_us"].as_u64();
    if let Some(cutoff) = retained_start {
        // Context pages were assembled on the viewer thread, before the
        // worker opened the committed index. Never export details from an
        // elapsed interval the rolling store has since evicted.
        let expired = [
            (&context["markers"], "elapsed_us"),
            (&context["events"]["controls"]["events"], "elapsed_us"),
            (&context["events"]["script_diagnostics"]["events"], "elapsed_us"),
            (&context["camera"]["frames"], "requested_us"),
        ]
        .into_iter()
        .any(|(rows, time)| {
            rows.as_array()
                .is_some_and(|rows| rows.iter().any(|row| row[time].as_u64().is_some_and(|value| value < cutoff)))
        });
        if expired {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WouldBlock,
                "rolling cutoff advanced before export",
            ));
        }
    }
    let samples = page["samples"]
        .as_array()
        .ok_or_else(|| std::io::Error::other("missing export samples"))?;
    let mut rows = Vec::new();
    for sample in samples {
        let timing = &sample["timing"];
        let elapsed = timing["elapsed_us"]
            .as_u64()
            .ok_or_else(|| std::io::Error::other("missing sample time"))?;
        let sequence = timing["sequence"]
            .as_u64()
            .ok_or_else(|| std::io::Error::other("missing sample sequence"))?;
        let snapshot = &sample["snapshot"];
        let mut fields = Map::new();
        if let Some(values) = snapshot["fields"].as_object() {
            for (path, value) in values {
                if let Some(value) = safe_observation(path, value) {
                    fields.insert(path.clone(), value);
                }
            }
        }
        let mut faces = Map::new();
        if let Some(values) = snapshot["faces"].as_object() {
            for (face, values) in values {
                let Some(face_number) = face.parse::<u8>().ok().filter(|number| *number < 64) else {
                    continue;
                };
                if let Some(values) = values.as_object() {
                    let values: Map<String, Value> = values
                        .iter()
                        .filter_map(|(path, value)| safe_observation(path, value).map(|value| (path.clone(), value)))
                        .collect();
                    if !values.is_empty() {
                        faces.insert(face_number.to_string(), Value::Object(values));
                    }
                }
            }
        }
        let unavailable = serde_json::from_value::<Option<Availability>>(sample["unavailable"].clone()).unwrap_or(None);
        let mut row = json!({"elapsed_us":elapsed,"sequence":sequence,"scheduled_us":timing["scheduled_us"].as_u64(),
            "configuration_revision":timing["configuration_revision"].as_u64(),"missed_intervals":timing["missed_intervals"].as_u64(),
            "unavailable":unavailable,"fields":fields,"faces":faces});
        if let Ok(Some(event)) =
            serde_json::from_value::<Option<folderstorm_mcp_bridge::recording::SourceEvent>>(timing["source_event"].clone())
        {
            row["source_event"] = json!(event);
        }
        rows.push(row);
    }
    let mut manifest = json!({"schema_version":1,"format":"cypher_recording_page","context":context,
        "start_us":page["start_us"].as_u64(),"end_us":page["end_us"].as_u64(),"after_sequence":page["after_sequence"].as_u64(),
        "last_sequence":page["last_sequence"].as_u64(),"truncated":page["truncated"].as_bool(),"privacy":"typed_values_only"});
    if let Some(cutoff) = retained_start {
        manifest["retained_start_us"] = json!(cutoff);
    }
    let payload = match format {
        Format::Archive => serde_json::to_string(&json!({"manifest":manifest,"samples":rows})).map_err(std::io::Error::other)?,
        Format::Jsonl => {
            let mut text = serde_json::to_string(&json!({"manifest":manifest})).map_err(std::io::Error::other)?;
            text.push('\n');
            for row in &rows {
                text.push_str(&serde_json::to_string(row).map_err(std::io::Error::other)?);
                text.push('\n');
            }
            text
        }
        Format::Csv => {
            let event_column = rows.iter().any(|row| row.get("source_event").is_some());
            let mut text = String::from(
                "sequence,elapsed_us,face,field,availability,value,units,source,frame,configuration_revision,missed_intervals",
            );
            if event_column {
                text.push_str(",source_event");
            }
            text.push('\n');
            for row in &rows {
                let Some(fields) = row["fields"].as_object() else {
                    continue;
                };
                let empty = Map::new();
                let mut scopes = vec![(Value::Null, fields)];
                if let Some(faces) = row["faces"].as_object() {
                    for (face, values) in faces {
                        scopes.push((json!(face), values.as_object().unwrap_or(&empty)));
                    }
                }
                let mut count = 0;
                for (face, fields) in scopes {
                    for (path, obs) in fields {
                        let cells = [
                            row["sequence"].clone(),
                            row["elapsed_us"].clone(),
                            face.clone(),
                            json!(path),
                            obs["availability"].clone(),
                            obs["value"].clone(),
                            obs["units"].clone(),
                            obs["source"].clone(),
                            obs["frame"].clone(),
                            row["configuration_revision"].clone(),
                            row["missed_intervals"].clone(),
                        ];
                        text.push_str(&cells.iter().map(csv_cell).collect::<Vec<_>>().join(","));
                        if event_column {
                            text.push(',');
                            text.push_str(&csv_cell(&row["source_event"]));
                        }
                        text.push('\n');
                        count += 1;
                    }
                }
                if count == 0 {
                    let cells = [
                        row["sequence"].clone(),
                        row["elapsed_us"].clone(),
                        Value::Null,
                        Value::Null,
                        row["unavailable"].clone(),
                        Value::Null,
                        Value::Null,
                        Value::Null,
                        Value::Null,
                        row["configuration_revision"].clone(),
                        row["missed_intervals"].clone(),
                    ];
                    text.push_str(&cells.iter().map(csv_cell).collect::<Vec<_>>().join(","));
                    if event_column {
                        text.push(',');
                        text.push_str(&csv_cell(&row["source_event"]));
                    }
                    text.push('\n');
                }
            }
            text
        }
    };
    if matches!(format, Format::Archive) && payload.len() > super::archive::MAX_PAYLOAD_BYTES {
        return Err(std::io::Error::other("portable archive exceeds size limit; request a smaller page"));
    }
    let digest: String = Sha256::digest(payload.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(
        json!({"manifest":manifest,"format":match format {Format::Archive=>"archive",Format::Jsonl=>"jsonl",Format::Csv=>"csv"},
        "payload":payload,"sha256":digest,"next_after_sequence":page["next_after_sequence"].as_u64(),"samples":rows.len()}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use folderstorm_mcp_bridge::object_properties::{Freshness, Source};

    #[test]
    fn portable_export_removes_identity_nested_values_and_unknown_metadata() {
        let secret = "secret-token-uuid";
        let numeric = Observation::available(json!(1.25), Source::Received, Freshness::Cached, None);
        let mut corrupt = serde_json::to_value(&numeric).expect("observation");
        corrupt["value"] = json!({"nested":secret});
        let mut tagged = serde_json::to_value(&numeric).expect("observation");
        tagged["extra_private"] = json!(secret);
        let page = json!({"start_us":0,"end_us":1000,"samples":[{"timing":{"sequence":1,"elapsed_us":0,"track_id":secret},
            "snapshot":{"object_id":secret,"fields":{"motion.speed":tagged,"transform.position":corrupt,"object.name":{"value":secret}}}}]});
        for format in [Format::Archive, Format::Jsonl, Format::Csv] {
            let result = encode(page.clone(), format, json!({})).expect("export");
            let payload = result["payload"].as_str().expect("payload");
            assert!(!payload.contains(secret));
            let expected: String = Sha256::digest(payload.as_bytes())
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect();
            assert_eq!(result["sha256"], expected);
            assert!(payload.contains("1.25"));
            assert!(payload.contains("unknown"));
        }
    }
}
