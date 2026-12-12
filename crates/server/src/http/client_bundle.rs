//! Provision an administrator-mounted, verified Windows release with public server settings.

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    net::{Ipv4Addr, Ipv6Addr},
    path::{Path, PathBuf},
};

use anyhow::{ensure, Result};
use axum::{
    body::Body,
    extract::State,
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    routing::get,
    Extension, Router,
};
use base64::{
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
    Engine,
};
use futures_util::stream;
use serde::Serialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::{
    io::AsyncReadExt,
    sync::{Semaphore, SemaphorePermit},
};
use tower_http::set_header::SetResponseHeaderLayer;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

use super::{middleware::AdminUser, response as resp, security_audit::AuditContext};
use crate::{state::AppState, support::webclient_config::WebClientConfig};

const ROOT: &str = "/opt/lumapier-client";
const FILENAME: &str = "LumaPier-Windows-x64.zip";
const MAX_SOURCE: u64 = 256 * 1024 * 1024;
const MAX_EXPANDED: u64 = 1024 * 1024 * 1024;
const REQUIRED: [&str; 4] = [
    "LumaPier.exe",
    "README.md",
    "LICENCE",
    "runtime/rustdesk.exe",
];
const CHUNK: usize = 64 * 1024;
static SLOT: Semaphore = Semaphore::const_new(1);

pub(super) fn routes() -> Router<AppState> {
    bundle_routes(PathBuf::from(ROOT))
}

fn bundle_routes(root: PathBuf) -> Router<AppState> {
    Router::new()
        .route("/api/admin/client-bundle/status", get(status))
        .route("/api/admin/client-bundle/windows-x64", get(download))
        .layer(Extension(root))
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
}

#[derive(Serialize)]
struct Profile {
    host: String,
    relay: String,
    api: String,
    key: String,
}

// Match the launcher's Profile.cs format. In particular, API is a server root, never
// a URL containing userinfo, credentials, a path or a query string.
fn endpoint(value: &str) -> bool {
    let host = match value.rsplit_once(':') {
        Some((host, port)) if !value.ends_with(']') => {
            if port.starts_with('0')
                || !port.bytes().all(|b| b.is_ascii_digit())
                || port.parse::<u16>().is_err()
            {
                return false;
            }
            host
        }
        _ => value,
    };
    if let Some(ip) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        return ip.parse::<Ipv6Addr>().is_ok();
    }
    if host.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        return host.parse::<Ipv4Addr>().is_ok();
    }
    host.len() <= 253
        && host.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 63
                && !part.starts_with('-')
                && !part.ends_with('-')
                && part.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn profile(cfg: WebClientConfig) -> Option<Profile> {
    let host = cfg.id_server.trim();
    let relay = cfg.relay_server.trim();
    let api = cfg.api_server.trim();
    let key = cfg.key.trim();
    if !endpoint(host) || (!relay.is_empty() && !endpoint(relay)) {
        return None;
    }
    if !api.is_empty() {
        let server = api
            .strip_prefix("https://")
            .or_else(|| api.strip_prefix("http://"))?;
        if !endpoint(server.strip_suffix('/').unwrap_or(server)) {
            return None;
        }
    }
    let bytes = match key.len() {
        43 => STANDARD_NO_PAD.decode(key).ok()?,
        44 => STANDARD.decode(key).ok()?,
        _ => return None,
    };
    (bytes.len() == 32).then(|| Profile {
        host: host.to_owned(),
        relay: relay.to_owned(),
        api: api.to_owned(),
        key: key.to_owned(),
    })
}

fn regular_file(path: &Path, limit: u64) -> Result<File> {
    ensure!(fs::symlink_metadata(path)?.is_file());
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && (1..=limit).contains(&meta.len()));
    Ok(file)
}

struct Artifact {
    file: File,
    size: u64,
    sha256: String,
}

// Snapshot exactly the bytes covered by the digest so a concurrent release replacement
// cannot substitute a different executable between verification and packaging.
fn verified_source(root: &Path) -> Result<Artifact> {
    ensure!(fs::symlink_metadata(root)?.is_dir());
    let mut checksum = String::new();
    regular_file(&root.join(format!("{FILENAME}.sha256")), 256)?
        .take(257)
        .read_to_string(&mut checksum)?;
    ensure!(checksum.len() <= 256);
    let mut fields = checksum.split_ascii_whitespace();
    let expected = fields.next().unwrap_or_default();
    ensure!(expected.len() == 64 && fields.next() == Some(FILENAME) && fields.next().is_none());
    let mut input = regular_file(&root.join(FILENAME), MAX_SOURCE)?;
    let mut file = tempfile::tempfile()?;
    let mut size = 0;
    let mut hasher = Sha256::new();
    let mut buf = vec![0; CHUNK];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        size += n as u64;
        ensure!(size <= MAX_SOURCE);
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])?;
    }
    let sha256 = format!("{:x}", hasher.finalize());
    ensure!(expected.eq_ignore_ascii_case(&sha256));
    file.rewind()?;
    Ok(Artifact { file, size, sha256 })
}

fn release_path(name: &str) -> bool {
    if REQUIRED.contains(&name) {
        return true;
    }
    name.len() <= 240
        && name.starts_with("runtime/")
        && name.split('/').all(|part| {
            let stem = part
                .split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "PROFILES")
                || (stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.as_bytes()[3].is_ascii_digit());
            !reserved
                && !part.is_empty()
                && !part.starts_with('.')
                && !part.ends_with('.')
                && !part.to_ascii_lowercase().ends_with(".toml")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
        })
}

struct Package {
    source_sha256: String,
    source_size_bytes: u64,
    download: Option<Artifact>,
}

fn prepare(root: &Path, config: Option<&Profile>) -> Result<Package> {
    let source = verified_source(root)?;
    let mut archive = ZipArchive::new(source.file)?;
    ensure!(archive.offset() == 0 && archive.len() <= 4096);
    ensure!(!archive.has_overlapping_files()?);
    let mut seen = HashSet::new();
    let mut expanded = 0;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i)?;
        let name = entry.name();
        ensure!(entry.is_file() && !entry.encrypted() && entry.name_raw() == name.as_bytes());
        ensure!(release_path(name) && seen.insert(name.to_ascii_lowercase()));
        ensure!(matches!(
            entry.compression(),
            CompressionMethod::Stored | CompressionMethod::Deflated
        ));
        let length = entry.size();
        ensure!(length <= MAX_EXPANDED - expanded);
        expanded += length;
        // Reading through EOF checks the CRC, bounded even if the header understates size.
        ensure!(io::copy(&mut entry.by_ref().take(length + 1), &mut io::sink())? == length);
    }
    for required in REQUIRED {
        ensure!(archive.by_name(required)?.size() > 0);
    }
    let download = if let Some(config) = config {
        let mut writer = ZipWriter::new(tempfile::tempfile()?);
        for i in 0..archive.len() {
            writer.raw_copy_file(archive.by_index(i)?)?;
        }
        writer.start_file(
            "profiles/local.json",
            SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
        )?;
        serde_json::to_writer(&mut writer, config)?;
        let mut file = writer.finish()?;
        file.rewind()?;
        let mut hasher = Sha256::new();
        let size = io::copy(&mut file, &mut hasher)?;
        ensure!(size <= MAX_SOURCE + 1024 * 1024);
        file.rewind()?;
        Some(Artifact {
            file,
            size,
            sha256: format!("{:x}", hasher.finalize()),
        })
    } else {
        None
    };
    Ok(Package {
        source_sha256: source.sha256,
        source_size_bytes: source.size,
        download,
    })
}

type Permit = SemaphorePermit<'static>;

async fn package(
    root: PathBuf,
    config: Option<Profile>,
) -> Result<(Package, Permit), &'static str> {
    let permit = SLOT.try_acquire().map_err(|_| "busy")?;
    tokio::task::spawn_blocking(move || {
        let package = prepare(&root, config.as_ref()).map_err(|err| {
            if err
                .downcast_ref::<io::Error>()
                .is_some_and(|io| io.kind() == io::ErrorKind::NotFound)
            {
                "missing"
            } else {
                "invalid"
            }
        })?;
        Ok((package, permit))
    })
    .await
    .map_err(|_| "invalid")?
}

async fn status(
    State(state): State<AppState>,
    _admin: AdminUser,
    Extension(root): Extension<PathBuf>,
) -> Response {
    let config = profile(state.webclient_config.get().await);
    let result = if config.is_some() {
        package(root, None).await
    } else {
        Err("unconfigured")
    };
    resp::success(json!({
        "platform": "windows-x64", "filename": FILENAME, "profile": config,
        "available": result.is_ok(), "reason": result.as_ref().err(),
        "source_sha256": result.as_ref().ok().map(|(p,_)| &p.source_sha256),
        "source_size_bytes": result.as_ref().ok().map(|(p,_)| p.source_size_bytes),
    }))
}

async fn download(
    State(state): State<AppState>,
    _admin: AdminUser,
    Extension(root): Extension<PathBuf>,
    audit: AuditContext,
) -> Response {
    audit.management("client_bundle.download");
    let Some(config) = profile(state.webclient_config.get().await) else {
        return resp::fail(101, "unconfigured");
    };
    let (package, permit) = match package(root, Some(config)).await {
        Ok(result) => result,
        Err(reason) => return resp::fail(101, reason),
    };
    let Some(artifact) = package.download else {
        return resp::fail(101, "invalid");
    };
    // Keep the permit until the client finishes or disconnects, including slow readers.
    let file = tokio::fs::File::from_std(artifact.file);
    let chunks = stream::try_unfold((file, permit), |(mut file, permit)| async move {
        let mut buf = vec![0; CHUNK];
        let n = file.read(&mut buf).await?;
        if n == 0 {
            return Ok::<_, io::Error>(None);
        }
        buf.truncate(n);
        Ok(Some((buf, (file, permit))))
    });
    (
        [
            (header::CONTENT_TYPE, "application/zip".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{FILENAME}\""),
            ),
            (header::CONTENT_LENGTH, artifact.size.to_string()),
            (
                header::HeaderName::from_static("x-checksum-sha256"),
                artifact.sha256,
            ),
            (
                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                "X-Checksum-SHA256, Content-Disposition".to_owned(),
            ),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_owned()),
        ],
        Body::from_stream(chunks),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::support::webclient_config::WebClientConfigStore;
    use axum::{body::to_bytes, http::Request};
    use entity::{user, user_token};
    use sea_orm::{ActiveModelTrait, ConnectionTrait, Database, DbBackend, Schema, Set};
    use serde_json::Value;
    use std::{io::Cursor, sync::Arc};
    use tower::ServiceExt;

    fn settings() -> WebClientConfig {
        WebClientConfig {
            id_server: "desk.example.org:21116".into(),
            relay_server: "[::1]:21117".into(),
            api_server: "https://desk.example.org".into(),
            key: STANDARD.encode([1u8; 32]),
            ws_host: "not a desktop setting".into(),
            ..Default::default()
        }
    }

    fn write_release(root: &Path, extra: &str) -> String {
        let path = root.join(FILENAME);
        let mut writer = ZipWriter::new(File::create(&path).unwrap());
        for name in REQUIRED.into_iter().chain([extra]) {
            writer
                .start_file(name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(name.as_bytes()).unwrap();
        }
        drop(writer.finish().unwrap());
        let hash = format!("{:x}", Sha256::digest(fs::read(path).unwrap()));
        fs::write(
            root.join(format!("{FILENAME}.sha256")),
            format!("{hash}  {FILENAME}\n"),
        )
        .unwrap();
        hash
    }

    async fn app(root: &Path, config: WebClientConfig) -> Router {
        let db = Database::connect("sqlite::memory:").await.unwrap();
        let schema = Schema::new(DbBackend::Sqlite);
        for statement in [
            schema.create_table_from_entity(user::Entity),
            schema.create_table_from_entity(user_token::Entity),
            schema.create_table_from_entity(entity::system_setting::Entity),
        ] {
            db.execute(DbBackend::Sqlite.build(&statement))
                .await
                .unwrap();
        }
        for id in [1, 2] {
            user::ActiveModel {
                id: Set(id),
                username: Set(format!("test{id}")),
                status: Set(user::STATUS_ENABLE),
                is_admin: Set(Some(id == 2)),
                tfa_enabled: Set(id == 2),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
            user_token::ActiveModel {
                user_id: Set(id),
                token: Set(format!("token{id}")),
                auth_level: Set(if id == 2 {
                    crate::services::user::AUTH_TOTP
                } else {
                    0
                }),
                expired_at: Set(chrono::Utc::now().timestamp() + 300),
                created_at: Set(crate::services::now()),
                ..Default::default()
            }
            .insert(&db)
            .await
            .unwrap();
        }
        let mut state = crate::http::api::deployment_tests::test_state(db);
        state.webclient_config = Arc::new(WebClientConfigStore::new(root.join("settings"), config));
        bundle_routes(root.to_owned()).with_state(state)
    }

    async fn get_bundle(app: &Router, path: &str, id: i32) -> Response {
        let resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/admin/client-bundle/{path}"))
                    .header("api-token", format!("token{id}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.headers()[header::CACHE_CONTROL], "no-store");
        resp
    }

    async fn body(response: Response) -> Value {
        serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap()
    }

    #[tokio::test]
    async fn only_admins_can_download_and_only_public_settings_are_added() {
        let root = tempfile::tempdir().unwrap();
        let unconfigured = app(root.path(), WebClientConfig::default()).await;
        let status = body(get_bundle(&unconfigured, "status", 2).await).await;
        assert_eq!(status["data"]["reason"], "unconfigured");
        assert!(status["data"]["profile"].is_null());
        let app = app(root.path(), settings()).await;
        for path in ["status", "windows-x64"] {
            assert_eq!(body(get_bundle(&app, path, 0).await).await["code"], 403);
            assert_eq!(body(get_bundle(&app, path, 1).await).await["code"], 401);
        }
        let profile = json!({"host":"desk.example.org:21116","relay":"[::1]:21117",
            "api":"https://desk.example.org","key":settings().key});
        let missing = body(get_bundle(&app, "status", 2).await).await;
        assert_eq!(missing["data"]["reason"], "missing");
        assert_eq!(missing["data"]["profile"], profile);
        let hash = write_release(root.path(), "runtime/data/AssetManifest.json");
        let source = fs::read(root.path().join(FILENAME)).unwrap();
        let status = body(get_bundle(&app, "status", 2).await).await;
        assert_eq!(status["data"]["available"], true, "{status}");
        assert_eq!(status["data"]["source_sha256"], hash);
        assert_eq!(status["data"]["source_size_bytes"], source.len());
        let response = get_bundle(&app, "windows-x64?password=ignored&host=ignored", 2).await;
        let headers = response.headers().clone();
        assert_eq!(headers[header::CONTENT_TYPE], "application/zip");
        assert_eq!(
            headers[header::CONTENT_DISPOSITION],
            format!("attachment; filename=\"{FILENAME}\"")
        );
        assert_eq!(
            body(get_bundle(&app, "status", 2).await).await["data"]["reason"],
            "busy"
        );
        let bytes = to_bytes(response.into_body(), 16384).await.unwrap();
        assert_eq!(headers[header::CONTENT_LENGTH], bytes.len().to_string());
        assert_eq!(
            headers["x-checksum-sha256"],
            format!("{:x}", Sha256::digest(&bytes))
        );
        assert_eq!(source, fs::read(root.path().join(FILENAME)).unwrap());
        let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
        assert_eq!(archive.len(), 6);
        let config: Value =
            serde_json::from_reader(archive.by_name("profiles/local.json").unwrap()).unwrap();
        assert_eq!(config, profile);
        for file in REQUIRED {
            let mut content = String::new();
            archive
                .by_name(file)
                .unwrap()
                .read_to_string(&mut content)
                .unwrap();
            assert_eq!(content, file);
        }
        fs::write(root.path().join(FILENAME), "changed").unwrap();
        assert_eq!(
            body(get_bundle(&app, "status", 2).await).await["data"]["reason"],
            "invalid"
        );
        assert_eq!(
            body(get_bundle(&app, "windows-x64", 2).await).await["code"],
            101
        );
    }

    #[test]
    fn refuses_non_release_entries_and_unsupported_config() {
        let root = tempfile::tempdir().unwrap();
        for extra in [
            "profiles/local.json",
            "other.exe",
            "runtime/../override.exe",
            "runtime/CON.txt",
            "runtime/RustDesk.toml",
            "runtime/RUSTDESK.exe",
            "runtime/invalid:stream",
            "runtime\\unsafe.exe",
            "runtime/.env",
        ] {
            write_release(root.path(), extra);
            assert!(prepare(root.path(), None).is_err(), "{extra}");
        }
        for api in [
            "https://id:secret@host",
            "https://host/?data",
            "https://host/sub",
            "https://host:0",
        ] {
            assert!(profile(WebClientConfig {
                api_server: api.into(),
                ..settings()
            })
            .is_none());
        }
        assert!(profile(WebClientConfig {
            key: STANDARD.encode([0; 64]),
            ..settings()
        })
        .is_none());
    }

    #[test]
    #[ignore = "requires the accepted local Windows release and its SHA-256 sidecar"]
    fn mounted_windows_release() {
        let root = PathBuf::from(std::env::var_os("LUMAPIER_TEST_BUNDLE_DIR").unwrap());
        let config = profile(settings()).unwrap();
        let ready = prepare(&root, Some(&config)).unwrap();
        let mut output = ZipArchive::new(ready.download.unwrap().file).unwrap();
        let mut source = ZipArchive::new(File::open(root.join(FILENAME)).unwrap()).unwrap();
        assert_eq!(source.len() + 1, output.len());
        for i in 0..source.len() {
            let mut before = source.by_index(i).unwrap();
            let mut after = output.by_name(before.name()).unwrap();
            let (mut a, mut b) = (Sha256::new(), Sha256::new());
            io::copy(&mut before, &mut a).unwrap();
            io::copy(&mut after, &mut b).unwrap();
            assert_eq!(a.finalize(), b.finalize());
        }
        let profile: Value =
            serde_json::from_reader(output.by_name("profiles/local.json").unwrap()).unwrap();
        assert_eq!(profile, serde_json::to_value(config).unwrap());
    }
}
