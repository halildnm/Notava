package com.music.bitchord.ui.ai

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.KeyboardArrowRight
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.MenuBook
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.music.bitchord.R
import com.music.bitchord.data.ai.AiLoadingStage
import com.music.bitchord.data.ai.AiReportSource
import com.music.bitchord.data.ai.ArtistAiReport
import com.music.bitchord.data.ai.GeminiModel
import com.music.bitchord.data.ai.SongAiReport
import com.music.bitchord.ui.theme.AccentRed
import com.music.bitchord.ui.theme.ArtworkPalette

/** Color tokens letting the same report sections adapt to Player glass, Artist palette, or M3 sheets. */
data class AiReportSurfaceColors(
    val cardBackground: Color,
    val cardBorder: Color,
    val calloutBackground: Color,
    val calloutBorder: Color,
    val primaryText: Color,
    val secondaryText: Color,
    val accent: Color,
    val chipBackground: Color,
    val chipText: Color,
    val buttonBackground: Color,
    val buttonText: Color,
)

@Composable
fun playerGlassReportColors(): AiReportSurfaceColors = AiReportSurfaceColors(
    cardBackground = Color.White.copy(alpha = 0.11f),
    cardBorder = Color.White.copy(alpha = 0.16f),
    calloutBackground = Color.White.copy(alpha = 0.16f),
    calloutBorder = Color.White.copy(alpha = 0.34f),
    primaryText = Color.White,
    secondaryText = Color.White.copy(alpha = 0.74f),
    accent = Color.White,
    chipBackground = Color.White.copy(alpha = 0.16f),
    chipText = Color.White,
    buttonBackground = Color.White.copy(alpha = 0.92f),
    buttonText = Color.Black,
)

@Composable
fun artworkPaletteReportColors(palette: ArtworkPalette): AiReportSurfaceColors = AiReportSurfaceColors(
    cardBackground = palette.elevated.copy(alpha = 0.72f),
    cardBorder = palette.onBackground.copy(alpha = 0.12f),
    calloutBackground = palette.accent.copy(alpha = 0.16f),
    calloutBorder = palette.accent.copy(alpha = 0.38f),
    primaryText = palette.onBackground,
    secondaryText = palette.onBackgroundVariant,
    accent = palette.accent,
    chipBackground = palette.onBackground.copy(alpha = 0.10f),
    chipText = palette.onBackground,
    buttonBackground = palette.accent,
    buttonText = if (palette.accent.red * 0.299f + palette.accent.green * 0.587f + palette.accent.blue * 0.114f > 0.55f) {
        Color.Black
    } else {
        Color.White
    },
)

@Composable
fun sheetReportColors(): AiReportSurfaceColors = AiReportSurfaceColors(
    cardBackground = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.45f),
    cardBorder = MaterialTheme.colorScheme.outline.copy(alpha = 0.45f),
    calloutBackground = AccentRed.copy(alpha = 0.12f),
    calloutBorder = AccentRed.copy(alpha = 0.35f),
    primaryText = MaterialTheme.colorScheme.onSurface,
    secondaryText = MaterialTheme.colorScheme.onSurfaceVariant,
    accent = AccentRed,
    chipBackground = MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.85f),
    chipText = MaterialTheme.colorScheme.onSurface,
    buttonBackground = MaterialTheme.colorScheme.primary,
    buttonText = MaterialTheme.colorScheme.onPrimary,
)

/** Builds a clean, deduplicated tag strip capped at [maxCount] items (default 3). */
internal fun buildCompactReportTags(
    primaryGenre: String,
    extras: List<String>,
    maxCount: Int = 3,
): List<String> = (listOf(primaryGenre) + extras)
    .map { it.trim() }
    .filter { it.isNotBlank() }
    .distinctBy { it.lowercase() }
    .take(maxCount.coerceAtLeast(0))

@Composable
fun SongAiReportBody(
    report: SongAiReport,
    colors: AiReportSurfaceColors,
    warningMessage: String?,
    hasGeminiKey: Boolean,
    refreshing: Boolean,
    onRefresh: () -> Unit,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier,
    onStartAiDj: (() -> Unit)? = null,
) {
    val tags = buildCompactReportTags(
        primaryGenre = report.primaryGenre,
        extras = listOfNotNull(report.era) + report.moodTags + report.subgenres,
        maxCount = 3,
    )
    val storyBody = listOf(report.overview.trim(), report.significance.trim())
        .filter { it.isNotBlank() }
        .distinct()
        .joinToString("\n\n")

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (tags.isNotEmpty()) {
            AiCompactTagsRow(tags = tags, colors = colors)
        }

        // Card 1: Story & Significance
        if (storyBody.isNotBlank()) {
            AiReportSectionBlock(
                icon = Icons.Rounded.MenuBook,
                title = stringResource(R.string.ai_section_song_story_importance),
                body = storyBody,
                colors = colors,
            )
        }

        // Card 2 (optional): Lyrical Meaning
        report.lyricalThemes?.trim()?.takeIf { it.isNotBlank() }?.let { meaning ->
            AiSignificanceCallout(
                title = stringResource(R.string.ai_section_lyrical_meaning),
                body = meaning,
                colors = colors,
                icon = Icons.Rounded.MusicNote,
            )
        }

        // Slim 1-line AI DJ launch action
        if (onStartAiDj != null) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(colors.chipBackground)
                    .clickable(onClick = onStartAiDj)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Icon(
                    imageVector = Icons.Rounded.AutoAwesome,
                    contentDescription = null,
                    tint = colors.accent,
                    modifier = Modifier.size(16.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = stringResource(R.string.ai_dj_start_from_song),
                    style = MaterialTheme.typography.labelMedium,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.primaryText,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.KeyboardArrowRight,
                    contentDescription = null,
                    tint = colors.secondaryText,
                    modifier = Modifier.size(18.dp),
                )
            }
        }

        AiReportFooterBar(
            source = report.source,
            modelId = report.modelId,
            warningMessage = warningMessage,
            hasGeminiKey = hasGeminiKey,
            refreshing = refreshing,
            onRefresh = onRefresh,
            onOpenSettings = onOpenSettings,
            colors = colors,
        )
    }
}

@Composable
fun ArtistAiReportBody(
    report: ArtistAiReport,
    colors: AiReportSurfaceColors,
    warningMessage: String?,
    hasGeminiKey: Boolean,
    refreshing: Boolean,
    onRefresh: () -> Unit,
    onOpenSettings: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val tags = buildCompactReportTags(
        primaryGenre = report.primaryGenre,
        extras = listOfNotNull(report.origin, report.activeYears) + report.subgenres,
        maxCount = 3,
    )
    val milestones = report.keyMilestones.map { it.trim() }.filter { it.isNotBlank() }.take(3)

    Column(
        modifier = modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (tags.isNotEmpty()) {
            AiCompactTagsRow(tags = tags, colors = colors)
        }

        // Card 1: Their Story & What They're About (+ up to 3 milestones inline via thin divider)
        if (report.overview.isNotBlank() || milestones.isNotEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(14.dp))
                    .background(colors.cardBackground)
                    .border(0.75.dp, colors.cardBorder, RoundedCornerShape(14.dp))
                    .padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(7.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.MenuBook,
                        contentDescription = null,
                        tint = colors.accent,
                        modifier = Modifier.size(16.dp),
                    )
                    Text(
                        text = stringResource(R.string.ai_section_artist_story),
                        style = MaterialTheme.typography.titleSmall,
                        fontWeight = FontWeight.SemiBold,
                        color = colors.primaryText,
                    )
                }
                if (report.overview.isNotBlank()) {
                    Text(
                        text = report.overview,
                        style = MaterialTheme.typography.bodyMedium.copy(lineHeight = 21.sp),
                        color = colors.primaryText.copy(alpha = 0.92f),
                    )
                }
                if (milestones.isNotEmpty()) {
                    if (report.overview.isNotBlank()) {
                        Spacer(Modifier.height(6.dp))
                        HorizontalDivider(color = colors.cardBorder)
                        Spacer(Modifier.height(4.dp))
                    }
                    Text(
                        text = stringResource(R.string.ai_section_artist_start_points),
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.SemiBold,
                        color = colors.secondaryText,
                    )
                    milestones.forEach { line ->
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            verticalAlignment = Alignment.Top,
                        ) {
                            Box(
                                modifier = Modifier
                                    .padding(top = 7.dp)
                                    .size(4.dp)
                                    .clip(CircleShape)
                                    .background(colors.accent),
                            )
                            Text(
                                text = line,
                                style = MaterialTheme.typography.bodySmall.copy(lineHeight = 19.sp),
                                color = colors.primaryText.copy(alpha = 0.88f),
                                modifier = Modifier.weight(1f),
                            )
                        }
                    }
                }
            }
        }

        // Card 2 (optional): What Sets Them Apart
        if (report.significance.isNotBlank()) {
            AiSignificanceCallout(
                title = stringResource(R.string.ai_section_artist_difference),
                body = report.significance,
                colors = colors,
                icon = Icons.Rounded.AutoAwesome,
            )
        }

        AiReportFooterBar(
            source = report.source,
            modelId = report.modelId,
            warningMessage = warningMessage,
            hasGeminiKey = hasGeminiKey,
            refreshing = refreshing,
            onRefresh = onRefresh,
            onOpenSettings = onOpenSettings,
            colors = colors,
        )
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AiCompactTagsRow(
    tags: List<String>,
    colors: AiReportSurfaceColors,
) {
    FlowRow(
        horizontalArrangement = Arrangement.spacedBy(6.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
        modifier = Modifier.fillMaxWidth(),
    ) {
        tags.forEachIndexed { index, tag ->
            if (index == 0) {
                Text(
                    text = tag,
                    style = MaterialTheme.typography.labelMedium,
                    fontWeight = FontWeight.Bold,
                    color = colors.buttonText,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .clip(RoundedCornerShape(100.dp))
                        .background(colors.buttonBackground)
                        .padding(horizontal = 11.dp, vertical = 5.dp),
                )
            } else {
                Text(
                    text = tag,
                    style = MaterialTheme.typography.labelMedium,
                    color = colors.chipText,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier
                        .clip(RoundedCornerShape(100.dp))
                        .background(colors.chipBackground)
                        .border(0.5.dp, colors.cardBorder, RoundedCornerShape(100.dp))
                        .padding(horizontal = 10.dp, vertical = 5.dp),
                )
            }
        }
    }
}

@Composable
fun AiSignificanceCallout(
    title: String,
    body: String,
    colors: AiReportSurfaceColors,
    icon: ImageVector = Icons.Rounded.Star,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(colors.calloutBackground)
            .border(1.dp, colors.calloutBorder, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = colors.accent,
                modifier = Modifier.size(17.dp),
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.Bold,
                color = colors.primaryText,
            )
        }
        Text(
            text = body,
            style = MaterialTheme.typography.bodyMedium.copy(lineHeight = 21.sp),
            color = colors.primaryText.copy(alpha = 0.94f),
        )
    }
}

@Composable
fun AiReportSectionBlock(
    icon: ImageVector,
    title: String,
    body: String,
    colors: AiReportSurfaceColors,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(colors.cardBackground)
            .border(0.75.dp, colors.cardBorder, RoundedCornerShape(14.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = colors.accent,
                modifier = Modifier.size(16.dp),
            )
            Text(
                text = title,
                style = MaterialTheme.typography.titleSmall,
                fontWeight = FontWeight.SemiBold,
                color = colors.primaryText,
            )
        }
        Text(
            text = body,
            style = MaterialTheme.typography.bodyMedium.copy(lineHeight = 21.sp),
            color = colors.primaryText.copy(alpha = 0.90f),
        )
    }
}

@Composable
fun AiLoadingStateCard(
    stage: AiLoadingStage,
    colors: AiReportSurfaceColors,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(colors.cardBackground)
            .border(0.75.dp, colors.cardBorder, RoundedCornerShape(14.dp))
            .padding(horizontal = 18.dp, vertical = 22.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        CircularProgressIndicator(
            modifier = Modifier.size(26.dp),
            strokeWidth = 2.5.dp,
            color = colors.accent,
        )
        Text(
            text = stringResource(
                when (stage) {
                    AiLoadingStage.GROUNDING -> R.string.ai_loading_grounding
                    AiLoadingStage.SYNTHESIZING -> R.string.ai_loading_synthesizing
                },
            ),
            style = MaterialTheme.typography.bodyMedium,
            fontWeight = FontWeight.Medium,
            color = colors.primaryText,
        )
    }
}

@Composable
fun AiReportFooterBar(
    source: AiReportSource,
    modelId: String?,
    warningMessage: String?,
    hasGeminiKey: Boolean,
    refreshing: Boolean,
    onRefresh: () -> Unit,
    onOpenSettings: () -> Unit,
    colors: AiReportSurfaceColors,
    sources: List<String> = emptyList(),
) {
    Column(
        modifier = Modifier.fillMaxWidth(),
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        if (!warningMessage.isNullOrBlank()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(colors.cardBackground)
                    .border(0.75.dp, colors.calloutBorder, RoundedCornerShape(10.dp))
                    .padding(horizontal = 10.dp, vertical = 7.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Info,
                    contentDescription = null,
                    tint = colors.accent,
                    modifier = Modifier.size(15.dp),
                )
                Text(
                    text = warningMessage,
                    style = MaterialTheme.typography.bodySmall,
                    color = colors.primaryText,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f),
                )
            }
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = when (source) {
                    AiReportSource.GEMINI -> {
                        val modelLabel = GeminiModel.displayNameFor(modelId)
                        stringResource(R.string.ai_badge_gemini, modelLabel)
                    }
                    AiReportSource.OPENAI_COMPATIBLE -> {
                        val modelLabel = modelId?.takeIf { it.isNotBlank() } ?: "OpenAI"
                        stringResource(R.string.ai_badge_openai, modelLabel)
                    }
                    AiReportSource.FALLBACK -> stringResource(R.string.ai_badge_fallback)
                },
                style = MaterialTheme.typography.labelSmall,
                color = colors.secondaryText,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )

            if (!hasGeminiKey) {
                Text(
                    text = stringResource(R.string.ai_action_connect_ai),
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = FontWeight.SemiBold,
                    color = colors.accent,
                    maxLines = 1,
                    modifier = Modifier
                        .clip(RoundedCornerShape(100.dp))
                        .clickable(onClick = onOpenSettings)
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                )
            }

            Row(
                modifier = Modifier
                    .clip(RoundedCornerShape(100.dp))
                    .background(colors.chipBackground)
                    .clickable(enabled = !refreshing, onClick = onRefresh)
                    .padding(horizontal = 10.dp, vertical = 5.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (refreshing) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(13.dp),
                        strokeWidth = 1.75.dp,
                        color = colors.primaryText,
                    )
                } else {
                    Icon(
                        imageVector = Icons.Rounded.Refresh,
                        contentDescription = stringResource(R.string.ai_action_refresh),
                        tint = colors.primaryText,
                        modifier = Modifier.size(13.dp),
                    )
                }
                Text(
                    text = stringResource(R.string.ai_action_refresh),
                    style = MaterialTheme.typography.labelSmall,
                    fontWeight = FontWeight.Medium,
                    color = colors.primaryText,
                    maxLines = 1,
                )
            }
        }
    }
}
