package com.music.bitchord.data.lyrics

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class LyricAnnotationsTest {

    @Test
    fun `Genius parseReferentsJson prefers verified annotations parses DOM fallback and skips rejected`() {
        val json = """
            {
              "response": {
                "referents": [
                  {
                    "id": 101,
                    "fragment": "Karanlıkta parlar yıldızlar\nYolunu bulursun elbet",
                    "url": "https://genius.com/101",
                    "annotations": [
                      {
                        "state": "accepted",
                        "verified": false,
                        "votes_total": 42,
                        "body": { "plain": "Popular community note with lots of upvotes." }
                      },
                      {
                        "state": "verified",
                        "verified": true,
                        "votes_total": 5,
                        "body": { "plain": "Official artist-verified note explaining the metaphor." },
                        "authors": [ { "user": { "name": "ArtistOfficial" } } ]
                      }
                    ]
                  },
                  {
                    "id": 102,
                    "fragment": "Dom based line",
                    "annotations": [
                      {
                        "state": "accepted",
                        "verified": false,
                        "votes_total": 3,
                        "body": {
                          "dom": {
                            "tag": "root",
                            "children": [
                              { "tag": "p", "children": [ "Extracted from ", { "tag": "em", "children": ["DOM tree"] }, " cleanly." ] }
                            ]
                          }
                        }
                      }
                    ]
                  },
                  {
                    "id": 103,
                    "fragment": "Rejected line",
                    "annotations": [
                      {
                        "state": "deleted",
                        "verified": false,
                        "votes_total": 10,
                        "body": { "plain": "Should be skipped because state is deleted." }
                      }
                    ]
                  },
                  {
                    "id": 104,
                    "fragment": "Too short",
                    "annotations": [
                      {
                        "state": "accepted",
                        "verified": false,
                        "votes_total": 1,
                        "body": { "plain": "Nice!" }
                      }
                    ]
                  }
                ]
              }
            }
        """.trimIndent()

        val referents = Genius.parseReferentsJson(json)
        assertEquals(2, referents.size)

        val first = referents.first { it.id == 101L }
        assertTrue(first.verified)
        assertEquals("ArtistOfficial", first.author)
        assertTrue(first.annotation.contains("Official artist-verified"))

        val second = referents.first { it.id == 102L }
        assertFalse(second.verified)
        assertEquals("Extracted from DOM tree cleanly.", second.annotation)
    }

    @Test
    fun `alignGeniusReferents matches Turkish diacritics multi-line blocks and repeated choruses`() {
        val lyrics = listOf(
            LyricLine(0L, "[Verse 1]"),
            LyricLine(5_000L, "Gecenin sessizliğinde yürürken"),
            LyricLine(9_000L, "Eski sokaklar fısıldar adını"),
            LyricLine(12_000L, ""), // gap
            LyricLine(15_000L, "[Chorus]"),
            LyricLine(16_000L, "Karanlıkta parlar yıldızlar"),
            LyricLine(20_000L, "Yolunu bulursun elbet"),
            LyricLine(25_000L, "[Verse 2]"),
            LyricLine(26_000L, "Yeni bir sabah doğar pencerende"),
            LyricLine(30_000L, "[Chorus]"),
            LyricLine(31_000L, "Karanlıkta parlar yıldızlar"),
            LyricLine(35_000L, "Yolunu bulursun elbet"),
        )

        val referents = listOf(
            GeniusReferent(
                id = 1L,
                fragment = "Karanlikta parlar yildizlar\nYolunu bulursun elbet",
                annotation = "Nakarat, umudun en zor anlarda bile sürdüğünü anlatır.",
                verified = true,
                votesTotal = 12,
            ),
            GeniusReferent(
                id = 2L,
                fragment = "Eski sokaklar fisildar adini",
                annotation = "Geçmiş anıların şehirle özdeşleşmesine gönderme yapar.",
                verified = false,
                votesTotal = 4,
            ),
        )

        val aligned = LyricAnnotationMatcher.alignGeniusReferents(referents, lyrics)
        assertEquals(2, aligned.size)

        val verseNote = aligned.first { it.id == "genius:2" }
        assertEquals(listOf(2), verseNote.lineIndices)
        assertEquals("Eski sokaklar fısıldar adını", verseNote.quote)

        val chorusNote = aligned.first { it.id == "genius:1" }
        // Both Chorus 1 (5, 6) and Chorus 2 (10, 11) must be linked under one annotation!
        assertEquals(listOf(5, 6, 10, 11), chorusNote.lineIndices)
        // Quote must only show the first contiguous block, not repeat the chorus twice.
        assertEquals("Karanlıkta parlar yıldızlar\nYolunu bulursun elbet", chorusNote.quote)
        assertTrue(chorusNote.verified)
        assertTrue(chorusNote.translatable)
    }

    @Test
    fun `propagateRepeatedBlocks links repeated AI chorus without stealing claimed lines`() {
        val lyrics = listOf(
            LyricLine(1_000L, "Hold onto the fading embers"),
            LyricLine(4_000L, "We light the sky before December"),
            LyricLine(8_000L, "A quiet bridge in the middle"),
            LyricLine(12_000L, "Hold onto the fading embers"),
            LyricLine(15_000L, "We light the sky before December"),
        )
        val initial = listOf(
            LyricAnnotation(
                id = "ai:0-1",
                lineIndices = listOf(0, 1),
                quote = "Hold onto the fading embers\nWe light the sky before December",
                explanation = "Metaphor for preserving passion before winter sets in.",
                origin = LyricAnnotationOrigin.GEMINI,
                translatable = false,
            ),
        )
        val expanded = LyricAnnotationMatcher.propagateRepeatedBlocks(initial, lyrics)
        assertEquals(1, expanded.size)
        assertEquals(listOf(0, 1, 3, 4), expanded.first().lineIndices)
    }

    @Test
    fun `fingerprintLyrics is stable and changes when lyrics differ`() {
        val a = listOf(LyricLine(1000L, "Hello world"), LyricLine(2000L, "Second line"))
        val b = listOf(LyricLine(1500L, "Hello, world!"), LyricLine(2500L, "Second line"))
        val c = listOf(LyricLine(1000L, "Different track"), LyricLine(2000L, "Second line"))

        assertEquals(
            LyricAnnotationMatcher.fingerprintLyrics(a),
            LyricAnnotationMatcher.fingerprintLyrics(b),
        )
        assertNotEquals(
            LyricAnnotationMatcher.fingerprintLyrics(a),
            LyricAnnotationMatcher.fingerprintLyrics(c),
        )
    }
}
