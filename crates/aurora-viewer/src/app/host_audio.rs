//! Playback-only hosted audio and the native volume/effects controls.
//! No upload, recording, device discovery, stream URL, credentials or voice.
use super::App;
use crate::settings::{AudioSettings, VoiceEar};
use crate::ui_sound::{ImSoundMode, UiSound};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};

const INVALID: &str = "Invalid sound setting.";

// Only cues triggered by the native worker. Leave window, mouse, voice,
// input-device, asset picker and tracking sounds to the desktop viewer.
const CUES: &[UiSound] = &[
    UiSound::FriendshipOffer,
    UiSound::GroupInvitation,
    UiSound::GroupNotice,
    UiSound::InventoryOffer,
    UiSound::MovelockToggle,
    UiSound::MoneyChangeDown,
    UiSound::MoneyChangeUp,
    UiSound::NearbyChat,
    UiSound::ScriptFloaterOpen,
    UiSound::ScriptFloaterClose,
    UiSound::TeleportOffer,
    UiSound::TeleportOut,
    UiSound::Restart,
    UiSound::RadarChatEnter,
    UiSound::RadarChatLeave,
    UiSound::RadarDrawEnter,
    UiSound::RadarDrawLeave,
    UiSound::RadarRegionEnter,
    UiSound::RadarRegionLeave,
    UiSound::RadarAgeAlert,
];

fn state(s: &AudioSettings) -> Value {
    json!({
        "volume":&s.volume[..4],"muted":&s.muted[..4],"enabled":&s.enabled[..4],
        "perceptual_volume":s.perceptual_volume,"ui_sounds":s.ui_sounds,
        "im_mode":s.ui.im_mode,"group_mode":s.ui.group_mode,"conf_mode":s.ui.conf_mode,
        "cues":CUES.iter().map(|sound|{
            let e=sound.entry();
            json!({"key":e.name,"label":(e.label)(),"on":s.ui.plays(*sound)})
        }).collect::<Vec<_>>(),
        "collision_sounds":s.collision_sounds,"gesture_sounds":s.gesture_sounds,
        "media_sounds_ear":s.media_sounds_ear,
        "auto_unmute_ambient":s.auto_unmute_ambient,"auto_unmute_sounds":s.auto_unmute_sounds,
        "doppler":s.doppler,"sound_occlusion":s.sound_occlusion,
        "sound_hrtf":s.sound_hrtf,"sound_reverb":s.sound_reverb
    })
}

fn change(s: &mut AudioSettings, patch: &Value) -> Result<(), &'static str> {
    let map = patch.as_object().filter(|m| !m.is_empty()).ok_or(INVALID)?;
    let mut next = s.clone();
    for (key, value) in map {
        let boolean = || value.as_bool().ok_or(INVALID);
        let number = |hi: f64| value.as_f64().filter(|v| (0.0..=hi).contains(v)).map(|v| v as f32).ok_or(INVALID);
        match key.as_str() {
            "perceptual_volume" => next.perceptual_volume = boolean()?,
            "ui_sounds" => next.ui_sounds = boolean()?,
            "im_mode" | "group_mode" | "conf_mode" => {
                let mode = serde_json::from_value::<ImSoundMode>(value.clone()).map_err(|_| INVALID)?;
                match key.as_str() {
                    "im_mode" => next.ui.im_mode = mode,
                    "group_mode" => next.ui.group_mode = mode,
                    _ => next.ui.conf_mode = mode,
                }
            }
            name if name.starts_with("cue.") => {
                let cue = CUES.iter().find(|cue| cue.entry().name == &name[4..]).ok_or(INVALID)?;
                next.ui.set_plays(*cue, boolean()?);
            }
            "collision_sounds" => next.collision_sounds = boolean()?,
            "gesture_sounds" => next.gesture_sounds = boolean()?,
            "media_sounds_ear" => {
                next.media_sounds_ear = match value.as_str() {
                    Some("Camera") => VoiceEar::Camera,
                    Some("Avatar") => VoiceEar::Avatar,
                    _ => return Err(INVALID),
                }
            }
            "auto_unmute_ambient" => next.auto_unmute_ambient = boolean()?,
            "auto_unmute_sounds" => next.auto_unmute_sounds = boolean()?,
            "doppler" => next.doppler = number(2.)?,
            "sound_occlusion" => next.sound_occlusion = boolean()?,
            "sound_hrtf" => next.sound_hrtf = boolean()?,
            "sound_reverb" => next.sound_reverb = boolean()?,
            other => {
                let (field, index) = other.split_once('.').ok_or(INVALID)?;
                let i = index.parse::<usize>().ok().filter(|i| *i < 4).ok_or(INVALID)?;
                match field {
                    "volume" => next.volume[i] = number(1.)?,
                    "enabled" if i > 0 => next.enabled[i] = boolean()?,
                    "muted" => next.muted[i] = boolean()?,
                    _ => return Err(INVALID),
                }
            }
        }
    }
    *s = next;
    Ok(())
}

impl App {
    pub(super) fn hosted_audio(&mut self, args: &Value) -> Result<Value, &'static str> {
        let scope = self.hosted_scope().ok_or("No active session.")?;
        match args["action"].as_str() {
            Some("state") => {}
            Some("changes") => {
                change(&mut self.settings.audio, &args["changes"])?;
                self.settings.save();
            }
            Some("pull") => {
                let offset = args["offset"].as_u64().ok_or("Missing playback cursor.")?;
                let engine = self.audio_engine.as_ref().ok_or("Audio unavailable.")?;
                if self.settings.audio.muted[0] || self.settings.audio.volume[0] <= 0. {
                    return Ok(json!({"muted":true}));
                }
                let (cursor, pcm) = engine.hosted_pcm(scope.as_u128(), offset).unwrap_or((offset, Vec::new()));
                let frames = pcm.len() / 4;
                let encoded = if pcm.iter().any(|v| *v != 0) {
                    STANDARD.encode(&pcm)
                } else {
                    String::new()
                };
                return Ok(json!({"offset":cursor,"frames":frames,"pcm":encoded}));
            }
            _ => return Err("Unknown audio action."),
        }
        Ok(json!({"settings":state(&self.settings.audio),"available":self.audio_engine.is_some()}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hosted_audio_cannot_select_devices_voice_or_streams() {
        let mut audio = AudioSettings::default();
        let initial = audio.clone();
        for patch in [
            json!({"volume.0":0.4,"voice_enabled":true}),
            json!({"output_device":"default"}),
            json!({"enabled.6":true}),
            json!({"enabled.0":false}),
            json!({"muted.4":false}),
            json!({"volume.1":1.1}),
            json!({"doppler":-1.0}),
            json!({"music_autoplay":true}),
        ] {
            assert!(change(&mut audio, &patch).is_err());
            assert_eq!(audio, initial);
        }
        change(&mut audio, &json!({"volume.0":0.3,"enabled.1":false,"sound_hrtf":true})).unwrap();
        let public = state(&audio);
        assert_eq!(public["volume"].as_array().unwrap().len(), 4);
        assert_eq!(public["sound_hrtf"], true);
        assert!(public.get("input_device").is_none());
        assert!(public.get("saved_streams").is_none());
    }
}
