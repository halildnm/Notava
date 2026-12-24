package com.music.bitchord.data.ai

import com.music.bitchord.data.model.Song
import kotlinx.serialization.Serializable

/** Which engine produced a cached or freshly generated music report or AI DJ session. */
@Serializable
enum class AiReportSource {
    GEMINI,
    OPENAI_COMPATIBLE,
    FALLBACK,
}

/** User-selectable AI backend provider in Notava AI settings. */
@Serializable
enum class AiProviderKind(val wireId: String) {
    GEMINI("gemini"),
    OPENAI_COMPATIBLE("openai_compatible"),
    ;

    companion object {
        fun fromWireId(id: String?): AiProviderKind =
            entries.firstOrNull { it.wireId.equals(id?.trim(), ignoreCase = true) } ?: GEMINI
    }
}

/** Quick-fill templates for privacy-first open-source / OpenAI-compatible AI endpoints. */
enum class OpenAiPreset(
    val label: String,
    val baseUrl: String,
    val defaultModel: String,
    val requiresApiKey: Boolean,
) {
    OLLAMA_LOCAL("Ollama (LAN)", "http://192.168.1.10:11434/v1", "llama3.2", requiresApiKey = false),
    OPENROUTER("OpenRouter", "https://openrouter.ai/api/v1", "meta-llama/llama-3.3-70b-instruct:free", requiresApiKey = true),
    GROQ("Groq", "https://api.groq.com/openai/v1", "llama-3.3-70b-versatile", requiresApiKey = true),
    CUSTOM("Custom", "https://api.openai.com/v1", "gpt-4o-mini", requiresApiKey = true),
}

/** Supported Google Gemini models selectable in Notava AI settings (all Free-tier compatible). */
@Serializable
enum class GeminiModel(
    val id: String,
    val displayName: String,
    val defaultThinkingLevel: String,
) {
    FLASH_3_5_LITE("gemini-3.5-flash-lite", "Gemini 3.5 Flash-Lite", "MINIMAL"),
    HELIUM("gemini-helium", "Gemini Helium", "LOW"),
    FLASH_3_8("gemini-3.8-flash", "Gemini 3.8 Flash", "LOW"),
    FLASH_3_6("gemini-3.6-flash", "Gemini 3.6 Flash", "LOW"),
    ;

    companion object {
        val DEFAULT: GeminiModel = FLASH_3_5_LITE

        /**
         * Resolves a saved model ID, automatically migrating retired/deprecated
         * Gemini 2.0 / 2.5 IDs to [DEFAULT] (`gemini-3.5-flash-lite`).
         */
        fun fromId(id: String?): GeminiModel {
            val cleaned = id?.trim().orEmpty()
            return entries.firstOrNull { it.id == cleaned } ?: DEFAULT
        }

        fun displayNameFor(id: String?): String {
            val cleaned = id?.trim().orEmpty()
            if (cleaned.isEmpty()) return DEFAULT.displayName
            return entries.firstOrNull { it.id == cleaned }?.displayName ?: cleaned
        }

        /** Selected model first, followed by active free-tier peers for 404/503/429 failover. */
        fun fallbackOrder(preferred: GeminiModel): List<GeminiModel> =
            (listOf(preferred) + entries).distinct()
    }
}

/** Structured AI report describing a song's genre, story, significance, and musical craft. */
@Serializable
data class SongAiReport(
    val cacheKey: String,
    val videoId: String,
    val title: String,
    val artist: String,
    val languageTag: String,
    val generatedAtMs: Long,
    val source: AiReportSource,
    val modelId: String? = null,
    val primaryGenre: String,
    val subgenres: List<String> = emptyList(),
    val era: String? = null,
    val moodTags: List<String> = emptyList(),
    val overview: String,
    val significance: String,
    val musicalAnalysis: String,
    val lyricalThemes: String? = null,
    val similarVibe: List<String> = emptyList(),
    val sources: List<String> = emptyList(),
)

/** Structured AI report describing an artist's genre identity, history, influence, and milestones. */
@Serializable
data class ArtistAiReport(
    val cacheKey: String,
    val browseId: String,
    val artistName: String,
    val languageTag: String,
    val generatedAtMs: Long,
    val source: AiReportSource,
    val modelId: String? = null,
    val primaryGenre: String,
    val subgenres: List<String> = emptyList(),
    val origin: String? = null,
    val activeYears: String? = null,
    val overview: String,
    val significance: String,
    val musicalStyle: String,
    val keyMilestones: List<String> = emptyList(),
    val funFacts: List<String> = emptyList(),
    val sources: List<String> = emptyList(),
)

/** Artist page metadata passed from the artist profile UI into grounding and synthesis. */
data class ArtistReportContext(
    val browseId: String,
    val name: String,
    val youtubeBio: String? = null,
    val subscriberCount: String? = null,
    val monthlyListeners: String? = null,
    val topSongs: List<String> = emptyList(),
    val albums: List<String> = emptyList(),
)

/** Progress stages surfaced while generating a report. */
enum class AiLoadingStage {
    GROUNDING,
    SYNTHESIZING,
}

/** Where the currently active Gemini API key came from. */
enum class AiKeyOrigin {
    USER_CUSTOM,
    BUILD_CONFIG,
    NONE,
}

/** Result of testing an AI provider endpoint, credentials, and model combination. */
sealed interface AiConnectionTestResult {
    data object Success : AiConnectionTestResult
    data class Failure(
        val reason: String,
        val httpCode: Int? = null,
    ) : AiConnectionTestResult
}

/** Single curated track idea proposed by the AI DJ before YouTube Music resolution. */
@Serializable
data class AiDjTrackIdea(
    val title: String,
    val artist: String,
    val reason: String = "",
    val targetBpm: Int? = null,
)

/** Structured curation plan returned by Gemini, OpenAI-compatible, or the on-device DJ engine. */
@Serializable
data class AiDjBlueprint(
    val sessionTitle: String,
    val curatorNote: String,
    val moodTags: List<String> = emptyList(),
    val recommendedFlow: String = "WARMUP_PEAK_COOLDOWN",
    val tracks: List<AiDjTrackIdea> = emptyList(),
    val source: AiReportSource = AiReportSource.FALLBACK,
    val modelId: String? = null,
)

/** Serializable resolved track entry inside an [AiDjSession]. */
@Serializable
data class AiDjTrackEntry(
    val videoId: String,
    val title: String,
    val artist: String,
    val thumbnailUrl: String? = null,
    val durationText: String? = null,
    val artistId: String? = null,
    val albumId: String? = null,
    val albumName: String? = null,
    val reason: String = "",
    val matchedFromIdea: String? = null,
) {
    fun toSong(): Song = Song(
        videoId = videoId,
        title = title,
        artist = artist,
        thumbnailUrl = thumbnailUrl,
        durationText = durationText,
        artistId = artistId,
        albumId = albumId,
        albumName = albumName,
    )

    companion object {
        fun fromSong(
            song: Song,
            reason: String = "",
            matchedFromIdea: String? = null,
        ): AiDjTrackEntry = AiDjTrackEntry(
            videoId = song.videoId,
            title = song.title,
            artist = song.artist,
            thumbnailUrl = song.thumbnailUrl,
            durationText = song.durationText,
            artistId = song.artistId,
            albumId = song.albumId,
            albumName = song.albumName,
            reason = reason,
            matchedFromIdea = matchedFromIdea,
        )
    }
}

/** Complete resolved & playable AI DJ session persisted in local history. */
@Serializable
data class AiDjSession(
    val id: String,
    val prompt: String,
    val title: String,
    val curatorNote: String,
    val moodTags: List<String> = emptyList(),
    val flowMode: String = "AUTO",
    val entries: List<AiDjTrackEntry> = emptyList(),
    val source: AiReportSource = AiReportSource.FALLBACK,
    val modelId: String? = null,
    val createdAtMs: Long,
    val usedTasteDna: Boolean = true,
    val seedSongTitle: String? = null,
    val warningMessage: String? = null,
) {
    fun songs(): List<Song> = entries.map { it.toSong() }
}

/** Live progress stages displayed during an AI DJ generation pass. */
enum class AiDjStage {
    ANALYZING_INTENT,
    CURATING,
    RESOLVING_TRACKS,
    ORDERING_FLOW,
}

/** One-tap vibe refinement adjustments for an existing AI DJ session. */
enum class AiDjRefinement {
    MORE_ENERGETIC,
    MORE_CHILL,
    MORE_DISCOVERY,
    MORE_FAMILIAR,
    MORE_TURKISH,
    HARMONIC_ORDER,
}

/** User-selectable DJ track ordering override in Notava AI DJ. */
enum class AiDjFlowPreference {
    AUTO,
    WARMUP_PEAK_COOLDOWN,
    RISING_TEMPO,
    HARMONIC_CAMELOT,
    KEEP_CURATOR_ORDER,
}

