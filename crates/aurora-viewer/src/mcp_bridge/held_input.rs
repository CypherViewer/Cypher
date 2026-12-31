//! Short, renewable leases for MCP-owned native movement keys.
use crate::agent::MoveInput;
use folderstorm_mcp_bridge::{ErrorCode, ToolError};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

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
            Self::MouseLeft => {}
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
        let values = args["keys"].as_array().filter(|a| a.len() <= 10).ok_or_else(invalid)?;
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

#[derive(Default)]
pub struct Lease {
    keys: Vec<Key>,
    deadline: Option<Instant>,
}

impl Lease {
    pub fn replace(&mut self, request: Request, now: Instant) {
        self.keys = request.keys;
        self.deadline = (!self.keys.is_empty()).then_some(now + request.duration);
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn active(&self, now: Instant) -> bool {
        self.deadline.is_some_and(|end| now < end)
    }

    pub fn frame(&mut self, allowed: bool, now: Instant) -> Vec<Key> {
        if !allowed || !self.active(now) {
            self.clear();
        }
        self.keys.clone()
    }

    pub fn status(&self, now: Instant) -> Value {
        let keys: Vec<_> = if self.active(now) {
            self.keys.iter().map(|key| key.name()).collect()
        } else {
            Vec::new()
        };
        json!({"keys": keys, "remaining_ms": self.deadline.map_or(0, |end| end.saturating_duration_since(now).as_millis() as u64)})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
