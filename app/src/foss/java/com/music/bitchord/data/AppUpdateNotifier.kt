package com.music.bitchord.data

import android.app.Application
import android.content.Context
import android.content.Intent

/**
 * FOSS / F-Droid build stand-in for [AppUpdateNotifier]: no background OTA polling.
 */
object AppUpdateNotifier {
    const val EXTRA_OPEN_UPDATE = "io.github.halildnm.notava.EXTRA_OPEN_UPDATE"

    @Suppress("UNUSED_PARAMETER")
    fun init(app: Application) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun consumeIntent(intent: Intent?) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun notifyUpdate(context: Context, info: AppUpdateChecker.UpdateInfo, isReadyToInstall: Boolean) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun cancelNotification(context: Context) = Unit
}
