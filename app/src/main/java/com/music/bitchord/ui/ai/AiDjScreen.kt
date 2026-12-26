package com.music.bitchord.ui.ai

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.PlaylistAdd
import androidx.compose.material.icons.rounded.AutoAwesome
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.BookmarkAdd
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.History
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.WbSunny
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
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
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import coil3.compose.AsyncImage
import com.music.bitchord.R
import com.music.bitchord.data.ai.AiDjFlowPreference
import com.music.bitchord.data.ai.AiDjRefinement
import com.music.bitchord.data.ai.AiDjSession
import com.music.bitchord.data.ai.AiDjStage
import com.music.bitchord.data.ai.AiDjTrackEntry
import com.music.bitchord.data.ai.AiKeyStore
import com.music.bitchord.data.ai.AiReportSource
import com.music.bitchord.data.ai.GeminiModel
import com.music.bitchord.data.ai.dj.AiDjHistoryStore
import com.music.bitchord.data.ai.dj.AiDjRepository
import com.music.bitchord.data.model.PlaylistPrivacy
import com.music.bitchord.data.model.ROW_ART_PX
import com.music.bitchord.data.model.Song
import com.music.bitchord.data.model.artworkAt
import com.music.bitchord.data.playlist.SmartPlaylistEngine
import com.music.bitchord.data.playlist.SmartPlaylistKind
import com.music.bitchord.data.playlist.SmartPlaylistResult
import com.music.bitchord.ui.MainViewModel
import com.music.bitchord.ui.clipdiscover.MusicDnaSheet
import kotlinx.coroutines.launch

private data class QuickVibePreset(
    val labelRes: Int,
    val promptRes: Int,
)

private val QUICK_VIBE_PRESETS = listOf(
    QuickVibePreset(R.string.ai_dj_preset_night_drive, R.string.ai_dj_preset_night_drive_prompt),
    QuickVibePreset(R.string.ai_dj_preset_deep_focus, R.string.ai_dj_preset_deep_focus_prompt),
    QuickVibePreset(R.string.ai_dj_preset_morning_energy, R.string.ai_dj_preset_morning_energy_prompt),
    QuickVibePreset(R.string.ai_dj_preset_hidden_gems, R.string.ai_dj_preset_hidden_gems_prompt),
    QuickVibePreset(R.string.ai_dj_preset_rainy_evening, R.string.ai_dj_preset_rainy_evening_prompt),
    QuickVibePreset(R.string.ai_dj_preset_workout, R.string.ai_dj_preset_workout_prompt),
)

/**
 * Lightweight process-scoped holder keyed by [RouteEntry.id] so navigating
 * to an album/artist detail screen and returning preserves the active AI DJ
 * session and prevents duplicate auto-triggered LLM calls.
 */
internal data class AiDjRouteUiState(
    val promptText: String,
    val seedSong: Song?,
    val useTasteDna: Boolean,
    val flowPreference: AiDjFlowPreference,
    val activeSession: AiDjSession?,
    val autoTriggered: Boolean,
    val selectedSmartKind: SmartPlaylistKind?,
)

internal object AiDjRouteStateHolder {
    private const val MAX_ENTRIES = 8
    private val map = LinkedHashMap<Long, AiDjRouteUiState>(MAX_ENTRIES, 0.75f, true)

    @Synchronized
    fun get(routeId: Long): AiDjRouteUiState? = map[routeId]

    @Synchronized
    fun put(routeId: Long, state: AiDjRouteUiState) {
        map[routeId] = state
        while (map.size > MAX_ENTRIES) {
            val oldest = map.keys.firstOrNull() ?: break
            map.remove(oldest)
        }
    }

    @Synchronized
    fun clearForTest() {
        map.clear()
    }
}

/**
 * Unified Notava AI DJ & Smart Mixes hub hosted inside MainActivity's page stack.
 *
 * Combines:
 * - Natural-language AI DJ studio (prompt, Music DNA toggle + inspect sheet, DJ flow, 1-tap refinements)
 * - 4 instant on-device Smart Mixes (Never Skipped, Forgotten Gems, Night Mode, Morning Energy)
 * - Recent AI DJ session history
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun AiDjRouteHost(
    routeId: Long = 0L,
    initialPrompt: String?,
    initialSeedSong: Song?,
    initialSmartKind: SmartPlaylistKind? = null,
    viewModel: MainViewModel,
    contentPadding: PaddingValues,
    onPlaySongs: (songs: List<Song>, startIndex: Int, title: String) -> Unit,
    onQueueSongs: (songs: List<Song>) -> Unit,
    onOpenAiSettings: () -> Unit,
    onShowNotice: (String) -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val keyboard = LocalSoftwareKeyboardController.current

    val keyRev by AiKeyStore.revision.collectAsStateWithLifecycle()
    val providerLabel = remember(keyRev) { AiKeyStore.activeProviderDisplayLabel() }
    val recentSessions by AiDjHistoryStore.sessions.collectAsStateWithLifecycle()

    val savedState = remember(routeId) { if (routeId != 0L) AiDjRouteStateHolder.get(routeId) else null }

    var promptText by remember(routeId) { mutableStateOf(savedState?.promptText ?: initialPrompt.orEmpty()) }
    var seedSong by remember(routeId) { mutableStateOf(savedState?.seedSong ?: initialSeedSong) }
    var useTasteDna by remember(routeId) { mutableStateOf(savedState?.useTasteDna ?: true) }
    var flowPreference by remember(routeId) { mutableStateOf(savedState?.flowPreference ?: AiDjFlowPreference.AUTO) }
    var activeSession by remember(routeId) { mutableStateOf(savedState?.activeSession) }
    var autoTriggered by remember(routeId) { mutableStateOf(savedState?.autoTriggered ?: false) }
    var selectedSmartKind by remember(routeId) { mutableStateOf(savedState?.selectedSmartKind ?: initialSmartKind) }

    var generating by remember { mutableStateOf(false) }
    var stage by remember { mutableStateOf(AiDjStage.ANALYZING_INTENT) }
    var savingPlaylist by remember { mutableStateOf(false) }
    var showMusicDna by remember { mutableStateOf(false) }

    // Instant local Smart Mixes (loaded asynchronously on entry and on manual refresh).
    var smartMixes by remember { mutableStateOf<List<SmartPlaylistResult>>(emptyList()) }
    var smartMixesLoading by remember { mutableStateOf(true) }
    var smartMixRefreshNonce by remember { mutableIntStateOf(0) }

    LaunchedEffect(smartMixRefreshNonce) {
        smartMixesLoading = true
        smartMixes = SmartPlaylistEngine.buildAllLive()
        smartMixesLoading = false
    }

    // Keep route state persisted across back-stack excursions to detail pages.
    LaunchedEffect(
        routeId,
        promptText,
        seedSong,
        useTasteDna,
        flowPreference,
        activeSession,
        autoTriggered,
        selectedSmartKind,
    ) {
        if (routeId != 0L) {
            AiDjRouteStateHolder.put(
                routeId,
                AiDjRouteUiState(
                    promptText = promptText,
                    seedSong = seedSong,
                    useTasteDna = useTasteDna,
                    flowPreference = flowPreference,
                    activeSession = activeSession,
                    autoTriggered = autoTriggered,
                    selectedSmartKind = selectedSmartKind,
                ),
            )
        }
    }

    fun runGeneration(
        effectivePrompt: String = promptText,
        refinement: AiDjRefinement? = null,
    ) {
        if (generating) return
        if (effectivePrompt.isBlank() && seedSong == null) return
        keyboard?.hide()
        selectedSmartKind = null
        generating = true
        stage = AiDjStage.ANALYZING_INTENT
        val prev = activeSession
        scope.launch {
            try {
                val result = AiDjRepository.generateSession(
                    prompt = effectivePrompt,
                    seedSong = seedSong,
                    useTasteDna = useTasteDna,
                    flowPreference = flowPreference,
                    refinement = refinement,
                    previousSession = prev,
                    onStage = { stage = it },
                )
                activeSession = result
            } finally {
                generating = false
            }
        }
    }

    // Automatically generate on entry when launched from a song ("Start AI DJ flow") or vibe chip.
    LaunchedEffect(routeId, initialPrompt, initialSeedSong) {
        if (!autoTriggered && (!initialPrompt.isNullOrBlank() || initialSeedSong != null)) {
            autoTriggered = true
            runGeneration(effectivePrompt = initialPrompt.orEmpty())
        }
    }

    val activeSmartKind = selectedSmartKind
    val activeSmartResult = activeSmartKind?.let { kind -> smartMixes.firstOrNull { it.kind == kind } }
    val activeSmartSongs = activeSmartResult?.songs.orEmpty()

    CompositionLocalProvider(LocalContentColor provides MaterialTheme.colorScheme.onBackground) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                top = contentPadding.calculateTopPadding() + 8.dp,
                bottom = contentPadding.calculateBottomPadding() + 28.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // 1. Prompt studio card
            item(key = "dj_prompt_card") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp)
                        .clip(RoundedCornerShape(16.dp))
                        .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.42f))
                        .border(0.75.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.5f), RoundedCornerShape(16.dp))
                        .padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    // Seed song badge when anchored to a specific track
                    seedSong?.let { anchor ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(RoundedCornerShape(10.dp))
                                .background(MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.55f))
                                .padding(horizontal = 10.dp, vertical = 7.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.MusicNote,
                                contentDescription = null,
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(16.dp),
                            )
                            Text(
                                text = stringResource(R.string.ai_dj_seed_label, "${anchor.title} — ${anchor.artist}"),
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.SemiBold,
                                color = MaterialTheme.colorScheme.onSurface,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                modifier = Modifier.weight(1f),
                            )
                            Icon(
                                imageVector = Icons.Rounded.Close,
                                contentDescription = stringResource(R.string.remove),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier
                                    .size(18.dp)
                                    .clip(CircleShape)
                                    .clickable { seedSong = null },
                            )
                        }
                    }

                    OutlinedTextField(
                        value = promptText,
                        onValueChange = { promptText = it },
                        placeholder = {
                            Text(
                                text = stringResource(R.string.ai_dj_prompt_hint),
                                style = MaterialTheme.typography.bodyMedium,
                            )
                        },
                        minLines = 2,
                        maxLines = 4,
                        trailingIcon = if (promptText.isNotBlank()) {
                            {
                                IconButton(onClick = { promptText = "" }) {
                                    Icon(
                                        imageVector = Icons.Rounded.Close,
                                        contentDescription = stringResource(R.string.close),
                                    )
                                }
                            }
                        } else null,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    )

                    // Compact controls row: Music DNA toggle + inspect pill, DJ Flow selector, AI Provider settings
                    FlowRow(
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        TogglePill(
                            label = stringResource(R.string.ai_dj_toggle_dna),
                            selected = useTasteDna,
                            onClick = { useTasteDna = !useTasteDna },
                        )
                        Row(
                            modifier = Modifier
                                .clip(RoundedCornerShape(100.dp))
                                .background(MaterialTheme.colorScheme.surface)
                                .border(0.75.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.6f), RoundedCornerShape(100.dp))
                                .clickable { showMusicDna = true }
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.GraphicEq,
                                contentDescription = stringResource(R.string.clip_discover_dna_title),
                                tint = MaterialTheme.colorScheme.primary,
                                modifier = Modifier.size(14.dp),
                            )
                            Text(
                                text = stringResource(R.string.ai_dj_inspect_dna),
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = FontWeight.Medium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        TogglePill(
                            label = stringResource(flowLabelRes(flowPreference)),
                            selected = flowPreference != AiDjFlowPreference.AUTO,
                            onClick = { flowPreference = nextFlowPreference(flowPreference) },
                        )
                        Row(
                            modifier = Modifier
                                .clip(RoundedCornerShape(100.dp))
                                .background(MaterialTheme.colorScheme.surface)
                                .border(0.75.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.6f), RoundedCornerShape(100.dp))
                                .clickable(onClick = onOpenAiSettings)
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(5.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Settings,
                                contentDescription = stringResource(R.string.ai_settings_title),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(14.dp),
                            )
                            Text(
                                text = providerLabel ?: stringResource(R.string.ai_dj_engine_on_device),
                                style = MaterialTheme.typography.labelSmall,
                                fontWeight = FontWeight.Medium,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }

                    Button(
                        enabled = !generating && (promptText.isNotBlank() || seedSong != null),
                        onClick = { runGeneration() },
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        if (generating) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(16.dp),
                                strokeWidth = 2.dp,
                                color = MaterialTheme.colorScheme.onPrimary,
                            )
                            Spacer(Modifier.width(8.dp))
                            Text(stringResource(R.string.ai_dj_generating), maxLines = 1)
                        } else {
                            Icon(
                                imageVector = Icons.Rounded.AutoAwesome,
                                contentDescription = null,
                                modifier = Modifier.size(18.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(stringResource(R.string.ai_dj_generate), maxLines = 1)
                        }
                    }
                }
            }

            // 2. Quick Vibe preset chips
            item(key = "dj_presets") {
                Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Text(
                        text = stringResource(R.string.ai_dj_presets_title),
                        style = MaterialTheme.typography.labelLarge,
                        fontWeight = FontWeight.SemiBold,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 16.dp),
                    )
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(QUICK_VIBE_PRESETS, key = { it.labelRes }) { preset ->
                            val presetPrompt = stringResource(preset.promptRes)
                            Text(
                                text = stringResource(preset.labelRes),
                                style = MaterialTheme.typography.labelMedium,
                                fontWeight = FontWeight.Medium,
                                color = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier
                                    .clip(RoundedCornerShape(100.dp))
                                    .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.7f))
                                    .border(
                                        width = 0.75.dp,
                                        color = MaterialTheme.colorScheme.outline.copy(alpha = 0.45f),
                                        shape = RoundedCornerShape(100.dp),
                                    )
                                    .clickable(enabled = !generating) {
                                        promptText = presetPrompt
                                        runGeneration(effectivePrompt = presetPrompt)
                                    }
                                    .padding(horizontal = 12.dp, vertical = 8.dp),
                            )
                        }
                    }
                }
            }

            // 3. Instant local Smart Mixes horizontal strip
            item(key = "dj_instant_mixes") {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = stringResource(R.string.smart_playlists_title),
                            style = MaterialTheme.typography.labelLarge,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        IconButton(
                            onClick = { smartMixRefreshNonce++ },
                            modifier = Modifier.size(28.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Refresh,
                                contentDescription = stringResource(R.string.refresh),
                                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.size(16.dp),
                            )
                        }
                    }
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        items(SmartPlaylistKind.entries, key = { it.name }) { kind ->
                            val count = smartMixes.firstOrNull { it.kind == kind }?.songs?.size ?: 0
                            InstantSmartMixCard(
                                kind = kind,
                                count = count,
                                selected = kind == activeSmartKind,
                                onClick = {
                                    selectedSmartKind = if (selectedSmartKind == kind) null else kind
                                },
                            )
                        }
                    }
                }
            }

            // 4. Live generation progress indicator
            if (generating) {
                item(key = "dj_loading") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp)
                            .clip(RoundedCornerShape(14.dp))
                            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.55f))
                            .padding(16.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        CircularProgressIndicator(
                            modifier = Modifier.size(22.dp),
                            strokeWidth = 2.5.dp,
                        )
                        Text(
                            text = stringResource(stageLabelRes(stage)),
                            style = MaterialTheme.typography.bodyMedium,
                            fontWeight = FontWeight.Medium,
                            color = MaterialTheme.colorScheme.onSurface,
                        )
                    }
                }
            }

            // 5a. Selected Instant Smart Mix panel (when a local mix card is active)
            if (activeSmartKind != null && !generating) {
                item(key = "smart_mix_panel_${activeSmartKind.name}") {
                    val activeMixTitle = smartMixTitle(activeSmartKind)
                    InstantSmartMixHeader(
                        kind = activeSmartKind,
                        songs = activeSmartSongs,
                        saving = savingPlaylist,
                        onPlay = {
                            if (activeSmartSongs.isNotEmpty()) {
                                onPlaySongs(activeSmartSongs, 0, activeMixTitle)
                            }
                        },
                        onShuffle = {
                            if (activeSmartSongs.isNotEmpty()) {
                                onPlaySongs(activeSmartSongs.shuffled(), 0, activeMixTitle)
                            }
                        },
                        onQueue = {
                            if (activeSmartSongs.isNotEmpty()) onQueueSongs(activeSmartSongs)
                        },
                        onSavePlaylist = {
                            if (activeSmartSongs.isNotEmpty() && !savingPlaylist) {
                                savingPlaylist = true
                                viewModel.createPlaylistWithVideoIds(
                                    title = activeMixTitle,
                                    privacy = PlaylistPrivacy.PRIVATE,
                                    videoIds = activeSmartSongs.map { it.videoId },
                                    songs = activeSmartSongs,
                                ) { _, createdTitle, _ ->
                                    savingPlaylist = false
                                    onShowNotice(context.getString(R.string.smart_playlist_saved, createdTitle))
                                }
                            }
                        },
                        onClose = { selectedSmartKind = null },
                    )
                }

                if (smartMixesLoading) {
                    item(key = "smart_mix_loading") {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(100.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            CircularProgressIndicator(modifier = Modifier.size(26.dp))
                        }
                    }
                } else if (activeSmartSongs.isEmpty()) {
                    item(key = "smart_mix_empty") {
                        Text(
                            text = stringResource(R.string.smart_playlist_empty),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 20.dp, vertical = 10.dp),
                        )
                    }
                } else {
                    itemsIndexed(
                        items = activeSmartSongs,
                        key = { idx, s -> "sm_${activeSmartKind.name}_${s.videoId}_$idx" },
                    ) { idx, song ->
                        val activeMixTitle = smartMixTitle(activeSmartKind)
                        InstantSmartMixTrackRow(
                            song = song,
                            onClick = { onPlaySongs(activeSmartSongs, idx, activeMixTitle) },
                        )
                    }
                }
            }

            // 5b. Active AI DJ session result (when not viewing a local Smart Mix)
            val session = activeSession
            if (activeSmartKind == null && session != null && !generating) {
                item(key = "dj_session_header_${session.id}") {
                    SessionSummaryCard(
                        session = session,
                        saving = savingPlaylist,
                        onPlay = {
                            val songs = session.songs()
                            if (songs.isNotEmpty()) onPlaySongs(songs, 0, session.title)
                        },
                        onShuffle = {
                            val songs = session.songs().shuffled()
                            if (songs.isNotEmpty()) onPlaySongs(songs, 0, session.title)
                        },
                        onQueue = {
                            val songs = session.songs()
                            if (songs.isNotEmpty()) {
                                onQueueSongs(songs)
                            }
                        },
                        onSavePlaylist = {
                            val songs = session.songs()
                            if (songs.isNotEmpty() && !savingPlaylist) {
                                savingPlaylist = true
                                viewModel.createPlaylistWithVideoIds(
                                    title = session.title,
                                    privacy = PlaylistPrivacy.PRIVATE,
                                    videoIds = songs.map { it.videoId },
                                    songs = songs,
                                ) { _, createdTitle, _ ->
                                    savingPlaylist = false
                                    onShowNotice(context.getString(R.string.smart_playlist_saved, createdTitle))
                                }
                            }
                        },
                        onRefine = { ref -> runGeneration(effectivePrompt = session.prompt, refinement = ref) },
                    )
                }

                if (session.entries.isEmpty()) {
                    item(key = "dj_empty_result") {
                        Text(
                            text = stringResource(R.string.ai_dj_empty_result),
                            style = MaterialTheme.typography.bodyMedium,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
                        )
                    }
                } else {
                    itemsIndexed(
                        items = session.entries,
                        key = { idx, item -> "${session.id}_${item.videoId}_$idx" },
                    ) { idx, entry ->
                        AiDjTrackRow(
                            index = idx + 1,
                            entry = entry,
                            onClick = { onPlaySongs(session.songs(), idx, session.title) },
                            onRemove = {
                                val remaining = session.entries.filterIndexed { i, _ -> i != idx }
                                if (remaining.isEmpty()) {
                                    activeSession = null
                                    AiDjHistoryStore.delete(session.id)
                                } else {
                                    val updated = session.copy(entries = remaining)
                                    activeSession = updated
                                    AiDjHistoryStore.save(updated)
                                }
                            },
                        )
                    }
                }
            }

            // 6. Recent AI DJ sessions history
            val historyToShow = recentSessions.filter { it.id != activeSession?.id && it.entries.isNotEmpty() }
            if (historyToShow.isNotEmpty()) {
                item(key = "dj_history_heading") {
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp)
                            .padding(top = 6.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.History,
                            contentDescription = null,
                            tint = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.size(16.dp),
                        )
                        Text(
                            text = stringResource(R.string.ai_dj_recent_sessions),
                            style = MaterialTheme.typography.titleSmall,
                            fontWeight = FontWeight.SemiBold,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                items(historyToShow, key = { "hist_${it.id}" }) { saved ->
                    RecentAiDjSessionRow(
                        session = saved,
                        onOpen = {
                            selectedSmartKind = null
                            promptText = saved.prompt
                            activeSession = saved
                        },
                        onDelete = { AiDjHistoryStore.delete(saved.id) },
                    )
                }
            }
        }

        if (showMusicDna) {
            MusicDnaSheet(onDismiss = { showMusicDna = false })
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SessionSummaryCard(
    session: AiDjSession,
    saving: Boolean,
    onPlay: () -> Unit,
    onShuffle: () -> Unit,
    onQueue: () -> Unit,
    onSavePlaylist: () -> Unit,
    onRefine: (AiDjRefinement) -> Unit,
) {
    val hasSongs = session.entries.isNotEmpty()
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.45f))
            .border(0.75.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.5f), RoundedCornerShape(16.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        // Title + engine badge
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = session.title,
                    style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold,
                    color = MaterialTheme.colorScheme.onBackground,
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
                val engineLabel = when (session.source) {
                    AiReportSource.GEMINI -> stringResource(
                        R.string.ai_badge_gemini,
                        GeminiModel.displayNameFor(session.modelId),
                    )
                    AiReportSource.OPENAI_COMPATIBLE -> stringResource(
                        R.string.ai_badge_openai,
                        session.modelId?.takeIf { it.isNotBlank() } ?: "OpenAI",
                    )
                    AiReportSource.FALLBACK -> stringResource(R.string.ai_dj_engine_on_device)
                }
                Text(
                    text = "${stringResource(R.string.ai_dj_tracks_count, session.entries.size)} · $engineLabel",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }

        if (!session.warningMessage.isNullOrBlank()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.7f))
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Info,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.size(16.dp),
                )
                Text(
                    text = session.warningMessage,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurface,
                    modifier = Modifier.weight(1f),
                )
            }
        }

        if (session.curatorNote.isNotBlank()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.primaryContainer.copy(alpha = 0.35f))
                    .padding(12.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Icon(
                        imageVector = Icons.Rounded.GraphicEq,
                        contentDescription = null,
                        tint = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.size(15.dp),
                    )
                    Text(
                        text = stringResource(R.string.ai_dj_curator_note),
                        style = MaterialTheme.typography.labelMedium,
                        fontWeight = FontWeight.Bold,
                        color = MaterialTheme.colorScheme.primary,
                    )
                }
                Text(
                    text = session.curatorNote,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurface,
                )
            }
        }

        if (session.moodTags.isNotEmpty()) {
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                session.moodTags.forEach { tag ->
                    Text(
                        text = tag,
                        style = MaterialTheme.typography.labelSmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        modifier = Modifier
                            .clip(RoundedCornerShape(100.dp))
                            .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.75f))
                            .padding(horizontal = 9.dp, vertical = 4.dp),
                    )
                }
            }
        }

        // Action bar
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(
                onClick = onPlay,
                enabled = hasSongs,
                modifier = Modifier.weight(1f),
            ) {
                Icon(Icons.Rounded.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.play), maxLines = 1)
            }
            OutlinedButton(
                onClick = onShuffle,
                enabled = hasSongs,
                modifier = Modifier.weight(1f),
            ) {
                Icon(Icons.Rounded.Shuffle, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.shuffle), maxLines = 1)
            }
            IconButton(
                enabled = hasSongs,
                onClick = onQueue,
                colors = IconButtonDefaults.iconButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.75f)),
            ) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.PlaylistAdd,
                    contentDescription = stringResource(R.string.ai_dj_queue_all),
                )
            }
            IconButton(
                enabled = hasSongs && !saving,
                onClick = onSavePlaylist,
                colors = IconButtonDefaults.iconButtonColors(contentColor = MaterialTheme.colorScheme.onSurface),
                modifier = Modifier
                    .size(40.dp)
                    .clip(RoundedCornerShape(12.dp))
                    .background(MaterialTheme.colorScheme.surface.copy(alpha = 0.75f)),
            ) {
                if (saving) {
                    CircularProgressIndicator(modifier = Modifier.size(16.dp), strokeWidth = 2.dp)
                } else {
                    Icon(
                        imageVector = Icons.Rounded.BookmarkAdd,
                        contentDescription = stringResource(R.string.smart_playlist_save_copy),
                    )
                }
            }
        }

        // 1-tap refinement ("Tune this vibe") chips
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
            ) {
                Icon(
                    imageVector = Icons.Rounded.Tune,
                    contentDescription = null,
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(14.dp),
                )
                Text(
                    text = stringResource(R.string.ai_dj_tune_vibe),
                    style = MaterialTheme.typography.labelMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                AiDjRefinement.entries.forEach { ref ->
                    Text(
                        text = stringResource(refinementLabelRes(ref)),
                        style = MaterialTheme.typography.labelSmall,
                        fontWeight = FontWeight.Medium,
                        color = MaterialTheme.colorScheme.onSurface,
                        modifier = Modifier
                            .clip(RoundedCornerShape(100.dp))
                            .background(MaterialTheme.colorScheme.surface)
                            .border(0.75.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.5f), RoundedCornerShape(100.dp))
                            .clickable { onRefine(ref) }
                            .padding(horizontal = 10.dp, vertical = 6.dp),
                    )
                }
            }
        }
    }
}

@Composable
private fun AiDjTrackRow(
    index: Int,
    entry: AiDjTrackEntry,
    onClick: () -> Unit,
    onRemove: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.32f))
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "$index",
            style = MaterialTheme.typography.labelMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.width(22.dp),
        )
        AsyncImage(
            model = entry.thumbnailUrl?.artworkAt(ROW_ART_PX),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        )
        Spacer(Modifier.width(12.dp))
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(1.dp),
        ) {
            Text(
                text = entry.title,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onBackground,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = listOfNotNull(entry.artist.takeIf { it.isNotBlank() }, entry.durationText)
                    .joinToString(" · "),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (entry.reason.isNotBlank()) {
                Text(
                    text = entry.reason,
                    style = MaterialTheme.typography.labelSmall,
                    fontStyle = FontStyle.Italic,
                    color = MaterialTheme.colorScheme.primary.copy(alpha = 0.88f),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
        IconButton(
            onClick = onRemove,
            modifier = Modifier.size(32.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Close,
                contentDescription = stringResource(R.string.ai_dj_remove_track),
                tint = MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.7f),
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

@Composable
private fun RecentAiDjSessionRow(
    session: AiDjSession,
    onOpen: () -> Unit,
    onDelete: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.28f))
            .clickable(onClick = onOpen)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = Icons.Rounded.AutoAwesome,
            contentDescription = null,
            tint = MaterialTheme.colorScheme.primary,
            modifier = Modifier.size(18.dp),
        )
        Spacer(Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = session.title,
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onBackground,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = "${stringResource(R.string.ai_dj_tracks_count, session.entries.size)} · ${session.prompt}",
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onDelete, modifier = Modifier.size(32.dp)) {
            Icon(
                imageVector = Icons.Rounded.DeleteOutline,
                contentDescription = stringResource(R.string.remove),
                tint = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.size(18.dp),
            )
        }
    }
}

@Composable
private fun TogglePill(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    Text(
        text = label,
        style = MaterialTheme.typography.labelSmall,
        fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
        color = if (selected) MaterialTheme.colorScheme.onPrimary else MaterialTheme.colorScheme.onSurface,
        modifier = Modifier
            .clip(RoundedCornerShape(100.dp))
            .background(if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.surface)
            .border(
                width = 0.75.dp,
                color = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outline.copy(alpha = 0.6f),
                shape = RoundedCornerShape(100.dp),
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 6.dp),
    )
}

private fun nextFlowPreference(current: AiDjFlowPreference): AiDjFlowPreference {
    val list = AiDjFlowPreference.entries
    return list[(list.indexOf(current) + 1) % list.size]
}

private fun flowLabelRes(pref: AiDjFlowPreference): Int = when (pref) {
    AiDjFlowPreference.AUTO -> R.string.ai_dj_flow_auto
    AiDjFlowPreference.WARMUP_PEAK_COOLDOWN -> R.string.ai_dj_flow_arc
    AiDjFlowPreference.RISING_TEMPO -> R.string.ai_dj_flow_rising
    AiDjFlowPreference.HARMONIC_CAMELOT -> R.string.ai_dj_flow_harmonic
    AiDjFlowPreference.KEEP_CURATOR_ORDER -> R.string.ai_dj_flow_curator
}

private fun stageLabelRes(stage: AiDjStage): Int = when (stage) {
    AiDjStage.ANALYZING_INTENT -> R.string.ai_dj_stage_intent
    AiDjStage.CURATING -> R.string.ai_dj_stage_curating
    AiDjStage.RESOLVING_TRACKS -> R.string.ai_dj_stage_resolving
    AiDjStage.ORDERING_FLOW -> R.string.ai_dj_stage_ordering
}

private fun refinementLabelRes(ref: AiDjRefinement): Int = when (ref) {
    AiDjRefinement.MORE_ENERGETIC -> R.string.ai_dj_refine_energetic
    AiDjRefinement.MORE_CHILL -> R.string.ai_dj_refine_chill
    AiDjRefinement.MORE_DISCOVERY -> R.string.ai_dj_refine_discovery
    AiDjRefinement.MORE_FAMILIAR -> R.string.ai_dj_refine_familiar
    AiDjRefinement.MORE_TURKISH -> R.string.ai_dj_refine_turkish
    AiDjRefinement.HARMONIC_ORDER -> R.string.ai_dj_refine_harmonic
}

@Composable
private fun InstantSmartMixCard(
    kind: SmartPlaylistKind,
    count: Int,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val (colors, icon) = smartMixStyle(kind)
    Box(
        modifier = Modifier
            .width(152.dp)
            .height(98.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(Brush.linearGradient(colors))
            .border(
                width = if (selected) 2.dp else 0.5.dp,
                color = if (selected) Color.White else Color.White.copy(alpha = 0.22f),
                shape = RoundedCornerShape(16.dp),
            )
            .clickable(onClick = onClick)
            .padding(12.dp),
    ) {
        Column(
            modifier = Modifier.fillMaxSize(),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            Icon(
                imageVector = icon,
                contentDescription = null,
                tint = Color.White,
                modifier = Modifier.size(20.dp),
            )
            Column {
                Text(
                    text = smartMixTitle(kind),
                    style = MaterialTheme.typography.titleSmall,
                    fontWeight = FontWeight.Bold,
                    color = Color.White,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = stringResource(R.string.smart_playlist_track_count, count),
                    style = MaterialTheme.typography.labelSmall,
                    color = Color.White.copy(alpha = 0.85f),
                )
            }
        }
    }
}

@Composable
private fun InstantSmartMixHeader(
    kind: SmartPlaylistKind,
    songs: List<Song>,
    saving: Boolean,
    onPlay: () -> Unit,
    onShuffle: () -> Unit,
    onQueue: () -> Unit,
    onSavePlaylist: () -> Unit,
    onClose: () -> Unit,
) {
    val hasSongs = songs.isNotEmpty()
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(16.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.45f))
            .border(0.75.dp, MaterialTheme.colorScheme.outline.copy(alpha = 0.45f), RoundedCornerShape(16.dp))
            .padding(14.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = smartMixTitle(kind),
                    style = MaterialTheme.typography.titleMedium,
                    fontWeight = FontWeight.Bold,
                    color = MaterialTheme.colorScheme.onBackground,
                )
                Text(
                    text = smartMixSubtitle(kind),
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            IconButton(onClick = onClose, modifier = Modifier.size(32.dp)) {
                Icon(
                    imageVector = Icons.Rounded.Close,
                    contentDescription = stringResource(R.string.close),
                    tint = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Button(
                enabled = hasSongs,
                onClick = onPlay,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.weight(1f),
            ) {
                Icon(Icons.Rounded.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.play), maxLines = 1)
            }
            OutlinedButton(
                enabled = hasSongs,
                onClick = onShuffle,
                shape = RoundedCornerShape(12.dp),
                modifier = Modifier.weight(1f),
            ) {
                Icon(Icons.Rounded.Shuffle, contentDescription = null, modifier = Modifier.size(16.dp))
                Spacer(Modifier.width(4.dp))
                Text(stringResource(R.string.shuffle), maxLines = 1)
            }
            IconButton(
                enabled = hasSongs,
                onClick = onQueue,
                colors = IconButtonDefaults.iconButtonColors(
                    containerColor = MaterialTheme.colorScheme.surface,
                ),
            ) {
                Icon(
                    imageVector = Icons.AutoMirrored.Rounded.PlaylistAdd,
                    contentDescription = stringResource(R.string.add_to_queue),
                )
            }
            IconButton(
                enabled = hasSongs && !saving,
                onClick = onSavePlaylist,
                colors = IconButtonDefaults.iconButtonColors(
                    containerColor = MaterialTheme.colorScheme.surface,
                ),
            ) {
                if (saving) {
                    CircularProgressIndicator(modifier = Modifier.size(18.dp), strokeWidth = 2.dp)
                } else {
                    Icon(
                        imageVector = Icons.Rounded.BookmarkAdd,
                        contentDescription = stringResource(R.string.smart_playlist_save_copy),
                    )
                }
            }
        }
    }
}

@Composable
private fun InstantSmartMixTrackRow(
    song: Song,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clip(RoundedCornerShape(12.dp))
            .background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = 0.30f))
            .clickable(onClick = onClick)
            .padding(8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        AsyncImage(
            model = song.thumbnailUrl?.artworkAt(ROW_ART_PX),
            contentDescription = null,
            contentScale = ContentScale.Crop,
            modifier = Modifier
                .size(48.dp)
                .clip(RoundedCornerShape(8.dp))
                .background(MaterialTheme.colorScheme.surfaceVariant),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = song.title,
                style = MaterialTheme.typography.bodyLarge,
                fontWeight = FontWeight.Medium,
                color = MaterialTheme.colorScheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = song.artist,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        song.durationText?.takeIf { it.isNotBlank() }?.let { dur ->
            Text(
                text = dur,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(end = 6.dp),
            )
        }
    }
}

private fun smartMixStyle(kind: SmartPlaylistKind): Pair<List<Color>, ImageVector> = when (kind) {
    SmartPlaylistKind.NEVER_SKIPPED -> listOf(Color(0xFF8E24AA), Color(0xFFE91E63)) to Icons.Rounded.Favorite
    SmartPlaylistKind.FORGOTTEN_GEMS -> listOf(Color(0xFF00695C), Color(0xFF26A69A)) to Icons.Rounded.AutoAwesome
    SmartPlaylistKind.NIGHT_MODE -> listOf(Color(0xFF1A237E), Color(0xFF3949AB)) to Icons.Rounded.Bedtime
    SmartPlaylistKind.MORNING_ENERGY -> listOf(Color(0xFFEF6C00), Color(0xFFFFA726)) to Icons.Rounded.WbSunny
}

@Composable
private fun smartMixTitle(kind: SmartPlaylistKind): String = when (kind) {
    SmartPlaylistKind.NEVER_SKIPPED -> stringResource(R.string.smart_playlist_never_skipped)
    SmartPlaylistKind.FORGOTTEN_GEMS -> stringResource(R.string.smart_playlist_forgotten_gems)
    SmartPlaylistKind.NIGHT_MODE -> stringResource(R.string.smart_playlist_night_mode)
    SmartPlaylistKind.MORNING_ENERGY -> stringResource(R.string.smart_playlist_morning_energy)
}

@Composable
private fun smartMixSubtitle(kind: SmartPlaylistKind): String = when (kind) {
    SmartPlaylistKind.NEVER_SKIPPED -> stringResource(R.string.smart_playlist_never_skipped_desc)
    SmartPlaylistKind.FORGOTTEN_GEMS -> stringResource(R.string.smart_playlist_forgotten_gems_desc)
    SmartPlaylistKind.NIGHT_MODE -> stringResource(R.string.smart_playlist_night_mode_desc)
    SmartPlaylistKind.MORNING_ENERGY -> stringResource(R.string.smart_playlist_morning_energy_desc)
}
