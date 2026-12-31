// Original copyright notices of the code this file ports or follows, from the
// Second Life viewer and Firestorm sources (indra/):
//   newview/lltoolcomp.cpp, newview/lltoolcomp.h, newview/lltoolgrab.cpp,
//   newview/lltoolgrab.h, newview/lltoolpie.cpp, newview/lltoolpie.h,
//   newview/llviewerinput.cpp, newview/llviewerinput.h
//     Copyright (C) 2010, Linden Research, Inc.
//     originally LGPL 2.1 only
// Firestorm's changes to these sources: Copyright (C) The Phoenix Firestorm
// Project, Inc. Translated to Rust and modified by the Aurora Viewer
// contributors from October 2026 on (dates in the Git history). LGPL 2.1 code
// is distributed here under GPL-3.0-or-later.
// See NOTICE.md.

//! The left button's clicks for scripts, as the Legacy Viewer sends them:
//! a script that took the button (llTakeControls, script_controls.rs in
//! aurora-net) hears it through the control bits of AgentUpdate.
//!
//! - Mouselook, the mouselook bit taken: only ML_LBUTTON_DOWN / UP
//!   (LLToolCompGun::handleMouseDown / handleMouseUp).
//! - Mouselook, not taken: the object under the crosshair is touched, and
//!   LBUTTON_DOWN / UP go out (LLToolGrabBase::handleMouseDown / Up). With
//!   Alt held the cursor is free (app/cursor_hold.rs): the HUD or the object
//!   under it is touched instead.
//! - Outside mouselook: a press on the world that nothing takes (ground, an
//!   object without action) sends LBUTTON_DOWN / UP
//!   (LLViewerInput::scanMouse, agent_control_lbutton_handle).
//!
//! Each bit is sent once, with the next AgentUpdate (`OneShotControl`);
//! Alt or Ctrl turns the presses into releases when it leaves.

use super::*;
use crate::interaction::Action;
use aurora_net::control;

/// How a mouselook press is handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Gun {
    /// A script took the mouselook button: its bits only.
    Script,
    /// Nobody did: touch at the crosshair, and the plain button's bits.
    Grab,
}

impl Gun {
    pub(super) fn of(grabbed: bool) -> Gun {
        if grabbed { Gun::Script } else { Gun::Grab }
    }

    /// The bits of the press, and of its release.
    pub(super) fn bits(self) -> (u32, u32) {
        match self {
            Gun::Script => (control::ML_LBUTTON_DOWN, control::ML_LBUTTON_UP),
            Gun::Grab => (control::LBUTTON_DOWN, control::LBUTTON_UP),
        }
    }
}

/// A mouselook click acts on what scripts or physics hear, never on the
/// one-click actions (sit, pay, buy…): those are LLToolPie's.
pub(super) fn gun_acts_on(action: Action) -> bool {
    matches!(action, Action::Touch | Action::Grab)
}

/// The release still owed for the press in progress.
#[derive(Debug, Default)]
pub(super) struct ScriptClicks {
    up: Option<u32>,
    assistant_release: Option<(uuid::Uuid, std::time::Instant)>,
    held_by_mcp: Option<uuid::Uuid>,
    direct_capture_by_mcp: bool,
    right_held_by_mcp: Option<uuid::Uuid>,
}

impl App {
    /// Only release a press created by the automation lease. Physical input
    /// revokes the lease before running its ordinary mouse handlers.
    pub(super) fn assistant_held_mouse(&mut self, want: bool) {
        if let Some(agent) = self.script_clicks.held_by_mcp {
            if agent != self.world.agent_id || !self.in_world() {
                self.script_clicks = ScriptClicks::default();
            } else if !want {
                self.script_clicks.held_by_mcp = None;
                self.on_left_release();
            }
        } else if want && self.assistant_mouse_available() && self.mcp_held_left_button_allowed() {
            if self.camera.mouselook() {
                self.mouselook_press();
            } else if self.ordinary_script_capture() {
                // An exclusive ordinary script capture consumes the button.
                self.script_click_down((control::LBUTTON_DOWN, control::LBUTTON_UP));
                self.script_clicks.direct_capture_by_mcp = true;
            } else {
                // Otherwise respect the normal HUD, world pick, and pass-through path.
                self.assistant_pointer_press();
            }
            self.script_clicks.held_by_mcp = Some(self.world.agent_id);
        }
    }

    pub(super) fn assistant_right_available(&self) -> bool {
        self.script_clicks.right_held_by_mcp.is_some()
            || (!self.right_drag && !self.camera.mouselook_zoom_held() && self.hud_drag.is_none() && !self.clicks.waiting())
    }

    pub(super) fn assistant_held_right_mouse(&mut self, want: bool) {
        if let Some(agent) = self.script_clicks.right_held_by_mcp {
            if agent != self.world.agent_id || !self.in_world() {
                self.script_clicks.right_held_by_mcp = None;
            } else if !want {
                self.script_clicks.right_held_by_mcp = None;
                self.on_right_button(false, false);
            }
        } else if want && self.assistant_right_available() && self.mcp_left_button_allowed() {
            self.on_right_button(true, false);
            if self.right_drag || self.camera.mouselook_zoom_held() {
                self.script_clicks.right_held_by_mcp = Some(self.world.agent_id);
            }
        }
    }

    pub(super) fn assistant_cancel_mouse(&mut self) {
        if self.script_clicks.held_by_mcp.is_some() && self.clicks.waiting() {
            // Only an assistant-owned press may be discarded here; physical
            // inputs arriving afterwards retain their normal click ordering.
            self.drop_clicks();
        }
        self.assistant_held_mouse(false);
        if self.script_clicks.right_held_by_mcp.is_some() {
            // Cancelling a context-menu press must not open its menu.
            self.right_gesture.walked = true;
            self.assistant_held_right_mouse(false);
        }
    }

    pub(super) fn assistant_button_levels(&self) -> [bool; 2] {
        [
            self.script_clicks.held_by_mcp.is_some(),
            self.script_clicks.right_held_by_mcp.is_some(),
        ]
    }

    pub(super) fn assistant_mouse_held(&self) -> bool {
        self.script_clicks.held_by_mcp.is_some() || self.script_clicks.right_held_by_mcp.is_some()
    }

    fn ordinary_script_capture(&self) -> bool {
        !self.camera.mouselook()
            && self.world.script_controls.is_grabbed(control::LBUTTON_DOWN)
            && !self.build.open
            && self.scene.hud_click_pick(&self.world, self.cursor_pos).is_none()
    }

    // An admitted exclusive script control is an AgentUpdate button level,
    // not another screen hit test. Drawing a notification or the MCP banner
    // after admission must not interrupt its press. Physical mouse input,
    // focus loss, revoked permissions and camera restrictions still cancel.
    pub(super) fn mcp_held_left_button_allowed(&self) -> bool {
        if crate::mcp_bridge::camera::rlva_locked(&self.world.rlva) || self.alt_cursor.free() {
            return false;
        }
        self.script_clicks.direct_capture_by_mcp || self.ordinary_script_capture() || self.mcp_left_button_allowed()
    }

    // A native right drag owns the pointer after its viewport press. The
    // camera can capture or redirect the cursor as the drag begins, so a
    // later UI hit test must not revoke the already admitted native gesture.
    pub(super) fn mcp_held_right_button_allowed(&self) -> bool {
        if crate::mcp_bridge::camera::rlva_locked(&self.world.rlva) || self.alt_cursor.free() {
            return false;
        }
        (self.script_clicks.right_held_by_mcp.is_some() && (self.right_drag || self.camera.mouselook_zoom_held()))
            || self.mcp_left_button_allowed()
    }

    pub(super) fn mcp_left_button_allowed(&self) -> bool {
        if crate::mcp_bridge::camera::rlva_locked(&self.world.rlva) || self.alt_cursor.free() {
            return false;
        }
        if self.camera.mouselook() {
            return true;
        }
        self.gfx.as_ref().is_some_and(|gfx| {
            let (width, height) = gfx.renderer.size();
            let (x, y) = self.cursor_pos;
            x >= 0.0 && y >= 0.0 && x < width as f32 && y < height as f32
        }) && !self.ui_takes_pointer()
    }

    pub(super) fn assistant_mouse_available(&self) -> bool {
        self.script_clicks.held_by_mcp.is_some() || (!self.left_down && self.script_clicks.up.is_none() && !self.clicks.waiting())
    }

    /// A single captured click. The network session ORs one-shot bits until
    /// its next AgentUpdate, so never submit down and up in the same frame.
    pub(super) fn assistant_fire(&mut self) -> bool {
        if !self.mcp_held_input_allowed()
            || self.left_down
            || self.script_clicks.up.is_some()
            || !self.mcp_left_button_allowed()
            || !self.world.script_controls.left_button_grabbed(self.camera.mouselook())
        {
            return false;
        }
        if self.camera.mouselook() {
            self.mouselook_press();
        } else {
            self.script_click_down((control::LBUTTON_DOWN, control::LBUTTON_UP));
        }
        self.script_clicks.assistant_release = Some((
            self.world.agent_id,
            std::time::Instant::now() + std::time::Duration::from_millis(150),
        ));
        true
    }

    pub(super) fn assistant_release_due(&mut self) {
        if let Some((agent, when)) = self.script_clicks.assistant_release {
            if self.world.agent_id != agent {
                self.script_clicks = ScriptClicks::default();
            } else if std::time::Instant::now() >= when {
                self.script_click_up();
            }
        }
    }

    /// Left press in mouselook.
    pub(super) fn mouselook_press(&mut self) {
        let gun = Gun::of(self.world.script_controls.left_button_grabbed(true));
        self.script_click_down(gun.bits());
        if gun == Gun::Grab {
            // Alt held: the grab tool picks under the free cursor
            let at_cursor = self.alt_cursor.free();
            self.click(click_pick::Click::Gun { at_cursor });
        }
    }

    /// A press scripts hear: its bit now, its release on the button's.
    pub(super) fn script_click_down(&mut self, (down, up): (u32, u32)) {
        self.send(NetCommand::OneShotControl(down));
        self.script_clicks.assistant_release = None;
        self.script_clicks.up = Some(up);
    }

    /// The left button released: the release of a press scripts heard.
    pub(super) fn script_click_up(&mut self) {
        self.script_clicks.assistant_release = None;
        self.script_clicks.held_by_mcp = None;
        self.script_clicks.direct_capture_by_mcp = false;
        if let Some(up) = self.script_clicks.up.take() {
            self.send(NetCommand::OneShotControl(up));
        }
    }

    /// LLToolGrabBase in mouselook: touch (or grab) what is under the
    /// crosshair, or under the cursor Alt freed (a HUD first, as the pick of
    /// the Legacy Viewer); run by `click` again once the depth there is known.
    pub(super) fn gun_press(&mut self, at_cursor: bool) {
        if at_cursor {
            if !self.gun_hud_touch() {
                self.gun_touch();
            }
            return;
        }
        let saved = self.cursor_pos;
        if let Some(g) = &self.gfx {
            let (w, h) = g.renderer.size();
            self.cursor_pos = (w as f32 * 0.5, h as f32 * 0.5);
        }
        self.gun_touch();
        self.cursor_pos = saved;
    }

    /// The HUD under the free cursor takes the press, touched or grabbed like
    /// a prim of the world; true when there is one. A HUD needs no depth: it
    /// is known at the press, never when the press is run again.
    fn gun_hud_touch(&mut self) -> bool {
        if self.clicks.replaying() || !self.huds_shown() {
            return false;
        }
        let Some((idx, point, hud_ray)) = self.scene.hud_click_pick(&self.world, self.cursor_pos) else {
            return false;
        };
        self.left_down = true;
        if let Some(target) = crate::interaction::target(&self.world, idx, &self.interactions.props)
            && gun_acts_on(target.action)
        {
            self.activate_object_action(target, idx, point, Some(hud_ray));
        }
        true
    }

    fn gun_touch(&mut self) {
        let Some(picked) = self.click_pick() else {
            return;
        };
        self.left_down = true;
        let ray = picked.ray;
        let far = self.settings.draw_distance;
        // (the modifiers of the press, which a click run again has restored)
        self.scene.rigged_clicks = self.rigged_clicks();
        let depth = self.scene.touch_depth(&self.world, &picked.drawn, ray, picked.depth, far);
        let hit = self.scene.action_point(&self.world, ray, depth, false, far);
        let shown = self.designate(crate::scene::drawn::Gesture::Touch, &picked, hit, None);
        if let Some(d) = shown {
            if let Some(target) = crate::interaction::target(&self.world, d.idx, &self.interactions.props)
                && gun_acts_on(target.action)
            {
                let surface = self.scene.drawn_surface(&self.world, &d);
                self.activate_object_action_at(target, d.idx, d.hit.point, ray, surface);
            }
            return;
        }
        if let (Some(point), Some(pick_ray)) = (hit, ray)
            && let Some(idx) = self.scene.interaction_at_ray(&self.world, point, pick_ray, true)
            && let Some(target) = crate::interaction::target(&self.world, idx, &self.interactions.props)
            && gun_acts_on(target.action)
        {
            self.activate_object_action(target, idx, point, ray);
        }
    }

    /// Whether `idx` is a prim worn by our avatar (or a child of one).
    pub(super) fn own_attachment(&self, idx: usize) -> bool {
        crate::interaction::own_attachment(&self.world, idx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_taken_mouselook_button_sends_only_its_own_bits() {
        assert_eq!(Gun::of(true), Gun::Script);
        assert_eq!(Gun::Script.bits(), (control::ML_LBUTTON_DOWN, control::ML_LBUTTON_UP));
        assert_eq!(Gun::of(false), Gun::Grab);
        assert_eq!(Gun::Grab.bits(), (control::LBUTTON_DOWN, control::LBUTTON_UP));
    }

    #[test]
    fn a_mouselook_click_touches_or_grabs_but_runs_no_click_action() {
        assert!(gun_acts_on(Action::Touch));
        assert!(gun_acts_on(Action::Grab));
        for a in [
            Action::Sit,
            Action::Pay,
            Action::Buy,
            Action::Open,
            Action::Play,
            Action::Zoom,
            Action::Disabled,
        ] {
            assert!(!gun_acts_on(a), "{a:?}");
        }
    }
}
