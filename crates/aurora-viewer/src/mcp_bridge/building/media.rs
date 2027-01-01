//! Native ObjectMedia face edits with exact current capability data and
//! redacted readback. No media URL is returned to the assistant.
use super::*;
use crate::media::entry::{MediaEntry, media_version};

#[derive(Clone)]
pub(super) struct Readback {
    pub target: Target,
    pub tag: u64,
    pub faces: Vec<Option<MediaEntry>>,
}
impl std::fmt::Debug for Readback {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MediaReadback")
            .field("object", &self.target.object)
            .field("tag", &self.tag)
            .field("face_count", &self.faces.len())
            .finish()
    }
}

pub(super) fn redacted_faces(faces: &[Option<MediaEntry>]) -> Vec<Value> {
    faces
        .iter()
        .map(|face| {
            let Some(entry) = face else { return Value::Null };
            json!({
                "alt_image_enable":entry.alt_image_enable,"controls":entry.controls,
                "has_home_url":!entry.home_url.is_empty(),"has_current_url":!entry.current_url.is_empty(),
                "auto_loop":entry.auto_loop,"auto_play":entry.auto_play,"auto_scale":entry.auto_scale,"auto_zoom":entry.auto_zoom,
                "first_click_interact":entry.first_click_interact,"width_pixels":entry.width_pixels,"height_pixels":entry.height_pixels,
                "whitelist_enable":entry.whitelist_enable,"whitelist_count":entry.whitelist.len(),
                "perms_interact":entry.perms_interact,"perms_control":entry.perms_control
            })
        })
        .collect()
}

fn patch(entry: &mut MediaEntry, changes: &Map<String, Value>) -> Result<(), ToolError> {
    if changes.is_empty() {
        return Err(invalid("give at least one media setting"));
    }
    for (key, value) in changes {
        let boolean = || value.as_bool().ok_or_else(|| invalid("media setting requires boolean"));
        let integer = |max| {
            value
                .as_u64()
                .filter(|v| *v <= max)
                .ok_or_else(|| invalid("media integer out of range"))
        };
        match key.as_str() {
            "alt_image_enable" => entry.alt_image_enable = boolean()?,
            "auto_loop" => entry.auto_loop = boolean()?,
            "auto_play" => entry.auto_play = boolean()?,
            "auto_scale" => entry.auto_scale = boolean()?,
            "auto_zoom" => entry.auto_zoom = boolean()?,
            "first_click_interact" => entry.first_click_interact = boolean()?,
            "whitelist_enable" => entry.whitelist_enable = boolean()?,
            "controls" => entry.controls = integer(1)? as u8,
            "width_pixels" => entry.width_pixels = integer(2048)? as u16,
            "height_pixels" => entry.height_pixels = integer(2048)? as u16,
            "perms_interact" => entry.perms_interact = integer(7)? as u8,
            "perms_control" => entry.perms_control = integer(7)? as u8,
            "home_url" | "current_url" => {
                let url = value
                    .as_str()
                    .filter(|s| s.len() <= 2048 && !s.chars().any(char::is_control))
                    .filter(|s| s.is_empty() || *s == "about:blank" || s.starts_with("https://") || s.starts_with("http://"))
                    .ok_or_else(|| invalid("give an empty, HTTP(S), or about:blank media URL"))?;
                if key == "home_url" {
                    entry.home_url = url.into();
                } else {
                    entry.current_url = url.into();
                }
            }
            "whitelist" => {
                let list = value
                    .as_array()
                    .filter(|rows| rows.len() <= 64)
                    .ok_or_else(|| invalid("media whitelist must have at most 64 entries"))?;
                entry.whitelist = list
                    .iter()
                    .map(|v| {
                        v.as_str()
                            .filter(|s| !s.is_empty() && s.len() <= 256 && !s.chars().any(char::is_control))
                            .map(str::to_owned)
                            .ok_or_else(|| invalid("invalid media whitelist entry"))
                    })
                    .collect::<Result<_, _>>()?;
            }
            _ => return Err(invalid("unknown media setting")),
        }
    }
    Ok(())
}

impl Building {
    pub(super) fn plan_media(
        &self,
        args: &Map<String, Value>,
        objects: &Objects,
        cx: &Ctx,
        now: Instant,
        at_send: bool,
    ) -> Result<Planned, ToolError> {
        if args.len() != 4 {
            return Err(invalid("Media edit requires object_id, revision, action and value"));
        }
        let world = world(cx)?;
        let target = self.editable(objects, cx, args, now, at_send, EditAuthority::Modify)?;
        let props = objects
            .permissions(target.object)
            .ok_or_else(|| stale("read build_object_get with permissions and media enabled"))?;
        let revision = text(args, "revision")?;
        if !self
            .revisions
            .iter()
            .any(|r| r.id == revision && r.permissions == Some(PermissionStamp::from_props(props)))
        {
            return Err(stale("request fresh permissions and media"));
        }
        let value = known(&args["value"], &["media_revision", "face", "changes", "remove"])?;
        let native = world.objects.get(target.idx).ok_or_else(|| stale("object left region"))?;
        let (media_tag, data) = objects
            .media_baseline(&target, now)
            .ok_or_else(|| stale("request fresh media settings"))?;
        let supplied = text(value, "media_revision")?;
        if supplied != format!("media-{media_tag}") || media_version(&native.media_url).is_some_and(|v| v != data.version) {
            return Err(stale("media changed since read"));
        }
        let count = face_count(world, target.idx);
        let face = value
            .get("face")
            .and_then(Value::as_u64)
            .and_then(|v| usize::try_from(v).ok())
            .filter(|face| *face < count)
            .ok_or_else(|| invalid("give an observed prim face"))?;
        if data.faces.len() > count || count > 64 {
            return Err(stale("media face topology changed"));
        }
        let mut faces = data.faces.clone();
        faces.resize(count, None);
        match (value.get("changes"), value.get("remove")) {
            (Some(changes), None) => {
                let changes = changes.as_object().ok_or_else(|| invalid("give media setting changes"))?;
                let entry = faces[face].get_or_insert_with(MediaEntry::default);
                patch(entry, changes)?;
            }
            (None, Some(remove)) if remove == true => faces[face] = None,
            _ => return Err(invalid("choose changes or remove=true")),
        }
        let tag = super::super::objects::next_media_tag();
        let body = llsd_map! {"verb"=>"UPDATE","object_id"=>target.object,"object_media_data"=>Llsd::Array(faces.iter().map(|face|face.as_ref().map_or(Llsd::Undef,MediaEntry::to_llsd)).collect())};
        let command = BuildCmd::Cap {
            handle: target.handle,
            cap: "ObjectMedia".into(),
            put: false,
            body,
            tag,
        };
        if !world.rlva_can_edit(target.idx) {
            return Err(not_allowed("RLVa refuses media change"));
        }
        let summary = aurora_i18n::tr!(
            "fs-mcp-ask-build-edit",
            object = label(world, &props.name),
            action = "media".to_owned()
        );
        Ok(build_work(
            Send {
                tool: EDIT,
                object: target.object,
                command,
                followups: Vec::new(),
                expect: Expect::Media(Readback {
                    target: target.clone(),
                    tag,
                    faces: faces.clone(),
                }),
            },
            summary.to_string(),
            json!({"object_id":target.object,"face":face,"media":redacted_faces(&faces)[face]}),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn media_patches_preserve_unrequested_fields_and_redact_urls() {
        let mut entry = MediaEntry {
            home_url: "https://example.invalid/private".into(),
            width_pixels: 640,
            ..MediaEntry::default()
        };
        let changes = json!({"auto_play":true,"perms_control":1});
        patch(&mut entry, changes.as_object().expect("map")).expect("valid settings");
        assert!(entry.auto_play);
        assert_eq!(entry.width_pixels, 640);
        assert_eq!(entry.home_url, "https://example.invalid/private");
        let response = redacted_faces(&[Some(entry.clone()), None]);
        assert_eq!(response[0]["has_home_url"], true);
        assert!(!response[0].to_string().contains("example.invalid"));
        assert!(response[1].is_null());
        assert!(patch(&mut entry, json!({"width_pixels":2049}).as_object().expect("map")).is_err());
        assert!(patch(&mut entry, json!({"home_url":"file:///private"}).as_object().expect("map")).is_err());
    }
}
