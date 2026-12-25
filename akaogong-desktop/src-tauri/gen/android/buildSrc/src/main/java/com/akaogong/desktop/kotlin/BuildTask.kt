import java.io.File
import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.TaskAction

/**
 * 把 cargo 已经产出的动态库复制进 jniLibs。
 *
 * 原版实现会调用 `tauri android android-studio-script`，该命令用符号链接把
 * `target/<triple>/<profile>/libakaogong_desktop_lib.so` 链接到 jniLibs，
 * 而 Windows 未开启开发者模式时创建符号链接会被拒绝（需要管理员权限）。
 * 这里改成普通文件复制：cargo 构建由外部脚本完成，Gradle 只负责打包。
 */
abstract class BuildTask : DefaultTask() {
    @Input
    var rootDirRel: String? = null
    @Input
    var projectDir: String? = null
    @Input
    var target: String? = null
    @Input
    var release: Boolean? = null

    @TaskAction
    fun assemble() {
        val rootDirRel = rootDirRel ?: throw GradleException("rootDirRel cannot be null")
        val target = target ?: throw GradleException("target cannot be null")
        val release = release ?: throw GradleException("release cannot be null")

        val triple = when (target) {
            "aarch64" -> "aarch64-linux-android"
            "armv7" -> "armv7-linux-androideabi"
            "i686" -> "i686-linux-android"
            "x86_64" -> "x86_64-linux-android"
            else -> throw GradleException("unknown target: $target")
        }
        val abi = when (target) {
            "aarch64" -> "arm64-v8a"
            "armv7" -> "armeabi-v7a"
            "i686" -> "x86"
            else -> "x86_64"
        }
        val profile = if (release) "release" else "debug"

        val src = File(File(projectDir, rootDirRel), "target/$triple/$profile/libakaogong_desktop_lib.so")
        if (!src.exists()) {
            throw GradleException(
                "prebuilt library not found: $src\n" +
                    "run `tauri android build` (cargo part) or `cargo build --target $triple --lib --features tauri/custom-protocol` first"
            )
        }

        val destDir = File(projectDir, "src/main/jniLibs/$abi")
        destDir.mkdirs()
        val dest = File(destDir, "libakaogong_desktop_lib.so")
        src.copyTo(dest, overwrite = true)
        logger.lifecycle("copied $src -> $dest")
    }
}
