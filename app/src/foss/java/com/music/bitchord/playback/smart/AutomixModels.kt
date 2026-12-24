package com.music.bitchord.playback.smart

import android.content.Context
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.io.FileNotFoundException

/**
 * FOSS / F-Droid build stand-in for [AutomixModels].
 * Disables runtime downloads of prebuilt ONNX model blobs; pure-Kotlin DSP
 * crossfade, BPM, and musical key analysis continue to run locally.
 */
object AutomixModels {

    class Model(val fileName: String, val bytes: Long, val sha256: String)

    val BEAT = Model(BeatTracker.MODEL_ASSET, 0L, "")
    val VOCALS = Model(VocalTracker.MODEL_ASSET, 0L, "")
    val STEMS = Model("stems_scnet_q8.onnx", 0L, "")

    val totalBytes: Long = 0L
    val missingBytes: Long = 0L
    val presentBytes: Long = 0L

    sealed interface State {
        data object Ready : State
        data object Missing : State
        data class Downloading(val fraction: Float) : State
        data object Failed : State
    }

    private val _state = MutableStateFlow<State>(State.Missing)
    val state: StateFlow<State> = _state.asStateFlow()

    @Suppress("UNUSED_PARAMETER")
    fun install(context: Context) = Unit

    fun path(model: Model): String =
        throw FileNotFoundException("${model.fileName} is disabled in FOSS builds")

    fun download() = Unit
    fun downloadKaraoke() = Unit
    fun deleteKaraoke() = Unit
    fun delete(): Boolean = true
}
