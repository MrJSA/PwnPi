use anyhow::Result;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use pwnpi_core::{
    ActionKind, ActionSequence, AuthStore, BluetoothSettings, MasterTemplate,
    NetworkInterfaceSettings, PwnPiPaths, TemplateStore, TokenManager, TriggerAction, TriggerEvent,
    UsbGadgetSettings, WifiSettings,
};
use pwnpi_hid::HidManager;
use pwnpi_net::{BluetoothManager, NetworkManager, WifiManager};
use pwnpi_triggers::TriggerEngine;
use pwnpi_usb::UsbManager;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{self, File};
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use tower_http::services::ServeDir;
use tracing::{error, info, warn};

struct AppState {
    paths: PwnPiPaths,
    auth: AuthStore,
    tokens: TokenManager,
    templates: TemplateStore,
    usb: Mutex<UsbManager>,
    wifi: Mutex<WifiManager>,
    bt: Mutex<BluetoothManager>,
    net: Mutex<NetworkManager>,
    hid: HidManager,
    triggers: TriggerEngine,
    sequences: Mutex<Vec<ActionSequence>>,
    gpio_pins: Mutex<Vec<u32>>,
    https: Mutex<HttpsManager>,
}

struct HttpsManager {
    dir: PathBuf,
    port: u16,
    child: Option<Child>,
}

impl HttpsManager {
    fn new(etc_dir: &Path) -> Self {
        Self {
            dir: etc_dir.to_path_buf(),
            port: 8443,
            child: None,
        }
    }

    fn flag_path(&self) -> PathBuf {
        self.dir.join("https.enabled")
    }

    fn pem_path(&self) -> PathBuf {
        self.dir.join("tls.pem")
    }

    fn is_enabled(&self) -> bool {
        self.flag_path().exists()
    }

    fn is_running(&mut self) -> bool {
        self.child
            .as_mut()
            .map(|c| c.try_wait().ok().flatten().is_none())
            .unwrap_or(false)
    }

    fn status(&mut self) -> serde_json::Value {
        json!({
            "enabled": self.is_enabled(),
            "running": self.is_running(),
            "port": self.port,
            "cert_exists": self.pem_path().exists(),
        })
    }

    fn stop(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn generate_cert(&self) -> Result<()> {
        fs::create_dir_all(&self.dir)?;
        let key = self.dir.join("tls.key");
        let crt = self.dir.join("tls.crt");
        let pem = self.pem_path();
        let st = Command::new("openssl")
            .args([
                "req",
                "-x509",
                "-newkey",
                "rsa:2048",
                "-nodes",
                "-keyout",
                &key.to_string_lossy(),
                "-out",
                &crt.to_string_lossy(),
                "-days",
                "3650",
                "-subj",
                "/CN=pwnpi.local",
                "-addext",
                "subjectAltName=IP:172.16.0.1,IP:172.24.0.1,IP:172.26.0.1,DNS:pwnpi.local",
            ])
            .status()?;
        if !st.success() {
            anyhow::bail!("openssl failed generating self-signed TLS certificate (is openssl installed?)");
        }
        let mut combined = fs::read(&key)?;
        combined.push(b'\n');
        combined.extend_from_slice(&fs::read(&crt)?);
        let mut f = File::create(&pem)?;
        f.write_all(&combined)?;
        f.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&key, fs::Permissions::from_mode(0o600));
            let _ = fs::set_permissions(&pem, fs::Permissions::from_mode(0o600));
        }
        info!("generated self-signed TLS certificate at {}", pem.display());
        Ok(())
    }

    fn start(&mut self, regenerate: bool) -> Result<()> {
        self.stop();
        fs::create_dir_all(&self.dir)?;
        if regenerate || !self.pem_path().exists() {
            self.generate_cert()?;
        }
        fs::write(self.flag_path(), "1\n")?;
        let listen = format!(
            "OPENSSL-LISTEN:{},reuseaddr,fork,cert={},verify=0",
            self.port,
            self.pem_path().display()
        );
        let child = Command::new("socat")
            .args([&listen, "TCP:127.0.0.1:8000"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()?;
        self.child = Some(child);
        info!("HTTPS TLS proxy listening on https://0.0.0.0:{}", self.port);
        Ok(())
    }

    fn disable(&mut self) {
        self.stop();
        let _ = fs::remove_file(self.flag_path());
    }
}

fn extract_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .map(str::trim)
}

fn require_auth(state: &AppState, headers: &HeaderMap) -> Result<String, StatusCode> {
    let tok = extract_token(headers).ok_or(StatusCode::UNAUTHORIZED)?;
    state.tokens.validate(tok).ok_or(StatusCode::UNAUTHORIZED)
}

#[derive(Deserialize)]
struct LoginReq {
    username: String,
    password: String,
}

async fn login(State(st): State<Arc<AppState>>, Json(req): Json<LoginReq>) -> impl IntoResponse {
    if st.auth.verify(&req.username, &req.password) {
        let token = st.tokens.issue(&req.username);
        (
            StatusCode::OK,
            Json(json!({ "token": token, "username": req.username })),
        )
    } else {
        (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid credentials" })),
        )
    }
}

async fn logout(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Some(tok) = extract_token(&headers) {
        st.tokens.revoke(tok);
    }
    StatusCode::NO_CONTENT
}

async fn get_status(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    let user = match require_auth(&st, &headers) {
        Ok(u) => u,
        Err(c) => return (c, Json(json!({ "error": "unauthorized" }))),
    };
    let usb = st.usb.lock().expect("usb").status();
    let wifi = st.wifi.lock().expect("wifi").status();
    let bt = st.bt.lock().expect("bt").status();
    let networks = st.net.lock().expect("net").list();
    let leases = st.net.lock().expect("net").leases();
    let hid_jobs = st.hid.list_jobs();
    let layouts = st.hid.list_layouts();
    let mut ums_files = Vec::new();
    let mut ums_images = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&st.paths.ums_dir) {
        for e in entries.flatten() {
            if let Some(name) = e.file_name().to_str() {
                if !name.starts_with('.') {
                    let full = st.paths.ums_dir.join(name);
                    let path_str = full.to_string_lossy().to_string();
                    let size_bytes = e.metadata().map(|m| m.len()).unwrap_or(0);
                    ums_files.push(path_str.clone());
                    ums_images.push(json!({
                        "name": name,
                        "path": path_str,
                        "size_bytes": size_bytes,
                    }));
                }
            }
        }
    }
    ums_files.sort();
    ums_images.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let storage = data_storage_usage();
    let led = led_status();
    let gpio_pins = st.gpio_pins.lock().expect("gpio").clone();
    let https = st.https.lock().expect("https").status();
    let boot_profile = fs::read_to_string(st.paths.db_dir.join(".boot_profile"))
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "startup".into());
    (
        StatusCode::OK,
        Json(json!({
            "version": env!("CARGO_PKG_VERSION"),
            "user": user,
            "usb": usb,
            "wifi": wifi,
            "bluetooth": bt,
            "networks": networks,
            "leases": leases,
            "hid_jobs": hid_jobs,
            "layouts": layouts,
            "ums_files": ums_files,
            "ums_images": ums_images,
            "storage": storage,
            "led": led,
            "gpio_pins": gpio_pins,
            "https": https,
            "boot_profile": boot_profile,
        })),
    )
}

fn persist_startup(st: &AppState) {
    let tpl = snapshot_current(st, "startup".into());
    if let Err(e) = st.templates.save(&tpl) {
        warn!("failed persisting startup.json: {e:#}");
    }
}

async fn deploy_usb(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(cfg): Json<UsbGadgetSettings>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let res = st.usb.lock().expect("usb").deploy(cfg);
    match res {
        Ok(status) => {
            // Re-apply usbeth IP + DHCP so the host immediately gets 172.16.0.2 again
            let _ = st
                .net
                .lock()
                .expect("net")
                .deploy(NetworkInterfaceSettings::default_usb());
            persist_startup(&st);
            (StatusCode::OK, Json(json!(status)))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn deploy_wifi(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(cfg): Json<WifiSettings>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let res = st.wifi.lock().expect("wifi").deploy(cfg);
    match res {
        Ok(status) => {
            persist_startup(&st);
            if status.hostapd_running {
                let actions = st.triggers.emit(TriggerEvent::WifiApStarted);
                execute_trigger_actions(Arc::clone(&st), actions);
            }
            (StatusCode::OK, Json(json!(status)))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn deploy_bt(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(cfg): Json<BluetoothSettings>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let res = st.bt.lock().expect("bt").deploy(cfg);
    match res {
        Ok(status) => {
            persist_startup(&st);
            (StatusCode::OK, Json(json!(status)))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn deploy_network(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(cfg): Json<NetworkInterfaceSettings>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let res = st.net.lock().expect("net").deploy(cfg);
    match res {
        Ok(()) => {
            persist_startup(&st);
            (StatusCode::OK, Json(json!({ "ok": true })))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn list_leases(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let leases = st.net.lock().expect("net").leases();
    (StatusCode::OK, Json(json!(leases)))
}

#[derive(Deserialize)]
struct TypeReq {
    text: String,
    #[serde(default = "default_us")]
    layout: String,
    #[serde(default)]
    delay_ms: u64,
}
fn default_us() -> String {
    "us".into()
}

async fn hid_type(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<TypeReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match st.hid.type_text(&req.text, &req.layout, req.delay_ms).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

#[derive(Deserialize)]
struct DuckyReq {
    #[serde(default = "default_script_name")]
    name: String,
    script: String,
    #[serde(default = "default_us")]
    layout: String,
}
fn default_script_name() -> String {
    "inline.txt".into()
}

async fn hid_ducky(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<DuckyReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match st.hid.start_ducky_script(req.name, req.script, req.layout) {
        Ok(job) => (StatusCode::OK, Json(json!(job))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

#[derive(Deserialize)]
struct MouseReq {
    #[serde(default)]
    buttons: u8,
    #[serde(default)]
    dx: i8,
    #[serde(default)]
    dy: i8,
    #[serde(default)]
    wheel: i8,
}

async fn hid_mouse(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<MouseReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match st.hid.mouse_report(req.buttons, req.dx, req.dy, req.wheel).await {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn hid_cancel_all(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    st.hid.cancel_all();
    (StatusCode::OK, Json(json!({ "ok": true })))
}

async fn list_templates(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match st.templates.list() {
        Ok(list) => (StatusCode::OK, Json(json!(list))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn save_template(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(tpl): Json<MasterTemplate>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match st.templates.save(&tpl) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn get_template(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match st.templates.load(&name) {
        Ok(tpl) => (StatusCode::OK, Json(json!(tpl))),
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

#[derive(Deserialize)]
struct SnapshotReq {
    name: String,
}

fn snapshot_current(st: &AppState, name: String) -> MasterTemplate {
    let usb = st.usb.lock().expect("usb").status().settings;
    let wifi = st.wifi.lock().expect("wifi").settings().clone();
    let bluetooth = st.bt.lock().expect("bt").settings().clone();
    let networks = st.net.lock().expect("net").list();
    let triggers = st.triggers.list_rules();
    let sequences = st.sequences.lock().expect("sequences").clone();
    MasterTemplate {
        name,
        usb,
        wifi,
        bluetooth,
        networks,
        triggers,
        sequences,
    }
}

fn apply_template(st: &AppState, tpl: &MasterTemplate) -> Result<()> {
    st.usb.lock().expect("usb").deploy(tpl.usb.clone())?;
    {
        let mut net = st.net.lock().expect("net");
        for iface in &tpl.networks {
            let _ = net.deploy(iface.clone());
        }
    }
    let _ = st.wifi.lock().expect("wifi").deploy(tpl.wifi.clone());
    let _ = st.bt.lock().expect("bt").deploy(tpl.bluetooth.clone());
    st.triggers.set_rules(tpl.triggers.clone());
    *st.sequences.lock().expect("sequences") = tpl.sequences.clone();
    Ok(())
}

async fn snapshot_template(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SnapshotReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let tpl = snapshot_current(&st, req.name.trim().to_string());
    match st.templates.save(&tpl) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true, "name": tpl.name }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn deploy_template_by_name(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let tpl = match st.templates.load(&name) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("{e:#}") })),
            )
        }
    };
    match apply_template(&st, &tpl) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true, "name": name }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn set_startup_template(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let mut tpl = match st.templates.load(&name) {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("{e:#}") })),
            )
        }
    };
    tpl.name = "startup".into();
    match st.templates.save(&tpl) {
        Ok(()) => {
            let _ = fs::write(st.paths.db_dir.join(".boot_profile"), &name);
            (StatusCode::OK, Json(json!({ "ok": true, "boot_profile": name })))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn delete_template(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    if name == "startup" {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "cannot delete the startup template" })),
        );
    }
    match st.templates.delete(&name) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

async fn list_triggers(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    (StatusCode::OK, Json(json!(st.triggers.list_rules())))
}

async fn set_triggers(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(rules): Json<Vec<TriggerAction>>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    st.triggers.set_rules(rules.clone());
    // Persist trigger rules into startup.json so they survive reboot
    if let Ok(mut startup) = st.templates.load_or_default_startup() {
        startup.triggers = rules;
        let _ = st.templates.save(&startup);
    }
    (StatusCode::OK, Json(json!({ "ok": true })))
}

async fn test_trigger_event(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(ev): Json<TriggerEvent>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let actions = st.triggers.emit(ev);
    let count = actions.len();
    execute_trigger_actions(Arc::clone(&st), actions);
    (StatusCode::OK, Json(json!({ "ok": true, "actions_triggered": count })))
}

async fn list_sequences(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let list = st.sequences.lock().expect("sequences").clone();
    (StatusCode::OK, Json(json!(list)))
}

async fn set_sequences(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(seqs): Json<Vec<ActionSequence>>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    *st.sequences.lock().expect("sequences") = seqs;
    persist_startup(&st);
    (StatusCode::OK, Json(json!({ "ok": true })))
}

async fn run_sequence_handler(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(id): AxumPath<String>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let found = st
        .sequences
        .lock()
        .expect("sequences")
        .iter()
        .find(|s| s.id == id)
        .cloned();
    match found {
        Some(seq) => {
            let step_count = seq.steps.iter().filter(|s| s.enabled).count();
            spawn_sequence(Arc::clone(&st), seq);
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "steps": step_count })),
            )
        }
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("sequence '{id}' not found") })),
        ),
    }
}

fn spawn_sequence(st: Arc<AppState>, seq: ActionSequence) {
    tokio::spawn(async move {
        info!("starting action sequence '{}' ({} steps)", seq.name, seq.steps.len());
        for (idx, step) in seq.steps.into_iter().enumerate() {
            if !step.enabled {
                continue;
            }
            if step.delay_before_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(step.delay_before_ms)).await;
            }
            info!("sequence '{}' step {}: {:?}", seq.name, idx + 1, step.action);
            match step.action {
                ActionKind::RunDuckyScript { script, layout } => {
                    let body = if let Ok(p) = safe_payload_path(&st.paths.scripts_dir, &script) {
                        if p.is_file() {
                            fs::read_to_string(&p).unwrap_or_else(|_| script.clone())
                        } else {
                            script.clone()
                        }
                    } else {
                        script.clone()
                    };
                    led_blink_bg(1);
                    match st.hid.start_ducky_script(
                        format!("{}:step{}", seq.name, idx + 1),
                        body,
                        layout,
                    ) {
                        Ok(job) => {
                            // Wait for this DuckyScript job to finish before starting the next step
                            while st.hid.list_jobs().iter().any(|j| j.id == job.id) {
                                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                            }
                        }
                        Err(e) => warn!("sequence '{}' step {} DuckyScript failed: {e:#}", seq.name, idx + 1),
                    }
                }
                ActionKind::RunShellScript { command } => {
                    let _ = tokio::task::spawn_blocking(move || {
                        Command::new("/bin/sh").args(["-c", &command]).status()
                    })
                    .await;
                }
                ActionKind::DeployTemplate { name } => {
                    if let Ok(tpl) = st.templates.load(&name) {
                        let _ = apply_template(&st, &tpl);
                    }
                }
                ActionKind::LedBlink { count } => {
                    led_blink_bg(count.clamp(1, 20));
                }
                ActionKind::LogMessage { message } => {
                    info!("sequence '{}' log: {message}", seq.name);
                }
                ActionKind::RunSequence { .. } => {
                    warn!("nested RunSequence ignored inside sequence '{}'", seq.name);
                }
            }
        }
        info!("finished action sequence '{}'", seq.name);
    });
}

fn execute_trigger_actions(st: Arc<AppState>, actions: Vec<ActionKind>) {
    for action in actions {
        match action {
            ActionKind::RunDuckyScript { script, layout } => {
                let body = if let Ok(p) = safe_payload_path(&st.paths.scripts_dir, &script) {
                    if p.is_file() {
                        fs::read_to_string(&p).unwrap_or_else(|_| script.clone())
                    } else {
                        script.clone()
                    }
                } else {
                    script.clone()
                };
                led_blink_bg(2);
                if let Err(e) = st.hid.start_ducky_script("trigger".into(), body, layout) {
                    warn!("trigger RunDuckyScript failed: {e:#}");
                }
            }
            ActionKind::DeployTemplate { name } => match st.templates.load(&name) {
                Ok(tpl) => {
                    if let Err(e) = apply_template(&st, &tpl) {
                        warn!("trigger DeployTemplate '{name}' failed: {e:#}");
                    }
                }
                Err(e) => warn!("trigger DeployTemplate '{name}' not found: {e:#}"),
            },
            ActionKind::RunSequence { id } => {
                let found = st
                    .sequences
                    .lock()
                    .expect("sequences")
                    .iter()
                    .find(|s| s.id == id)
                    .cloned();
                if let Some(seq) = found {
                    spawn_sequence(Arc::clone(&st), seq);
                } else {
                    warn!("trigger RunSequence '{id}' not found");
                }
            }
            ActionKind::LedBlink { count } => {
                led_blink_bg(count.clamp(1, 20));
            }
            ActionKind::RunShellScript { .. } | ActionKind::LogMessage { .. } => {}
        }
    }
}

#[derive(Deserialize)]
struct CreateUmsReq {
    name: String,
    #[serde(default = "default_ums_mb")]
    size_mb: u32,
    #[serde(default = "default_ums_label")]
    label: String,
}
fn default_ums_mb() -> u32 {
    32
}
fn default_ums_label() -> String {
    "PWNPI".into()
}

async fn create_ums_image(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateUmsReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let clean = req.name.trim().replace('/', "_").replace("..", "");
    if clean.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "image name required" })),
        );
    }
    let size_mb = req.size_mb.clamp(4, 4096);
    let label = req.label;
    let full = st.paths.ums_dir.join(&clean);
    let path_str = full.to_string_lossy().to_string();
    let p_clone = path_str.clone();
    let res = tokio::task::spawn_blocking(move || pwnpi_usb::ensure_fat_image(&p_clone, size_mb, &label))
        .await;
    match res {
        Ok(Ok(())) => (StatusCode::OK, Json(json!({ "ok": true, "path": path_str }))),
        Ok(Err(e)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        ),
    }
}

async fn list_ums(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let mut files = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&st.paths.ums_dir) {
        for e in entries.flatten() {
            if let Some(name) = e.file_name().to_str() {
                if !name.starts_with('.') {
                    files.push(name.to_string());
                }
            }
        }
    }
    files.sort();
    (StatusCode::OK, Json(json!(files)))
}

async fn delete_ums_image(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    AxumPath(name): AxumPath<String>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let clean = name.trim().replace('/', "_").replace("..", "");
    if clean.is_empty() || clean.starts_with('.') {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid image name" })),
        );
    }
    let full = st.paths.ums_dir.join(&clean);
    let full_str = full.to_string_lossy().to_string();
    {
        let usb = st.usb.lock().expect("usb").status();
        if usb.settings.enabled && usb.settings.use_ums && usb.settings.ums_file == full_str {
            return (
                StatusCode::CONFLICT,
                Json(json!({ "error": "cannot delete the currently mounted drive — switch drives or disable Mass Storage first" })),
            );
        }
    }
    match fs::remove_file(&full) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("delete failed: {e}") })),
        ),
    }
}

// ---------------------------------------------------------------------------
// Saved DuckyScript Payloads & Folders (/data/payloads)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct PayloadNode {
    name: String,
    path: String,
    is_dir: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    children: Vec<PayloadNode>,
}

/// Safely resolve a relative payload path inside `base`, rejecting `..`,
/// absolute paths, and null bytes.
fn safe_payload_path(base: &Path, rel: &str) -> Result<PathBuf, &'static str> {
    let trimmed = rel.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err("path cannot be empty");
    }
    let mut out = base.to_path_buf();
    for comp in Path::new(trimmed).components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_str().ok_or("invalid utf-8 in path")?;
                if s.starts_with('.') {
                    return Err("hidden names are not allowed");
                }
                out.push(seg);
            }
            _ => return Err("invalid path component"),
        }
    }
    Ok(out)
}

fn read_payload_tree(base: &Path, dir: &Path) -> Vec<PayloadNode> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nodes = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let rel = p
            .strip_prefix(base)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        let is_dir = p.is_dir();
        let children = if is_dir {
            read_payload_tree(base, &p)
        } else {
            Vec::new()
        };
        nodes.push(PayloadNode {
            name: name.to_string(),
            path: rel,
            is_dir,
            children,
        });
    }
    nodes.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    nodes
}

async fn list_payloads(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let _ = fs::create_dir_all(&st.paths.scripts_dir);
    let tree = read_payload_tree(&st.paths.scripts_dir, &st.paths.scripts_dir);
    (StatusCode::OK, Json(json!({ "items": tree })))
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
}

async fn read_payload_file(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<PathQuery>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let full = match safe_payload_path(&st.paths.scripts_dir, &q.path) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    match fs::read_to_string(&full) {
        Ok(content) => (
            StatusCode::OK,
            Json(json!({ "path": q.path, "content": content })),
        ),
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("read failed: {e}") })),
        ),
    }
}

#[derive(Deserialize)]
struct SavePayloadReq {
    path: String,
    content: String,
}

async fn save_payload_file(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<SavePayloadReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let full = match safe_payload_path(&st.paths.scripts_dir, &req.path) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    if let Some(parent) = full.parent() {
        if let Err(e) = fs::create_dir_all(parent) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("mkdir failed: {e}") })),
            );
        }
    }
    let tmp = full.with_extension("pwnpi.tmp");
    let res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp)?;
        f.write_all(req.content.as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, &full)?;
        if let Some(parent) = full.parent() {
            if let Ok(df) = File::open(parent) {
                let _ = df.sync_all();
            }
        }
        Ok(())
    })();
    match res {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true, "path": req.path }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("save failed: {e}") })),
        ),
    }
}

#[derive(Deserialize)]
struct FolderReq {
    path: String,
}

async fn create_payload_folder(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<FolderReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let full = match safe_payload_path(&st.paths.scripts_dir, &req.path) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    match fs::create_dir_all(&full) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true, "path": req.path }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("mkdir failed: {e}") })),
        ),
    }
}

async fn delete_payload_entry(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<PathQuery>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let full = match safe_payload_path(&st.paths.scripts_dir, &q.path) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    let res = if full.is_dir() {
        fs::remove_dir_all(&full)
    } else {
        fs::remove_file(&full)
    };
    match res {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("delete failed: {e}") })),
        ),
    }
}

#[derive(Deserialize)]
struct MovePayloadReq {
    from: String,
    to_dir: String,
}

async fn move_payload_entry(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<MovePayloadReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let src = match safe_payload_path(&st.paths.scripts_dir, &req.from) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    let dst_dir = match safe_payload_path(&st.paths.scripts_dir, &req.to_dir) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    if !src.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "source script not found" })),
        );
    }
    let Some(file_name) = src.file_name() else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid source path" })),
        );
    };
    if let Err(e) = fs::create_dir_all(&dst_dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("mkdir failed: {e}") })),
        );
    }
    let dst = dst_dir.join(file_name);
    if src == dst {
        return (
            StatusCode::OK,
            Json(json!({ "ok": true, "path": req.from })),
        );
    }
    if dst.starts_with(&src) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "cannot move a folder into itself" })),
        );
    }
    if dst.exists() {
        return (
            StatusCode::CONFLICT,
            Json(json!({ "error": "an entry with that name already exists in the destination folder" })),
        );
    }
    match fs::rename(&src, &dst) {
        Ok(()) => {
            if let Ok(df) = File::open(&dst_dir) {
                let _ = df.sync_all();
            }
            let new_rel = dst
                .strip_prefix(&st.paths.scripts_dir)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            (StatusCode::OK, Json(json!({ "ok": true, "path": new_rel })))
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("move failed: {e}") })),
        ),
    }
}

#[derive(Deserialize)]
struct RunPayloadReq {
    path: String,
    #[serde(default = "default_us")]
    layout: String,
}

async fn run_payload_file(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<RunPayloadReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let full = match safe_payload_path(&st.paths.scripts_dir, &req.path) {
        Ok(p) => p,
        Err(msg) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))),
    };
    let script = match fs::read_to_string(&full) {
        Ok(s) => s,
        Err(e) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("cannot read script: {e}") })),
            )
        }
    };
    match st.hid.start_ducky_script(req.path, script, req.layout) {
        Ok(job) => (StatusCode::OK, Json(json!(job))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

#[derive(Serialize)]
struct SysActionResp {
    ok: bool,
}

async fn system_reboot(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let _ = Command::new("reboot").status();
    });
    (StatusCode::OK, Json(json!(SysActionResp { ok: true })))
}

async fn system_shutdown(State(st): State<Arc<AppState>>, headers: HeaderMap) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    tokio::spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        let _ = Command::new("poweroff").status();
    });
    (StatusCode::OK, Json(json!(SysActionResp { ok: true })))
}

fn data_storage_usage() -> serde_json::Value {
    let out = Command::new("df").args(["-k", "/data"]).output();
    if let Ok(o) = out {
        if o.status.success() {
            let txt = String::from_utf8_lossy(&o.stdout);
            if let Some(line) = txt.lines().last() {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 5 {
                    let total_kb: u64 = cols[1].parse().unwrap_or(0);
                    let used_kb: u64 = cols[2].parse().unwrap_or(0);
                    let avail_kb: u64 = cols[3].parse().unwrap_or(0);
                    return json!({
                        "total_bytes": total_kb * 1024,
                        "used_bytes": used_kb * 1024,
                        "avail_bytes": avail_kb * 1024,
                        "use_pct": cols[4],
                    });
                }
            }
        }
    }
    json!(null)
}

fn find_led_dir() -> Option<PathBuf> {
    for name in ["ACT", "led0", "default-on"] {
        let p = PathBuf::from("/sys/class/leds").join(name);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(mut rd) = fs::read_dir("/sys/class/leds") {
        if let Some(Ok(e)) = rd.next() {
            return Some(e.path());
        }
    }
    None
}

fn led_status() -> serde_json::Value {
    let Some(dir) = find_led_dir() else {
        return json!({ "available": false });
    };
    let brightness = fs::read_to_string(dir.join("brightness"))
        .unwrap_or_default()
        .trim()
        .to_string();
    let trigger_raw = fs::read_to_string(dir.join("trigger")).unwrap_or_default();
    let active_trigger = trigger_raw
        .split_whitespace()
        .find(|s| s.starts_with('[') && s.ends_with(']'))
        .map(|s| s.trim_matches(|c| c == '[' || c == ']').to_string())
        .unwrap_or_else(|| "none".into());
    json!({
        "available": true,
        "name": dir.file_name().and_then(|s| s.to_str()).unwrap_or("ACT"),
        "brightness": brightness,
        "trigger": active_trigger,
    })
}

fn led_set(mode: &str, count: u32) -> Result<()> {
    let Some(dir) = find_led_dir() else {
        anyhow::bail!("no onboard LED found under /sys/class/leds");
    };
    match mode {
        "on" => {
            let _ = fs::write(dir.join("trigger"), "none");
            fs::write(dir.join("brightness"), "1")?;
        }
        "off" => {
            let _ = fs::write(dir.join("trigger"), "none");
            fs::write(dir.join("brightness"), "0")?;
        }
        "heartbeat" => {
            let _ = fs::write(dir.join("trigger"), "heartbeat");
        }
        "timer" => {
            let _ = fs::write(dir.join("trigger"), "timer");
        }
        "mmc0" | "default" => {
            let _ = fs::write(dir.join("trigger"), "mmc0");
        }
        "blink" => {
            led_blink_bg(count.clamp(1, 20));
        }
        other => anyhow::bail!("unknown LED mode: {other}"),
    }
    Ok(())
}

fn led_blink_bg(count: u32) {
    let Some(dir) = find_led_dir() else { return };
    tokio::spawn(async move {
        let _ = fs::write(dir.join("trigger"), "none");
        for _ in 0..count {
            let _ = fs::write(dir.join("brightness"), "1");
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
            let _ = fs::write(dir.join("brightness"), "0");
            tokio::time::sleep(std::time::Duration::from_millis(120)).await;
        }
        let _ = fs::write(dir.join("trigger"), "mmc0");
    });
}

#[derive(Deserialize)]
struct LedReq {
    mode: String,
    #[serde(default = "default_blink_count")]
    count: u32,
}
fn default_blink_count() -> u32 {
    3
}

async fn system_led_set(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<LedReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    match led_set(&req.mode, req.count) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true, "led": led_status() }))),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

#[derive(Deserialize)]
struct GpioWatchReq {
    pins: Vec<u32>,
}

fn gpio_export_and_read(pin: u32) -> Option<u8> {
    let pin_dir = PathBuf::from(format!("/sys/class/gpio/gpio{pin}"));
    if !pin_dir.exists() {
        let _ = fs::write("/sys/class/gpio/export", pin.to_string());
        let _ = fs::write(pin_dir.join("direction"), "in");
    }
    fs::read_to_string(pin_dir.join("value"))
        .ok()
        .and_then(|s| s.trim().parse::<u8>().ok())
}

async fn system_gpio_set(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<GpioWatchReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let clean: Vec<u32> = req
        .pins
        .into_iter()
        .filter(|&p| (2..=27).contains(&p))
        .collect();
    *st.gpio_pins.lock().expect("gpio") = clean.clone();
    (StatusCode::OK, Json(json!({ "ok": true, "gpio_pins": clean })))
}

#[derive(Deserialize)]
struct PasswordReq {
    current_password: String,
    new_password: String,
}

async fn system_password(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<PasswordReq>,
) -> impl IntoResponse {
    let user = match require_auth(&st, &headers) {
        Ok(u) => u,
        Err(c) => return (c, Json(json!({ "error": "unauthorized" }))),
    };
    if !st.auth.verify(&user, &req.current_password) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "current password is incorrect" })),
        );
    }
    if req.new_password.len() < 8 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "new password must be at least 8 characters" })),
        );
    }
    match st.auth.set_password(&user, &req.new_password) {
        Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e:#}") })),
        ),
    }
}

#[derive(Deserialize)]
struct LogsQuery {
    #[serde(default = "default_log_source")]
    source: String,
    #[serde(default = "default_log_lines")]
    lines: usize,
}
fn default_log_source() -> String {
    "pwnpi".into()
}
fn default_log_lines() -> usize {
    200
}

async fn system_logs(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(q): Query<LogsQuery>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let limit = q.lines.clamp(10, 1000);
    let raw = match q.source.as_str() {
        "pwnpi" => fs::read_to_string("/var/log/pwnpi.log")
            .unwrap_or_else(|e| format!("(unable to read /var/log/pwnpi.log: {e})")),
        "firstboot" => fs::read_to_string("/data/firstboot.log")
            .unwrap_or_else(|e| format!("(unable to read /data/firstboot.log: {e})")),
        "dmesg" => match Command::new("dmesg").output() {
            Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
            Err(e) => format!("(dmesg failed: {e})"),
        },
        other => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("unknown log source: {other}") })),
            )
        }
    };
    let all_lines: Vec<&str> = raw.lines().collect();
    let start = all_lines.len().saturating_sub(limit);
    let content = all_lines[start..].join("\n");
    (
        StatusCode::OK,
        Json(json!({
            "source": q.source,
            "lines": all_lines.len() - start,
            "content": content,
        })),
    )
}

async fn system_backup(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (
            c,
            [(header::CONTENT_TYPE, "application/json")],
            Bytes::from_static(br#"{"error":"unauthorized"}"#),
        )
            .into_response();
    }
    let res = tokio::task::spawn_blocking(|| {
        Command::new("/bin/sh")
            .args(["-c", "tar -C /data -cf - db payloads 2>/dev/null | gzip -c"])
            .output()
    })
    .await;
    match res {
        Ok(Ok(out)) if out.status.success() && !out.stdout.is_empty() => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "application/gzip"),
                (
                    header::CONTENT_DISPOSITION,
                    "attachment; filename=\"pwnpi-backup.tar.gz\"",
                ),
            ],
            Bytes::from(out.stdout),
        )
            .into_response(),
        Ok(Ok(out)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("backup failed: {}", String::from_utf8_lossy(&out.stderr)) })),
        )
            .into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "backup command failed" })),
        )
            .into_response(),
    }
}

async fn system_restore(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    if body.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "empty backup file" })),
        );
    }
    let tmp = PathBuf::from("/tmp/pwnpi-restore.tar.gz");
    if let Err(e) = fs::write(&tmp, &body) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed writing temp archive: {e}") })),
        );
    }
    // Validate archive entries strictly before extracting
    let list_out = Command::new("/bin/sh")
        .args(["-c", "gzip -dc /tmp/pwnpi-restore.tar.gz | tar -tf -"])
        .output();
    let entries: Vec<String> = match list_out {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout)
            .lines()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Ok(o) => {
            let _ = fs::remove_file(&tmp);
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid .tar.gz archive: {}", String::from_utf8_lossy(&o.stderr)) })),
            );
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("tar inspect failed: {e}") })),
            );
        }
    };
    if entries.is_empty() {
        let _ = fs::remove_file(&tmp);
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "archive contains no entries" })),
        );
    }
    for entry in &entries {
        let clean = entry.trim_start_matches("./");
        if clean.starts_with('/')
            || clean.contains("..")
            || !(clean == "db"
                || clean == "payloads"
                || clean.starts_with("db/")
                || clean.starts_with("payloads/"))
        {
            let _ = fs::remove_file(&tmp);
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("unsafe path in archive: {entry}") })),
            );
        }
    }
    let extract = Command::new("/bin/sh")
        .args(["-c", "gzip -dc /tmp/pwnpi-restore.tar.gz | tar -C /data -xf - && sync"])
        .status();
    let _ = fs::remove_file(&tmp);
    match extract {
        Ok(s) if s.success() => {
            if let Ok(startup) = st.templates.load_or_default_startup() {
                st.triggers.set_rules(startup.triggers);
            }
            (
                StatusCode::OK,
                Json(json!({ "ok": true, "entries": entries.len() })),
            )
        }
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "failed extracting backup archive" })),
        ),
    }
}

#[derive(Deserialize)]
struct HttpsReq {
    enabled: bool,
    #[serde(default)]
    regenerate: bool,
}

async fn system_https(
    State(st): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<HttpsReq>,
) -> impl IntoResponse {
    if let Err(c) = require_auth(&st, &headers) {
        return (c, Json(json!({ "error": "unauthorized" })));
    }
    let mut https = st.https.lock().expect("https");
    if req.enabled {
        if let Err(e) = https.start(req.regenerate) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("{e:#}") })),
            );
        }
    } else {
        https.disable();
    }
    (StatusCode::OK, Json(json!({ "ok": true, "https": https.status() })))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info".into()),
        )
        .init();

    let paths = PwnPiPaths::default();
    let auth = AuthStore::open(&paths.auth_file)?;
    let templates = TemplateStore::open(&paths.db_dir)?;
    let startup = templates.load_or_default_startup()?;

    let mut usb = UsbManager::new(startup.usb.clone());
    if let Err(e) = usb.deploy(startup.usb.clone()) {
        warn!("USB gadget startup skipped/failed: {e:#}");
    }

    let mut net = NetworkManager::new();
    for iface_cfg in &startup.networks {
        if let Err(e) = net.deploy(iface_cfg.clone()) {
            warn!("network '{}' startup failed: {e:#}", iface_cfg.name);
        }
    }

    let mut wifi = WifiManager::new(&paths.psk_file, startup.wifi.clone());
    if let Err(e) = wifi.deploy(startup.wifi.clone()) {
        warn!("WiFi startup failed: {e:#}");
    }

    let mut bt = BluetoothManager::new(startup.bluetooth.clone());
    if let Err(e) = bt.deploy(startup.bluetooth.clone()) {
        warn!("Bluetooth startup failed: {e:#}");
    }

    let hid = HidManager::new(&paths.keymaps_dir);
    let triggers = TriggerEngine::new();
    triggers.set_rules(startup.triggers.clone());

    let mut https = HttpsManager::new(
        paths
            .auth_file
            .parent()
            .unwrap_or_else(|| Path::new("/etc/pwnpi")),
    );
    if https.is_enabled() {
        if let Err(e) = https.start(false) {
            warn!("HTTPS TLS proxy startup failed: {e:#}");
        }
    }

    let state = Arc::new(AppState {
        paths: paths.clone(),
        auth,
        tokens: TokenManager::default(),
        templates,
        usb: Mutex::new(usb),
        wifi: Mutex::new(wifi),
        bt: Mutex::new(bt),
        net: Mutex::new(net),
        hid,
        triggers,
        sequences: Mutex::new(startup.sequences.clone()),
        gpio_pins: Mutex::new(Vec::new()),
        https: Mutex::new(https),
    });

    // Fire ServiceStarted trigger actions on boot
    let boot_actions = state.triggers.emit(TriggerEvent::ServiceStarted);
    execute_trigger_actions(Arc::clone(&state), boot_actions);

    // Background USB UDC connect/disconnect watcher
    {
        let st_watch = Arc::clone(&state);
        tokio::spawn(async move {
            let mut last = UsbManager::udc_state();
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let cur = UsbManager::udc_state();
                if cur != last {
                    info!("USB UDC state changed: {last} -> {cur}");
                    let ev = if cur == "configured" {
                        Some(TriggerEvent::UsbConnected)
                    } else if last == "configured" {
                        Some(TriggerEvent::UsbDisconnected)
                    } else {
                        None
                    };
                    if let Some(ev) = ev {
                        let actions = st_watch.triggers.emit(ev);
                        execute_trigger_actions(Arc::clone(&st_watch), actions);
                    }
                    last = cur;
                }
            }
        });
    }

    // Background DHCP lease watcher -> emits DhcpLeaseGranted on new leases
    {
        let st_watch = Arc::clone(&state);
        tokio::spawn(async move {
            let mut seen: std::collections::HashSet<String> = st_watch
                .net
                .lock()
                .expect("net")
                .leases()
                .into_iter()
                .map(|l| format!("{}:{}", l.interface, l.mac))
                .collect();
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let leases = st_watch.net.lock().expect("net").leases();
                for l in leases {
                    let key = format!("{}:{}", l.interface, l.mac);
                    if seen.insert(key) {
                        let actions = st_watch.triggers.emit(TriggerEvent::DhcpLeaseGranted {
                            interface: l.interface,
                        });
                        execute_trigger_actions(Arc::clone(&st_watch), actions);
                    }
                }
            }
        });
    }

    // Background GPIO watcher -> emits GpioTriggered on falling edge (button press to GND)
    {
        let st_watch = Arc::clone(&state);
        tokio::spawn(async move {
            let mut last_vals: std::collections::HashMap<u32, u8> = std::collections::HashMap::new();
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                let pins = st_watch.gpio_pins.lock().expect("gpio").clone();
                for pin in pins {
                    if let Some(val) = gpio_export_and_read(pin) {
                        let prev = last_vals.insert(pin, val);
                        if prev == Some(1) && val == 0 {
                            info!("GPIO pin {pin} triggered (falling edge)");
                            let actions = st_watch
                                .triggers
                                .emit(TriggerEvent::GpioTriggered { pin });
                            execute_trigger_actions(Arc::clone(&st_watch), actions);
                        }
                    }
                }
            }
        });
    }

    let app = Router::new()
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/v1/status", get(get_status))
        .route("/api/v1/usb", post(deploy_usb))
        .route("/api/v1/wifi", post(deploy_wifi))
        .route("/api/v1/bluetooth", post(deploy_bt))
        .route("/api/v1/network", post(deploy_network))
        .route("/api/v1/network/leases", get(list_leases))
        .route("/api/v1/hid/type", post(hid_type))
        .route("/api/v1/hid/ducky", post(hid_ducky))
        .route("/api/v1/hid/mouse", post(hid_mouse))
        .route("/api/v1/hid/cancel", post(hid_cancel_all))
        .route("/api/v1/payloads", get(list_payloads))
        .route(
            "/api/v1/payloads/file",
            get(read_payload_file)
                .post(save_payload_file)
                .delete(delete_payload_entry),
        )
        .route("/api/v1/payloads/folder", post(create_payload_folder))
        .route("/api/v1/payloads/move", post(move_payload_entry))
        .route("/api/v1/payloads/run", post(run_payload_file))
        .route("/api/v1/templates", get(list_templates).post(save_template))
        .route("/api/v1/templates/snapshot", post(snapshot_template))
        .route(
            "/api/v1/templates/:name",
            get(get_template).delete(delete_template),
        )
        .route(
            "/api/v1/templates/:name/deploy",
            post(deploy_template_by_name),
        )
        .route(
            "/api/v1/templates/:name/startup",
            post(set_startup_template),
        )
        .route("/api/v1/triggers", get(list_triggers).post(set_triggers))
        .route("/api/v1/triggers/test", post(test_trigger_event))
        .route("/api/v1/sequences", get(list_sequences).post(set_sequences))
        .route("/api/v1/sequences/:id/run", post(run_sequence_handler))
        .route("/api/v1/ums", get(list_ums))
        .route("/api/v1/ums/:name", delete(delete_ums_image))
        .route("/api/v1/ums/create", post(create_ums_image))
        .route("/api/v1/system/led", post(system_led_set))
        .route("/api/v1/system/gpio", post(system_gpio_set))
        .route("/api/v1/system/password", post(system_password))
        .route("/api/v1/system/logs", get(system_logs))
        .route("/api/v1/system/backup", get(system_backup))
        .route(
            "/api/v1/system/restore",
            post(system_restore).layer(DefaultBodyLimit::max(20 * 1024 * 1024)),
        )
        .route("/api/v1/system/https", post(system_https))
        .route("/api/v1/system/reboot", post(system_reboot))
        .route("/api/v1/system/shutdown", post(system_shutdown))
        .fallback_service(ServeDir::new(&paths.www_dir))
        .with_state(state);

    let bind: SocketAddr = std::env::var("PWNPI_BIND")
        .unwrap_or_else(|_| "0.0.0.0:8000".into())
        .parse()?;
    info!("PwnPi Rust daemon listening on http://{bind}");
    let listener = tokio::net::TcpListener::bind(bind).await?;
    if let Err(e) = axum::serve(listener, app).await {
        error!("HTTP server error: {e}");
    }
    Ok(())
}
