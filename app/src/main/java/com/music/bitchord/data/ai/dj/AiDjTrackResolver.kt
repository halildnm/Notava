package com.music.bitchord.data.ai.dj

import com.music.bitchord.data.YtMusicRepository
import com.music.bitchord.data.ai.AiDjFlowPreference
import com.music.bitchord.data.ai.AiDjTrackEntry
import com.music.bitchord.data.ai.AiDjTrackIdea
import com.music.bitchord.data.model.SearchFilter
import com.music.bitchord.data.model.SearchResult
import com.music.bitchord.data.model.Song
import com.music.bitchord.data.playlist.DjFlowMode
import com.music.bitchord.data.playlist.PlaylistCurator
import com.music.bitchord.data.taste.TasteBrain
import com.music.bitchord.data.taste.normalizePrimaryArtist
import com.music.bitchord.playback.smart.TrackAnalysis
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext
import java.text.Normalizer
import java.util.Locale

/**
 * Resolves AI-proposed [AiDjTrackIdea] entries into real, playable YouTube Music
 * [Song] objects, preferring official studio audio over covers/karaoke/slowed
 * uploads while strictly enforcing muted-artist and podcast suppression.
 */
object AiDjTrackResolver {
    private const val MAX_CONCURRENCY = 4

    private val UNWANTED_VARIANT_TOKENS = listOf(
        "karaoke",
        "instrumental",
        "slowed",
        "reverb",
        "nightcore",
        "sped up",
        "8d audio",
        "cover",
        "tribute",
        "piano version",
        "lullaby",
        "ringtone",
        "lyrics video",
        "chipmunk",
    )

    suspend fun resolveIdeas(
        ideas: List<AiDjTrackIdea>,
        promptText: String,
        seedSong: Song? = null,
        isSuppressed: (Song) -> Boolean = { TasteBrain.engine.isSuppressed(it) },
        searchSongs: suspend (String) -> List<Song> = ::defaultSearchSongs,
    ): List<AiDjTrackEntry> = withContext(Dispatchers.IO) {
        val semaphore = Semaphore(MAX_CONCURRENCY)
        val allowVariants = promptAllowsVariants(promptText)

        val resolvedPairs = coroutineScope {
            ideas.mapIndexed { idx, idea ->
                async {
                    val best = semaphore.withPermit {
                        val query = "${idea.title} ${idea.artist}".trim()
                        val candidates = runCatching { searchSongs(query) }.getOrDefault(emptyList())
                        selectBestCandidate(
                            idea = idea,
                            candidates = candidates,
                            allowVariants = allowVariants,
                            isSuppressed = isSuppressed,
                        )
                    }
                    idx to best?.let { song ->
                        AiDjTrackEntry.fromSong(
                            song = song,
                            reason = idea.reason,
                            matchedFromIdea = "${idea.title} — ${idea.artist}",
                        )
                    }
                }
            }.awaitAll()
        }

        val out = ArrayList<AiDjTrackEntry>(ideas.size + 1)
        val seenVideoIds = HashSet<String>()
        val seenTitleArtist = HashSet<String>()

        if (seedSong != null && seedSong.videoId.isNotBlank() && !seedSong.isPodcast && !isSuppressed(seedSong)) {
            seenVideoIds.add(seedSong.videoId)
            seenTitleArtist.add(trackFingerprint(seedSong.title, seedSong.artist))
            out.add(
                AiDjTrackEntry.fromSong(
                    song = seedSong,
                    reason = "",
                ),
            )
        }

        resolvedPairs
            .sortedBy { it.first }
            .mapNotNull { it.second }
            .forEach { entry ->
                val fp = trackFingerprint(entry.title, entry.artist)
                if (seenVideoIds.add(entry.videoId) && seenTitleArtist.add(fp)) {
                    out.add(entry)
                }
            }

        out
    }

    /**
     * Pure, deterministic scorer picking the best playable YouTube Music match
     * for [idea] while filtering podcasts, suppressed artists, and unofficial
     * karaoke/cover/slowed uploads.
     */
    fun selectBestCandidate(
        idea: AiDjTrackIdea,
        candidates: List<Song>,
        allowVariants: Boolean = false,
        isSuppressed: (Song) -> Boolean = { false },
    ): Song? {
        val ideaTitleTokens = tokenize(idea.title)
        val ideaArtistTokens = tokenize(idea.artist)
        val ideaArtistNorm = normalizeText(idea.artist)
        val ideaTitleNorm = normalizeText(idea.title)

        return candidates
            .asSequence()
            .filter { it.videoId.isNotBlank() && !it.isPodcast && !isSuppressed(it) }
            .mapNotNull { song ->
                val score = scoreCandidate(
                    song = song,
                    ideaTitleNorm = ideaTitleNorm,
                    ideaArtistNorm = ideaArtistNorm,
                    ideaTitleTokens = ideaTitleTokens,
                    ideaArtistTokens = ideaArtistTokens,
                    allowVariants = allowVariants,
                )
                if (score >= 2.0) song to score else null
            }
            .maxByOrNull { it.second }
            ?.first
    }

    /**
     * Applies [PlaylistCurator.orderForDjFlow] to resolved [entries] while
     * keeping [seedSong] pinned first (if provided) and preserving each track's
     * curator reason.
     */
    fun applyFlowOrdering(
        entries: List<AiDjTrackEntry>,
        flowPreference: AiDjFlowPreference,
        recommendedFlowName: String?,
        seedSong: Song? = null,
        analysisOf: (videoId: String) -> TrackAnalysis? = TasteBrain::analysisFor,
    ): Pair<List<AiDjTrackEntry>, String> {
        if (entries.size <= 2 || flowPreference == AiDjFlowPreference.KEEP_CURATOR_ORDER) {
            return entries to "CURATOR"
        }

        val mode = resolveFlowMode(flowPreference, recommendedFlowName)
        val byVideoId = entries.associateBy { it.videoId }

        val pinFirst = seedSong != null && entries.firstOrNull()?.videoId == seedSong.videoId
        val head = if (pinFirst) listOf(entries.first()) else emptyList()
        val sortable = if (pinFirst) entries.drop(1) else entries
        if (sortable.size <= 2) return entries to mode.name

        val result = PlaylistCurator.orderForDjFlow(
            songs = sortable.map { it.toSong() },
            mode = mode,
            analysisOf = analysisOf,
        )
        // If zero tracks have acoustic analysis yet, preserve the curator's intentional order
        // unless the user explicitly requested a specific DJ flow override.
        if (result.analyzedCount == 0 && flowPreference == AiDjFlowPreference.AUTO) {
            return entries to mode.name
        }

        val reordered = head + result.ordered.mapNotNull { byVideoId[it.videoId] }
        return reordered to mode.name
    }

    internal fun resolveFlowMode(
        preference: AiDjFlowPreference,
        recommendedFlowName: String?,
    ): DjFlowMode = when (preference) {
        AiDjFlowPreference.WARMUP_PEAK_COOLDOWN -> DjFlowMode.WARMUP_PEAK_COOLDOWN
        AiDjFlowPreference.RISING_TEMPO -> DjFlowMode.RISING_TEMPO
        AiDjFlowPreference.HARMONIC_CAMELOT -> DjFlowMode.HARMONIC_CAMELOT
        AiDjFlowPreference.AUTO,
        AiDjFlowPreference.KEEP_CURATOR_ORDER,
        -> when (recommendedFlowName?.uppercase(Locale.ROOT)) {
            "RISING_TEMPO" -> DjFlowMode.RISING_TEMPO
            "HARMONIC_CAMELOT" -> DjFlowMode.HARMONIC_CAMELOT
            else -> DjFlowMode.WARMUP_PEAK_COOLDOWN
        }
    }

    private fun scoreCandidate(
        song: Song,
        ideaTitleNorm: String,
        ideaArtistNorm: String,
        ideaTitleTokens: Set<String>,
        ideaArtistTokens: Set<String>,
        allowVariants: Boolean,
    ): Double {
        val candTitleNorm = normalizeText(song.title)
        val candArtistNorm = normalizeText(song.artist)
        val candTitleTokens = tokenize(song.title)
        val candArtistTokens = tokenize(song.artist)

        val titleOverlap = jaccardOverlap(ideaTitleTokens, candTitleTokens)
        val artistOverlap = jaccardOverlap(ideaArtistTokens, candArtistTokens)

        var score = titleOverlap * 5.0 + artistOverlap * 4.5
        if (candTitleNorm == ideaTitleNorm) score += 2.5
        else if (candTitleNorm.contains(ideaTitleNorm) || ideaTitleNorm.contains(candTitleNorm)) score += 1.2

        if (candArtistNorm == ideaArtistNorm ||
            normalizePrimaryArtist(song.artist) == normalizePrimaryArtist(ideaArtistNorm)
        ) {
            score += 2.0
        } else if (candArtistNorm.contains(ideaArtistNorm) || ideaArtistNorm.contains(candArtistNorm)) {
            score += 1.0
        }

        // Strongly prefer studio audio tracks over video uploads.
        if (!song.isVideo) score += 1.2 else score -= 1.0

        // Penalize karaoke / slowed / cover / nightcore uploads unless the user asked for them.
        // Check against raw lowercased title/artist BEFORE parenthetical stripping!
        if (!allowVariants) {
            val rawCombined = "${song.title} ${song.artist}".lowercase(Locale.ROOT)
            val rawIdea = "$ideaTitleNorm $ideaArtistNorm"
            for (token in UNWANTED_VARIANT_TOKENS) {
                if (rawCombined.contains(token) && !rawIdea.contains(token)) {
                    score -= 12.0
                }
            }
        }

        // Reject completely unrelated hits with zero title & artist overlap.
        if (titleOverlap == 0.0 && artistOverlap == 0.0) return -10.0
        return score
    }

    internal fun promptAllowsVariants(promptText: String): Boolean {
        val lower = promptText.lowercase(Locale.ROOT)
        return listOf("karaoke", "slowed", "reverb", "nightcore", "cover", "instrumental", "akustik", "acoustic")
            .any { lower.contains(it) }
    }

    private suspend fun defaultSearchSongs(query: String): List<Song> {
        val hits = YtMusicRepository.search(query, SearchFilter.SONGS).getOrNull().orEmpty()
        return hits.mapNotNull { result ->
            when (result) {
                is SearchResult.TopTrack -> result.song
                is SearchResult.Track -> result.song
                is SearchResult.Browse -> null
            }
        }.take(6)
    }

    internal fun normalizeText(raw: String): String {
        val decomposed = Normalizer.normalize(raw.lowercase(Locale.ROOT), Normalizer.Form.NFD)
        return decomposed
            .replace(Regex("\\p{InCombiningDiacriticalMarks}+"), "")
            .replace("ı", "i")
            .replace(Regex("\\([^)]*\\)|\\[[^]]*]"), " ")
            .replace(Regex("[^a-z0-9\\s]"), " ")
            .replace(Regex("\\s+"), " ")
            .trim()
    }

    private fun tokenize(raw: String): Set<String> =
        normalizeText(raw).split(' ').filter { it.length >= 2 }.toSet()

    private fun jaccardOverlap(a: Set<String>, b: Set<String>): Double {
        if (a.isEmpty() || b.isEmpty()) return 0.0
        val inter = a.count { it in b }
        if (inter == 0) return 0.0
        val union = (a.size + b.size - inter).coerceAtLeast(1)
        return inter.toDouble() / union.toDouble()
    }

    internal fun trackFingerprint(title: String, artist: String): String =
        "${normalizeText(title)}|${normalizePrimaryArtist(artist)}"
}
