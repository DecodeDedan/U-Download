package com.udownload.engine

import android.Manifest
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.PackageManager
import android.media.MediaScannerConnection
import android.os.Build
import android.os.Environment
import android.util.Log
import android.webkit.MimeTypeMap
import android.webkit.WebView
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.concurrent.Callable
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.Future

@InvokeArg
class SubscribeArgs {
    lateinit var channel: Channel
}

@InvokeArg
class ExecuteArgs {
    lateinit var jobId: String
    var args: Array<String> = arrayOf()
    var mergeStderr: Boolean = true
}

@InvokeArg
class JobArgs {
    lateinit var jobId: String
}

@InvokeArg
class PathArgs {
    lateinit var path: String
}

/**
 * The Android half of the Rust job queue: the share sheet, storage, the
 * foreground service, and [MediaEngine], which differs per edition.
 *
 * Tauri runs these commands on the main thread, so everything that touches
 * the engine is handed to [executor]; the Rust caller is a worker thread that
 * blocks until the invoke resolves.
 */
@TauriPlugin
class EnginePlugin(private val activity: Activity) : Plugin(activity) {
    private val executor: ExecutorService = Executors.newCachedThreadPool()
    private val context get() = activity.applicationContext

    private val media by lazy { MediaEngine(context) }
    private lateinit var ready: Future<Unit>

    @Volatile private var channel: Channel? = null
    @Volatile private var pendingShare: String? = null

    /** True once the frontend has pulled the cold-start share; later shares are pushed. */
    @Volatile private var webviewListening = false

    override fun load(webView: WebView) {
        ready = executor.submit(Callable { media.prepare() })
        requestLegacyStorageIfNeeded()
        // Cold start from the share sheet: the intent that launched us.
        handleShare(activity.intent)
    }

    override fun onNewIntent(intent: Intent) {
        handleShare(intent)
    }

    private fun handleShare(intent: Intent?) {
        if (intent?.action != Intent.ACTION_SEND) return
        val text = intent.getStringExtra(Intent.EXTRA_TEXT)?.takeIf { it.isNotBlank() } ?: return
        // Consumed so a configuration change cannot replay the same share.
        intent.removeExtra(Intent.EXTRA_TEXT)
        // Before the frontend has asked once, a pushed event would arrive
        // ahead of its listener and be lost; it pulls via takeSharedText.
        val sink = channel
        if (sink != null && webviewListening) {
            sink.send(JSObject().put("kind", "share").put("text", text))
        } else {
            pendingShare = text
        }
    }

    private fun requestLegacyStorageIfNeeded() {
        if (Build.VERSION.SDK_INT > Build.VERSION_CODES.P) return
        val permission = Manifest.permission.WRITE_EXTERNAL_STORAGE
        if (ContextCompat.checkSelfPermission(context, permission) != PackageManager.PERMISSION_GRANTED) {
            ActivityCompat.requestPermissions(activity, arrayOf(permission), STORAGE_REQUEST)
        }
    }

    private fun outputDir(): File {
        @Suppress("DEPRECATION") // The public path is what yt-dlp needs; MediaStore has no File API.
        val downloads = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        return File(downloads, "U-Download").apply { mkdirs() }
    }

    @Command
    fun subscribe(invoke: Invoke) {
        channel = invoke.parseArgs(SubscribeArgs::class.java).channel
        invoke.resolve()
    }

    @Command
    fun takeSharedText(invoke: Invoke) {
        val text = pendingShare
        pendingShare = null
        webviewListening = true
        invoke.resolve(JSObject().put("text", text))
    }

    @Command
    fun initialize(invoke: Invoke) {
        executor.execute {
            try {
                ready.get()
                invoke.resolve(
                    JSObject()
                        .put("caBundle", media.caBundle())
                        .put("defaultOutputDir", outputDir().absolutePath)
                        .put("tempDir", File(context.cacheDir, "downloads").apply { mkdirs() }.absolutePath)
                        .put("ytdlpVersion", media.version())
                )
            } catch (e: Exception) {
                Log.e(TAG, "engine init failed", e)
                invoke.reject(e.cause?.message ?: e.message ?: "engine init failed")
            }
        }
    }

    @Command
    fun execute(invoke: Invoke) {
        val args = invoke.parseArgs(ExecuteArgs::class.java)
        executor.execute {
            try {
                ready.get()
            } catch (e: Exception) {
                invoke.resolve(failed(e.cause?.message ?: e.message ?: "engine init failed"))
                return@execute
            }
            invoke.resolve(media.execute(args) { line ->
                channel?.send(JSObject().put("kind", "line").put("jobId", args.jobId).put("line", line))
            })
        }
    }

    @Command
    fun cancel(invoke: Invoke) {
        media.cancel(invoke.parseArgs(JobArgs::class.java).jobId)
        invoke.resolve()
    }

    @Command
    fun forgetCancel(invoke: Invoke) {
        media.forgetCancel(invoke.parseArgs(JobArgs::class.java).jobId)
        invoke.resolve()
    }

    /** Held by the Rust engine for as long as one of its downloads runs. */
    @Command
    fun keepAwake(invoke: Invoke) {
        DownloadService.acquire(context)
        invoke.resolve()
    }

    @Command
    fun letSleep(invoke: Invoke) {
        DownloadService.release(context)
        invoke.resolve()
    }

    @Command
    fun scanMedia(invoke: Invoke) {
        val path = invoke.parseArgs(PathArgs::class.java).path
        MediaScannerConnection.scanFile(context, arrayOf(path), null, null)
        invoke.resolve()
    }

    @Command
    fun openFile(invoke: Invoke) {
        val file = File(invoke.parseArgs(PathArgs::class.java).path)
        val type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase()) ?: "*/*"
        try {
            val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
            activity.startActivity(
                Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, type)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            )
            invoke.resolve()
        } catch (e: ActivityNotFoundException) {
            invoke.reject("No app on this phone opens .${file.extension} files")
        } catch (e: Exception) {
            Log.e(TAG, "could not open $file", e)
            invoke.reject("The file could not be opened")
        }
    }

    @Command
    fun updateYtdlp(invoke: Invoke) {
        executor.execute {
            try {
                ready.get()
                invoke.resolve(JSObject().put("version", media.update()))
            } catch (e: Exception) {
                Log.e(TAG, "yt-dlp update failed", e)
                invoke.reject(e.message ?: "update failed")
            }
        }
    }

    companion object {
        private const val TAG = "UdlEngine"
        private const val STORAGE_REQUEST = 4101
    }
}

internal fun failed(message: String): JSObject = JSObject().put("status", "failed").put("message", message)
