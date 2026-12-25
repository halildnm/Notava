package com.music.bitchord.data.ai

import com.music.bitchord.data.Http
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationMatcher
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.lyrics.isGeniusSectionHeader
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException
import java.util.Locale
import java.util.concurrent.TimeUnit

class GeminiApiException(
    val httpCode: Int?,
    message: String,
    cause: Throwable? = null,
) : IOException(message, cause)

/**
 * Lightweight REST client for Google Gemini `generateContent` using OkHttp and
 * strict JSON structured outputs. Sends the API key strictly in the
 * `x-goog-api-key` header (never in query URLs).
 */
object GeminiAiClient {
    private const val BASE_URL = "https://generativelanguage.googleapis.com/v1beta/models"
    private val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    private val client by lazy {
        Http.transportClient.newBuilder()
            .callTimeout(45, TimeUnit.SECONDS)
            .connectTimeout(12, TimeUnit.SECONDS)
            .readTimeout(45, TimeUnit.SECONDS)
            .build()
    }

    private data class RawGenerationResult(
        val text: String,
        val modelId: String,
        val finishReason: String?,
    )

    suspend fun generateSongReport(
        apiKey: String,
        model: GeminiModel,
        cacheKey: String,
        facts: SongGroundingFacts,
        languageTag: String,
    ): SongAiReport = withContext(Dispatchers.IO) {
        val outputLanguage = displayLanguageName(languageTag)
        val systemInstruction = buildSongSystemInstruction(outputLanguage)
        val userPrompt = buildSongPrompt(facts, outputLanguage)
        val result = executeWithFailover(
            apiKey = apiKey,
            preferredModel = model,
            systemInstruction = systemInstruction,
            userPrompt = userPrompt,
            schema = songResponseSchema(),
        )
        parseSongReportJson(
            rawText = result.text,
            cacheKey = cacheKey,
            facts = facts,
            languageTag = languageTag,
            modelId = result.modelId,
        )
    }

    suspend fun generateArtistReport(
        apiKey: String,
        model: GeminiModel,
        cacheKey: String,
        facts: ArtistGroundingFacts,
        languageTag: String,
    ): ArtistAiReport = withContext(Dispatchers.IO) {
        val outputLanguage = displayLanguageName(languageTag)
        val systemInstruction = buildArtistSystemInstruction(outputLanguage)
        val userPrompt = buildArtistPrompt(facts, outputLanguage)
        val result = executeWithFailover(
            apiKey = apiKey,
            preferredModel = model,
            systemInstruction = systemInstruction,
            userPrompt = userPrompt,
            schema = artistResponseSchema(),
        )
        parseArtistReportJson(
            rawText = result.text,
            cacheKey = cacheKey,
            facts = facts,
            languageTag = languageTag,
            modelId = result.modelId,
        )
    }

    suspend fun generateAiDjBlueprint(
        apiKey: String,
        model: GeminiModel,
        userPrompt: String,
        contextBlock: String,
        targetCount: Int,
        languageTag: String,
    ): AiDjBlueprint = withContext(Dispatchers.IO) {
        val outputLanguage = displayLanguageName(languageTag)
        val systemInstruction = buildAiDjSystemInstruction(outputLanguage, targetCount)
        val prompt = buildAiDjUserPrompt(
            userPrompt = userPrompt,
            contextBlock = contextBlock,
            targetCount = targetCount,
            outputLanguage = outputLanguage,
        )
        val result = executeWithFailover(
            apiKey = apiKey,
            preferredModel = model,
            systemInstruction = systemInstruction,
            userPrompt = prompt,
            schema = aiDjResponseSchema(),
        )
        parseAiDjBlueprintJson(
            rawText = result.text,
            fallbackTitle = userPrompt,
            source = AiReportSource.GEMINI,
            modelId = result.modelId,
        )
    }

    suspend fun generateLyricAnnotations(
        apiKey: String,
        model: GeminiModel,
        song: Song,
        lines: List<LyricLine>,
        languageTag: String,
    ): Pair<List<LyricAnnotation>, String> = withContext(Dispatchers.IO) {
        val outputLanguage = displayLanguageName(languageTag)
        val systemInstruction = buildLyricAnnotationsSystemInstruction(outputLanguage)
        val userPrompt = buildLyricAnnotationsUserPrompt(song, lines, outputLanguage)
        val result = executeWithFailover(
            apiKey = apiKey,
            preferredModel = model,
            systemInstruction = systemInstruction,
            userPrompt = userPrompt,
            schema = lyricAnnotationsResponseSchema(),
        )
        val annotations = parseLyricAnnotationsJson(
            rawText = result.text,
            lines = lines,
            origin = LyricAnnotationOrigin.GEMINI,
            modelId = result.modelId,
        )
        annotations to result.modelId
    }

    suspend fun explainSingleLyricLine(
        apiKey: String,
        model: GeminiModel,
        song: Song,
        lines: List<LyricLine>,
        targetIndex: Int,
        languageTag: String,
    ): Pair<LyricAnnotation, String> = withContext(Dispatchers.IO) {
        val outputLanguage = displayLanguageName(languageTag)
        val systemInstruction = buildSingleLineSystemInstruction(outputLanguage)
        val userPrompt = buildSingleLineUserPrompt(song, lines, targetIndex, outputLanguage)
        val result = executeWithFailover(
            apiKey = apiKey,
            preferredModel = model,
            systemInstruction = systemInstruction,
            userPrompt = userPrompt,
            schema = singleLineAnnotationResponseSchema(),
        )
        val annotation = parseSingleLineAnnotationJson(
            rawText = result.text,
            lines = lines,
            targetIndex = targetIndex,
            origin = LyricAnnotationOrigin.GEMINI,
            modelId = result.modelId,
        )
        annotation to result.modelId
    }

    internal fun buildLyricAnnotationsSystemInstruction(outputLanguage: String): String = """
        You are a sharp Genius-style music lyric editor inside the Notava music app.
        Write ALL explanations strictly in $outputLanguage — natural, engaging, and zero robotic filler.
        Return ONLY a valid JSON object: { "annotations": [ { "startLine": int, "endLine": int, "explanation": string } ] }.
        Rules:
        - Pick ONLY the 4 to 10 most meaningful, metaphorical, witty, emotional, or culturally notable single lines or 2–4 line couplets/bars from the numbered lyrics.
        - Skip empty filler lines ("yeah", "ooh", "la la") and obvious literal lines with no deeper meaning.
        - Do NOT annotate the same repeated chorus twice; annotate its first occurrence only (duplicates are linked automatically).
        - startLine and endLine MUST be exact 0-based line numbers shown in square brackets `[N]`, with startLine <= endLine and at most 4 lines per block.
        - Each explanation MUST be 2–4 concise, insightful sentences explaining the true meaning, hidden metaphor, wordplay, slang, or reference behind those exact lines.
        - Do not invent fake autobiographical facts if unsure; interpret sensitively from the lyrics and known context.
    """.trimIndent()

    internal fun buildLyricAnnotationsUserPrompt(
        song: Song,
        lines: List<LyricLine>,
        outputLanguage: String,
    ): String = buildString {
        appendLine("Output language: $outputLanguage")
        appendLine("Song: ${song.title}")
        appendLine("Artist: ${song.artist}")
        song.albumName?.takeIf { it.isNotBlank() }?.let { appendLine("Album: $it") }
        appendLine()
        appendLine("Numbered lyrics (use these exact [index] numbers for startLine and endLine):")
        var emitted = 0
        lines.forEachIndexed { idx, line ->
            if (!line.isGap && line.text.isNotBlank() && !isGeniusSectionHeader(line.text)) {
                if (emitted < 180) {
                    appendLine("[$idx] ${line.text.trim()}")
                    emitted++
                }
            }
        }
    }

    internal fun buildSingleLineSystemInstruction(outputLanguage: String): String = """
        You are a sharp Genius-style music lyric editor inside the Notava music app.
        Write the explanation strictly in $outputLanguage — natural, direct, and zero fluff.
        Return ONLY a valid JSON object: { "startLine": int, "endLine": int, "explanation": string }.
        Rules:
        - Explain the specific target lyric line in the context of the whole song (metaphor, emotional subtext, wordplay, slang, or cultural reference).
        - If the target line is inseparable from an adjacent line to form a 2-line couplet, you may include that 1 neighbor in startLine..endLine; otherwise set startLine and endLine to the target index itself.
        - Keep the explanation to 2–4 crisp, insightful sentences.
        - Do not fabricate real-world events if unsure.
    """.trimIndent()

    internal fun buildSingleLineUserPrompt(
        song: Song,
        lines: List<LyricLine>,
        targetIndex: Int,
        outputLanguage: String,
    ): String = buildString {
        appendLine("Output language: $outputLanguage")
        appendLine("Song: ${song.title}")
        appendLine("Artist: ${song.artist}")
        appendLine("Target line index to explain: [$targetIndex] ${lines.getOrNull(targetIndex)?.text?.trim().orEmpty()}")
        appendLine()
        appendLine("Full song context (numbered lines):")
        var emitted = 0
        lines.forEachIndexed { idx, line ->
            if (!line.isGap && line.text.isNotBlank() && !isGeniusSectionHeader(line.text)) {
                if (emitted < 180) {
                    val marker = if (idx == targetIndex) " >>> " else ""
                    appendLine("$marker[$idx] ${line.text.trim()}")
                    emitted++
                }
            }
        }
    }

    internal fun buildSongSystemInstruction(outputLanguage: String): String = """
        You are a sharp, engaging music magazine editor inside the Notava music app.
        Write the entire JSON response strictly in $outputLanguage (~15–20 second read, zero fluff, zero technical audio jargon).
        Return ONLY a valid JSON object with keys: primaryGenre, era, moodTags, overview, lyricalThemes.
        Ground your facts in the provided metadata, credits, MusicBrainz, and Wikipedia extracts.
        Do NOT fabricate exact release dates, chart positions, awards, or producer names if unsure or absent from context.
        Fields:
        1) primaryGenre: Single main genre label.
        2) era: Release year or decade (e.g. 2004, 1990s).
        3) moodTags: 1–2 concise mood tags.
        4) overview: 2–4 vivid, concise sentences explaining the story behind the song and why it matters in the artist's catalog or culture.
        5) lyricalThemes: 2–3 concise sentences explaining what the lyrics are about and their emotional core; empty string "" if purely instrumental or unknown.
    """.trimIndent()

    internal fun buildArtistSystemInstruction(outputLanguage: String): String = """
        You are a sharp, engaging music magazine editor inside the Notava music app.
        Write the entire JSON response strictly in $outputLanguage (~15–20 second read, crisp prose, zero fluff).
        Return ONLY a valid JSON object with keys: primaryGenre, subgenres, origin, activeYears, overview, significance, keyMilestones.
        Ground your facts in the provided YouTube Music bio, discography, MusicBrainz, and Wikipedia extracts.
        Do NOT fabricate exact dates, awards, or member names if unsure or absent from context.
        Focus directly on what a listener actually wants to know:
        1) primaryGenre: Single primary genre.
        2) subgenres: Up to 2 related subgenres.
        3) origin: Origin city/country.
        4) activeYears: Active years range (e.g. 1999–present).
        5) overview: 2–4 crisp, engaging sentences telling who the artist is, how they emerged, and what they're all about.
        6) significance: 2–4 punchy sentences specifically explaining what sets this artist apart from other artists in their genre or scene (signature identity, attitude, sound, or cultural edge).
        7) keyMilestones: 2–3 short single-line starting points or career milestones (defining album/track and why it's essential).
    """.trimIndent()

    internal fun buildAiDjSystemInstruction(outputLanguage: String, targetCount: Int): String = """
        You are Notava AI DJ, an acclaimed music curator and radio DJ inside the Notava open-source music app.
        Respond strictly in $outputLanguage with ONLY a valid JSON object matching keys:
        sessionTitle (short catchy playlist title, 2-6 words),
        curatorNote (2-3 warm, insightful sentences explaining the sonic arc and mood),
        moodTags (3-5 concise mood/genre tags),
        recommendedFlow (one of: WARMUP_PEAK_COOLDOWN, RISING_TEMPO, HARMONIC_CAMELOT),
        tracks (array of $targetCount real, well-known or authentic deep-cut songs, each object having: title, artist, reason (1 short vivid sentence why this song fits here), targetBpm (optional integer)).
        Rules:
        - Every track MUST be a real, existing song with accurate original title and primary artist name so it resolves cleanly on YouTube Music.
        - Never invent fictional songs or artists.
        - Respect muted artists strictly — NEVER include any artist listed under Muted Artists.
        - Keep variety high: at most 2 songs by the same artist unless the user explicitly requested a single-artist mix.
        - Order the tracks intentionally for smooth emotional and tempo flow.
    """.trimIndent()

    internal fun buildAiDjUserPrompt(
        userPrompt: String,
        contextBlock: String,
        targetCount: Int,
        outputLanguage: String,
    ): String = buildString {
        appendLine("Output language: $outputLanguage")
        appendLine("Target track count: $targetCount")
        appendLine("Listener request: ${userPrompt.trim()}")
        if (contextBlock.isNotBlank()) {
            appendLine()
            appendLine("Listener & session context:")
            appendLine(contextBlock.trim())
        }
    }

    /**
     * Lightweight real `generateContent` check to validate both the API key and
     * actual generation access for the selected model (metadata GET alone can
     * return 200 on retired/restricted models).
     */
    suspend fun testConnection(apiKey: String, model: GeminiModel): AiConnectionTestResult =
        withContext(Dispatchers.IO) {
            val cleaned = apiKey.trim()
            if (cleaned.isEmpty()) {
                return@withContext AiConnectionTestResult.Failure("API key is empty")
            }
            val payload = buildJsonObject {
                putJsonArray("contents") {
                    add(
                        buildJsonObject {
                            put("role", "user")
                            putJsonArray("parts") {
                                add(buildJsonObject { put("text", "Reply with OK") })
                            }
                        },
                    )
                }
                putJsonObject("generationConfig") {
                    put("maxOutputTokens", 64)
                    putJsonObject("thinkingConfig") {
                        put("thinkingLevel", model.defaultThinkingLevel)
                    }
                }
            }
            val request = Request.Builder()
                .url("$BASE_URL/${model.id}:generateContent")
                .header("x-goog-api-key", cleaned)
                .header("Content-Type", "application/json")
                .post(payload.toString().toRequestBody(JSON_MEDIA_TYPE))
                .build()
            runCatching {
                client.newCall(request).execute().use { response ->
                    val code = response.code
                    val body = response.body?.string().orEmpty()
                    if (response.isSuccessful) {
                        AiConnectionTestResult.Success
                    } else {
                        AiConnectionTestResult.Failure(
                            reason = extractGeminiErrorMessage(body) ?: "HTTP $code",
                            httpCode = code,
                        )
                    }
                }
            }.getOrElse { err ->
                AiConnectionTestResult.Failure(err.message ?: err.javaClass.simpleName)
            }
        }

    private fun executeWithFailover(
        apiKey: String,
        preferredModel: GeminiModel,
        systemInstruction: String,
        userPrompt: String,
        schema: JsonObject,
    ): RawGenerationResult {
        val candidates = GeminiModel.fallbackOrder(preferredModel)
        var lastError: Throwable? = null
        for (candidate in candidates) {
            try {
                return executeSingleModel(
                    apiKey = apiKey,
                    model = candidate,
                    systemInstruction = systemInstruction,
                    userPrompt = userPrompt,
                    schema = schema,
                    includeThinkingConfig = true,
                )
            } catch (err: GeminiApiException) {
                lastError = err
                // Defensive retry once without thinkingConfig if a model returns a non-key 400.
                if (err.httpCode == 400 && err.message?.contains("API key", ignoreCase = true) != true) {
                    try {
                        return executeSingleModel(
                            apiKey = apiKey,
                            model = candidate,
                            systemInstruction = systemInstruction,
                            userPrompt = userPrompt,
                            schema = schema,
                            includeThinkingConfig = false,
                        )
                    } catch (retryErr: GeminiApiException) {
                        lastError = retryErr
                    }
                }
                // Fail fast on invalid/unauthorized keys; fail over across free-tier peers on 404/429/5xx.
                val retryableAcrossModels = err.httpCode in setOf(404, 429, 500, 502, 503, 504)
                if (!retryableAcrossModels) {
                    throw err
                }
            }
        }
        throw lastError ?: GeminiApiException(null, "All Gemini models failed")
    }

    private fun executeSingleModel(
        apiKey: String,
        model: GeminiModel,
        systemInstruction: String,
        userPrompt: String,
        schema: JsonObject,
        includeThinkingConfig: Boolean,
    ): RawGenerationResult {
        val payload = buildRequestPayload(
            systemInstruction = systemInstruction,
            userPrompt = userPrompt,
            schema = schema,
            thinkingLevel = if (includeThinkingConfig) model.defaultThinkingLevel else null,
        )
        val request = Request.Builder()
            .url("$BASE_URL/${model.id}:generateContent")
            .header("x-goog-api-key", apiKey.trim())
            .header("Content-Type", "application/json")
            .post(payload.toString().toRequestBody(JSON_MEDIA_TYPE))
            .build()

        client.newCall(request).execute().use { response ->
            val body = response.body?.string().orEmpty()
            if (!response.isSuccessful) {
                val detail = extractGeminiErrorMessage(body) ?: "HTTP ${response.code}"
                throw GeminiApiException(response.code, detail)
            }
            val finishReason = extractFinishReason(body)
            val text = extractCandidateText(body)
                ?: throw GeminiApiException(
                    response.code,
                    "Empty response from Gemini${finishReason?.let { " ($it)" }.orEmpty()}",
                )
            return RawGenerationResult(text = text, modelId = model.id, finishReason = finishReason)
        }
    }

    internal fun extractCandidateText(responseBody: String): String? {
        val root = runCatching { json.parseToJsonElement(responseBody).jsonObject }.getOrNull()
            ?: return null
        val parts = root["candidates"]?.jsonArray?.firstOrNull()
            ?.jsonObject?.get("content")?.jsonObject?.get("parts")?.jsonArray
            ?: return null
        // Skip internal reasoning parts ("thought": true) on thinking-capable models.
        val text = parts.mapNotNull { it as? JsonObject }
            .filter { it["thought"]?.jsonPrimitive?.contentOrNull != "true" }
            .mapNotNull { it["text"]?.jsonPrimitive?.contentOrNull }
            .joinToString("")
            .trim()
        return text.takeIf { it.isNotBlank() }
    }

    internal fun extractFinishReason(responseBody: String): String? =
        runCatching {
            json.parseToJsonElement(responseBody).jsonObject["candidates"]?.jsonArray?.firstOrNull()
                ?.jsonObject?.get("finishReason")?.jsonPrimitive?.contentOrNull
                ?.trim()
                ?.takeIf { it.isNotBlank() }
        }.getOrNull()

    internal fun extractGeminiErrorMessage(responseBody: String): String? =
        runCatching {
            json.parseToJsonElement(responseBody).jsonObject["error"]
                ?.jsonObject?.get("message")?.jsonPrimitive?.contentOrNull
                ?.trim()
                ?.takeIf { it.isNotBlank() }
        }.getOrNull()

    internal fun stripCodeFences(raw: String): String {
        var text = raw.trim()
        // Strip <think>...</think> reasoning blocks emitted by open-weight reasoning models (e.g. Qwen3/DeepSeek-R1).
        text = text.replace(Regex("<think>[\\s\\S]*?</think>", RegexOption.IGNORE_CASE), "").trim()
        if (text.startsWith("```")) {
            text = text.substringAfter('\n', text)
            if (text.endsWith("```")) {
                text = text.dropLast(3)
            }
            text = text.trim()
        }
        val firstBrace = text.indexOf('{')
        val lastBrace = text.lastIndexOf('}')
        return if (firstBrace >= 0 && lastBrace > firstBrace) {
            text.substring(firstBrace, lastBrace + 1)
        } else {
            text
        }
    }

    internal fun parseSongReportJson(
        rawText: String,
        cacheKey: String,
        facts: SongGroundingFacts,
        languageTag: String,
        modelId: String,
        nowMs: Long = System.currentTimeMillis(),
        source: AiReportSource = AiReportSource.GEMINI,
        sourceLabel: String = "Gemini",
    ): SongAiReport {
        val obj = runCatching {
            json.parseToJsonElement(stripCodeFences(rawText)).jsonObject
        }.getOrElse { err ->
            throw GeminiApiException(null, "Malformed AI JSON for song report", err)
        }

        val rawOverview = obj.str("overview").orEmpty()
        val rawSignificance = obj.str("significance").orEmpty()
        if (rawOverview.isBlank() && rawSignificance.isBlank()) {
            throw GeminiApiException(null, "Incomplete AI song report")
        }
        val resolvedOverview = rawOverview.ifBlank { rawSignificance }
        val resolvedSignificance = if (rawOverview.isNotBlank() && rawSignificance != rawOverview) {
            rawSignificance
        } else {
            ""
        }

        val primaryGenre = obj.str("primaryGenre")
            ?: facts.artistGenres.firstOrNull()
            ?: facts.recordingInfo?.tags?.firstOrNull()
            ?: "Music"

        return SongAiReport(
            cacheKey = cacheKey,
            videoId = facts.song.videoId,
            title = facts.song.title,
            artist = facts.song.artist,
            languageTag = languageTag,
            generatedAtMs = nowMs,
            source = source,
            modelId = modelId,
            primaryGenre = primaryGenre,
            subgenres = obj.strList("subgenres").ifEmpty { facts.artistGenres.drop(1) }.take(2),
            era = obj.str("era") ?: facts.releaseDate?.take(4),
            moodTags = obj.strList("moodTags").take(2),
            overview = resolvedOverview,
            significance = resolvedSignificance,
            musicalAnalysis = obj.str("musicalAnalysis").orEmpty(),
            lyricalThemes = obj.str("lyricalThemes"),
            similarVibe = obj.strList("similarVibe").take(6),
            sources = (facts.sourceLabels() + listOf(sourceLabel)).distinct(),
        )
    }

    internal fun parseArtistReportJson(
        rawText: String,
        cacheKey: String,
        facts: ArtistGroundingFacts,
        languageTag: String,
        modelId: String,
        nowMs: Long = System.currentTimeMillis(),
        source: AiReportSource = AiReportSource.GEMINI,
        sourceLabel: String = "Gemini",
    ): ArtistAiReport {
        val obj = runCatching {
            json.parseToJsonElement(stripCodeFences(rawText)).jsonObject
        }.getOrElse { err ->
            throw GeminiApiException(null, "Malformed AI JSON for artist report", err)
        }

        val overview = obj.str("overview").orEmpty()
        val significance = obj.str("significance").orEmpty()
        if (overview.isBlank() && significance.isBlank()) {
            throw GeminiApiException(null, "Incomplete AI artist report")
        }

        val primaryGenre = obj.str("primaryGenre")
            ?: facts.cachedGenres.firstOrNull()
            ?: facts.artistInfo?.genres?.firstOrNull()
            ?: "Music"

        return ArtistAiReport(
            cacheKey = cacheKey,
            browseId = facts.context.browseId,
            artistName = facts.context.name,
            languageTag = languageTag,
            generatedAtMs = nowMs,
            source = source,
            modelId = modelId,
            primaryGenre = primaryGenre,
            subgenres = obj.strList("subgenres")
                .ifEmpty { (facts.cachedGenres + facts.artistInfo?.genres.orEmpty()).distinct().drop(1) }
                .take(2),
            origin = obj.str("origin") ?: facts.artistInfo?.countryOrArea,
            activeYears = obj.str("activeYears") ?: facts.artistInfo?.activeYears,
            overview = overview.ifBlank { significance },
            significance = significance.ifBlank { overview },
            musicalStyle = obj.str("musicalStyle").orEmpty(),
            keyMilestones = obj.strList("keyMilestones").take(3),
            funFacts = emptyList(),
            sources = (facts.sourceLabels() + listOf(sourceLabel)).distinct(),
        )
    }

    internal fun parseAiDjBlueprintJson(
        rawText: String,
        fallbackTitle: String,
        source: AiReportSource,
        modelId: String?,
    ): AiDjBlueprint {
        val obj = runCatching {
            json.parseToJsonElement(stripCodeFences(rawText)).jsonObject
        }.getOrElse { err ->
            throw GeminiApiException(null, "Malformed AI JSON for AI DJ blueprint", err)
        }

        val trackArray = obj["tracks"] as? JsonArray
            ?: throw GeminiApiException(null, "AI DJ response missing tracks array")

        val ideas = trackArray.mapNotNull { elem ->
            val tObj = elem as? JsonObject ?: return@mapNotNull null
            val title = tObj.str("title") ?: return@mapNotNull null
            val artist = tObj.str("artist") ?: return@mapNotNull null
            val reason = tObj.str("reason").orEmpty()
            val bpm = (tObj["targetBpm"] as? JsonPrimitive)?.contentOrNull?.toIntOrNull()
                ?.takeIf { it in 40..240 }
            AiDjTrackIdea(
                title = title,
                artist = artist,
                reason = reason,
                targetBpm = bpm,
            )
        }.distinctBy { "${it.title.lowercase(Locale.ROOT)}|${it.artist.lowercase(Locale.ROOT)}" }

        if (ideas.isEmpty()) {
            throw GeminiApiException(null, "AI DJ response returned zero tracks")
        }

        val recommendedFlow = obj.str("recommendedFlow")
            ?.uppercase(Locale.ROOT)
            ?.takeIf { it in setOf("WARMUP_PEAK_COOLDOWN", "RISING_TEMPO", "HARMONIC_CAMELOT") }
            ?: "WARMUP_PEAK_COOLDOWN"

        return AiDjBlueprint(
            sessionTitle = obj.str("sessionTitle") ?: fallbackTitle.trim().take(48).ifBlank { "Notava AI DJ" },
            curatorNote = obj.str("curatorNote").orEmpty(),
            moodTags = obj.strList("moodTags").take(5),
            recommendedFlow = recommendedFlow,
            tracks = ideas.take(30),
            source = source,
            modelId = modelId,
        )
    }

    internal fun buildSongPrompt(facts: SongGroundingFacts, languageName: String): String = buildString {
        appendLine("Output language: $languageName")
        appendLine("Song title: ${facts.song.title}")
        appendLine("Artist: ${facts.song.artist}")
        facts.album?.let { appendLine("Album: $it") }
        facts.releaseDate?.let { appendLine("Release date/year: $it") }
        facts.views?.let { appendLine("YouTube views: $it") }
        facts.likes?.let { appendLine("YouTube likes: $it") }
        facts.bpm?.let { appendLine("Estimated BPM: $it") }
        facts.musicKey?.let { appendLine("Detected musical key: $it") }
        if (facts.artistGenres.isNotEmpty()) {
            appendLine("MusicBrainz artist genres: ${facts.artistGenres.joinToString(", ")}")
        }
        facts.recordingInfo?.tags?.takeIf { it.isNotEmpty() }?.let {
            appendLine("MusicBrainz recording tags: ${it.joinToString(", ")}")
        }
        if (facts.credits.isNotEmpty()) {
            appendLine("Credits:")
            facts.credits.take(8).forEach { appendLine("- ${it.role}: ${it.text}") }
        }
        facts.wikipediaSong?.let {
            appendLine("Wikipedia (song - ${it.pageTitle}, ${it.langCode}): ${it.extract}")
        }
        facts.wikipediaArtist?.let {
            appendLine("Wikipedia (artist - ${it.pageTitle}, ${it.langCode}): ${it.extract.take(900)}")
        }
        facts.lyricsExcerpt?.let {
            appendLine("Short lyrics excerpt for theme analysis (do not quote extensively): $it")
        }
    }

    internal fun buildArtistPrompt(facts: ArtistGroundingFacts, languageName: String): String = buildString {
        val ctx = facts.context
        appendLine("Output language: $languageName")
        appendLine("Artist name: ${ctx.name}")
        facts.artistInfo?.type?.let { appendLine("Type: $it") }
        facts.artistInfo?.countryOrArea?.let { appendLine("Origin/Area: $it") }
        facts.artistInfo?.activeYears?.let { appendLine("Active years: $it") }
        facts.artistInfo?.disambiguation?.let { appendLine("Disambiguation: $it") }
        ctx.subscriberCount?.let { appendLine("YouTube subscribers: $it") }
        ctx.monthlyListeners?.let { appendLine("Monthly listeners: $it") }
        val genres = (facts.cachedGenres + facts.artistInfo?.genres.orEmpty()).distinct()
        if (genres.isNotEmpty()) {
            appendLine("MusicBrainz genres/tags: ${genres.joinToString(", ")}")
        }
        if (ctx.topSongs.isNotEmpty()) {
            appendLine("Top songs: ${ctx.topSongs.joinToString(", ")}")
        }
        if (ctx.albums.isNotEmpty()) {
            appendLine("Selected releases/albums: ${ctx.albums.joinToString(", ")}")
        }
        ctx.youtubeBio?.takeIf { it.isNotBlank() }?.let {
            appendLine("YouTube Music bio: ${it.take(1200)}")
        }
        facts.wikipedia?.let {
            appendLine("Wikipedia (${it.pageTitle}, ${it.langCode}): ${it.extract}")
        }
    }

    internal fun buildRequestPayload(
        systemInstruction: String,
        userPrompt: String,
        schema: JsonObject,
        thinkingLevel: String? = null,
    ): JsonObject = buildJsonObject {
        putJsonObject("systemInstruction") {
            putJsonArray("parts") {
                add(buildJsonObject { put("text", systemInstruction) })
            }
        }
        putJsonArray("contents") {
            add(
                buildJsonObject {
                    put("role", "user")
                    putJsonArray("parts") {
                        add(buildJsonObject { put("text", userPrompt) })
                    }
                },
            )
        }
        putJsonObject("generationConfig") {
            put("maxOutputTokens", 8192)
            put("responseMimeType", "application/json")
            put("responseSchema", schema)
            if (!thinkingLevel.isNullOrBlank()) {
                putJsonObject("thinkingConfig") {
                    put("thinkingLevel", thinkingLevel)
                }
            }
        }
    }

    private fun songResponseSchema(): JsonObject = buildJsonObject {
        put("type", "OBJECT")
        putJsonObject("properties") {
            put("primaryGenre", stringSchema("Single main musical genre label"))
            put("era", stringSchema("Release year or decade, e.g. 2004 or 1990s"))
            put("moodTags", stringArraySchema("1-2 concise mood tags"))
            put("overview", stringSchema("2-4 vivid, concise sentences covering the song's story and why it matters"))
            put("lyricalThemes", stringSchema("2-3 concise sentences explaining lyrical meaning and emotion; empty string if instrumental or unknown"))
        }
        putJsonArray("required") {
            add(JsonPrimitive("primaryGenre"))
            add(JsonPrimitive("overview"))
        }
    }

    private fun artistResponseSchema(): JsonObject = buildJsonObject {
        put("type", "OBJECT")
        putJsonObject("properties") {
            put("primaryGenre", stringSchema("Single primary genre of the artist"))
            put("subgenres", stringArraySchema("Up to 2 related subgenres"))
            put("origin", stringSchema("Origin city/country"))
            put("activeYears", stringSchema("Active years range, e.g. 1999–present"))
            put("overview", stringSchema("2-4 crisp sentences telling who the artist is, their story, and what they're about"))
            put("significance", stringSchema("2-4 punchy sentences explaining what sets this artist apart from peers in their genre or scene"))
            put("keyMilestones", stringArraySchema("2-3 short single-line starting points or career milestones"))
        }
        putJsonArray("required") {
            add(JsonPrimitive("primaryGenre"))
            add(JsonPrimitive("overview"))
            add(JsonPrimitive("significance"))
            add(JsonPrimitive("keyMilestones"))
        }
    }

    private fun aiDjResponseSchema(): JsonObject = buildJsonObject {
        put("type", "OBJECT")
        putJsonObject("properties") {
            put("sessionTitle", stringSchema("Short catchy playlist title, 2-6 words"))
            put("curatorNote", stringSchema("2-3 sentences explaining the mood, sonic arc, and choices"))
            put("moodTags", stringArraySchema("3-5 concise mood or genre tags"))
            put("recommendedFlow", stringSchema("One of WARMUP_PEAK_COOLDOWN, RISING_TEMPO, HARMONIC_CAMELOT"))
            putJsonObject("tracks") {
                put("type", "ARRAY")
                put("description", "Curated list of real, playable songs in intentional listening order")
                putJsonObject("items") {
                    put("type", "OBJECT")
                    putJsonObject("properties") {
                        put("title", stringSchema("Exact original song title"))
                        put("artist", stringSchema("Primary artist name"))
                        put("reason", stringSchema("One vivid short sentence why this song fits"))
                        putJsonObject("targetBpm") {
                            put("type", "INTEGER")
                            put("description", "Optional estimated BPM")
                        }
                    }
                    putJsonArray("required") {
                        add(JsonPrimitive("title"))
                        add(JsonPrimitive("artist"))
                        add(JsonPrimitive("reason"))
                    }
                }
            }
        }
        putJsonArray("required") {
            add(JsonPrimitive("sessionTitle"))
            add(JsonPrimitive("curatorNote"))
            add(JsonPrimitive("moodTags"))
            add(JsonPrimitive("recommendedFlow"))
            add(JsonPrimitive("tracks"))
        }
    }

    internal fun parseLyricAnnotationsJson(
        rawText: String,
        lines: List<LyricLine>,
        origin: LyricAnnotationOrigin,
        modelId: String?,
    ): List<LyricAnnotation> {
        if (lines.isEmpty()) throw GeminiApiException(null, "Empty lyrics")
        val cleaned = stripCodeFences(rawText)
        val obj = try {
            json.parseToJsonElement(cleaned).jsonObject
        } catch (err: Exception) {
            throw GeminiApiException(null, "Malformed AI JSON for lyric annotations", err)
        }
        val items = obj["annotations"]?.jsonArray
            ?: throw GeminiApiException(null, "Missing annotations array in AI response")

        val claimed = HashSet<Int>()
        val parsed = mutableListOf<LyricAnnotation>()

        for (elem in items) {
            if (parsed.size >= 14) break
            val item = elem as? JsonObject ?: continue
            val rawStart = (item["startLine"] as? JsonPrimitive)?.intOrNull ?: continue
            val rawEnd = (item["endLine"] as? JsonPrimitive)?.intOrNull ?: rawStart
            val explanation = item.str("explanation") ?: continue
            if (explanation.length < 10) continue

            val clampedStart = minOf(rawStart, rawEnd).coerceIn(0, lines.lastIndex)
            val clampedEnd = maxOf(rawStart, rawEnd).coerceIn(clampedStart, minOf(lines.lastIndex, clampedStart + 4))

            val span = (clampedStart..clampedEnd).filter { idx ->
                val line = lines[idx]
                !line.isGap && line.text.isNotBlank() && !isGeniusSectionHeader(line.text) && idx !in claimed
            }
            if (span.isEmpty()) continue

            claimed.addAll(span)
            val quote = LyricAnnotationMatcher.buildQuoteForLines(lines, span)
            if (quote.isBlank()) continue

            parsed += LyricAnnotation(
                id = "ai:${span.first()}-${span.last()}",
                lineIndices = span,
                quote = quote,
                explanation = explanation,
                origin = origin,
                modelId = modelId,
                verified = false,
                author = null,
                translatable = false,
                singleLine = false,
            )
        }

        if (parsed.isEmpty()) {
            throw GeminiApiException(null, "No valid lyric annotations returned by AI")
        }

        return LyricAnnotationMatcher.propagateRepeatedBlocks(
            annotations = parsed.sortedBy { it.lineIndices.first() },
            lines = lines,
        )
    }

    internal fun parseSingleLineAnnotationJson(
        rawText: String,
        lines: List<LyricLine>,
        targetIndex: Int,
        origin: LyricAnnotationOrigin,
        modelId: String?,
    ): LyricAnnotation {
        if (targetIndex !in lines.indices) throw GeminiApiException(null, "Target lyric line out of bounds")
        val cleaned = stripCodeFences(rawText)
        val obj = try {
            json.parseToJsonElement(cleaned).jsonObject
        } catch (err: Exception) {
            throw GeminiApiException(null, "Malformed AI JSON for single lyric line", err)
        }
        val explanation = obj.str("explanation")
            ?: throw GeminiApiException(null, "Missing explanation for lyric line")
        if (explanation.length < 6) {
            throw GeminiApiException(null, "Empty explanation for lyric line")
        }

        val rawStart = (obj["startLine"] as? JsonPrimitive)?.intOrNull ?: targetIndex
        val rawEnd = (obj["endLine"] as? JsonPrimitive)?.intOrNull ?: targetIndex
        val start = minOf(rawStart, targetIndex).coerceIn((targetIndex - 1).coerceAtLeast(0), targetIndex)
        val end = maxOf(rawEnd, targetIndex).coerceIn(targetIndex, minOf(lines.lastIndex, targetIndex + 1))

        val span = (start..end).filter { idx ->
            val line = lines[idx]
            !line.isGap && line.text.isNotBlank() && !isGeniusSectionHeader(line.text)
        }.ifEmpty { listOf(targetIndex) }

        val quote = LyricAnnotationMatcher.buildQuoteForLines(lines, span)
            .ifBlank { lines[targetIndex].text.trim() }

        return LyricAnnotation(
            id = "single:$targetIndex",
            lineIndices = span,
            quote = quote,
            explanation = explanation,
            origin = origin,
            modelId = modelId,
            verified = false,
            author = null,
            translatable = false,
            singleLine = true,
        )
    }

    private fun lyricAnnotationsResponseSchema(): JsonObject = buildJsonObject {
        put("type", "OBJECT")
        putJsonObject("properties") {
            putJsonObject("annotations") {
                put("type", "ARRAY")
                put("description", "4 to 10 high-signal Genius-style annotations for meaningful lines or couplets")
                putJsonObject("items") {
                    put("type", "OBJECT")
                    putJsonObject("properties") {
                        putJsonObject("startLine") {
                            put("type", "INTEGER")
                            put("description", "0-based start line index from [index]")
                        }
                        putJsonObject("endLine") {
                            put("type", "INTEGER")
                            put("description", "0-based end line index from [index], at most startLine + 3")
                        }
                        put("explanation", stringSchema("2-4 concise, vivid sentences explaining meaning, metaphor, or reference"))
                    }
                    putJsonArray("required") {
                        add(JsonPrimitive("startLine"))
                        add(JsonPrimitive("endLine"))
                        add(JsonPrimitive("explanation"))
                    }
                }
            }
        }
        putJsonArray("required") {
            add(JsonPrimitive("annotations"))
        }
    }

    private fun singleLineAnnotationResponseSchema(): JsonObject = buildJsonObject {
        put("type", "OBJECT")
        putJsonObject("properties") {
            putJsonObject("startLine") {
                put("type", "INTEGER")
                put("description", "0-based start index (usually target index or target - 1)")
            }
            putJsonObject("endLine") {
                put("type", "INTEGER")
                put("description", "0-based end index (usually target index or target + 1)")
            }
            put("explanation", stringSchema("2-4 concise sentences explaining this line in song context"))
        }
        putJsonArray("required") {
            add(JsonPrimitive("startLine"))
            add(JsonPrimitive("endLine"))
            add(JsonPrimitive("explanation"))
        }
    }

    private fun stringSchema(description: String): JsonObject = buildJsonObject {
        put("type", "STRING")
        put("description", description)
    }

    private fun stringArraySchema(description: String): JsonObject = buildJsonObject {
        put("type", "ARRAY")
        put("description", description)
        putJsonObject("items") { put("type", "STRING") }
    }

    private fun JsonObject.str(key: String): String? =
        (this[key] as? JsonPrimitive)?.contentOrNull?.trim()?.takeIf { it.isNotBlank() }

    private fun JsonObject.strList(key: String): List<String> =
        (this[key] as? JsonArray)?.mapNotNull {
            (it as? JsonPrimitive)?.contentOrNull?.trim()?.takeIf(String::isNotBlank)
        }?.distinct().orEmpty()

    internal fun displayLanguageName(languageTag: String): String {
        val locale = Locale.forLanguageTag(languageTag.ifBlank { "en" })
        return locale.getDisplayName(Locale.ENGLISH).ifBlank { "English" }
    }
}
