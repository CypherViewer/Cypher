//! Folderstorm: the local assistant's changes run here, through the paths
//! the inventory window and Appearance use for the same click
//! (folderstorm/plans/mcp.md, "Phase 2"). The calls themselves wait in
//! `mcp_bridge`; this file only reaches the app's state.
//!
//! Phase 3: the camera moves as `pstcampos` and Escape move it, a picture
//! is a photo job of its own (`Purpose::Assistant`), and a thumbnail is the
//! Outfit Gallery's Take snapshot (`outfit_snapshot`).
//!
//! Phase 3, part 4: a move is the viewer's own autopilot (as the double
//! click on the ground and Go to start it), take-off and landing the Fly
//! button, a teleport the double-click teleport's `request_user_teleport`.

use super::*;
use crate::mcp_bridge::camera::{self, Move, Pose, Skeleton, Stage};
use crate::mcp_bridge::studio::PhotoStep;
use crate::mcp_bridge::{self, View, changes::Work, navigation};
use folderstorm_mcp_bridge::server::Pending;
use folderstorm_mcp_bridge::{ErrorCode, ToolError};
use uuid::Uuid;

impl App {
    fn local_assistant_view(&self) -> View<'_> {
        View {
            legacy_textures: &self.scene.textures,
            world: &self.world,
            recording_scene: Some(&self.scene),
            demo: self.demo,
            protected: &self.settings.inventory.protected,
            // as RLVa reads it (app/rlva.rs): the outfit write, then its
            // detaches
            appearance_busy: self.appearance_ui.pending.is_some() || self.world.rlva_detach_in_flight(Instant::now()),
            stage: Stage {
                in_world: matches!(self.screen, Screen::World),
                camera_locked: camera::rlva_locked(&self.world.rlva),
                avatar: self.world.main_origin().map(|_| self.world.agent.position),
                // as far as a camera preset fixed in the world may be
                reach: self.settings.draw_distance.max(64.0),
            },
            camera: Pose {
                position: self.camera.position,
                target: self.camera.target,
                fov: self.camera.fov_y,
            },
            // phase 3, part 3: only what the viewer already holds, never fetched for it
            object_props: vec![self.area_search_feed.props(), &self.interactions.props, &self.build.props],
            sounds: Some(&self.scene.sounds.history),
            // phase 3, part 4: what the viewer itself does with the avatar
            navigation: crate::mcp_bridge::navigation::Native {
                pilot: self.autopilot.is_some(),
                mouselook: self.camera.mouselook(),
                blocks_walk: self.native_anchor.blocks_walk(self.world.agent.seated, self.world.agent.ground_sit),
                focused: self.mcp_input_focused(),
                background_input_available: self.mcp_background_input_available(),
                pointer: self.gfx.as_ref().map(|gfx| {
                    let (width, height) = gfx.renderer.size();
                    navigation::Pointer {
                        pixels: [self.cursor_pos.0.round() as i32, self.cursor_pos.1.round() as i32],
                        viewport: [width, height],
                        over_ui: self.ui_takes_pointer(),
                        assistant_buttons: self.assistant_button_levels(),
                        right_orbit: self.right_drag && self.right_gesture.orbit,
                        mouselook_zoom: self.camera.mouselook_zoom_held(),
                    }
                }),
            },
            content_open: self.local_assistant_open_documents(),
            // Folderstorm: the gestures and the pose library (mcp-gestures.md)
            avatar: mcp_bridge::gestures::Avatar {
                gestures: Some(&self.gesture_state.manager),
                failures: Some(self.assistant_gesture_failures()),
                chat_commands: Some(&self.settings.chat_commands),
                poses: (!self.world.agent_id.is_nil()).then(|| crate::settings::account_dir(&self.world.agent_id).join("poses")),
            },
            // Folderstorm: the account's prices and balance (mcp-uploads.md)
            uploads: mcp_bridge::uploads::Account {
                prices: self.photo_prices(),
                balance: self.world.balance,
                sound_limit: self.imports.sound_limit,
                texture: self.settings.imports.texture(),
            },
        }
    }

    /// Folderstorm: the items open in the notecard window (the inventory's
    /// own preview or a document window) or in the script editor: content
    /// saves leave them to the user (mcp-content.md). A script editor on a
    /// script inside an object counts too (its task item id): task script
    /// saves leave it to the user (mcp-task-scripts.md).
    fn local_assistant_open_documents(&self) -> std::collections::HashSet<Uuid> {
        let inventory = &self.inventory_ui;
        inventory
            .preview
            .into_iter()
            .chain(inventory.windows.iter().filter_map(|w| w.state.preview))
            .chain(self.script_editors.documents.iter().map(|e| e.target.item))
            .collect()
    }

    /// Once per frame: the bridge's calls, then the changes due now.
    pub(super) fn local_assistant_frame(&mut self) {
        self.world.legacy_materials = self.scene.legacy_mats.shared_ready();
        self.assistant_release_due();
        if !self.in_world() {
            mcp_bridge::held_input_cancel("world_unavailable");
            self.assistant_cancel_mouse();
        } else if (mcp_bridge::held_input_active() || mcp_bridge::automation_mode().foreground_rendering)
            && !self.mcp_input_focused()
            && !self.mcp_background_input_available()
        {
            mcp_bridge::held_input_cancel("background_input_unavailable");
            mcp_bridge::set_automation_mode(None, Some(false));
            self.assistant_cancel_mouse();
        }
        // Folderstorm: content editing: the demo's fixtures, and the scripts
        // the assistant saved (their new asset held on the inventory)
        if self.demo
            && mcp_bridge::content::demo::wanted()
            && !self.world.inventory.root.is_nil()
            && !self.world.inventory.items.contains_key(&mcp_bridge::content::demo::NOTES)
        {
            let (documents, sources) = mcp_bridge::content::demo::seed(&mut self.world.inventory, self.world.agent_id);
            self.demo_documents.extend(documents);
            for (item, source) in sources {
                let target = aurora_net::scripts::ScriptTarget { object: Uuid::nil(), item };
                self.demo_script_sources.insert(target, source);
            }
        }
        // the upload's new asset is authoritative, as the Legacy Viewer
        // takes it (LLBufferedAssetUploadInfo::finishUpload): no item read
        // after the save, whose answer may still carry the old asset
        mcp_bridge::content_hold(&mut self.world.inventory);
        // Folderstorm: the upload demo pays from a demo balance (mcp-uploads.md)
        if self.demo && mcp_bridge::uploads::demo::wanted() && self.world.balance.is_none() {
            self.world.balance = Some(500);
        }
        #[cfg(all(target_os = "linux", feature = "cypher-host"))]
        let restricted_host = self.hosted.is_some() && self.settings.rlva_enabled;
        #[cfg(not(all(target_os = "linux", feature = "cypher-host")))]
        let restricted_host = false;
        let runs = mcp_bridge::frame(&self.settings.local_assistant, &self.local_assistant_view(), restricted_host);
        #[cfg(all(target_os = "linux", feature = "cypher-host"))]
        self.poll_assistant_routes();
        for call in runs {
            if call.tool == folderstorm_mcp_bridge::protocol::preferences::ROUTES {
                #[cfg(all(target_os = "linux", feature = "cypher-host"))]
                self.assistant_routes(call);
                #[cfg(not(all(target_os = "linux", feature = "cypher-host")))]
                call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "Saved routes require a hosted session")));
                continue;
            }
            if matches!(
                call.tool.as_str(),
                folderstorm_mcp_bridge::protocol::preferences::LIST | folderstorm_mcp_bridge::protocol::preferences::OPEN
            ) {
                let result = self.assistant_window(&call);
                call.answer(result);
                continue;
            }
            if matches!(
                call.tool.as_str(),
                folderstorm_mcp_bridge::protocol::preferences::GET | folderstorm_mcp_bridge::protocol::preferences::SET
            ) {
                let result = self.assistant_preferences(&call);
                call.answer(result);
                continue;
            }
            if call.tool == "viewer_shutdown" {
                if self.wearable_ui.suspended_for_shape
                    || self
                        .wearable_ui
                        .draft
                        .as_ref()
                        .is_some_and(|draft| draft.pending.is_some() || draft.dirty())
                    || self.script_editors.exit_blocked()
                    || self.texture_library.exit_blocked()
                {
                    call.answer(Err(ToolError::new(ErrorCode::Busy, "Unsaved editor changes prevent shutdown")));
                    continue;
                }
                self.confirm_exit(ui::exit::Action::Quit);
                if self.exit_prompt.quitting() {
                    call.answer(Ok(serde_json::json!({"state": "shutting_down"})));
                } else {
                    call.answer(Err(ToolError::new(ErrorCode::Busy, "Unsaved editor changes prevent shutdown")));
                }
            } else {
                self.local_assistant_run(call);
            }
        }
        // Folderstorm: the upload run's folders, files and picture (mcp-uploads.md)
        for act in mcp_bridge::upload_acts() {
            self.local_assistant_upload(act);
        }
        // inventory_landmark: the landmark cache asks for what it lacks
        for asset in mcp_bridge::wanted_landmarks() {
            self.world.landmarks.resolve(asset);
        }
        // Folderstorm: inventory_content_get: the text, as the editors ask for it
        for fetch in mcp_bridge::wanted_content() {
            self.local_assistant_fetch(fetch);
        }
        // Folderstorm: an object's properties and contents (mcp-objects.md)
        for want in mcp_bridge::object_wants() {
            self.local_assistant_object_want(want);
        }
        for command in mcp_bridge::physics_wants() {
            self.send(NetCommand::Build(command));
        }
        // Folderstorm: scripts inside objects (mcp-task-scripts.md)
        self.local_assistant_task_script_frame();
        // Folderstorm: the test run's steps (mcp-script-testing.md)
        for (token, send) in mcp_bridge::script_test_sends() {
            let result = self.local_assistant_interaction(&send).map_err(|e| e.message);
            mcp_bridge::script_test_sent(token, result);
        }
        // Folderstorm: the gestures to load, the playbacks to stop
        // (mcp-gestures.md), even with access turned off
        for item in mcp_bridge::gesture_loads() {
            self.assistant_gesture_load(item);
        }
        for key in mcp_bridge::gesture_stops() {
            log::info!("local assistant gesture playback stopped by the viewer");
            self.assistant_gesture_stop(key);
        }
    }

    /// Folderstorm: once per frame, just after the viewer's poser gave its
    /// layers: the assistant's pose session of the user's own avatar, shown
    /// on this screen only, unless the viewer's poser poses the user
    /// (mcp-gestures.md).
    pub(super) fn local_assistant_pose(&mut self) {
        let me = self.world.agent_id;
        let native = self.scene.poser.contains_key(&me);
        if let Some(pose) = mcp_bridge::pose_layer(native)
            && pose.valid(&self.world.avatar_lib.rig)
        {
            self.scene.poser.insert(me, pose);
        }
    }

    /// Folderstorm: a gesture played under the assistant's own key, or its
    /// playback stopped, through the Gestures window's paths
    /// (mcp-gestures.md). Played once: never again automatically.
    fn local_assistant_gesture(&mut self, call: Pending, reply: serde_json::Value, work: mcp_bridge::gestures::Work) {
        use mcp_bridge::gestures::Work as Gesture;
        match work {
            Gesture::Play { key, item, definition } => {
                // LLGestureMgr::playGesture under RlvActions::canPlayGestures
                if self.world.rlva.has("sendgesture") {
                    return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks gestures")));
                }
                log::info!("local assistant gesture played ({} steps)", definition.steps.len());
                self.assistant_gesture_play(key, definition);
                mcp_bridge::gesture_started(call, key, item, reply);
            }
            Gesture::Stop { key } => {
                self.assistant_gesture_stop(key);
                mcp_bridge::gesture_stopped(call, key, reply);
            }
        }
    }

    /// Folderstorm: a touch, a dialog answer, a channel line or a script's
    /// running state, sent as the viewer's click, its script window, its
    /// chat and the object's script editor send them, each checked for
    /// RLVa just before (mcp-script-testing.md). The demo's box answers.
    fn local_assistant_interaction(&mut self, send: &mcp_bridge::script_testing::Send) -> Result<(), ToolError> {
        use aurora_net::build::BuildCmd;
        use mcp_bridge::script_testing::Send;
        let blocked = || ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this");
        match send {
            Send::Touch { local_id, .. } => {
                let command = NetCommand::Touch { local_id: *local_id };
                if !self.world.rlva_allows_command(&command, Uuid::nil()) {
                    return Err(blocked());
                }
                self.send(command);
            }
            Send::Channel { channel, text } => {
                if self.world.rlva.enabled() && !self.world.rlva.allows_channel(*channel) {
                    return Err(blocked());
                }
                self.send(NetCommand::Chat {
                    message: text.clone(),
                    channel: *channel,
                    chat_type: aurora_net::ChatType::Normal,
                });
            }
            Send::Dialog {
                notification,
                fingerprint,
                object,
                channel,
                button,
                label,
            } => {
                let live = self
                    .world
                    .notifications
                    .list
                    .iter()
                    .find(|n| n.id == *notification)
                    .and_then(mcp_bridge::script_testing::fingerprint);
                if live != Some(*fingerprint) {
                    return Err(ToolError::new(
                        ErrorCode::Stale,
                        "the dialog was answered, closed or replaced in the meantime: nothing was sent. List again with object_dialog_list",
                    ));
                }
                let check = NetCommand::ScriptDialogReply {
                    sender: None,
                    object_id: *object,
                    channel: *channel,
                    index: button.map_or(0, |i| i as i32),
                    label: label.clone(),
                };
                if !self.world.rlva_allows_command(&check, Uuid::nil()) {
                    return Err(blocked());
                }
                let response = match button {
                    Some(i) => crate::world::notifications::Response::Button(*i),
                    None => {
                        if let Some(n) = self.world.notifications.list.iter_mut().find(|n| n.id == *notification) {
                            n.text.clone_from(label);
                        }
                        crate::world::notifications::Response::SendText
                    }
                };
                let (commands, _) = self.world.respond_notification(*notification, response);
                for command in commands {
                    self.send(command);
                }
            }
            Send::Running {
                handle,
                object,
                item,
                running,
            } => {
                let command = NetCommand::Build(BuildCmd::SetScriptRunning {
                    handle: *handle,
                    object_id: *object,
                    item_id: *item,
                    running: *running,
                });
                if !self.world.rlva_allows_command(&command, Uuid::nil()) {
                    return Err(blocked());
                }
                self.send(command);
            }
            Send::Reset { handle, object, item } => {
                let command = NetCommand::Build(BuildCmd::ScriptReset {
                    handle: *handle,
                    object_id: *object,
                    item_id: *item,
                });
                if !self.world.rlva_allows_command(&command, Uuid::nil()) {
                    return Err(blocked());
                }
                self.send(command);
            }
            Send::Query { handle, object, item } => self.send(NetCommand::Build(BuildCmd::GetScriptRunning {
                handle: *handle,
                object_id: *object,
                item_id: *item,
            })),
        }
        if self.demo {
            for event in mcp_bridge::script_testing::demo::answers(send, self.world.agent_id) {
                if let Some(e) = self.world.apply(event) {
                    self.on_app_event(e);
                }
            }
        }
        Ok(())
    }

    /// Folderstorm: what the task script tools wait for, asked the way the
    /// object's script editor asks (`LoadScript`, `LoadScriptExperiences`,
    /// `GetScriptRunning`), and the scripts they saved put in the Contents
    /// tab with the upload's asset, the prim listed again.
    fn local_assistant_task_script_frame(&mut self) {
        use aurora_net::build::BuildCmd;
        use aurora_net::scripts::ScriptTarget;
        for (object, item, asset) in mcp_bridge::task_script_updates() {
            if let Some(inv) = self.build.contents.objects.get_mut(&object)
                && let Some(it) = inv.items.iter_mut().find(|it| it.item_id == item)
            {
                it.asset_id = asset;
            }
            self.build.contents_changed(object);
        }
        let (fetches, queries) = mcp_bridge::task_script_wants();
        for fetch in fetches {
            let target = ScriptTarget {
                object: fetch.object,
                item: fetch.item,
            };
            let load = NetCommand::LoadScript {
                request: fetch.source_request,
                target,
                handle: fetch.handle,
                owner: fetch.owner,
                asset: fetch.asset,
            };
            // the send would drop it with a notice of its own
            if !self.world.rlva_allows_command(&load, Uuid::nil()) {
                mcp_bridge::task_script_fetch_failed(fetch.source_request, "an RLV restriction hides it");
                continue;
            }
            self.send(NetCommand::LoadScriptExperiences {
                request: fetch.experience_request,
                target,
                handle: fetch.handle,
            });
            self.send(load);
        }
        for query in queries {
            self.send(NetCommand::Build(BuildCmd::GetScriptRunning {
                handle: query.handle,
                object_id: query.object,
                item_id: query.item,
            }));
        }
    }

    /// Folderstorm: a task script change, sent as the object's script
    /// editor sends it (`SaveScript` to UpdateScriptTask, the reviewed target, the running
    /// flag asked, the association read with the source; `SetScriptRunning`;
    /// `ScriptReset`), checked for RLVa just before, then the running state
    /// asked (mcp-task-scripts.md). Sent once: never again automatically.
    fn local_assistant_task_script(&mut self, call: Pending, reply: serde_json::Value, send: mcp_bridge::task_scripts::Send) {
        use aurora_net::build::BuildCmd;
        use mcp_bridge::task_scripts::Action;
        let target = aurora_net::scripts::ScriptTarget {
            object: send.object,
            item: send.item,
        };
        if matches!(send.action, Action::Save { .. }) && mcp_bridge::task_script_saving(send.object, send.item) {
            return call.answer(Err(ToolError::new(
                ErrorCode::Busy,
                "another save of this script is still waiting for the server: try again in a moment",
            )));
        }
        let check = match &send.action {
            Action::Save { compile, .. } => NetCommand::SaveScript {
                request: Uuid::nil(),
                target,
                handle: send.handle,
                options: aurora_net::scripts::ScriptOptions {
                    compile: *compile,
                    running: false,
                    experience: Uuid::nil(),
                },
                source: String::new(),
            },
            Action::Running(running) => NetCommand::Build(BuildCmd::SetScriptRunning {
                handle: send.handle,
                object_id: send.object,
                item_id: send.item,
                running: *running,
            }),
            Action::Reset => NetCommand::Build(BuildCmd::ScriptReset {
                handle: send.handle,
                object_id: send.object,
                item_id: send.item,
            }),
        };
        if !self.world.rlva_allows_command(&check, Uuid::nil()) {
            return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this change")));
        }
        // watched from before the send: the demo answers inside it
        let request = mcp_bridge::task_script_sending(call, &send, reply);
        log::info!("local assistant task script change: {}", send.tool);
        match send.action {
            Action::Save {
                source,
                compile,
                running,
                experience,
                ..
            } => {
                let Some(request) = request else { return };
                self.send(NetCommand::SaveScript {
                    request,
                    target,
                    handle: send.handle,
                    options: aurora_net::scripts::ScriptOptions {
                        compile,
                        running,
                        experience,
                    },
                    source,
                });
            }
            Action::Running(_) | Action::Reset => {
                self.send(check);
                self.send(NetCommand::Build(BuildCmd::GetScriptRunning {
                    handle: send.handle,
                    object_id: send.object,
                    item_id: send.item,
                }));
            }
        }
    }

    /// Folderstorm: fetch a content read's text the way the viewer's editors
    /// do: a notecard through `PreviewInventoryItem` (the simulator checks
    /// the item's rights), a script through the script editor's `LoadScript`.
    fn local_assistant_fetch(&mut self, fetch: mcp_bridge::content::Fetch) {
        use mcp_bridge::content::Kind;
        let Some(item) = self.world.inventory.items.get(&fetch.item).cloned() else {
            return mcp_bridge::content_fetch_failed(fetch.request, "the item is gone".into());
        };
        let command = match fetch.kind {
            Kind::Notecard => NetCommand::PreviewInventoryItem(item.clone()),
            Kind::Script => NetCommand::LoadScript {
                request: fetch.request,
                target: aurora_net::scripts::ScriptTarget {
                    object: Uuid::nil(),
                    item: item.id,
                },
                handle: self.world.main_region.unwrap_or_default(),
                owner: item.owner,
                asset: item.asset_id,
            },
        };
        // the send would drop it with a notice of its own
        if !self.world.rlva_allows_command(&command, Uuid::nil()) {
            return mcp_bridge::content_fetch_failed(fetch.request, "an RLV restriction hides it".into());
        }
        if self.demo && fetch.kind == Kind::Notecard {
            // the demo's preview answers the editors directly, not the bridge
            let bytes = self
                .demo_documents
                .get(&item.id)
                .cloned()
                .unwrap_or_else(|| crate::world::inventory::demo::note_asset(false));
            return mcp_bridge::content_demo_notecard(item.id, item.asset_id, bytes);
        }
        self.send(command);
    }

    /// Folderstorm: ask the server what an object tool waits for. The
    /// properties are the family subset a hover asks for (it selects
    /// nothing); the offline demo answers its own selection instead.
    fn local_assistant_object_want(&mut self, want: crate::mcp_bridge::objects::Want) {
        use crate::mcp_bridge::objects::Want;
        use aurora_net::build::BuildCmd;
        match want {
            Want::Properties { handle, local_id, object } => {
                if self.demo {
                    self.send(NetCommand::Build(BuildCmd::Select {
                        handle,
                        local_ids: vec![local_id],
                    }));
                } else if let Some(idx) = self.world.objects.index_of_uuid(&object)
                    && self
                        .world
                        .objects
                        .get(idx)
                        .is_some_and(|prim| prim.parent_id != 0 && prim.key.region == handle && prim.key.local_id == local_id)
                {
                    // A family request may return only the root. Inspect the
                    // exact child or HUD as the viewer's Inspect window does.
                    let selected = self.build.highlighted(&self.world).iter().any(|(i, _)| *i == idx)
                        || self.inspect_outline().iter().any(|(i, _)| *i == idx);
                    self.send(NetCommand::Build(BuildCmd::Select {
                        handle,
                        local_ids: vec![local_id],
                    }));
                    if !selected {
                        self.send(NetCommand::Build(BuildCmd::Deselect {
                            handle,
                            local_ids: vec![local_id],
                        }));
                    }
                } else {
                    self.send(NetCommand::RequestObjectProperties { handle, object });
                }
            }
            Want::Contents { handle, local_id, object } => self.send(NetCommand::Build(BuildCmd::RequestTaskInventory {
                handle,
                local_id,
                object_id: object,
            })),
        }
    }

    /// Folderstorm: an object change, sent as the Contents tab or Take
    /// sends it, checked for RLVa just before (mcp-objects.md).
    fn local_assistant_object(&mut self, call: Pending, reply: serde_json::Value, send: crate::mcp_bridge::objects::Send) {
        use aurora_net::build::BuildCmd;
        let Some(command) = send.command.clone() else {
            return mcp_bridge::object_associate(call, reply);
        };
        let take = matches!(command, BuildCmd::DeRez { .. });
        let command = NetCommand::Build(command);
        if !self.world.rlva_allows_command(&command, Uuid::nil()) {
            return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this change")));
        }
        // watched from before the send: the demo answers inside it
        mcp_bridge::object_sending(call, &send, reply, &self.world);
        if take {
            self.world.ui_sounds.push(crate::ui_sound::UiSound::ObjectRezOut);
        } else {
            self.build.contents_changed(send.object);
        }
        log::info!("local assistant object change: {}", send.tool);
        let command = match command {
            NetCommand::Build(BuildCmd::CreateTaskItem { handle, item, enabled, .. }) => {
                NetCommand::Build(self.build.prepare_task_item(handle, *item, enabled))
            }
            other => other,
        };
        self.send(command);
    }

    /// Folderstorm: a building change, sent as the build tools send it
    /// (MultipleObjectUpdate, ObjectImage, ModifyMaterialParams, ObjectAdd,
    /// RezObject), checked for RLVa just before (mcp-building.md). Sent
    /// once: never again automatically.
    fn local_assistant_build(&mut self, call: Pending, reply: serde_json::Value, send: mcp_bridge::building::Send) {
        let commands = std::iter::once(&send.command)
            .chain(&send.followups)
            .cloned()
            .map(NetCommand::Build)
            .collect::<Vec<_>>();
        if commands.iter().any(|command| !self.world.rlva_allows_command(command, Uuid::nil())) {
            return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this change")));
        }
        // watched from before the send: the demo answers inside it
        mcp_bridge::build_sending(call, &send, reply, &self.world);
        if matches!(
            send.command,
            aurora_net::build::BuildCmd::Add(_) | aurora_net::build::BuildCmd::RezInventory(_)
        ) {
            self.world.ui_sounds.push(crate::ui_sound::UiSound::ObjectCreate);
        }
        log::info!("local assistant building change: {}", send.tool);
        for command in commands {
            self.send(command);
        }
    }

    fn local_assistant_run(&mut self, call: Pending) {
        // decided again with the permissions and the login in force
        let Some((call, planned)) = mcp_bridge::replan(call, &self.local_assistant_view()) else {
            return;
        };
        let busy = |what: &str| {
            ToolError::new(
                ErrorCode::Busy,
                format!("{what} is still waiting for the server: try again in a moment"),
            )
        };
        match planned.work.clone() {
            Work::Nothing => call.answer(Ok(planned.reply)),
            Work::Distribution(action) => {
                if self.inventory_ui.pending.is_some() || self.appearance_ui.pending.is_some() {
                    return call.answer(Err(busy("an inventory or outfit change")));
                }
                match action.dispatch(&mut self.world) {
                    Err(error) => call.answer(Err(error)),
                    Ok((commands, reply)) => {
                        for command in commands {
                            self.send(command);
                        }
                        call.answer(Ok(reply));
                    }
                }
            }
            Work::Inventory(change) => {
                if self.inventory_ui.pending.is_some() {
                    return call.answer(Err(busy("an inventory change")));
                }
                if crate::world::appearance::cof(&self.world.inventory).is_some_and(|cof| change.refresh.contains(&cof))
                    && self.appearance_ui.pending.is_some()
                {
                    return call.answer(Err(busy("an outfit change")));
                }
                // the send would drop it without a word (`send_from`)
                let command = NetCommand::EditInventory {
                    request: Uuid::nil(),
                    change: change.clone(),
                };
                if !self.world.rlva_allows_command(&command, Uuid::nil()) {
                    return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this change")));
                }
                mcp_bridge::begin(call, &planned, false);
                let request = self.local_assistant_submit(change);
                mcp_bridge::sent(Some(request), None);
            }
            Work::Outfit(action) => {
                if self.appearance_ui.pending.is_some() {
                    return call.answer(Err(busy("an outfit change")));
                }
                mcp_bridge::begin(call, &planned, true);
                self.apply_appearance_action(action);
                let request = self.appearance_ui.pending.map(|(id, _)| id);
                let failure = request.is_none().then(|| self.appearance_ui.message.clone());
                mcp_bridge::sent(request, failure);
            }
            Work::Camera(mv) => match self.local_assistant_camera(mv) {
                Ok(()) => mcp_bridge::wait_move(call, planned.reply),
                Err(e) => call.answer(Err(e)),
            },
            Work::Snapshot(request) => mcp_bridge::queue_photo(call, request),
            Work::Thumbnail(id) => self.local_assistant_thumbnail(call, id, planned.reply),
            Work::Create(creation) => self.local_assistant_create(call, planned, creation),
            Work::Navigate(work) => self.local_assistant_navigate(call, work),
            Work::Content(save) => self.local_assistant_content(call, &planned, save),
            Work::Object(send) => self.local_assistant_object(call, planned.reply, *send), // Folderstorm: mcp-objects.md
            Work::TaskScript(send) => self.local_assistant_task_script(call, planned.reply, *send), // Folderstorm: mcp-task-scripts.md
            // Folderstorm: mcp-script-testing.md
            Work::Interact(interaction) => {
                let result = self.local_assistant_interaction(&interaction.send);
                if result.is_ok() {
                    log::info!("local assistant interaction: {}", interaction.tool);
                }
                mcp_bridge::interaction_sent(call, &interaction, planned.reply, result);
            }
            Work::ScriptTest(recipe) => mcp_bridge::script_test_start(call, *recipe),
            Work::Build(send) => self.local_assistant_build(call, planned.reply, *send), // Folderstorm: mcp-building.md
            // Folderstorm: mcp-gestures.md
            Work::Gesture(work) => self.local_assistant_gesture(call, planned.reply, *work),
            Work::Pose(work) => mcp_bridge::pose_run(call, *work, planned.reply, &self.world),
            // Folderstorm: mcp-uploads.md
            Work::Upload => mcp_bridge::upload_start(call),
            Work::MeshPreview(input) => mcp_bridge::mesh_start(call, *input, self.settings.imports.clone()),
            Work::MeshReview(path) => self.local_assistant_mesh_review(call, path, planned.reply),
            Work::Image { target, texture } => {
                if self.inventory_ui.pending.is_some() {
                    return call.answer(Err(busy("an inventory change")));
                }
                // the Image window's own path ("Choose image"), without a
                // window: its end is the server's answer to `request`, or
                // an error the path reports (`mcp_bridge::image_finished`)
                let request = Uuid::new_v4();
                mcp_bridge::begin(call, &planned, false);
                mcp_bridge::sent(Some(request), None);
                self.inventory_image_action(
                    request,
                    target,
                    crate::ui::inventory::thumbnail::Input::Texture {
                        asset: texture,
                        resize: true,
                    },
                );
            }
        }
    }

    /// Phase 3, part 4: walk or fly to a point, take off or land, teleport,
    /// each checked again for what the dialog's time may have changed.
    fn local_assistant_control(&mut self, action: navigation::Control) -> Result<(), ToolError> {
        use navigation::Control;
        let denied = || ToolError::new(ErrorCode::NotAllowed, "control unavailable or restricted");
        let command = match action {
            Control::Seat(seat) => seat.command(&self.world)?,
            Control::Face(yaw, pitch) => {
                if self.autopilot.is_some() || self.world.agent.is_sitting() {
                    return Err(denied());
                }
                if self.camera.mouselook() {
                    self.world.agent.yaw = yaw;
                } else {
                    self.world.agent.yaw_by(yaw - self.world.agent.yaw);
                }
                if let Some(pitch) = pitch {
                    self.world.agent.pitch = crate::agent::clamp_pitch(pitch);
                }
                return Ok(());
            }
            Control::Mouselook(enabled) => {
                if self.avatar_studio.active || self.camera.flycam.is_some() {
                    return Err(denied());
                }
                if self.camera.mouselook() != enabled {
                    mcp_bridge::held_input_cancel("camera_mode_changed");
                    self.assistant_cancel_mouse();
                    self.toggle_mouselook();
                }
                return (self.camera.mouselook() == enabled).then_some(()).ok_or_else(denied);
            }
            Control::AutomationMode {
                background_inputs,
                foreground_rendering,
            } => {
                if background_inputs == Some(true) && !self.mcp_background_input_available() {
                    return Err(denied());
                }
                mcp_bridge::set_automation_mode(background_inputs, foreground_rendering);
                if background_inputs == Some(false) {
                    self.assistant_cancel_mouse();
                }
                return Ok(());
            }
            Control::Held(requests) => {
                let keys = || requests.iter().flat_map(|request| request.keys.iter().copied());
                if keys().next().is_some()
                    && (!self.mcp_held_input_allowed()
                        || self.autopilot.is_some()
                        || (keys().any(|key| key == mcp_bridge::held_input::Key::Brake) && self.world.agent.is_sitting()))
                {
                    return Err(denied());
                }
                if keys().any(|key| key == mcp_bridge::held_input::Key::MouseLeft)
                    && (!self.assistant_mouse_available() || !self.mcp_left_button_allowed())
                {
                    return Err(denied());
                }
                if keys().any(|key| key == mcp_bridge::held_input::Key::MouseRight)
                    && (!self.assistant_right_available() || !self.mcp_left_button_allowed())
                {
                    return Err(denied());
                }
                mcp_bridge::held_input_set(requests);
                return Ok(());
            }
            Control::Pointer(x, y) => {
                if !self.mcp_held_input_allowed()
                    || self.camera.mouselook()
                    || (self.cursor_hold.held() && !self.assistant_mouse_held())
                    || mcp_bridge::camera::rlva_locked(&self.world.rlva)
                {
                    return Err(denied());
                }
                let (width, height) = self.gfx.as_ref().ok_or_else(denied)?.renderer.size();
                if x >= width as f32 || y >= height as f32 {
                    return Err(ToolError::new(
                        ErrorCode::InvalidArguments,
                        "pointer must lie in the current viewport pixels",
                    ));
                }
                let previous = self.cursor_pos;
                self.cursor_pos = (x, y);
                if self.assistant_mouse_held() {
                    self.camera_mouse_delta(x - previous.0, y - previous.1, true);
                }
                return Ok(());
            }
            Control::Aim(dx, dy) => {
                if !self.mcp_held_input_allowed()
                    || !self.camera.mouselook()
                    || mcp_bridge::camera::rlva_locked(&self.world.rlva)
                    || self.alt_cursor.free()
                    || self.clicks.waiting()
                {
                    return Err(denied());
                }
                let dy = if self.settings.invert_mouse { -dy } else { dy };
                self.camera_mouse_delta(dx, dy, false);
                return Ok(());
            }
            Control::Fire => return self.assistant_fire().then_some(()).ok_or_else(denied),
            Control::Message(None, message) => NetCommand::Chat {
                message,
                channel: 0,
                chat_type: aurora_net::ChatType::Normal,
            },
            Control::Message(Some(to), message) => NetCommand::SendIm { to, message },
            Control::Permission {
                id,
                object,
                questions,
                allow,
            } => {
                use crate::world::notifications::Response;
                navigation::check_permission(&self.world, id, object, questions, allow)?;
                let (commands, _) = self
                    .world
                    .respond_notification(id, if allow { Response::Accept } else { Response::Decline });
                if commands.is_empty() {
                    return Err(denied());
                }
                for command in commands {
                    self.send(command);
                }
                return Ok(());
            }
        };
        if !self.world.rlva_allows_command(&command, Uuid::nil()) {
            return Err(denied());
        }
        if let NetCommand::SendIm { to, message } = &command {
            self.world.own_im(*to, message);
        }
        self.send(command);
        Ok(())
    }

    fn local_assistant_navigate(&mut self, call: Pending, work: navigation::Work) {
        use crate::autopilot::{AutoPilot, FlightTarget};
        let busy = || {
            ToolError::new(
                ErrorCode::Busy,
                "the avatar is already walking or following (the viewer's own autopilot): it is not interrupted",
            )
        };
        match work {
            navigation::Work::Control(navigation::Control::Seat(action)) => {
                if mcp_bridge::navigation_seat_busy() {
                    return call.answer(Err(busy()));
                }
                let Some(region) = self.world.main_region else {
                    return call.answer(Err(ToolError::new(ErrorCode::NotReady, "region unavailable")));
                };
                match self.local_assistant_control(navigation::Control::Seat(action)) {
                    Ok(()) => mcp_bridge::navigation_seating(call, action, region),
                    Err(error) => call.answer(Err(error)),
                }
            }
            navigation::Work::Control(action) => {
                call.answer(self.local_assistant_control(action).map(|()| serde_json::json!({"submitted":true})))
            }
            navigation::Work::Move(mv) => {
                let agent = &self.world.agent;
                if self.autopilot.is_some() {
                    return call.answer(Err(busy()));
                }
                if agent.is_sitting() || self.native_anchor.blocks_walk(agent.seated, agent.ground_sit) {
                    return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "the avatar is sitting")));
                }
                // as `walk_to` and `travel_to_avatar` start theirs
                let now = Instant::now();
                let from = agent.position;
                let pilot = match mv.mode {
                    navigation::Mode::Walk => AutoPilot::start(from, mv.target, false, now).with_stop_distance(mv.stop_distance),
                    navigation::Mode::Fly => {
                        let mut pilot = AutoPilot::avatar(from, mv.target, None, agent.flying, now).with_stop_distance(mv.stop_distance);
                        // Go to's flight target: take off if needed, hover at the point
                        pilot.observe_flight(
                            FlightTarget {
                                flying: Some(true),
                                landing_height: mv.target.z,
                            },
                            from,
                        );
                        pilot
                    }
                };
                self.world.following_avatar = None;
                self.follow_recovery = None;
                self.follow_ui.open = false;
                self.autopilot = Some(pilot);
                self.autopilot_stop_pending = false;
                self.autopilot_flags = 0;
                self.release_native_movelock();
                log::info!(
                    "local assistant: {} of {:.1} m started",
                    mv.mode.name(),
                    navigation::distance(mv.mode, from, mv.target)
                );
                mcp_bridge::navigation_moving(call, mv, navigation::PilotId(now));
            }
            navigation::Work::Flying(flying) => {
                if self.autopilot.is_some() {
                    return call.answer(Err(busy()));
                }
                if flying == self.world.agent.flying {
                    return call.answer(Ok(serde_json::json!({"flying": flying, "changed": false})));
                }
                // LLAgent::setFlying's rules, through the Fly button
                self.toggle_fly();
                if self.world.agent.flying != flying {
                    return call.answer(Err(ToolError::new(
                        ErrorCode::NotAllowed,
                        "the viewer did not let the avatar take off here",
                    )));
                }
                call.receipt(folderstorm_mcp_bridge::receipts::Receipt::mark_sent);
                call.answer(Ok(serde_json::json!({"flying": flying, "changed": true})));
            }
            navigation::Work::Teleport(teleport) => {
                match mcp_bridge::teleport_wait() {
                    Some(wait) if wait.is_zero() => {}
                    _ => {
                        return call.answer(Err(ToolError::new(
                            ErrorCode::Busy,
                            "another teleport of yours is under way, or the last one was too recent: try again in a moment",
                        )));
                    }
                }
                if self.world.teleporting {
                    return call.answer(Err(ToolError::new(ErrorCode::Busy, "a teleport is under way")));
                }
                let command = teleport.command();
                let remote = Some(teleport.handle) != self.world.main_region;
                // RLVa at the send boundary, as for the user's own teleport
                if !self.world.rlva_allows_command(&command, Uuid::nil())
                    || !self.request_user_teleport(command, teleport.label.clone(), remote)
                {
                    return call.answer(Err(ToolError::new(
                        ErrorCode::NotAllowed,
                        "an RLV restriction refuses this teleport",
                    )));
                }
                log::info!(
                    "local assistant: teleport submitted ({})",
                    if remote { "another region" } else { "this region" }
                );
                mcp_bridge::navigation_teleporting(call, teleport);
            }
        }
    }

    /// Phase 3, part 4: once per frame, just before the autopilot runs (it
    /// reads the input of this frame): the assistant's move or teleport
    /// under way learns what happened, and only its own autopilot is ever
    /// stopped.
    pub(super) fn local_assistant_navigation(&mut self) {
        let agent = &self.world.agent;
        let frame = navigation::Frame {
            pilot: self.autopilot.as_ref().map(|ap| navigation::PilotId(ap.started)),
            position: agent.position,
            region: self.world.main_region,
            global: self.world.agent_global(),
            flying: agent.flying,
            sitting: agent.is_sitting(),
            teleporting: self.world.teleporting,
            teleport_failed: self.world.tp_failed,
            manual: navigation::manual_input(&self.input, self.mouse_mode == MouseMode::Steer),
            in_world: self.in_world(),
            location_hidden: self.world.rlva.has("showloc"),
        };
        for act in mcp_bridge::navigation_frame(&frame) {
            match act {
                navigation::Act::StopPilot(pilot) => {
                    if self.autopilot.as_ref().is_some_and(|ap| navigation::PilotId(ap.started) == pilot) {
                        self.stop_autopilot(true);
                    }
                }
                navigation::Act::CancelTeleport => {
                    if self.world.teleporting {
                        self.cancel_teleport();
                    }
                }
            }
        }
    }

    /// Folderstorm: a notecard's text or a script's source saved as the
    /// editors save them: `SaveInventoryContent` (UpdateNotecardAgentInventory)
    /// or `SaveScript` with an inventory target (UpdateScriptAgent, Mono, not
    /// running, no experience). The answer (`InventoryContentSaved`,
    /// `ScriptSaved`) reaches the desk through `mcp_bridge::observe`. Sent
    /// once: never again automatically.
    fn local_assistant_content(&mut self, call: Pending, planned: &mcp_bridge::changes::Planned, save: mcp_bridge::content::Save) {
        use mcp_bridge::content::Kind;
        if mcp_bridge::content_saving(save.item) {
            return call.answer(Err(ToolError::new(
                ErrorCode::Busy,
                "another save of this item is still waiting for the server: try again in a moment",
            )));
        }
        let request = Uuid::new_v4();
        let command = match save.kind {
            Kind::Notecard => NetCommand::SaveInventoryContent {
                request,
                item: save.item,
                asset_type: 7,
                lua: false,
                data: save.data,
            },
            Kind::Script => {
                let Ok(source) = String::from_utf8(save.data) else {
                    return call.answer(Err(ToolError::new(ErrorCode::Internal, "the source is not UTF-8")));
                };
                NetCommand::SaveScript {
                    request,
                    target: aurora_net::scripts::ScriptTarget {
                        object: Uuid::nil(),
                        item: save.item,
                    },
                    handle: self.world.main_region.unwrap_or_default(),
                    options: aurora_net::scripts::ScriptOptions {
                        compile: save.compile,
                        running: false,
                        experience: Uuid::nil(),
                    },
                    source,
                }
            }
        };
        if !self.world.rlva_allows_command(&command, Uuid::nil()) {
            return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this save")));
        }
        mcp_bridge::begin(call, planned, false);
        self.send(command);
        mcp_bridge::sent(Some(request), None);
    }

    /// The avatar's skeleton as drawn, for the presets (the joints Appearance
    /// frames, `shape_editor::camera::view`).
    fn local_assistant_skeleton(&self) -> Option<Skeleton> {
        let now = Instant::now();
        let id = self.world.agent_id;
        let joint = |name: &str| self.scene.joint_world(&self.world, &id, name, now);
        let head = joint("mHead")?;
        let pelvis = joint("mPelvis")?;
        let foot = joint("mFootLeft")?;
        let yaw = self
            .world
            .objects
            .index_of_uuid(&id)
            .and_then(|index| Scene::object_transform(&self.world, index, now, 0))
            .map(|(_, rotation, _)| rotation * glam::Vec3::X)
            .filter(|at| at.truncate().length_squared() > 1e-6)
            .map_or(self.world.agent.yaw, |at| at.y.atan2(at.x));
        Some(Skeleton {
            head,
            pelvis,
            foot_z: foot.z,
            yaw,
        })
    }

    /// The user's own field of view back, if an exact shot changed it.
    fn local_assistant_fov_back(&mut self) {
        if let Some(fov) = mcp_bridge::fov_before() {
            self.settings.camera.fov = fov;
            mcp_bridge::set_fov_before(None);
        }
    }

    /// Move the camera; checked again for RLVa, which may have changed while
    /// the dialog was open.
    fn local_assistant_camera(&mut self, mv: Move) -> Result<(), ToolError> {
        if camera::rlva_locked(&self.world.rlva) {
            return Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction holds the camera"));
        }
        // the photo mode's free camera would keep the view
        self.camera.clear_flycam();
        match mv {
            Move::Reset => {
                self.local_assistant_fov_back();
                self.reset_camera_view();
            }
            Move::Preset(preset) => {
                let skeleton = self
                    .local_assistant_skeleton()
                    .ok_or_else(|| ToolError::new(ErrorCode::NotReady, "the avatar is not drawn yet"))?;
                self.local_assistant_fov_back();
                let (eye, target) = camera::preset_view(preset, &skeleton, self.settings.camera.fov);
                self.camera.set_view(eye, target, &mut self.world.agent, &self.settings.camera);
            }
            Move::Shot { eye, fov } => {
                let (position, target) = eye.resolve(self.world.agent.position, self.world.agent.yaw);
                if let Some(fov) = fov {
                    if mcp_bridge::fov_before().is_none() {
                        mcp_bridge::set_fov_before(Some(self.settings.camera.fov));
                    }
                    self.settings.camera.fov = fov;
                }
                self.camera.set_view(position, target, &mut self.world.agent, &self.settings.camera);
            }
        }
        Ok(())
    }

    /// The gallery's Take snapshot for `id` (#2716): the same photo, square,
    /// saved as its picture; one at a time, as the gallery's.
    fn local_assistant_thumbnail(&mut self, call: Pending, id: Uuid, reply: serde_json::Value) {
        let busy = || {
            ToolError::new(
                ErrorCode::Busy,
                "another snapshot or inventory change is under way: try again in a moment",
            )
        };
        if mcp_bridge::thumbnail_busy() || self.inventory_images.photo.is_some() || self.inventory_ui.pending.is_some() {
            return call.answer(Err(busy()));
        }
        let message = self.appearance_ui.message.clone();
        self.outfit_snapshot(id);
        if self.inventory_images.photo.is_none() {
            // the gallery's own snapshot is still being encoded or sent
            self.appearance_ui.message = message;
            return call.answer(Err(busy()));
        }
        mcp_bridge::thumbnail_started(call, reply);
    }

    /// Just before the gallery's snapshot `request` is sent as an entry's
    /// picture (`poll_inventory_images`): the assistant's thumbnail is
    /// decided again with the login and the levels in force. True: it was
    /// refused, or asks the user again, and the snapshot stops here
    /// (Appearance says so, as for any snapshot that fails).
    pub(super) fn local_assistant_thumbnail_stopped(&mut self, request: Uuid) -> bool {
        if mcp_bridge::thumbnail_send(&self.local_assistant_view()) {
            return false;
        }
        self.finish_inventory_image(request, Some(aurora_i18n::tr!("fs-mcp-thumbnail-stopped").into()));
        true
    }

    /// In the frame's drawing, beside the gallery's snapshot
    /// (`poll_outfit_photo`): a picture's photo starts once no other photo
    /// is being drawn and the camera has stopped.
    pub(super) fn local_assistant_photo(&mut self, renderer: &aurora_render::Renderer) {
        // decided again just before: the login or the levels may have changed
        if let PhotoStep::Start(request) = mcp_bridge::photo_step(self.snapshots.drawing(), &self.local_assistant_view()) {
            let window = renderer.size();
            let plan = crate::mcp_bridge::picture::plan(&request, window, None);
            mcp_bridge::photo_started(plan);
            self.photo_job(super::snapshot::Purpose::Assistant(plan.render), renderer);
        }
    }

    /// The picture's photo came back (`app/snapshot.rs`).
    pub(super) fn local_assistant_photo_drawn(&mut self, size: (u32, u32), pixels: Vec<u8>) {
        mcp_bridge::photo_drawn(size, pixels, self.settings.snapshot.folder());
    }

    /// New Script, New Notecard… of the inventory's menu
    /// (`InvAction::Create`), and a landmark of where the avatar stands as
    /// the star's quick entries make it (`CreateLandmarkUi::quick`).
    fn local_assistant_create(
        &mut self,
        call: Pending,
        mut planned: crate::mcp_bridge::changes::Planned,
        mut creation: crate::mcp_bridge::inventory_edits::Creation,
    ) {
        use aurora_net::inventory::operations::NewItem;
        if creation.kind == NewItem::Landmark {
            if self.world.main().is_none() || self.world.parcel.is_none() {
                return call.answer(Err(ToolError::new(
                    ErrorCode::NotReady,
                    "not in a region yet: a landmark is made where the avatar stands",
                )));
            }
            let name = creation.name.clone().unwrap_or_else(|| {
                crate::ui::landmark_create::default_title(&self.world.parcel_name, &self.world.region_name(), self.world.agent.position)
            });
            creation.name = Some(name.clone());
            planned.reply["name"] = serde_json::json!(name);
            planned.work = Work::Create(creation.clone());
        }
        let name = creation.name.clone().unwrap_or_default();
        let command = NetCommand::CreateInventoryItem {
            parent: creation.parent,
            kind: creation.kind,
            name: name.clone(),
            permissions: None,
        };
        // the send would drop it without a word (@showloc for a landmark)
        if !self.world.rlva_allows_command(&command, Uuid::nil()) {
            return call.answer(Err(ToolError::new(ErrorCode::NotAllowed, "an RLV restriction blocks this change")));
        }
        mcp_bridge::begin(call, &planned, false);
        self.apply_inventory_action(crate::ui::inventory::InvAction::Create {
            parent: creation.parent,
            kind: creation.kind,
            name,
        });
        mcp_bridge::sent(None, None);
    }

    /// Folderstorm: one step of the assistant's upload, sent as the
    /// uploader sends it: a folder (`EditInventory`), a file
    /// (`UploadAsset` with the uploads' permissions of Preferences; a
    /// snapshot as the photo window's), or the picture set from the new
    /// texture through the Image window's path (mcp-uploads.md). Each is
    /// checked for RLVa just before, as `send` would.
    fn local_assistant_upload(&mut self, act: mcp_bridge::uploads::Act) {
        use aurora_net::inventory::upload::{self, Kind};
        use mcp_bridge::uploads::Act;
        match act {
            Act::QuoteMesh { request, upload } => {
                let cmd = NetCommand::QuoteMesh { request, upload };
                if self.world.rlva_allows_command(&cmd, Uuid::nil()) {
                    self.send(cmd);
                } else {
                    mcp_bridge::mesh_quoted(request, &Err(upload::Error::Rejected));
                }
            }
            Act::DiscardMesh(token) => self.send(NetCommand::DiscardMeshQuote(token)),
            Act::UploadMesh { request, token, demo } => {
                let cmd = NetCommand::UploadMesh { request, token };
                if !self.world.rlva_allows_command(&cmd, Uuid::nil()) {
                    self.send(NetCommand::DiscardMeshQuote(token));
                    let _ = mcp_bridge::uploaded(request, Err(upload::Error::Rejected));
                } else if self.demo {
                    self.demo_asset_upload(request, demo);
                } else {
                    self.send(cmd);
                }
            }
            Act::Folder { request, change } => {
                let command = NetCommand::EditInventory { request, change };
                if !self.world.rlva_allows_command(&command, Uuid::nil()) {
                    let refused = Err("an RLV restriction blocks this change".to_owned());
                    return mcp_bridge::upload_folder_result(request, refused, &mut self.world.inventory);
                }
                log::info!("local assistant upload: one folder");
                self.send(command);
            }
            Act::Upload { request, mut upload } => {
                let uploads = self.settings.imports.permissions();
                upload.permissions = if upload.kind == Kind::Snapshot {
                    // as the photo window's Save to inventory
                    upload::Permissions {
                        next_owner: 0x7fff_ffff,
                        ..uploads
                    }
                } else {
                    self.settings.imports.permissions_for(upload.kind)
                };
                let command = NetCommand::UploadAsset { request, upload };
                if !self.world.rlva_allows_command(&command, Uuid::nil()) {
                    let _ = mcp_bridge::uploaded(request, Err(upload::Error::Rejected));
                    return;
                }
                log::info!("local assistant upload: one file");
                self.send(command);
            }
            Act::Thumbnail { request, target, asset } => {
                self.inventory_image_action(
                    request,
                    target,
                    crate::ui::inventory::thumbnail::Input::Texture { asset, resize: true },
                );
            }
        }
    }

    /// Folderstorm: a Collada file opened in the uploader's Mesh window for
    /// the user to review and upload by hand (mcp-uploads.md). Nothing is
    /// uploaded: the window shows the server's fee and its Upload button.
    fn local_assistant_mesh_review(&mut self, call: Pending, path: std::path::PathBuf, reply: serde_json::Value) {
        let holds_mesh = self
            .imports
            .entries
            .iter()
            .any(|e| !e.local && matches!(e.source, Some(crate::imports::Source::Mesh(_))));
        if self.imports.busy() || self.imports.pending_files.is_some() || self.imports.confirm || holds_mesh {
            return call.answer(Err(ToolError::new(
                ErrorCode::Busy,
                "the viewer's uploader is busy or already holds a mesh: the user finishes or clears it first",
            )));
        }
        let ctx = self.egui_ctx.clone();
        self.imports
            .add_mesh_path(path, &self.scene.jobs, &ctx, self.settings.imports.texture());
        if self.imports.pending_files.is_none() {
            return call.answer(Err(ToolError::new(ErrorCode::Busy, "the viewer's uploader did not take the file")));
        }
        self.imports.open_type_window(&ctx, crate::imports::Choice::Mesh);
        log::info!("local assistant mesh review opened");
        call.answer(Ok(reply));
    }

    /// `submit_inventory_change` (app/inventory.rs), without what belongs
    /// to the window's own clicks: no folder to select and rename once
    /// created, no clipboard to clear.
    fn local_assistant_submit(&mut self, mut change: aurora_net::inventory::operations::Mutation) -> Uuid {
        let request = Uuid::new_v4();
        change.defer_folder_contents = true;
        log::info!(
            "local assistant inventory change: {} operations, {} item copies",
            change.operations.len(),
            change.copies.len()
        );
        self.inventory_ui.begin_mutation(request, &change);
        self.inventory_ui.pending_refresh.clone_from(&change.refresh);
        self.inventory_ui.created_selection = None;
        self.inventory_ui.consume_clipboard = false;
        self.send(NetCommand::EditInventory { request, change });
        request
    }
}

impl App {
    pub(super) fn set_recorded_controls(&mut self, controls: aurora_net::AgentControls) {
        if crate::mcp_bridge::recording_controls_enabled() {
            use aurora_net::control;
            use folderstorm_mcp_bridge::recording::ControlState;
            const MASK: u32 = !(control::AWAY | control::FINISH_ANIM);
            let input = &self.input;
            let requested_flags = [
                (input.forward, control::AT_POS),
                (input.back, control::AT_NEG),
                (input.strafe_left, control::LEFT_POS),
                (input.strafe_right, control::LEFT_NEG),
                (input.turn_left, control::TURN_LEFT),
                (input.turn_right, control::TURN_RIGHT),
                (input.up, control::UP_POS),
                (input.down, control::UP_NEG),
                (input.stop, control::STOP),
                (input.run, control::FAST_AT),
            ]
            .into_iter()
            .filter_map(|(held, flag)| held.then_some(flag))
            .fold(0, |flags, bit| flags | bit);
            let captured_flags = (0..32)
                .map(|bit| 1u32 << bit)
                .filter(|&flag| MASK & flag != 0 && self.world.script_controls.is_grabbed(flag))
                .fold(0, |flags, bit| flags | bit);
            let milli = |value: f32| if value.is_finite() { (value * 1000.0).round() as i32 } else { 0 };
            crate::mcp_bridge::record_control_state(ControlState {
                requested_flags,
                prepared_flags: controls.control_flags & MASK,
                captured_flags,
                pad_yaw_millirad_per_sec: milli(input.pad_yaw),
                joystick_yaw_millirad_per_sec: milli(input.joystick_yaw),
                joystick_pitch_millirad_per_sec: milli(input.joystick_pitch),
                focused: self.mcp_input_focused(),
                seated: self.world.agent.is_sitting(),
                mouselook: self.camera.mouselook(),
                autopilot: self.autopilot.is_some(),
                mcp_held: false,
            });
        }
        self.net.set_controls(controls);
    }
}
