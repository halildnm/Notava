package com.music.bitchord.data.ai

import com.music.bitchord.data.Http
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.json.putJsonObject
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.net.InetAddress
import java.util.Locale
import java.util.concurrent.TimeUnit

/**
 * Pure-OkHttp OpenAI-compatible Chat Completions client supporting open-source
 * self-hosted servers (Ollama, LM Studio, llama.cpp, vLLM) as well as cloud
 * relays (OpenRouter, Groq, Mistral, OpenAI) with zero proprietary SDKs.
 *
 * Transport security:
 * - Public endpoints MUST use `https://`.
 * - Plain `http://` is strictly restricted to localhost and private RFC1918/LAN
 *   addresses (`.local`, `.lan`, `.home`, `10.*`, `192.168.*`, `172.16-31.*`,
 *   `127.0.0.1`, `::1`, `localhost`) so users can talk to a local Ollama node.
 */
object OpenAiCompatibleAiClient {
    private val JSON_MEDIA_TYPE = "application/json; charset=utf-8".toMediaType()
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    private val client by lazy {
        Http.transportClient.newBuilder()
            .callTimeout(60, TimeUnit.SECONDS)
            .connectTimeout(12, TimeUnit.SECONDS)
            .readTimeout(60, TimeUnit.SECONDS)
            .build()
    }

    fun normalizeBaseUrl(raw: String): String {
        var cleaned = raw.trim().trimEnd('/')
        if (cleaned.endsWith("/chat/completions", ignoreCase = true)) {
            cleaned = cleaned.dropLast("/chat/completions".length).trimEnd('/')
        }
        return cleaned
    }

    /**
     * Validates [raw] as a safe OpenAI-compatible base URL.
     * Returns `null` when valid, or a short reason string when invalid.
     */
    fun validateEndpointUrl(raw: String): String? {
        val normalized = normalizeBaseUrl(raw)
        if (normalized.isBlank()) return "Base URL is empty"
        val parsed = normalized.toHttpUrlOrNull() ?: return "Invalid URL format"
        if (parsed.scheme.equals("https", ignoreCase = true)) return null
        if (parsed.scheme.equals("http", ignoreCase = true) && isLocalOrPrivateHost(parsed.host)) {
            return null
        }
        return "HTTPS is required for non-local endpoints"
    }

    internal fun isLocalOrPrivateHost(host: String): Boolean {
        val lower = host.trim().lowercase(Locale.ROOT).trim('[', ']')
        if (lower == "localhost" || lower == "127.0.0.1" || lower == "::1" || lower == "10.0.2.2") {
            return true
        }
        if (lower.endsWith(".local") || lower.endsWith(".lan") || lower.endsWith(".home")) {
            return true
        }
        val ipv4 = Regex("^(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})$").matchEntire(lower)
        if (ipv4 != null) {
            val a = ipv4.groupValues[1].toIntOrNull() ?: return false
            val b = ipv4.groupValues[2].toIntOrNull() ?: return false
            val c = ipv4.groupValues[3].toIntOrNull() ?: return false
            val d = ipv4.groupValues[4].toIntOrNull() ?: return false
            if (a !in 0..255 || b !in 0..255 || c !in 0..255 || d !in 0..255) return false
            return a == 10 ||
                a == 127 ||
                (a == 192 && b == 168) ||
                (a == 172 && b in 16..31) ||
                (a == 100 && b in 64..127) // Tailscale / CGNAT private meshes
        }
        return runCatching {
            val addr = InetAddress.getByName(lower)
            addr.isLoopbackAddress || addr.isSiteLocalAddress
        }.getOrDefault(false)
    }

    internal fun chatCompletionUrl(baseUrl: String): String =
        "${normalizeBaseUrl(baseUrl)}/chat/completions"

    internal fun providerBadgeName(baseUrl: String): String {
        val host = normalizeBaseUrl(baseUrl).toHttpUrlOrNull()?.host?.lowercase(Locale.ROOT).orEmpty()
        return when {
            host.contains("openrouter") -> "OpenRouter"
            host.contains("groq") -> "Groq"
            host.contains("mistral") -> "Mistral"
            host.contains("openai.com") -> "OpenAI"
            isLocalOrPrivateHost(host) -> "Local AI"
            host.isNotBlank() -> host
            else -> "OpenAI-Compatible"
        }
    }

    suspend fun generateSongReport(
        baseUrl: String,
        apiKey: String,
        model: String,
        cacheKey: String,
        facts: SongGroundingFacts,
        languageTag: String,
    ): SongAiReport = withContext(Dispatchers.IO) {
        val outputLanguage = GeminiAiClient.displayLanguageName(languageTag)
        val systemPrompt = GeminiAiClient.buildSongSystemInstruction(outputLanguage)
        val userPrompt = GeminiAiClient.buildSongPrompt(facts, outputLanguage)
        val raw = executeChatCompletion(
            baseUrl = baseUrl,
            apiKey = apiKey,
            model = model,
            systemPrompt = systemPrompt,
            userPrompt = userPrompt,
            expectJson = true,
        )
        GeminiAiClient.parseSongReportJson(
            rawText = raw,
            cacheKey = cacheKey,
            facts = facts,
            languageTag = languageTag,
            modelId = model.trim(),
            source = AiReportSource.OPENAI_COMPATIBLE,
            sourceLabel = providerBadgeName(baseUrl),
        )
    }

    suspend fun generateArtistReport(
        baseUrl: String,
        apiKey: String,
        model: String,
        cacheKey: String,
        facts: ArtistGroundingFacts,
        languageTag: String,
    ): ArtistAiReport = withContext(Dispatchers.IO) {
        val outputLanguage = GeminiAiClient.displayLanguageName(languageTag)
        val systemPrompt = GeminiAiClient.buildArtistSystemInstruction(outputLanguage)
        val userPrompt = GeminiAiClient.buildArtistPrompt(facts, outputLanguage)
        val raw = executeChatCompletion(
            baseUrl = baseUrl,
            apiKey = apiKey,
            model = model,
            systemPrompt = systemPrompt,
            userPrompt = userPrompt,
            expectJson = true,
        )
        GeminiAiClient.parseArtistReportJson(
            rawText = raw,
            cacheKey = cacheKey,
            facts = facts,
            languageTag = languageTag,
            modelId = model.trim(),
            source = AiReportSource.OPENAI_COMPATIBLE,
            sourceLabel = providerBadgeName(baseUrl),
        )
    }

    suspend fun generateAiDjBlueprint(
        baseUrl: String,
        apiKey: String,
        model: String,
        userPrompt: String,
        contextBlock: String,
        targetCount: Int,
        languageTag: String,
    ): AiDjBlueprint = withContext(Dispatchers.IO) {
        val outputLanguage = GeminiAiClient.displayLanguageName(languageTag)
        val systemPrompt = GeminiAiClient.buildAiDjSystemInstruction(outputLanguage, targetCount)
        val prompt = GeminiAiClient.buildAiDjUserPrompt(
            userPrompt = userPrompt,
            contextBlock = contextBlock,
            targetCount = targetCount,
            outputLanguage = outputLanguage,
        )
        val raw = executeChatCompletion(
            baseUrl = baseUrl,
            apiKey = apiKey,
            model = model,
            systemPrompt = systemPrompt,
            userPrompt = prompt,
            expectJson = true,
        )
        GeminiAiClient.parseAiDjBlueprintJson(
            rawText = raw,
            fallbackTitle = userPrompt,
            source = AiReportSource.OPENAI_COMPATIBLE,
            modelId = model.trim(),
        )
    }

    suspend fun generateLyricAnnotations(
        baseUrl: String,
        apiKey: String,
        model: String,
        song: Song,
        lines: List<LyricLine>,
        languageTag: String,
    ): List<LyricAnnotation> = withContext(Dispatchers.IO) {
        val outputLanguage = GeminiAiClient.displayLanguageName(languageTag)
        val systemPrompt = GeminiAiClient.buildLyricAnnotationsSystemInstruction(outputLanguage)
        val userPrompt = GeminiAiClient.buildLyricAnnotationsUserPrompt(song, lines, outputLanguage)
        val raw = executeChatCompletion(
            baseUrl = baseUrl,
            apiKey = apiKey,
            model = model,
            systemPrompt = systemPrompt,
            userPrompt = userPrompt,
            expectJson = true,
        )
        GeminiAiClient.parseLyricAnnotationsJson(
            rawText = raw,
            lines = lines,
            origin = LyricAnnotationOrigin.OPENAI_COMPATIBLE,
            modelId = model.trim(),
        )
    }

    suspend fun explainSingleLyricLine(
        baseUrl: String,
        apiKey: String,
        model: String,
        song: Song,
        lines: List<LyricLine>,
        targetIndex: Int,
        languageTag: String,
    ): LyricAnnotation = withContext(Dispatchers.IO) {
        val outputLanguage = GeminiAiClient.displayLanguageName(languageTag)
        val systemPrompt = GeminiAiClient.buildSingleLineSystemInstruction(outputLanguage)
        val userPrompt = GeminiAiClient.buildSingleLineUserPrompt(song, lines, targetIndex, outputLanguage)
        val raw = executeChatCompletion(
            baseUrl = baseUrl,
            apiKey = apiKey,
            model = model,
            systemPrompt = systemPrompt,
            userPrompt = userPrompt,
            expectJson = true,
            maxTokens = 1024,
        )
        GeminiAiClient.parseSingleLineAnnotationJson(
            rawText = raw,
            lines = lines,
            targetIndex = targetIndex,
            origin = LyricAnnotationOrigin.OPENAI_COMPATIBLE,
            modelId = model.trim(),
        )
    }

    suspend fun testConnection(
        baseUrl: String,
        apiKey: String,
        model: String,
    ): AiConnectionTestResult = withContext(Dispatchers.IO) {
        val urlError = validateEndpointUrl(baseUrl)
        if (urlError != null) return@withContext AiConnectionTestResult.Failure(urlError)
        val cleanModel = model.trim()
        if (cleanModel.isEmpty()) return@withContext AiConnectionTestResult.Failure("Model name is empty")

        runCatching {
            executeChatCompletion(
                baseUrl = baseUrl,
                apiKey = apiKey,
                model = cleanModel,
                systemPrompt = "Reply with OK.",
                userPrompt = "Ping",
                expectJson = false,
                maxTokens = 32,
            )
            AiConnectionTestResult.Success
        }.getOrElse { err ->
            val apiErr = err as? GeminiApiException
            AiConnectionTestResult.Failure(
                reason = apiErr?.message ?: err.message ?: err.javaClass.simpleName,
                httpCode = apiErr?.httpCode,
            )
        }
    }

    private fun executeChatCompletion(
        baseUrl: String,
        apiKey: String,
        model: String,
        systemPrompt: String,
        userPrompt: String,
        expectJson: Boolean,
        maxTokens: Int = 4096,
    ): String {
        val urlError = validateEndpointUrl(baseUrl)
        if (urlError != null) throw GeminiApiException(null, urlError)
        val cleanModel = model.trim()
        if (cleanModel.isEmpty()) throw GeminiApiException(null, "Model name is empty")

        return try {
            performRequest(
                url = chatCompletionUrl(baseUrl),
                apiKey = apiKey,
                model = cleanModel,
                systemPrompt = systemPrompt,
                userPrompt = userPrompt,
                includeResponseFormat = expectJson,
                maxTokens = maxTokens,
            )
        } catch (err: GeminiApiException) {
            // Some self-hosted models reject `response_format: json_object` with 400/422.
            if (expectJson && err.httpCode in setOf(400, 422)) {
                performRequest(
                    url = chatCompletionUrl(baseUrl),
                    apiKey = apiKey,
                    model = cleanModel,
                    systemPrompt = systemPrompt,
                    userPrompt = userPrompt,
                    includeResponseFormat = false,
                    maxTokens = maxTokens,
                )
            } else {
                throw err
            }
        }
    }

    private fun performRequest(
        url: String,
        apiKey: String,
        model: String,
        systemPrompt: String,
        userPrompt: String,
        includeResponseFormat: Boolean,
        maxTokens: Int,
    ): String {
        val payload = buildJsonObject {
            put("model", model)
            put("temperature", 0.65)
            put("max_tokens", maxTokens)
            if (includeResponseFormat) {
                putJsonObject("response_format") {
                    put("type", "json_object")
                }
            }
            putJsonArray("messages") {
                add(buildJsonObject {
                    put("role", "system")
                    put("content", systemPrompt)
                })
                add(buildJsonObject {
                    put("role", "user")
                    put("content", userPrompt)
                })
            }
        }

        val reqBuilder = Request.Builder()
            .url(url)
            .header("Content-Type", "application/json")
            .header("HTTP-Referer", "https://github.com/halildnm/Notava")
            .header("X-Title", "Notava")
            .post(payload.toString().toRequestBody(JSON_MEDIA_TYPE))

        val trimmedKey = apiKey.trim()
        if (trimmedKey.isNotEmpty()) {
            reqBuilder.header("Authorization", "Bearer $trimmedKey")
        }

        client.newCall(reqBuilder.build()).execute().use { response ->
            val body = response.body?.string().orEmpty()
            if (!response.isSuccessful) {
                val detail = extractErrorMessage(body) ?: "HTTP ${response.code}"
                throw GeminiApiException(response.code, detail)
            }
            return extractAssistantContent(body)
                ?: throw GeminiApiException(response.code, "Empty response from AI endpoint")
        }
    }

    internal fun extractAssistantContent(responseBody: String): String? {
        val root = runCatching { json.parseToJsonElement(responseBody).jsonObject }.getOrNull()
            ?: return null
        val message = root["choices"]?.jsonArray?.firstOrNull()?.jsonObject?.get("message")?.jsonObject
            ?: return null
        val content = message["content"] ?: return null
        val text = when (content) {
            is JsonPrimitive -> content.contentOrNull.orEmpty()
            is JsonArray -> content.mapNotNull { part ->
                val obj = part as? JsonObject ?: return@mapNotNull null
                if (obj["type"]?.jsonPrimitive?.contentOrNull == "text" || obj["text"] != null) {
                    obj["text"]?.jsonPrimitive?.contentOrNull
                } else {
                    null
                }
            }.joinToString("")
            else -> ""
        }.trim()
        return text.takeIf { it.isNotBlank() }
    }

    internal fun extractErrorMessage(responseBody: String): String? = runCatching {
        val root = json.parseToJsonElement(responseBody).jsonObject
        val errEl = root["error"]
        when (errEl) {
            is JsonObject -> errEl["message"]?.jsonPrimitive?.contentOrNull
            is JsonPrimitive -> errEl.contentOrNull
            else -> root["message"]?.jsonPrimitive?.contentOrNull
        }?.trim()?.takeIf { it.isNotBlank() }
    }.getOrNull()
}
