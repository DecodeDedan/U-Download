package com.udownload.engine

import android.content.Context
import android.util.Log
import app.tauri.plugin.JSObject
import com.yausername.aria2c.Aria2c
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import com.yausername.youtubedl_android.YoutubeDLException
import com.yausername.youtubedl_android.YoutubeDLRequest
import java.io.File
import java.util.Collections
import java.util.concurrent.locks.ReentrantReadWriteLock
import kotlin.concurrent.read
import kotlin.concurrent.write

/** yt-dlp through youtubedl-android. The Play edition has its own, empty one. */
class MediaEngine(private val context: Context) {
    /**
     * Ids cancelled before their process existed. youtubedl-android can only
     * destroy a registered process, so a cancel landing between the Rust claim
     * and `execute` registering the process would otherwise be lost.
     */
    private val cancelled: MutableSet<String> = Collections.synchronizedSet(HashSet())

    /**
     * Running yt-dlp invocations hold the read side; an update holds the write
     * side, because it replaces the yt-dlp file those processes are reading.
     */
    private val ytdlpFile = ReentrantReadWriteLock()

    /** The one-time unpack of Python and yt-dlp; seconds on first launch. */
    fun prepare() {
        YoutubeDL.getInstance().init(context)
        FFmpeg.getInstance().init(context)
        Aria2c.getInstance().init(context)
    }

    /** Where youtubedl-android unpacks Python's CA bundle; aria2c needs it explicitly. */
    fun caBundle(): String =
        File(context.noBackupFilesDir, "youtubedl-android/packages/python/usr/etc/tls/cert.pem").absolutePath

    fun version(): String = YoutubeDL.getInstance().version(context) ?: "unknown"

    fun execute(args: ExecuteArgs, onLine: (String) -> Unit): JSObject = ytdlpFile.read {
        val jobId = args.jobId
        if (cancelled.remove(jobId)) return stopped()
        val engine = YoutubeDL.getInstance()
        val request = YoutubeDLRequest(emptyList<String>()).addCommands(args.args.toList())
        DownloadService.acquire(context)
        try {
            val response = engine.execute(request, jobId, redirectErrorStream = args.mergeStderr) { _, _, line ->
                if (cancelled.contains(jobId)) engine.destroyProcessById(jobId)
                onLine(line)
            }
            JSObject().put("status", "completed").put("stdout", response.out)
        } catch (e: YoutubeDL.CanceledException) {
            stopped()
        } catch (e: YoutubeDLException) {
            // A process killed by `cancel` exits non-zero; report it as such.
            if (cancelled.contains(jobId)) stopped() else failed(e.message ?: "")
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
            stopped()
        } catch (e: Exception) {
            Log.e("UdlEngine", "job $jobId crashed", e)
            failed(e.message ?: e.javaClass.simpleName)
        } finally {
            cancelled.remove(jobId)
            DownloadService.release(context)
        }
    }

    fun cancel(jobId: String) {
        cancelled.add(jobId)
        YoutubeDL.getInstance().destroyProcessById(jobId)
    }

    /** A job about to run again must not meet the cancel of its last run. */
    fun forgetCancel(jobId: String) {
        cancelled.remove(jobId)
    }

    fun update(): String {
        ytdlpFile.write { YoutubeDL.getInstance().updateYoutubeDL(context, YoutubeDL.UpdateChannel.STABLE) }
        return version()
    }

    private fun stopped() = JSObject().put("status", "cancelled")
}
