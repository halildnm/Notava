package com.music.bitchord

import com.music.bitchord.data.ai.AiDjFlowPreference
import com.music.bitchord.data.ai.AiDjRefinement
import com.music.bitchord.data.ai.AiDjSession
import com.music.bitchord.data.ai.AiDjTrackEntry
import com.music.bitchord.data.ai.AiDjTrackIdea
import com.music.bitchord.data.ai.AiReportSource
import com.music.bitchord.data.ai.GeminiAiClient
import com.music.bitchord.data.ai.OpenAiCompatibleAiClient
import com.music.bitchord.data.ai.dj.AiDjContextBuilder
import com.music.bitchord.data.ai.dj.AiDjHistoryStore
import com.music.bitchord.data.ai.dj.AiDjHistoryStoreEngine
import com.music.bitchord.data.ai.dj.AiDjTrackResolver
import com.music.bitchord.data.ai.dj.EnergyTarget
import com.music.bitchord.data.ai.dj.OnDeviceVibeDjEngine
import com.music.bitchord.data.ai.dj.PromptIntentParser
import com.music.bitchord.data.model.Song
import com.music.bitchord.data.playlist.DjFlowMode
import com.music.bitchord.data.playlist.SmartPlaylistKind
import com.music.bitchord.data.taste.AcousticProfile
import com.music.bitchord.data.taste.DecayedScore
import com.music.bitchord.data.taste.TasteProfileSnapshot
import com.music.bitchord.playback.smart.EnergySample
import com.music.bitchord.playback.smart.TrackAnalysis
import com.music.bitchord.ui.ai.AiDjRouteStateHolder
import com.music.bitchord.ui.ai.AiDjRouteUiState
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.nio.file.Files

class AiDjEngineTest {

    private fun song(
        id: String,
        title: String,
        artist: String,
        isVideo: Boolean = false,
        isPodcast: Boolean = false,
    ) = Song(
        videoId = id,
        title = title,
        artist = artist,
        thumbnailUrl = null,
        isVideo = isVideo,
        isPodcast = isPodcast,
    )

    @Test
    fun intentParser_extractsTurkishNightDriveBpmCountAndGenres() {
        val intent = PromptIntentParser.parse(
            "Gece 2'de yağmurlu İstanbul yolunda sürülecek melankolik Anadolu rock ve synthwave, tempolu olmasın, 18 şarkı",
        )
        assertEquals(18, intent.targetCount)
        assertEquals(EnergyTarget.LOW, intent.energy)
        assertTrue(intent.preferTurkish)
        assertTrue("Anadolu Rock" in intent.genreHints)
        assertTrue("Synthwave" in intent.genreHints)
        assertTrue(intent.searchQueries.isNotEmpty())
    }

    @Test
    fun intentParser_convertsDurationAndBpmPlusForWorkouts() {
        val intent = PromptIntentParser.parse(
            "Morning running workout 130+ BPM hip-hop and electronic for 45 minutes, hidden gems",
        )
        assertEquals(13, intent.targetCount) // 45 / 3.5 = 12.85 -> 13
        assertEquals(130, intent.minBpm)
        assertEquals(EnergyTarget.HIGH, intent.energy)
        assertEquals(DjFlowMode.RISING_TEMPO, intent.preferredFlow)
        assertTrue(intent.discoveryBias >= 0.8f)
    }

    @Test
    fun intentParser_appliesOneTapRefinementsCorrectly() {
        val chill = PromptIntentParser.parse("gece sakin rock", refinement = AiDjRefinement.MORE_ENERGETIC)
        assertEquals(EnergyTarget.HIGH, chill.energy)
        assertEquals(DjFlowMode.RISING_TEMPO, chill.preferredFlow)

        val discovery = PromptIntentParser.parse("favorilerimden rock", refinement = AiDjRefinement.MORE_DISCOVERY)
        assertTrue(discovery.discoveryBias >= 0.85f)

        val harmonic = PromptIntentParser.parse("indie pop", refinement = AiDjRefinement.HARMONIC_ORDER)
        assertEquals(DjFlowMode.HARMONIC_CAMELOT, harmonic.preferredFlow)
    }

    @Test
    fun contextBuilder_excludesMutedArtistsFromTopArtistsAndIncludesInBlock() {
        val now = 1_700_000_000_000L
        val snapshot = TasteProfileSnapshot(
            artistAffinities = mapOf(
                "duman" to DecayedScore(12.0, now),
                "muted artist" to DecayedScore(20.0, now),
                "radiohead" to DecayedScore(10.0, now),
            ),
            genreAffinities = mapOf(
                "rock" to DecayedScore(8.0, now),
                "synthwave" to DecayedScore(6.0, now),
            ),
            mutedArtists = setOf("muted artist"),
            acousticTaste = AcousticProfile(
                bpmMean = 112.4,
                bpmStd = 12.0,
                energyMean = 0.54,
                lowEnergyMean = 0.40,
                vocalMean = 0.72,
            ),
        )

        val summary = AiDjContextBuilder.summarizeTaste(snapshot, nowMs = now, hourOfDay = 23)
        assertFalse("muted artist" in summary.topArtists)
        assertTrue("duman" in summary.topArtists)
        assertTrue("muted artist" in summary.mutedArtists)
        assertEquals(112, summary.preferredBpm)

        val intent = PromptIntentParser.parse("gece rock")
        val block = AiDjContextBuilder.formatContextBlock(
            intent = intent,
            tasteSummary = summary,
            seedSong = song("s1", "Her Şeyi Yak", "Duman"),
        )
        assertTrue(block.contains("Muted Artists (STRICTLY EXCLUDE): muted artist"))
        assertTrue(block.contains("Her Şeyi Yak"))
    }

    @Test
    fun trackResolver_prefersOfficialAudioOverKaraokeSlowedAndVideo() {
        val idea = AiDjTrackIdea(title = "Creep", artist = "Radiohead", reason = "Iconic melancholic build")
        val karaoke = song("k1", "Creep (Karaoke Version)", "Radiohead")
        val slowed = song("s1", "Creep (Slowed + Reverb)", "Radiohead")
        val video = song("v1", "Creep", "Radiohead", isVideo = true)
        val official = song("o1", "Creep", "Radiohead", isVideo = false)
        val podcast = song("p1", "Creep", "Radiohead", isPodcast = true)

        val picked = AiDjTrackResolver.selectBestCandidate(
            idea = idea,
            candidates = listOf(karaoke, slowed, podcast, video, official),
            allowVariants = false,
        )
        assertNotNull(picked)
        assertEquals("o1", picked?.videoId)
    }

    @Test
    fun trackResolver_respectsMutedSuppressionAndPinsSeedSong() = runBlocking {
        val seed = song("seed1", "Gülpembe", "Barış Manço")
        val ideas = listOf(
            AiDjTrackIdea("Dönence", "Barış Manço", "Atmospheric classic"),
            AiDjTrackIdea("Blocked Song", "Muted Band", "Should be skipped"),
        )
        val resolved = AiDjTrackResolver.resolveIdeas(
            ideas = ideas,
            promptText = "Anadolu rock",
            seedSong = seed,
            isSuppressed = { it.artist.equals("Muted Band", ignoreCase = true) },
            searchSongs = { query ->
                when {
                    query.contains("Dönence") -> listOf(song("id2", "Dönence", "Barış Manço"))
                    query.contains("Blocked") -> listOf(song("id3", "Blocked Song", "Muted Band"))
                    else -> emptyList()
                }
            },
        )
        assertEquals(2, resolved.size)
        assertEquals("seed1", resolved[0].videoId)
        assertEquals("id2", resolved[1].videoId)

        val (ordered, mode) = AiDjTrackResolver.applyFlowOrdering(
            entries = resolved + listOf(
                AiDjTrackEntry.fromSong(song("id4", "Track 3", "Artist 3")),
                AiDjTrackEntry.fromSong(song("id5", "Track 4", "Artist 4")),
            ),
            flowPreference = AiDjFlowPreference.RISING_TEMPO,
            recommendedFlowName = null,
            seedSong = seed,
            analysisOf = { id ->
                when (id) {
                    "id2" -> TrackAnalysis(
                        status = TrackAnalysis.STATUS_READY,
                        bpm = 138.0,
                        key = "8A",
                        energyCurve = listOf(EnergySample(10.0, 0.8)),
                    )
                    "id4" -> TrackAnalysis(
                        status = TrackAnalysis.STATUS_READY,
                        bpm = 90.0,
                        key = "8A",
                        energyCurve = listOf(EnergySample(10.0, 0.3)),
                    )
                    "id5" -> TrackAnalysis(
                        status = TrackAnalysis.STATUS_READY,
                        bpm = 114.0,
                        key = "8A",
                        energyCurve = listOf(EnergySample(10.0, 0.55)),
                    )
                    else -> null
                }
            },
        )
        assertEquals("RISING_TEMPO", mode)
        assertEquals("seed1", ordered.first().videoId)
        assertEquals(listOf("id4", "id5", "id2"), ordered.drop(1).map { it.videoId })
    }

    @Test
    fun openAiClient_enforcesHttpsForRemoteAndAllowsLocalOllamaHttp() {
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("https://openrouter.ai/api/v1"))
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("https://api.groq.com/openai/v1/"))
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("http://localhost:11434/v1"))
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("http://127.0.0.1:11434/v1"))
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("http://192.168.1.42:11434/v1"))
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("http://10.0.0.5:11434/v1"))
        assertNull(OpenAiCompatibleAiClient.validateEndpointUrl("http://mybox.local:11434/v1"))
        assertNotNull(OpenAiCompatibleAiClient.validateEndpointUrl("http://api.openai.com/v1"))
        assertNotNull(OpenAiCompatibleAiClient.validateEndpointUrl("not-a-url"))

        assertEquals(
            "http://192.168.1.42:11434/v1/chat/completions",
            OpenAiCompatibleAiClient.chatCompletionUrl("http://192.168.1.42:11434/v1/chat/completions/"),
        )
    }

    @Test
    fun openAiClient_extractsAssistantContentAndParsesBlueprintWithThinkTags() {
        val responseBody = """
            {
              "choices": [
                {
                  "message": {
                    "role": "assistant",
                    "content": "<think>planning smooth transition</think>\n```json\n{\"sessionTitle\":\"Midnight Anatolia\",\"curatorNote\":\"Warm nocturnal guitar journey.\",\"moodTags\":[\"Nocturnal\",\"Rock\"],\"recommendedFlow\":\"HARMONIC_CAMELOT\",\"tracks\":[{\"title\":\"Dönence\",\"artist\":\"Barış Manço\",\"reason\":\"Hypnotic analog synth opening\",\"targetBpm\":106},{\"title\":\"Cambaz\",\"artist\":\"Mor ve Ötesi\",\"reason\":\"Drives the mid-set momentum\",\"targetBpm\":124}]}\n```"
                  }
                }
              ]
            }
        """.trimIndent()

        val extracted = OpenAiCompatibleAiClient.extractAssistantContent(responseBody)
        assertNotNull(extracted)
        val blueprint = GeminiAiClient.parseAiDjBlueprintJson(
            rawText = extracted!!,
            fallbackTitle = "Fallback",
            source = AiReportSource.OPENAI_COMPATIBLE,
            modelId = "qwen2.5:7b",
        )
        assertEquals("Midnight Anatolia", blueprint.sessionTitle)
        assertEquals("HARMONIC_CAMELOT", blueprint.recommendedFlow)
        assertEquals(AiReportSource.OPENAI_COMPATIBLE, blueprint.source)
        assertEquals("qwen2.5:7b", blueprint.modelId)
        assertEquals(2, blueprint.tracks.size)
        assertEquals("Dönence", blueprint.tracks[0].title)
        assertEquals(106, blueprint.tracks[0].targetBpm)
    }

    @Test
    fun historyStoreEngine_capsAtMaxAndSurvivesCorruptJson() {
        val engine = AiDjHistoryStoreEngine(maxSessions = 3)
        repeat(5) { idx ->
            engine.save(
                AiDjSession(
                    id = "s$idx",
                    prompt = "prompt $idx",
                    title = "Mix $idx",
                    curatorNote = "Note $idx",
                    createdAtMs = 1000L + idx,
                ),
            )
        }
        assertEquals(listOf("s4", "s3", "s2"), engine.all().map { it.id })

        val encoded = engine.encodeToJson()
        val restored = AiDjHistoryStoreEngine(maxSessions = 3)
        restored.loadFromJson(encoded)
        assertEquals(listOf("s4", "s3", "s2"), restored.all().map { it.id })

        // Corrupt JSON does not wipe valid state
        restored.loadFromJson("{not valid json!!!")
        assertEquals(3, restored.all().size)
    }

    @Test
    fun onDeviceScorer_ranksTracksMatchingEnergyAndPenalizesKaraoke() {
        val workoutIntent = PromptIntentParser.parse("running workout 130+ BPM")
        val fastTrack = song("fast", "Run Fast", "Runner")
        val slowTrack = song("slow", "Sleep Soft", "Dreamer")
        val karaokeFast = song("kar", "Run Fast (Karaoke)", "Runner")

        val ranked = OnDeviceVibeDjEngine.scoreCandidates(
            songs = listOf(slowTrack, karaokeFast, fastTrack),
            intent = workoutIntent,
            snapshot = TasteProfileSnapshot(),
            analysisOf = { id ->
                when (id) {
                    "fast", "kar" -> TrackAnalysis(
                        status = TrackAnalysis.STATUS_READY,
                        bpm = 136.0,
                        energyCurve = listOf(EnergySample(15.0, 0.88)),
                    )
                    "slow" -> TrackAnalysis(
                        status = TrackAnalysis.STATUS_READY,
                        bpm = 74.0,
                        energyCurve = listOf(EnergySample(15.0, 0.22)),
                    )
                    else -> null
                }
            },
            isSuppressed = { false },
        )
        assertEquals("fast", ranked.first().videoId)
        assertEquals("kar", ranked.last().videoId)
    }

    @Test
    fun historyStore_writeAtomicSerializesConcurrentWritesWithoutCorruption() = runBlocking {
        val dir = Files.createTempDirectory("notava_aidj_test").toFile()
        val target = dir.resolve("ai_dj_history.json")
        try {
            val jobs = (1..16).map { i ->
                async(Dispatchers.IO) {
                    val engine = AiDjHistoryStoreEngine(maxSessions = 4)
                    engine.save(
                        AiDjSession(
                            id = "s$i",
                            prompt = "night drive $i",
                            title = "Mix $i",
                            curatorNote = "Note $i",
                            createdAtMs = 10_000L + i,
                        ),
                    )
                    AiDjHistoryStore.writeAtomic(target, engine.encodeToJson())
                }
            }
            jobs.awaitAll()
            assertTrue(target.exists())
            val verifier = AiDjHistoryStoreEngine(maxSessions = 4)
            val loaded = verifier.loadFromJson(target.readText())
            assertEquals(1, loaded.size)
            assertTrue(loaded.first().id.startsWith("s"))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun routeStateHolder_preservesActiveSessionAndPreventsDuplicateAutoTrigger() {
        val routeId = 9001L
        val session = AiDjSession(
            id = "session-1",
            prompt = "night rock",
            title = "Night Rock",
            curatorNote = "Warm guitars",
            createdAtMs = 1_000L,
        )
        val state = AiDjRouteUiState(
            promptText = "night rock",
            seedSong = null,
            useTasteDna = true,
            flowPreference = AiDjFlowPreference.AUTO,
            activeSession = session,
            autoTriggered = true,
            selectedSmartKind = SmartPlaylistKind.NIGHT_MODE,
        )
        AiDjRouteStateHolder.put(routeId, state)
        val restored = AiDjRouteStateHolder.get(routeId)
        assertNotNull(restored)
        assertEquals("session-1", restored?.activeSession?.id)
        assertTrue(restored?.autoTriggered == true)
        assertEquals(SmartPlaylistKind.NIGHT_MODE, restored?.selectedSmartKind)
    }
}
