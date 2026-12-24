package com.music.bitchord.data.ai

import android.content.Context
import android.content.SharedPreferences
import com.music.bitchord.BuildConfig
import com.music.bitchord.auth.EncryptedPrefs
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Encrypted-at-rest storage for Notava's optional AI provider configuration:
 * - Google Gemini (custom user key or optional build-time key + model)
 * - OpenAI-compatible / Local Ollama (base URL, model name, optional API key)
 *
 * When neither provider is configured, Notava falls back seamlessly to
 * open-source Wikipedia + MusicBrainz + YouTube reports and the on-device
 * AI DJ engine.
 */
object AiKeyStore {
    private const val PREFS_ENCRYPTED = "bitchord_ai"
    private const val PREFS_PLAIN_FALLBACK = "bitchord_ai_plain"
    private const val KEY_GEMINI_API_KEY = "gemini_api_key"
    private const val KEY_GEMINI_MODEL = "gemini_model"
    private const val KEY_PROVIDER_KIND = "ai_provider_kind"
    private const val KEY_OPENAI_BASE_URL = "openai_base_url"
    private const val KEY_OPENAI_API_KEY = "openai_api_key"
    private const val KEY_OPENAI_MODEL = "openai_model"

    @Volatile
    private var prefs: SharedPreferences? = null

    private val _providerKind = MutableStateFlow(AiProviderKind.GEMINI)
    val providerKind: StateFlow<AiProviderKind> = _providerKind.asStateFlow()

    private val _customApiKey = MutableStateFlow("")
    val customApiKey: StateFlow<String> = _customApiKey.asStateFlow()

    private val _selectedModel = MutableStateFlow(GeminiModel.DEFAULT)
    val selectedModel: StateFlow<GeminiModel> = _selectedModel.asStateFlow()

    private val _openAiBaseUrl = MutableStateFlow("")
    val openAiBaseUrl: StateFlow<String> = _openAiBaseUrl.asStateFlow()

    private val _openAiApiKey = MutableStateFlow("")
    val openAiApiKey: StateFlow<String> = _openAiApiKey.asStateFlow()

    private val _openAiModel = MutableStateFlow("")
    val openAiModel: StateFlow<String> = _openAiModel.asStateFlow()

    private val _revision = MutableStateFlow(0)
    val revision: StateFlow<Int> = _revision.asStateFlow()

    fun init(context: Context) {
        if (prefs != null) return
        val store = EncryptedPrefs.open(context, PREFS_ENCRYPTED, PREFS_PLAIN_FALLBACK)
        prefs = store
        _providerKind.value = AiProviderKind.fromWireId(store.getString(KEY_PROVIDER_KIND, null))
        _customApiKey.value = store.getString(KEY_GEMINI_API_KEY, "").orEmpty().trim()
        val storedModelId = store.getString(KEY_GEMINI_MODEL, null)
        val resolvedModel = GeminiModel.fromId(storedModelId)
        _selectedModel.value = resolvedModel
        if (storedModelId != null && storedModelId.trim() != resolvedModel.id) {
            store.edit().putString(KEY_GEMINI_MODEL, resolvedModel.id).apply()
        }
        _openAiBaseUrl.value = store.getString(KEY_OPENAI_BASE_URL, "").orEmpty().trim()
        _openAiApiKey.value = store.getString(KEY_OPENAI_API_KEY, "").orEmpty().trim()
        _openAiModel.value = store.getString(KEY_OPENAI_MODEL, "").orEmpty().trim()
        _revision.value++
    }

    /** Returns the active Gemini API key (user override first, then optional BuildConfig). */
    fun effectiveApiKey(): String =
        _customApiKey.value.ifBlank { BuildConfig.GEMINI_API_KEY.trim() }

    fun keyOrigin(): AiKeyOrigin = when {
        _customApiKey.value.isNotBlank() -> AiKeyOrigin.USER_CUSTOM
        BuildConfig.GEMINI_API_KEY.trim().isNotBlank() -> AiKeyOrigin.BUILD_CONFIG
        else -> AiKeyOrigin.NONE
    }

    /** True when OpenAI-compatible settings contain a valid endpoint URL and model name. */
    fun isOpenAiConfigured(): Boolean =
        _openAiBaseUrl.value.isNotBlank() &&
            _openAiModel.value.isNotBlank() &&
            OpenAiCompatibleAiClient.validateEndpointUrl(_openAiBaseUrl.value) == null

    /** True when the currently selected AI provider is ready to make requests. */
    fun hasActiveProvider(): Boolean = when (_providerKind.value) {
        AiProviderKind.GEMINI -> keyOrigin() != AiKeyOrigin.NONE
        AiProviderKind.OPENAI_COMPATIBLE -> isOpenAiConfigured()
    }

    /** Backwards-compatible check used by UI prompts and settings rows. */
    fun hasAnyKey(): Boolean = hasActiveProvider()

    /** Concise display label of the currently active model/provider, or null if using fallback only. */
    fun activeProviderDisplayLabel(): String? = when (_providerKind.value) {
        AiProviderKind.GEMINI -> if (keyOrigin() != AiKeyOrigin.NONE) _selectedModel.value.displayName else null
        AiProviderKind.OPENAI_COMPATIBLE -> if (isOpenAiConfigured()) _openAiModel.value else null
    }

    fun setProviderKind(kind: AiProviderKind) {
        _providerKind.value = kind
        prefs?.edit()?.putString(KEY_PROVIDER_KIND, kind.wireId)?.apply()
        _revision.value++
    }

    fun setCustomApiKey(key: String) {
        val cleaned = key.trim()
        _customApiKey.value = cleaned
        prefs?.edit()?.putString(KEY_GEMINI_API_KEY, cleaned)?.apply()
        _revision.value++
    }

    fun clearCustomApiKey() {
        _customApiKey.value = ""
        prefs?.edit()?.remove(KEY_GEMINI_API_KEY)?.apply()
        _revision.value++
    }

    fun setSelectedModel(model: GeminiModel) {
        _selectedModel.value = model
        prefs?.edit()?.putString(KEY_GEMINI_MODEL, model.id)?.apply()
        _revision.value++
    }

    fun saveOpenAiConfig(baseUrl: String, model: String, apiKey: String) {
        val cleanUrl = OpenAiCompatibleAiClient.normalizeBaseUrl(baseUrl)
        val cleanModel = model.trim()
        val cleanKey = apiKey.trim()
        _openAiBaseUrl.value = cleanUrl
        _openAiModel.value = cleanModel
        _openAiApiKey.value = cleanKey
        _providerKind.value = AiProviderKind.OPENAI_COMPATIBLE
        prefs?.edit()
            ?.putString(KEY_PROVIDER_KIND, AiProviderKind.OPENAI_COMPATIBLE.wireId)
            ?.putString(KEY_OPENAI_BASE_URL, cleanUrl)
            ?.putString(KEY_OPENAI_MODEL, cleanModel)
            ?.putString(KEY_OPENAI_API_KEY, cleanKey)
            ?.apply()
        _revision.value++
    }

    fun clearOpenAiConfig() {
        _openAiBaseUrl.value = ""
        _openAiModel.value = ""
        _openAiApiKey.value = ""
        prefs?.edit()
            ?.remove(KEY_OPENAI_BASE_URL)
            ?.remove(KEY_OPENAI_MODEL)
            ?.remove(KEY_OPENAI_API_KEY)
            ?.apply()
        _revision.value++
    }
}

