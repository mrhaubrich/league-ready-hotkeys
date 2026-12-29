#![cfg(windows)]

use futures_util::{SinkExt, StreamExt};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::Value;
use std::time::Duration;
use thiserror::Error;
use tokio_tungstenite::{
    connect_async_tls_with_config,
    tungstenite::{client::IntoClientRequest, Message},
    Connector,
};

use super::{
    parse_ready_check, ready_check::parse_ready_check_json, LcuCredentials, ReadyCheck, ACCEPT,
    DECLINE, READY_CHECK,
};
use crate::reconnect::ReconnectPolicy;

pub const LCU_CONNECT_TIMEOUT: Duration = Duration::from_millis(250);
pub const LCU_REQUEST_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Deserialize)]
struct EventPayload {
    uri: String,
    data: Value,
}

#[derive(Debug, Error)]
pub enum TransportError {
    #[error("LCU request failed")]
    Request(#[source] reqwest::Error),
    #[error("LCU returned HTTP status {0}")]
    Status(StatusCode),
    #[error("LCU WebSocket failed: {0}")]
    WebSocket(#[source] Box<tokio_tungstenite::tungstenite::Error>),
    #[error("LCU event payload is invalid: {0}")]
    Event(String),
    #[error("LCU TLS setup failed: {0}")]
    Tls(String),
}

#[derive(Deserialize, Debug)]
pub struct Champion {
    pub id: i32,
    pub name: String,
    pub alias: String,
}

fn parse_catalog(bytes: &[u8]) -> Option<Vec<Champion>> {
    let mut rows: Vec<Champion> = serde_json::from_slice(bytes).ok()?;
    rows.retain(|c| c.id > 0 && !c.name.trim().is_empty() && !c.alias.starts_with("Jade_"));
    rows.sort_by_cached_key(|c| c.name.to_lowercase());
    let mut ids = std::collections::HashSet::new();
    rows.retain(|c| ids.insert(c.id));
    (!rows.is_empty()).then_some(rows)
}

// Called only on a settings worker. Never query a live draft or account inventory.
pub fn load_champion_catalog() -> Option<Vec<Champion>> {
    let path = super::discover_lockfile().ok()?;
    let credentials = super::parse_lockfile(&std::fs::read_to_string(path).ok()?).ok()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;
    runtime.block_on(async {
        let client = LcuClient::new(&credentials).ok()?;
        let response = client
            .client
            .get(format!(
                "{}/lol-game-data/assets/v1/champion-summary.json",
                client.base_url
            ))
            .basic_auth("riot", Some(&client.password))
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        parse_catalog(&response.bytes().await.ok()?)
    })
}

pub struct LcuClient {
    client: Client,
    base_url: String,
    password: String,
}

impl LcuClient {
    pub fn new(credentials: &LcuCredentials) -> Result<Self, reqwest::Error> {
        // The LCU uses a self-signed certificate. This client is constructed only
        // from a parsed lockfile and always targets literal loopback.
        let client = Client::builder()
            .danger_accept_invalid_certs(true)
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(LCU_CONNECT_TIMEOUT)
            .read_timeout(LCU_REQUEST_TIMEOUT)
            .timeout(LCU_REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            client,
            base_url: credentials.base_url(),
            password: credentials.password.clone(),
        })
    }

    pub async fn ready_check(&self) -> Result<Option<ReadyCheck>, TransportError> {
        let response = self
            .client
            .get(format!("{}{}", self.base_url, READY_CHECK))
            .basic_auth("riot", Some(&self.password))
            .send()
            .await
            .map_err(TransportError::Request)?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let response = response
            .error_for_status()
            .map_err(TransportError::Request)?;
        let body = response.bytes().await.map_err(TransportError::Request)?;
        parse_ready_check_json(&body)
            .map_err(|_| TransportError::Event("invalid HTTP JSON".to_owned()))
    }

    pub async fn accept(&self) -> Result<(), TransportError> {
        self.action(ACCEPT).await
    }
    pub async fn decline(&self) -> Result<(), TransportError> {
        self.action(DECLINE).await
    }

    pub async fn next_ready_check_event(&self) -> Result<ReadyCheck, TransportError> {
        let websocket_url = self.base_url.replacen("https://", "wss://", 1);
        let mut request = websocket_url
            .into_client_request()
            .map_err(|error| TransportError::WebSocket(Box::new(error)))?;
        let value = format!("riot:{}", self.password);
        let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, value);
        request.headers_mut().insert(
            "Authorization",
            format!("Basic {encoded}")
                .parse()
                .expect("basic auth header"),
        );
        request.headers_mut().insert(
            "Origin",
            format!(
                "https://127.0.0.1:{}",
                self.base_url.rsplit(':').next().unwrap_or_default()
            )
            .parse()
            .expect("origin header"),
        );
        let tls = native_tls::TlsConnector::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .map_err(|error| TransportError::Tls(error.to_string()))?;
        let connector = Connector::NativeTls(tls);
        let (mut socket, _) = connect_async_tls_with_config(request, None, false, Some(connector))
            .await
            .map_err(|error| TransportError::WebSocket(Box::new(error)))?;
        socket
            .send(Message::Text(r#"[5,"OnJsonApiEvent"]"#.into()))
            .await
            .map_err(|error| TransportError::WebSocket(Box::new(error)))?;
        while let Some(message) = socket.next().await {
            let message = message.map_err(|error| TransportError::WebSocket(Box::new(error)))?;
            if let Message::Text(text) = message {
                let Ok((_, _, payload)) = serde_json::from_str::<(
                    serde::de::IgnoredAny,
                    serde::de::IgnoredAny,
                    EventPayload,
                )>(&text) else {
                    continue;
                };
                if payload.uri == READY_CHECK {
                    return parse_ready_check(&payload.data)
                        .map_err(|error| TransportError::Event(error.to_string()));
                }
            }
        }
        Err(TransportError::WebSocket(Box::new(
            tokio_tungstenite::tungstenite::Error::ConnectionClosed,
        )))
    }

    pub async fn next_ready_check_event_with_retry(
        &self,
        attempts: u32,
    ) -> Result<ReadyCheck, TransportError> {
        let policy = ReconnectPolicy::default();
        let mut attempt = 0;
        loop {
            match self.next_ready_check_event().await {
                Ok(event) => return Ok(event),
                Err(error) if attempt < attempts => {
                    tokio::time::sleep(policy.delay(attempt)).await;
                    attempt += 1;
                    let _ = &error;
                }
                Err(error) => return Err(error),
            }
        }
    }

    async fn action(&self, path: &str) -> Result<(), TransportError> {
        let response = self
            .client
            .post(format!("{}{}", self.base_url, path))
            .basic_auth("riot", Some(&self.password))
            .send()
            .await
            .map_err(TransportError::Request)?;
        response
            .error_for_status()
            .map(|_| ())
            .map_err(TransportError::Request)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn catalog_filters_placeholder_and_variants() {
        let rows=super::parse_catalog(br#"[{"id":-1,"name":"None","alias":"None"},{"id":60001,"name":"Annie","alias":"Jade_Annie"},{"id":2,"name":"Olaf","alias":"Olaf"},{"id":1,"name":"Annie","alias":"Annie"}]"#).unwrap();
        assert_eq!(rows.iter().map(|c| c.id).collect::<Vec<_>>(), [1, 2]);
        assert!(super::parse_catalog(b"[]").is_none());
        assert!(super::parse_catalog(b"invalid").is_none());
    }
    #[test]
    #[ignore = "requires running League client"]
    fn local_champion_catalog() {
        let rows = super::load_champion_catalog().expect("LCU catalog unavailable");
        assert!(rows.iter().any(|c| c.id == 1));
        println!("Loaded {} champions", rows.len());
    }

    use super::*;

    #[test]
    fn event_envelope_tolerates_extra_payload_fields() {
        let text = r#"[8,"OnJsonApiEvent",{"uri":"/lol-matchmaking/v1/ready-check","data":{"state":"InProgress","playerResponse":"None","timer":2.0},"extra":true}]"#;
        let (_, _, payload) =
            serde_json::from_str::<(serde::de::IgnoredAny, serde::de::IgnoredAny, EventPayload)>(
                text,
            )
            .unwrap();
        assert_eq!(payload.uri, READY_CHECK);
        assert!(parse_ready_check(&payload.data).unwrap().active);
    }

    #[test]
    #[ignore = "manual sanitized event benchmark"]
    fn benchmark_sanitized_event_envelopes() {
        use std::hint::black_box;
        use std::time::Instant;

        let text = r#"[8,"OnJsonApiEvent",{"uri":"/lol-matchmaking/v1/ready-check","data":{"state":"InProgress","playerResponse":"None","timer":2.0},"eventType":"Update"}]"#;
        let start = Instant::now();
        for _ in 0..100_000 {
            let value: Value = serde_json::from_str(black_box(text)).unwrap();
            black_box(super::super::parse_ready_check_event(&value[2]).unwrap());
        }
        let original = start.elapsed();
        let start = Instant::now();
        for _ in 0..100_000 {
            let (_, _, payload) = serde_json::from_str::<(
                serde::de::IgnoredAny,
                serde::de::IgnoredAny,
                EventPayload,
            )>(black_box(text))
            .unwrap();
            black_box(parse_ready_check(&payload.data).unwrap());
        }
        println!(
            "100000 sanitized events: original={original:?} typed={:?}",
            start.elapsed()
        );
    }
}
