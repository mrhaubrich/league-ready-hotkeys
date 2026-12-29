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

#[derive(Deserialize, serde::Serialize, Debug)]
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

/// Cache only display metadata. A failed refresh must not erase a good catalog.
pub fn settings_catalog() -> (Vec<Champion>, bool) {
    let path = std::env::var_os("LOCALAPPDATA").map(|root| {
        std::path::PathBuf::from(root)
            .join("LeagueReadyHotkeys")
            .join("champions-v1.json")
    });
    catalog_or_cache(load_champion_catalog(), path.as_deref())
}

fn catalog_or_cache(
    live: Option<Vec<Champion>>,
    path: Option<&std::path::Path>,
) -> (Vec<Champion>, bool) {
    if let Some(rows) = live.filter(|rows| !rows.is_empty()) {
        if let Some(path) = path {
            let _ = store_catalog(path, &rows);
        }
        return (rows, false);
    }
    let cached = path.and_then(|path| {
        if std::fs::metadata(path).ok()?.len() > 1024 * 1024 {
            return None;
        }
        parse_catalog(&std::fs::read(path).ok()?)
    });
    (cached.unwrap_or_default(), true)
}

fn store_catalog(path: &std::path::Path, rows: &[Champion]) -> std::io::Result<()> {
    let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
    std::fs::create_dir_all(dir)?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer(&mut tmp, rows)?;
    tmp.persist(path)?;
    Ok(())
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

// Resolve the credentials once per picker session. Only numeric catalog IDs
// may enter the asset path. Never follow asset URLs supplied by an import.
pub fn portrait_worker(
    requests: std::sync::mpsc::Receiver<i32>,
    mut deliver: impl FnMut(i32, image::RgbaImage),
) {
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let mut client = None;
    for id in requests {
        if id <= 0 {
            continue;
        }
        if client.is_none() {
            client = super::discover_lockfile()
                .ok()
                .and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|data| super::parse_lockfile(&data).ok())
                .and_then(|c| LcuClient::new(&c).ok());
        }
        let Some(lcu) = client.as_ref() else { break };
        if let Some(pixels) = runtime.block_on(lcu.portrait(id)) {
            deliver(id, pixels);
        }
    }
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

    async fn portrait(&self, id: i32) -> Option<image::RgbaImage> {
        let mut response = self
            .client
            .get(format!(
                "{}/lol-game-data/assets/v1/champion-icons/{id}.png",
                self.base_url
            ))
            .basic_auth("riot", Some(&self.password))
            .send()
            .await
            .ok()?;
        if !response.status().is_success() {
            return None;
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.ok()? {
            if bytes.len() + chunk.len() > 1024 * 1024 {
                return None;
            }
            bytes.extend_from_slice(&chunk);
        }
        let mut reader =
            image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(512);
        limits.max_image_height = Some(512);
        reader.limits(limits);
        Some(reader.decode().ok()?.to_rgba8())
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
    fn offline_catalog_survives_a_failed_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.json");
        let load = |live| catalog_or_cache(live, Some(&path));
        assert!(load(None).0.is_empty());
        for id in [1, 2] {
            let rows = vec![Champion {
                id,
                name: "Example".into(),
                alias: "Example".into(),
            }];
            assert!(!load(Some(rows)).1);
            let (cached, offline) = load(None);
            assert!(offline);
            assert_eq!(cached[0].id, id);
        }
        std::fs::write(path.clone(), "bad json").unwrap();
        assert!(load(None).0.is_empty());
    }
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
        let (tx, rx) = std::sync::mpsc::channel();
        tx.send(1).unwrap();
        drop(tx);
        let mut seen = false;
        portrait_worker(rx, |id, img| {
            assert_eq!(id, 1);
            assert!(img.width() > 0);
            seen = true;
        });
        assert!(seen, "Expected an LCU champion portrait");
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
