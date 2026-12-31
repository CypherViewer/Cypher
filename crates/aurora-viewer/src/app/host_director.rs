//! Session-scoped access to Cypher's Director. The same track, undo history,
//! camera restrictions, sampling and interpolation drive the desktop and web
//! viewer. Deliberately exclude file, encoder, animation and external actions.
use super::App;
use crate::camera::track::{self, Curve};
use crate::director::{self, shots::Ease};
use crate::ui::director::Action;
use crate::ui::director_capture::CaptureAction;
use serde_json::{Value, json};
use std::ops::RangeInclusive;
use std::time::Instant;

fn number(value: &Value, range: RangeInclusive<f32>) -> Result<f32, &'static str> {
    value
        .as_f64()
        .map(|v| v as f32)
        .filter(|n| range.contains(n))
        .ok_or("invalid Director value")
}

impl App {
    // A sleeping or disconnected browser cannot keep the camera on a loop.
    // Leave the track in memory, as the native Close button does.
    fn hosted_director_close(&mut self) {
        if self.hosted_director_tick.take().is_some() {
            self.director.d.stop();
            self.director_extra_escape();
            self.panels.director = false;
        }
    }

    pub(super) fn hosted_director_expire(&mut self) {
        let Some(last) = self.hosted_director_tick else {
            return;
        };
        let active = self.director.d.playing() || self.director.extra.taking();
        let timeout = if active { 5 } else { 12 };
        if last.elapsed().as_secs() >= timeout || self.world.teleporting || self.director_restricted() || !self.in_world() {
            self.hosted_director_close();
        }
    }

    pub(super) fn hosted_director(&mut self, args: &Value) -> Result<Value, &'static str> {
        let action = args["action"].as_str().ok_or("missing Director action")?;
        if action == "close" {
            self.hosted_director_close();
            return Ok(json!({"open":false}));
        }
        self.hosted_director_expire();
        if !self.in_world() || self.world.teleporting || self.director_restricted() {
            return Err("Director camera unavailable");
        }
        if action == "open" {
            self.panels.director = true;
        } else if !self.panels.director || self.hosted_director_tick.is_none() {
            return Err("reopen Director to resume");
        }

        let value = &args["value"];
        let on = || value.as_bool().ok_or("invalid Director switch");
        let count = self.director.d.track.len();
        let index = || {
            args["index"]
                .as_u64()
                .filter(|i| *i < count as u64)
                .map(|i| i as usize)
                .ok_or("invalid keyframe")
        };
        let running = self.director.d.playing() || self.director.extra.taking();
        match action {
            "open" | "state" => (),
            "stop" => {
                self.director.d.stop();
                self.director_extra_escape();
            }
            "finish_path" if self.director.extra.taking() => self.director_capture_actions(vec![CaptureAction::Stop]),
            _ if running => return Err("stop playback or path recording first"),
            "take_path" if !self.director.d.track.is_full() => self.director_capture_actions(vec![CaptureAction::Start]),
            "add" if !self.director.d.track.is_full() => self.director_actions(vec![Action::AddKey]),
            "select" => self.director.d.select(index()?),
            "update" => self.director_actions(vec![Action::Update(index()?)]),
            "goto" => self.director_actions(vec![Action::GoTo(index()?)]),
            "remove" => self.director.d.remove(index()?),
            "clear" => self.director.d.clear(),
            "undo" => self.director_actions(vec![Action::Undo]),
            "redo" => self.director_actions(vec![Action::Redo]),
            "play" if self.director.d.can_play() => self.director_actions(vec![Action::Play]),
            "scrub" if count > 0 => self.director.d.scrub(number(value, 0.0..=track::MAX_TIME)?),
            "release" => self.director.d.end_scrub(),
            "rewind" => self.director.d.time = 0.,
            "time" => {
                let time = number(value, 0.0..=track::MAX_TIME)?;
                let i = index()?;
                self.director.d.track.set_time(i, time);
                self.director.d.select(i);
            }
            "duration" if count > 1 => {
                self.director.d.track.set_duration(number(value, track::MIN_GAP..=track::MAX_TIME)?);
                self.director.d.time = self.director.d.time.min(self.director.d.track.duration());
            }
            "even" if count > 1 => self.director.d.track.even_speed(),
            "rest" => self.director.d.track.set_rest(index()?, on()?),
            "ease" => {
                let i = index()?;
                let mut shot = self.director.d.track.keys()[i].shot;
                shot.ease = match value.as_str() {
                    Some("linear") => Ease::Linear,
                    Some("in") => Ease::In,
                    Some("out") => Ease::Out,
                    Some("in_out") => Ease::InOut,
                    _ => return Err("invalid transition"),
                };
                self.director.d.track.set_shot(i, shot);
            }
            "smooth" => self.director.d.track.curve = if on()? { Curve::Smooth } else { Curve::Linear },
            "ends" => self.director.d.track.ease_ends = on()?,
            "loop" => self.director.d.looping = on()?,
            "delay" => self.director.d.start_delay = number(value, director::START_DELAY_RANGE)?,
            "shake" => self.director.d.shake = number(value, 0.0..=1.0)?,
            "lens" => self.director_actions(vec![Action::Lens(number(value, 10.0..=170.0)?.to_radians())]),
            "roll" => self.director_actions(vec![Action::Roll(number(value, -180.0..=180.0)?.to_radians())]),
            "dof" => self.director.d.dof = on()?.then_some(director::DEFAULT_APERTURE),
            "aperture" if self.director.d.dof.is_some() => self.director.d.dof = Some(number(value, director::APERTURE_RANGE)?),
            "focus" => self.director.d.focus = number(value, director::FOCUS_RANGE)?,
            "blur" => self.director.d.motion_blur = on()?.then_some(director::DEFAULT_SHUTTER),
            "shutter" if self.director.d.motion_blur.is_some() => {
                self.director.d.motion_blur = Some(number(value, director::SHUTTER_RANGE)?)
            }
            _ => return Err("invalid Director action"),
        }
        self.hosted_director_tick = Some(Instant::now());
        let live = self.director_live();
        let d = &self.director.d;
        let keys: Vec<_> = d
            .track
            .keys()
            .iter()
            .map(|k| json!({"time":k.time,"rest":k.rest,"ease":k.shot.ease}))
            .collect();
        Ok(json!({
            "open":true, "keys":keys, "selected":d.selected, "time":d.time, "duration":d.track.duration(),
            "can_undo":live.can_undo, "can_redo":live.can_redo, "playing":d.playing(),
            "taking":self.director.extra.taking(), "countdown":d.countdown(), "loop":d.looping,
            "delay":d.start_delay, "shake":d.shake, "smooth":d.track.curve==Curve::Smooth,
            "ends":d.track.ease_ends, "lens":live.fov.to_degrees(), "roll":live.roll.to_degrees(),
            "aperture":d.dof, "focus":d.focus, "shutter":d.motion_blur
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_director_values() {
        assert_eq!(number(&json!(0.25), 0.0..=1.0), Ok(0.25));
        for invalid in [json!(true), json!("0.25"), json!(-0.01), json!(1e55), Value::Null] {
            assert!(number(&invalid, 0.0..=1.0).is_err());
        }
    }
}
