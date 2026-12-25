package com.udownload.engine

import android.content.Context
import app.tauri.plugin.JSObject

/**
 * The Google Play edition has no media engine: it downloads direct file links
 * with the app's own Rust engine, and contains no yt-dlp, Python or ffmpeg.
 * The app refuses streaming links before anything here is reached.
 */
@Suppress("UNUSED_PARAMETER") // The same shape as the full edition's engine.
class MediaEngine(context: Context) {
    fun prepare() = Unit
    fun caBundle(): String = ""
    fun version(): String = "none"
    fun execute(args: ExecuteArgs, onLine: (String) -> Unit): JSObject = failed(UNAVAILABLE)
    fun cancel(jobId: String) = Unit
    fun forgetCancel(jobId: String) = Unit
    fun update(): String = throw UnsupportedOperationException(UNAVAILABLE)

    private companion object {
        const val UNAVAILABLE = "This edition downloads direct file links only"
    }
}
