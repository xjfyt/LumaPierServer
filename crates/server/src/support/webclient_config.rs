use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use serde::{de, Deserialize, Deserializer, Serialize};
use tokio::sync::RwLock;

use crate::config::Rustdesk;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct WebClientConfig {
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub id_server: String,
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub relay_server: String,
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub api_server: String,
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub ws_host: String,
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub ws_id_host: String,
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub ws_relay_host: String,
    #[serde(default, deserialize_with = "deserialize_string_like")]
    pub key: String,
}

impl From<&Rustdesk> for WebClientConfig {
    fn from(value: &Rustdesk) -> Self {
        Self {
            id_server: value.id_server.clone(),
            relay_server: value.relay_server.clone(),
            api_server: value.api_server.clone(),
            ws_host: value.ws_host.clone(),
            ws_id_host: value.ws_id_host.clone(),
            ws_relay_host: value.ws_relay_host.clone(),
            key: value.key.clone(),
        }
    }
}

fn deserialize_string_like<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: Deserializer<'de>,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::Null => Ok(String::new()),
        serde_json::Value::String(s) => Ok(s),
        serde_json::Value::Bool(b) => Ok(b.to_string()),
        serde_json::Value::Number(n) => Ok(n.to_string()),
        _ => Err(de::Error::custom("expected a string-like scalar")),
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub(crate) struct WebClientPatch {
    #[serde(deserialize_with = "patch_string")]
    id_server: Option<String>,
    #[serde(deserialize_with = "patch_string")]
    relay_server: Option<String>,
    #[serde(deserialize_with = "patch_string")]
    api_server: Option<String>,
    #[serde(deserialize_with = "patch_string")]
    ws_host: Option<String>,
    #[serde(deserialize_with = "patch_string")]
    ws_id_host: Option<String>,
    #[serde(deserialize_with = "patch_string")]
    ws_relay_host: Option<String>,
    #[serde(deserialize_with = "patch_string")]
    key: Option<String>,
}

// An explicit null clears a value. An omitted field must survive the patch.
fn patch_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<String>, D::Error> {
    deserialize_string_like(deserializer).map(Some)
}

impl From<WebClientConfig> for WebClientPatch {
    fn from(config: WebClientConfig) -> Self {
        Self {
            id_server: Some(config.id_server),
            relay_server: Some(config.relay_server),
            api_server: Some(config.api_server),
            ws_host: Some(config.ws_host),
            ws_id_host: Some(config.ws_id_host),
            ws_relay_host: Some(config.ws_relay_host),
            key: Some(config.key),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct WebClientView<'a> {
    #[serde(flatten)]
    settings: WebClientConfig,
    managed_fields: &'a BTreeMap<&'static str, &'static str>,
}

#[derive(Debug)]
pub(crate) enum UpdateError {
    Managed(&'static str),
    Storage(anyhow::Error),
}

#[derive(Debug)]
pub struct WebClientConfigStore {
    config_path: PathBuf,
    current: RwLock<WebClientConfig>,
    managed_fields: BTreeMap<&'static str, &'static str>,
}

impl WebClientConfigStore {
    pub fn new(config_path: PathBuf, current: WebClientConfig) -> Self {
        Self {
            config_path,
            current: RwLock::new(current),
            managed_fields: BTreeMap::new(),
        }
    }

    pub(crate) fn from_server(config_path: PathBuf, server: &Rustdesk) -> Self {
        Self::new(config_path, server.into())
            .with_environment(server.key_loaded_from_file, |name| {
                std::env::var(name).is_ok()
            })
    }

    fn with_environment(mut self, key_from_file: bool, present: impl Fn(&str) -> bool) -> Self {
        for (field, variable) in [
            ("id_server", "RUSTDESK_API_RUSTDESK_ID_SERVER"),
            ("relay_server", "RUSTDESK_API_RUSTDESK_RELAY_SERVER"),
            ("api_server", "RUSTDESK_API_RUSTDESK_API_SERVER"),
            ("ws_host", "RUSTDESK_API_RUSTDESK_WS_HOST"),
            ("ws_id_host", "RUSTDESK_API_RUSTDESK_WS_ID_HOST"),
            ("ws_relay_host", "RUSTDESK_API_RUSTDESK_WS_RELAY_HOST"),
            ("key", "RUSTDESK_API_RUSTDESK_KEY"),
        ] {
            if present(variable) {
                self.managed_fields.insert(field, variable);
            }
        }
        let key_file = "RUSTDESK_API_RUSTDESK_KEY_FILE";
        if key_from_file && present(key_file) {
            self.managed_fields.insert("key", key_file);
        }
        self
    }

    pub(crate) fn view(&self, settings: WebClientConfig) -> WebClientView<'_> {
        WebClientView {
            settings,
            managed_fields: &self.managed_fields,
        }
    }

    pub async fn get(&self) -> WebClientConfig {
        self.current.read().await.clone()
    }

    pub(crate) async fn update(
        &self,
        patch: impl Into<WebClientPatch>,
    ) -> Result<WebClientConfig, UpdateError> {
        let patch = patch.into();
        let mut current = self.current.write().await;
        let mut next = current.clone();
        let mut changes = Vec::new();
        for (field, key, target, value) in [
            (
                "id_server",
                "id-server",
                &mut next.id_server,
                patch.id_server,
            ),
            (
                "relay_server",
                "relay-server",
                &mut next.relay_server,
                patch.relay_server,
            ),
            (
                "api_server",
                "api-server",
                &mut next.api_server,
                patch.api_server,
            ),
            ("ws_host", "ws-host", &mut next.ws_host, patch.ws_host),
            (
                "ws_id_host",
                "ws-id-host",
                &mut next.ws_id_host,
                patch.ws_id_host,
            ),
            (
                "ws_relay_host",
                "ws-relay-host",
                &mut next.ws_relay_host,
                patch.ws_relay_host,
            ),
            ("key", "key", &mut next.key, patch.key),
        ] {
            let Some(value) = value else { continue };
            let value = value.trim();
            if value == target.trim() {
                continue;
            }
            if let Some(variable) = self.managed_fields.get(field) {
                return Err(UpdateError::Managed(variable));
            }
            *target = value.to_owned();
            changes.push((key, target.as_str()));
        }
        if changes.is_empty() {
            return Ok(next);
        }
        persist_to_config_file(&self.config_path, &changes).map_err(UpdateError::Storage)?;
        *current = next.clone();
        Ok(next)
    }
}

fn persist_to_config_file(path: &Path, changes: &[(&str, &str)]) -> anyhow::Result<()> {
    let _guard = super::CONFIG_PERSISTENCE_LOCK
        .lock()
        .map_err(|error| anyhow::anyhow!("config persistence lock poisoned: {error}"))?;
    let raw = std::fs::read_to_string(path)
        .map_err(|e| anyhow::anyhow!("read config {}: {}", path.display(), e))?;
    let updated = patch_rustdesk_section(&raw, changes);
    super::persist_config_file(path, &updated)
}

fn patch_rustdesk_section(raw: &str, values: &[(&str, &str)]) -> String {
    let mut lines: Vec<String> = raw.lines().map(ToOwned::to_owned).collect();
    let had_trailing_newline = raw.ends_with('\n');
    let section_start = lines
        .iter()
        .position(|line| is_top_level_key(line, "rustdesk"));

    let Some(start) = section_start else {
        if !lines.is_empty() && !lines.last().is_some_and(|line| line.is_empty()) {
            lines.push(String::new());
        }
        lines.push("rustdesk:".to_string());
        for &(key, value) in values {
            lines.push(format!("  {key}: {}", yaml_double_quoted(value)));
        }
        return join_lines(lines, had_trailing_newline);
    };

    let end = lines
        .iter()
        .enumerate()
        .skip(start + 1)
        .find_map(|(i, line)| {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                None
            } else if !starts_with_whitespace(line) {
                Some(i)
            } else {
                None
            }
        })
        .unwrap_or(lines.len());

    let mut seen = HashSet::new();
    for line in &mut lines[start + 1..end] {
        for &(key, value) in values {
            if is_nested_key(line, key) {
                *line = replace_value_preserving_comment(line, key, value);
                seen.insert(key);
                break;
            }
        }
    }

    let mut insert_at = end;
    for &(key, value) in values {
        if seen.contains(key) {
            continue;
        }
        lines.insert(insert_at, format!("  {key}: {}", yaml_double_quoted(value)));
        insert_at += 1;
    }

    join_lines(lines, had_trailing_newline)
}

fn join_lines(lines: Vec<String>, trailing_newline: bool) -> String {
    let mut out = lines.join("\n");
    if trailing_newline {
        out.push('\n');
    }
    out
}

fn is_top_level_key(line: &str, key: &str) -> bool {
    let trimmed = line.trim();
    let Some(rest) = trimmed.strip_prefix(&format!("{key}:")) else {
        return false;
    };
    !starts_with_whitespace(line) && (rest.trim().is_empty() || rest.trim_start().starts_with('#'))
}

fn is_nested_key(line: &str, key: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.starts_with(&format!("{key}:"))
}

fn starts_with_whitespace(line: &str) -> bool {
    line.chars().next().is_some_and(|ch| ch.is_whitespace())
}

fn replace_value_preserving_comment(line: &str, key: &str, value: &str) -> String {
    let indent = line
        .chars()
        .take_while(|ch| ch.is_whitespace())
        .collect::<String>();
    let comment = split_comment(line).map_or("", |idx| &line[idx..]);
    let mut next = format!("{indent}{key}: {}", yaml_double_quoted(value));
    if !comment.is_empty() {
        if !comment.starts_with(' ') {
            next.push(' ');
        }
        next.push_str(comment.trim_start());
    }
    next
}

fn split_comment(line: &str) -> Option<usize> {
    let mut in_single = false;
    let mut in_double = false;
    let mut prev = '\0';
    for (idx, ch) in line.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single && prev != '\\' => in_double = !in_double,
            '#' if !in_single && !in_double => return Some(idx),
            _ => {}
        }
        prev = ch;
    }
    None
}

fn yaml_double_quoted(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => {
                let _ = write!(out, "{ch}");
            }
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn save(raw: &str, config: WebClientConfig) -> String {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.yaml");
        std::fs::write(&path, raw).unwrap();
        let store = WebClientConfigStore::new(path.clone(), WebClientConfig::default());
        store.update(config).await.unwrap();
        std::fs::read_to_string(path).unwrap()
    }

    #[tokio::test]
    async fn patches_existing_rustdesk_keys_and_preserves_comments() {
        let raw = r#"app:
  web-client: 1
rustdesk:
  id-server: "old-id"
  relay-server: "old-relay" # keep
  api-server: "http://old"
  key: ""
  key-file: "/data/id_ed25519.pub"
logger:
  level: "info"
"#;
        let out = save(
            raw,
            WebClientConfig {
                id_server: "id.example:21116".to_string(),
                relay_server: "relay.example:21117".to_string(),
                api_server: "https://api.example".to_string(),
                ws_host: "https://ws.example".to_string(),
                ws_id_host: "wss://ws.example:21118".to_string(),
                ws_relay_host: "wss://ws.example:21119".to_string(),
                key: "abc\"def".to_string(),
            },
        )
        .await;
        assert!(out.contains("  id-server: \"id.example:21116\""));
        assert!(out.contains("  relay-server: \"relay.example:21117\" # keep"));
        assert!(out.contains("  api-server: \"https://api.example\""));
        assert!(out.contains("  ws-host: \"https://ws.example\""));
        assert!(out.contains("  ws-id-host: \"wss://ws.example:21118\""));
        assert!(out.contains("  ws-relay-host: \"wss://ws.example:21119\""));
        assert!(out.contains("  key: \"abc\\\"def\""));
        assert!(out.contains("logger:\n  level: \"info\""));
    }

    #[tokio::test]
    async fn appends_missing_rustdesk_keys() {
        let raw = "rustdesk:\n  key-file: \"pub\"\n";
        let out = save(
            raw,
            WebClientConfig {
                id_server: "id".to_string(),
                relay_server: "relay".to_string(),
                api_server: "api".to_string(),
                ws_host: "ws".to_string(),
                ws_id_host: "ws-id".to_string(),
                ws_relay_host: "ws-relay".to_string(),
                key: "key".to_string(),
            },
        )
        .await;
        assert!(out.contains("  key-file: \"pub\"\n  id-server: \"id\""));
        assert!(out.contains("  ws-host: \"ws\""));
        assert!(out.contains("  ws-id-host: \"ws-id\""));
        assert!(out.contains("  ws-relay-host: \"ws-relay\""));
        assert!(out.ends_with('\n'));
    }

    #[test]
    fn inline_public_keys_take_priority_over_an_environment_key_file() {
        let directory = tempfile::tempdir().unwrap();
        let key_file = directory.path().join("public.txt");
        std::fs::write(&key_file, "file-public-key").unwrap();
        let mut server = Rustdesk {
            key: "inline-public-key".into(),
            key_file: key_file.to_string_lossy().into(),
            ..Default::default()
        };
        server.load_key_file();
        let store = |direct| {
            WebClientConfigStore::new(directory.path().join("config.yaml"), (&server).into())
                .with_environment(server.key_loaded_from_file, |name| {
                    name == "RUSTDESK_API_RUSTDESK_KEY_FILE"
                        || (direct && name == "RUSTDESK_API_RUSTDESK_KEY")
                })
        };
        assert_eq!(server.key, "inline-public-key");
        assert!(store(false).managed_fields.is_empty());
        assert_eq!(
            store(true).managed_fields["key"],
            "RUSTDESK_API_RUSTDESK_KEY"
        );
    }

    #[tokio::test]
    async fn partial_edits_keep_omitted_values_and_never_copy_managed_defaults_to_yaml() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("config.yaml");
        let key_file = directory.path().join("public.txt");
        let raw = "rustdesk:\n  id-server: old\n  relay-server: relay\n  api-server: file-default # keep\n  key: ''\n";
        std::fs::write(&path, raw).unwrap();
        std::fs::write(&key_file, "file-public-key\n").unwrap();
        let mut server = Rustdesk {
            id_server: "old".into(),
            relay_server: "relay".into(),
            api_server: "https://env.example".into(),
            key_file: key_file.to_string_lossy().into(),
            ..Default::default()
        };
        server.load_key_file();
        let store = WebClientConfigStore::new(path.clone(), (&server).into()).with_environment(
            server.key_loaded_from_file,
            |name| {
                matches!(
                    name,
                    "RUSTDESK_API_RUSTDESK_API_SERVER" | "RUSTDESK_API_RUSTDESK_KEY_FILE"
                )
            },
        );
        let save = |value| store.update(serde_json::from_value::<WebClientPatch>(value).unwrap());
        let before = serde_json::to_value(store.view(store.get().await)).unwrap();
        assert_eq!(
            before["managed_fields"],
            serde_json::json!({
                "key":"RUSTDESK_API_RUSTDESK_KEY_FILE","api_server":"RUSTDESK_API_RUSTDESK_API_SERVER"
            })
        );
        save(before.clone()).await.unwrap();
        for denied in [
            serde_json::json!({"id_server":"new", "api_server":"https://other.example"}),
            serde_json::json!({"relay_server":null, "key":""}),
        ] {
            assert!(matches!(save(denied).await, Err(UpdateError::Managed(_))));
        }
        assert_eq!(std::fs::read_to_string(&path).unwrap(), raw);
        assert_eq!(
            serde_json::to_value(store.view(store.get().await)).unwrap(),
            before
        );
        let saved = save(serde_json::json!({"id_server":" new "}))
            .await
            .unwrap();
        assert_eq!(saved.id_server, "new");
        assert_eq!(saved.relay_server, "relay");
        assert_eq!(saved.key, "file-public-key\n");
        assert_eq!(saved.api_server, "https://env.example");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            raw.replace("old", "\"new\"")
        );
        let cleared =
            save(serde_json::json!({"relay_server":null,"ws_host":21118,"ws_id_host":true}))
                .await
                .unwrap();
        assert_eq!(cleared.relay_server, "");
        assert_eq!(cleared.ws_host, "21118");
        assert_eq!(cleared.ws_id_host, "true");
        assert_eq!(
            save(serde_json::json!({"id_server":""}))
                .await
                .unwrap()
                .id_server,
            ""
        );
    }

    #[test]
    fn accepts_scalar_values_as_strings() {
        let cfg: WebClientConfig = serde_json::from_str(
            r#"{
                "id_server": 123,
                "relay_server": true,
                "api_server": "https://api.example",
                "ws_host": "https://ws.example",
                "ws_id_host": 21118,
                "ws_relay_host": "wss://ws.example:21119",
                "key": null
            }"#,
        )
        .unwrap();
        assert_eq!(cfg.id_server, "123");
        assert_eq!(cfg.relay_server, "true");
        assert_eq!(cfg.api_server, "https://api.example");
        assert_eq!(cfg.ws_host, "https://ws.example");
        assert_eq!(cfg.ws_id_host, "21118");
        assert_eq!(cfg.ws_relay_host, "wss://ws.example:21119");
        assert_eq!(cfg.key, "");
    }
}
