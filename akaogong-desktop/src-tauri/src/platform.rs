//! 跨平台适配层。
//!
//! 业务代码只调用这里的函数，平台差异（Windows / macOS / Linux）收敛在本文件。
//! Windows 分支保持既有行为不变，macOS 分支给出等价实现。

use std::path::PathBuf;
use std::process::Command;

// ─── 可执行文件名 ─────────────────────────────────────────────────────

/// 拼接带平台后缀的可执行名：Windows 为 `node.exe`，其他平台为 `node`。
pub fn exe(stem: &str) -> String {
    if cfg!(windows) {
        format!("{stem}.exe")
    } else {
        stem.to_string()
    }
}

/// 判断文件名是否为该 stem 的可执行文件（兼容带/不带后缀）。
pub fn is_exe_of(name: &str, stem: &str) -> bool {
    name == stem || name == format!("{stem}.exe")
}

// ─── 数据目录 ────────────────────────────────────────────────────────

/// 本地数据目录（对应 Windows 的 `%LOCALAPPDATA%`）。
/// macOS 为 `~/Library/Application Support`，Linux 为 `~/.local/share`。
pub fn data_local_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var("LOCALAPPDATA").ok().map(PathBuf::from)
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var("HOME")
            .ok()
            .map(|h| PathBuf::from(h).join("Library").join("Application Support"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var("XDG_DATA_HOME")
            .ok()
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var("HOME")
                    .ok()
                    .map(|h| PathBuf::from(h).join(".local").join("share"))
            })
    }
}

/// 漫游数据目录（对应 Windows 的 `%APPDATA%`）。
/// macOS 与 Linux 与本地数据目录同源。
pub fn data_roaming_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var("APPDATA").ok().map(PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        data_local_dir()
    }
}

// ─── 进程控制 ────────────────────────────────────────────────────────

/// 隐藏子进程控制台窗口。Windows 设置 CREATE_NO_WINDOW，其他平台无操作。
pub fn hide_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// 按进程名判断是否在运行（不含路径与后缀差异）。
pub fn process_running(name: &str) -> bool {
    #[cfg(windows)]
    {
        let filter = format!("IMAGENAME eq {}", exe(name));
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &filter, "/NH"]);
        hide_window(&mut cmd)
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .to_lowercase()
                    .contains(&name.to_lowercase())
            })
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("pgrep");
        cmd.args(["-x", name]);
        hide_window(&mut cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// 进程启动时间（Unix 毫秒）。取不到时返回 None。
pub fn process_started_ms(name: &str) -> Option<i64> {
    #[cfg(windows)]
    {
        let script = format!(
            "$p = Get-Process -Name {name} -ErrorAction SilentlyContinue | Sort-Object StartTime | Select-Object -First 1; \
             if ($p) {{ [int64](([datetimeoffset]$p.StartTime).ToUnixTimeMilliseconds()) }}"
        );
        let mut cmd = Command::new("powershell");
        cmd.args(["-NoProfile", "-NonInteractive", "-Command", &script]);
        let out = hide_window(&mut cmd).output().ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse::<i64>().ok()
    }
    #[cfg(not(windows))]
    {
        // 用 etime（已运行时长）反推启动时刻，避免解析本地化日期字符串。
        let mut pg = Command::new("pgrep");
        pg.args(["-x", name]);
        let pid = String::from_utf8_lossy(&hide_window(&mut pg).output().ok()?.stdout)
            .lines()
            .next()?
            .trim()
            .to_string();
        if pid.is_empty() {
            return None;
        }
        let mut ps = Command::new("ps");
        ps.args(["-p", &pid, "-o", "etimes="]);
        let secs = String::from_utf8_lossy(&hide_window(&mut ps).output().ok()?.stdout)
            .trim()
            .parse::<i64>()
            .ok()?;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis() as i64;
        Some(now - secs * 1000)
    }
}

/// 结束指定名称的全部进程。
pub fn kill_process(name: &str) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/IM", &exe(name)]);
        hide_window(&mut cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("pkill");
        cmd.args(["-x", name]);
        hide_window(&mut cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// 结束指定 pid 的进程（Windows 连带子进程）。
pub fn kill_pid(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/F", "/T", "/PID", &pid.to_string()]);
        hide_window(&mut cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("kill");
        cmd.args(["-9", &pid.to_string()]);
        hide_window(&mut cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// 指定 pid 正在监听的 TCP 端口。
pub fn listening_port_of_pid(pid: u32) -> Option<u16> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("netstat");
        cmd.args(["-ano"]);
        let out = hide_window(&mut cmd).output().ok()?;
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let trimmed = line.trim();
            if !trimmed.contains("LISTENING") {
                continue;
            }
            let mut parts = trimmed.split_whitespace();
            let _proto = parts.next()?;
            let local = parts.next()?;
            if parts.next().is_none() || parts.next().is_none() {
                continue;
            }
            let owner = parts.next()?;
            if owner.parse::<u32>().ok() != Some(pid) {
                continue;
            }
            if let Some(port) = local.rsplit(':').next().and_then(|p| p.parse::<u16>().ok()) {
                return Some(port);
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("lsof");
        // 必须带 -a 才让 -p 与 -i 取交集；否则会把其他进程的 LISTEN 端口或该进程的外连端口也列出来
        cmd.args(["-nP", "-a", "-p", &pid.to_string(), "-iTCP", "-sTCP:LISTEN"]);
        let out = hide_window(&mut cmd).output().ok()?;
        for line in String::from_utf8_lossy(&out.stdout).lines().skip(1) {
            // 形如：node 1234 user 20u IPv4 0x... 0t0 TCP 127.0.0.1:18789 (LISTEN)
            if !line.contains("(LISTEN)") {
                continue;
            }
            let fields: Vec<&str> = line.split_whitespace().collect();
            let Some(pos) = fields.iter().position(|f| *f == "(LISTEN)") else {
                continue;
            };
            if pos == 0 {
                continue;
            }
            if let Some(port) = fields[pos - 1]
                .rsplit(':')
                .next()
                .and_then(|p| p.parse::<u16>().ok())
            {
                return Some(port);
            }
        }
        None
    }
}

/// 指定 pid 的进程是否存活。
pub fn pid_alive(pid: u32) -> bool {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        hide_window(&mut cmd)
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split_whitespace()
                    .any(|w| w == pid.to_string())
            })
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("kill");
        cmd.args(["-0", &pid.to_string()]);
        hide_window(&mut cmd)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
}

/// 监听指定端口的进程 pid 列表。
pub fn pids_listening_on(port: u16) -> Vec<u32> {
    let mut out = Vec::new();
    #[cfg(windows)]
    {
        let needle = format!(":{port}");
        let mut cmd = Command::new("netstat");
        cmd.args(["-ano"]);
        if let Ok(o) = hide_window(&mut cmd).output() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                let low = line.to_lowercase();
                let listening = low.contains("listen") || low.contains("侦听") || low.contains("监听");
                if !listening || !line.contains(&needle) {
                    continue;
                }
                if let Some(pid) = line.split_whitespace().last().and_then(|p| p.parse::<u32>().ok()) {
                    if pid > 0 && !out.contains(&pid) {
                        out.push(pid);
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("lsof");
        // -t 只输出 PID；-iTCP:<port> 精确定位到指定端口，避免多个 -i 条件并集把全部监听进程列出来
        cmd.args(["-nP", "-t", &format!("-iTCP:{port}"), "-sTCP:LISTEN"]);
        if let Ok(o) = hide_window(&mut cmd).output() {
            for line in String::from_utf8_lossy(&o.stdout).lines() {
                if let Ok(pid) = line.trim().parse::<u32>() {
                    if !out.contains(&pid) {
                        out.push(pid);
                    }
                }
            }
        }
    }
    out
}

// ─── 外部程序 ────────────────────────────────────────────────────────

/// 用系统默认浏览器打开链接。
pub fn open_external(url: &str) -> bool {
    #[cfg(windows)]
    {
        // explorer.exe 会原样透传参数，不像 cmd/rundll32 那样把 `&` 当命令分隔符。
        let mut cmd = Command::new("explorer.exe");
        cmd.arg(url);
        hide_window(&mut cmd)
            .spawn()
            .map(|_| true)
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let mut cmd = Command::new("open");
        cmd.arg(url);
        hide_window(&mut cmd)
            .spawn()
            .map(|_| true)
            .unwrap_or(false)
    }
}

/// 用指定可执行文件打开 URL（如 Obsidian 自定义协议）。
pub fn open_with_exe(exe_path: &std::path::Path, url: &str) -> bool {
    let mut cmd = Command::new(exe_path);
    cmd.arg(url);
    hide_window(&mut cmd).spawn().map(|_| true).unwrap_or(false)
}

/// 定位 Obsidian 可执行文件。
pub fn find_obsidian() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let roots = [
            r"HKCU\Software\Classes\obsidian\shell\open\command",
            r"HKLM\Software\Classes\obsidian\shell\open\command",
        ];
        for root in roots {
            let mut cmd = Command::new("reg");
            cmd.args(["query", root, "/ve"]);
            let Ok(out) = hide_window(&mut cmd).output() else {
                continue;
            };
            let text = String::from_utf8_lossy(&out.stdout).to_string();
            if let Some(p) = extract_windows_exe_path(&text, "obsidian.exe") {
                let path = PathBuf::from(p);
                if path.is_file() {
                    return Some(path);
                }
            }
        }
        // 常见安装位置兜底。
        for base in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            let Ok(dir) = std::env::var(base) else { continue };
            let candidate = PathBuf::from(dir).join("Obsidian").join("Obsidian.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        let candidates = [
            PathBuf::from("/Applications/Obsidian.app/Contents/MacOS/Obsidian"),
            std::env::var("HOME")
                .map(|h| {
                    PathBuf::from(h)
                        .join("Applications")
                        .join("Obsidian.app")
                        .join("Contents")
                        .join("MacOS")
                        .join("Obsidian")
                })
                .unwrap_or_default(),
        ];
        candidates.into_iter().find(|p| p.is_file())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let mut cmd = Command::new("which");
        cmd.arg("obsidian");
        let out = hide_window(&mut cmd).output().ok()?;
        let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if p.is_empty() {
            None
        } else {
            Some(PathBuf::from(p))
        }
    }
}

/// 从 `reg query` 输出里截出可执行文件绝对路径。
#[cfg(windows)]
fn extract_windows_exe_path(text: &str, exe_name: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let at = lower.find(exe_name)?;
    let start = text[..at].rfind('"').map(|i| i + 1).unwrap_or_else(|| {
        text[..at]
            .rfind(|c: char| c.is_whitespace())
            .map(|i| i + 1)
            .unwrap_or(0)
    });
    let end = at + exe_name.len();
    Some(text[start..end].trim().to_string())
}

// ─── 路径比较 ────────────────────────────────────────────────────────

/// 规范化路径用于比较（分隔符与大小写）。
pub fn normalize_path(s: &str) -> String {
    let unified = s.replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// 两个路径是否指向同一位置。
pub fn same_path(a: &str, b: &str) -> bool {
    normalize_path(a) == normalize_path(b)
}
