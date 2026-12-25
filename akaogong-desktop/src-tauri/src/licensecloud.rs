//! LicenseCloud Client V2.1 协议核心（纯 HTTP/JSON，无官方 DLL）
//!
//! 本模块实现契约 v2.1.0 的密码学与验签部分：
//! - Canonical JSON（递归键排序、无多余空白）
//! - P-256 / ES256 签名与验签，固定 64 字节 IEEE-P1363（禁止 ASN.1 DER）
//! - `LC-DEVICE-PROOF-V2` 11 行设备证明
//! - `LC-JWKS-ROOT-V1` 根信任链
//! - `LC-SERVER-RESPONSE-V2.1` 10 行响应验签
//!
//! 所有算法以官方 5 组测试向量为基准（见 `tests/fixtures/lc_v21_vectors.json`）。

use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use serde_json::Value;
use sha2::{Digest, Sha256};

pub const CONTRACT_VERSION: &str = "2.1.0";
pub const DEVICE_PROOF_PREFIX: &str = "LC-DEVICE-PROOF-V2";
pub const SERVER_RESPONSE_PREFIX: &str = "LC-SERVER-RESPONSE-V2.1";
pub const JWKS_ROOT_PROOF_PREFIX: &str = "LC-JWKS-ROOT-V1";
/// 服务端与本地时钟允许的最大偏差（±300 秒）
pub const MAX_CLOCK_SKEW_MS: i64 = 300_000;

/// P-256 公钥 JWK（只保留参与指纹与验签的四个字段）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EcJwk {
    pub kty: String,
    pub crv: String,
    pub x: String,
    pub y: String,
}

impl EcJwk {
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "kty": self.kty,
            "crv": self.crv,
            "x": self.x,
            "y": self.y,
        })
    }

    /// 设备公钥在请求体中需要附带 use/alg，与官方参考实现一致。
    pub fn to_request_json(&self) -> Value {
        serde_json::json!({
            "kty": self.kty,
            "crv": self.crv,
            "x": self.x,
            "y": self.y,
            "use": "sig",
            "alg": "ES256",
        })
    }

    pub fn from_value(v: &Value) -> Result<Self, String> {
        let kty = v.get("kty").and_then(|x| x.as_str()).unwrap_or("");
        let crv = v.get("crv").and_then(|x| x.as_str()).unwrap_or("");
        let x = v.get("x").and_then(|x| x.as_str()).unwrap_or("");
        let y = v.get("y").and_then(|x| x.as_str()).unwrap_or("");
        if kty != "EC" || crv != "P-256" || x.is_empty() || y.is_empty() {
            return Err("DEVICE_KEY_INVALID: 公钥必须为 EC P-256".into());
        }
        if B64.decode(x).map(|b| b.len()).unwrap_or(0) != 32
            || B64.decode(y).map(|b| b.len()).unwrap_or(0) != 32
        {
            return Err("DEVICE_KEY_INVALID: x/y 必须是 32 字节 Base64URL".into());
        }
        Ok(Self {
            kty: kty.to_string(),
            crv: crv.to_string(),
            x: x.to_string(),
            y: y.to_string(),
        })
    }
}

pub fn sha256_hex(value: &str) -> String {
    let mut h = Sha256::new();
    h.update(value.as_bytes());
    hex(&h.finalize())
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// 递归排序对象键（UTF-16 字典序；本项目全部键为 ASCII，按字节序等价），
/// 数组保持顺序，输出无多余空白。与官方参考实现的 `canonicalJson` 等价。
pub fn canonical_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => {
            // 与 JSON.stringify 一致：仅转义引号、反斜杠与控制字符
            out.push_str(&serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into()));
        }
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
            out.push('{');
            for (i, key) in keys.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_else(|_| "\"\"".into()));
                out.push(':');
                if let Some(v) = map.get(*key) {
                    write_canonical(v, out);
                }
            }
            out.push('}');
        }
    }
}

/// JWK 指纹：`hex(sha256(canonicalJson({crv,kty,x,y})))`
pub fn compute_jwk_thumbprint(jwk: &EcJwk) -> String {
    let v = serde_json::json!({
        "crv": jwk.crv,
        "kty": jwk.kty,
        "x": jwk.x,
        "y": jwk.y,
    });
    sha256_hex(&canonical_json(&v))
}

/// 生成 P-256 设备密钥对，返回 (私钥 d 的 32 字节, 公钥 JWK)
pub fn generate_device_key() -> Result<(Vec<u8>, EcJwk), String> {
    let signing_key = p256::ecdsa::SigningKey::random(&mut rand_core::OsRng);
    let public = signing_key.verifying_key().to_encoded_point(false);
    let x = public.x().ok_or("设备密钥生成失败：缺少 x")?;
    let y = public.y().ok_or("设备密钥生成失败：缺少 y")?;
    let d = signing_key.to_bytes();
    Ok((
        d.to_vec(),
        EcJwk {
            kty: "EC".into(),
            crv: "P-256".into(),
            x: B64.encode(x),
            y: B64.encode(y),
        },
    ))
}

/// 用 32 字节私钥对签名原文做 ES256 签名，输出 64 字节 IEEE-P1363 的 Base64URL。
pub fn sign_p1363(private_d: &[u8], signing_input: &str) -> Result<String, String> {
    use p256::ecdsa::signature::Signer;
    let field = p256::FieldBytes::from_slice(private_d);
    let signing_key =
        p256::ecdsa::SigningKey::from_bytes(field).map_err(|_| "设备私钥格式无效".to_string())?;
    let sig: p256::ecdsa::Signature = signing_key.sign(signing_input.as_bytes());
    let bytes = sig.to_bytes();
    if bytes.len() != 64 {
        return Err(format!("签名长度异常: {}", bytes.len()));
    }
    Ok(B64.encode(bytes))
}

/// 校验 ES256 / IEEE-P1363 Base64URL 签名；同时要求 Base64URL 规范编码可往返。
pub fn verify_p1363(jwk: &EcJwk, signing_input: &str, signature_b64: &str) -> bool {
    use p256::ecdsa::signature::Verifier;
    let sig_bytes = match B64.decode(signature_b64) {
        Ok(b) => b,
        Err(_) => return false,
    };
    if sig_bytes.len() != 64 || B64.encode(&sig_bytes) != signature_b64 {
        return false;
    }
    let (x, y) = match (B64.decode(&jwk.x), B64.decode(&jwk.y)) {
        (Ok(x), Ok(y)) => (x, y),
        _ => return false,
    };
    let point = p256::EncodedPoint::from_affine_coordinates(
        p256::FieldBytes::from_slice(&x),
        p256::FieldBytes::from_slice(&y),
        false,
    );
    let verifying_key = match p256::ecdsa::VerifyingKey::from_encoded_point(&point) {
        Ok(k) => k,
        Err(_) => return false,
    };
    let sig = match p256::ecdsa::Signature::from_slice(&sig_bytes) {
        Ok(s) => s,
        Err(_) => return false,
    };
    verifying_key.verify(signing_input.as_bytes(), &sig).is_ok()
}

pub struct DeviceProofParams<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub projected_body: &'a Value,
    pub app_id: &'a str,
    pub challenge_id: Option<&'a str>,
    pub server_nonce: Option<&'a str>,
    pub timestamp: i64,
    pub nonce: &'a str,
    pub key_thumbprint: &'a str,
    /// ACCESS_PROOF 时为 accessToken，REFRESH_PROOF 时为 refreshToken；CHALLENGE_PROOF 为空
    pub slot11_token: Option<&'a str>,
}

/// `LC-DEVICE-PROOF-V2` 11 行签名原文
pub fn build_device_proof_signing_input(p: &DeviceProofParams<'_>) -> String {
    [
        DEVICE_PROOF_PREFIX.to_string(),
        p.method.to_uppercase(),
        p.path.to_string(),
        sha256_hex(&canonical_json(p.projected_body)),
        p.app_id.trim().to_string(),
        p.challenge_id.unwrap_or("").to_string(),
        p.server_nonce.unwrap_or("").to_string(),
        p.timestamp.to_string(),
        p.nonce.to_string(),
        p.key_thumbprint.to_string(),
        p.slot11_token.map(sha256_hex).unwrap_or_default(),
    ]
    .join("\n")
}

/// `LC-JWKS-ROOT-V1` 5 行签名原文。keys 需保持服务端原始顺序序列化。
pub fn build_jwks_root_signing_input(
    api_base_url: &str,
    issued_at: i64,
    expires_at: i64,
    keys_json: &str,
) -> String {
    [
        JWKS_ROOT_PROOF_PREFIX.to_string(),
        api_base_url.trim().trim_end_matches('/').to_string(),
        issued_at.to_string(),
        expires_at.to_string(),
        sha256_hex(keys_json),
    ]
    .join("\n")
}

#[allow(clippy::too_many_arguments)]
pub fn build_response_signing_input(
    key_id: &str,
    http_status: i64,
    request_id: &str,
    success: bool,
    code: &str,
    message_hash: &str,
    timestamp: i64,
    nonce: &str,
    body_hash: &str,
) -> String {
    [
        SERVER_RESPONSE_PREFIX.to_string(),
        key_id.to_string(),
        http_status.to_string(),
        request_id.to_string(),
        if success { "true" } else { "false" }.to_string(),
        code.to_string(),
        message_hash.to_string(),
        timestamp.to_string(),
        nonce.to_string(),
        body_hash.to_string(),
    ]
    .join("\n")
}

fn get_i64(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(|x| x.as_i64())
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

/// 校验 JWKS 根信任证明（`LC-JWKS-ROOT-V1`）。
pub fn verify_jwks_root_proof(
    jwks: &Value,
    api_base_url: &str,
    root_jwk: &EcJwk,
    now_ms: i64,
) -> Result<(), String> {
    let keys = jwks
        .get("keys")
        .and_then(|k| k.as_array())
        .ok_or("JWKS_ROOT_PROOF_MISSING: 缺少 keys")?;
    if keys.is_empty() {
        return Err("JWKS_ROOT_PROOF_MISSING: keys 为空".into());
    }
    let proof = jwks
        .get("rootProof")
        .ok_or("JWKS_ROOT_PROOF_MISSING: 缺少 rootProof")?;
    if get_str(proof, "version") != Some(JWKS_ROOT_PROOF_PREFIX) {
        return Err("JWKS_ROOT_PROOF_INVALID: rootProof.version 不匹配".into());
    }
    let issued_at = get_i64(proof, "issuedAt").ok_or("JWKS_ROOT_PROOF_INVALID: issuedAt 缺失")?;
    let expires_at = get_i64(proof, "expiresAt").ok_or("JWKS_ROOT_PROOF_INVALID: expiresAt 缺失")?;
    if now_ms < issued_at - MAX_CLOCK_SKEW_MS || now_ms >= expires_at {
        return Err("JWKS_ROOT_PROOF_EXPIRED: rootProof 不在有效窗口内".into());
    }
    let keys_json = serde_json::to_string(keys).map_err(|e| format!("keys 序列化失败: {e}"))?;
    let input = build_jwks_root_signing_input(api_base_url, issued_at, expires_at, &keys_json);
    let sig = get_str(proof, "signature").ok_or("JWKS_ROOT_PROOF_INVALID: 缺少 signature")?;
    if !verify_p1363(root_jwk, &input, sig) {
        return Err("JWKS_ROOT_PROOF_INVALID: 根签名校验失败".into());
    }
    Ok(())
}

/// 校验 `LC-SERVER-RESPONSE-V2.1` 响应信封。keys 为 jwks.keys（按 kid 选钥）。
pub fn verify_signed_response(
    envelope: &Value,
    actual_http_status: i64,
    request_id_header: Option<&str>,
    expected_nonce: &str,
    keys: &[Value],
    now_ms: i64,
) -> Result<(), String> {
    let proof = envelope
        .get("responseProof")
        .ok_or("RESPONSE_PROOF_INVALID: 缺少 responseProof")?;
    if get_str(proof, "version") != Some("V2.1") || get_str(proof, "algorithm") != Some("ES256") {
        return Err("RESPONSE_PROOF_INVALID: 版本或算法不受支持".into());
    }
    let proof_status = get_i64(proof, "httpStatus").ok_or("RESPONSE_PROOF_INVALID: httpStatus 缺失")?;
    if proof_status != actual_http_status {
        return Err("RESPONSE_STATUS_MISMATCH: httpStatus 不一致".into());
    }
    let request_id = get_str(proof, "requestId").unwrap_or("");
    if let Some(header) = request_id_header {
        if request_id != header {
            return Err("RESPONSE_REQUEST_ID_MISMATCH: requestId 与响应头不一致".into());
        }
    }
    let timestamp = get_i64(proof, "timestamp").ok_or("RESPONSE_PROOF_INVALID: timestamp 缺失")?;
    if (now_ms - timestamp).abs() > MAX_CLOCK_SKEW_MS {
        return Err("RESPONSE_TIMESTAMP_SKEW: 响应时间戳超出 ±300 秒".into());
    }
    if get_str(proof, "nonce").unwrap_or("") != expected_nonce {
        return Err("RESPONSE_NONCE_MISMATCH: 响应 nonce 不匹配".into());
    }
    let message = get_str(envelope, "message").unwrap_or("");
    let message_hash = get_str(proof, "messageHash").unwrap_or("");
    if sha256_hex(message) != message_hash {
        return Err("RESPONSE_MESSAGE_HASH_MISMATCH: messageHash 不匹配".into());
    }
    let data = envelope.get("data").cloned().unwrap_or(Value::Null);
    let body_hash = get_str(proof, "bodyHash").unwrap_or("");
    if sha256_hex(&canonical_json(&data)) != body_hash {
        return Err("RESPONSE_BODY_HASH_MISMATCH: bodyHash 不匹配".into());
    }
    let key_id = get_str(proof, "keyId").unwrap_or("");
    let server_key = keys
        .iter()
        .find(|k| k.get("kid").and_then(|v| v.as_str()) == Some(key_id))
        .ok_or_else(|| format!("JWKS_KEY_NOT_FOUND: 未找到 keyId {key_id}"))?;
    let server_jwk = EcJwk::from_value(server_key)?;
    let success = envelope.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
    let code = get_str(envelope, "code").unwrap_or("");
    let input = build_response_signing_input(
        key_id,
        proof_status,
        request_id,
        success,
        code,
        message_hash,
        timestamp,
        get_str(proof, "nonce").unwrap_or(""),
        body_hash,
    );
    let sig = get_str(proof, "signature").ok_or("RESPONSE_PROOF_INVALID: 缺少 signature")?;
    if !verify_p1363(&server_jwk, &input, sig) {
        return Err("RESPONSE_SIGNATURE_INVALID: 响应签名校验失败".into());
    }
    Ok(())
}

// ─── HTTP 客户端（ureq 阻塞式，调用方必须在后台线程执行）────────────────

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// 生产接入参数（与后台项目一致）
pub const DEFAULT_API_BASE: &str = "https://www.yixuntg.fun/api";
pub const DEFAULT_APP_ID: &str = "lc_c92c0e546c738fab3d";
const ROOT_PUBLIC_JWK_X: &str = "nE8_PUSuXY08GOPXfwXLOurkWcZ_ltJ8UZR_UyuvTrg";
const ROOT_PUBLIC_JWK_Y: &str = "sm2wi2AeDkiasoAWPiuBo6x_dY8EKgr_nT92kXcrp90";

fn production_root_jwk() -> EcJwk {
    EcJwk {
        kty: "EC".into(),
        crv: "P-256".into(),
        x: ROOT_PUBLIC_JWK_X.into(),
        y: ROOT_PUBLIC_JWK_Y.into(),
    }
}

/// 客户端版本号：启动时由 Tauri 注入（取 tauri.conf.json 的 version），
/// 供版本门禁与登录前版本预检上报；未注入时退回编译期 crate 版本。
static CLIENT_VERSION: std::sync::OnceLock<String> = std::sync::OnceLock::new();

pub fn set_client_version(version: &str) {
    let v = version.trim();
    if !v.is_empty() {
        let _ = CLIENT_VERSION.set(v.to_string());
    }
}

fn client_version_string() -> String {
    CLIENT_VERSION
        .get()
        .cloned()
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string())
}

/// 抽取 `CODE: message` 形式的错误码
fn error_code_of(message: &str) -> &str {
    message.split(':').next().unwrap_or("").trim()
}

/// 服务端版本数据是否要求强制更新（兼容多种字段命名）
fn forced_update(data: &Value) -> bool {
    ["forceUpdate", "mustUpdate", "force"]
        .iter()
        .any(|k| data.get(*k).and_then(|v| v.as_bool()) == Some(true))
}

fn update_message(data: &Value) -> &str {
    data.get("message")
        .and_then(|v| v.as_str())
        .unwrap_or("请更新到最新版本后重试")
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    #[serde(default)]
    pub auth_type: Option<String>,
    #[serde(default)]
    pub expire_at: Option<String>,
    #[serde(default)]
    pub heartbeat_interval_seconds: Option<u64>,
    #[serde(default)]
    pub access_expires_at_ms: i64,
    #[serde(default)]
    pub remaining_seconds: Option<i64>,
    #[serde(default)]
    pub session_id: Option<String>,
}

enum AuthMode<'a> {
    Challenge,
    Access(&'a str),
    Refresh(&'a str),
}

pub struct LicenseClient {
    pub api_base: String,
    pub app_id: String,
    pub client_version: String,
    dir: PathBuf,
    device_id: String,
    device_d: Vec<u8>,
    device_jwk: EcJwk,
    jwks: Vec<Value>,
    jwks_expires_ms: i64,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 供运行时模块复用的毫秒时间戳
pub fn now_ms_pub() -> i64 {
    now_ms()
}

fn random_b64(len: usize) -> String {
    use rand_core::RngCore;
    let mut buf = vec![0u8; len];
    rand_core::OsRng.fill_bytes(&mut buf);
    B64.encode(buf)
}

/// 读取平台硬件标识，保证复制应用数据到别的电脑也会被识别为新设备。
fn hardware_guid() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\Microsoft\Cryptography",
                "/v",
                "MachineGuid",
            ])
            .creation_flags(0x0800_0000)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let text = String::from_utf8_lossy(&out.stdout);
        return text.split_whitespace().last().map(|s| s.to_string());
    }
    #[cfg(target_os = "macos")]
    {
        // IOPlatformUUID 是 Mac 的硬件唯一标识，随机器固定。
        let out = std::process::Command::new("ioreg")
            .args(["-rd1", "-c", "IOPlatformExpertDevice"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        for line in text.lines() {
            if line.contains("IOPlatformUUID") {
                // 形如：  "IOPlatformUUID" = "XXXXXXXX-XXXX-..."
                return line.split('"').nth(3).map(|s| s.trim().to_string());
            }
        }
        return None;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let id = std::fs::read_to_string("/etc/machine-id")
            .or_else(|_| std::fs::read_to_string("/var/lib/dbus/machine-id"))
            .ok()?;
        let t = id.trim().to_string();
        return if t.is_empty() { None } else { Some(t) };
    }
    #[allow(unreachable_code)]
    None
}

impl LicenseClient {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let dir = data_dir.join("license");
        std::fs::create_dir_all(&dir).map_err(|e| format!("创建授权目录失败: {e}"))?;
        let app_id = DEFAULT_APP_ID.to_string();

        let raw_id = hardware_guid().unwrap_or_else(|| {
            let f = dir.join("device-id.txt");
            if let Ok(s) = std::fs::read_to_string(&f) {
                if !s.trim().is_empty() {
                    return s.trim().to_string();
                }
            }
            let v = uuid::Uuid::new_v4().to_string();
            let _ = std::fs::write(&f, &v);
            v
        });
        let device_id = format!("dev_{}", &sha256_hex(&format!("{app_id}:{raw_id}"))[..32]);

        let (device_d, device_jwk) = load_or_create_device_key(&dir)?;

        Ok(Self {
            api_base: DEFAULT_API_BASE.to_string(),
            app_id,
            client_version: client_version_string(),
            dir,
            device_id,
            device_d,
            device_jwk,
            jwks: Vec::new(),
            jwks_expires_ms: 0,
        })
    }

    pub fn device_id(&self) -> &str {
        &self.device_id
    }
}

/// LicenseCloud 诊断日志（JSON Lines）
/// 路径：`%LOCALAPPDATA%\LicenseCloud\diagnostics\client-v2-diagnostics.jsonl`
///
/// 规则：失败 100% 记录；常规成功按 1/100 采样；常规成功心跳不刷盘；
/// 开启 `LICENSECLOUD_LOGIN_TIMING=1` 时全量记录；单文件上限 256KB，超出滚动到 `.1`。
pub mod diag {
    use serde_json::json;
    use std::io::Write;

    const MAX_BYTES: u64 = 256 * 1024;
    static SUCCESS_SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    fn log_dir() -> Option<std::path::PathBuf> {
        let base = crate::platform::data_local_dir()
            .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(std::path::PathBuf::from))?;
        Some(base.join("LicenseCloud").join("diagnostics"))
    }

    /// 是否开启了分阶段耗时全量记录
    pub fn timing_enabled() -> bool {
        matches!(
            std::env::var("LICENSECLOUD_LOGIN_TIMING").as_deref(),
            Ok("1") | Ok("true") | Ok("TRUE")
        )
    }

    /// 追加一条诊断记录（9 个标准字段）。
    /// `force = true`：失败 / 状态变化 / 显式调试；`false`：常规成功，按 1/100 采样。
    pub fn record(
        stage: &str,
        elapsed_ms: u64,
        request_id: Option<&str>,
        http_status: i64,
        error_code: &str,
        retry_count: u32,
        force: bool,
    ) {
        if !force && !timing_enabled() {
            let seq = SUCCESS_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if seq % 100 != 0 {
                return;
            }
        }
        let Some(dir) = log_dir() else { return };
        let line = json!({
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "stage": stage,
            "elapsedMs": elapsed_ms,
            "requestId": request_id,
            "httpStatus": http_status,
            "errorCode": error_code,
            "retryCount": retry_count,
            "clientVersion": super::client_version_string(),
            "architecture": std::env::consts::ARCH,
        })
        .to_string();
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("client-v2-diagnostics.jsonl");
        let overflow = std::fs::metadata(&path)
            .map(|m| m.len() + line.len() as u64 + 1 > MAX_BYTES)
            .unwrap_or(false);
        if overflow {
            let backup = dir.join("client-v2-diagnostics.jsonl.1");
            let _ = std::fs::remove_file(&backup);
            let _ = std::fs::rename(&path, &backup);
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = writeln!(f, "{line}");
        }
    }
}

/// 解析 `Retry-After`（秒数或 HTTP-date），返回需要等待的毫秒数
fn retry_after_ms(raw: Option<&str>) -> Option<u64> {
    let raw = raw?.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(secs) = raw.parse::<u64>() {
        return Some(secs.saturating_mul(1000));
    }
    let target = chrono::DateTime::parse_from_rfc2822(raw).ok()?;
    let delta = target.with_timezone(&chrono::Utc) - chrono::Utc::now();
    Some(delta.num_milliseconds().max(0) as u64)
}

/// 有界指数退避（基准 400ms，带 ±20% 抖动），仅用于没有 `Retry-After` 的传输故障
fn backoff_ms(attempt: u32) -> u64 {
    use rand_core::RngCore;
    let base = 400u64.saturating_mul(1u64 << attempt.min(5));
    let mut buf = [0u8; 4];
    rand_core::OsRng.fill_bytes(&mut buf);
    let jitter = (u32::from_le_bytes(buf) % 41) as u64; // 0..=40
    base.saturating_mul(80 + jitter) / 100
}

/// 发送 HTTP 请求；对 429 / 5xx / 传输故障做有界重试（最多 3 次），
/// 429 严格尊重 `Retry-After`（秒数或 HTTP-date），结果写入诊断日志。
fn http(
    stage: &str,
    method: &str,
    url: &str,
    bearer: Option<&str>,
    body: Option<&str>,
) -> Result<(i64, Option<String>, String), String> {
    const MAX_RETRIES: u32 = 3;
    // 服务端要求等待超过该时长时不再重试，直接 fail-closed，避免界面长时间卡死
    const MAX_WAIT_MS: u64 = 120_000;
    // 登录/刷新在 5xx 或传输故障下结果不确定，重放可能触发 REFRESH_TOKEN_REUSED 或重复会话
    let ambiguous_safe = !(stage.contains("auth_refresh") || stage.contains("auth_login"));
    let started = std::time::Instant::now();
    let mut attempt = 0u32;
    loop {
        let mut req = ureq::request(method, url).set("Accept", "application/json");
        if let Some(token) = bearer {
            req = req.set("Authorization", &format!("Bearer {token}"));
        }
        let result = match body {
            Some(b) => req.set("Content-Type", "application/json").send_string(b),
            None => req.call(),
        };
        let elapsed = started.elapsed().as_millis() as u64;
        match result {
            Ok(resp) => {
                let status = resp.status() as i64;
                let req_id = resp.header("x-request-id").map(|s| s.to_string());
                let retry_hint = retry_after_ms(resp.header("retry-after"));
                let text = resp.into_string().map_err(|e| format!("读取响应失败: {e}"))?;
                if status == 429 || (500..600).contains(&status) {
                    let wait = retry_hint.unwrap_or_else(|| backoff_ms(attempt));
                    // 429 表示请求未被处理，可安全重试；5xx 对 refresh/login 属于结果不确定，严禁重放
                    if attempt >= MAX_RETRIES || wait > MAX_WAIT_MS || (status != 429 && !ambiguous_safe) {
                        diag::record(stage, elapsed, req_id.as_deref(), status, &format!("HTTP_{status}"), attempt, true);
                        return Ok((status, req_id, text));
                    }
                    log::warn!("{stage} 返回 HTTP {status}，{wait}ms 后重试（第 {} 次）", attempt + 1);
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    attempt += 1;
                    continue;
                }
                // 常规成功：心跳成功不刷盘，其余按采样记录
                if !stage.ends_with("heartbeat") {
                    diag::record(stage, elapsed, req_id.as_deref(), status, "", attempt, false);
                }
                return Ok((status, req_id, text));
            }
            Err(ureq::Error::Status(code, resp)) => {
                let status = code as i64;
                let req_id = resp.header("x-request-id").map(|s| s.to_string());
                let retry_hint = retry_after_ms(resp.header("retry-after"));
                let text = resp.into_string().unwrap_or_default();
                if status == 429 || (500..600).contains(&status) {
                    let wait = retry_hint.unwrap_or_else(|| backoff_ms(attempt));
                    // 429 表示请求未被处理，可安全重试；5xx 对 refresh/login 属于结果不确定，严禁重放
                    if attempt >= MAX_RETRIES || wait > MAX_WAIT_MS || (status != 429 && !ambiguous_safe) {
                        diag::record(stage, elapsed, req_id.as_deref(), status, &format!("HTTP_{status}"), attempt, true);
                        return Ok((status, req_id, text));
                    }
                    log::warn!("{stage} 返回 HTTP {status}，{wait}ms 后重试（第 {} 次）", attempt + 1);
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                    attempt += 1;
                    continue;
                }
                diag::record(stage, elapsed, req_id.as_deref(), status, &format!("HTTP_{status}"), attempt, true);
                return Ok((status, req_id, text));
            }
            Err(ureq::Error::Transport(t)) => {
                let msg = format!("NETWORK: {t}");
                if attempt >= MAX_RETRIES || !ambiguous_safe {
                    diag::record(stage, elapsed, None, 0, &msg, attempt, true);
                    return Err(msg);
                }
                let wait = backoff_ms(attempt);
                log::warn!("{stage} 网络失败，{wait}ms 后重试（第 {} 次）：{t}", attempt + 1);
                std::thread::sleep(std::time::Duration::from_millis(wait));
                attempt += 1;
                continue;
            }
        }
    }
}

impl LicenseClient {
    fn ensure_jwks(&mut self, force: bool) -> Result<Vec<Value>, String> {
        if !force && !self.jwks.is_empty() && now_ms() < self.jwks_expires_ms {
            return Ok(self.jwks.clone());
        }
        let url = format!("{}/client/v2/jwks", self.api_base);
        let (status, _, body) = http("jwks", "GET", &url, None, None)?;
        if status == 429 || (500..600).contains(&status) {
            return Err(format!("HTTP_{status}: JWKS 暂时不可用"));
        }
        let v: Value = serde_json::from_str(&body).map_err(|e| format!("JWKS 解析失败: {e}"))?;
        verify_jwks_root_proof(&v, &self.api_base, &production_root_jwk(), now_ms())?;
        let keys = v
            .get("keys")
            .and_then(|k| k.as_array())
            .cloned()
            .ok_or("JWKS_ROOT_PROOF_MISSING: keys")?;
        let exp = v
            .get("rootProof")
            .and_then(|p| p.get("expiresAt"))
            .and_then(|x| x.as_i64())
            .unwrap_or(now_ms() + 300_000)
            .min(now_ms() + 300_000);
        self.jwks = keys.clone();
        self.jwks_expires_ms = exp;
        Ok(keys)
    }

    fn project_body(path: &str, raw: &Value) -> Value {
        let s = |k: &str| raw.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
        let opt = |k: &str| {
            raw.get(k)
                .and_then(|v| v.as_str())
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
        };
        match path {
            "/api/client/v2/auth/login" => {
                let mut out = serde_json::json!({
                    "appId": s("appId"),
                    "cardKey": s("cardKey"),
                    "challengeId": s("challengeId"),
                    "deviceId": s("deviceId"),
                    "deviceName": opt("deviceName"),
                    "publicKeyJwk": raw.get("publicKeyJwk").cloned().unwrap_or(Value::Null),
                    "serverNonce": s("serverNonce"),
                });
                if let Some(v) = opt("currentVersion") {
                    out["currentVersion"] = Value::String(v);
                }
                out
            }
            "/api/client/v2/auth/refresh" => serde_json::json!({ "appId": s("appId") }),
            "/api/client/v2/auth/heartbeat" | "/api/client/v2/auth/logout" => serde_json::json!({}),
            "/api/client/v2/cloud/variables" => serde_json::json!({
                "appId": s("appId"),
                "keys": raw.get("keys").cloned().unwrap_or(Value::Null),
            }),
            "/api/client/v2/versions/latest" => serde_json::json!({
                "appId": s("appId"),
                "currentVersion": opt("currentVersion")
                    .map(Value::String)
                    .unwrap_or(Value::Null),
            }),
            // 登录前版本预检（CHALLENGE_PROOF，契约 forcedVersionPrecheck）
            "/api/client/v2/public/versions/latest" => serde_json::json!({
                "appId": s("appId"),
                "challengeId": s("challengeId"),
                "currentVersion": opt("currentVersion")
                    .map(Value::String)
                    .unwrap_or(Value::Null),
                "deviceId": s("deviceId"),
                "publicKeyJwk": raw.get("publicKeyJwk").cloned().unwrap_or(Value::Null),
                "serverNonce": s("serverNonce"),
            }),
            "/api/client/v2/cloud/functions/call" => {
                let mut out = serde_json::json!({
                    "appId": s("appId"),
                    "functionName": s("functionName"),
                    "params": raw.get("params").cloned().unwrap_or(Value::Null),
                });
                // 契约：仅当 dto.runtimeCheck === true 时投影体才额外带 runtimeCheck: true
                if raw.get("runtimeCheck").and_then(|v| v.as_bool()) == Some(true) {
                    out["runtimeCheck"] = Value::Bool(true);
                }
                out
            }
            _ => serde_json::json!({ "appId": s("appId") }),
        }
    }

    fn post_signed(
        &mut self,
        path: &str,
        mode: AuthMode<'_>,
        extra: Value,
        challenge: Option<(&str, &str)>,
    ) -> Result<Value, String> {
        let timestamp = now_ms();
        let nonce = random_b64(18);
        let thumbprint = compute_jwk_thumbprint(&self.device_jwk);
        let started = std::time::Instant::now();
        let stage = path
            .trim_start_matches("/api/client/v2/")
            .replace('/', "_");

        let mut raw = serde_json::Map::new();
        // 心跳/退出按契约只接受 proof，带上 appId 会被服务端判为不支持的参数
        let carries_app_id = !matches!(
            path,
            "/api/client/v2/auth/heartbeat" | "/api/client/v2/auth/logout"
        );
        if carries_app_id {
            raw.insert("appId".into(), Value::String(self.app_id.clone()));
        }
        if let Value::Object(map) = extra {
            for (k, v) in map {
                raw.insert(k, v);
            }
        }
        let (slot11_token, bearer) = match &mode {
            AuthMode::Challenge => {
                raw.insert("deviceId".into(), Value::String(self.device_id.clone()));
                raw.insert("publicKeyJwk".into(), self.device_jwk.to_request_json());
                if let Some((cid, snonce)) = challenge {
                    raw.insert("challengeId".into(), Value::String(cid.to_string()));
                    raw.insert("serverNonce".into(), Value::String(snonce.to_string()));
                }
                (None, None)
            }
            AuthMode::Access(token) => (Some(token.clone()), Some(token.clone())),
            AuthMode::Refresh(token) => (Some(token.clone()), None),
        };
        let raw_body = Value::Object(raw);
        let projected = Self::project_body(path, &raw_body);
        let params = DeviceProofParams {
            method: "POST",
            path,
            projected_body: &projected,
            app_id: &self.app_id,
            challenge_id: challenge.map(|(c, _)| c),
            server_nonce: challenge.map(|(_, n)| n),
            timestamp,
            nonce: &nonce,
            key_thumbprint: &thumbprint,
            slot11_token: slot11_token.as_deref(),
        };
        let signing_input = build_device_proof_signing_input(&params);
        let signature = sign_p1363(&self.device_d, &signing_input)?;

        let mut wire = raw_body.clone();
        wire["proof"] = serde_json::json!({
            "timestamp": timestamp,
            "nonce": nonce,
            "signature": signature,
        });
        let body = serde_json::to_string(&wire).map_err(|e| format!("请求序列化失败: {e}"))?;

        let sub_path = path.strip_prefix("/api").unwrap_or(path);
        let url = format!("{}{}", self.api_base, sub_path);
        let (status, req_id, text) = http(&stage, "POST", &url, bearer.as_deref(), Some(&body))?;
        if status == 429 || (500..600).contains(&status) {
            return Err(format!("HTTP_{status}: 服务暂时不可用"));
        }
        let envelope: Value =
            serde_json::from_str(&text).map_err(|e| format!("响应解析失败: {e}"))?;

        let keys = self.ensure_jwks(false)?;
        let verify_now = now_ms();
        if let Err(e) = verify_signed_response(
            &envelope,
            status,
            req_id.as_deref(),
            &nonce,
            &keys,
            verify_now,
        ) {
            // 未知 kid：强制刷新一次 JWKS 后重验同一响应，绝不重放业务请求
            if e.starts_with("JWKS_KEY_NOT_FOUND") {
                let keys = self.ensure_jwks(true)?;
                verify_signed_response(
                    &envelope,
                    status,
                    req_id.as_deref(),
                    &nonce,
                    &keys,
                    verify_now,
                )?;
            } else {
                diag::record(
                    &stage,
                    started.elapsed().as_millis() as u64,
                    req_id.as_deref(),
                    status,
                    "RESPONSE_PROOF_INVALID",
                    0,
                    true,
                );
                return Err(e);
            }
        }

        let success = envelope.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
        if !success {
            let code = envelope.get("code").and_then(|v| v.as_str()).unwrap_or("UNKNOWN");
            let message = envelope
                .get("message")
                .and_then(|v| v.as_str())
                .unwrap_or("授权请求失败");
            diag::record(
                &stage,
                started.elapsed().as_millis() as u64,
                req_id.as_deref(),
                status,
                code,
                0,
                true,
            );
            return Err(format!("{code}: {message}"));
        }
        Ok(envelope.get("data").cloned().unwrap_or(Value::Null))
    }

    pub fn create_challenge(&mut self) -> Result<(String, String), String> {
        let url = format!("{}/client/v2/challenges", self.api_base);
        let body = serde_json::json!({
            "appId": self.app_id,
            "deviceId": self.device_id,
            "publicKeyJwk": self.device_jwk.to_request_json(),
        })
        .to_string();
        let (status, req_id, text) = http("challenge", "POST", &url, None, Some(&body))?;
        if status == 429 || (500..600).contains(&status) {
            return Err(format!("HTTP_{status}: 服务暂时不可用"));
        }
        let envelope: Value =
            serde_json::from_str(&text).map_err(|e| format!("响应解析失败: {e}"))?;
        let server_nonce = envelope
            .get("data")
            .and_then(|d| d.get("serverNonce"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let keys = self.ensure_jwks(false)?;
        verify_signed_response(
            &envelope,
            status,
            req_id.as_deref(),
            &server_nonce,
            &keys,
            now_ms(),
        )?;
        if envelope.get("success").and_then(|v| v.as_bool()) != Some(true) {
            let code = envelope.get("code").and_then(|v| v.as_str()).unwrap_or("UNKNOWN");
            return Err(format!("{code}: 挑战创建失败"));
        }
        let challenge_id = envelope
            .get("data")
            .and_then(|d| d.get("challengeId"))
            .and_then(|v| v.as_str())
            .ok_or("挑战响应缺少 challengeId")?
            .to_string();
        Ok((challenge_id, server_nonce))
    }

    pub fn login(&mut self, card_key: &str) -> Result<Session, String> {
        let card = card_key.trim();
        if card.is_empty() {
            return Err("CARD_KEY_REQUIRED: 请输入卡密".into());
        }
        // 契约 forcedVersionPrecheck：登录前必须先用同一 Device Key 做版本预检。
        // 预检的网络/接口异常不阻断登录（避免弱网锁死），只有后台明确要求强制更新才阻断。
        let version = self.client_version.clone();
        if let Err(e) = self.precheck_version(&version) {
            if error_code_of(&e) == "CLIENT_UPDATE_REQUIRED" {
                return Err(e);
            }
            log::warn!("登录前版本预检未完成（不阻断登录）：{e}");
        }
        let (challenge_id, server_nonce) = self.create_challenge()?;
        let extra = serde_json::json!({
            "cardKey": card,
            "deviceName": std::env::var("COMPUTERNAME").ok(),
            "currentVersion": self.client_version,
        });
        let data = self.post_signed(
            "/api/client/v2/auth/login",
            AuthMode::Challenge,
            extra,
            Some((&challenge_id, &server_nonce)),
        )?;
        let session = self.session_from_data(&data)?;
        save_session(&self.dir, &session)?;
        Ok(session)
    }

    fn session_from_data(&self, data: &Value) -> Result<Session, String> {
        let get = |k: &str| data.get(k).and_then(|v| v.as_str()).map(|s| s.to_string());
        let access = get("accessToken").ok_or("登录响应缺少 accessToken")?;
        let refresh = get("refreshToken").ok_or("登录响应缺少 refreshToken")?;
        let ttl = data
            .get("accessTokenExpiresInSeconds")
            .and_then(|v| v.as_i64())
            .unwrap_or(900);
        Ok(Session {
            access_token: access,
            refresh_token: refresh,
            auth_type: get("authType"),
            expire_at: get("expireAt"),
            heartbeat_interval_seconds: data
                .get("heartbeatIntervalSeconds")
                .and_then(|v| v.as_u64()),
            access_expires_at_ms: now_ms() + ttl * 1000,
            remaining_seconds: data.get("remainingSeconds").and_then(|v| v.as_i64()),
            session_id: get("sessionId"),
        })
    }

    pub fn refresh(&mut self, session: &Session) -> Result<Session, String> {
        let data = self.post_signed(
            "/api/client/v2/auth/refresh",
            AuthMode::Refresh(&session.refresh_token),
            serde_json::json!({ "refreshToken": session.refresh_token }),
            None,
        )?;
        let mut next = self.session_from_data(&data)?;
        if next.auth_type.is_none() {
            next.auth_type = session.auth_type.clone();
        }
        save_session(&self.dir, &next)?;
        Ok(next)
    }

    pub fn heartbeat(&mut self, session: &Session) -> Result<(), String> {
        self.post_signed(
            "/api/client/v2/auth/heartbeat",
            AuthMode::Access(&session.access_token),
            serde_json::json!({}),
            None,
        )?;
        Ok(())
    }

    pub fn cloud_variables(&mut self, session: &Session, keys: &[String]) -> Result<Value, String> {
        self.cloud_variables_opt(session, Some(keys))
    }

    /// `keys = None` 时按契约发送 `keys: null`（服务端返回项目全部变量）。
    pub fn cloud_variables_opt(
        &mut self,
        session: &Session,
        keys: Option<&[String]>,
    ) -> Result<Value, String> {
        let keys_json = match keys {
            Some(list) => serde_json::json!(list),
            None => Value::Null,
        };
        let data = self.post_signed(
            "/api/client/v2/cloud/variables",
            AuthMode::Access(&session.access_token),
            serde_json::json!({ "keys": keys_json }),
            None,
        )?;
        // 兼容两种返回：data.variables 包裹，或 data 直接就是键值表
        match data.get("variables") {
            Some(v) => Ok(v.clone()),
            None => Ok(data),
        }
    }

    /// 登录后版本检查（强制更新门禁）。投影体 = { appId, currentVersion }。
    pub fn check_version(&mut self, session: &Session, current: &str) -> Result<Value, String> {
        self.post_signed(
            "/api/client/v2/versions/latest",
            AuthMode::Access(&session.access_token),
            serde_json::json!({ "currentVersion": current }),
            None,
        )
    }

    /// 登录前版本预检（契约 forcedVersionPrecheck）：后台配置了强制更新版本时，
    /// 必须先由同一 Device Key 走 CHALLENGE_PROOF 调用公开接口，服务端据此登记
    /// 10 分钟有效的版本证明。仅当后台明确要求强制更新时返回 `CLIENT_UPDATE_REQUIRED`。
    pub fn precheck_version(&mut self, current: &str) -> Result<(), String> {
        let (challenge_id, server_nonce) = self.create_challenge()?;
        let data = self.post_signed(
            "/api/client/v2/public/versions/latest",
            AuthMode::Challenge,
            serde_json::json!({ "currentVersion": current }),
            Some((&challenge_id, &server_nonce)),
        )?;
        if forced_update(&data) {
            return Err(format!("CLIENT_UPDATE_REQUIRED: {}", update_message(&data)));
        }
        Ok(())
    }

    /// 调用项目云函数（如 `LcRunConfig_0p8n`），返回服务端 data。
    /// 投影体 = { appId, functionName, params }。
    pub fn call_cloud_function(
        &mut self,
        session: &Session,
        name: &str,
        params: Value,
    ) -> Result<Value, String> {
        self.post_signed(
            "/api/client/v2/cloud/functions/call",
            AuthMode::Access(&session.access_token),
            serde_json::json!({ "functionName": name, "params": params }),
            None,
        )
    }

    pub fn load_session(&self) -> Option<Session> {
        load_session(&self.dir)
    }

    pub fn clear_session(&self) {
        let _ = std::fs::remove_file(self.dir.join("session.json"));
    }

    /// 留存卡密，供 refreshToken 失效后静默重新登录。
    pub fn remember_card(&self, card: &str) -> Result<(), String> {
        save_card(&self.dir, &self.device_d, card)
    }

    pub fn remembered_card(&self) -> Option<String> {
        load_card(&self.dir, &self.device_d)
    }

    pub fn forget_card(&self) {
        clear_card(&self.dir);
    }
}

fn key_path(dir: &Path) -> PathBuf {
    dir.join("device-key.json")
}

fn load_or_create_device_key(dir: &Path) -> Result<(Vec<u8>, EcJwk), String> {
    let path = key_path(dir);
    if let Ok(text) = std::fs::read_to_string(&path) {
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            let d = v
                .get("d")
                .and_then(|x| x.as_str())
                .and_then(|s| B64.decode(s).ok());
            let jwk = EcJwk::from_value(&v);
            if let (Some(d), Ok(jwk)) = (d, jwk) {
                if d.len() == 32 {
                    return Ok((d, jwk));
                }
            }
        }
    }
    let (d, jwk) = generate_device_key()?;
    let v = serde_json::json!({
        "kty": jwk.kty, "crv": jwk.crv, "x": jwk.x, "y": jwk.y,
        "d": B64.encode(&d),
    });
    std::fs::write(&path, serde_json::to_string(&v).unwrap_or_default())
        .map_err(|e| format!("保存设备密钥失败: {e}"))?;
    Ok((d, jwk))
}

fn session_path(dir: &Path) -> PathBuf {
    dir.join("session.json")
}

pub fn load_session(dir: &Path) -> Option<Session> {
    let text = std::fs::read_to_string(session_path(dir)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_session(dir: &Path, session: &Session) -> Result<(), String> {
    let text = serde_json::to_string(session).map_err(|e| format!("会话序列化失败: {e}"))?;
    std::fs::write(session_path(dir), text).map_err(|e| format!("保存会话失败: {e}"))
}

// ─── 卡密本地留存（自动登录） ───────────────────────────────────────
//
// refreshToken 有服务端有效期，过期后只能重新登录。为了「只输一次卡密」，
// 本机把卡密用设备私钥派生的密钥加密后留存；设备私钥只在本机 device-key.json，
// 因此把 card.bin 拷到别的机器上也解不开。

fn card_path(dir: &Path) -> PathBuf {
    dir.join("card.bin")
}

fn card_cipher(device_d: &[u8]) -> Result<[u8; 32], String> {
    let mut h = Sha256::new();
    h.update(b"lc-card-v1");
    h.update(device_d);
    Ok(h.finalize().into())
}

pub fn save_card(dir: &Path, device_d: &[u8], card: &str) -> Result<(), String> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::Aes256Gcm;
    let key = card_cipher(device_d)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|e| format!("卡密加密器初始化失败: {e}"))?;
    let mut nonce = [0u8; 12];
    rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut nonce);
    let ct = cipher
        .encrypt(
            aes_gcm::Nonce::from_slice(&nonce),
            Payload { msg: card.trim().as_bytes(), aad: b"card" },
        )
        .map_err(|_| "卡密加密失败".to_string())?;
    let mut out = Vec::with_capacity(12 + ct.len());
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&ct);
    std::fs::write(card_path(dir), out).map_err(|e| format!("保存卡密失败: {e}"))
}

pub fn load_card(dir: &Path, device_d: &[u8]) -> Option<String> {
    use aes_gcm::aead::{Aead, KeyInit, Payload};
    use aes_gcm::Aes256Gcm;
    let bytes = std::fs::read(card_path(dir)).ok()?;
    if bytes.len() < 13 {
        return None;
    }
    let key = card_cipher(device_d).ok()?;
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let pt = cipher
        .decrypt(
            aes_gcm::Nonce::from_slice(&bytes[..12]),
            Payload { msg: &bytes[12..], aad: b"card" },
        )
        .ok()?;
    String::from_utf8(pt).ok()
}

pub fn clear_card(dir: &Path) {
    let _ = std::fs::remove_file(card_path(dir));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vectors() -> Value {
        serde_json::from_str(include_str!("../tests/fixtures/lc_v21_vectors.json")).unwrap()
    }

    #[test]
    fn canonical_body_and_signing_input_match_vector() {
        let v = vectors();
        let case = &v["vectors"]["challengeLoginProof"];
        let projected = &case["projectedBody"];
        assert_eq!(canonical_json(projected), case["canonicalBodyJson"].as_str().unwrap());
        assert_eq!(
            sha256_hex(&canonical_json(projected)),
            case["canonicalBodySha256"].as_str().unwrap()
        );
        let params = DeviceProofParams {
            method: case["method"].as_str().unwrap(),
            path: case["path"].as_str().unwrap(),
            projected_body: projected,
            app_id: "app_demo_v148",
            challenge_id: Some("chl_test_vector_001"),
            server_nonce: Some("srv_nonce_test_vector_001"),
            timestamp: case["timestamp"].as_i64().unwrap(),
            nonce: case["nonce"].as_str().unwrap(),
            key_thumbprint: case["keyThumbprint"].as_str().unwrap(),
            slot11_token: None,
        };
        let input = build_device_proof_signing_input(&params);
        assert_eq!(input, case["signingInput"].as_str().unwrap());
        assert_eq!(sha256_hex(&input), case["signingInputSha256"].as_str().unwrap());
    }

    #[test]
    fn device_key_thumbprint_matches() {
        let v = vectors();
        let jwk = EcJwk::from_value(&v["testDeviceKeyPair"]["publicJwk"]).unwrap();
        assert_eq!(
            compute_jwk_thumbprint(&jwk),
            v["testDeviceKeyPair"]["expectedKeyThumbprint"].as_str().unwrap()
        );
    }

    #[test]
    fn sample_signature_verifies() {
        let v = vectors();
        let jwk = EcJwk::from_value(&v["testDeviceKeyPair"]["publicJwk"]).unwrap();
        let case = &v["vectors"]["challengeLoginProof"];
        assert!(verify_p1363(
            &jwk,
            case["signingInput"].as_str().unwrap(),
            case["sampleSignatureIeeeP1363Base64Url"].as_str().unwrap()
        ));
        // 篡改任意一个字符必须失败
        assert!(!verify_p1363(
            &jwk,
            &format!("{}x", case["signingInput"].as_str().unwrap()),
            case["sampleSignatureIeeeP1363Base64Url"].as_str().unwrap()
        ));
    }

    #[test]
    fn sign_then_verify_roundtrip_with_test_private_key() {
        let v = vectors();
        let jwk = EcJwk::from_value(&v["testDeviceKeyPair"]["publicJwk"]).unwrap();
        let d = B64
            .decode(
                v["testDeviceKeyPair"]["privateJwkForLocalUnitTestOnly"]["d"]
                    .as_str()
                    .unwrap(),
            )
            .unwrap();
        assert_eq!(d.len(), 32);
        let input = "roundtrip-check";
        let sig = sign_p1363(&d, input).unwrap();
        assert_eq!(B64.decode(&sig).unwrap().len(), 64, "必须是 64 字节 IEEE-P1363");
        assert!(verify_p1363(&jwk, input, &sig));
    }

    #[test]
    fn generated_device_key_can_sign_and_verify() {
        let (d, jwk) = generate_device_key().unwrap();
        assert_eq!(B64.decode(&jwk.x).unwrap().len(), 32);
        assert_eq!(B64.decode(&jwk.y).unwrap().len(), 32);
        let sig = sign_p1363(&d, "hello").unwrap();
        assert!(verify_p1363(&jwk, "hello", &sig));
        assert!(!verify_p1363(&jwk, "hello2", &sig));
    }

    #[test]
    fn jwks_root_chain_matches_vector() {
        let v = vectors();
        let case = &v["vectors"]["jwksRootProofV1"];
        let keys = &case["jwksResponse"]["keys"];
        let keys_json = serde_json::to_string(keys).unwrap();
        assert_eq!(keys_json, case["keysJson"].as_str().unwrap(), "keys 必须保持原始顺序");
        assert_eq!(sha256_hex(&keys_json), case["keysSha256"].as_str().unwrap());
        let input = build_jwks_root_signing_input(
            case["canonicalApiBaseUrl"].as_str().unwrap(),
            case["jwksResponse"]["rootProof"]["issuedAt"].as_i64().unwrap(),
            case["jwksResponse"]["rootProof"]["expiresAt"].as_i64().unwrap(),
            &keys_json,
        );
        assert_eq!(input, case["rootSigningInput"].as_str().unwrap());
        assert_eq!(sha256_hex(&input), case["rootSigningInputSha256"].as_str().unwrap());
        let root = EcJwk::from_value(&case["rootPublicJwk"]).unwrap();
        assert!(verify_p1363(
            &root,
            &input,
            case["jwksResponse"]["rootProof"]["signature"].as_str().unwrap()
        ));
        assert!(verify_jwks_root_proof(
            &case["jwksResponse"],
            case["canonicalApiBaseUrl"].as_str().unwrap(),
            &root,
            1763942400000,
        )
        .is_ok());
    }

    #[test]
    fn server_signed_response_matches_vector() {
        let v = vectors();
        let case = &v["vectors"]["serverSignedResponseV2_1"];
        let envelope = &case["envelope"];
        assert_eq!(
            canonical_json(&envelope["data"]),
            case["canonicalDataJson"].as_str().unwrap()
        );
        let keys = vec![case["signingPublicJwk"].clone()];
        assert!(verify_signed_response(
            envelope,
            200,
            Some("req-test-vector-001"),
            "cli_nonce_cloudfn_001",
            &keys,
            1763942400000,
        )
        .is_ok());
        // 错误 nonce 必须拒绝
        assert!(verify_signed_response(
            envelope,
            200,
            Some("req-test-vector-001"),
            "wrong-nonce",
            &keys,
            1763942400000,
        )
        .is_err());
    }

    #[test]
    fn access_proof_slot11_hash_matches_vector() {
        let v = vectors();
        let case = &v["vectors"]["accessProtectedCloudFunctionProof"];
        assert_eq!(
            sha256_hex(case["sampleAccessToken"].as_str().unwrap()),
            case["accessTokenSha256"].as_str().unwrap()
        );
    }

    #[test]
    fn public_version_precheck_projection_matches_contract() {
        let raw = serde_json::json!({
            "appId": " app_demo_v148 ",
            "deviceId": "dev_stable_001",
            "publicKeyJwk": {
                "kty": "EC", "crv": "P-256", "x": "x", "y": "y",
                "use": "sig", "alg": "ES256",
            },
            "challengeId": "chl_1",
            "serverNonce": "srv_1",
            "currentVersion": "",
        });
        let projected = LicenseClient::project_body("/api/client/v2/public/versions/latest", &raw);
        assert_eq!(
            canonical_json(&projected),
            "{\"appId\":\"app_demo_v148\",\"challengeId\":\"chl_1\",\"currentVersion\":null,\"deviceId\":\"dev_stable_001\",\"publicKeyJwk\":{\"alg\":\"ES256\",\"crv\":\"P-256\",\"kty\":\"EC\",\"use\":\"sig\",\"x\":\"x\",\"y\":\"y\"},\"serverNonce\":\"srv_1\"}"
        );
    }

    #[test]
    fn cloud_function_projection_adds_runtime_check_only_when_true() {
        let base = serde_json::json!({
            "appId": "app_demo_v148",
            "functionName": "GetConfig",
            "params": null,
        });
        let plain = LicenseClient::project_body("/api/client/v2/cloud/functions/call", &base);
        assert_eq!(
            canonical_json(&plain),
            "{\"appId\":\"app_demo_v148\",\"functionName\":\"GetConfig\",\"params\":null}"
        );

        let mut with_true = base.clone();
        with_true["runtimeCheck"] = serde_json::json!(true);
        let checked = LicenseClient::project_body("/api/client/v2/cloud/functions/call", &with_true);
        assert_eq!(
            canonical_json(&checked),
            "{\"appId\":\"app_demo_v148\",\"functionName\":\"GetConfig\",\"params\":null,\"runtimeCheck\":true}"
        );

        let mut with_false = base;
        with_false["runtimeCheck"] = serde_json::json!(false);
        let unchecked =
            LicenseClient::project_body("/api/client/v2/cloud/functions/call", &with_false);
        assert_eq!(
            canonical_json(&unchecked),
            "{\"appId\":\"app_demo_v148\",\"functionName\":\"GetConfig\",\"params\":null}"
        );
    }
}
