//! 把 .akvault 题库包完整解包成 Obsidian 可直接编辑的明文目录。
//!
//! 用法：vault_export <akvault 路径> <输出目录>

use akaogong_desktop_lib::akvault::AkVault;
use std::path::{Component, Path, PathBuf};

/// 只接受相对路径，拒绝绝对路径与 `..`，避免写出目录之外。
fn safe_rel(name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    if p.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::Normal(seg) => out.push(seg),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("用法: vault_export <akvault 路径> <输出目录>");
        std::process::exit(2);
    }
    let src = PathBuf::from(&args[1]);
    let out = PathBuf::from(&args[2]);
    let only: Option<String> = if args.get(3).map(|s| s.as_str()) == Some("--stat") {
        None
    } else if args.get(3).map(|s| s.as_str()) == Some("--only") {
        args.get(4).cloned()
    } else {
        None
    };
    let stat_mode = args.get(3).map(|s| s.as_str()) == Some("--stat");
    let limit: usize = args
        .get(3)
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(usize::MAX);

    let vault = match AkVault::open(&src) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("打开题库失败: {e}");
            std::process::exit(1);
        }
    };

    let names = match only {
        Some(n) => vec![n],
        None => vault.entry_names(),
    };
    println!("题库条目数: {}", names.len());

    // --stat：逐条解密并计算内容指纹，用来核对两个包内容是否完全一致。
    if stat_mode {
        use sha2::{Digest, Sha256};
        let mut total: u64 = 0;
        let mut digest = Sha256::new();
        let mut failed = 0usize;
        for (i, name) in names.iter().enumerate() {
            match vault.read_entry(name) {
                Ok(data) => {
                    let h = Sha256::digest(&data);
                    digest.update(name.as_bytes());
                    digest.update(b"\0");
                    digest.update(&h);
                    digest.update(b"\n");
                    total += data.len() as u64;
                }
                Err(_) => failed += 1,
            }
            if (i + 1) % 20000 == 0 {
                println!("校验进度 {}/{}", i + 1, names.len());
            }
        }
        println!(
            "STAT entries={} failures={} total_bytes={} digest={:x}",
            names.len(),
            failed,
            total,
            digest.finalize()
        );
        return;
    }

    std::fs::create_dir_all(&out).ok();

    let mut written = 0usize;
    let mut skipped = 0usize;
    let mut bytes: u64 = 0;
    for (i, name) in names.iter().enumerate() {
        if name.ends_with('/') {
            continue;
        }
        let rel = match safe_rel(name) {
            Some(r) => r,
            None => {
                skipped += 1;
                continue;
            }
        };
        match vault.extract_to(name, &out.join(rel)) {
            Ok(n) => {
                written += 1;
                bytes += n;
            }
            Err(e) => {
                skipped += 1;
                eprintln!("失败 {name}: {e}");
            }
        }
        if (i + 1) % 500 == 0 {
            println!("进度 {}/{}", i + 1, names.len());
        }
        if written >= limit {
            println!("达到上限 {limit}，提前结束");
            break;
        }
    }

    println!(
        "完成：写出 {written} 个文件（{:.2} GB），跳过 {skipped} 个，输出目录 {}",
        bytes as f64 / 1024.0 / 1024.0 / 1024.0,
        out.display()
    );
}
