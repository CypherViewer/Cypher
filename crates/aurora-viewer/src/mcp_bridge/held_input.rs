//! Short, renewable leases for MCP-owned native movement keys.
use crate::agent::MoveInput;
use folderstorm_mcp_bridge::{ErrorCode, ToolError};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Temporary automation policy for a login. Authorized simulated input works independently of window focus by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct Mode {
    pub background_inputs: bool,
    pub foreground_rendering: bool,
}

impl Default for Mode {
    fn default() -> Self {
        Self {
            background_inputs: true,
            foreground_rendering: false,
        }
    }
}

impl Mode {
    pub fn enabled(self) -> bool {
        self.background_inputs || self.foreground_rendering
    }

    pub fn patch(&mut self, background_inputs: Option<bool>, foreground_rendering: Option<bool>) {
        if let Some(enabled) = background_inputs {
            self.background_inputs = enabled;
        }
        if let Some(enabled) = foreground_rendering {
            self.foreground_rendering = enabled;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Forward,
    Back,
    TurnLeft,
    TurnRight,
    StrafeLeft,
    StrafeRight,
    Up,
    Down,
    Brake,
    MouseLeft,
    MouseRight,
}

impl Key {
    fn name(self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Back => "back",
            Self::TurnLeft => "turn_left",
            Self::TurnRight => "turn_right",
            Self::StrafeLeft => "strafe_left",
            Self::StrafeRight => "strafe_right",
            Self::Up => "up",
            Self::Down => "down",
            Self::Brake => "brake",
            Self::MouseLeft => "mouse_left",
            Self::MouseRight => "mouse_right",
        }
    }

    fn parse(value: &Value) -> Result<Self, ToolError> {
        [
            Self::Forward,
            Self::Back,
            Self::TurnLeft,
            Self::TurnRight,
            Self::StrafeLeft,
            Self::StrafeRight,
            Self::Up,
            Self::Down,
            Self::Brake,
            Self::MouseLeft,
            Self::MouseRight,
        ]
        .into_iter()
        .find(|key| value.as_str() == Some(key.name()))
        .ok_or_else(|| ToolError::new(ErrorCode::InvalidArguments, "unknown movement key"))
    }

    pub fn apply(self, input: &mut MoveInput) {
        match self {
            Self::Forward => input.forward = true,
            Self::Back => input.back = true,
            Self::TurnLeft => input.turn_left = true,
            Self::TurnRight => input.turn_right = true,
            Self::StrafeLeft => input.strafe_left = true,
            Self::StrafeRight => input.strafe_right = true,
            Self::Up => input.up = true,
            Self::Down => input.down = true,
            Self::Brake => input.stop = true,
            Self::MouseLeft | Self::MouseRight => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub keys: Vec<Key>,
    pub duration: Duration,
}

impl Request {
    pub fn parse(args: &Value) -> Result<Self, ToolError> {
        let invalid = || {
            ToolError::new(
                ErrorCode::InvalidArguments,
                "expected distinct keys and duration_ms between 100 and 5000",
            )
        };
        let values = args["keys"].as_array().filter(|a| a.len() <= 11).ok_or_else(invalid)?;
        let mut keys = Vec::new();
        for value in values {
            let key = Key::parse(value)?;
            if keys.contains(&key) {
                return Err(invalid());
            }
            keys.push(key);
        }
        let duration = args["duration_ms"]
            .as_u64()
            .filter(|v| (100..=5000).contains(v))
            .ok_or_else(invalid)?;
        Ok(Self {
            keys,
            duration: Duration::from_millis(duration),
        })
    }
}

/// A finite sequence shares the same native, frame-owned lease as a single hold.
pub fn parse_sequence(args: &Value) -> Result<Vec<Request>, ToolError> {
    let invalid = || ToolError::new(ErrorCode::InvalidArguments, "expected 1 to 32 input steps, at most 30000 ms total");
    let steps = args["steps"]
        .as_array()
        .filter(|steps| (1..=32).contains(&steps.len()))
        .ok_or_else(invalid)?;
    let mut requests = Vec::with_capacity(steps.len());
    for step in steps {
        if step
            .as_object()
            .is_none_or(|step| step.len() != 2 || !step.contains_key("keys") || !step.contains_key("duration_ms"))
        {
            return Err(invalid());
        }
        requests.push(Request::parse(step)?);
    }
    if requests.iter().map(|request| request.duration).sum::<Duration>() > Duration::from_secs(30) {
        return Err(invalid());
    }
    Ok(requests)
}

struct TimedStep {
    keys: Vec<Key>,
    deadline: Instant,
    index: usize,
}

#[derive(Default)]
pub struct Lease {
    steps: VecDeque<TimedStep>,
    last_release: Option<&'static str>,
}

impl Lease {
    pub fn replace(&mut self, request: Request, now: Instant) {
        self.steps.clear();
        self.last_release = request.keys.is_empty().then_some("explicit_release");
        if !request.keys.is_empty() {
            self.steps.push_back(TimedStep {
                keys: request.keys,
                deadline: now + request.duration,
                index: 0,
            });
        }
    }

    pub fn replace_sequence(&mut self, mut requests: Vec<Request>, now: Instant) {
        if requests.len() == 1
            && let Some(request) = requests.pop()
        {
            self.replace(request, now);
            return;
        }
        self.steps.clear();
        self.last_release = None;
        let mut deadline = now;
        for (index, request) in requests.into_iter().enumerate() {
            deadline += request.duration;
            self.steps.push_back(TimedStep {
                keys: request.keys,
                deadline,
                index,
            });
        }
    }

    pub fn clear(&mut self) {
        self.cancel("cleared");
    }

    pub fn cancel(&mut self, reason: &'static str) {
        if !self.steps.is_empty() {
            self.last_release = Some(reason);
        }
        self.steps.clear();
    }

    pub fn active(&self, now: Instant) -> bool {
        self.steps.back().is_some_and(|step| now < step.deadline)
    }

    pub fn frame(&mut self, allowed: bool, now: Instant) -> Vec<Key> {
        if !allowed {
            self.cancel("permission_or_viewer_unavailable");
        }
        let had_steps = !self.steps.is_empty();
        while self.steps.front().is_some_and(|step| step.deadline <= now) {
            self.steps.pop_front();
        }
        if had_steps && self.steps.is_empty() {
            self.last_release = Some("expired");
        }
        self.steps.front().map_or_else(Vec::new, |step| step.keys.clone())
    }

    pub fn status(&self, now: Instant) -> Value {
        let current = self.steps.iter().find(|step| now < step.deadline);
        let keys: Vec<_> = current.map_or_else(Vec::new, |step| step.keys.iter().map(|key| key.name()).collect());
        json!({"keys":keys,"remaining_ms":current.map_or(0, |step| step.deadline.saturating_duration_since(now).as_millis() as u64),"step_index":current.map(|step|step.index),"sequence_remaining_ms":self.steps.back().map_or(0, |step|step.deadline.saturating_duration_since(now).as_millis() as u64),"last_release_reason":self.last_release})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renewing_a_combined_hold_before_expiry_keeps_both_levels_continuous() {
        let start = Instant::now();
        let keys = json!({"keys":["forward", "turn_left"], "duration_ms":1000});
        let mut lease = Lease::default();
        lease.replace(Request::parse(&keys).expect("hold"), start);
        let renewal = start + Duration::from_millis(700);
        assert_eq!(lease.frame(true, renewal), vec![Key::Forward, Key::TurnLeft]);
        lease.replace(Request::parse(&keys).expect("renewal"), renewal);
        assert_eq!(
            lease.frame(true, start + Duration::from_millis(1100)),
            vec![Key::Forward, Key::TurnLeft]
        );
        lease.cancel("manual_movement");
        assert!(lease.frame(true, start + Duration::from_millis(1200)).is_empty());
    }

    #[test]
    fn replace_expire_and_cancel_only_owned_keys() {
        let start = Instant::now();
        let mut lease = Lease::default();
        let request = Request::parse(&json!({"keys":["forward","turn_left"],"duration_ms":1000})).unwrap();
        lease.replace(request, start);
        let mut input = MoveInput::default();
        for key in lease.frame(true, start) {
            key.apply(&mut input);
        }
        assert!(input.forward && input.turn_left && !input.back);
        assert_eq!(lease.status(start)["keys"], json!(["forward", "turn_left"]));
        lease.replace(Request::parse(&json!({"keys":["back"],"duration_ms":500})).unwrap(), start);
        assert_eq!(lease.frame(true, start), vec![Key::Back]);
        assert!(lease.frame(true, start + Duration::from_millis(500)).is_empty());
        lease.replace(Request::parse(&json!({"keys":["up"],"duration_ms":100})).unwrap(), start);
        assert!(lease.frame(false, start).is_empty());
        assert!(lease.frame(true, start).is_empty());
    }

    #[test]
    fn release_all_and_mouse_button_are_independent_of_movement() {
        let now = Instant::now();
        let mut lease = Lease::default();
        lease.replace(
            Request::parse(&json!({"keys":["mouse_left","forward"], "duration_ms":100})).unwrap(),
            now,
        );
        assert_eq!(lease.frame(true, now), vec![Key::MouseLeft, Key::Forward]);
        lease.replace(Request::parse(&json!({"keys":[], "duration_ms":100})).unwrap(), now);
        assert!(!lease.active(now));
        assert_eq!(lease.status(now)["remaining_ms"], 0);
    }

    #[test]
    fn sequence_preserves_release_intervals_skips_expired_steps_and_cancels() {
        let start = Instant::now();
        let steps = json!({"steps":[{"keys":["forward","mouse_left"],"duration_ms":200},{"keys":[],"duration_ms":300},{"keys":["back"],"duration_ms":400}]});
        let mut lease = Lease::default();
        lease.replace_sequence(parse_sequence(&steps).unwrap(), start);
        assert_eq!(lease.frame(true, start), vec![Key::Forward, Key::MouseLeft]);
        let pause = start + Duration::from_millis(250);
        assert!(lease.active(pause));
        assert!(lease.frame(true, pause).is_empty());
        assert_eq!(lease.status(pause)["step_index"], 1);
        let reverse = start + Duration::from_millis(600);
        assert_eq!(lease.frame(true, reverse), vec![Key::Back]);
        assert_eq!(lease.status(reverse)["sequence_remaining_ms"], 300);
        assert!(lease.frame(false, reverse).is_empty());
        assert!(!lease.active(reverse));
        assert_eq!(lease.status(reverse)["last_release_reason"], "permission_or_viewer_unavailable");
        lease.replace_sequence(parse_sequence(&steps).unwrap(), start);
        assert_eq!(lease.frame(true, reverse), vec![Key::Back]);
        assert!(lease.frame(true, start + Duration::from_millis(900)).is_empty());
        assert!(!lease.active(start + Duration::from_millis(900)));
        assert!(parse_sequence(&json!({"steps":vec![json!({"keys":["up"],"duration_ms":5000});7]})).is_err());
        assert!(parse_sequence(&json!({"steps":[{"keys":[],"duration_ms":100,"extra":true}]})).is_err());
    }

    #[test]
    fn right_mouse_uses_its_own_native_button_lease() {
        let mut lease = Lease::default();
        let now = Instant::now();
        lease.replace(
            Request::parse(&json!({"keys":["mouse_right","turn_left"],"duration_ms":200})).unwrap(),
            now,
        );
        assert_eq!(lease.frame(true, now), vec![Key::MouseRight, Key::TurnLeft]);
        let mut input = MoveInput::default();
        Key::MouseRight.apply(&mut input);
        assert!(!input.forward && !input.back && !input.turn_left && !input.turn_right);
        assert!(lease.frame(false, now).is_empty());
    }

    #[test]
    fn rejects_unbounded_or_duplicate_input() {
        for args in [
            json!({"keys":["forward"],"duration_ms":5001}),
            json!({"keys":["up","up"],"duration_ms":500}),
            json!({"keys":["unknown"],"duration_ms":500}),
        ] {
            assert!(Request::parse(&args).is_err());
        }
    }
}
