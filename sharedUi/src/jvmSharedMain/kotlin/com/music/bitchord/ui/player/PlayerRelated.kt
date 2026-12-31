package com.music.bitchord.ui.player

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.gestures.snapping.SnapPosition
import androidx.compose.foundation.gestures.snapping.rememberSnapFlingBehavior
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.PlaylistPlay
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import coil3.compose.AsyncImage
import com.music.bitchord.data.model.Song
import com.music.bitchord.sharedui.resources.Res
import com.music.bitchord.sharedui.resources.play_next
import com.music.bitchord.sharedui.resources.related_empty
import com.music.bitchord.sharedui.resources.related_load_failed
import com.music.bitchord.sharedui.resources.retry
import com.music.bitchord.sharedui.resources.you_might_also_like
import com.music.bitchord.ui.components.ExplicitSongTitle
import com.music.bitchord.ui.components.longPressMenuClickable
import com.music.bitchord.ui.components.thumbnailBorder
import com.music.bitchord.ui.components.trackArtSize
import com.music.bitchord.ui.haptics.Haptic
import com.music.bitchord.ui.haptics.rememberHaptics
import com.music.bitchord.ui.icons.BitChordIcons
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.jetbrains.compose.resources.stringResource

private const val ROWS_PER_COLUMN = 4
private val RELATED_ROW_HEIGHT = 52.dp
private val RELATED_ROW_GAP = 2.dp
private val RELATED_ART_SIZE = 44.dp
private val RELATED_CONTENT_HEIGHT = RELATED_ROW_HEIGHT * ROWS_PER_COLUMN + RELATED_ROW_GAP * (ROWS_PER_COLUMN - 1)

/**
 * YouTube Music-style "You might also like" section inside the player:
 * displays pure YouTube Music related tracks in horizontally snap-scrolling
 * 4-row stacked columns, with a quick Play Next button on every row.
 *
 * Loads strictly on demand when [active] becomes true, updates automatically
 * whenever [song] changes for continuous chain discovery, and reuses the
 * session-scoped LRU cache in [PlayerHost] so reopening costs zero network I/O.
 */
@Composable
internal fun PlayerRelatedSection(
    song: Song,
    active: Boolean,
    showDragHandle: Boolean,
    controlsLocked: Boolean,
    onPlaySong: (Song) -> Unit,
    onPlayNext: (Song) -> Unit,
    onLongPressSong: (Song) -> Unit,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val host = PlayerPlatform.host
    val haptics = rememberHaptics()
    val density = LocalDensity.current
    val dismissThresholdPx = with(density) { 34.dp.toPx() }
    val listState = rememberLazyListState()
    val horizontalPadding = if (showDragHandle) PLAYER_GUTTER else 0.dp

    val songKey = remember(song.videoId, song.title, song.artist) {
        "${song.videoId}|${song.title}|${song.artist}"
    }
    var songs by remember(songKey) { mutableStateOf(host.cachedRelatedTracks(song)) }
    var loading by remember(songKey) { mutableStateOf(false) }
    var failed by remember(songKey) { mutableStateOf(false) }
    var retryNonce by remember(songKey) { mutableIntStateOf(0) }

    LaunchedEffect(songKey) {
        listState.scrollToItem(0)
    }

    LaunchedEffect(songKey, active, retryNonce) {
        if (!active) return@LaunchedEffect
        val cached = if (retryNonce == 0) host.cachedRelatedTracks(song) else null
        if (cached != null) {
            songs = cached
            failed = false
            loading = false
            return@LaunchedEffect
        }
        loading = true
        failed = false
        val result = host.loadRelatedTracks(song)
        result.fold(
            onSuccess = { loaded ->
                songs = loaded
                failed = false
            },
            onFailure = {
                failed = true
            },
        )
        loading = false
    }

    val dismissGesture = if (showDragHandle) {
        Modifier.pointerInput(onDismiss) {
            var draggedY = 0f
            detectVerticalDragGestures(
                onDragStart = { draggedY = 0f },
                onVerticalDrag = { _, dragAmount ->
                    if (dragAmount > 0f) {
                        draggedY += dragAmount
                    }
                },
                onDragEnd = {
                    if (draggedY >= dismissThresholdPx) {
                        haptics.play(Haptic.Tap)
                        onDismiss()
                    }
                    draggedY = 0f
                },
                onDragCancel = { draggedY = 0f },
            )
        }
    } else {
        Modifier
    }

    Column(
        modifier = modifier.fillMaxWidth(),
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .then(dismissGesture),
        ) {
            if (showDragHandle) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                            onClick = {
                                haptics.play(Haptic.Tap)
                                onDismiss()
                            },
                        )
                        .padding(top = 6.dp, bottom = 10.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .width(36.dp)
                            .height(4.dp)
                            .clip(CircleShape)
                            .background(Color.White.copy(alpha = 0.34f)),
                    )
                }
            }

            Text(
                text = stringResource(Res.string.you_might_also_like),
                style = MaterialTheme.typography.titleLarge.copy(
                    fontSize = 20.sp,
                    fontWeight = FontWeight.Bold,
                ),
                color = Color.White,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .padding(horizontal = horizontalPadding)
                    .padding(bottom = 8.dp)
                    .semantics { heading() },
            )
        }

        val currentSongs = songs
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxWidth()
                .height(RELATED_CONTENT_HEIGHT),
        ) {
            val columnWidth = (maxWidth - horizontalPadding * 2 - 28.dp).coerceIn(220.dp, 380.dp)
            when {
                loading && currentSongs.isNullOrEmpty() -> {
                    RelatedLoadingRow(
                        columnWidth = columnWidth,
                        horizontalPadding = horizontalPadding,
                    )
                }
                failed && currentSongs.isNullOrEmpty() -> {
                    RelatedStatusMessage(
                        message = stringResource(Res.string.related_load_failed),
                        actionLabel = stringResource(Res.string.retry),
                        onAction = { retryNonce++ },
                        horizontalPadding = horizontalPadding,
                    )
                }
                currentSongs.isNullOrEmpty() -> {
                    RelatedStatusMessage(
                        message = stringResource(Res.string.related_empty),
                        actionLabel = null,
                        onAction = null,
                        horizontalPadding = horizontalPadding,
                    )
                }
                else -> {
                    val pages = remember(currentSongs) { currentSongs.chunked(ROWS_PER_COLUMN) }
                    val fling = rememberSnapFlingBehavior(
                        lazyListState = listState,
                        snapPosition = SnapPosition.Start,
                    )
                    LazyRow(
                        state = listState,
                        flingBehavior = fling,
                        contentPadding = PaddingValues(horizontal = horizontalPadding),
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        itemsIndexed(
                            items = pages,
                            key = { pageIdx, page ->
                                "page_${pageIdx}_${page.firstOrNull()?.videoId.orEmpty()}"
                            },
                        ) { _, columnSongs ->
                            Column(
                                modifier = Modifier.width(columnWidth),
                                verticalArrangement = Arrangement.spacedBy(RELATED_ROW_GAP),
                            ) {
                                columnSongs.forEach { track ->
                                    RelatedTrackRow(
                                        song = track,
                                        locked = controlsLocked,
                                        onPlay = {
                                            haptics.play(Haptic.Tap)
                                            onPlaySong(track)
                                        },
                                        onPlayNext = {
                                            haptics.play(Haptic.Tap)
                                            onPlayNext(track)
                                        },
                                        onLongPress = {
                                            haptics.play(Haptic.Select)
                                            onLongPressSong(track)
                                        },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun RelatedTrackRow(
    song: Song,
    locked: Boolean,
    onPlay: () -> Unit,
    onPlayNext: () -> Unit,
    onLongPress: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    var queuedRecently by remember(song.videoId) { mutableStateOf(false) }
    val playNextLabel = stringResource(Res.string.play_next)

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .height(RELATED_ROW_HEIGHT)
            .clip(RoundedCornerShape(10.dp))
            .longPressMenuClickable(
                enabled = !locked,
                onClick = onPlay,
                onLongClick = onLongPress,
            )
            .padding(vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AsyncImage(
            model = rememberRemoteArtworkUrl(song),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .trackArtSize(RELATED_ART_SIZE, song.isVideo)
                .clip(RoundedCornerShape(7.dp))
                .thumbnailBorder(RoundedCornerShape(7.dp))
                .background(Color.White.copy(alpha = 0.08f)),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            ExplicitSongTitle(
                song = song,
                style = MaterialTheme.typography.titleMedium.copy(
                    fontSize = 15.sp,
                    fontWeight = FontWeight.SemiBold,
                ),
                color = Color.White.copy(alpha = 0.95f),
            )
            Text(
                text = song.artist,
                style = MaterialTheme.typography.bodyMedium.copy(fontSize = 13.sp),
                color = Color.White.copy(alpha = 0.62f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(6.dp))
        Box(
            modifier = Modifier
                .size(38.dp)
                .clip(CircleShape)
                .clickable(
                    enabled = !locked,
                    role = Role.Button,
                    onClick = {
                        onPlayNext()
                        queuedRecently = true
                        scope.launch {
                            delay(1_500L)
                            queuedRecently = false
                        }
                    },
                )
                .semantics { contentDescription = playNextLabel },
            contentAlignment = Alignment.Center,
        ) {
            Crossfade(
                targetState = queuedRecently,
                animationSpec = tween(160),
                label = "relatedPlayNextAck",
            ) { checked ->
                Icon(
                    imageVector = if (checked) BitChordIcons.Check else Icons.Rounded.PlaylistPlay,
                    contentDescription = null,
                    tint = if (checked) Color.White else Color.White.copy(alpha = 0.80f),
                    modifier = Modifier.size(if (checked) 20.dp else 24.dp),
                )
            }
        }
    }
}

@Composable
private fun RelatedLoadingRow(
    columnWidth: Dp,
    horizontalPadding: Dp,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = horizontalPadding),
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        repeat(2) {
            Column(
                modifier = Modifier.width(columnWidth),
                verticalArrangement = Arrangement.spacedBy(RELATED_ROW_GAP),
            ) {
                repeat(ROWS_PER_COLUMN) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(RELATED_ROW_HEIGHT)
                            .padding(vertical = 5.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            modifier = Modifier
                                .size(RELATED_ART_SIZE)
                                .clip(RoundedCornerShape(7.dp))
                                .background(Color.White.copy(alpha = 0.10f)),
                        )
                        Spacer(Modifier.width(12.dp))
                        Column(
                            modifier = Modifier.weight(1f),
                            verticalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth(0.68f)
                                    .height(13.dp)
                                    .clip(RoundedCornerShape(4.dp))
                                    .background(Color.White.copy(alpha = 0.12f)),
                            )
                            Box(
                                modifier = Modifier
                                    .fillMaxWidth(0.42f)
                                    .height(11.dp)
                                    .clip(RoundedCornerShape(4.dp))
                                    .background(Color.White.copy(alpha = 0.08f)),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun RelatedStatusMessage(
    message: String,
    actionLabel: String?,
    onAction: (() -> Unit)?,
    horizontalPadding: Dp,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .height(RELATED_CONTENT_HEIGHT)
            .padding(horizontal = horizontalPadding),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            text = message,
            style = MaterialTheme.typography.bodyMedium,
            color = Color.White.copy(alpha = 0.68f),
        )
        if (actionLabel != null && onAction != null) {
            Spacer(Modifier.height(12.dp))
            Box(
                modifier = Modifier
                    .clip(CircleShape)
                    .background(Color.White.copy(alpha = 0.14f))
                    .clickable(role = Role.Button, onClick = onAction)
                    .padding(horizontal = 18.dp, vertical = 8.dp),
            ) {
                Text(
                    text = actionLabel,
                    style = MaterialTheme.typography.labelLarge,
                    color = Color.White,
                )
            }
        }
    }
}
