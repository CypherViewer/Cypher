//! Numbered face edits on one previously selected prim. Only the scalar
//! controls leave Cypher. The full TE stays here and is rebuilt from the
//! live selection twice, at review and immediately before sending.
use super::{App, Focus, INVALID, LOCKED, Pending, ResultOf, STALE};
use crate::{
    build::edits::FLAGS_USE_PHYSICS,
    mcp_bridge::{building, objects},
};
use aurora_net::{NetCommand, build::BuildCmd};
use aurora_prim::te::{TextureFace, WATER_EXCLUSION_TEXTURE, pack_texture_entry};
use folderstorm_mcp_bridge::protocol::building::FACES_MAX;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(super) struct Revision {
    face: u8,
    count: usize,
    fingerprint: u64,
    token: Uuid,
    at: Instant,
    reviewed: Option<(Uuid, Value)>,
}

fn handle(v: &Value) -> ResultOf<Uuid> {
    v.as_str().and_then(|s| Uuid::parse_str(s).ok()).ok_or(STALE)
}

fn controls(face: &TextureFace) -> Value {
    let [r, g, b, _] = face.color.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    json!({"rgb":[r,g,b],"alpha":face.color[3],"fullbright":face.fullbright(),"glow":face.glow})
}

impl App {
    pub(super) fn hosted_face_count(&self, idx: usize) -> Option<usize> {
        let w = &self.world;
        let prim = w.objects.get(idx)?;
        if prim.visual_volume() != prim.volume {
            return None;
        }
        // A mesh may have fewer than eight material slots. Use native
        // BuildTool::refresh_selection_face_counts' loaded header count.
        let held = building::face_count(w, idx);
        let count = if let Some(mesh) = prim.volume.sculpt.filter(|s| s.is_mesh()) {
            self.scene.meshes.face_count(&mesh.texture)?
        } else {
            held
        };
        (count > 0 && count <= held && held <= FACES_MAX).then_some(count)
    }

    pub(super) fn hosted_face(&mut self, action: &str, args: &Value) -> ResultOf<Value> {
        let w = &self.world;
        let selection = self.host_build.selection(handle(&args["target"])?, w)?;
        let Focus::Object(selected) = &selection.focus else {
            return Err(STALE);
        };
        let (idx, _, _, editable) = self.hosted_part(selected)?;
        let count = self.hosted_face_count(idx).ok_or(STALE)?;
        let input = &args["input"];
        let face = input["face"]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .filter(|&n| usize::from(n) < count)
            .ok_or(INVALID)?;
        let prim = w.objects.get(idx).ok_or(STALE)?;
        let root = w.objects.get(self.hosted_root(selected)?).ok_or(STALE)?;
        if !editable || (root.update_flags | prim.update_flags) & FLAGS_USE_PHYSICS != 0 || root.position.distance(w.agent.position) > 256.0
        {
            return Err(LOCKED);
        }
        let owner = selected.properties.as_ref().ok_or(LOCKED)?.owner_id;
        let target = objects::hosted_build_target(w, prim.full_id, owner).map_err(|_| LOCKED)?;
        if target.idx != idx || target.root != selected.id {
            return Err(STALE);
        }
        let entry = prim.te.as_deref().ok_or(STALE)?;
        let current = entry.faces.get(usize::from(face)).ok_or(STALE)?;
        let pbr = crate::build::BuildTool::gltf_asset(w, idx, face).is_some();
        let water = current.texture == WATER_EXCLUSION_TEXTURE;
        let fingerprint = building::fingerprint(w, idx);
        if action == "face_read" {
            let token = Uuid::new_v4();
            let response = json!({"revision":token,"face":face,"count":count,"pbr":pbr,"water":water,
                "values":controls(current),"editable":!pbr && !water});
            self.host_build.selection.as_mut().ok_or(STALE)?.face = Some(Revision {
                face,
                count,
                fingerprint,
                token,
                at: Instant::now(),
                reviewed: None,
            });
            return Ok(response);
        }
        if water || pbr {
            return Err(LOCKED);
        }
        let revision = selection
            .face
            .as_ref()
            .filter(|r| r.face == face && r.count == count && r.fingerprint == fingerprint && r.at.elapsed() < Duration::from_secs(120))
            .ok_or(STALE)?;
        let changes = if action == "face_review" {
            if handle(&input["revision"])? != revision.token {
                return Err(STALE);
            }
            &args["changes"]
        } else {
            if args["enabled"] != true || input.as_object().is_none_or(|map| map.len() != 2) || args.get("changes").is_some() {
                return Err(INVALID);
            }
            let review = handle(&input["review"])?;
            &revision.reviewed.as_ref().filter(|(token, _)| *token == review).ok_or(STALE)?.1
        };
        let command = building::hosted_face_edit(w, &target, face, count, changes).map_err(|_| INVALID)?;
        let BuildCmd::SetTextures { texture_entry, .. } = &command else {
            return Err(INVALID);
        };
        if *texture_entry == pack_texture_entry(entry, count) {
            return Err("No change at simulator precision.");
        }
        if action == "face_review" {
            let packed = aurora_prim::parse_texture_entry(texture_entry).ok_or(INVALID)?;
            let next = packed.faces.get(usize::from(face)).ok_or(INVALID)?;
            let token = Uuid::new_v4();
            let result = json!({"review":token,"face":face,"before":controls(current),"after":controls(next)});
            let state = self.host_build.selection.as_mut().and_then(|s| s.face.as_mut()).ok_or(STALE)?;
            state.reviewed = Some((token, args["changes"].clone()));
            return Ok(result);
        }
        let receipt = Pending::Face {
            key: prim.key,
            id: prim.full_id,
            parent: prim.parent_id,
            count,
            expected: texture_entry.clone(),
        };
        self.send(NetCommand::Build(command));
        Ok(self.host_build.begin(self.world.agent_id, receipt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_build_face_controls_exclude_texture_and_material_ids() {
        let face = TextureFace {
            texture: Uuid::new_v4(),
            material_id: Uuid::new_v4(),
            color: [1.0, 0.5, 0.0, 0.25],
            bump_shiny_fullbright: 0xe0,
            glow: 0.5,
            ..TextureFace::default()
        };
        assert_eq!(
            controls(&face),
            json!({"rgb":[255,128,0],"alpha":0.25,"glow":0.5,"fullbright":true})
        );
    }
}
