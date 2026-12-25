package com.music.bitchord.ui.ai

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Translate
import androidx.compose.material.icons.rounded.Verified
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.music.bitchord.R
import com.music.bitchord.data.ai.AiKeyStore
import com.music.bitchord.data.ai.AiMusicReportRepository
import com.music.bitchord.data.ai.GeminiModel
import com.music.bitchord.data.ai.LyricAnnotationsRepository
import com.music.bitchord.data.ai.SingleLineExplainOutcome
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.lyrics.LyricsTranslation
import com.music.bitchord.data.lyrics.SongLyricAnnotations
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.launch

private val GeniusCardYellow = Color(0xFFFFD60A)

/**
 * Clean, single-card Genius-style bottom sheet for a lyric line or couplet.
 *
 * - Displays the quoted lyric line(s), concise explanation, source badge,
 *   optional 1-tap free translation for foreign Genius notes, Genius <-> AI
 *   switch link, and "Jump to line" for synced lyrics.
 * - When opened on an un-annotated line, explains just that line on demand
 *   with the user's configured AI provider (or offers a clean "Connect AI" action).
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LyricAnnotationSheet(
    song: Song,
    lines: List<LyricLine>,
    lineIndex: Int,
    existingAnnotation: LyricAnnotation?,
    songAnnotations: SongLyricAnnotations?,
    lineTimeMs: Long,
    isSynced: Boolean,
    onSeekToLine: (Long) -> Unit,
    onSwitchToAi: () -> Unit,
    onSwitchToGenius: () -> Unit,
    onDismiss: () -> Unit,
) {
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val scope = rememberCoroutineScope()

    val keyRev by AiKeyStore.revision.collectAsStateWithLifecycle()
    val hasProvider = remember(keyRev) { AiKeyStore.hasActiveProvider() }
    val languageTag = remember { AiMusicReportRepository.resolveAppLanguageTag() }

    var annotation by remember(song.videoId, lineIndex, existingAnnotation?.id) {
        mutableStateOf(existingAnnotation)
    }
    var loadingSingle by remember(song.videoId, lineIndex) { mutableStateOf(false) }
    var errorMessage by remember(song.videoId, lineIndex) { mutableStateOf<String?>(null) }
    var retryNonce by remember(song.videoId, lineIndex) { mutableIntStateOf(0) }
    var showAiSettings by remember { mutableStateOf(false) }

    // 1-tap free translation state for foreign-language Genius community notes.
    var translatedText by remember(annotation?.id) { mutableStateOf<String?>(null) }
    var showingTranslated by remember(annotation?.id) { mutableStateOf(false) }
    var translating by remember(annotation?.id) { mutableStateOf(false) }
    var sameLanguageNote by remember(annotation?.id) { mutableStateOf(false) }
    var translationFailed by remember(annotation?.id) { mutableStateOf(false) }

    LaunchedEffect(existingAnnotation) {
        if (existingAnnotation != null) {
            annotation = existingAnnotation
            errorMessage = null
        }
    }

    // Auto-explain when long-pressed on an un-annotated line and an AI provider is configured.
    LaunchedEffect(song.videoId, lineIndex, hasProvider, retryNonce, existingAnnotation?.id) {
        if (annotation != null || !hasProvider) return@LaunchedEffect
        loadingSingle = true
        errorMessage = null
        try {
            when (
                val outcome = LyricAnnotationsRepository.explainSingleLine(
                    song = song,
                    lines = lines,
                    lineIndex = lineIndex,
                    languageTag = languageTag,
                )
            ) {
                is SingleLineExplainOutcome.Ready -> {
                    annotation = outcome.annotation
                }
                SingleLineExplainOutcome.NeedsAiProvider -> {
                    errorMessage = null
                }
                is SingleLineExplainOutcome.Failed -> {
                    errorMessage = outcome.message
                }
            }
        } finally {
            loadingSingle = false
        }
    }

    val quoteText = annotation?.quote?.takeIf { it.isNotBlank() }
        ?: lines.getOrNull(lineIndex)?.text?.trim().orEmpty()

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = MaterialTheme.colorScheme.surface,
        contentColor = MaterialTheme.colorScheme.onSurface,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 20.dp)
                .padding(bottom = 18.dp)
                .verticalScroll(rememberScrollState()),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // Quote header with Genius yellow left bar + compact close icon.
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.Top,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(12.dp))
                        .background(GeniusCardYellow.copy(alpha = 0.14f))
                        .border(0.75.dp, GeniusCardYellow.copy(alpha = 0.35f), RoundedCornerShape(12.dp))
                        .drawBehind {
                            val barWidth = 3.5.dp.toPx()
                            drawRect(
                                color = GeniusCardYellow,
                                topLeft = Offset.Zero,
                                size = Size(barWidth, size.height),
                            )
                        }
                        .padding(start = 14.dp, end = 12.dp, top = 11.dp, bottom = 11.dp),
                ) {
                    Text(
                        text = quoteText,
                        style = MaterialTheme.typography.titleMedium.copy(lineHeight = 23.sp),
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.onSurface,
                    )
                }
                IconButton(
                    onClick = onDismiss,
                    modifier = Modifier.size(34.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.Close,
                        contentDescription = stringResource(R.string.close),
                        tint = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.size(20.dp),
                    )
                }
            }

            // Main body
            val currentAnn = annotation
            when {
                loadingSingle -> {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(vertical = 18.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(20.dp),
                            strokeWidth = 2.dp,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        Spacer(Modifier.width(10.dp))
                        Text(
                            text = stringResource(R.string.ai_lyric_explaining_line),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                currentAnn != null -> {
                    val displayedBody = if (showingTranslated && !translatedText.isNullOrBlank()) {
                        translatedText!!
                    } else {
                        currentAnn.explanation
                    }
                    Text(
                        text = displayedBody,
                        style = MaterialTheme.typography.bodyLarge.copy(lineHeight = 23.sp),
                        color = MaterialTheme.colorScheme.onSurface.copy(alpha = 0.94f),
                    )

                    // 1-tap free translation chip for foreign-language Genius community notes.
                    if (currentAnn.translatable && !sameLanguageNote) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Row(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(100.dp))
                                    .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.72f))
                                    .clickable(enabled = !translating) {
                                        if (showingTranslated) {
                                            showingTranslated = false
                                        } else if (!translatedText.isNullOrBlank()) {
                                            showingTranslated = true
                                        } else {
                                            translating = true
                                            translationFailed = false
                                            scope.launch {
                                                try {
                                                    when (
                                                        val res = LyricAnnotationsRepository.translateAnnotation(
                                                            text = currentAnn.explanation,
                                                            targetLanguageTag = languageTag,
                                                        )
                                                    ) {
                                                        is LyricsTranslation.TextTranslationResult.Translated -> {
                                                            translatedText = res.text
                                                            showingTranslated = true
                                                        }
                                                        is LyricsTranslation.TextTranslationResult.SameLanguage -> {
                                                            sameLanguageNote = true
                                                        }
                                                        LyricsTranslation.TextTranslationResult.Unavailable -> {
                                                            translationFailed = true
                                                        }
                                                    }
                                                } finally {
                                                    translating = false
                                                }
                                            }
                                        }
                                    }
                                    .padding(horizontal = 11.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp),
                            ) {
                                if (translating) {
                                    CircularProgressIndicator(
                                        modifier = Modifier.size(13.dp),
                                        strokeWidth = 1.75.dp,
                                        color = MaterialTheme.colorScheme.onSurface,
                                    )
                                } else {
                                    Icon(
                                        imageVector = Icons.Rounded.Translate,
                                        contentDescription = null,
                                        tint = MaterialTheme.colorScheme.onSurface,
                                        modifier = Modifier.size(14.dp),
                                    )
                                }
                                Text(
                                    text = stringResource(
                                        if (showingTranslated) {
                                            R.string.ai_lyric_show_original
                                        } else {
                                            R.string.ai_lyric_translate_note
                                        },
                                    ),
                                    style = MaterialTheme.typography.labelMedium,
                                    fontWeight = FontWeight.Medium,
                                    color = MaterialTheme.colorScheme.onSurface,
                                )
                            }
                            if (translationFailed) {
                                Text(
                                    text = stringResource(R.string.ai_lyric_translate_failed),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                    }
                }
                !hasProvider -> {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            text = stringResource(R.string.ai_lyric_no_note_connect_ai),
                            style = MaterialTheme.typography.bodyMedium.copy(lineHeight = 21.sp),
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(
                            modifier = Modifier
                                .clip(RoundedCornerShape(100.dp))
                                .background(MaterialTheme.colorScheme.primary)
                                .clickable { showAiSettings = true }
                                .padding(horizontal = 16.dp, vertical = 9.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.AutoAwesome,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onPrimary,
                                modifier = Modifier.size(15.dp),
                            )
                            Text(
                                text = stringResource(R.string.ai_action_connect_ai),
                                style = MaterialTheme.typography.labelLarge,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onPrimary,
                            )
                        }
                    }
                }
                errorMessage != null -> {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text(
                            text = errorMessage!!,
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Row(
                            modifier = Modifier
                                .clip(RoundedCornerShape(100.dp))
                                .background(MaterialTheme.colorScheme.surfaceVariant)
                                .clickable { retryNonce++ }
                                .padding(horizontal = 14.dp, vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Refresh,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.size(15.dp),
                            )
                            Text(
                                text = stringResource(R.string.ai_action_refresh),
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onSurface,
                            )
                        }
                    }
                }
            }

            // Minimal single-line footer: source badge + Genius/AI switch + Jump to line.
            val canSeek = isSynced && lineTimeMs >= 0L
            if (currentAnn != null || canSeek) {
                Spacer(Modifier.height(2.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.weight(1f),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        if (currentAnn != null) {
                            val badgeLabel = when (currentAnn.origin) {
                                LyricAnnotationOrigin.GENIUS -> if (currentAnn.verified) {
                                    stringResource(R.string.ai_lyric_source_genius_verified)
                                } else {
                                    stringResource(R.string.ai_lyric_source_genius)
                                }
                                LyricAnnotationOrigin.GEMINI -> GeminiModel.displayNameFor(currentAnn.modelId)
                                LyricAnnotationOrigin.OPENAI_COMPATIBLE ->
                                    currentAnn.modelId?.takeIf { it.isNotBlank() } ?: "AI"
                            }
                            Row(
                                modifier = Modifier
                                    .clip(RoundedCornerShape(100.dp))
                                    .background(
                                        if (currentAnn.origin == LyricAnnotationOrigin.GENIUS) {
                                            GeniusCardYellow.copy(alpha = 0.20f)
                                        } else {
                                            MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.8f)
                                        },
                                    )
                                    .padding(horizontal = 9.dp, vertical = 4.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                if (currentAnn.origin == LyricAnnotationOrigin.GENIUS && currentAnn.verified) {
                                    Icon(
                                        imageVector = Icons.Rounded.Verified,
                                        contentDescription = null,
                                        tint = GeniusCardYellow,
                                        modifier = Modifier.size(12.dp),
                                    )
                                }
                                Text(
                                    text = badgeLabel,
                                    style = MaterialTheme.typography.labelSmall,
                                    fontWeight = FontWeight.SemiBold,
                                    color = MaterialTheme.colorScheme.onSurface,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }

                            if (currentAnn.origin == LyricAnnotationOrigin.GENIUS) {
                                Text(
                                    text = stringResource(R.string.ai_lyric_switch_to_ai),
                                    style = MaterialTheme.typography.labelSmall,
                                    fontWeight = FontWeight.SemiBold,
                                    color = MaterialTheme.colorScheme.primary,
                                    maxLines = 1,
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(100.dp))
                                        .clickable {
                                            if (hasProvider) {
                                                onSwitchToAi()
                                            } else {
                                                showAiSettings = true
                                            }
                                        }
                                        .padding(horizontal = 6.dp, vertical = 4.dp),
                                )
                            } else if (songAnnotations?.hasGenius == true) {
                                Text(
                                    text = stringResource(R.string.ai_lyric_switch_to_genius),
                                    style = MaterialTheme.typography.labelSmall,
                                    fontWeight = FontWeight.SemiBold,
                                    color = MaterialTheme.colorScheme.primary,
                                    maxLines = 1,
                                    modifier = Modifier
                                        .clip(RoundedCornerShape(100.dp))
                                        .clickable { onSwitchToGenius() }
                                        .padding(horizontal = 6.dp, vertical = 4.dp),
                                )
                            }
                        }
                    }

                    if (canSeek) {
                        Row(
                            modifier = Modifier
                                .clip(RoundedCornerShape(100.dp))
                                .background(MaterialTheme.colorScheme.surfaceVariant)
                                .clickable { onSeekToLine(lineTimeMs) }
                                .padding(horizontal = 11.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.PlayArrow,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.size(15.dp),
                            )
                            Text(
                                text = stringResource(R.string.ai_lyric_jump_to_line),
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                            )
                        }
                    }
                }
            }
        }
    }

    if (showAiSettings) {
        AiSettingsSheet(onDismiss = { showAiSettings = false })
    }
}
