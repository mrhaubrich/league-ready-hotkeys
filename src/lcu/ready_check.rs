use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

use super::READY_CHECK;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadyCheckResponse {
    None,
    Accepted,
    Declined,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReadyCheck {
    pub active: bool,
    pub response: ReadyCheckResponse,
    /// Seconds elapsed since the ready check began, as reported by LCU.
    pub timer: f32,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ReadyCheckError {
    #[error("ready-check payload is not an object")]
    NotObject,
    #[error("ready-check state is missing or invalid")]
    InvalidState,
    #[error("ready-check player response is invalid")]
    InvalidResponse,
    #[error("ready-check timer is missing or invalid")]
    InvalidTimer,
    #[error("event payload is not a ready-check update")]
    NotReadyCheckEvent,
}

#[derive(Deserialize)]
struct ReadyCheckPayload {
    state: String,
    #[serde(rename = "playerResponse")]
    player_response: String,
    timer: f32,
}

pub fn parse_ready_check(value: &Value) -> Result<ReadyCheck, ReadyCheckError> {
    let payload: ReadyCheckPayload = ReadyCheckPayload::deserialize(value).map_err(|error| {
        if value.is_object() && error.to_string().contains("playerResponse") {
            ReadyCheckError::InvalidResponse
        } else if value.is_object() && error.to_string().contains("timer") {
            ReadyCheckError::InvalidTimer
        } else if value.is_object() {
            ReadyCheckError::InvalidState
        } else {
            ReadyCheckError::NotObject
        }
    })?;
    payload.into_ready_check()
}

impl ReadyCheckPayload {
    fn into_ready_check(self) -> Result<ReadyCheck, ReadyCheckError> {
        let response = match self.player_response.as_str() {
            "None" => ReadyCheckResponse::None,
            "Accepted" => ReadyCheckResponse::Accepted,
            "Declined" => ReadyCheckResponse::Declined,
            _ => return Err(ReadyCheckError::InvalidResponse),
        };
        if !self.timer.is_finite() || self.timer < 0.0 {
            return Err(ReadyCheckError::InvalidTimer);
        }
        Ok(ReadyCheck {
            active: self.state == "InProgress" && response == ReadyCheckResponse::None,
            response,
            timer: self.timer,
        })
    }
}

/// Decode HTTP bodies directly into the typed payload. Invalid contracts are
/// treated as inactive, while malformed JSON remains a transport error.
pub(crate) fn parse_ready_check_json(
    bytes: &[u8],
) -> Result<Option<ReadyCheck>, serde_json::Error> {
    match serde_json::from_slice::<ReadyCheckPayload>(bytes) {
        Ok(payload) => Ok(payload.into_ready_check().ok()),
        Err(error) if error.is_data() => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn parse_ready_check_event(event: &Value) -> Result<ReadyCheck, ReadyCheckError> {
    let object = event
        .as_object()
        .ok_or(ReadyCheckError::NotReadyCheckEvent)?;
    if object.get("uri").and_then(Value::as_str) != Some(READY_CHECK) {
        return Err(ReadyCheckError::NotReadyCheckEvent);
    }
    parse_ready_check(
        object
            .get("data")
            .ok_or(ReadyCheckError::NotReadyCheckEvent)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    #[ignore = "manual sanitized parsing benchmark"]
    fn benchmark_sanitized_payloads() {
        use std::hint::black_box;
        use std::time::Instant;

        let value = json!({"state":"InProgress","playerResponse":"None","timer":3.0,
            "extra":{"items":[1,2,3],"label":"fixture"}});
        let iterations = 100_000;
        let start = Instant::now();
        for _ in 0..iterations {
            let payload: ReadyCheckPayload =
                serde_json::from_value(black_box(&value).clone()).unwrap();
            black_box(payload);
        }
        let cloned = start.elapsed();
        let start = Instant::now();
        for _ in 0..iterations {
            let payload = ReadyCheckPayload::deserialize(black_box(&value)).unwrap();
            black_box(payload);
        }
        let borrowed = start.elapsed();
        println!("{iterations} sanitized payloads: cloned={cloned:?} borrowed={borrowed:?}");
    }

    #[test]
    fn typed_http_payload_preserves_contract_behavior() {
        let valid = br#"{"state":"InProgress","playerResponse":"None","timer":3.0,"extra":true}"#;
        let value: Value = serde_json::from_slice(valid).unwrap();
        assert_eq!(
            parse_ready_check_json(valid).unwrap(),
            parse_ready_check(&value).ok()
        );
        assert_eq!(
            parse_ready_check_json(br#"{"state":"InProgress"}"#).unwrap(),
            None
        );
        assert_eq!(
            parse_ready_check_json(
                br#"{"state":"InProgress","playerResponse":"Unknown","timer":1}"#
            )
            .unwrap(),
            None
        );
        assert!(parse_ready_check_json(b"{").is_err());
    }

    #[test]
    fn only_unanswered_in_progress_is_active() {
        let value = json!({"state":"InProgress","playerResponse":"None","timer":3.0});
        assert_eq!(
            parse_ready_check(&value).unwrap(),
            ReadyCheck {
                active: true,
                response: ReadyCheckResponse::None,
                timer: 3.0
            }
        );
        let accepted = json!({"state":"InProgress","playerResponse":"Accepted","timer":4.0});
        assert!(!parse_ready_check(&accepted).unwrap().active);
    }

    #[test]
    fn parses_lcu_event() {
        let event = json!({"uri": READY_CHECK, "data": {"state":"InProgress","playerResponse":"None","timer":1.0}});
        assert!(parse_ready_check_event(&event).unwrap().active);
    }

    #[test]
    fn ignores_unrelated_event() {
        let event = json!({"uri":"/lol-gameflow/v1/session", "data": {}});
        assert_eq!(
            parse_ready_check_event(&event),
            Err(ReadyCheckError::NotReadyCheckEvent)
        );
    }

    #[test]
    fn rejects_missing_or_negative_timer() {
        assert_eq!(
            parse_ready_check(&json!({"state":"InProgress","playerResponse":"None"})),
            Err(ReadyCheckError::InvalidTimer)
        );
        assert_eq!(
            parse_ready_check(&json!({"state":"InProgress","playerResponse":"None","timer":-1.0})),
            Err(ReadyCheckError::InvalidTimer)
        );
    }
}
