package com.music.bitchord.data.ai

import com.music.bitchord.data.compactCount
import java.util.Locale

/**
 * Builds concise, filler-free fallback reports purely from verified open-source
 * grounding data (Wikipedia, MusicBrainz, YouTube Music) when no AI provider
 * is configured or the endpoint is temporarily unavailable/rate-limited.
 */
object FallbackReportBuilder {

    private const val CONCISE_MAX_CHARS = 360

    fun buildSongReport(
        cacheKey: String,
        facts: SongGroundingFacts,
        languageTag: String,
        nowMs: Long = System.currentTimeMillis(),
    ): SongAiReport {
        val tr = isTurkish(languageTag)
        val genres = (facts.artistGenres + facts.recordingInfo?.tags.orEmpty())
            .map { it.trim() }
            .filter { it.isNotBlank() }
            .distinctBy { it.lowercase(Locale.ROOT) }
        val primaryGenre = genres.firstOrNull()
            ?: if (tr) "Müzik" else "Music"
        val subgenres = genres.drop(1).take(2)
        val era = facts.releaseDate?.take(4) ?: facts.artistInfo?.activeYears

        val overview = buildString {
            val wiki = facts.wikipediaSong ?: facts.wikipediaArtist
            if (wiki != null) {
                append(trimConcise(wiki.extract, CONCISE_MAX_CHARS))
            } else if (tr) {
                append("\"${facts.song.title}\", ${facts.song.artist} tarafından seslendirilen")
                if (facts.album != null) append(" ve \"${facts.album}\" çalışmasında yer alan")
                append(" bir parçadır.")
                if (facts.releaseDate != null) append(" Yayın tarihi: ${facts.releaseDate}.")
            } else {
                append("\"${facts.song.title}\" is a track performed by ${facts.song.artist}")
                if (facts.album != null) append(", featured on \"${facts.album}\"")
                append(".")
                if (facts.releaseDate != null) append(" Release date: ${facts.releaseDate}.")
            }

            facts.views?.takeIf { it.isNotBlank() }?.let { v ->
                val formatted = compactCount(v)
                val viewsNote = if (tr) {
                    "YouTube'da $formatted görüntülenmeye ulaştı."
                } else {
                    "Reached $formatted views on YouTube."
                }
                if (!contains(formatted, ignoreCase = true)) {
                    append(' ')
                    append(viewsNote)
                }
            }
        }

        return SongAiReport(
            cacheKey = cacheKey,
            videoId = facts.song.videoId,
            title = facts.song.title,
            artist = facts.song.artist,
            languageTag = languageTag,
            generatedAtMs = nowMs,
            source = AiReportSource.FALLBACK,
            modelId = null,
            primaryGenre = primaryGenre,
            subgenres = subgenres,
            era = era,
            moodTags = emptyList(),
            overview = overview,
            significance = "",
            musicalAnalysis = "",
            lyricalThemes = null,
            similarVibe = emptyList(),
            sources = facts.sourceLabels().ifEmpty { listOf("Notava") },
        )
    }

    fun buildArtistReport(
        cacheKey: String,
        facts: ArtistGroundingFacts,
        languageTag: String,
        nowMs: Long = System.currentTimeMillis(),
    ): ArtistAiReport {
        val tr = isTurkish(languageTag)
        val ctx = facts.context
        val genres = (facts.cachedGenres + facts.artistInfo?.genres.orEmpty())
            .map { it.trim() }
            .filter { it.isNotBlank() }
            .distinctBy { it.lowercase(Locale.ROOT) }
        val primaryGenre = genres.firstOrNull()
            ?: if (tr) "Müzik" else "Music"
        val subgenres = genres.drop(1).take(2)

        val overview = when {
            facts.wikipedia != null -> trimConcise(facts.wikipedia.extract, CONCISE_MAX_CHARS)
            !ctx.youtubeBio.isNullOrBlank() -> trimConcise(ctx.youtubeBio, CONCISE_MAX_CHARS)
            tr -> "${ctx.name}, Notava'da yer alan bir sanatçıdır."
            else -> "${ctx.name} is a recording artist on Notava."
        }

        val significance = buildString {
            val parts = mutableListOf<String>()
            facts.artistInfo?.disambiguation?.trim()?.takeIf { it.isNotBlank() }?.let { dis ->
                parts += if (dis.endsWith('.')) dis else "$dis."
            }
            val typeAndOrigin = listOfNotNull(
                facts.artistInfo?.type?.takeIf { it.isNotBlank() },
                genres.take(2).takeIf { it.isNotEmpty() }?.joinToString(" / "),
                facts.artistInfo?.countryOrArea?.takeIf { it.isNotBlank() },
            )
            if (typeAndOrigin.size >= 2) {
                parts += if (tr) {
                    "Profil: ${typeAndOrigin.joinToString(" · ")}."
                } else {
                    "Profile: ${typeAndOrigin.joinToString(" · ")}."
                }
            }
            ctx.monthlyListeners?.takeIf { it.isNotBlank() }?.let {
                parts += if (tr) "Aylık dinleyici: $it." else "Monthly listeners: $it."
            }
            ctx.subscriberCount?.takeIf { it.isNotBlank() }?.let {
                parts += if (tr) "YouTube abone sayısı: $it." else "YouTube subscribers: $it."
            }
            append(parts.joinToString(" "))
        }

        val milestones = buildList {
            if (ctx.topSongs.isNotEmpty()) {
                val lead = ctx.topSongs.take(3).joinToString(", ")
                add(if (tr) "Öne çıkanlar: $lead" else "Top tracks: $lead")
            }
            if (ctx.albums.isNotEmpty()) {
                val lead = ctx.albums.take(3).joinToString(", ")
                add(if (tr) "Yayınlar: $lead" else "Releases: $lead")
            }
            facts.artistInfo?.activeYears?.takeIf { it.isNotBlank() }?.let { yrs ->
                add(if (tr) "Aktif dönem: $yrs" else "Active: $yrs")
            }
        }.take(3)

        return ArtistAiReport(
            cacheKey = cacheKey,
            browseId = ctx.browseId,
            artistName = ctx.name,
            languageTag = languageTag,
            generatedAtMs = nowMs,
            source = AiReportSource.FALLBACK,
            modelId = null,
            primaryGenre = primaryGenre,
            subgenres = subgenres,
            origin = facts.artistInfo?.countryOrArea,
            activeYears = facts.artistInfo?.activeYears,
            overview = overview,
            significance = significance,
            musicalStyle = "",
            keyMilestones = milestones,
            funFacts = emptyList(),
            sources = facts.sourceLabels().ifEmpty { listOf("Notava") },
        )
    }

    internal fun trimConcise(raw: String, maxChars: Int = CONCISE_MAX_CHARS): String {
        val cleaned = raw.trim().replace(Regex("\\s+"), " ")
        if (cleaned.length <= maxChars) return cleaned
        val window = cleaned.substring(0, maxChars)
        val sentenceEnd = maxOf(
            window.lastIndexOf(". "),
            window.lastIndexOf("! "),
            window.lastIndexOf("? "),
            if (window.endsWith('.') || window.endsWith('!') || window.endsWith('?')) window.lastIndex else -1,
        )
        if (sentenceEnd >= maxChars / 3) {
            return window.substring(0, sentenceEnd + 1).trim()
        }
        val wordEnd = window.lastIndexOf(' ')
        return if (wordEnd > 0) {
            window.substring(0, wordEnd).trimEnd(',', ';', ':', ' ') + "…"
        } else {
            window.trimEnd() + "…"
        }
    }

    private fun isTurkish(languageTag: String): Boolean =
        languageTag.trim().lowercase(Locale.ROOT).startsWith("tr")
}

