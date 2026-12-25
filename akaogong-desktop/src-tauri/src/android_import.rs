//! Android 端把系统文件选择器（SAF）返回的 `content://` URI 落成本地文件。
//!
//! Tauri 的对话框插件在 Android 上返回的是 `content://com.android.providers...`
//! 这样的 URI，Rust 的 `std::fs` 打不开它；而题库是 4 MiB 分块的随机访问容器，
//! 必须拿到真实文件才能按偏移解密。这里的做法是通过 JNI 调 ContentResolver
//! 把整包按流复制到应用私有目录，再交给 `vault_index` 按普通路径打开。

use jni::objects::{JObject, JValue};
use jni::JavaVM;
use std::io::Write;
use std::path::Path;

fn jerr<E: std::fmt::Display>(stage: &str, e: E) -> String {
    format!("读取所选文件失败（{stage}）：{e}")
}

/// 把 `content://` URI 指向的文件复制到 `dest`，返回写入的字节数。
pub fn copy_content_uri(uri: &str, dest: &Path) -> Result<u64, String> {
    if dest.exists() {
        // 先删旧包，避免导入大文件时空间翻倍
        let _ = std::fs::remove_file(dest);
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| jerr("创建目录", e))?;
    }

    let ctx = ndk_context::android_context();
    // SAFETY: Tauri 在 Android 上初始化 WebView 后这两个指针始终有效。
    let vm = unsafe { JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| jerr("获取 JVM", e))?;
    let mut env = vm.attach_current_thread().map_err(|e| jerr("attach 线程", e))?;

    let activity = unsafe { JObject::from_raw(ctx.context().cast()) };
    let resolver = env
        .call_method(
            &activity,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )
        .and_then(|v| v.l())
        .map_err(|e| jerr("getContentResolver", e))?;

    let uri_string = env
        .new_string(uri)
        .map_err(|e| jerr("new_string", e))?;
    let uri_cls = env
        .find_class("android/net/Uri")
        .map_err(|e| jerr("find Uri", e))?;
    let parsed = env
        .call_static_method(
            &uri_cls,
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&uri_string)],
        )
        .and_then(|v| v.l())
        .map_err(|e| jerr("Uri.parse", e))?;

    let stream = env
        .call_method(
            &resolver,
            "openInputStream",
            "(Landroid/net/Uri;)Ljava/io/InputStream;",
            &[JValue::Object(&parsed)],
        )
        .and_then(|v| v.l())
        .map_err(|e| jerr("openInputStream", e))?;
    if stream.is_null() {
        return Err("读取所选文件失败：系统没有返回可读的数据流".to_string());
    }

    const CHUNK: usize = 4 * 1024 * 1024;
    let jbuf = env
        .new_byte_array(CHUNK as i32)
        .map_err(|e| jerr("分配缓冲区", e))?;
    let mut buf = vec![0i8; CHUNK];
    let mut out = std::fs::File::create(dest).map_err(|e| jerr("创建目标文件", e))?;
    let mut total: u64 = 0;

    loop {
        let n = env
            .call_method(&stream, "read", "([B)I", &[JValue::Object(&jbuf)])
            .and_then(|v| v.i())
            .map_err(|e| jerr("读取数据流", e))?;
        if n < 0 {
            break;
        }
        if n == 0 {
            continue;
        }
        let n = n as usize;
        env.get_byte_array_region(&jbuf, 0, &mut buf[..n])
            .map_err(|e| jerr("拷贝缓冲区", e))?;
        // SAFETY: i8 与 u8 布局一致，只读转换。
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n) };
        out.write_all(bytes).map_err(|e| jerr("写入目标文件", e))?;
        total += n as u64;
        if total % (256 * 1024 * 1024) < n as u64 {
            log::info!("正在导入题库：已复制 {} MB", total / 1024 / 1024);
        }
    }

    out.flush().map_err(|e| jerr("刷新文件", e))?;
    drop(out);
    let _ = env.call_method(&stream, "close", "()V", &[]);

    if total == 0 {
        let _ = std::fs::remove_file(dest);
        return Err("读取所选文件失败：文件内容为空".to_string());
    }
    Ok(total)
}
