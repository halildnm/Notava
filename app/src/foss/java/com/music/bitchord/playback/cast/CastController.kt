package com.music.bitchord.playback.cast

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * FOSS build stand-in for [CastController]: keeps proprietary Google Play Services
 * Cast Framework completely out of F-Droid builds.
 */
object CastController {

    data class Device(
        val id: String,
        val name: String,
        val connecting: Boolean,
        val connected: Boolean,
    )

    data class State(
        val supported: Boolean = false,
        val devices: List<Device> = emptyList(),
        val connectedName: String? = null,
        val connecting: Boolean = false,
    ) {
        val casting: Boolean get() = connectedName != null
    }

    private val _state = MutableStateFlow(State())
    val state: StateFlow<State> = _state.asStateFlow()

    private val _volume = MutableStateFlow(1f)
    val volume: StateFlow<Float> = _volume.asStateFlow()

    @Suppress("UNUSED_PARAMETER")
    fun ensureStarted(context: Context) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun attach(target: CastPlayback) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun detach(target: CastPlayback) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun discover(active: Boolean): () -> Unit = {}

    @Suppress("UNUSED_PARAMETER")
    fun connect(deviceId: String) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun disconnect(resumeHere: Boolean) = Unit

    @Suppress("UNUSED_PARAMETER")
    fun setVolume(level: Float) = Unit
}
