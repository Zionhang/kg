//! Reader for the encrypted `.akvault` content package.
//!
//! Container layout (verified against the official 考公全库 package):
//!   0  .. 8   magic "AKVLTENC"
//!   8  .. 10  version (u16 le)
//!   10 .. 14  chunk size (u32 le, 4 MiB)
//!   14 .. 22  plaintext size (u64 le)
//!   22 .. 38  field A
//!   38 .. 54  field B
//!   54 .. 70  package key id
//!   70 .. 78  field D (nonce prefix)
//!   78 ..     AES-256-GCM chunks, ciphertext || 16-byte tag
//!
//! Per chunk: nonce = fieldD(8) || be32(index)
//!            aad   = header(78) || le64(index)
//! The decrypted plaintext is a ZIP archive (ZIP64).

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const HEADER_LEN: usize = 78;

/// 题库密钥目录：由授权运行时在启动时指定（<app_data>/vault-keys）。
/// 密钥只能由授权服务下发，客户端不再内置任何明文密钥。
static KEY_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_key_dir(dir: PathBuf) {
    let _ = std::fs::create_dir_all(&dir);
    *KEY_DIR.lock().unwrap() = Some(dir);
}

fn key_dir() -> Option<PathBuf> {
    KEY_DIR.lock().unwrap().clone()
}

/// 指定 key_id 的密钥文件路径（key_dir 未初始化时为 None）。
pub fn key_file_path(key_id: &str) -> Option<PathBuf> {
    key_dir().map(|d| d.join(format!("{key_id}.key")))
}

/// 该包的密钥是否已经下发过。
pub fn has_key_file(key_id: &str) -> bool {
    key_file_path(key_id)
        .map(|p| std::fs::metadata(&p).map(|m| m.len() == 32).unwrap_or(false))
        .unwrap_or(false)
}

/// 落盘一把包密钥（32 原始字节），供后续离线读取。
pub fn store_key(key_id: &str, key: &[u8; 32]) -> Result<PathBuf, String> {
    let path = key_file_path(key_id).ok_or("题库密钥目录未初始化")?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("创建密钥目录失败: {e}"))?;
    }
    std::fs::write(&path, key).map_err(|e| format!("保存题库密钥失败: {e}"))?;
    Ok(path)
}

/// 用给定密钥试解第一个数据块，确认这把密钥确实属于该题库包。
/// 用于云变量下发密钥时的校验，避免把错密钥落盘后长期污染缓存。
pub fn key_matches_package(path: &Path, key: &[u8; 32]) -> Result<bool, String> {
    let mut file = File::open(path).map_err(|e| format!("打开题库失败: {e}"))?;
    let mut header = [0u8; HEADER_LEN];
    file.read_exact(&mut header)
        .map_err(|e| format!("读取题库头失败: {e}"))?;
    if &header[0..8] != b"AKVLTENC" {
        return Err("不是有效的 .akvault 题库（文件头不匹配）".into());
    }
    let chunk_size = u32le(&header, 10) as u64;
    let plain_size = u64le(&header, 14);
    if chunk_size == 0 || plain_size == 0 {
        return Err("题库头信息无效".into());
    }
    let want = std::cmp::min(chunk_size, plain_size) as usize + 16;
    let mut ct = vec![0u8; want];
    file.read_exact(&mut ct)
        .map_err(|e| format!("读取题库数据块失败: {e}"))?;
    let mut nonce = [0u8; 12];
    nonce[0..8].copy_from_slice(&header[70..78]);
    let mut aad = Vec::with_capacity(HEADER_LEN + 8);
    aad.extend_from_slice(&header);
    aad.extend_from_slice(&0u64.to_le_bytes());
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|e| format!("初始化解密器失败: {e}"))?;
    match cipher.decrypt(
        Nonce::from_slice(&nonce),
        Payload {
            msg: &ct,
            aad: &aad,
        },
    ) {
        Ok(pt) => Ok(pt.len() >= 4 && u32le(&pt, 0) == 0x0403_4b50),
        Err(_) => Ok(false),
    }
}

/// 只读容器头，取出该包使用的 key_id（16 字节 hex）。
pub fn package_key_id_of_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("打开题库失败: {e}"))?;
    let mut header = [0u8; HEADER_LEN];
    file.read_exact(&mut header)
        .map_err(|e| format!("读取题库头失败: {e}"))?;
    if &header[0..8] != b"AKVLTENC" {
        return Err("不是有效的 .akvault 题库（文件头不匹配）".into());
    }
    Ok(package_key_id(&header))
}

#[derive(Debug, Clone)]
pub struct ZipEntry {
    pub name: String,
    pub method: u16,
    pub comp_size: u64,
    pub uncomp_size: u64,
    pub local_offset: u64,
}

struct Inner {
    file: File,
    cache_index: u64,
    cache: Vec<u8>,
}

pub struct AkVault {
    header: [u8; HEADER_LEN],
    key: [u8; 32],
    chunk_size: u64,
    plain_size: u64,
    entries: HashMap<String, ZipEntry>,
    inner: Mutex<Inner>,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}
fn u64le(b: &[u8], o: usize) -> u64 {
    u64::from_le_bytes([
        b[o],
        b[o + 1],
        b[o + 2],
        b[o + 3],
        b[o + 4],
        b[o + 5],
        b[o + 6],
        b[o + 7],
    ])
}

impl AkVault {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(|e| format!("打开题库失败: {e}"))?;
        let mut header = [0u8; HEADER_LEN];
        file.read_exact(&mut header)
            .map_err(|e| format!("读取题库头失败: {e}"))?;
        if &header[0..8] != b"AKVLTENC" {
            return Err("不是有效的 .akvault 题库（文件头不匹配）".into());
        }
        let chunk_size = u32le(&header, 10) as u64;
        let plain_size = u64le(&header, 14);
        if chunk_size == 0 || plain_size == 0 {
            return Err("题库头信息无效".into());
        }
        let key = resolve_key(&header, path)?;
        let mut vault = Self {
            header,
            key,
            chunk_size,
            plain_size,
            entries: HashMap::new(),
            inner: Mutex::new(Inner {
                file,
                cache_index: u64::MAX,
                cache: Vec::new(),
            }),
        };
        // Validate the key by decrypting the first chunk (ZIP local header).
        let first = vault.chunk_plain(0)?;
        if first.len() < 4 || u32le(&first, 0) != 0x0403_4b50 {
            return Err("题库内容密钥无效，无法解密".into());
        }
        vault.entries = vault.read_central_directory()?;
        Ok(vault)
    }

    pub fn entries(&self) -> &HashMap<String, ZipEntry> {
        &self.entries
    }

    pub fn entry(&self, name: &str) -> Option<&ZipEntry> {
        self.entries.get(name)
    }

    fn chunk_plain(&self, idx: u64) -> Result<Vec<u8>, String> {
        let mut inner = self.inner.lock().unwrap();
        self.chunk_plain_locked(&mut inner, idx)
    }

    fn chunk_plain_locked(&self, inner: &mut Inner, idx: u64) -> Result<Vec<u8>, String> {
        if inner.cache_index == idx {
            return Ok(inner.cache.clone());
        }
        let off = HEADER_LEN as u64 + idx * (self.chunk_size + 16);
        let mut clen = std::cmp::min(self.chunk_size, self.plain_size - idx * self.chunk_size) + 16;
        let file_len = inner
            .file
            .metadata()
            .map_err(|e| format!("读取题库信息失败: {e}"))?
            .len();
        if off + clen > file_len {
            clen = file_len.saturating_sub(off);
        }
        if clen <= 16 {
            return Err(format!("题库数据块 {idx} 越界"));
        }
        let mut ct = vec![0u8; clen as usize];
        inner
            .file
            .seek(SeekFrom::Start(off))
            .and_then(|_| inner.file.read_exact(&mut ct))
            .map_err(|e| format!("读取题库数据块 {idx} 失败: {e}"))?;
        let mut nonce = [0u8; 12];
        nonce[0..8].copy_from_slice(&self.header[70..78]);
        nonce[8..12].copy_from_slice(&(idx as u32).to_be_bytes());
        let mut aad = Vec::with_capacity(HEADER_LEN + 8);
        aad.extend_from_slice(&self.header);
        aad.extend_from_slice(&idx.to_le_bytes());
        let cipher = Aes256Gcm::new_from_slice(&self.key)
            .map_err(|e| format!("初始化解密器失败: {e}"))?;
        let pt = cipher
            .decrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &ct,
                    aad: &aad,
                },
            )
            .map_err(|_| format!("题库数据块 {idx} 解密失败"))?;
        inner.cache_index = idx;
        inner.cache = pt.clone();
        Ok(pt)
    }

    pub fn read_range(&self, off: u64, len: u64) -> Result<Vec<u8>, String> {
        if len == 0 {
            return Ok(Vec::new());
        }
        if off + len > self.plain_size {
            return Err(format!(
                "读取范围越界: off={off} len={len} total={}",
                self.plain_size
            ));
        }
        let mut out = vec![0u8; len as usize];
        let mut cur = off;
        let end = off + len;
        let mut written = 0usize;
        let mut inner = self.inner.lock().unwrap();
        while cur < end {
            let idx = cur / self.chunk_size;
            let in_chunk = cur - idx * self.chunk_size;
            let pt = self.chunk_plain_locked(&mut inner, idx)?;
            let avail = pt.len() as u64 - in_chunk;
            let take = std::cmp::min(end - cur, avail) as usize;
            out[written..written + take]
                .copy_from_slice(&pt[in_chunk as usize..in_chunk as usize + take]);
            written += take;
            cur += take as u64;
        }
        Ok(out)
    }

    fn read_central_directory(&self) -> Result<HashMap<String, ZipEntry>, String> {
        let total = self.plain_size;
        let tail_off = total.saturating_sub(65536);
        let tail = self.read_range(tail_off, total - tail_off)?;
        let mut eocd = None;
        if tail.len() > 22 {
            for i in (0..=tail.len() - 22).rev() {
                if u32le(&tail, i) == 0x0605_4b50 {
                    eocd = Some(i);
                    break;
                }
            }
        }
        let e = eocd.ok_or_else(|| "题库 ZIP 结构损坏（找不到中央目录）".to_string())?;
        let mut count = u16le(&tail, e + 10) as u64;
        let mut cd_size = u32le(&tail, e + 12) as u64;
        let mut cd_off = u32le(&tail, e + 16) as u64;
        if count == 0xFFFF || cd_off == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
            if e >= 20 && u32le(&tail, e - 20) == 0x0706_4b50 {
                let z_off = u64le(&tail, e - 20 + 8);
                let rec = self.read_range(z_off, 56)?;
                if rec.len() >= 56 && u32le(&rec, 0) == 0x0606_4b50 {
                    count = u64le(&rec, 32);
                    cd_size = u64le(&rec, 40);
                    cd_off = u64le(&rec, 48);
                }
            }
        }
        let cd = self.read_range(cd_off, cd_size)?;
        let mut out = HashMap::with_capacity(count as usize);
        let mut p = 0usize;
        let mut parsed = 0u64;
        while parsed < count && p + 46 <= cd.len() {
            if u32le(&cd, p) != 0x0201_4b50 {
                break;
            }
            let mut comp = u32le(&cd, p + 20) as u64;
            let mut uncomp = u32le(&cd, p + 24) as u64;
            let nlen = u16le(&cd, p + 28) as usize;
            let elen = u16le(&cd, p + 30) as usize;
            let clen = u16le(&cd, p + 32) as usize;
            let mut lho = u32le(&cd, p + 42) as u64;
            if p + 46 + nlen > cd.len() {
                break;
            }
            let name = String::from_utf8_lossy(&cd[p + 46..p + 46 + nlen]).to_string();
            let mut q = p + 46 + nlen;
            let extra_end = std::cmp::min(q + elen, cd.len());
            while q + 4 <= extra_end {
                let id = u16le(&cd, q);
                let sz = u16le(&cd, q + 2) as usize;
                if id == 0x0001 {
                    let mut r = q + 4;
                    let stop = q + 4 + sz;
                    if uncomp == 0xFFFF_FFFF && r + 8 <= stop {
                        uncomp = u64le(&cd, r);
                        r += 8;
                    }
                    if comp == 0xFFFF_FFFF && r + 8 <= stop {
                        comp = u64le(&cd, r);
                        r += 8;
                    }
                    if lho == 0xFFFF_FFFF && r + 8 <= stop {
                        lho = u64le(&cd, r);
                    }
                    break;
                }
                q += 4 + sz;
            }
            if !name.ends_with('/') {
                out.insert(
                    name.clone(),
                    ZipEntry {
                        name,
                        method: u16le(&cd, p + 10),
                        comp_size: comp,
                        uncomp_size: uncomp,
                        local_offset: lho,
                    },
                );
            }
            parsed += 1;
            p += 46 + nlen + elen + clen;
        }
        if out.is_empty() {
            return Err("题库 ZIP 中央目录为空".into());
        }
        Ok(out)
    }

    fn entry_data_offset(&self, e: &ZipEntry) -> Result<u64, String> {
        let lh = self.read_range(e.local_offset, 30)?;
        if lh.len() < 30 || u32le(&lh, 0) != 0x0403_4b50 {
            return Err(format!("条目本地头损坏: {}", e.name));
        }
        let nlen = u16le(&lh, 26) as u64;
        let elen = u16le(&lh, 28) as u64;
        Ok(e.local_offset + 30 + nlen + elen)
    }

    pub fn read_entry(&self, name: &str) -> Result<Vec<u8>, String> {
        let e = self
            .entry(name)
            .ok_or_else(|| format!("题库中不存在条目: {name}"))?;
        let data_off = self.entry_data_offset(e)?;
        let data = self.read_range(data_off, e.comp_size)?;
        if e.method == 0 {
            return Ok(data);
        }
        if e.method == 8 {
            let mut d = flate2::read::DeflateDecoder::new(&data[..]);
            let mut out = Vec::with_capacity(e.uncomp_size as usize);
            d.read_to_end(&mut out)
                .map_err(|err| format!("解压条目失败 {name}: {err}"))?;
            return Ok(out);
        }
        Err(format!("不支持的压缩方式 {}: {name}", e.method))
    }

    /// Read at most `max_out` plaintext bytes from the start of an entry.
    /// Used while building the index so we never inflate whole large files.
    pub fn read_entry_head(&self, name: &str, max_out: usize) -> Result<Vec<u8>, String> {
        let e = self
            .entry(name)
            .ok_or_else(|| format!("题库中不存在条目: {name}"))?;
        let data_off = self.entry_data_offset(e)?;
        if e.method == 0 {
            let n = std::cmp::min(e.comp_size as usize, max_out);
            return self.read_range(data_off, n as u64);
        }
        if e.method != 8 {
            return Err(format!("不支持的压缩方式 {}: {name}", e.method));
        }
        let mut take = std::cmp::min(e.comp_size, 8192).max(1);
        let mut last;
        loop {
            let data = self.read_range(data_off, take)?;
            let mut d = flate2::read::DeflateDecoder::new(&data[..]);
            let mut buf = Vec::new();
            let _ = d.by_ref().take(max_out as u64).read_to_end(&mut buf);
            last = buf;
            if last.len() >= max_out || take >= e.comp_size {
                break;
            }
            take = std::cmp::min(e.comp_size, take.saturating_mul(2));
        }
        Ok(last)
    }

    pub fn read_text(&self, name: &str) -> Result<String, String> {
        let bytes = self.read_entry(name)?;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    pub fn read_text_head(&self, name: &str, max_out: usize) -> Result<String, String> {
        let bytes = self.read_entry_head(name, max_out)?;
        Ok(String::from_utf8_lossy(&bytes).to_string())
    }

    /// 列出题库内全部条目名（按字典序）。
    pub fn entry_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.entries.keys().cloned().collect();
        names.sort();
        names
    }

    pub fn extract_to(&self, name: &str, dest: &Path) -> Result<u64, String> {
        let data = self.read_entry(name)?;
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("创建缓存目录失败: {e}"))?;
        }
        let mut f = File::create(dest).map_err(|e| format!("写入缓存文件失败: {e}"))?;
        f.write_all(&data)
            .map_err(|e| format!("写入缓存文件失败: {e}"))?;
        Ok(data.len() as u64)
    }
}

// 题库密钥不在源码中保存：运行期一律由授权服务下发并落盘到 vault-keys 目录。
// 内部版构建与打包工具通过环境变量注入（AKAOGONG_INTERNAL_KEY / AKAOGONG_PACK_KEY），
// 避免公开仓库泄露题库密钥。

/// 把 64 位十六进制字符串解析成 32 字节密钥。
pub fn parse_key_hex(hex: &str) -> Option<[u8; 32]> {
    let hex = hex.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut k = [0u8; 32];
    for i in 0..32 {
        k[i] = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(k)
}

/// 内部版可选密钥：支持新旧题库包并存（构建或运行期注入，源码不保存密钥）。
/// 移动端无法在运行期设置环境变量，因此构建时读取编译期注入值。
/// 注入顺序：`AKAOGONG_INTERNAL_KEYS`（逗号分隔多个）→ 新密钥 → 旧密钥。
#[cfg(feature = "internal")]
fn internal_keys() -> Vec<[u8; 32]> {
    fn push_key(keys: &mut Vec<[u8; 32]>, raw: Option<&str>) {
        if let Some(k) = raw.and_then(parse_key_hex) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    fn push_many(keys: &mut Vec<[u8; 32]>, raw: Option<&str>) {
        if let Some(list) = raw {
            for part in list.split(',') {
                push_key(keys, Some(part));
            }
        }
    }

    let mut keys = Vec::new();
    push_many(&mut keys, std::env::var("AKAOGONG_INTERNAL_KEYS").ok().as_deref());
    push_key(&mut keys, std::env::var("AKAOGONG_INTERNAL_KEY").ok().as_deref());
    push_key(&mut keys, std::env::var("AKAOGONG_INTERNAL_KEY_OLD").ok().as_deref());
    push_many(&mut keys, option_env!("AKAOGONG_INTERNAL_KEYS"));
    push_key(&mut keys, option_env!("AKAOGONG_INTERNAL_KEY"));
    push_key(&mut keys, option_env!("AKAOGONG_INTERNAL_KEY_OLD"));
    keys
}

#[cfg(not(feature = "internal"))]
fn internal_keys() -> Vec<[u8; 32]> {
    Vec::new()
}

fn package_key_id(header: &[u8; HEADER_LEN]) -> String {
    header[54..70].iter().map(|b| format!("{b:02x}")).collect()
}

fn resolve_key(header: &[u8; HEADER_LEN], _path: &Path) -> Result<[u8; 32], String> {
    let key_id = package_key_id(header);
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Some(p) = key_file_path(&key_id) {
        candidates.push(p);
    }
    if let Some(local) = crate::platform::data_local_dir() {
        candidates.push(
            local
                .join("com.akaogong.desktop")
                .join("vault-keys")
                .join(format!("{key_id}.key")),
        );
    }
    if let Some(appdata) = crate::platform::data_roaming_dir() {
        candidates.push(
            appdata
                .join("com.akaogong.desktop")
                .join("vault-keys")
                .join(format!("{key_id}.key")),
        );
    }
    for c in candidates {
        if let Ok(raw) = std::fs::read(&c) {
            if raw.len() == 32 {
                let mut k = [0u8; 32];
                k.copy_from_slice(&raw);
                return Ok(k);
            }
        }
    }
    // 内部版：尝试注入的全部密钥，并用数据块 0 校验哪一把属于当前题库包。
    let internal = internal_keys();
    for k in &internal {
        if key_matches_package(_path, k).unwrap_or(false) {
            return Ok(*k);
        }
    }
    if !internal.is_empty() {
        return Err(format!(
            "题库密钥与当前题库包不匹配（key_id={key_id}），请确认使用的内测题库包"
        ));
    }
    Err(format!(
        "NEED_ONLINE_KEY: 题库密钥未下发（key_id={key_id}），请先联网登录卡密"
    ))
}
