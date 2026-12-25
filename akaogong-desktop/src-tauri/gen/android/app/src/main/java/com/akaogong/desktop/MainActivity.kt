package com.akaogong.desktop

import android.os.Bundle
import androidx.activity.enableEdgeToEdge
import java.io.File

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    seedPocVault()
    super.onCreate(savedInstanceState)
  }

  /**
   * PoC：首次启动（或内置题库版本变化时）把 assets 里的题库分片复制到应用私有目录，
   * Rust 侧启动时会优先打开 `<dataDir>/poc.akvault`。
   * 必须在 super.onCreate 之前完成，否则 Rust 初始化时文件还不存在。
   */
  private fun seedPocVault() {
    val dest = File(dataDir, "poc.akvault")
    val marker = File(dataDir, "poc.version")
    if (dest.length() > 0 && marker.exists() && marker.readText().trim() == POC_VERSION) return
    try {
      assets.open("poc.akvault").use { input ->
        dest.outputStream().use { output -> input.copyTo(output) }
      }
      marker.writeText(POC_VERSION)
    } catch (e: Exception) {
      android.util.Log.e("akaogong", "seed poc vault failed", e)
    }
  }

  private companion object {
    // 内置题库版本号：换分片时同步修改，触发重新复制
    const val POC_VERSION = "anhui-full-2026-11-24"
  }
}
