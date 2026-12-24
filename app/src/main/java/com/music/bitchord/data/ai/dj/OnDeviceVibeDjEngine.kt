package com.music.bitchord.data.ai.dj

import com.music.bitchord.data.YtMusicRepository
import com.music.bitchord.data.ai.AiDjRefinement
import com.music.bitchord.data.ai.AiDjTrackEntry
import com.music.bitchord.data.ai.AiReportSource
import com.music.bitchord.data.model.SearchFilter
import com.music.bitchord.data.model.SearchResult
import com.music.bitchord.data.model.Song
import com.music.bitchord.data.stats.ListeningStats
import com.music.bitchord.data.stats.ReplayPeriod
import com.music.bitchord.data.taste.PlaylistDnaBuilder
import com.music.bitchord.data.taste.TasteBrain
import com.music.bitchord.data.taste.TasteProfileSnapshot
import com.music.bitchord.data.taste.normalizePrimaryArtist
import com.music.bitchord.playback.smart.TrackAnalysis
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import java.util.Locale
import kotlin.math.roundToInt

/** Result produced by Notava's zero-key on-device AI DJ curator. */
data class OnDeviceDjResult(
    val title: String,
    val curatorNote: String,
    val moodTags: List<String>,
    val entries: List<AiDjTrackEntry>,
    val source: AiReportSource = AiReportSource.FALLBACK,
)

/**
 * Zero-Key, 100% open-source on-device AI DJ engine.
 *
 * Blends [PromptIntentParser], local [ListeningStats] + [TasteBrain] acoustic
 * preferences, and targeted YouTube Music discovery searches so Notava AI DJ
 * delivers curated, mood-matched mixes even with no external LLM API key.
 */
object OnDeviceVibeDjEngine {
    private const val MAX_PER_ARTIST = 2

    suspend fun curate(
        intent: ParsedDjIntent,
        languageTag: String,
        useTasteDna: Boolean,
        seedSong: Song? = null,
        refinement: AiDjRefinement? = null,
        excludeVideoIds: Set<String> = emptySet(),
        searchSongs: suspend (String) -> List<Song> = ::defaultSearch,
    ): OnDeviceDjResult = withContext(Dispatchers.IO) {
        val tr = languageTag.trim().lowercase(Locale.ROOT).startsWith("tr")
        val snapshot = TasteBrain.snapshot()
        val localPool = if (useTasteDna) loadLocalCandidates(snapshot) else emptyList()

        // Run targeted discovery queries in parallel (including seed-song vibe if given)
        val queries = buildList {
            if (seedSong != null) {
                add("${seedSong.artist} ${intent.genreHints.firstOrNull().orEmpty()}".trim())
            }
            addAll(intent.searchQueries)
        }.distinct().take(4)

        val discovered = coroutineScope {
            queries.map { q ->
                async { runCatching { searchSongs(q) }.getOrDefault(emptyList()) }
            }.awaitAll().flatten()
        }

        val isSuppressed: (Song) -> Boolean = { song ->
            song.isPodcast || song.videoId.isBlank() || TasteBrain.engine.isSuppressed(song)
        }

        val scoredLocal = scoreCandidates(
            songs = localPool,
            intent = intent,
            snapshot = snapshot,
            analysisOf = TasteBrain::loadAnalysisBlocking,
            isSuppressed = isSuppressed,
            excludeVideoIds = excludeVideoIds,
        )
        val localIds = scoredLocal.mapTo(HashSet()) { it.videoId }

        val scoredDiscovery = scoreCandidates(
            songs = discovered.filter { it.videoId !in localIds },
            intent = intent,
            snapshot = snapshot,
            analysisOf = TasteBrain::analysisFor,
            isSuppressed = isSuppressed,
            excludeVideoIds = excludeVideoIds,
        )

        val target = intent.targetCount
        val desiredLocal = if (useTasteDna && scoredLocal.isNotEmpty()) {
            (target * (1f - intent.discoveryBias)).roundToInt().coerceIn(0, target / 2)
        } else {
            0
        }

        val selected = ArrayList<AiDjTrackEntry>(target)
        val seenIds = HashSet<String>()
        val seenFp = HashSet<String>()
        val artistCounts = HashMap<String, Int>()

        fun tryAdd(song: Song, reason: String, bypassArtistCap: Boolean = false): Boolean {
            if (song.videoId.isBlank() || song.isPodcast) return false
            if (!seenIds.add(song.videoId)) return false
            val fp = AiDjTrackResolver.trackFingerprint(song.title, song.artist)
            if (!seenFp.add(fp)) return false
            val artistKey = normalizePrimaryArtist(song.artist)
            val count = artistCounts[artistKey] ?: 0
            if (!bypassArtistCap && artistKey.isNotEmpty() && count >= MAX_PER_ARTIST) return false
            if (artistKey.isNotEmpty()) artistCounts[artistKey] = count + 1
            selected.add(AiDjTrackEntry.fromSong(song = song, reason = reason))
            return true
        }

        if (seedSong != null && !isSuppressed(seedSong)) {
            val seedReason = if (tr) "Akışın başlangıç parçası" else "Opening anchor track for this flow"
            tryAdd(seedSong, seedReason, bypassArtistCap = true)
        }

        // Interleave familiar picks and discovery picks for natural momentum
        val localIter = scoredLocal.iterator()
        val discIter = scoredDiscovery.iterator()
        var addedLocal = 0

        while (selected.size < target && (localIter.hasNext() || discIter.hasNext())) {
            val preferLocalNow = addedLocal < desiredLocal &&
                localIter.hasNext() &&
                (selected.size % 2 == 1 || !discIter.hasNext())

            if (preferLocalNow) {
                val song = localIter.next()
                val reason = buildTrackReason(intent, isPersonalFavorite = true, tr = tr)
                if (tryAdd(song, reason)) addedLocal++
            } else if (discIter.hasNext()) {
                val song = discIter.next()
                val reason = buildTrackReason(intent, isPersonalFavorite = false, tr = tr)
                tryAdd(song, reason)
            } else if (localIter.hasNext()) {
                val song = localIter.next()
                val reason = buildTrackReason(intent, isPersonalFavorite = true, tr = tr)
                if (tryAdd(song, reason)) addedLocal++
            }
        }

        val title = buildSessionTitle(intent, seedSong, tr)
        val curatorNote = buildCuratorNote(intent, selected.size, addedLocal, refinement, tr)
        val moodTags = (intent.moodHints + intent.genreHints + intent.eraTags).distinct().take(5)

        OnDeviceDjResult(
            title = title,
            curatorNote = curatorNote,
            moodTags = moodTags,
            entries = selected,
        )
    }

    internal fun scoreCandidates(
        songs: List<Song>,
        intent: ParsedDjIntent,
        snapshot: TasteProfileSnapshot,
        analysisOf: (videoId: String) -> TrackAnalysis?,
        isSuppressed: (Song) -> Boolean,
        excludeVideoIds: Set<String> = emptySet(),
    ): List<Song> {
        val allowVariants = AiDjTrackResolver.promptAllowsVariants(intent.normalizedPrompt)
        return songs
            .asSequence()
            .filter { !isSuppressed(it) && it.videoId !in excludeVideoIds }
            .distinctBy { it.videoId }
            .map { song ->
                var score = 0.0
                if (!song.isVideo) score += 2.0

                val acoustic = PlaylistDnaBuilder.extractAcoustic(analysisOf(song.videoId))
                if (acoustic != null) {
                    val bpm = when {
                        acoustic.bpm <= 0.0 -> 110.0
                        acoustic.bpm < 70.0 -> acoustic.bpm * 2.0
                        acoustic.bpm > 180.0 -> acoustic.bpm / 2.0
                        else -> acoustic.bpm
                    }
                    when (intent.energy) {
                        EnergyTarget.HIGH -> {
                            score += ((bpm - 100.0) / 30.0).coerceIn(-1.0, 1.5) * 4.0
                            score += ((acoustic.energy - 0.50) / 0.35).coerceIn(-1.0, 1.5) * 4.0
                        }
                        EnergyTarget.LOW -> {
                            score += ((116.0 - bpm) / 30.0).coerceIn(-1.0, 1.5) * 4.0
                            score += ((0.60 - acoustic.energy) / 0.35).coerceIn(-1.0, 1.5) * 4.0
                        }
                        EnergyTarget.MEDIUM -> {
                            score += (1.0 - kotlin.math.abs(bpm - 110.0) / 45.0).coerceIn(-0.5, 1.0) * 2.5
                        }
                    }
                    intent.minBpm?.let { min -> if (bpm >= min - 5) score += 3.0 else score -= 2.5 }
                    intent.maxBpm?.let { max -> if (bpm <= max + 5) score += 3.0 else score -= 2.5 }
                }

                // Subtle affinity bonus for non-muted artists in the user's Music DNA
                val artistKey = normalizePrimaryArtist(song.artist)
                val affinity = snapshot.artistAffinities[artistKey]?.score ?: 0.0
                if (affinity > 0.0) score += (affinity * 0.25).coerceAtMost(3.5)

                // Strongly penalize obvious karaoke / slowed / nightcore uploads unless asked
                if (!allowVariants) {
                    val lower = "${song.title} ${song.artist}".lowercase(Locale.ROOT)
                    if (listOf("karaoke", "slowed", "nightcore", "sped up", "8d audio").any { lower.contains(it) }) {
                        score -= 25.0
                    }
                }

                song to score
            }
            .sortedByDescending { it.second }
            .map { it.first }
            .toList()
    }

    private suspend fun loadLocalCandidates(snapshot: TasteProfileSnapshot): List<Song> {
        val pool = LinkedHashMap<String, Song>()
        runCatching { ListeningStats.summary(ReplayPeriod.THIS_MONTH).songs }
            .getOrDefault(emptyList())
            .forEach { pool.putIfAbsent(it.song.videoId, it.song) }
        runCatching { ListeningStats.summary(ReplayPeriod.ALL_TIME).songs }
            .getOrDefault(emptyList())
            .forEach { pool.putIfAbsent(it.song.videoId, it.song) }
        snapshot.trackRecords.values
            .sortedByDescending { it.completions * 3 + it.positives }
            .forEach { rec ->
                pool.putIfAbsent(
                    rec.videoId,
                    Song(
                        videoId = rec.videoId,
                        title = rec.title,
                        artist = rec.artist,
                        thumbnailUrl = rec.thumbnailUrl,
                        durationText = rec.duration,
                    ),
                )
            }
        return pool.values.toList()
    }

    private suspend fun defaultSearch(query: String): List<Song> {
        val hits = YtMusicRepository.search(query, SearchFilter.SONGS).getOrNull().orEmpty()
        return hits.mapNotNull { r ->
            when (r) {
                is SearchResult.TopTrack -> r.song
                is SearchResult.Track -> r.song
                is SearchResult.Browse -> null
            }
        }.take(12)
    }

    private fun buildSessionTitle(intent: ParsedDjIntent, seedSong: Song?, tr: Boolean): String {
        if (seedSong != null && intent.moodHints.isEmpty() && intent.genreHints.isEmpty()) {
            return if (tr) "${seedSong.title} Akışı" else "${seedSong.title} Flow"
        }
        val parts = (intent.moodHints.take(1) + intent.genreHints.take(1)).distinct()
        if (parts.isNotEmpty()) {
            return if (tr) "${parts.joinToString(" · ")} Akışı" else "${parts.joinToString(" · ")} Mix"
        }
        val trimmed = intent.normalizedPrompt.take(36).trimEnd(',', '.', ';', ' ')
        return trimmed.replaceFirstChar { it.titlecase(Locale.getDefault()) }.ifBlank { "Notava AI DJ" }
    }

    private fun buildCuratorNote(
        intent: ParsedDjIntent,
        count: Int,
        localCount: Int,
        refinement: AiDjRefinement?,
        tr: Boolean,
    ): String {
        val energyText = when (intent.energy) {
            EnergyTarget.HIGH -> if (tr) "yüksek tempolu ve enerjik" else "high-energy and upbeat"
            EnergyTarget.LOW -> if (tr) "sakin, atmosferik ve yumuşak" else "calm, atmospheric, and reflective"
            EnergyTarget.MEDIUM -> if (tr) "dengeli ve akıcı" else "balanced and smooth"
        }
        val refineSuffix = when (refinement) {
            AiDjRefinement.MORE_ENERGETIC -> if (tr) " İsteğin üzerine tempo yükseltildi." else " Tuned higher in energy."
            AiDjRefinement.MORE_CHILL -> if (tr) " İsteğin üzerine daha dingin parçalara kaydırıldı." else " Tuned toward calmer tracks."
            AiDjRefinement.MORE_DISCOVERY -> if (tr) " Yeni keşif ağırlığı artırıldı." else " Boosted for fresh discoveries."
            AiDjRefinement.MORE_FAMILIAR -> if (tr) " Sevdiğin sanatçılara daha yakın tutuldu." else " Tuned closer to familiar favorites."
            AiDjRefinement.MORE_TURKISH -> if (tr) " Türkçe parça ağırlığı artırıldı." else " Shifted toward Turkish tracks."
            AiDjRefinement.HARMONIC_ORDER -> if (tr) " Harmonik DJ akışına göre sıralandı." else " Ordered for harmonic DJ transitions."
            null -> ""
        }
        return if (tr) {
            val dnaPart = if (localCount > 0) " (Zevk Profilinden $localCount favori harmanlandı)" else ""
            "Cihaz-içi Notava DJ motoru isteğine göre $energyText $count parça derledi$dnaPart.$refineSuffix"
        } else {
            val dnaPart = if (localCount > 0) " (blending $localCount picks from your Music DNA)" else ""
            "Notava's on-device DJ engine curated $count $energyText tracks for your prompt$dnaPart.$refineSuffix"
        }
    }

    private fun buildTrackReason(intent: ParsedDjIntent, isPersonalFavorite: Boolean, tr: Boolean): String {
        if (isPersonalFavorite) {
            return if (tr) "Zevk Profilindeki ruh haline uyan favorin" else "Familiar favorite matching this mood from your Music DNA"
        }
        val cue = (intent.genreHints + intent.moodHints).firstOrNull()
        return if (cue != null) {
            if (tr) "$cue atmosferine uygun keşif seçimi" else "Discovery pick tuned to the $cue atmosphere"
        } else {
            when (intent.energy) {
                EnergyTarget.HIGH -> if (tr) "Akışın temposunu canlı tutan seçim" else "Keeps the energy and momentum high"
                EnergyTarget.LOW -> if (tr) "Yumuşak geçişli dingin atmosfer" else "Smooth, laid-back sonic texture"
                EnergyTarget.MEDIUM -> if (tr) "İstemin ruh haline dengeli uyum" else "Balanced fit for your prompt's vibe"
            }
        }
    }
}
