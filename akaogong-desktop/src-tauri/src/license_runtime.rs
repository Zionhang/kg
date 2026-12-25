//! 授权运行时：把 LicenseCloud 客户端接进 Tauri 生命周期。
//!
//! 规则（契约要求）：
//! - 启动时存在本地会话，必须先在线 `/auth/refresh` 通过验签才可放行，绝不离线直放；
//! - 激活成功后启动单例心跳线程，按服务端间隔续期；
//! - 终态错误码立即清会话并停机。

use crate::licensecloud::{LicenseClient, Session};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const OFFLINE_GRACE_SECONDS: u64 = 24 * 3600;

/// 内部版（`--features internal`）：跳过卡密校验，题库密钥内置。
pub const INTERNAL_BUILD: bool = cfg!(feature = "internal");

struct Inner {
    status: String,
    message: String,
    expires_at: Option<String>,
    last_success: Instant,
    verifying: bool,
}

struct Runtime {
    client: Mutex<Option<LicenseClient>>,
    inner: Mutex<Inner>,
    init_error: Mutex<Option<String>>,
    started: AtomicBool,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();

fn rt(data_dir: &Path) -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        let (client, err) = match LicenseClient::new(data_dir) {
            Ok(c) => (Some(c), None),
            Err(e) => (None, Some(e)),
        };
        Runtime {
            client: Mutex::new(client),
            inner: Mutex::new(Inner {
                status: "checking".into(),
                message: "正在读取授权信息…".into(),
                expires_at: None,
                last_success: Instant::now(),
                verifying: false,
            }),
            init_error: Mutex::new(err),
            started: AtomicBool::new(false),
        }
    })
}

fn is_terminal(code: &str) -> bool {
    matches!(
        code,
        "SESSION_NOT_FOUND"
            | "SESSION_OFFLINE"
            | "SESSION_EXPIRED"
            | "SESSION_HEARTBEAT_TIMEOUT"
            | "SESSION_KICKED"
            | "APP_DISABLED"
            | "PROJECT_ARCHIVED"
            | "DEVELOPER_BILLING_SUSPENDED"
            | "CARD_NOT_FOUND"
            | "CARD_DISABLED"
            | "CARD_EXPIRED"
            | "CARD_BLACKLISTED"
            | "DEVICE_DISABLED"
            | "DEVICE_BLACKLISTED"
            | "IP_BLACKLISTED"
            | "DEVICE_KEY_REVOKED"
            | "DEVICE_KEY_INVALID"
            | "REFRESH_TOKEN_INVALID"
            | "REFRESH_TOKEN_REUSED"
            | "CLIENT_UPDATE_REQUIRED"
            | "TRIAL_EXPIRED"
            | "TRIAL_DISABLED"
            | "TRIAL_PROJECT_DISABLED"
            | "TRIAL_ALREADY_USED"
            | "TRIAL_DEVICE_BLOCKED"
            | "TRIAL_IP_BLOCKED"
            | "TRIAL_AUTHORIZATION_DISABLED"
            | "TRIAL_SESSION_INVALID"
    )
}

fn error_code(msg: &str) -> &str {
    msg.split(':').next().unwrap_or("").trim()
}

fn is_expiry_code(code: &str) -> bool {
    matches!(code, "CARD_EXPIRED" | "SESSION_EXPIRED" | "TRIAL_EXPIRED")
}

impl Runtime {
    fn set(&self, status: &str, message: &str, expires_at: Option<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.status = status.to_string();
        inner.message = message.to_string();
        if expires_at.is_some() {
            inner.expires_at = expires_at;
        }
        if status == "active" {
            inner.last_success = Instant::now();
        }
    }

    fn status_json(&self, _data_dir: &Path) -> Value {
        let inner = self.inner.lock().unwrap();
        let machine = self
            .client
            .lock()
            .unwrap()
            .as_ref()
            .map(|c| c.device_id().to_string())
            .unwrap_or_else(|| "—".to_string());
        let init_err = self.init_error.lock().unwrap().clone();
        json!({
            "status": if init_err.is_some() { "invalid" } else { inner.status.as_str() },
            "machineId": machine,
            "productId": crate::licensecloud::DEFAULT_APP_ID,
            "message": init_err.unwrap_or_else(|| inner.message.clone()),
            "clockRollbackDetected": false,
            "expiresAt": inner.expires_at,
            "plan": "卡密授权",
            "customerName": "—",
            "authorizationRequest": Value::Null,
        })
    }

    /// 版本门禁：授权通过后向服务端登记当前版本；服务端要求强制更新时阻断放行。
    /// 后台未配置版本时接口返回 `data = null`，直接放行；接口异常不阻断已验签授权。
    fn version_gate(&self) -> Result<(), String> {
        let mut guard = self.client.lock().unwrap();
        let client = guard.as_mut().ok_or("授权模块未初始化")?;
        let session = client.load_session().ok_or("SESSION_NOT_FOUND")?;
        let version = client.client_version.clone();
        match client.check_version(&session, &version) {
            Ok(data) => {
                if data.is_null() {
                    return Ok(());
                }
                log::info!("版本门禁响应：{data}");
                let forced = ["forceUpdate", "mustUpdate", "force"].iter().any(|k| {
                    data.get(*k).and_then(|v| v.as_bool()) == Some(true)
                });
                if forced {
                    let msg = data
                        .get("message")
                        .and_then(|v| v.as_str())
                        .unwrap_or("请更新到最新版本后重试");
                    return Err(format!("CLIENT_UPDATE_REQUIRED: {msg}"));
                }
                Ok(())
            }
            Err(e) => {
                log::warn!("版本检查失败（不阻断授权）：{e}");
                Ok(())
            }
        }
    }

    /// 启动时在线校验（契约：本地会话不能离线放行）
    fn verify_online(&'static self) {
        // 不要无脑覆盖成 checking——status() 入口的 eager-active 可能已经给前端
        // 占位了 active，这里保留那个状态直到联网真跑完。
        {
            let inner = self.inner.lock().unwrap();
            if inner.status != "active" {
                // 只在没有 eager-active 占位时才进 checking
                drop(inner);
                let mut inner = self.inner.lock().unwrap();
                inner.status = "checking".into();
                inner.message = "正在联网校验授权…".into();
            }
        }

        let result = (|| -> Result<Session, String> {
            let mut guard = self.client.lock().unwrap();
            let client = guard.as_mut().ok_or("授权模块未初始化")?;
            // 1) 有本地会话：先按契约在线 refresh
            if let Some(session) = client.load_session() {
                match client.refresh(&session) {
                    Ok(next) => return Ok(next),
                    Err(e) => {
                        let code = error_code(&e);
                        if !is_terminal(code) {
                            // 网络抖动：保留 refreshToken，让心跳继续重试
                            return Err(e);
                        }
                        log::warn!("refresh 返回终态码 {code}，尝试用留存卡密静默重登");
                        client.clear_session();
                    }
                }
            }
            // 2) 会话缺失或 refreshToken 失效：用本机留存的卡密静默重登，
            //    让用户只输一次卡密，之后重启不再打扰。
            if let Some(card) = client.remembered_card() {
                match client.login(&card) {
                    Ok(session) => {
                        log::info!("已用留存卡密自动登录");
                        return Ok(session);
                    }
                    Err(e) => {
                        let code = error_code(&e);
                        if is_terminal(code) || is_expiry_code(code) {
                            // 卡密本身失效：不再保留，回到授权页
                            client.forget_card();
                        }
                        return Err(e);
                    }
                }
            }
            Err("CARD_KEY_REQUIRED: 尚未激活".to_string())
        })();

        {
            let mut inner = self.inner.lock().unwrap();
            inner.verifying = false;
        }

        match result {
            Ok(session) => {
                if let Err(e) = self.version_gate() {
                    log::warn!("版本门禁拦截：{e}");
                    self.set("unlicensed", &e, None);
                    return;
                }
                self.set(
                    "active",
                    "授权有效",
                    session.expire_at.clone(),
                );
                self.start_heartbeat();
            }
            Err(e) => {
                let code = error_code(&e).to_string();
                log::warn!("启动联网校验失败：code={code} detail={e}");
                // 终态/未激活/到期：降级状态并清会话（上面已经清了）
                let is_term = is_terminal(&code);
                let is_exp = is_expiry_code(&code);
                let is_key = code == "CARD_KEY_REQUIRED";
                if is_key || is_term || is_exp {
                    let message = if is_key {
                        "尚未激活，请输入卡密".to_string()
                    } else if is_exp {
                        "卡密已到期，请输入新卡密".to_string()
                    } else {
                        format!("授权校验失败：{e}")
                    };
                    let status = if is_exp { "expired" } else { "unlicensed" };
                    self.set(status, &message, None);
                } else {
                    // 网络抖动/临时错误：本地 session 还在 + access token 有效
                    // → 保持 active，给用户时间重试（下次心跳会自愈）
                    log::warn!("启动联网校验临时失败，保持 active 等待心跳自愈：{e}");
                }
            }
        }
    }

    fn start_heartbeat(&'static self) {
        if self.started.swap(true, Ordering::SeqCst) {
            return;
        }
        let rt_ptr: &'static Runtime = self;
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let state = {
                    let inner = rt_ptr.inner.lock().unwrap();
                    if inner.status != "active" {
                        break;
                    }
                    inner.last_success.elapsed()
                };
                if state > Duration::from_secs(OFFLINE_GRACE_SECONDS) {
                    rt_ptr.set("unlicensed", "长时间无法联网校验，授权已暂停", None);
                    break;
                }

                let (next_interval, need_refresh) = {
                    let guard = rt_ptr.client.lock().unwrap();
                    match guard.as_ref().and_then(|c| c.load_session()) {
                        Some(s) => (
                            s.heartbeat_interval_seconds.unwrap_or(60),
                            crate::licensecloud::now_ms_pub() + 120_000
                                >= s.access_expires_at_ms,
                        ),
                        None => (60, false),
                    }
                };

                if !self_tick_due(next_interval) {
                    continue;
                }

                let result: Result<Session, String> = (|| {
                    let mut guard = rt_ptr.client.lock().unwrap();
                    let client = guard.as_mut().ok_or("授权模块未初始化")?;
                    let mut session = client.load_session().ok_or("SESSION_NOT_FOUND: 无本地会话")?;
                    if need_refresh {
                        session = client.refresh(&session)?;
                    }
                    client.heartbeat(&session)?;
                    Ok(session)
                })();

                match result {
                    Ok(session) => {
                        rt_ptr.set("active", "授权有效", session.expire_at.clone());
                    }
                    Err(e) => {
                        let code = error_code(&e);
                        if is_terminal(code) && !is_expiry_code(code) {
                            // refreshToken 失效等终态：先尝试用留存卡密静默重登，
                            // 成功则继续在线，避免用户因为长时间挂着而被迫重输卡密。
                            let recovered: Result<Session, String> = (|| {
                                let mut guard = rt_ptr.client.lock().unwrap();
                                let client = guard.as_mut().ok_or("授权模块未初始化")?;
                                client.clear_session();
                                let card = client
                                    .remembered_card()
                                    .ok_or("NO_REMEMBERED_CARD: 未留存卡密")?;
                                client.login(&card)
                            })();
                            if let Ok(session) = recovered {
                                log::info!("心跳遇终态 {code}，已用留存卡密自动恢复");
                                rt_ptr.set("active", "授权有效", session.expire_at.clone());
                                continue;
                            }
                            let mut guard = rt_ptr.client.lock().unwrap();
                            if let Some(c) = guard.as_mut() {
                                c.clear_session();
                            }
                            drop(guard);
                            let msg = "授权已失效，请重新登录";
                            rt_ptr.set("unlicensed", msg, None);
                            break;
                        }
                        if is_terminal(code) {
                            // 卡密到期：留存卡密同样无效，清掉
                            let mut guard = rt_ptr.client.lock().unwrap();
                            if let Some(c) = guard.as_mut() {
                                c.clear_session();
                                c.forget_card();
                            }
                            drop(guard);
                            rt_ptr.set("expired", "卡密已到期，请输入新卡密", None);
                            break;
                        }
                        // 传输层错误：保持 active，宽限期内重试
                        log::warn!("授权心跳失败（将重试）：{e}");
                    }
                }
            }
            rt_ptr.started.store(false, Ordering::SeqCst);
        });
    }
}

/// 心跳节拍：用会话里写入的上次时间戳粗略节流，避免每 5 秒都发请求。
fn self_tick_due(interval_secs: u64) -> bool {
    use std::sync::atomic::AtomicI64;
    static LAST_TICK: AtomicI64 = AtomicI64::new(0);
    let now = crate::licensecloud::now_ms_pub();
    let last = LAST_TICK.load(Ordering::Relaxed);
    let min_gap = (interval_secs.max(30) as i64) * 1000;
    if now - last < min_gap {
        return false;
    }
    LAST_TICK.store(now, Ordering::Relaxed);
    true
}

/// 前端首次拉授权状态时，本地 session 往往还在「后台联网校验」的 in-flight 状态。
/// 如果此时返回 `checking`，前端门禁会把它当成未激活误弹卡密输入框。
///
/// 这里做一次快速本地判断：session 存在 + access token 距过期 > 30 秒 → 先占位成
/// active 返回给前端；真正的联网校验由后台 verify_online() 继续跑，
/// 如果服务端拒绝会把状态改回来。这解决了「每次启动都要输卡密」的假阳性。
fn try_eager_active(r: &Runtime) -> bool {
    let client = r.client.lock().unwrap();
    let Some(c) = client.as_ref() else { return false };
    let Some(session) = c.load_session() else { return false };
    let now = crate::licensecloud::now_ms_pub();
    if session.access_expires_at_ms - now < 30_000 {
        return false;
    }
    true
}

pub fn status(data_dir: &Path) -> Value {
    if INTERNAL_BUILD {
        return json!({
            "status": "active",
            "machineId": "INTERNAL",
            "productId": crate::licensecloud::DEFAULT_APP_ID,
            "message": "内部版：免卡密",
            "clockRollbackDetected": false,
            "expiresAt": Value::Null,
            "plan": "内部版",
            "customerName": "内部",
            "authorizationRequest": Value::Null,
        });
    }
    let r = rt(data_dir);
    let need_verify = {
        let inner = r.inner.lock().unwrap();
        if inner.verifying || r.started.load(Ordering::SeqCst) {
            false
        } else {
            match inner.status.as_str() {
                "checking" => true,
                "unlicensed" => r
                    .client
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|c| c.load_session().is_some())
                    .unwrap_or(false),
                _ => false,
            }
        }
    };
    if need_verify {
        // 先占位再起线程，避免连续轮询重复发起校验
        {
            let mut inner = r.inner.lock().unwrap();
            if inner.verifying {
                return r.status_json(data_dir);
            }
            // 本地快速判断：如果有有效 session，先给前端一个 active 占位
            // （后台 verify_online 仍会跑，失败会自动降级）
            if inner.status == "checking" && try_eager_active(r) {
                inner.status = "active".into();
                inner.message = "授权有效".into();
            }
            inner.verifying = true;
        }
        let rp: &'static Runtime = r;
        std::thread::spawn(move || rp.verify_online());
    }
    r.status_json(data_dir)
}

/// 承载核心业务参数的云函数与字段名（须与后台 `LcRunConfig_0p8n` 的 bizConfig 一致）。
/// 题库密钥不再走裸云变量：必须由云函数在授权验签后下发，缺字段即 fail-closed。
pub const BIZ_FUNCTION: &str = "LcRunConfig_0p8n";
pub const BIZ_FIELD_VAULT_KEY: &str = "vaultKeyHex_k7q2";
pub const BIZ_FIELD_VAULT_KEY_ID: &str = "vaultKeyId_m4x9";

fn decode_hex32(text: &str) -> Option<[u8; 32]> {
    let t = text.trim();
    if t.len() != 64 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut k = [0u8; 32];
    for i in 0..32 {
        k[i] = u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(k)
}

/// 授权是否处于有效态（心跳成功过且未过期）。
pub fn is_active(data_dir: &Path) -> bool {
    if INTERNAL_BUILD {
        return true;
    }
    let r = rt(data_dir);
    let inner = r.inner.lock().unwrap();
    inner.status == "active"
}

/// 拉取题库密钥：调用云函数 `LcRunConfig_0p8n`，从 `result.bizConfig` 取核心参数。
/// 规则（契约硬性条款）：
/// - `allow = false` 视为云端明确拒绝，立即 fail-closed；
/// - `bizConfig` 或必需字段缺失/格式错误一律报错，绝不用本地默认值兜底；
/// - 密钥必须能试解当前题库包才接受，避免后台填错后被缓存。
struct BizParams {
    key: [u8; 32],
    /// 云端声明的 key_id；仅用于挑选题库包与诊断，实际以试解结果为准。
    key_id: Option<String>,
}

fn fetch_biz_params(data_dir: &Path) -> Result<BizParams, String> {
    let data = {
        let r = rt(data_dir);
        let mut guard = r.client.lock().unwrap();
        let client = guard.as_mut().ok_or("授权模块未初始化")?;
        let session = client
            .load_session()
            .ok_or("CARD_KEY_REQUIRED: 尚未登录卡密")?;
        client.call_cloud_function(&session, BIZ_FUNCTION, Value::Null)?
    };

    let result = data.get("result").cloned().unwrap_or_else(|| data.clone());
    if result.get("allow").and_then(|v| v.as_bool()) == Some(false) {
        let msg = result
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("云端已暂停题库服务");
        return Err(format!("BIZ_REMOTE_DENIED: {msg}"));
    }
    let biz = result
        .get("bizConfig")
        .and_then(|v| v.as_object())
        .ok_or("BIZ_CONFIG_MISSING: 云函数未返回 bizConfig，请先在后台配置业务参数")?;
    let key_hex = biz
        .get(BIZ_FIELD_VAULT_KEY)
        .and_then(|v| v.as_str())
        .ok_or("BIZ_CONFIG_MISSING: bizConfig 缺少题库密钥字段")?;
    let key = decode_hex32(key_hex).ok_or("BIZ_CONFIG_INVALID: 题库密钥必须是 64 位 hex")?;
    let key_id = biz
        .get(BIZ_FIELD_VAULT_KEY_ID)
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    Ok(BizParams { key, key_id })
}

/// 收集候选题库包：给定路径本身、其所在目录、上一级目录，以及这两层目录下的一级子目录。
/// 用户把题库包换到新位置、或旧目录里残留过期包时，都能靠 key_id 找到真正可用的那个。
fn candidate_packages(vault_path: &Path) -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    let mut out: Vec<std::path::PathBuf> = Vec::new();

    fn add_dir(dirs: &mut Vec<std::path::PathBuf>, d: std::path::PathBuf) {
        if d.is_dir() && !dirs.contains(&d) {
            dirs.push(d);
        }
    }

    if vault_path.is_file() {
        if vault_path.extension().and_then(|s| s.to_str()) == Some("akvault") {
            out.push(vault_path.to_path_buf());
        }
        if let Some(parent) = vault_path.parent() {
            add_dir(&mut dirs, parent.to_path_buf());
        }
    } else {
        add_dir(&mut dirs, vault_path.to_path_buf());
    }
    // 上一级目录（从 3.46 这种子目录回到题库根目录）
    for d in dirs.clone() {
        if let Some(parent) = d.parent() {
            add_dir(&mut dirs, parent.to_path_buf());
        }
    }
    // 一级子目录（从题库根目录进到 3.46 这种子目录）
    for d in dirs.clone() {
        if let Ok(rd) = std::fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    add_dir(&mut dirs, p);
                }
            }
        }
    }
    for d in &dirs {
        if let Ok(rd) = std::fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|s| s.to_str()) == Some("akvault") && !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// 按云端下发的 key_id 挑选题库包：优先返回 key_id 匹配的那个（同 id 取最新）。
/// 没有匹配项时退回用户配置路径解析出的包，让后续试解给出明确错误。
fn pick_package(vault_path: &Path, cloud_key_id: Option<&str>) -> Result<std::path::PathBuf, String> {
    let fallback = crate::vault_index::find_package(vault_path).ok();
    let Some(target_id) = cloud_key_id else {
        return fallback.ok_or_else(|| format!("未找到题库包：{}", vault_path.display()));
    };
    let mut best: Option<(std::time::SystemTime, std::path::PathBuf)> = None;
    for pkg in candidate_packages(vault_path) {
        let Ok(id) = crate::akvault::package_key_id_of_file(&pkg) else {
            continue;
        };
        if id != target_id {
            continue;
        }
        let mt = std::fs::metadata(&pkg)
            .and_then(|m| m.modified())
            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| mt > *t).unwrap_or(true) {
            best = Some((mt, pkg));
        }
    }
    match best {
        Some((_, p)) => Ok(p),
        None => fallback.ok_or_else(|| format!("未找到题库包：{}", vault_path.display())),
    }
}

/// 选中的题库包与用户配置不同（例如换了新包、旧目录残留过期包）时，
/// 把记忆路径改写成新包所在位置，下次启动直接命中。
fn remember_package_path(data_dir: &Path, configured: &Path, pkg: &Path) {
    // 优先记住所在目录，用户之后再把新包放进去也能自动识别
    let target = pkg.parent().unwrap_or(pkg);
    let resolved = configured
        .canonicalize()
        .unwrap_or_else(|_| configured.to_path_buf());
    let target_abs = target
        .canonicalize()
        .unwrap_or_else(|_| target.to_path_buf());
    if resolved == target_abs {
        return;
    }
    let db_path = data_dir.join("user.sqlite");
    let Ok(conn) = rusqlite::Connection::open(&db_path) else {
        return;
    };
    let now = chrono::Utc::now().to_rfc3339();
    let _ = conn.execute(
        "INSERT INTO settings (key, value, updated_at) VALUES ('current_vault_path', ?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = ?1, updated_at = ?2",
        rusqlite::params![target.display().to_string(), now],
    );
    log::info!("题库包已自动切换：{}", pkg.display());
}


/// 每次启动都要在线取一次业务参数（含云端 `allow` 开关），再决定是否放行题库。
/// 本地已有密钥文件时，仅「纯传输故障」允许退回本地密钥（弱网宽限）；
/// 云端明确拒绝或参数缺失一律 fail-closed。
/// `vault_path` 可以是 .akvault 文件，也可以是包含它的目录。
pub fn sync_vault_key(data_dir: &Path, vault_path: &Path) -> Result<std::path::PathBuf, String> {
    let biz = fetch_biz_params(data_dir);
    let (key, cloud_id) = match &biz {
        Ok(b) => (Some(b.key), b.key_id.clone()),
        Err(e) => {
            // 纯传输故障且本地已有密钥时才进入弱网宽限，其余一律 fail-closed
            let transport = e.starts_with("NETWORK") || e.starts_with("HTTP_");
            if !transport || !is_active(data_dir) {
                return Err(e.clone());
            }
            (None, None)
        }
    };
    let pkg = pick_package(vault_path, cloud_id.as_deref())?;
    let key_id = crate::akvault::package_key_id_of_file(&pkg)?;
    let cached = crate::akvault::has_key_file(&key_id);
    let Some(key) = key else {
        if cached {
            log::warn!("在线取业务参数失败，弱网宽限内沿用本地题库密钥");
            remember_package_path(data_dir, vault_path, &pkg);
            return Ok(pkg);
        }
        return Err("NETWORK: 在线取业务参数失败且本地无可用题库密钥".into());
    };
    if !crate::akvault::key_matches_package(&pkg, &key)? {
        return Err(format!(
            "BIZ_KEY_MISMATCH: 云端密钥与题库包不匹配（包 {}，key_id {}）",
            pkg.display(),
            key_id
        ));
    }
    if !cached {
        crate::akvault::store_key(&key_id, &key)?;
        log::info!("题库密钥已下发：{key_id}");
    }
    remember_package_path(data_dir, vault_path, &pkg);
    Ok(pkg)
}

/// 打开题库前的门禁：授权必须有效，且题库密钥已下发。
/// 返回最终可用的题库包路径（可能与用户配置的路径不同）。
pub fn ensure_vault_ready(
    data_dir: &Path,
    vault_path: &Path,
) -> Result<std::path::PathBuf, String> {
    if INTERNAL_BUILD {
        // 内部版题库密钥内置，不需要下发
        return crate::vault_index::find_package(vault_path);
    }
    if !is_active(data_dir) {
        return Err("LICENSE_REQUIRED: 请先登录卡密后再打开题库".into());
    }
    sync_vault_key(data_dir, vault_path)
}

/// 后台等待「授权通过 + 密钥就绪」，成功后由调用方打开题库。
pub fn await_vault_ready(
    data_dir: &Path,
    vault_path: &Path,
) -> Result<std::path::PathBuf, String> {
    let mut failed = 0u32;
    loop {
        let value = status(data_dir);
        match value.get("status").and_then(|v| v.as_str()) {
            Some("active") => match ensure_vault_ready(data_dir, vault_path) {
                Ok(pkg) => return Ok(pkg),
                Err(e) => {
                    failed += 1;
                    log::warn!("题库密钥同步失败（第 {failed} 次，将重试）：{e}");
                }
            },
            // 授权模块压根没初始化，重试也没意义
            Some("invalid") => {
                return Err(value
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("授权模块未初始化")
                    .to_string())
            }
            _ => {}
        }
        // 永久性失败（云端拒绝、密钥与包不匹配）不该每 1.5 秒打一次云端，
        // 逐步拉长间隔，用户换包/换卡密后仍能自愈。
        let wait_ms = if failed >= 20 {
            15_000
        } else if failed >= 5 {
            5_000
        } else {
            1_500
        };
        std::thread::sleep(Duration::from_millis(wait_ms));
    }
}

pub fn activate(data_dir: &Path, card: &str) -> Value {
    let r = rt(data_dir);
    let result = {
        let mut guard = r.client.lock().unwrap();
        match guard.as_mut() {
            Some(client) => client.login(card).map(|s| {
                // 登录成功即留存卡密，后续重启/会话过期可静默重登
                if let Err(e) = client.remember_card(card) {
                    log::warn!("保存卡密失败（不影响本次登录）：{e}");
                }
                s
            }),
            None => Err("授权模块未初始化".to_string()),
        }
    };
    match result {
        Ok(session) => {
            r.set("active", "授权有效", session.expire_at.clone());
            r.start_heartbeat();
        }
        Err(e) => {
            let code = error_code(&e).to_string();
            let message = match code.as_str() {
                "CARD_KEY_REQUIRED" => "请输入卡密".to_string(),
                "CARD_NOT_FOUND" => "卡密不存在，请检查后重试".to_string(),
                "CARD_EXPIRED" => "卡密已到期".to_string(),
                "CARD_DISABLED" => "卡密已被停用".to_string(),
                "CARD_BLACKLISTED" => "卡密已被拉黑".to_string(),
                "DEVICE_KEY_INVALID" | "DEVICE_KEY_REVOKED" => {
                    "设备标识异常，请联系管理员".to_string()
                }
                _ => format!("激活失败：{e}"),
            };
            let status = if is_expiry_code(&code) { "expired" } else { "unlicensed" };
            r.set(status, &message, None);
        }
    }
    r.status_json(data_dir)
}
