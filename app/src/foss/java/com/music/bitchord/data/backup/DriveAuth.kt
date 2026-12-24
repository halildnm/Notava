package com.music.bitchord.data.backup

import android.app.PendingIntent
import android.content.Context
import android.content.Intent

/**
 * FOSS build stand-in for [DriveAuth]: keeps proprietary Google Play Services
 * Auth out of F-Droid builds; local & WebDAV backup remain fully available.
 */
object DriveAuth {

    sealed interface Outcome {
        data class Granted(val accessToken: String) : Outcome
        data class NeedsConsent(val intent: PendingIntent) : Outcome
    }

    @Suppress("UNUSED_PARAMETER")
    fun available(context: Context): Boolean = false

    @Suppress("UNUSED_PARAMETER")
    fun isCanceled(error: Throwable): Boolean = false

    @Suppress("UNUSED_PARAMETER")
    suspend fun authorize(context: Context, account: String?): Outcome =
        error("Google Drive backup is not included in the FOSS build")

    @Suppress("UNUSED_PARAMETER")
    fun fromIntent(context: Context, data: Intent?): Outcome =
        error("Google Drive backup is not included in the FOSS build")

    @Suppress("UNUSED_PARAMETER")
    suspend fun clearToken(context: Context, token: String) = Unit

    @Suppress("UNUSED_PARAMETER")
    suspend fun revoke(context: Context, account: String) = Unit
}
