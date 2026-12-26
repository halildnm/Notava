package com.music.bitchord.data.ai

import android.util.Log
import com.music.bitchord.data.lyrics.Genius
import com.music.bitchord.data.lyrics.GeniusAnnotationsFetch
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationMatcher
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.lyrics.LyricsTranslation
import com.music.bitchord.data.lyrics.SongLyricAnnotations
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Deferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.StateFlow
import java.util.concurrent.ConcurrentHashMap

sealed interface LyricAnnotationsOutcome {
    data class Ready(val annotations: SongLyricAnnotations) : LyricAnnotationsOutcome
    data object NeedsAiProvider : LyricAnnotationsOutcome
    data class Failed(val message: String) : LyricAnnotationsOutcome
}

sealed interface SingleLineExplainOutcome {
    data class Ready(val annotation: LyricAnnotation) : SingleLineExplainOutcome
    data object NeedsAiProvider : SingleLineExplainOutcome
    data class Failed(val message: String) : SingleLineExplainOutcome
}

/**
 * Smart Hybrid orchestrator for Genius-style lyric annotations:
 * 1. Silently checks free Genius community referents once per song and caches them.
 * 2. Lets the listener run full-song AI analysis (Gemini or OpenAI-compatible/Ollama)
 *    on demand — either when Genius has no notes or to switch from Genius to AI.
 * 3. Supports instant Genius <-> AI source switching once both exist in cache.
 * 4. Explains any single un-annotated line on demand via long-press and persists it.
 */
object LyricAnnotationsRepository {
    private const val TAG = "NotavaLyricAnnRepo"

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val inFlightGenius = ConcurrentHashMap<String, Deferred<GeniusAnnotationsFetch>>()
    private val inFlightAi = ConcurrentHashMap<String, Deferred<LyricAnnotationsOutcome>>()
    private val inFlightSingle = ConcurrentHashMap<String, Deferred<SingleLineExplainOutcome>>()

    val cacheRevision: StateFlow<Int> get() = LyricAnnotationsCache.revision

    fun cached(
        song: Song,
        lines: List<LyricLine>,
        languageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
    ): SongLyricAnnotations? {
        if (lines.isEmpty()) return null
        val key = LyricAnnotationsCacheEngine.trackKey(song)
        val entry = LyricAnnotationsCache.get(key) ?: return null
        return entry.projectForLines(lines, languageTag)
    }

    /**
     * Quietly fetches keyless Genius community annotations if not yet checked for [song].
     * Never consumes AI quota. Safe to invoke automatically when the Lyrics panel opens.
     */
    suspend fun ensureGeniusLoaded(
        song: Song,
        lines: List<LyricLine>,
        languageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
    ): SongLyricAnnotations = ensureGeniusLoadedWith(
        song = song,
        lines = lines,
        languageTag = languageTag,
        fetcher = Genius::annotationsDetailed,
    )

    internal suspend fun ensureGeniusLoadedWith(
        song: Song,
        lines: List<LyricLine>,
        languageTag: String,
        fetcher: suspend (title: String, artist: String) -> GeniusAnnotationsFetch,
    ): SongLyricAnnotations {
        val key = LyricAnnotationsCacheEngine.trackKey(song)
        val existing = LyricAnnotationsCache.get(key)
        if (existing != null && existing.geniusChecked) {
            return existing.projectForLines(lines, languageTag)
        }

        val running = inFlightGenius[key]
        val fetchOutcome = if (running != null && running.isActive) {
            running.await()
        } else {
            val deferred = scope.async {
                runCatching {
                    fetcher(song.title, song.artist)
                }.onFailure { err ->
                    Log.w(TAG, "Genius annotations lookup failed for ${song.title}", err)
                }.getOrElse { GeniusAnnotationsFetch.NetworkError }
            }
            val raced = inFlightGenius.putIfAbsent(key, deferred)
            val active = raced ?: deferred
            if (raced != null) deferred.cancel()
            try {
                active.await()
            } finally {
                if (raced == null) inFlightGenius.remove(key, deferred)
            }
        }

        val current = LyricAnnotationsCache.get(key)
        if (fetchOutcome is GeniusAnnotationsFetch.NetworkError) {
            // Never mark geniusChecked=true on transient offline/HTTP failures so
            // opening lyrics again once back online retries automatically.
            return current?.projectForLines(lines, languageTag) ?: SongLyricAnnotations(
                trackKey = key,
                languageTag = languageTag,
                generatedAtMs = System.currentTimeMillis(),
                activeSource = LyricAnnotationOrigin.GENIUS,
                annotations = emptyList(),
                geniusChecked = false,
                hasGenius = false,
                hasAi = false,
            )
        }

        val referents = (fetchOutcome as? GeniusAnnotationsFetch.Found)?.result?.referents.orEmpty()
        val fingerprint = LyricAnnotationMatcher.fingerprintLyrics(lines)
        val now = System.currentTimeMillis()

        val alignedPreview = if (referents.isNotEmpty()) {
            LyricAnnotationMatcher.alignGeniusReferents(referents, lines)
        } else {
            emptyList()
        }

        val updated = (current ?: CachedSongLyricAnnotations(cacheKey = key)).copy(
            lyricsFingerprint = current?.lyricsFingerprint?.takeIf { it.isNotBlank() } ?: fingerprint,
            updatedAtMs = now,
            geniusChecked = true,
            geniusReferents = referents,
            activeSource = when {
                current != null && current.aiAnnotations.isNotEmpty() && current.activeSource != LyricAnnotationOrigin.GENIUS ->
                    current.activeSource
                alignedPreview.isNotEmpty() -> LyricAnnotationOrigin.GENIUS
                current != null && current.aiAnnotations.isNotEmpty() -> current.aiOrigin ?: LyricAnnotationOrigin.GEMINI
                else -> LyricAnnotationOrigin.GENIUS
            },
        )
        LyricAnnotationsCache.put(updated)
        return updated.projectForLines(lines, languageTag)
    }

    /**
     * Generates full-song AI lyric annotations using the active configured provider
     * (Gemini or OpenAI-compatible/Ollama) and activates the AI layer.
     */
    suspend fun generateAiAnnotations(
        song: Song,
        lines: List<LyricLine>,
        forceRefresh: Boolean = false,
        languageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
    ): LyricAnnotationsOutcome {
        if (lines.isEmpty()) return LyricAnnotationsOutcome.Failed("No lyrics available")

        val key = LyricAnnotationsCacheEngine.trackKey(song)
        val fingerprint = LyricAnnotationMatcher.fingerprintLyrics(lines)
        val normLang = LyricAnnotationsCacheEngine.normalizeLanguage(languageTag)

        if (!forceRefresh) {
            val existing = LyricAnnotationsCache.get(key)
            val hasMatchingAi = existing != null &&
                existing.lyricsFingerprint == fingerprint &&
                existing.aiAnnotations.isNotEmpty() &&
                existing.aiLanguageTag != null &&
                LyricAnnotationsCacheEngine.normalizeLanguage(existing.aiLanguageTag) == normLang
            if (hasMatchingAi && existing != null) {
                val switched = existing.copy(
                    activeSource = existing.aiOrigin ?: LyricAnnotationOrigin.GEMINI,
                    updatedAtMs = System.currentTimeMillis(),
                )
                LyricAnnotationsCache.put(switched)
                return LyricAnnotationsOutcome.Ready(switched.projectForLines(lines, languageTag))
            }
        }

        if (!AiKeyStore.hasActiveProvider()) {
            return LyricAnnotationsOutcome.NeedsAiProvider
        }

        val flightKey = "$key:$normLang:$fingerprint"
        val running = inFlightAi[flightKey]
        if (running != null && running.isActive) {
            return running.await()
        }

        val deferred = scope.async {
            val provider = AiKeyStore.providerKind.value
            val result: Result<Pair<List<LyricAnnotation>, Pair<LyricAnnotationOrigin, String?>>> = when (provider) {
                AiProviderKind.GEMINI -> {
                    val apiKey = AiKeyStore.effectiveApiKey()
                    if (apiKey.isBlank()) {
                        return@async LyricAnnotationsOutcome.NeedsAiProvider
                    }
                    runCatching {
                        val (annotations, modelId) = GeminiAiClient.generateLyricAnnotations(
                            apiKey = apiKey,
                            model = AiKeyStore.selectedModel.value,
                            song = song,
                            lines = lines,
                            languageTag = languageTag,
                        )
                        annotations to (LyricAnnotationOrigin.GEMINI to modelId)
                    }
                }
                AiProviderKind.OPENAI_COMPATIBLE -> {
                    val baseUrl = AiKeyStore.openAiBaseUrl.value
                    val model = AiKeyStore.openAiModel.value
                    val apiKey = AiKeyStore.openAiApiKey.value
                    if (baseUrl.isBlank() || model.isBlank()) {
                        return@async LyricAnnotationsOutcome.NeedsAiProvider
                    }
                    runCatching {
                        val annotations = OpenAiCompatibleAiClient.generateLyricAnnotations(
                            baseUrl = baseUrl,
                            apiKey = apiKey,
                            model = model,
                            song = song,
                            lines = lines,
                            languageTag = languageTag,
                        )
                        annotations to (LyricAnnotationOrigin.OPENAI_COMPATIBLE to model.trim())
                    }
                }
            }

            result.fold(
                onSuccess = { (annotations, meta) ->
                    val (origin, modelId) = meta
                    val current = LyricAnnotationsCache.get(key)
                    val sameFingerprint = current?.lyricsFingerprint == fingerprint
                    val updated = (current ?: CachedSongLyricAnnotations(cacheKey = key)).copy(
                        lyricsFingerprint = fingerprint,
                        updatedAtMs = System.currentTimeMillis(),
                        aiLanguageTag = languageTag,
                        aiOrigin = origin,
                        aiModelId = modelId,
                        aiAnnotations = annotations,
                        singleLineAnnotations = if (sameFingerprint) current?.singleLineAnnotations.orEmpty() else emptyList(),
                        activeSource = origin,
                    )
                    LyricAnnotationsCache.put(updated)
                    LyricAnnotationsOutcome.Ready(updated.projectForLines(lines, languageTag))
                },
                onFailure = { err ->
                    Log.w(TAG, "AI lyric annotations failed ($provider)", err)
                    LyricAnnotationsOutcome.Failed(
                        AiMusicReportRepository.formatWarning(err, languageTag, provider),
                    )
                },
            )
        }

        inFlightAi[flightKey] = deferred
        return try {
            deferred.await()
        } finally {
            inFlightAi.remove(flightKey, deferred)
        }
    }

    /**
     * Switches instantaneously between cached Genius and cached AI annotations for [song].
     */
    fun switchSource(
        song: Song,
        lines: List<LyricLine>,
        targetGenius: Boolean,
        languageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
    ): SongLyricAnnotations? {
        val key = LyricAnnotationsCacheEngine.trackKey(song)
        val existing = LyricAnnotationsCache.get(key) ?: return null
        val nextSource = if (targetGenius) {
            LyricAnnotationOrigin.GENIUS
        } else {
            existing.aiOrigin ?: LyricAnnotationOrigin.GEMINI
        }
        val updated = existing.copy(
            activeSource = nextSource,
            updatedAtMs = System.currentTimeMillis(),
        )
        LyricAnnotationsCache.put(updated)
        return updated.projectForLines(lines, languageTag)
    }

    /**
     * On-demand explanation for a single un-annotated line triggered by long-press.
     * Merges the resulting note into the song's local cache so the line highlights immediately.
     */
    suspend fun explainSingleLine(
        song: Song,
        lines: List<LyricLine>,
        lineIndex: Int,
        languageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
    ): SingleLineExplainOutcome {
        if (lineIndex !in lines.indices) return SingleLineExplainOutcome.Failed("Invalid lyric line")

        val key = LyricAnnotationsCacheEngine.trackKey(song)
        val fingerprint = LyricAnnotationMatcher.fingerprintLyrics(lines)
        val existing = LyricAnnotationsCache.get(key)
        existing?.projectForLines(lines, languageTag)?.annotationForLine(lineIndex)?.let { already ->
            return SingleLineExplainOutcome.Ready(already)
        }

        if (!AiKeyStore.hasActiveProvider()) {
            return SingleLineExplainOutcome.NeedsAiProvider
        }

        val normLang = LyricAnnotationsCacheEngine.normalizeLanguage(languageTag)
        val flightKey = "$key:$fingerprint:$lineIndex:$normLang"
        val running = inFlightSingle[flightKey]
        if (running != null && running.isActive) {
            return running.await()
        }

        val deferred = scope.async {
            val provider = AiKeyStore.providerKind.value
            val result: Result<LyricAnnotation> = when (provider) {
                AiProviderKind.GEMINI -> {
                    val apiKey = AiKeyStore.effectiveApiKey()
                    if (apiKey.isBlank()) {
                        return@async SingleLineExplainOutcome.NeedsAiProvider
                    }
                    runCatching {
                        GeminiAiClient.explainSingleLyricLine(
                            apiKey = apiKey,
                            model = AiKeyStore.selectedModel.value,
                            song = song,
                            lines = lines,
                            targetIndex = lineIndex,
                            languageTag = languageTag,
                        ).first
                    }
                }
                AiProviderKind.OPENAI_COMPATIBLE -> {
                    val baseUrl = AiKeyStore.openAiBaseUrl.value
                    val model = AiKeyStore.openAiModel.value
                    val apiKey = AiKeyStore.openAiApiKey.value
                    if (baseUrl.isBlank() || model.isBlank()) {
                        return@async SingleLineExplainOutcome.NeedsAiProvider
                    }
                    runCatching {
                        OpenAiCompatibleAiClient.explainSingleLyricLine(
                            baseUrl = baseUrl,
                            apiKey = apiKey,
                            model = model,
                            song = song,
                            lines = lines,
                            targetIndex = lineIndex,
                            languageTag = languageTag,
                        )
                    }
                }
            }

            result.fold(
                onSuccess = { annotation ->
                    val tagged = annotation.copy(languageTag = languageTag)
                    val current = LyricAnnotationsCache.get(key)
                    val sameFingerprint = current?.lyricsFingerprint == fingerprint
                    val prevSingles = if (sameFingerprint) {
                        current?.singleLineAnnotations.orEmpty().filterNot { existingAnn ->
                            val existingLang = existingAnn.languageTag
                            lineIndex in existingAnn.lineIndices &&
                                (existingLang == null ||
                                    LyricAnnotationsCacheEngine.normalizeLanguage(existingLang) == normLang)
                        }
                    } else {
                        emptyList()
                    }
                    val updated = (current ?: CachedSongLyricAnnotations(cacheKey = key)).copy(
                        lyricsFingerprint = fingerprint,
                        updatedAtMs = System.currentTimeMillis(),
                        singleLineAnnotations = prevSingles + tagged,
                    )
                    LyricAnnotationsCache.put(updated)
                    SingleLineExplainOutcome.Ready(tagged)
                },
                onFailure = { err ->
                    Log.w(TAG, "Single-line AI explanation failed ($provider)", err)
                    SingleLineExplainOutcome.Failed(
                        AiMusicReportRepository.formatWarning(err, languageTag, provider),
                    )
                },
            )
        }

        inFlightSingle[flightKey] = deferred
        return try {
            deferred.await()
        } finally {
            inFlightSingle.remove(flightKey, deferred)
        }
    }

    suspend fun translateAnnotation(
        text: String,
        targetLanguageTag: String = AiMusicReportRepository.resolveAppLanguageTag(),
    ): LyricsTranslation.TextTranslationResult =
        LyricsTranslation.translateText(text = text, targetLanguageTag = targetLanguageTag)
}
