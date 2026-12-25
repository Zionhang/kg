//! 把 Obsidian 明文题库目录打包回 .akvault。
//!
//! 用法：
//!   vault_pack <明文目录> <输出.akvault> [--template <原包.akvault>]
//!              [--key <64位hex>] [--key-id <32位hex>]
//!
//! --template 用于复制容器头里的 key_id / field A / field B / chunk size，
//! 未指定时使用官方包的默认值；--key / --key-id 用于换密钥（题库密钥改为
//! 由授权服务下发，打包工具不再依赖客户端内置常量）。

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use akaogong_desktop_lib::akvault::{AkVault, HEADER_LEN};
use flate2::write::DeflateEncoder;
use flate2::{Compression, Crc};
use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const CHUNK: u64 = 4 * 1024 * 1024;
const ZIP64_LIMIT: u64 = 0xFFFF_FFFF;

struct EntryRec {
    name: String,
    crc: u32,
    comp: u64,
    uncomp: u64,
    offset: u64,
}

/// 统计实际写入字节数，用于回填 ZIP64 字段。
struct CountWriter<'a, W: Write> {
    inner: &'a mut W,
    n: u64,
}

impl<'a, W: Write> Write for CountWriter<'a, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.n += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

fn collect_files(root: &Path, skip: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for ent in std::fs::read_dir(&dir)? {
            let ent = ent?;
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if p == skip {
                continue;
            }
            if name == ".obsidian" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                out.push(p);
            }
        }
    }
    out.sort();
    Ok(out)
}

fn write_u16(w: &mut impl Write, v: u16) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}
fn write_u32(w: &mut impl Write, v: u32) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}
fn write_u64(w: &mut impl Write, v: u64) -> std::io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!(
            "用法: vault_pack <明文目录> <输出.akvault> [--template <原包.akvault>] \
             [--key <64位hex>] [--key-id <32位hex>]"
        );
        std::process::exit(2);
    }
    let root = PathBuf::from(&args[1]);
    let out_path = PathBuf::from(&args[2]);
    let mut template: Option<PathBuf> = None;
    // 密钥不在源码中保存：优先 --key，其次环境变量 AKAOGONG_PACK_KEY。
    let mut key_hex = std::env::var("AKAOGONG_PACK_KEY").unwrap_or_default();
    let mut key_id_hex: Option<String> = None;
    let mut from_vault: Option<PathBuf> = None;
    let mut overlay: Option<PathBuf> = None;
    let mut i = 3;
    while i < args.len() {
        if i + 1 >= args.len() {
            i += 1;
            continue;
        }
        match args[i].as_str() {
            "--template" => {
                template = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--from-vault" => {
                from_vault = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--overlay" => {
                overlay = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--key" => {
                key_hex = args[i + 1].trim().to_lowercase();
                i += 2;
            }
            "--key-id" => {
                key_id_hex = Some(args[i + 1].trim().to_lowercase());
                i += 2;
            }
            _ => i += 1,
        }
    }
    let mut key = [0u8; 32];
    if key_hex.len() != 64 || !key_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        eprintln!("缺少有效密钥：请用 --key <64 位十六进制> 或设置环境变量 AKAOGONG_PACK_KEY");
        std::process::exit(2);
    }
    for i in 0..32 {
        key[i] = u8::from_str_radix(&key_hex[i * 2..i * 2 + 2], 16).unwrap();
    }
    let key_id_bytes: Option<[u8; 16]> = match key_id_hex.as_deref() {
        Some(h) if h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()) => {
            let mut id = [0u8; 16];
            for i in 0..16 {
                id[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap();
            }
            Some(id)
        }
        Some(_) => {
            eprintln!("--key-id 必须是 32 位十六进制");
            std::process::exit(2);
        }
        None => None,
    };
    if from_vault.is_none() {
        if !root.is_dir() {
            eprintln!("明文目录不存在: {}", root.display());
            std::process::exit(1);
        }
        if !root.join("vault-manifest.json").exists() {
            eprintln!("目录里没有 vault-manifest.json，不是完整题库目录");
            std::process::exit(1);
        }
    }

    // 容器头：优先复制模板，否则用官方默认。
    let mut header = [0u8; HEADER_LEN];
    header[0..8].copy_from_slice(b"AKVLTENC");
    header[8..10].copy_from_slice(&1u16.to_le_bytes());
    header[10..14].copy_from_slice(&(CHUNK as u32).to_le_bytes());
    let mut reused_header = false;
    if let Some(t) = &template {
        if let Ok(mut f) = File::open(t) {
            let mut th = [0u8; HEADER_LEN];
            if f.read_exact(&mut th).is_ok() && &th[0..8] == b"AKVLTENC" {
                header = th;
                header[14..22].fill(0);
                reused_header = true;
                println!("已复制模板容器头: {}", t.display());
            }
        }
    }
    if let Some(id) = key_id_bytes {
        // 换密钥时 key_id 必须同步改：客户端按 key_id 决定用哪把密钥解密。
        header[54..70].copy_from_slice(&id);
        println!("容器头 key_id → {}", key_id_hex.as_deref().unwrap_or(""));
    }
    if reused_header || from_vault.is_some() {
        // 沿用旧包头的 nonce 前缀会与旧包形成「同 key + 同 nonce」复用，
        // 而新包内容必然与旧包不同；AES-GCM 下这是致命错误，必须重新随机生成。
        let mut p = [0u8; 8];
        rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut p);
        header[70..78].copy_from_slice(&p);
        println!("容器头 nonce 前缀已重新随机生成");
    } else if header[70..78].iter().all(|b| *b == 0) {
        // 生成 nonce 前缀（时间种子即可，只要包内自洽）。
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x5A5A_1234_5678_9ABC);
        header[70..78].copy_from_slice(&seed.to_le_bytes());
    }

    let tmp_zip = out_path.with_extension("zip.tmp");
    println!("1/2 生成 ZIP：{}", tmp_zip.display());
    let mut f = BufWriter::new(File::create(&tmp_zip).expect("创建临时 ZIP 失败"));

    // 源清单：默认遍历明文目录；--from-vault 时直接从旧包按条目读取，
    // 再由 --overlay 目录覆盖同名文件、追加新增文件（避免先解包 14 万个文件）。
    let base: Option<AkVault> = match &from_vault {
        Some(p) => match AkVault::open(p) {
            Ok(v) => Some(v),
            Err(e) => {
                eprintln!("打开源包失败: {e}");
                std::process::exit(1);
            }
        },
        None => None,
    };
    let mut names: Vec<String> = match &base {
        Some(v) => v
            .entry_names()
            .into_iter()
            .filter(|n| !n.ends_with('/'))
            .collect(),
        None => collect_files(&root, &out_path)
            .expect("遍历目录失败")
            .iter()
            .map(|p| p.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect(),
    };
    let overlay_files: Vec<String> = match &overlay {
        Some(d) => collect_files(d, d)
            .map(|v| {
                v.iter()
                    .map(|p| p.strip_prefix(d).unwrap().to_string_lossy().replace('\\', "/"))
                    .collect()
            })
            .unwrap_or_default(),
        None => Vec::new(),
    };
    for n in &overlay_files {
        if !names.iter().any(|x| x == n) {
            println!("  新增条目: {n}");
            names.push(n.clone());
        }
    }
    println!("待打包条目: {}", names.len());

    let mut entries: Vec<EntryRec> = Vec::with_capacity(names.len());
    let mut offset: u64 = 0;
    let mut bump_logged = false;

    for (idx, rel_owned) in names.iter().enumerate() {
        let rel = rel_owned.clone();
        let mut data = match (&base, &overlay) {
            (Some(v), ov) => {
                let op = ov.as_ref().map(|d| d.join(Path::new(rel.as_str())));
                match op.filter(|p| p.is_file()) {
                    Some(p) => std::fs::read(&p).expect("读取覆盖文件失败"),
                    None => match v.read_entry(&rel) {
                        Ok(d) => d,
                        Err(e) => {
                            eprintln!("读取 {rel} 失败: {e}");
                            std::process::exit(1);
                        }
                    },
                }
            }
            (None, _) => std::fs::read(root.join(Path::new(rel.as_str()))).expect("读取文件失败"),
        };

        // 自动递增 content_version，避免客户端命中旧的索引缓存。
        if rel == "vault-manifest.json" {
            if let Ok(mut v) = serde_json::from_slice::<serde_json::Value>(&data) {
                let now = chrono::Local::now();
                let ver = format!("{}.{}.{}.{}", now.format("%Y"), now.format("%m"), now.format("%d"), now.format("%H%M"));
                if let Some(o) = v.as_object_mut() {
                    o.insert("content_version".into(), serde_json::Value::String(ver.clone()));
                    data = serde_json::to_vec(&v).expect("序列化清单失败");
                    println!("   content_version → {ver}");
                    bump_logged = true;
                }
            }
        }

        let mut crc = Crc::new();
        crc.update(&data);
        let crc_sum = crc.sum();

        let name = rel.as_bytes();
        let local_off = offset;
        // 本地头：使用 data descriptor，flag bit3。
        write_u32(&mut f, 0x0403_4b50).unwrap();
        write_u16(&mut f, 45).unwrap();
        write_u16(&mut f, 0x0008).unwrap();
        write_u16(&mut f, 8).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u32(&mut f, 0).unwrap();
        write_u32(&mut f, 0).unwrap();
        write_u32(&mut f, 0).unwrap();
        write_u16(&mut f, name.len() as u16).unwrap();
        write_u16(&mut f, 0).unwrap();
        f.write_all(name).unwrap();
        let mut pos = 30 + name.len() as u64;

        let mut enc = DeflateEncoder::new(
            CountWriter {
                inner: &mut f,
                n: 0,
            },
            Compression::default(),
        );
        enc.write_all(&data).unwrap();
        let cw = enc.finish().unwrap();
        let comp = cw.n;

        // data descriptor
        write_u32(&mut f, 0x0807_4b50).unwrap();
        write_u32(&mut f, crc_sum).unwrap();
        write_u32(&mut f, comp as u32).unwrap();
        write_u32(&mut f, data.len() as u32).unwrap();
        pos += comp + 16;
        offset += pos;

        entries.push(EntryRec {
            name: rel,
            crc: crc_sum,
            comp,
            uncomp: data.len() as u64,
            offset: local_off,
        });

        if (idx + 1) % 2000 == 0 {
            println!("  已写入 {}/{} 个条目", idx + 1, names.len());
        }
    }

    // 中央目录
    let cd_off = f.stream_position().unwrap();
    for e in &entries {
        let name = e.name.as_bytes();
        let mut extra: Vec<u8> = Vec::new();
        let mut comp32 = e.comp as u32;
        let mut uncomp32 = e.uncomp as u32;
        let mut off32 = e.offset as u32;
        let needs = e.comp >= ZIP64_LIMIT || e.uncomp >= ZIP64_LIMIT || e.offset >= ZIP64_LIMIT;
        if needs {
            comp32 = 0xFFFF_FFFF;
            uncomp32 = 0xFFFF_FFFF;
            off32 = 0xFFFF_FFFF;
            extra.extend_from_slice(&1u16.to_le_bytes());
            extra.extend_from_slice(&24u16.to_le_bytes());
            extra.extend_from_slice(&e.uncomp.to_le_bytes());
            extra.extend_from_slice(&e.comp.to_le_bytes());
            extra.extend_from_slice(&e.offset.to_le_bytes());
        }
        write_u32(&mut f, 0x0201_4b50).unwrap();
        write_u16(&mut f, 45).unwrap();
        write_u16(&mut f, 45).unwrap();
        write_u16(&mut f, 0x0008).unwrap();
        write_u16(&mut f, 8).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u32(&mut f, e.crc).unwrap();
        write_u32(&mut f, comp32).unwrap();
        write_u32(&mut f, uncomp32).unwrap();
        write_u16(&mut f, name.len() as u16).unwrap();
        write_u16(&mut f, extra.len() as u16).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u16(&mut f, 0).unwrap();
        write_u32(&mut f, 0).unwrap();
        write_u32(&mut f, off32).unwrap();
        f.write_all(name).unwrap();
        f.write_all(&extra).unwrap();
    }
    let cd_end = f.stream_position().unwrap();
    let cd_size = cd_end - cd_off;

    // ZIP64 EOCD + locator + EOCD
    write_u32(&mut f, 0x0606_4b50).unwrap();
    write_u64(&mut f, 44).unwrap();
    write_u16(&mut f, 45).unwrap();
    write_u16(&mut f, 45).unwrap();
    write_u32(&mut f, 0).unwrap();
    write_u32(&mut f, 0).unwrap();
    write_u64(&mut f, entries.len() as u64).unwrap();
    write_u64(&mut f, entries.len() as u64).unwrap();
    write_u64(&mut f, cd_size).unwrap();
    write_u64(&mut f, cd_off).unwrap();

    write_u32(&mut f, 0x0706_4b50).unwrap();
    write_u32(&mut f, 0).unwrap();
    write_u64(&mut f, cd_end).unwrap();
    write_u32(&mut f, 1).unwrap();

    write_u32(&mut f, 0x0605_4b50).unwrap();
    write_u16(&mut f, 0).unwrap();
    write_u16(&mut f, 0).unwrap();
    write_u16(&mut f, 0xFFFF).unwrap();
    write_u16(&mut f, 0xFFFF).unwrap();
    write_u32(&mut f, 0xFFFF_FFFF).unwrap();
    write_u32(&mut f, 0xFFFF_FFFF).unwrap();
    write_u16(&mut f, 0).unwrap();
    f.flush().unwrap();
    drop(f);

    let plain_size = std::fs::metadata(&tmp_zip).unwrap().len();
    if !bump_logged {
        println!("   注意：未能改写 content_version");
    }
    println!("ZIP 完成：{:.2} GB", plain_size as f64 / 1024.0 / 1024.0 / 1024.0);

    // 2) 分块加密
    println!("2/2 加密写入：{}", out_path.display());
    header[14..22].copy_from_slice(&plain_size.to_le_bytes());
    let chunk_size = u32::from_le_bytes([header[10], header[11], header[12], header[13]]) as u64;
    let mut prefix = [0u8; 8];
    prefix.copy_from_slice(&header[70..78]);

    let mut out = BufWriter::new(File::create(&out_path).expect("创建输出失败"));
    out.write_all(&header).unwrap();
    let mut zin = File::open(&tmp_zip).unwrap();
    zin.seek(SeekFrom::Start(0)).unwrap();
    let cipher = Aes256Gcm::new_from_slice(&key).unwrap();
    let mut idx: u64 = 0;
    let mut buf = vec![0u8; chunk_size as usize];
    loop {
        let mut filled = 0usize;
        while filled < buf.len() {
            let n = zin.read(&mut buf[filled..]).unwrap();
            if n == 0 {
                break;
            }
            filled += n;
        }
        if filled == 0 {
            break;
        }
        let mut nonce = [0u8; 12];
        nonce[0..8].copy_from_slice(&prefix);
        nonce[8..12].copy_from_slice(&(idx as u32).to_be_bytes());
        let mut aad = Vec::with_capacity(HEADER_LEN + 8);
        aad.extend_from_slice(&header);
        aad.extend_from_slice(&idx.to_le_bytes());
        let ct = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &buf[..filled],
                    aad: &aad,
                },
            )
            .expect("加密失败");
        out.write_all(&ct).unwrap();
        idx += 1;
        if idx % 200 == 0 {
            print!(".");
            let _ = std::io::stdout().flush();
        }
    }
    out.flush().unwrap();
    drop(out);
    let _ = std::fs::remove_file(&tmp_zip);
    let final_size = std::fs::metadata(&out_path).unwrap().len();
    println!(
        "\n完成：{}（{:.2} GB，{} 个文件，{} 个加密块）",
        out_path.display(),
        final_size as f64 / 1024.0 / 1024.0 / 1024.0,
        entries.len(),
        idx
    );
}
