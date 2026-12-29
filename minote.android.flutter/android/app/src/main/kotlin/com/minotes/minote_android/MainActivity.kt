package com.minotes.minote_android

import android.content.ContentValues
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.util.AtomicFile
import android.view.WindowManager
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

class MainActivity : FlutterActivity() {
    companion object {
        private const val MAX_INTENT_IMPORT_BYTES = 128L * 1024 * 1024
    }

    private val channelName = "com.minotes.android/native"
    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val prefsExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())
    private var methodChannel: MethodChannel? = null

    @Volatile
    private var pendingImportPath: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIncomingIntent(intent, notifyFlutter = false)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val channel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, channelName)
        methodChannel = channel
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "getInitialImportPath" -> {
                    val path = pendingImportPath
                    pendingImportPath = null
                    result.success(path)
                }

                "setKeepScreenOn" -> {
                    val enabled = call.argument<Boolean>("enabled") ?: false
                    runOnUiThread {
                        if (enabled) {
                            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                        } else {
                            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                        }
                    }
                    result.success(true)
                }

                "saveToDownloads" -> {
                    val srcPath = call.argument<String>("srcPath")
                    val displayName = call.argument<String>("displayName")
                    val mimeType = call.argument<String>("mimeType") ?: "application/octet-stream"
                    if (srcPath.isNullOrBlank() || displayName.isNullOrBlank()) {
                        result.error("INVALID_ARGS", "Missing srcPath or displayName", null)
                        return@setMethodCallHandler
                    }
                    ioExecutor.execute {
                        try {
                            val saved = saveFileToDownloads(srcPath, displayName, mimeType)
                            mainHandler.post { result.success(saved) }
                        } catch (e: Exception) {
                            mainHandler.post {
                                result.error("SAVE_FAILED", e.message ?: "Save failed", null)
                            }
                        }
                    }
                }

                "readUiPrefs" -> {
                    val dataDir = call.argument<String>("dataDir")
                    if (dataDir.isNullOrBlank()) {
                        result.error("INVALID_ARGS", "Missing dataDir", null)
                        return@setMethodCallHandler
                    }
                    prefsExecutor.execute {
                        try {
                            val raw = readUiPrefs(dataDir)
                            mainHandler.post { result.success(raw) }
                        } catch (e: SecurityException) {
                            mainHandler.post {
                                result.error("INVALID_PATH", e.message ?: "Invalid UI prefs path", null)
                            }
                        } catch (e: Exception) {
                            mainHandler.post {
                                result.error("READ_FAILED", e.message ?: "Failed to read UI prefs", null)
                            }
                        }
                    }
                }

                "writeUiPrefs" -> {
                    val dataDir = call.argument<String>("dataDir")
                    val payload = call.argument<String>("payload")
                    if (dataDir.isNullOrBlank() || payload.isNullOrBlank() || payload.length < 2) {
                        result.error("INVALID_ARGS", "Missing dataDir or payload", null)
                        return@setMethodCallHandler
                    }
                    prefsExecutor.execute {
                        try {
                            writeUiPrefs(dataDir, payload)
                            mainHandler.post { result.success(true) }
                        } catch (e: SecurityException) {
                            mainHandler.post {
                                result.error("INVALID_PATH", e.message ?: "Invalid UI prefs path", null)
                            }
                        } catch (e: Exception) {
                            mainHandler.post {
                                result.error("WRITE_FAILED", e.message ?: "Failed to write UI prefs", null)
                            }
                        }
                    }
                }

                else -> result.notImplemented()
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent, notifyFlutter = true)
    }

    override fun onDestroy() {
        ioExecutor.shutdown()
        prefsExecutor.shutdown()
        try {
            prefsExecutor.awaitTermination(1500, TimeUnit.MILLISECONDS)
            ioExecutor.awaitTermination(1500, TimeUnit.MILLISECONDS)
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
        }
        super.onDestroy()
    }

    private fun handleIncomingIntent(intent: Intent?, notifyFlutter: Boolean) {
        if (intent == null || intent.action != Intent.ACTION_VIEW) return
        val uri = intent.data ?: return
        ioExecutor.execute {
            val localPath = copyUriToImportCache(uri) ?: return@execute
            mainHandler.post {
                val ch = methodChannel
                if (notifyFlutter && ch != null) {
                    ch.invokeMethod("onImportFile", localPath)
                } else {
                    pendingImportPath = localPath
                }
            }
        }
    }

    private fun sanitizeFileName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
        val cleaned = base.replace(Regex("[\\\\/:*?\"<>|\\u0000-\\u001F]"), "_").trim()
        return if (cleaned.isEmpty()) "imported.pdf" else cleaned
    }

    private fun resolveDisplayName(uri: Uri): String {
        if (uri.scheme == "content") {
            try {
                contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                    ?.use { cursor ->
                        if (cursor.moveToFirst()) {
                            val name = cursor.getString(0)
                            if (!name.isNullOrBlank()) return sanitizeFileName(name)
                        }
                    }
            } catch (_: Exception) {
            }
        }
        val seg = uri.lastPathSegment
        if (!seg.isNullOrBlank()) return sanitizeFileName(seg)
        val mime = contentResolver.getType(uri)?.lowercase(Locale.ROOT)
        return if (mime == "application/pdf") "imported.pdf" else "imported.minote"
    }

    private fun copyUriToImportCache(uri: Uri): String? {
        var outFile: File? = null
        return try {
            val name = resolveDisplayName(uri)
            val ext = name.substringAfterLast('.', "").lowercase(Locale.ROOT)
            val safeName = if (ext == "pdf" || ext == "minote") {
                name
            } else {
                val mime = contentResolver.getType(uri)?.lowercase(Locale.ROOT)
                if (mime == "application/pdf") "$name.pdf" else "$name.minote"
            }
            val dir = File(cacheDir, "minote_intents")
            if (!dir.exists()) dir.mkdirs()
            val target = File(dir, "${System.currentTimeMillis()}_$safeName")
            outFile = target
            var exceededLimit = false
            val buffer = ByteArray(32 * 1024)
            contentResolver.openInputStream(uri)?.use { input ->
                FileOutputStream(target).use { output ->
                    var totalBytes = 0L
                    while (true) {
                        val read = input.read(buffer)
                        if (read < 0) break
                        totalBytes += read
                        if (totalBytes > MAX_INTENT_IMPORT_BYTES) {
                            exceededLimit = true
                            break
                        }
                        output.write(buffer, 0, read)
                    }
                    if (!exceededLimit) {
                        output.flush()
                    }
                }
            } ?: return null
            if (exceededLimit || target.length() == 0L) {
                target.delete()
                return null
            }
            target.absolutePath
        } catch (_: Exception) {
            outFile?.delete()
            null
        }
    }

    private fun saveFileToDownloads(srcPath: String, displayName: String, mimeType: String): String {
        val exportsRoot = File(cacheDir, "minote_exports").canonicalFile
        val src = File(srcPath).canonicalFile
        val allowedPrefix = exportsRoot.path.let {
            if (it.endsWith(File.separator)) it else it + File.separator
        }
        if (!src.path.startsWith(allowedPrefix)) {
            throw SecurityException("INVALID_SRC_PATH")
        }
        if (!src.exists() || !src.isFile) {
            throw IllegalArgumentException("Source file not found: $srcPath")
        }
        val safeName = sanitizeFileName(displayName)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, safeName)
                put(MediaStore.Downloads.MIME_TYPE, mimeType)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/MiNotes")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val resolver = contentResolver
            val itemUri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: throw IllegalStateException("Unable to create Downloads entry")
            try {
                resolver.openOutputStream(itemUri)?.use { out ->
                    FileInputStream(src).use { input ->
                        input.copyTo(out, bufferSize = 32 * 1024)
                        out.flush()
                    }
                } ?: throw IllegalStateException("Unable to open Downloads output stream")
                val done = ContentValues().apply {
                    put(MediaStore.Downloads.IS_PENDING, 0)
                }
                resolver.update(itemUri, done, null, null)
                return "Downloads/MiNotes/$safeName"
            } catch (e: Exception) {
                resolver.delete(itemUri, null, null)
                throw e
            }
        }
        val baseDir = getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS) ?: filesDir
        val targetDir = File(baseDir, "MiNotes")
        if (!targetDir.exists()) targetDir.mkdirs()
        val dst = File(targetDir, safeName)
        FileInputStream(src).use { input ->
            FileOutputStream(dst).use { out ->
                input.copyTo(out, bufferSize = 32 * 1024)
                out.flush()
            }
        }
        return dst.absolutePath
    }

    private fun resolveUiPrefsFile(dataDir: String, createDir: Boolean): File {
        val dir = File(dataDir).canonicalFile
        val allowedRoots = listOfNotNull(
            filesDir?.canonicalPath,
            File(applicationInfo.dataDir, "app_flutter").canonicalPath,
        )
        val allowed = allowedRoots.any { root ->
            dir.path == root || dir.path.startsWith(root + File.separator)
        }
        if (!allowed) {
            throw SecurityException("UI prefs path outside app storage")
        }
        if (createDir && !dir.exists() && !dir.mkdirs()) {
            throw IllegalStateException("Unable to create UI prefs directory")
        }
        val target = File(dir, "android_ui.json").canonicalFile
        if (target.parentFile?.path != dir.path) {
            throw SecurityException("Invalid UI prefs target path")
        }
        return target
    }

    private fun readUiPrefs(dataDir: String): String? {
        val target = resolveUiPrefsFile(dataDir, createDir = false)
        val backup = File("${target.path}.bak")
        if (!target.exists() && !backup.exists()) {
            return null
        }
        val atomic = AtomicFile(target)
        val bytes = atomic.readFully()
        return String(bytes, Charsets.UTF_8)
    }

    private fun writeUiPrefs(dataDir: String, payload: String) {
        val target = resolveUiPrefsFile(dataDir, createDir = true)
        val atomic = AtomicFile(target)
        var stream: FileOutputStream? = null
        try {
            stream = atomic.startWrite()
            stream.write(payload.toByteArray(Charsets.UTF_8))
            atomic.finishWrite(stream)
        } catch (e: Exception) {
            if (stream != null) {
                atomic.failWrite(stream)
            }
            throw e
        }
    }
}
