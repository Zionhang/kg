//! Obsidian 伴侣（companion）协议服务端。
//!
//! 工作台在 `\\.\pipe\akaogong-obsidian-<32 hex>` 上起一个命名管道服务，
//! 然后用 `obsidian://akaogong-companion?endpoint=&token=&challenge=` 拉起
//! Obsidian。伴侣插件通过管道握手（HMAC-SHA256 挑战应答）后请求目录与正文。
//!
//! 帧格式：4 字节小端长度 + JSON body，上限 1MB。

use crate::vault_index::{
    material_detail_json, question_detail_json, QuestionRecord, VaultIndex, VaultState,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const PROTOCOL_VERSION: i64 = 1;
const MAX_FRAME_BYTES: usize = 1024 * 1024;
const MAX_ASSET_BYTES: usize = 20 * 1024 * 1024;
const MAX_ASSET_CHUNK_BYTES: usize = 512 * 1024;
const HANDSHAKE_CONTEXT: &str = "akaogong-obsidian-companion-v1";
const APP_VERSION: &str = "0.1.160";

// ─── 运行时状态 ──────────────────────────────────────────────────────

#[derive(Default)]
struct Inner {
    endpoint: Option<String>,
    token_hex: String,
    challenge_hex: String,
    task: Option<tokio::task::JoinHandle<()>>,
    connected: Option<Arc<std::sync::atomic::AtomicUsize>>,
    started_at: Option<std::time::Instant>,
}

pub struct Companion {
    inner: Mutex<Inner>,
}

impl Companion {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner::default()),
        }
    }

    pub fn status_json(&self) -> Value {
        let g = self.inner.lock().unwrap();
        let running = g.task.as_ref().map(|t| !t.is_finished()).unwrap_or(false);
        let connected = g
            .connected
            .as_ref()
            .map(|c| c.load(Ordering::SeqCst) > 0)
            .unwrap_or(false);
        let waiting_secs = g
            .started_at
            .map(|t| t.elapsed().as_secs())
            .unwrap_or(0);
        let message = if connected {
            "Obsidian 已连接考公知识库。"
        } else if running && waiting_secs >= 45 {
            "还没连上。请确认 Obsidian 已打开「考公知识库」窗口；若弹出「您是否信任这个仓库的作者」，请点「信任仓库作者并启用插件」，然后再点一次本按钮。"
        } else if running {
            "正在打开 Obsidian 知识库…若弹出「您是否信任这个仓库的作者」，请点「信任仓库作者并启用插件」，连接会自动完成。"
        } else {
            "已检测到本机 Obsidian，点击下方按钮即可打开知识库。"
        };
        json!({
            "running": running,
            "connected": connected,
            "phase": if connected { "connected" } else if running { "waiting" } else { "idle" },
            "message": message,
        })
    }

    pub fn stop(&self) -> Value {
        let mut g = self.inner.lock().unwrap();
        if let Some(task) = g.task.take() {
            task.abort();
        }
        g.endpoint = None;
        g.token_hex.clear();
        g.challenge_hex.clear();
        g.connected = None;
        g.started_at = None;
        json!({
            "running": false,
            "connected": false,
            "phase": "idle",
            "message": "已停止考公知识库连接服务。",
        })
    }

    /// 启动（或复用）伴侣管道服务，并拉起 Obsidian 打开伴侣知识库。
    pub fn start(&self, vault: Arc<VaultState>, exe: Option<PathBuf>) -> Value {
        let exe = match exe {
            Some(e) => e,
            None => {
                return json!({
                    "running": false,
                    "connected": false,
                    "phase": "idle",
                    "message": "未检测到本机 Obsidian，请先安装后再打开知识库。",
                })
            }
        };

        let vault_dir = companion_vault_dir();
        if let Err(e) = ensure_vault(&vault_dir) {
            return json!({
                "running": false,
                "connected": false,
                "phase": "idle",
                "message": format!("无法准备 Obsidian 伴侣知识库：{e}"),
            });
        }
        // 邀请 URL 带 vault= 参数时，Obsidian 只认识自己 obsidian.json 里登记过的 vault；
        // 未登记会在启动时被丢弃（表现为 “Vault not found”），因此先登记。
        ensure_obsidian_vault_registered(&vault_dir);
        let obsidian_running = obsidian_running();
        // Obsidian 只在启动时读取 vault 列表。如果伴侣知识库是在它启动之后才登记的，
        // 当前实例根本不知道这个 vault，发 open?vault= 只会弹出 “Vault not found”。
        // 这种一次性情况不要发 URL，直接提示用户退出 Obsidian 后再点。
        if obsidian_running && running_instance_blind_to_vault() {
            return json!({
                "running": false,
                "connected": false,
                "phase": "idle",
                "message": "Obsidian 正在运行，但它还没加载考公知识库。请右键任务栏的 Obsidian 图标选择「退出」，然后再点一次本按钮（只需一次）。",
            });
        }

        let mut g = self.inner.lock().unwrap();
        let alive = g.task.as_ref().map(|t| !t.is_finished()).unwrap_or(false);
        if !alive {
            let token = random_bytes(64);
            let challenge = random_bytes(32);
            let endpoint = format!(
                r"\\.\pipe\akaogong-obsidian-{}",
                uuid::Uuid::new_v4().simple()
            );
            let connected = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let stop = Arc::new(AtomicBool::new(false));
            let token_hex = hex(&token);
            let challenge_hex = hex(&challenge);
            let ctx = Arc::new(ConnCtx {
                token,
                challenge,
                vault: vault.clone(),
                connected: connected.clone(),
                assets: Mutex::new(HashMap::new()),
            });
            g.task = Some(runtime().spawn(run_server(endpoint.clone(), ctx, stop)));
            g.connected = Some(connected);
            g.endpoint = Some(endpoint);
            g.token_hex = token_hex;
            g.challenge_hex = challenge_hex;
        }

        let url = invitation_url(g.endpoint.as_deref().unwrap_or(""), &g.token_hex, &g.challenge_hex);
        let connected = g
            .connected
            .clone()
            .unwrap_or_else(|| Arc::new(std::sync::atomic::AtomicUsize::new(0)));
        drop(g);

        launch_obsidian(
            exe,
            vault_dir.clone(),
            open_vault_url(&obsidian_vault_name(&vault_dir)),
            url,
            connected,
            obsidian_running,
        );
        self.inner.lock().unwrap().started_at = Some(std::time::Instant::now());

        let message = if obsidian_running {
            "已请求 Obsidian 打开考公知识库窗口。若弹出「您是否信任这个仓库的作者」，请点「信任仓库作者并启用插件」。"
        } else {
            "正在启动 Obsidian 并打开考公知识库。首次打开若弹出「您是否信任这个仓库的作者」，请点「信任仓库作者并启用插件」。"
        };
        json!({
            "running": true,
            "connected": false,
            "phase": "waiting",
            "message": message,
            "vaultPath": vault_dir.display().to_string(),
        })
    }
}

impl Default for Companion {
    fn default() -> Self {
        Self::new()
    }
}

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("companion runtime")
    })
}

// ─── 伴侣知识库与启动 ────────────────────────────────────────────────

pub fn companion_vault_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    base.join("com.akaogong.desktop")
        .join("obsidian-companion-vault")
}

const PLUGIN_MAIN_JS: &str = include_str!("companion_assets/main.js");
const PLUGIN_STYLES_CSS: &str = include_str!("companion_assets/styles.css");
const PLUGIN_MANIFEST: &str = include_str!("companion_assets/manifest.json");

fn write_if_changed(path: &Path, content: &str) -> std::io::Result<()> {
    let same = std::fs::read_to_string(path)
        .map(|old| old == content)
        .unwrap_or(false);
    if same {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut f = std::fs::File::create(path)?;
    f.write_all(content.as_bytes())
}

/// 确保伴侣知识库与伴侣插件存在（幂等）。
fn ensure_vault(dir: &Path) -> std::io::Result<()> {
    let plugin_dir = dir.join(".obsidian").join("plugins").join("akaogong-companion");
    std::fs::create_dir_all(&plugin_dir)?;
    write_if_changed(&plugin_dir.join("main.js"), PLUGIN_MAIN_JS)?;
    write_if_changed(&plugin_dir.join("styles.css"), PLUGIN_STYLES_CSS)?;
    write_if_changed(&plugin_dir.join("manifest.json"), PLUGIN_MANIFEST)?;
    write_if_changed(
        &dir.join(".akaogong-companion-vault"),
        "akaogong-companion-vault-v1",
    )?;

    let enabled_path = dir.join(".obsidian").join("community-plugins.json");
    let mut plugins: Vec<String> = std::fs::read_to_string(&enabled_path)
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default();
    if !plugins.iter().any(|p| p == "akaogong-companion") {
        plugins.push("akaogong-companion".to_string());
        let serialized = serde_json::to_string_pretty(&plugins).unwrap_or_else(|_| "[]".into());
        write_if_changed(&enabled_path, &serialized)?;
    }

    // Obsidian 打开含社区插件的 vault 时会弹「是否信任这个仓库的作者」，
    // 未信任（Restricted Mode）前插件不加载，表现为知识库一直“未连接”。
    // 该信任记录存在 Obsidian 的 localStorage（enable-plugin-<vault id>），
    // 无法由外部写入，只能在界面提示用户点击一次。
    Ok(())
}

fn obsidian_vault_name(dir: &Path) -> String {
    dir.file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "obsidian-companion-vault".to_string())
}

fn obsidian_config_path() -> Option<PathBuf> {
    std::env::var("APPDATA")
        .ok()
        .map(|a| PathBuf::from(a).join("obsidian").join("obsidian.json"))
}

fn same_path(a: &str, b: &str) -> bool {
    let norm = |s: &str| {
        s.replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    norm(a) == norm(b)
}

fn random_vault_id() -> String {
    let bytes = random_bytes(8);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 把伴侣知识库登记进 Obsidian 的 vault 列表。
///
/// Obsidian 只接受 `obsidian://open?vault=<名称>` 指向自己登录过的 vault；
/// 没有登记会直接丢弃该 URL（表现为 “Vault not found”）。这里做幂等合并：
/// 已存在同路径条目就复用其 id，同时清掉历史遗留的重复条目，避免 Obsidian
/// 因为重复路径而拒绝打开。
pub fn ensure_obsidian_vault_registered(dir: &Path) {
    let cfg = match obsidian_config_path() {
        Some(c) => c,
        None => return,
    };
    // Obsidian 尚未运行过：没有配置文件，冷启动带路径打开时它会自己登记。
    if !cfg.is_file() {
        return;
    }
    let mut root: Value = match std::fs::read_to_string(&cfg)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        Some(v) => v,
        None => return,
    };

    let target = dir.display().to_string();
    let mut vaults: serde_json::Map<String, Value> = match root.get("vaults") {
        Some(Value::Object(m)) => m.clone(),
        _ => serde_json::Map::new(),
    };

    let mut keep: Option<String> = None;
    let mut dups: Vec<String> = Vec::new();
    for (k, v) in vaults.iter() {
        let p = match v.get("path").and_then(|p| p.as_str()) {
            Some(p) => p,
            None => continue,
        };
        if same_path(p, &target) {
            match keep {
                None => keep = Some(k.clone()),
                Some(_) => dups.push(k.clone()),
            }
        }
    }

    let mut changed = false;
    let mut added = false;
    for k in dups {
        vaults.remove(&k);
        changed = true;
    }
    if keep.is_none() {
        vaults.insert(
            random_vault_id(),
            json!({
                "path": target,
                "ts": chrono::Utc::now().timestamp_millis(),
                "open": false,
            }),
        );
        changed = true;
        added = true;
    }
    if !changed {
        return;
    }

    root["vaults"] = Value::Object(vaults);
    let serialized = match serde_json::to_string(&root) {
        Ok(s) => s,
        Err(_) => return,
    };
    // 原子写：先写临时文件再替换，避免写坏 Obsidian 的配置。
    let tmp = cfg.with_extension("json.tmp");
    if std::fs::write(&tmp, serialized).is_ok() && std::fs::rename(&tmp, &cfg).is_ok() && added {
        // 记录“新登记”的时间：Obsidian 只在启动时读配置，靠它判断
        // 当前运行的实例是否认识这个 vault。
        let _ = std::fs::write(
            registration_marker_path(),
            chrono::Utc::now().timestamp_millis().to_string(),
        );
    }
}

fn registration_marker_path() -> PathBuf {
    companion_vault_dir().with_file_name("companion-vault-registered-at")
}

fn registered_at_ms() -> Option<i64> {
    std::fs::read_to_string(registration_marker_path())
        .ok()
        .and_then(|s| s.trim().parse::<i64>().ok())
}

/// Obsidian 进程的启动时间（毫秒时间戳）。
fn obsidian_started_ms() -> Option<i64> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$p = Get-Process -Name Obsidian -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1; if ($p) { [int64](([datetimeoffset]$p.StartTime).ToUnixTimeMilliseconds()) }",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<i64>()
        .ok()
}

/// 当前运行的 Obsidian 实例是否还不知道伴侣知识库（登记发生在其启动之后）。
fn running_instance_blind_to_vault() -> bool {
    match (registered_at_ms(), obsidian_started_ms()) {
        (Some(registered), Some(started)) => registered > started,
        _ => false,
    }
}

fn obsidian_running() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq Obsidian.exe", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_lowercase().contains("obsidian.exe"))
        .unwrap_or(false)
}

fn invitation_url(endpoint: &str, token: &str, challenge: &str) -> String {
    format!(
        "obsidian://akaogong-companion?endpoint={}&token={}&challenge={}",
        percent_encode(endpoint),
        token,
        challenge
    )
}

/// 让 Obsidian 打开/聚焦伴侣知识库窗口。
///
/// 注意：Obsidian 会自己消费带 `vault=` 的 URL（只做开关 vault，不会转给插件），
/// 所以这个 URL 只用来把窗口拉到前台，真正的邀请随后用不带 `vault=` 的 URL 发。
fn open_vault_url(vault_name: &str) -> String {
    format!("obsidian://open?vault={}", percent_encode(vault_name))
}

fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len() * 3);
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn open_url(exe: &Path, url: &str) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    // 不能走 cmd/rundll32：它们会把 URL 里的 `&` 当成命令分隔符，邀请参数被截断。
    // 直接把 URL 作为参数交给 Obsidian 进程，由它自己转发给已运行的实例。
    let _ = std::process::Command::new(exe)
        .arg(url)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

fn launch_obsidian(
    exe: PathBuf,
    vault_dir: PathBuf,
    vault_url: String,
    invite: String,
    connected: Arc<std::sync::atomic::AtomicUsize>,
    already_running: bool,
) {
    std::thread::spawn(move || {
        // Obsidian 未运行时，带知识库路径启动：它会登记该 vault 并直接打开，
        // 此时伴侣窗口就是当前窗口，直接发邀请就能送达插件。
        // 已在运行时：先用 open?vault= 让 Obsidian 打开/聚焦伴侣窗口
        //（这个 URL 会被 Obsidian 自己消费，不会转给插件），再发邀请。
        let mut warm_up_sent = false;
        if !already_running {
            let _ = std::process::Command::new(&exe).arg(&vault_dir).spawn();
            std::thread::sleep(std::time::Duration::from_secs(6));
        }
        for _ in 0..12 {
            if connected.load(Ordering::SeqCst) > 0 {
                return;
            }
            if already_running && !warm_up_sent {
                open_url(&exe, &vault_url);
                std::thread::sleep(std::time::Duration::from_secs(6));
                warm_up_sent = true;
            }
            open_url(&exe, &invite);
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}

// ─── 管道服务端 ──────────────────────────────────────────────────────

struct ConnCtx {
    token: Vec<u8>,
    challenge: Vec<u8>,
    vault: Arc<VaultState>,
    connected: Arc<std::sync::atomic::AtomicUsize>,
    /// asset resourceId → 题库内的条目路径
    assets: Mutex<HashMap<String, String>>,
}

async fn run_server(endpoint: String, ctx: Arc<ConnCtx>, stop: Arc<AtomicBool>) {
    use tokio::net::windows::named_pipe::ServerOptions;
    let mut first = true;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        let server = match ServerOptions::new()
            .first_pipe_instance(first)
            .max_instances(4)
            .create(&endpoint)
        {
            Ok(s) => s,
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                continue;
            }
        };
        first = false;

        let mut wait = Box::pin(server.connect());
        let accepted = loop {
            tokio::select! {
                r = &mut wait => break r.is_ok(),
                _ = tokio::time::sleep(std::time::Duration::from_millis(200)) => {
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                }
            }
        };
        drop(wait);
        if !accepted {
            continue;
        }
        let task_ctx = ctx.clone();
        let task_stop = stop.clone();
        tokio::spawn(async move {
            let _ = serve_connection(server, task_ctx, task_stop).await;
        });
    }
}

async fn serve_connection(
    mut pipe: tokio::net::windows::named_pipe::NamedPipeServer,
    ctx: Arc<ConnCtx>,
    stop: Arc<AtomicBool>,
) -> std::io::Result<()> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    let mut hello_done = false;
    loop {
        let mut len_buf = [0u8; 4];
        let read = tokio::select! {
            r = pipe.read_exact(&mut len_buf) => r,
            _ = tokio::time::sleep(std::time::Duration::from_millis(300)) => {
                if stop.load(Ordering::SeqCst) {
                    if hello_done {
                        ctx.connected.fetch_sub(1, Ordering::SeqCst);
                    }
                    return Ok(());
                }
                continue;
            }
        };
        match read {
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                if hello_done {
                    ctx.connected.fetch_sub(1, Ordering::SeqCst);
                }
                return Ok(());
            }
            Err(e) => {
                if hello_done {
                    ctx.connected.fetch_sub(1, Ordering::SeqCst);
                }
                return Err(e);
            }
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        if len == 0 || len > MAX_FRAME_BYTES {
            return Ok(());
        }
        let mut body = vec![0u8; len];
        pipe.read_exact(&mut body).await?;

        let request: Value = match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(_) => return Ok(()),
        };
        if request["protocolVersion"].as_i64() != Some(PROTOCOL_VERSION) {
            return Ok(());
        }
        let request_id = request["requestId"].as_str().unwrap_or("").to_string();
        let method = request["method"].as_str().unwrap_or("").to_string();
        let params = request.get("params").cloned().unwrap_or(Value::Null);

        let outcome = if method == "session.hello" {
            handle_hello(&ctx, &params).map(|result| {
                hello_done = true;
                ctx.connected.fetch_add(1, Ordering::SeqCst);
                result
            })
        } else if !hello_done {
            Err(error_pair("尚未完成伴侣握手。", None))
        } else {
            match method.as_str() {
                "tree.list" => handle_tree_list(&ctx, &params),
                "content.get" => handle_content_get(&ctx, &params),
                "asset.read" => handle_asset_read(&ctx, &params),
                other => Err(error_pair(
                    &format!("不支持的伴侣请求：{other}"),
                    Some("请更新资讯库伴侣插件后重试。".to_string()),
                )),
            }
        };

        let response = match outcome {
            Ok(result) => json!({
                "protocolVersion": PROTOCOL_VERSION,
                "requestId": request_id,
                "ok": true,
                "result": result,
            }),
            Err((message, action)) => json!({
                "protocolVersion": PROTOCOL_VERSION,
                "requestId": request_id,
                "ok": false,
                "error": {"message": message, "action": action},
            }),
        };
        let bytes = serde_json::to_vec(&response).unwrap_or_default();
        let mut frame = Vec::with_capacity(4 + bytes.len());
        frame.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        frame.extend_from_slice(&bytes);
        pipe.write_all(&frame).await?;
    }
}

type Outcome = Result<Value, (String, Option<String>)>;

fn error_pair(message: &str, action: Option<String>) -> (String, Option<String>) {
    (message.to_string(), action)
}

// ─── 握手 ────────────────────────────────────────────────────────────

fn handle_hello(ctx: &ConnCtx, params: &Value) -> Outcome {
    let client_nonce = params["clientNonce"].as_str().unwrap_or("");
    let challenge_response = params["challengeResponse"].as_str().unwrap_or("");
    if client_nonce.len() != 48 || !is_hex(client_nonce) {
        return Err(error_pair(
            "伴侣请求格式无效，请从考公工作台重新打开。",
            None,
        ));
    }
    if challenge_response.len() != 64 || !is_hex(challenge_response) {
        return Err(error_pair(
            "伴侣邀请格式无效，请从考公工作台重新打开。",
            None,
        ));
    }

    let mut message = Vec::with_capacity(34 + 8 + client_nonce.len());
    message.extend_from_slice(HANDSHAKE_CONTEXT.as_bytes());
    message.push(0);
    message.extend_from_slice(&ctx.challenge);
    message.extend_from_slice(&(client_nonce.len() as u64).to_le_bytes());
    message.extend_from_slice(client_nonce.as_bytes());
    let expected = hex(&hmac_sha256(&ctx.token, &message));
    if !constant_time_eq(&expected, &challenge_response.to_lowercase()) {
        return Err(error_pair(
            "伴侣邀请校验失败，请从考公工作台重新打开。",
            None,
        ));
    }

    let (name, count) = ctx
        .vault
        .index()
        .map(|i| (i.content_version.clone(), i.questions.len()))
        .unwrap_or_default();
    Ok(json!({
        "serverVersion": APP_VERSION,
        "vaultVersion": name,
        "questionCount": count,
    }))
}

fn hmac_sha256(key: &[u8], message: &[u8]) -> [u8; 32] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        let digest = Sha256::digest(key);
        block[..32].copy_from_slice(&digest);
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for i in 0..64 {
        ipad[i] = block[i] ^ 0x36;
        opad[i] = block[i] ^ 0x5c;
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner);
    let mut out = [0u8; 32];
    out.copy_from_slice(&outer.finalize());
    out
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.as_bytes().iter().zip(b.as_bytes()) {
        diff |= *x ^ *y;
    }
    diff == 0
}

fn is_hex(value: &str) -> bool {
    value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn random_bytes(len: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(len + 32);
    while out.len() < len {
        let mut seed = Vec::with_capacity(32);
        seed.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
        seed.extend_from_slice(uuid::Uuid::new_v4().as_bytes());
        out.extend_from_slice(&Sha256::digest(&seed));
    }
    out.truncate(len);
    out
}

// ─── 目录树 ──────────────────────────────────────────────────────────

fn require_index(ctx: &ConnCtx) -> Result<Arc<VaultIndex>, (String, Option<String>)> {
    ctx.vault.index().ok_or_else(|| {
        error_pair(
            "考公知识库尚未就绪，请先在工作台打开真题库。",
            Some("在工作台完成知识库索引后再试。".to_string()),
        )
    })
}

fn node_json(
    resource_id: String,
    node_type: &str,
    title: String,
    has_children: bool,
    question_count: Option<usize>,
) -> Value {
    let mut node = json!({
        "resourceId": resource_id,
        "nodeType": node_type,
        "title": title,
        "hasChildren": has_children,
    });
    if let Some(count) = question_count {
        node["questionCount"] = json!(count);
    }
    node
}

fn display_question_type(raw: &str) -> String {
    if raw.is_empty() || raw == "null" {
        "未分类".to_string()
    } else {
        raw.to_string()
    }
}

fn tree_children(idx: &VaultIndex, parent: &str) -> Vec<Value> {
    if parent.is_empty() {
        return region_nodes(idx);
    }
    if let Some(region) = parent.strip_prefix("region:") {
        return year_nodes(idx, region);
    }
    if let Some(rest) = parent.strip_prefix("year:") {
        if let Some((region, year)) = rest.rsplit_once(':') {
            if let Ok(year) = year.parse::<i64>() {
                return paper_nodes(idx, region, year);
            }
        }
        return Vec::new();
    }
    if let Some(paper_id) = parent.strip_prefix("paper:") {
        return type_nodes(idx, paper_id);
    }
    if let Some(rest) = parent.strip_prefix("ptype:") {
        if let Some((paper_id, qtype)) = rest.rsplit_once(':') {
            return question_nodes(idx, Some(paper_id), qtype, None, None);
        }
        return Vec::new();
    }
    if let Some(rest) = parent.strip_prefix("loose:") {
        if let Some((region, year)) = rest.rsplit_once(':') {
            if let Ok(year) = year.parse::<i64>() {
                return question_nodes(idx, None, "", Some(region), Some(year));
            }
        }
    }
    Vec::new()
}

fn region_nodes(idx: &VaultIndex) -> Vec<Value> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for q in &idx.questions {
        *counts.entry(q.region.as_str()).or_insert(0) += 1;
    }
    let mut rows: Vec<(&str, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    rows.into_iter()
        .map(|(region, count)| {
            node_json(
                format!("region:{region}"),
                "region",
                region.to_string(),
                true,
                Some(count),
            )
        })
        .collect()
}

fn year_nodes(idx: &VaultIndex, region: &str) -> Vec<Value> {
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for q in &idx.questions {
        if q.region == region {
            *counts.entry(q.year).or_insert(0) += 1;
        }
    }
    let mut years: Vec<(i64, usize)> = counts.into_iter().collect();
    years.sort_by(|a, b| b.0.cmp(&a.0));
    years
        .into_iter()
        .map(|(year, count)| {
            node_json(
                format!("year:{region}:{year}"),
                "year",
                format!("{year} 年"),
                true,
                Some(count),
            )
        })
        .collect()
}

fn paper_nodes(idx: &VaultIndex, region: &str, year: i64) -> Vec<Value> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for q in &idx.questions {
        if q.region == region && q.year == year {
            *counts.entry(q.paper_id.as_str()).or_insert(0) += 1;
        }
    }

    let mut papers: Vec<&crate::vault_index::PaperRecord> = idx
        .papers
        .iter()
        .filter(|p| p.region == region && p.year == year)
        .collect();
    papers.sort_by(|a, b| a.paper_type.cmp(&b.paper_type).then_with(|| a.title.cmp(&b.title)));

    let mut items: Vec<Value> = papers
        .into_iter()
        .map(|p| {
            let count = *counts.get(p.paper_id.as_str()).unwrap_or(&0);
            node_json(
                format!("paper:{}", p.paper_id),
                "paper",
                p.title.clone(),
                count > 0,
                Some(count),
            )
        })
        .collect();

    // 少数题目没有对应试卷记录：给一个兜底节点，避免目录断在这里。
    if !counts.is_empty() && items.iter().all(|i| i["questionCount"].as_u64() == Some(0)) {
        items.push(node_json(
            format!("loose:{region}:{year}"),
            "questionType",
            "未归类题目".to_string(),
            true,
            Some(counts.values().sum()),
        ));
    }
    items
}

fn type_nodes(idx: &VaultIndex, paper_id: &str) -> Vec<Value> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for q in &idx.questions {
        if q.paper_id == paper_id {
            *counts.entry(q.question_type.as_str()).or_insert(0) += 1;
        }
    }
    let mut rows: Vec<(&str, usize)> = counts.into_iter().collect();
    rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    rows.into_iter()
        .map(|(qtype, count)| {
            node_json(
                format!("ptype:{paper_id}:{qtype}"),
                "questionType",
                display_question_type(qtype),
                true,
                Some(count),
            )
        })
        .collect()
}

fn question_nodes(
    idx: &VaultIndex,
    paper_id: Option<&str>,
    qtype: &str,
    region: Option<&str>,
    year: Option<i64>,
) -> Vec<Value> {
    let mut rows: Vec<&QuestionRecord> = idx
        .questions
        .iter()
        .filter(|q| match paper_id {
            Some(p) => q.paper_id == p && q.question_type == qtype,
            None => {
                region.map(|r| q.region == r).unwrap_or(true)
                    && year.map(|y| q.year == y).unwrap_or(true)
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        a.question_no
            .unwrap_or(i64::MAX)
            .cmp(&b.question_no.unwrap_or(i64::MAX))
            .then_with(|| a.title.cmp(&b.title))
    });
    rows.into_iter()
        .map(|q| {
            let title = match q.question_no {
                Some(no) => format!("第 {no} 题 · {}", q.title),
                None => q.title.clone(),
            };
            node_json(
                format!("question:{}", q.question_id),
                "question",
                title,
                false,
                None,
            )
        })
        .collect()
}

fn handle_tree_list(ctx: &ConnCtx, params: &Value) -> Outcome {
    let idx = require_index(ctx)?;
    let parent = params["parentId"].as_str().unwrap_or("").to_string();
    let offset = params["cursor"]
        .as_str()
        .and_then(|c| c.parse::<usize>().ok())
        .unwrap_or(0);
    let page_size = params["pageSize"]
        .as_u64()
        .map(|n| n as usize)
        .unwrap_or(100)
        .clamp(1, 500);

    let items = tree_children(&idx, &parent);
    let page: Vec<Value> = items.iter().skip(offset).take(page_size).cloned().collect();
    let next = offset + page.len();
    let next_cursor = if next < items.len() {
        Value::String(next.to_string())
    } else {
        Value::Null
    };
    Ok(json!({"items": page, "nextCursor": next_cursor}))
}

// ─── 正文 ────────────────────────────────────────────────────────────

fn mime_for(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next().unwrap_or("").to_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        _ => None,
    }
}

fn asset_resource_id(ctx: &ConnCtx, path: &str) -> Option<String> {
    mime_for(path)?;
    let vault = ctx.vault.vault()?;
    if vault.entry(path).is_none() {
        return None;
    }
    let id = format!("asset:{}", hex(&Sha256::digest(path.as_bytes())));
    ctx.assets.lock().unwrap().insert(id.clone(), path.to_string());
    Some(id)
}

fn question_detail(ctx: &ConnCtx, rec: &QuestionRecord) -> Value {
    ctx.vault
        .vault()
        .and_then(|v| v.read_text(&rec.path).ok())
        .map(|text| question_detail_json(&text, rec))
        .unwrap_or_else(|| {
            json!({
                "itemModel": rec.item_model,
                "questionId": rec.question_id,
                "contentHash": rec.content_hash,
                "paperId": rec.paper_id,
                "region": rec.region,
                "year": rec.year,
                "subject": rec.subject,
                "questionType": rec.question_type,
                "difficulty": rec.difficulty,
                "title": rec.title,
                "stem": rec.stem,
                "options": [],
                "correctAnswer": [],
                "explanation": "",
                "knowledgePointIds": rec.knowledge_point_ids,
                "assetRefs": rec.asset_refs,
                "materialIds": rec.material_ids,
                "material": Value::Null,
            })
        })
}

fn material_bodies(ctx: &ConnCtx, idx: &VaultIndex, material_ids: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let Some(vault) = ctx.vault.vault() else {
        return out;
    };
    for id in material_ids {
        let Some(m) = idx.material(id) else { continue };
        if let Ok(text) = vault.read_text(&m.path) {
            let detail = material_detail_json(&text, m);
            if let Some(body) = detail["body"].as_str() {
                if !body.trim().is_empty() {
                    out.push(body.to_string());
                }
            }
        }
    }
    out
}

fn question_markdown(detail: &Value, material_text: &[String]) -> String {
    let mut out = String::new();
    let title = detail["title"].as_str().unwrap_or("题目");
    out.push_str(&format!("# {title}\n\n"));

    let mut meta: Vec<String> = Vec::new();
    if let Some(region) = detail["region"].as_str().filter(|s| !s.is_empty()) {
        meta.push(region.to_string());
    }
    if let Some(year) = detail["year"].as_i64() {
        if year > 0 {
            meta.push(format!("{year} 年"));
        }
    }
    for key in ["subject", "questionType"] {
        if let Some(v) = detail[key].as_str().filter(|s| !s.is_empty()) {
            if v != "null" {
                meta.push(v.to_string());
            }
        }
    }
    if !meta.is_empty() {
        out.push_str(&format!("> {}\n\n", meta.join(" · ")));
    }

    for (index, body) in material_text.iter().enumerate() {
        out.push_str(&format!("## 材料 {}", index + 1));
        out.push_str("\n\n");
        out.push_str(body);
        out.push_str("\n\n");
    }
    if let Some(material) = detail["material"].as_str().filter(|s| !s.trim().is_empty()) {
        out.push_str("## 给定资料\n\n");
        out.push_str(material);
        out.push_str("\n\n");
    }

    if let Some(stem) = detail["stem"].as_str().filter(|s| !s.trim().is_empty()) {
        out.push_str("## 题干\n\n");
        out.push_str(stem);
        out.push_str("\n\n");
    }

    if let Some(options) = detail["options"].as_array() {
        if !options.is_empty() {
            out.push_str("## 选项\n\n");
            for option in options {
                let key = option["key"].as_str().unwrap_or("");
                let text = option["text"].as_str().unwrap_or("");
                if key.is_empty() {
                    out.push_str(&format!("- {text}\n"));
                } else {
                    out.push_str(&format!("- **{key}.** {text}\n"));
                }
            }
            out.push('\n');
        }
    }

    if let Some(answers) = detail["correctAnswer"].as_array() {
        if !answers.is_empty() {
            let keys: Vec<String> = answers
                .iter()
                .filter_map(|a| a.as_str().map(|s| s.to_string()))
                .collect();
            if !keys.is_empty() {
                out.push_str("## 正确答案\n\n");
                out.push_str(&format!("**{}**\n\n", keys.join("、")));
            }
        }
    }

    if let Some(explanation) = detail["explanation"].as_str().filter(|s| !s.trim().is_empty()) {
        out.push_str("## 解析\n\n");
        out.push_str(explanation);
        out.push_str("\n\n");
    }

    if let Some(ids) = detail["knowledgePointIds"].as_array() {
        if !ids.is_empty() {
            out.push_str("## 关联知识点\n\n");
            for id in ids.iter().filter_map(|v| v.as_str()) {
                out.push_str(&format!("- {id}\n"));
            }
        }
    }
    out.trim_end().to_string() + "\n"
}

fn paper_markdown(idx: &VaultIndex, paper: &crate::vault_index::PaperRecord) -> String {
    let mut out = format!("# {}\n\n", paper.title);
    let mut parts: Vec<String> = Vec::new();
    if !paper.region.is_empty() {
        parts.push(paper.region.clone());
    }
    if paper.year > 0 {
        parts.push(format!("{} 年", paper.year));
    }
    if !paper.paper_type.is_empty() {
        parts.push(paper.paper_type.clone());
    }
    if !paper.batch.is_empty() {
        parts.push(paper.batch.clone());
    }
    if !parts.is_empty() {
        out.push_str(&format!("> {}\n\n", parts.join(" · ")));
    }
    out.push_str(&format!("共 {} 题。\n\n## 题目\n\n", paper.question_ids.len()));
    for (index, id) in paper.question_ids.iter().enumerate() {
        let title = idx
            .question(id)
            .map(|q| q.title.clone())
            .unwrap_or_else(|| id.clone());
        out.push_str(&format!("{}. {title}\n", index + 1));
    }
    out
}

fn handle_content_get(ctx: &ConnCtx, params: &Value) -> Outcome {
    let idx = require_index(ctx)?;
    let resource_id = params["resourceId"].as_str().unwrap_or("");

    if let Some(question_id) = resource_id.strip_prefix("question:") {
        let Some(rec) = idx.question(question_id) else {
            return Err(error_pair("题目不存在或已从知识库移除。", None));
        };
        let detail = question_detail(ctx, rec);
        let materials = material_bodies(ctx, &idx, &rec.material_ids);

        let mut attachment_ids: Vec<String> = Vec::new();
        for path in &rec.asset_refs {
            if let Some(id) = asset_resource_id(ctx, path) {
                if !attachment_ids.contains(&id) {
                    attachment_ids.push(id);
                }
            }
        }
        for material_id in &rec.material_ids {
            if let Some(material) = idx.material(material_id) {
                for path in &material.asset_refs {
                    if let Some(id) = asset_resource_id(ctx, path) {
                        if !attachment_ids.contains(&id) {
                            attachment_ids.push(id);
                        }
                    }
                }
            }
        }

        return Ok(json!({
            "resourceId": resource_id,
            "title": rec.title,
            "markdown": question_markdown(&detail, &materials),
            "promptAttachmentResourceIds": attachment_ids,
            "explanationAttachmentResourceIds": [],
            "watermark": {
                "customerLabel": "复刻版用户",
                "deviceSuffix": "REPLICA-001",
            },
        }));
    }

    if let Some(paper_id) = resource_id.strip_prefix("paper:") {
        let Some(paper) = idx.paper(paper_id) else {
            return Err(error_pair("试卷不存在或已从知识库移除。", None));
        };
        return Ok(json!({
            "resourceId": resource_id,
            "title": paper.title,
            "markdown": paper_markdown(&idx, paper),
            "promptAttachmentResourceIds": [],
            "explanationAttachmentResourceIds": [],
            "watermark": {
                "customerLabel": "复刻版用户",
                "deviceSuffix": "REPLICA-001",
            },
        }));
    }

    Err(error_pair("未知的知识库资源。", None))
}

// ─── 附件 ────────────────────────────────────────────────────────────

fn handle_asset_read(ctx: &ConnCtx, params: &Value) -> Outcome {
    use base64::Engine;

    let resource_id = params["resourceId"].as_str().unwrap_or("").to_string();
    let offset = params["offset"].as_u64().unwrap_or(0);
    let length = params["length"]
        .as_u64()
        .unwrap_or(MAX_ASSET_CHUNK_BYTES as u64)
        .clamp(1, MAX_ASSET_CHUNK_BYTES as u64);

    let path = {
        let map = ctx.assets.lock().unwrap();
        map.get(&resource_id).cloned()
    };
    let Some(path) = path else {
        return Err(error_pair("附件不存在或尚未加载。", None));
    };
    let Some(vault) = ctx.vault.vault() else {
        return Err(error_pair("考公知识库尚未就绪。", None));
    };
    let bytes = vault
        .read_entry(&path)
        .map_err(|e| error_pair(&format!("附件读取失败：{e}"), None))?;
    if bytes.len() > MAX_ASSET_BYTES {
        return Err(error_pair("附件超过安全大小限制。", None));
    }
    let mime = mime_for(&path).unwrap_or("image/png");
    let total_size = bytes.len() as u64;
    if offset > total_size {
        return Err(error_pair("附件分块范围无效。", None));
    }
    let end = (offset + length).min(total_size);
    let chunk = &bytes[offset as usize..end as usize];
    Ok(json!({
        "resourceId": resource_id,
        "mimeType": mime,
        "totalSize": total_size,
        "offset": offset,
        "dataBase64": base64::engine::general_purpose::STANDARD.encode(chunk),
        "eof": end >= total_size,
        "sha256": hex(&Sha256::digest(&bytes)),
    }))
}
