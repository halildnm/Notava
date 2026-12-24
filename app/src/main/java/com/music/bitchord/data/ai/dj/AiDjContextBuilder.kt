package com.music.bitchord.data.ai.dj

import com.music.bitchord.data.ai.AiDjRefinement
import com.music.bitchord.data.ai.AiDjSession
import com.music.bitchord.data.model.Song
import com.music.bitchord.data.taste.TasteProfileSnapshot
import com.music.bitchord.data.taste.TimeSlot
import java.time.LocalDateTime
import kotlin.math.roundToInt

/**
 * Compact, privacy-preserving snapshot of the listener's on-device Music DNA
 * sent to the AI DJ curator when "Include My Music DNA" is enabled.
 * Never exports raw listening history or timestamps.
 */
data class AiDjContextSummary(
    val topArtists: List<String>,
    val topGenres: List<String>,
    val mutedArtists: List<String>,
    val timeSlot: TimeSlot,
    val preferredBpm: Int?,
    val preferredEnergy: Float?,
)

object AiDjContextBuilder {
    private const val MAX_TOP_ARTISTS = 6
    private const val MAX_TOP_GENRES = 6
    private const val MAX_MUTED_ARTISTS = 15

    fun summarizeTaste(
        snapshot: TasteProfileSnapshot,
        nowMs: Long = System.currentTimeMillis(),
        hourOfDay: Int = LocalDateTime.now().hour,
    ): AiDjContextSummary {
        val muted = snapshot.mutedArtists.sorted().take(MAX_MUTED_ARTISTS)
        val mutedSet = snapshot.mutedArtists

        val topArtists = snapshot.artistAffinities.entries
            .asSequence()
            .filter { it.key !in mutedSet }
            .map { it.key to it.value.decayedAt(nowMs) }
            .filter { it.second > 0.4 }
            .sortedByDescending { it.second }
            .take(MAX_TOP_ARTISTS)
            .map { it.first }
            .toList()

        val topGenres = snapshot.genreAffinities.entries
            .asSequence()
            .map { it.key to it.value.decayedAt(nowMs) }
            .filter { it.second > 0.3 }
            .sortedByDescending { it.second }
            .take(MAX_TOP_GENRES)
            .map { it.first }
            .toList()

        val acoustic = snapshot.acousticTaste
        return AiDjContextSummary(
            topArtists = topArtists,
            topGenres = topGenres,
            mutedArtists = muted,
            timeSlot = TimeSlot.forHour(hourOfDay),
            preferredBpm = acoustic?.bpmMean?.takeIf { it > 40.0 }?.roundToInt(),
            preferredEnergy = acoustic?.energyMean?.toFloat()?.coerceIn(0f, 1f),
        )
    }

    fun formatContextBlock(
        intent: ParsedDjIntent,
        tasteSummary: AiDjContextSummary?,
        seedSong: Song? = null,
        refinement: AiDjRefinement? = null,
        previousSession: AiDjSession? = null,
    ): String = buildString {
        appendLine("Parsed intent hints:")
        appendLine("- Energy target: ${intent.energy.name}")
        intent.minBpm?.let { appendLine("- Minimum BPM: $it") }
        intent.maxBpm?.let { appendLine("- Maximum BPM: $it") }
        appendLine("- Recommended DJ flow: ${intent.preferredFlow.name}")
        val discoveryPct = (intent.discoveryBias * 100f).roundToInt()
        appendLine("- Discovery vs familiarity balance: $discoveryPct% fresh discovery / ${100 - discoveryPct}% familiar favorites")
        if (intent.preferTurkish) {
            appendLine("- Strong preference for Turkish music / regional artists where fitting")
        }
        if (intent.genreHints.isNotEmpty()) {
            appendLine("- Genre cues: ${intent.genreHints.joinToString(", ")}")
        }
        if (intent.eraTags.isNotEmpty()) {
            appendLine("- Era cues: ${intent.eraTags.joinToString(", ")}")
        }

        if (seedSong != null) {
            appendLine()
            appendLine("Anchor / starting seed song (start from or build seamlessly out of this vibe):")
            appendLine("- \"${seedSong.title}\" by ${seedSong.artist}")
        }

        if (tasteSummary != null) {
            appendLine()
            appendLine("Listener Music DNA (optional personalization — match vibe first, personalize subtly):")
            appendLine("- Current time of day: ${tasteSummary.timeSlot.name}")
            if (tasteSummary.topArtists.isNotEmpty()) {
                appendLine("- Listener's favorite artists: ${tasteSummary.topArtists.joinToString(", ")}")
            }
            if (tasteSummary.topGenres.isNotEmpty()) {
                appendLine("- Listener's favorite genres: ${tasteSummary.topGenres.joinToString(", ")}")
            }
            tasteSummary.preferredBpm?.let { bpm ->
                appendLine("- Listener's typical acoustic tempo: ~$bpm BPM")
            }
            if (tasteSummary.mutedArtists.isNotEmpty()) {
                appendLine("- Muted Artists (STRICTLY EXCLUDE): ${tasteSummary.mutedArtists.joinToString(", ")}")
            }
        }

        if (refinement != null && previousSession != null) {
            appendLine()
            appendLine("Refinement request on previous session \"${previousSession.title}\":")
            appendLine("- Adjustment: ${refinementInstruction(refinement)}")
            val prevTracks = previousSession.entries.take(10).joinToString("; ") { "${it.title} - ${it.artist}" }
            if (prevTracks.isNotBlank()) {
                appendLine("- Previous tracks (avoid repeating most of them, pivot clearly): $prevTracks")
            }
        }
    }

    internal fun refinementInstruction(refinement: AiDjRefinement): String = when (refinement) {
        AiDjRefinement.MORE_ENERGETIC -> "Raise the energy, punchier rhythm, higher tempo/BPM, more upbeat momentum."
        AiDjRefinement.MORE_CHILL -> "Lower the tempo and intensity, warmer softer atmosphere, calmer reflective tracks."
        AiDjRefinement.MORE_DISCOVERY -> "Prioritize fresh, deeper-cut, lesser-known gems and avoid obvious mainstream hits."
        AiDjRefinement.MORE_FAMILIAR -> "Lean closer to beloved classics and artists from the listener's favorite profile."
        AiDjRefinement.MORE_TURKISH -> "Shift the mix strongly toward Turkish artists and Turkish-language tracks fitting the same mood."
        AiDjRefinement.HARMONIC_ORDER -> "Keep the exact vibe while prioritizing harmonically compatible keys and smooth DJ transitions."
    }
}
