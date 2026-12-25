//! 整库换钥：直接把 .akvault 的内容密钥从旧钥换成新钥，不落地明文。
//!
//! 用法：
//!   vault_rekey <源.akvault> <输出.akvault> --old-key <64位hex>
//!               --new-key <64位hex> --key-id <32位hex>
//!
//! 逐块解密（旧钥）→ 重新加密（新钥），并按新容器头重算 AAD 与 nonce，
//! 因此除了 key_id / nonce 前缀与密文，其余容器信息（chunk size、明文长度、
//! field A/B）与内容完全保持不变。

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use akaogong_desktop_lib::akvault::HEADER_LEN;
use std::fs::File;
use std::io::{BufWriter, Read, Write};
use std::path::PathBuf;

fn hex32(text: &str) -> Option<[u8; 32]> {
    let t = text.trim().to_lowercase();
    if t.len() != 64 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut k = [0u8; 32];
    for i in 0..32 {
        k[i] = u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(k)
}

fn hex16(text: &str) -> Option<[u8; 16]> {
    let t = text.trim().to_lowercase();
    if t.len() != 32 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut k = [0u8; 16];
    for i in 0..16 {
        k[i] = u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(k)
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        eprintln!(
            "用法: vault_rekey <源.akvault> <输出.akvault> --old-key <hex> --new-key <hex> --key-id <hex>"
        );
        std::process::exit(2);
    }
    let src = PathBuf::from(&args[1]);
    let out = PathBuf::from(&args[2]);
    let mut old_key = None;
    let mut new_key = None;
    let mut key_id = None;
    let mut i = 3;
    while i + 1 < args.len() {
        match args[i].as_str() {
            "--old-key" => old_key = hex32(&args[i + 1]),
            "--new-key" => new_key = hex32(&args[i + 1]),
            "--key-id" => key_id = hex16(&args[i + 1]),
            _ => {}
        }
        i += 2;
    }
    let (Some(old_key), Some(new_key), Some(key_id)) = (old_key, new_key, key_id) else {
        eprintln!("参数错误：--old-key 需 64 位 hex，--new-key 需 64 位 hex，--key-id 需 32 位 hex");
        std::process::exit(2);
    };

    let mut zin = File::open(&src).expect("打开源题库失败");
    let mut header = [0u8; HEADER_LEN];
    zin.read_exact(&mut header).expect("读取容器头失败");
    if &header[0..8] != b"AKVLTENC" {
        eprintln!("不是有效的 .akvault 题库");
        std::process::exit(1);
    }
    let chunk_size = u32le(&header, 10) as u64;
    let plain_size = u64le(&header, 14);
    if chunk_size == 0 || plain_size == 0 {
        eprintln!("容器头信息无效");
        std::process::exit(1);
    }

    // 新容器头：换 key_id，并刷新 nonce 前缀
    let mut new_header = header;
    new_header[54..70].copy_from_slice(&key_id);
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x5A5A_1234_5678_9ABC);
    new_header[70..78].copy_from_slice(&seed.to_le_bytes());

    let old_cipher = Aes256Gcm::new_from_slice(&old_key).unwrap();
    let new_cipher = Aes256Gcm::new_from_slice(&new_key).unwrap();

    let mut out_file = BufWriter::new(File::create(&out).expect("创建输出失败"));
    out_file.write_all(&new_header).unwrap();

    let total_chunks = (plain_size + chunk_size - 1) / chunk_size;
    let mut idx: u64 = 0;
    while idx < total_chunks {
        let plain_len = std::cmp::min(chunk_size, plain_size - idx * chunk_size);
        let mut ct = vec![0u8; plain_len as usize + 16];
        zin.read_exact(&mut ct).expect("读取数据块失败");

        let mut old_nonce = [0u8; 12];
        old_nonce[0..8].copy_from_slice(&header[70..78]);
        old_nonce[8..12].copy_from_slice(&(idx as u32).to_be_bytes());
        let mut old_aad = Vec::with_capacity(HEADER_LEN + 8);
        old_aad.extend_from_slice(&header);
        old_aad.extend_from_slice(&idx.to_le_bytes());
        let pt = old_cipher
            .decrypt(
                Nonce::from_slice(&old_nonce),
                Payload {
                    msg: &ct,
                    aad: &old_aad,
                },
            )
            .unwrap_or_else(|_| {
                eprintln!("第 {idx} 块用旧密钥解密失败，密钥不正确？");
                std::process::exit(1);
            });

        let mut new_nonce = [0u8; 12];
        new_nonce[0..8].copy_from_slice(&new_header[70..78]);
        new_nonce[8..12].copy_from_slice(&(idx as u32).to_be_bytes());
        let mut new_aad = Vec::with_capacity(HEADER_LEN + 8);
        new_aad.extend_from_slice(&new_header);
        new_aad.extend_from_slice(&idx.to_le_bytes());
        let new_ct = new_cipher
            .encrypt(
                Nonce::from_slice(&new_nonce),
                Payload {
                    msg: &pt,
                    aad: &new_aad,
                },
            )
            .expect("加密失败");
        out_file.write_all(&new_ct).unwrap();

        idx += 1;
        if idx % 100 == 0 || idx == total_chunks {
            println!("  已换钥 {idx}/{total_chunks} 块");
        }
    }
    out_file.flush().unwrap();
    drop(out_file);
    println!(
        "完成：{}（{:.2} GB，key_id={}）",
        out.display(),
        std::fs::metadata(&out).unwrap().len() as f64 / 1024.0 / 1024.0 / 1024.0,
        key_id.iter().map(|b| format!("{b:02x}")).collect::<String>()
    );
}
