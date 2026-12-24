package com.music.bitchord.data.ai.dj

import android.content.Context
import android.util.Log
import com.music.bitchord.data.ai.AiDjBlueprint
import com.music.bitchord.data.ai.AiDjFlowPreference
import com.music.bitchord.data.ai.AiDjRefinement
import com.music.bitchord.data.ai.AiDjSession
import com.music.bitchord.data.ai.AiDjStage
import com.music.bitchord.data.ai.AiKeyStore
import com.music.bitchord.data.ai.AiMusicReportRepository
import com.music.bitchord.data.ai.AiProviderKind
import com.music.bitchord.data.ai.AiReportSource
import com.music.bitchord.data.ai.GeminiAiClient
import com.music.bitchord.data.ai.OpenAiCompatibleAiClient
import com.music.bitchord.data.model.Song
import com.music.bitchord.data.taste.TasteBrain
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import java.util.UUID

/**
 * Lightweight cross-window bus allowing player panes (inside NowPlayingScreen's
 * sheet) and report sheets to collapse the player and open [AppRoute.AiDj]
 * without modifying `sharedUi` interfaces or bloating `MainActivity`.
 */
object AiDjLaunchBus {
    data class LaunchRequest(
        val initialPrompt: String? = null,
        val seedSong: Song? = null,
    )

    private val _pending = MutableStateFlow<LaunchRequest?>(null)
    val pending: StateFlow<LaunchRequest?> = _pending.asStateFlow()

    fun launch(prompt: String? = null, seedSong: Song? = null) {
        _pending.value = LaunchRequest(initialPrompt = prompt, seedSong = seedSong)
    }

    fun clear() {
        _pending.value = null
    }
}

/**
 * End-to-end orchestrator for Notava AI DJ:
 * 1. Parses natural-language intent deterministically via [PromptIntentParser].
 * 2. Optionally builds a privacy-preserving Music DNA context via [AiDjContextBuilder].
 * 3. Curates via active AI provider (Gemini or OpenAI-compatible/Ollama), or falls back
 *    seamlessly to [OnDeviceVibeDjEngine] when no provider is configured or an error occurs.
 * 4. Resolves curated track ideas into real playable YouTube Music tracks via [AiDjTrackResolver].
 * 5. Applies optional Camelot / DJ Flow ordering and persists the session to [AiDjHistoryStore].
 */
object AiDjRepository {
    private const val TAG = "NotavaAiDjRepo"

    fun init(context: Context) {
        AiDjHistoryStore.init(context)
    }

    suspend fun generateSession(
        prompt: String,
        seedSong: Song? = null,
        useTasteDna: Boolean = true,
        flowPreference: AiDjFlowPreference = AiDjFlowPreference.AUTO,
        refinement: AiDjRefinement? = null,
        previousSession: AiDjSession? = null,
        languageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
        onStage: (AiDjStage) -> Unit = {},
    ): AiDjSession = withContext(Dispatchers.IO) {
        val cleanPrompt = prompt.trim().ifBlank {
            if (seedSong != null) {
                if (languageTag.lowercase().startsWith("tr")) {
                    "${seedSong.title} (${seedSong.artist}) atmosferinde akıcı bir çalma listesi"
                } else {
                    "A smooth playlist flowing from ${seedSong.title} by ${seedSong.artist}"
                }
            } else {
                ""
            }
        }

        // Fast-path: pure harmonic re-order of an existing session without spending quota
        if (refinement == AiDjRefinement.HARMONIC_ORDER && previousSession != null && previousSession.entries.size >= 3) {
            onStage(AiDjStage.ORDERING_FLOW)
            previousSession.entries.forEach { TasteBrain.loadAnalysisBlocking(it.videoId) }
            val (reordered, appliedMode) = AiDjTrackResolver.applyFlowOrdering(
                entries = previousSession.entries,
                flowPreference = AiDjFlowPreference.HARMONIC_CAMELOT,
                recommendedFlowName = "HARMONIC_CAMELOT",
                seedSong = seedSong,
                analysisOf = TasteBrain::analysisFor,
            )
            val updated = previousSession.copy(
                id = UUID.randomUUID().toString(),
                entries = reordered,
                flowMode = appliedMode,
                createdAtMs = System.currentTimeMillis(),
            )
            AiDjHistoryStore.save(updated)
            return@withContext updated
        }

        onStage(AiDjStage.ANALYZING_INTENT)
        val intent = PromptIntentParser.parse(cleanPrompt, refinement = refinement)
        val tasteSummary = if (useTasteDna) AiDjContextBuilder.summarizeTaste(TasteBrain.snapshot()) else null
        val contextBlock = AiDjContextBuilder.formatContextBlock(
            intent = intent,
            tasteSummary = tasteSummary,
            seedSong = seedSong,
            refinement = refinement,
            previousSession = previousSession,
        )

        onStage(AiDjStage.CURATING)
        val provider = AiKeyStore.providerKind.value
        var warningMessage: String? = null
        var llmBlueprint: AiDjBlueprint? = null

        val llmOutcome: Result<AiDjBlueprint>? = when (provider) {
            AiProviderKind.GEMINI -> {
                val apiKey = AiKeyStore.effectiveApiKey()
                if (apiKey.isNotBlank()) {
                    runCatching {
                        GeminiAiClient.generateAiDjBlueprint(
                            apiKey = apiKey,
                            model = AiKeyStore.selectedModel.value,
                            userPrompt = cleanPrompt,
                            contextBlock = contextBlock,
                            targetCount = intent.targetCount,
                            languageTag = languageTag,
                        )
                    }
                } else null
            }
            AiProviderKind.OPENAI_COMPATIBLE -> {
                if (AiKeyStore.isOpenAiConfigured()) {
                    runCatching {
                        OpenAiCompatibleAiClient.generateAiDjBlueprint(
                            baseUrl = AiKeyStore.openAiBaseUrl.value,
                            apiKey = AiKeyStore.openAiApiKey.value,
                            model = AiKeyStore.openAiModel.value,
                            userPrompt = cleanPrompt,
                            contextBlock = contextBlock,
                            targetCount = intent.targetCount,
                            languageTag = languageTag,
                        )
                    }
                } else null
            }
        }

        llmOutcome?.fold(
            onSuccess = { blueprint -> llmBlueprint = blueprint },
            onFailure = { err ->
                Log.w(TAG, "AI DJ curation ($provider) failed; falling back to on-device engine", err)
                warningMessage = AiMusicReportRepository.formatWarning(err, languageTag, provider)
            },
        )

        val resolvedTitle: String
        val resolvedNote: String
        val resolvedMoods: List<String>
        val resolvedSource: AiReportSource
        val resolvedModelId: String?
        val recommendedFlow: String
        var entries = if (llmBlueprint != null) {
            val bp = llmBlueprint!!
            onStage(AiDjStage.RESOLVING_TRACKS)
            val matched = AiDjTrackResolver.resolveIdeas(
                ideas = bp.tracks,
                promptText = cleanPrompt,
                seedSong = seedSong,
            )
            if (matched.size >= 4) {
                resolvedTitle = bp.sessionTitle
                resolvedNote = bp.curatorNote
                resolvedMoods = bp.moodTags
                resolvedSource = bp.source
                resolvedModelId = bp.modelId
                recommendedFlow = bp.recommendedFlow
                matched
            } else {
                // Supplement with on-device engine if too few LLM ideas resolved cleanly
                val local = OnDeviceVibeDjEngine.curate(
                    intent = intent,
                    languageTag = languageTag,
                    useTasteDna = useTasteDna,
                    seedSong = seedSong,
                    refinement = refinement,
                )
                resolvedTitle = bp.sessionTitle.ifBlank { local.title }
                resolvedNote = bp.curatorNote.ifBlank { local.curatorNote }
                resolvedMoods = bp.moodTags.ifEmpty { local.moodTags }
                resolvedSource = if (matched.isNotEmpty()) bp.source else AiReportSource.FALLBACK
                resolvedModelId = if (matched.isNotEmpty()) bp.modelId else null
                recommendedFlow = bp.recommendedFlow
                (matched + local.entries).distinctBy { it.videoId }.take(intent.targetCount)
            }
        } else {
            onStage(AiDjStage.RESOLVING_TRACKS)
            val exclude = if (refinement != null && previousSession != null) {
                previousSession.entries.map { it.videoId }.toSet()
            } else {
                emptySet()
            }
            val local = OnDeviceVibeDjEngine.curate(
                intent = intent,
                languageTag = languageTag,
                useTasteDna = useTasteDna,
                seedSong = seedSong,
                refinement = refinement,
                excludeVideoIds = exclude,
            )
            resolvedTitle = local.title
            resolvedNote = local.curatorNote
            resolvedMoods = local.moodTags
            resolvedSource = AiReportSource.FALLBACK
            resolvedModelId = null
            recommendedFlow = intent.preferredFlow.name
            local.entries
        }

        onStage(AiDjStage.ORDERING_FLOW)
        entries.forEach { TasteBrain.loadAnalysisBlocking(it.videoId) }
        val effectiveFlowPref = if (refinement == AiDjRefinement.HARMONIC_ORDER) {
            AiDjFlowPreference.HARMONIC_CAMELOT
        } else {
            flowPreference
        }
        val (orderedEntries, appliedFlow) = AiDjTrackResolver.applyFlowOrdering(
            entries = entries,
            flowPreference = effectiveFlowPref,
            recommendedFlowName = recommendedFlow,
            seedSong = seedSong,
            analysisOf = TasteBrain::analysisFor,
        )
        entries = orderedEntries

        val session = AiDjSession(
            id = UUID.randomUUID().toString(),
            prompt = cleanPrompt,
            title = resolvedTitle,
            curatorNote = resolvedNote,
            moodTags = resolvedMoods,
            flowMode = appliedFlow,
            entries = entries,
            source = resolvedSource,
            modelId = resolvedModelId,
            createdAtMs = System.currentTimeMillis(),
            usedTasteDna = useTasteDna,
            seedSongTitle = seedSong?.let { "${it.title} — ${it.artist}" },
            warningMessage = warningMessage,
        )
        if (entries.isNotEmpty()) {
            AiDjHistoryStore.save(session)
        }
        session
    }
}
