package com.music.bitchord

import com.music.bitchord.data.ai.CachedSongLyricAnnotations
import com.music.bitchord.data.ai.GeminiAiClient
import com.music.bitchord.data.ai.GeminiApiException
import com.music.bitchord.data.ai.LyricAnnotationsCache
import com.music.bitchord.data.ai.LyricAnnotationsCacheEngine
import com.music.bitchord.data.ai.LyricAnnotationsCacheSnapshot
import com.music.bitchord.data.ai.LyricAnnotationsRepository
import com.music.bitchord.data.ai.projectForLines
import com.music.bitchord.data.lyrics.GeniusAnnotationsFetch
import com.music.bitchord.data.lyrics.GeniusAnnotationsResult
import com.music.bitchord.data.lyrics.GeniusReferent
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationMatcher
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LyricAnnotationsAppTest {

    private val sampleLines = listOf(
        LyricLine(0L, "[Verse 1]"),
        LyricLine(4_000L, "Gecenin içinden geçer bu tren"),
        LyricLine(8_000L, "Pencereden akar eski zamanlar"),
        LyricLine(12_000L, ""),
        LyricLine(14_000L, "Yıldızlara yazdım adını dün gece"),
        LyricLine(18_000L, "Sönmeyen bir ateş gibi yandın"),
        LyricLine(24_000L, "Yıldızlara yazdım adını dün gece"),
        LyricLine(28_000L, "Sönmeyen bir ateş gibi yandın"),
    )

    @Test
    fun `parseLyricAnnotationsJson parses ranges skips headers propagates repeated chorus and strips fences`() {
        val raw = """
            <think>Analyzing metaphors...</think>
            ```json
            {
              "annotations": [
                {
                  "startLine": 1,
                  "endLine": 2,
                  "explanation": "Tren imgesi geçen zamanı ve geri dönülemeyen yolculuğu simgeler."
                },
                {
                  "startLine": 4,
                  "endLine": 5,
                  "explanation": "Nakarat, unutulmayan bir aşkın kalıcı izini ateş metaforuyla vurgular."
                }
              ]
            }
            ```
        """.trimIndent()

        val parsed = GeminiAiClient.parseLyricAnnotationsJson(
            rawText = raw,
            lines = sampleLines,
            origin = LyricAnnotationOrigin.GEMINI,
            modelId = "gemini-3.5-flash-lite",
        )
        assertEquals(2, parsed.size)
        assertEquals(listOf(1, 2), parsed[0].lineIndices)
        assertFalse(parsed[0].translatable)
        // Chorus at 4..5 must automatically link repeated occurrence at 6..7.
        assertEquals(listOf(4, 5, 6, 7), parsed[1].lineIndices)
        assertEquals("Yıldızlara yazdım adını dün gece\nSönmeyen bir ateş gibi yandın", parsed[1].quote)
    }

    @Test
    fun `parseSingleLineAnnotationJson anchors tightly to target line and rejects malformed json`() {
        val raw = """
            {
              "startLine": 0,
              "endLine": 5,
              "explanation": "Pencereden akan zaman, nostaljik bir hatıra akışını temsil eder."
            }
        """.trimIndent()

        val ann = GeminiAiClient.parseSingleLineAnnotationJson(
            rawText = raw,
            lines = sampleLines,
            targetIndex = 2,
            origin = LyricAnnotationOrigin.OPENAI_COMPATIBLE,
            modelId = "llama3.1:8b",
        )
        assertTrue(2 in ann.lineIndices)
        // Clamped tightly around targetIndex (2 +/- 1) and excludes gap at index 3.
        assertEquals(listOf(1, 2), ann.lineIndices)
        assertTrue(ann.singleLine)
        assertEquals(LyricAnnotationOrigin.OPENAI_COMPATIBLE, ann.origin)

        var threw = false
        try {
            GeminiAiClient.parseSingleLineAnnotationJson(
                rawText = "not json",
                lines = sampleLines,
                targetIndex = 2,
                origin = LyricAnnotationOrigin.GEMINI,
                modelId = "gemini-3.5-flash-lite",
            )
        } catch (_: GeminiApiException) {
            threw = true
        }
        assertTrue(threw)
    }

    @Test
    fun `cache engine evicts eldest survives json round trip and projects Genius vs AI with provider change`() {
        val engine = LyricAnnotationsCacheEngine(maxEntries = 2)
        val fp = LyricAnnotationMatcher.fingerprintLyrics(sampleLines)
        val entry1 = CachedSongLyricAnnotations(
            cacheKey = "lyrics_ann:v1",
            lyricsFingerprint = fp,
            updatedAtMs = 100L,
            geniusChecked = true,
            geniusReferents = listOf(
                GeniusReferent(
                    id = 99L,
                    fragment = "Gecenin icinden gecer bu tren",
                    annotation = "Community note about the midnight train metaphor.",
                    verified = true,
                ),
            ),
            aiLanguageTag = "tr-TR",
            aiOrigin = LyricAnnotationOrigin.GEMINI,
            aiModelId = "gemini-3.5-flash-lite",
            aiAnnotations = listOf(
                LyricAnnotation(
                    id = "ai:4-5",
                    lineIndices = listOf(4, 5),
                    quote = "Yıldızlara yazdım adını dün gece\nSönmeyen bir ateş gibi yandın",
                    explanation = "AI Türkçe yorum.",
                    origin = LyricAnnotationOrigin.GEMINI,
                    translatable = false,
                ),
            ),
            singleLineAnnotations = listOf(
                LyricAnnotation(
                    id = "single:2",
                    lineIndices = listOf(2),
                    quote = "Pencereden akar eski zamanlar",
                    explanation = "Tek satırlık AI açıklaması.",
                    origin = LyricAnnotationOrigin.GEMINI,
                    translatable = false,
                    singleLine = true,
                ),
            ),
            activeSource = LyricAnnotationOrigin.GENIUS,
        )
        engine.put(entry1)
        engine.put(CachedSongLyricAnnotations(cacheKey = "lyrics_ann:v2", updatedAtMs = 200L))
        engine.put(CachedSongLyricAnnotations(cacheKey = "lyrics_ann:v3", updatedAtMs = 300L))
        assertEquals(2, engine.totalCount())
        assertNull(engine.get("lyrics_ann:v1"))
        assertNotNull(engine.get("lyrics_ann:v2"))

        val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
        val encoded = json.encodeToString(LyricAnnotationsCacheSnapshot.serializer(), engine.snapshot())
        val restored = LyricAnnotationsCacheEngine(json.decodeFromString(LyricAnnotationsCacheSnapshot.serializer(), encoded))
        assertEquals(2, restored.totalCount())

        // Projecting entry1 in GENIUS mode includes Genius note on line 1 + single-line AI note on line 2.
        val projectedGenius = entry1.projectForLines(sampleLines, "tr-TR")
        assertTrue(projectedGenius.hasGenius)
        assertTrue(projectedGenius.hasAi)
        assertEquals(LyricAnnotationOrigin.GENIUS, projectedGenius.activeSource)
        assertEquals(setOf(1, 2), projectedGenius.annotatedLineIndices())

        // Switching activeSource to GEMINI exposes AI notes on 4,5 + single-line note on 2.
        val projectedAi = entry1.copy(activeSource = LyricAnnotationOrigin.GEMINI).projectForLines(sampleLines, "tr-TR")
        assertEquals(LyricAnnotationOrigin.GEMINI, projectedAi.activeSource)
        assertEquals(setOf(2, 4, 5), projectedAi.annotatedLineIndices())

        // Switching lyrics provider (different line indices) re-aligns Genius referents cleanly
        // while safely ignoring stale AI indices from the old fingerprint.
        val shiftedProviderLines = listOf(
            LyricLine(1_000L, "Intro ad-lib"),
            LyricLine(2_000L, "Extra line"),
            LyricLine(5_000L, "Gecenin içinden geçer bu tren"),
        )
        val projectedShifted = entry1.projectForLines(shiftedProviderLines, "tr-TR")
        assertTrue(projectedShifted.hasGenius)
        assertFalse(projectedShifted.hasAi)
        assertEquals(setOf(2), projectedShifted.annotatedLineIndices())
    }

    @Test
    fun `single-line AI annotations respect languageTag while staying compatible with legacy null tags`() {
        val fp = LyricAnnotationMatcher.fingerprintLyrics(sampleLines)
        val entry = CachedSongLyricAnnotations(
            cacheKey = "lyrics_ann:lang_test",
            lyricsFingerprint = fp,
            updatedAtMs = 1_000L,
            geniusChecked = true,
            singleLineAnnotations = listOf(
                LyricAnnotation(
                    id = "single:tr:1",
                    lineIndices = listOf(1),
                    quote = "Gecenin içinden geçer bu tren",
                    explanation = "Türkçe tek satır açıklaması.",
                    origin = LyricAnnotationOrigin.GEMINI,
                    translatable = false,
                    singleLine = true,
                    languageTag = "tr-TR",
                ),
                LyricAnnotation(
                    id = "single:legacy:2",
                    lineIndices = listOf(2),
                    quote = "Pencereden akar eski zamanlar",
                    explanation = "Legacy untagged note.",
                    origin = LyricAnnotationOrigin.GEMINI,
                    translatable = false,
                    singleLine = true,
                    languageTag = null,
                ),
            ),
        )

        val inTurkish = entry.projectForLines(sampleLines, "tr")
        assertEquals(setOf(1, 2), inTurkish.annotatedLineIndices())

        val inEnglish = entry.projectForLines(sampleLines, "en-US")
        // Turkish-tagged line 1 is filtered out in English, while legacy untagged line 2 remains valid.
        assertEquals(setOf(2), inEnglish.annotatedLineIndices())
    }

    @Test
    fun `ensureGeniusLoaded does not negative-cache NetworkError and caches NotFound cleanly`() = runBlocking {
        LyricAnnotationsCache.clear()
        try {
            val offlineSong = Song(
                videoId = "vid_offline_retry",
                title = "Gece Treni",
                artist = "Test Artist",
                thumbnailUrl = null,
            )
            var calls = 0
            val first = LyricAnnotationsRepository.ensureGeniusLoadedWith(
                song = offlineSong,
                lines = sampleLines,
                languageTag = "tr-TR",
            ) { _, _ ->
                calls++
                GeniusAnnotationsFetch.NetworkError
            }
            assertFalse(first.geniusChecked)
            assertFalse(first.hasGenius)
            assertNull(LyricAnnotationsCache.get(LyricAnnotationsCacheEngine.trackKey(offlineSong)))

            // Once back online, the next lookup must retry and persist the Genius notes.
            val second = LyricAnnotationsRepository.ensureGeniusLoadedWith(
                song = offlineSong,
                lines = sampleLines,
                languageTag = "tr-TR",
            ) { _, _ ->
                calls++
                GeniusAnnotationsFetch.Found(
                    GeniusAnnotationsResult(
                        songId = 42L,
                        songUrl = "https://genius.com/test",
                        referents = listOf(
                            GeniusReferent(
                                id = 7L,
                                fragment = "Gecenin icinden gecer bu tren",
                                annotation = "Midnight train symbolizes passing years.",
                                verified = true,
                            ),
                        ),
                    ),
                )
            }
            assertEquals(2, calls)
            assertTrue(second.geniusChecked)
            assertTrue(second.hasGenius)
            assertEquals(setOf(1), second.annotatedLineIndices())

            // A genuine NotFound response IS cached so Genius isn't repeatedly polled.
            val missingSong = Song(
                videoId = "vid_not_found_song",
                title = "Obscure Demo",
                artist = "Nobody",
                thumbnailUrl = null,
            )
            var notFoundCalls = 0
            val nf1 = LyricAnnotationsRepository.ensureGeniusLoadedWith(
                song = missingSong,
                lines = sampleLines,
                languageTag = "en",
            ) { _, _ ->
                notFoundCalls++
                GeniusAnnotationsFetch.NotFound
            }
            val nf2 = LyricAnnotationsRepository.ensureGeniusLoadedWith(
                song = missingSong,
                lines = sampleLines,
                languageTag = "en",
            ) { _, _ ->
                notFoundCalls++
                GeniusAnnotationsFetch.NotFound
            }
            assertEquals(1, notFoundCalls)
            assertTrue(nf1.geniusChecked)
            assertTrue(nf2.geniusChecked)
            assertFalse(nf2.hasGenius)
        } finally {
            LyricAnnotationsCache.clear()
        }
    }
}
