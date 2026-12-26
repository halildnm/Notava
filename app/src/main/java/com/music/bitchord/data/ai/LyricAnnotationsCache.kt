package com.music.bitchord.data.ai

import android.content.Context
import android.util.Log
import com.music.bitchord.data.lyrics.GeniusReferent
import com.music.bitchord.data.lyrics.LyricAnnotation
import com.music.bitchord.data.lyrics.LyricAnnotationMatcher
import com.music.bitchord.data.lyrics.LyricAnnotationOrigin
import com.music.bitchord.data.lyrics.LyricLine
import com.music.bitchord.data.lyrics.SongLyricAnnotations
import com.music.bitchord.data.model.Song
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.File
import java.util.Locale

@Serializable
data class CachedSongLyricAnnotations(
    val cacheKey: String,
    val lyricsFingerprint: String = "",
    val updatedAtMs: Long = 0L,
    val geniusChecked: Boolean = false,
    val geniusReferents: List<GeniusReferent> = emptyList(),
    val aiLanguageTag: String? = null,
    val aiOrigin: LyricAnnotationOrigin? = null,
    val aiModelId: String? = null,
    val aiAnnotations: List<LyricAnnotation> = emptyList(),
    val singleLineAnnotations: List<LyricAnnotation> = emptyList(),
    val activeSource: LyricAnnotationOrigin = LyricAnnotationOrigin.GENIUS,
)

@Serializable
data class LyricAnnotationsCacheSnapshot(
    val version: Int = LyricAnnotationsCacheEngine.SCHEMA_VERSION,
    val entries: Map<String, CachedSongLyricAnnotations> = emptyMap(),
)

/**
 * Pure JVM LRU cache for Genius community referents, full-song AI lyric annotations,
 * and on-demand single-line explanations. Stores raw Genius referents so switching
 * lyrics providers re-aligns immediately without hitting Genius again.
 */
class LyricAnnotationsCacheEngine(
    initial: LyricAnnotationsCacheSnapshot = LyricAnnotationsCacheSnapshot(),
    private val maxEntries: Int = DEFAULT_MAX_ENTRIES,
) {
    private val lock = Any()
    private val map = LinkedHashMap<String, CachedSongLyricAnnotations>(16, 0.75f, true)

    init {
        if (initial.version >= SCHEMA_VERSION) {
            initial.entries.entries
                .sortedBy { it.value.updatedAtMs }
                .forEach { (k, v) -> map[k] = v }
            evictIfNeeded()
        }
    }

    fun get(key: String): CachedSongLyricAnnotations? = synchronized(lock) { map[key] }

    fun put(entry: CachedSongLyricAnnotations) = synchronized(lock) {
        map[entry.cacheKey] = entry
        evictIfNeeded()
    }

    fun clear() = synchronized(lock) {
        map.clear()
    }

    fun totalCount(): Int = synchronized(lock) { map.size }

    fun restore(snapshot: LyricAnnotationsCacheSnapshot) = synchronized(lock) {
        map.clear()
        if (snapshot.version < SCHEMA_VERSION) return@synchronized
        snapshot.entries.entries
            .sortedBy { it.value.updatedAtMs }
            .forEach { (k, v) -> map[k] = v }
        evictIfNeeded()
    }

    fun snapshot(): LyricAnnotationsCacheSnapshot = synchronized(lock) {
        LyricAnnotationsCacheSnapshot(
            version = SCHEMA_VERSION,
            entries = LinkedHashMap(map),
        )
    }

    private fun evictIfNeeded() {
        while (map.size > maxEntries) {
            val eldest = map.entries.iterator().next().key
            map.remove(eldest)
        }
    }

    companion object {
        const val SCHEMA_VERSION = 1
        const val DEFAULT_MAX_ENTRIES = 200

        fun trackKey(song: Song): String {
            return if (song.localUri != null || song.videoId.startsWith("local_")) {
                val artist = normalizeKeyPart(song.artist)
                val title = normalizeKeyPart(song.title)
                "lyrics_ann:local:$artist|$title"
            } else {
                "lyrics_ann:${song.videoId.trim()}"
            }
        }

        fun normalizeLanguage(tag: String): String {
            val clean = tag.trim().lowercase(Locale.ROOT).replace('_', '-')
            return clean.ifBlank { "en" }.let {
                if (it.startsWith("zh-")) it else it.substringBefore('-')
            }
        }

        private fun normalizeKeyPart(raw: String): String =
            raw.trim().lowercase(Locale.ROOT).replace(Regex("\\s+"), " ")
    }
}

/** Disk-persisted singleton wrapper around [LyricAnnotationsCacheEngine]. */
object LyricAnnotationsCache {
    private const val TAG = "NotavaLyricAnnCache"
    private const val FILE_NAME = "lyric_annotations_v1.json"
    private const val SAVE_DEBOUNCE_MS = 1_200L

    private val json = Json {
        ignoreUnknownKeys = true
        encodeDefaults = true
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val engine = LyricAnnotationsCacheEngine()
    private val _revision = MutableStateFlow(0)
    val revision: StateFlow<Int> = _revision.asStateFlow()

    @Volatile
    private var file: File? = null
    @Volatile
    private var saveJob: Job? = null

    fun init(context: Context) {
        if (file != null) return
        val target = File(context.applicationContext.filesDir, FILE_NAME)
        file = target
        scope.launch {
            if (!target.exists()) return@launch
            runCatching {
                json.decodeFromString(LyricAnnotationsCacheSnapshot.serializer(), target.readText())
            }.onSuccess { snap ->
                engine.restore(snap)
                _revision.value++
            }.onFailure { err ->
                Log.w(TAG, "Failed to restore lyric annotations cache", err)
            }
        }
    }

    fun get(key: String): CachedSongLyricAnnotations? = engine.get(key)

    fun put(entry: CachedSongLyricAnnotations) {
        engine.put(entry)
        _revision.value++
        scheduleSave()
    }

    fun clear() {
        engine.clear()
        _revision.value++
        saveJob?.cancel()
        val target = file ?: return
        scope.launch {
            runCatching { if (target.exists()) target.delete() }
        }
    }

    fun totalCount(): Int = engine.totalCount()

    private fun scheduleSave() {
        val target = file ?: return
        saveJob?.cancel()
        saveJob = scope.launch {
            delay(SAVE_DEBOUNCE_MS)
            runCatching {
                val tmp = File(target.parentFile, "$FILE_NAME.tmp")
                tmp.writeText(json.encodeToString(LyricAnnotationsCacheSnapshot.serializer(), engine.snapshot()))
                if (!tmp.renameTo(target)) {
                    target.writeText(tmp.readText())
                    tmp.delete()
                }
            }.onFailure { err ->
                Log.w(TAG, "Failed to persist lyric annotations cache", err)
            }
        }
    }
}

/**
 * Projects a [CachedSongLyricAnnotations] record onto the currently displayed [lines],
 * merging base (Genius or AI) annotations with any on-demand single-line explanations
 * that match the active [lyricsFingerprint].
 */
internal fun CachedSongLyricAnnotations.projectForLines(
    lines: List<LyricLine>,
    languageTag: String,
): SongLyricAnnotations {
    val fingerprint = LyricAnnotationMatcher.fingerprintLyrics(lines)
    val sameFingerprint = lyricsFingerprint == fingerprint && fingerprint.isNotEmpty()
    val normLang = LyricAnnotationsCacheEngine.normalizeLanguage(languageTag)
    val aiMatches = sameFingerprint &&
        aiAnnotations.isNotEmpty() &&
        aiLanguageTag != null &&
        LyricAnnotationsCacheEngine.normalizeLanguage(aiLanguageTag) == normLang

    val alignedGenius = if (geniusReferents.isNotEmpty()) {
        LyricAnnotationMatcher.alignGeniusReferents(geniusReferents, lines)
    } else {
        emptyList()
    }
    val hasGenius = alignedGenius.isNotEmpty()
    val hasAi = aiMatches

    val resolvedSource = when {
        activeSource != LyricAnnotationOrigin.GENIUS && hasAi -> aiOrigin ?: activeSource
        hasGenius -> LyricAnnotationOrigin.GENIUS
        hasAi -> aiOrigin ?: LyricAnnotationOrigin.GEMINI
        else -> activeSource
    }

    val base = when {
        resolvedSource == LyricAnnotationOrigin.GENIUS && hasGenius -> alignedGenius
        hasAi -> aiAnnotations
        else -> emptyList()
    }

    val validSingleLines = if (sameFingerprint) {
        singleLineAnnotations.filter { ann ->
            val annLang = ann.languageTag
            ann.lineIndices.isNotEmpty() &&
                ann.lineIndices.all { it in lines.indices } &&
                (annLang == null ||
                    LyricAnnotationsCacheEngine.normalizeLanguage(annLang) == normLang)
        }
    } else {
        emptyList()
    }

    // Merge base annotations with any on-demand single-line notes covering lines not already annotated.
    val covered = HashSet<Int>()
    base.forEach { covered.addAll(it.lineIndices) }
    val extras = validSingleLines.filter { ann -> ann.lineIndices.any { it !in covered } }
    val merged = (base + extras).sortedBy { it.lineIndices.firstOrNull() ?: Int.MAX_VALUE }

    return SongLyricAnnotations(
        trackKey = cacheKey,
        languageTag = languageTag,
        generatedAtMs = updatedAtMs,
        activeSource = resolvedSource,
        modelId = if (resolvedSource == LyricAnnotationOrigin.GENIUS) null else aiModelId,
        annotations = merged,
        geniusChecked = geniusChecked,
        hasGenius = hasGenius,
        hasAi = hasAi,
    )
}
