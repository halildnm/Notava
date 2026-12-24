package com.music.bitchord.data

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.io.File

/**
 * FOSS / F-Droid build stand-in for [AppUpdateChecker].
 * Updates are delivered exclusively by F-Droid (or the user's package manager),
 * so no APK downloading, package-installer intents, or update polling exist here.
 */
object AppUpdateChecker {

    data class UpdateInfo(
        val version: String,
        val releaseUrl: String,
        val apkUrl: String?,
        val apkSha256: String? = null,
        val apkSize: Long? = null,
        val notes: String?,
    )

    sealed interface DownloadState {
        data object Idle : DownloadState
        data class Downloading(val fraction: Float) : DownloadState
        data class Ready(val file: File) : DownloadState
        data class Failed(val message: String) : DownloadState
    }

    private val _available = MutableStateFlow<UpdateInfo?>(null)
    val available: StateFlow<UpdateInfo?> = _available.asStateFlow()

    private val _download = MutableStateFlow<DownloadState>(DownloadState.Idle)
    val download: StateFlow<DownloadState> = _download.asStateFlow()

    private val _dialogRequest = MutableStateFlow(0)
    val dialogRequest: StateFlow<Int> = _dialogRequest.asStateFlow()

    fun requestOpenDialog() = Unit

    @Suppress("UNUSED_PARAMETER")
    suspend fun check(context: Context? = null): UpdateInfo? = null

    @Suppress("UNUSED_PARAMETER")
    suspend fun checkIfStale(context: Context, minIntervalMs: Long = 30L * 60_000L): UpdateInfo? = null

    @Suppress("UNUSED_PARAMETER")
    suspend fun clearCache(context: Context) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun startDownload(context: Context) = Unit

    @Suppress("UNUSED_PARAMETER")
    suspend fun downloadApk(context: Context) = Unit

    fun cancelDownload() = Unit

    fun resetDownload() = Unit

    @Suppress("UNUSED_PARAMETER")
    fun installApk(context: Context, file: File) = Unit
}
