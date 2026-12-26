package com.music.bitchord.data.lyrics

import kotlinx.serialization.Serializable
import java.security.MessageDigest
import java.text.Normalizer
import java.util.Locale

@Serializable
enum class LyricAnnotationOrigin {
    GENIUS,
    GEMINI,
    OPENAI_COMPATIBLE,
}

@Serializable
data class LyricAnnotation(
    val id: String,
    /** Sorted unique indices into the active [LyricLine] list covered by this annotation. */
    val lineIndices: List<Int>,
    /** Quoted lyric line(s) displayed at the top of the annotation card. */
    val quote: String,
    /** Concise explanation of meaning, metaphor, wordplay, or cultural reference. */
    val explanation: String,
    val origin: LyricAnnotationOrigin,
    val modelId: String? = null,
    val verified: Boolean = false,
    val author: String? = null,
    /** True for community annotations that may not match the app's UI language. */
    val translatable: Boolean = origin == LyricAnnotationOrigin.GENIUS,
    /** True when generated on demand by long-pressing a single un-annotated line. */
    val singleLine: Boolean = false,
    /** Language tag the annotation was generated in (null for Genius or legacy v1.2.0 entries). */
    val languageTag: String? = null,
)

@Serializable
data class SongLyricAnnotations(
    val trackKey: String,
    val languageTag: String,
    val generatedAtMs: Long,
    val activeSource: LyricAnnotationOrigin,
    val modelId: String? = null,
    val annotations: List<LyricAnnotation>,
    val geniusChecked: Boolean = false,
    val hasGenius: Boolean = false,
    val hasAi: Boolean = false,
) {
    /** Fast lookup map from lyric line index to its primary annotation. */
    fun annotationForLine(index: Int): LyricAnnotation? =
        annotations.firstOrNull { index in it.lineIndices }

    /** All lyric line indices currently highlighted for this song. */
    fun annotatedLineIndices(): Set<Int> {
        if (annotations.isEmpty()) return emptySet()
        val set = HashSet<Int>(annotations.size * 2)
        for (ann in annotations) {
            set.addAll(ann.lineIndices)
        }
        return set
    }

    /** Maps each annotated line index to its annotation ID so adjacent lines group visually. */
    fun annotationGroupByLine(): Map<Int, String> {
        if (annotations.isEmpty()) return emptyMap()
        val map = HashMap<Int, String>(annotations.size * 2)
        for (ann in annotations) {
            for (idx in ann.lineIndices) {
                map.putIfAbsent(idx, ann.id)
            }
        }
        return map
    }
}

/**
 * Aligns Genius community referents and AI line ranges onto any provider's [LyricLine]
 * sequence (LRCLIB, BetterLyrics, YouTube, Embedded LRC, or plain Genius text) and
 * propagates annotations across identical repeated choruses.
 */
object LyricAnnotationMatcher {

    private val DIACRITICS = Regex("\\p{InCombiningDiacriticalMarks}+")
    private val NON_WORD = Regex("[^\\p{L}\\p{N}\\s]")
    private val MULTI_SPACE = Regex("\\s+")

    fun normalizeForMatch(text: String): String {
        if (text.isBlank()) return ""
        val decomposed = Normalizer.normalize(text.lowercase(Locale.ROOT), Normalizer.Form.NFD)
        return DIACRITICS.replace(decomposed, "")
            .replace('ı', 'i')
            .replace(NON_WORD, " ")
            .replace(MULTI_SPACE, " ")
            .trim()
    }

    /** Stable content hash of displayed lyric lines so provider switches never misalign indices. */
    fun fingerprintLyrics(lines: List<LyricLine>): String {
        val digest = MessageDigest.getInstance("SHA-256")
        lines.forEachIndexed { idx, line ->
            val norm = normalizeForMatch(line.text)
            if (norm.isNotEmpty() && !isGeniusSectionHeader(line.text)) {
                digest.update("$idx:$norm\n".toByteArray(Charsets.UTF_8))
            }
        }
        return digest.digest().take(8).joinToString("") { "%02x".format(it) }
    }

    /**
     * Maps Genius community [referents] onto [lines], supporting both single-line
     * and multi-line fragments, resolving overlaps in favor of verified/higher-voted
     * notes, and highlighting repeated choruses under the same annotation.
     */
    fun alignGeniusReferents(
        referents: List<GeniusReferent>,
        lines: List<LyricLine>,
        maxCount: Int = 24,
    ): List<LyricAnnotation> {
        if (referents.isEmpty() || lines.isEmpty()) return emptyList()

        // Pre-normalize matchable (non-gap, non-header) lines with their original indices.
        val matchable = buildList {
            lines.forEachIndexed { idx, line ->
                if (!line.isGap && !isGeniusSectionHeader(line.text)) {
                    val norm = normalizeForMatch(line.text)
                    if (norm.isNotEmpty()) {
                        add(IndexedNormLine(idx, line.text.trim(), norm, norm.split(' ').toSet()))
                    }
                }
            }
        }
        if (matchable.isEmpty()) return emptyList()

        // Prefer verified and higher-voted referents when resolving overlapping spans.
        val ordered = referents.sortedWith(
            compareByDescending<GeniusReferent> { it.verified }
                .thenByDescending { it.votesTotal }
                .thenBy { it.fragment.length },
        )

        val claimedLines = HashSet<Int>()
        val aligned = mutableListOf<LyricAnnotation>()

        for (ref in ordered) {
            if (aligned.size >= maxCount) break
            val fragLines = ref.fragment.lines()
                .map { it.trim() }
                .filter { it.isNotEmpty() && !isGeniusSectionHeader(it) }
                .mapNotNull { raw ->
                    val norm = normalizeForMatch(raw)
                    if (norm.length >= 2) norm else null
                }
            if (fragLines.isEmpty()) continue

            val matchedSpans = matchFragmentSpans(fragLines, matchable)
            if (matchedSpans.isEmpty()) continue

            // Keep spans that don't collide heavily with already claimed higher-priority annotations.
            val acceptedIndices = linkedSetOf<Int>()
            for (span in matchedSpans) {
                val overlap = span.count { it in claimedLines }
                if (overlap == 0 || (span.size >= 2 && overlap * 2 < span.size)) {
                    span.filterNotTo(acceptedIndices) { it in claimedLines }
                }
            }
            if (acceptedIndices.isEmpty()) continue

            val sortedIndices = acceptedIndices.sorted()
            claimedLines.addAll(sortedIndices)

            val quote = buildQuoteForLines(lines, sortedIndices).ifBlank { ref.fragment.trim() }
            aligned += LyricAnnotation(
                id = "genius:${ref.id}",
                lineIndices = sortedIndices,
                quote = quote,
                explanation = ref.annotation.trim(),
                origin = LyricAnnotationOrigin.GENIUS,
                verified = ref.verified,
                author = ref.author,
                translatable = true,
                singleLine = false,
            )
        }

        return aligned.sortedBy { it.lineIndices.firstOrNull() ?: Int.MAX_VALUE }
    }

    /**
     * Expands each annotation's primary span to also cover identical repeated chorus
     * occurrences later (or earlier) in [lines] without duplicating the annotation card.
     */
    fun propagateRepeatedBlocks(
        annotations: List<LyricAnnotation>,
        lines: List<LyricLine>,
    ): List<LyricAnnotation> {
        if (annotations.isEmpty() || lines.isEmpty()) return annotations

        val matchable = buildList {
            lines.forEachIndexed { idx, line ->
                if (!line.isGap && !isGeniusSectionHeader(line.text)) {
                    val norm = normalizeForMatch(line.text)
                    if (norm.isNotEmpty()) {
                        add(IndexedNormLine(idx, line.text.trim(), norm, norm.split(' ').toSet()))
                    }
                }
            }
        }
        if (matchable.isEmpty()) return annotations

        val reserved = HashSet<Int>()
        annotations.forEach { reserved.addAll(it.lineIndices) }

        return annotations.map { ann ->
            val primarySpan = firstContiguousSpan(ann.lineIndices)
            val normSpan = primarySpan.mapNotNull { idx ->
                lines.getOrNull(idx)?.text?.let(::normalizeForMatch)?.takeIf { it.length >= 6 }
            }
            if (normSpan.isEmpty()) return@map ann

            val extra = mutableSetOf<Int>()
            val matches = matchFragmentSpans(normSpan, matchable)
            for (span in matches) {
                if (span.none { it in reserved }) {
                    extra.addAll(span)
                    reserved.addAll(span)
                }
            }
            if (extra.isEmpty()) {
                ann
            } else {
                ann.copy(lineIndices = (ann.lineIndices + extra).distinct().sorted())
            }
        }
    }

    /** Builds a clean quote from the first contiguous span of [indices] (never repeating choruses). */
    fun buildQuoteForLines(lines: List<LyricLine>, indices: List<Int>): String {
        val span = firstContiguousSpan(indices)
        return span.mapNotNull { idx -> lines.getOrNull(idx)?.text?.trim()?.takeIf { it.isNotBlank() } }
            .joinToString("\n")
    }

    private fun firstContiguousSpan(indices: List<Int>): List<Int> {
        val sorted = indices.distinct().sorted()
        if (sorted.size <= 1) return sorted
        val out = mutableListOf(sorted.first())
        for (i in 1 until sorted.size) {
            if (sorted[i] - sorted[i - 1] <= 2) {
                out += sorted[i]
            } else {
                break
            }
        }
        return out
    }

    private data class IndexedNormLine(
        val originalIndex: Int,
        val rawText: String,
        val norm: String,
        val tokens: Set<String>,
    )

    private fun matchFragmentSpans(
        fragLines: List<String>,
        matchable: List<IndexedNormLine>,
    ): List<List<Int>> {
        if (fragLines.size == 1) {
            val target = fragLines.first()
            val targetTokens = target.split(' ').filter { it.isNotEmpty() }.toSet()
            val hits = mutableListOf<List<Int>>()
            for (line in matchable) {
                if (lineSimilarity(target, targetTokens, line.norm, line.tokens) >= 0.72) {
                    hits += listOf(line.originalIndex)
                }
            }
            // Fallback: a single Genius fragment might span two shorter split synced lines.
            if (hits.isEmpty() && targetTokens.size >= 4) {
                for (i in 0 until matchable.size - 1) {
                    val combinedNorm = "${matchable[i].norm} ${matchable[i + 1].norm}"
                    val combinedTokens = matchable[i].tokens + matchable[i + 1].tokens
                    if (lineSimilarity(target, targetTokens, combinedNorm, combinedTokens) >= 0.78) {
                        hits += listOf(matchable[i].originalIndex, matchable[i + 1].originalIndex)
                    }
                }
            }
            return hits
        }

        // Multi-line fragment (cap at 6 lines so giant full-verse referents don't paint half a song).
        val capped = fragLines.take(6)
        val fragTokenSets = capped.map { it.split(' ').filter { t -> t.isNotEmpty() }.toSet() }
        val windowSize = capped.size
        val hits = mutableListOf<List<Int>>()
        var i = 0
        while (i <= matchable.size - windowSize) {
            var scoreSum = 0.0
            var minLineScore = 1.0
            for (j in 0 until windowSize) {
                val s = lineSimilarity(capped[j], fragTokenSets[j], matchable[i + j].norm, matchable[i + j].tokens)
                scoreSum += s
                if (s < minLineScore) minLineScore = s
            }
            val avg = scoreSum / windowSize
            if (avg >= 0.72 && minLineScore >= 0.45) {
                hits += (0 until windowSize).map { matchable[i + it].originalIndex }
                i += windowSize
            } else {
                i++
            }
        }

        // Fallback: concatenated token overlap for provider line-break differences (e.g. 2 Genius lines = 3 LRCLIB lines).
        if (hits.isEmpty()) {
            val joinedFrag = capped.joinToString(" ")
            val joinedTokens = joinedFrag.split(' ').filter { it.isNotEmpty() }.toSet()
            if (joinedTokens.size >= 4) {
                val altWindow = (windowSize - 1).coerceAtLeast(1)..(windowSize + 1).coerceAtMost(matchable.size)
                var bestScore = 0.0
                var bestSpan: List<Int>? = null
                for (w in altWindow) {
                    if (w == windowSize) continue
                    for (start in 0..matchable.size - w) {
                        val combinedNorm = (0 until w).joinToString(" ") { matchable[start + it].norm }
                        val combinedTokens = (0 until w).flatMapTo(HashSet()) { matchable[start + it].tokens }
                        val s = lineSimilarity(joinedFrag, joinedTokens, combinedNorm, combinedTokens)
                        if (s > bestScore) {
                            bestScore = s
                            bestSpan = (0 until w).map { matchable[start + it].originalIndex }
                        }
                    }
                }
                if (bestScore >= 0.78 && bestSpan != null) {
                    hits += bestSpan
                }
            }
        }
        return hits
    }

    internal fun lineSimilarity(
        aNorm: String,
        aTokens: Set<String>,
        bNorm: String,
        bTokens: Set<String>,
    ): Double {
        if (aNorm == bNorm) return 1.0
        if (aNorm.isEmpty() || bNorm.isEmpty()) return 0.0

        // Strong containment check (e.g., Genius highlights half of a long line or omits ad-lib).
        val shorter = if (aNorm.length <= bNorm.length) aNorm else bNorm
        val longer = if (aNorm.length <= bNorm.length) bNorm else aNorm
        if (shorter.length >= 10 && longer.contains(shorter)) {
            val ratio = shorter.length.toDouble() / longer.length.toDouble()
            if (ratio >= 0.55) return (0.75 + 0.25 * ratio).coerceAtMost(1.0)
        }

        if (aTokens.isEmpty() || bTokens.isEmpty()) return 0.0
        val intersection = aTokens.count { it in bTokens }
        if (intersection == 0) return 0.0
        val union = aTokens.size + bTokens.size - intersection
        val jaccard = intersection.toDouble() / union.toDouble()
        val containment = intersection.toDouble() / minOf(aTokens.size, bTokens.size).toDouble()
        return if (minOf(aTokens.size, bTokens.size) >= 3) {
            maxOf(jaccard, containment * 0.85)
        } else {
            jaccard
        }
    }
}
