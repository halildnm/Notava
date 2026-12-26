package com.music.bitchord.ui.player

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Lightbulb
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.lyrics.SongLyricAnnotations
import com.music.bitchord.data.model.Song
import com.music.bitchord.sharedui.resources.Res
import com.music.bitchord.sharedui.resources.lyric_annotations_action
import com.music.bitchord.sharedui.resources.lyric_annotations_ai_active
import com.music.bitchord.sharedui.resources.lyric_annotations_ai_ready
import com.music.bitchord.sharedui.resources.lyric_annotations_switch_ai
import com.music.bitchord.sharedui.resources.lyric_annotations_switch_genius
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.jetbrains.compose.resources.stringResource

/** Iconic Genius yellow tint shared between highlighted lines and the toolbar disc. */
internal val GeniusHighlightYellow = Color(0xFFFFE53B)

@Stable
internal class LyricAnnotationsUi(
    val songAnnotations: SongLyricAnnotations?,
    val annotatedLines: Set<Int>,
    val annotationGroups: Map<Int, String>,
    val loadingAi: Boolean,
    val onDiscClick: () -> Unit,
    val onSwitchToAi: () -> Unit,
    val onSwitchToGenius: () -> Unit,
) {
    val hasAnnotations: Boolean get() = annotatedLines.isNotEmpty()
    val hasGenius: Boolean get() = songAnnotations?.hasGenius == true
    val hasAi: Boolean get() = songAnnotations?.hasAi == true
    val isAiActive: Boolean
        get() = songAnnotations != null &&
            songAnnotations.activeSource != LyricAnnotationOrigin.GENIUS &&
            songAnnotations.annotations.isNotEmpty()

    fun annotationForLine(index: Int): LyricAnnotation? = songAnnotations?.annotationForLine(index)
}

/**
 * Coordinates the Smart Hybrid lyric annotations lifecycle inside the player:
 * - Quietly loads free Genius community notes once per song when Lyrics open.
 * - Starts full-song AI analysis on demand from the toolbar disc (or switches
 *   between Genius and AI instantaneously once both are cached).
 */
@Composable
internal fun rememberLyricAnnotations(
    song: Song,
    lines: List<LyricLine>?,
    active: Boolean,
    onNeedsAiProvider: () -> Unit,
): LyricAnnotationsUi {
    val host = PlayerPlatform.host
    val supported = host.lyricAnnotationsAvailable
    val scope = rememberCoroutineScope()
    val rev by host.lyricAnnotationsRevision.collectAsStateWithLifecycle()

    val switchGeniusMsg = stringResource(Res.string.lyric_annotations_switch_genius)
    val switchAiMsg = stringResource(Res.string.lyric_annotations_switch_ai)
    val aiReadyMsg = stringResource(Res.string.lyric_annotations_ai_ready)
    val aiActiveMsg = stringResource(Res.string.lyric_annotations_ai_active)

    val safeLines = lines.orEmpty()
    var state by remember(song.videoId, safeLines) { mutableStateOf<SongLyricAnnotations?>(null) }
    var loadingAi by remember(song.videoId) { mutableStateOf(false) }

    val latestSong by rememberUpdatedState(song)
    val latestLines by rememberUpdatedState(safeLines)
    val latestState by rememberUpdatedState(state)
    val latestLoadingAi by rememberUpdatedState(loadingAi)
    val latestSupported by rememberUpdatedState(supported)
    val latestOnNeedsAiProvider by rememberUpdatedState(onNeedsAiProvider)
    val latestSwitchGeniusMsg by rememberUpdatedState(switchGeniusMsg)
    val latestSwitchAiMsg by rememberUpdatedState(switchAiMsg)
    val latestAiReadyMsg by rememberUpdatedState(aiReadyMsg)
    val latestAiActiveMsg by rememberUpdatedState(aiActiveMsg)

    // Project cached annotations off the main thread so SHA-256 fingerprinting
    // never runs synchronously during composition.
    LaunchedEffect(song.videoId, song.title, song.artist, safeLines, rev, supported) {
        if (!supported || safeLines.isEmpty()) {
            state = null
            return@LaunchedEffect
        }
        val loaded = withContext(Dispatchers.Default) {
            host.cachedLyricAnnotations(song, safeLines)
        }
        if (loaded != null) {
            state = loaded
        }
    }

    // Silent keyless Genius lookup when Lyrics become active for this song.
    LaunchedEffect(song.videoId, safeLines, active, supported) {
        if (!supported || !active || safeLines.isEmpty()) return@LaunchedEffect
        val reqVideoId = song.videoId
        val current = withContext(Dispatchers.Default) {
            host.cachedLyricAnnotations(song, safeLines)
        }
        if (current != null && current.geniusChecked) {
            if (latestSong.videoId == reqVideoId) state = current
            return@LaunchedEffect
        }
        val fetched = host.loadGeniusLyricAnnotations(song, safeLines)
        if (fetched != null && latestSong.videoId == reqVideoId) {
            state = fetched
        }
    }

    val runAi: (Boolean) -> Unit = remember(host, scope) {
        { force: Boolean ->
            val reqSong = latestSong
            val reqLines = latestLines
            val reqVideoId = reqSong.videoId
            if (latestSupported && !latestLoadingAi && reqLines.isNotEmpty()) {
                loadingAi = true
                scope.launch {
                    try {
                        val res = host.generateAiLyricAnnotations(reqSong, reqLines, forceRefresh = force)
                        if (latestSong.videoId != reqVideoId) return@launch
                        when (res) {
                            is LyricAnnotationsActionResult.Ready -> {
                                state = res.annotations
                                host.showMessage(latestAiReadyMsg)
                            }
                            LyricAnnotationsActionResult.NeedsAiProvider -> {
                                latestOnNeedsAiProvider()
                            }
                            is LyricAnnotationsActionResult.Failed -> {
                                host.showMessage(res.message)
                            }
                            LyricAnnotationsActionResult.Unavailable -> Unit
                        }
                    } finally {
                        if (latestSong.videoId == reqVideoId) {
                            loadingAi = false
                        }
                    }
                }
            }
        }
    }

    val switchToGenius: () -> Unit = remember(host, scope) {
        {
            val reqSong = latestSong
            val reqLines = latestLines
            val reqVideoId = reqSong.videoId
            if (latestSupported && reqLines.isNotEmpty()) {
                scope.launch {
                    val switched = withContext(Dispatchers.Default) {
                        host.switchLyricAnnotationSource(reqSong, reqLines, targetGenius = true)
                    }
                    if (switched != null && latestSong.videoId == reqVideoId) {
                        state = switched
                        host.showMessage(latestSwitchGeniusMsg)
                    }
                }
            }
        }
    }

    val switchToAi: () -> Unit = remember(host, scope, runAi) {
        {
            val reqSong = latestSong
            val reqLines = latestLines
            val reqVideoId = reqSong.videoId
            val current = latestState
            if (current != null && current.hasAi) {
                scope.launch {
                    val switched = withContext(Dispatchers.Default) {
                        host.switchLyricAnnotationSource(reqSong, reqLines, targetGenius = false)
                    }
                    if (switched != null && latestSong.videoId == reqVideoId) {
                        state = switched
                        host.showMessage(latestSwitchAiMsg)
                    }
                }
            } else {
                runAi(false)
            }
        }
    }

    val onDiscClick: () -> Unit = remember(host, runAi, switchToAi, switchToGenius) {
        {
            if (!latestLoadingAi && latestLines.isNotEmpty()) {
                val current = latestState
                when {
                    current != null && current.hasGenius && current.hasAi -> {
                        if (current.activeSource == LyricAnnotationOrigin.GENIUS) {
                            switchToAi()
                        } else {
                            switchToGenius()
                        }
                    }
                    current != null && current.hasAi && !current.hasGenius -> {
                        host.showMessage(latestAiActiveMsg)
                    }
                    else -> {
                        // Either Genius has notes (user wants to analyze/switch to AI) or Genius has none.
                        runAi(false)
                    }
                }
            }
        }
    }

    val annotatedLines = remember(state) { state?.annotatedLineIndices().orEmpty() }
    val annotationGroups = remember(state) { state?.annotationGroupByLine().orEmpty() }

    return remember(state, annotatedLines, annotationGroups, loadingAi, onDiscClick, switchToAi, switchToGenius) {
        LyricAnnotationsUi(
            songAnnotations = state,
            annotatedLines = annotatedLines,
            annotationGroups = annotationGroups,
            loadingAi = loadingAi,
            onDiscClick = onDiscClick,
            onSwitchToAi = switchToAi,
            onSwitchToGenius = switchToGenius,
        )
    }
}

/**
 * Frosted glass disc button sitting beside the Translate/Karaoke discs in [LyricsToggles].
 * Never hides the yellow highlights — strictly triggers on-demand AI lyric analysis
 * or toggles between Genius and AI annotations once both exist.
 */
@Composable
internal fun LyricAnnotationsToggleButton(
    ui: LyricAnnotationsUi,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val active = ui.hasAnnotations || ui.loadingAi
    val chrome = LocalPlayerChrome.current
    val tint = when {
        !enabled -> chromeWhite(0.42f)
        ui.hasAnnotations -> GeniusHighlightYellow
        active -> Color.White.copy(alpha = if (chrome) CHROME_FULL_ALPHA else 1f)
        else -> chromeWhite(0.78f)
    }
    val discAlpha by animateFloatAsState(
        targetValue = if (active) 0.30f else 0.18f,
        label = "annotationsDisc",
    )
    val bgColor = if (ui.hasAnnotations) {
        GeniusHighlightYellow.copy(alpha = 0.22f)
    } else {
        Color.White.copy(alpha = discAlpha)
    }
    Box(
        modifier = Modifier
            .size(34.dp)
            .clip(CircleShape)
            .additiveChrome(chrome)
            .background(bgColor)
            .then(
                if (ui.hasAnnotations) {
                    Modifier.border(0.9.dp, GeniusHighlightYellow.copy(alpha = 0.55f), CircleShape)
                } else {
                    Modifier
                },
            )
            .clickable(
                enabled = enabled && !ui.loadingAi,
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onClick,
            ),
        contentAlignment = Alignment.Center,
    ) {
        if (ui.loadingAi) {
            CircularProgressIndicator(
                modifier = Modifier.size(16.dp),
                color = tint,
                strokeWidth = 1.7.dp,
            )
        } else {
            Icon(
                imageVector = if (ui.isAiActive) Icons.Rounded.AutoAwesome else Icons.Rounded.Lightbulb,
                contentDescription = stringResource(Res.string.lyric_annotations_action),
                tint = tint,
                modifier = Modifier.size(19.dp),
            )
        }
    }
}
