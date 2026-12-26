package com.music.bitchord.data.ai.dj

import android.content.Context
import android.util.Log
import com.music.bitchord.data.ai.AiDjSession
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.File

@Serializable
internal data class AiDjHistoryPayload(
    val version: Int = 1,
    val sessions: List<AiDjSession> = emptyList(),
)

/**
 * Pure, testable in-memory engine backing [AiDjHistoryStore].
 * Keeps the most recent [maxSessions] sessions ordered newest-first.
 */
class AiDjHistoryStoreEngine(
    private val maxSessions: Int = DEFAULT_MAX_SESSIONS,
) {
    private val lock = Any()
    private val list = ArrayList<AiDjSession>()

    fun all(): List<AiDjSession> = synchronized(lock) { list.toList() }

    fun save(session: AiDjSession): List<AiDjSession> = synchronized(lock) {
        list.removeAll { it.id == session.id }
        list.add(0, session)
        while (list.size > maxSessions) {
            list.removeAt(list.lastIndex)
        }
        list.toList()
    }

    fun delete(sessionId: String): List<AiDjSession> = synchronized(lock) {
        list.removeAll { it.id == sessionId }
        list.toList()
    }

    fun clear(): List<AiDjSession> = synchronized(lock) {
        list.clear()
        emptyList()
    }

    fun encodeToJson(): String = synchronized(lock) {
        json.encodeToString(AiDjHistoryPayload.serializer(), AiDjHistoryPayload(sessions = list.toList()))
    }

    fun loadFromJson(raw: String): List<AiDjSession> = synchronized(lock) {
        val parsed = runCatching {
            json.decodeFromString(AiDjHistoryPayload.serializer(), raw)
        }.getOrNull() ?: return@synchronized list.toList()

        list.clear()
        parsed.sessions
            .sortedByDescending { it.createdAtMs }
            .distinctBy { it.id }
            .take(maxSessions)
            .forEach { list.add(it) }
        list.toList()
    }

    companion object {
        const val DEFAULT_MAX_SESSIONS = 15
        private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
    }
}

/** Persistent on-device store for recent Notava AI DJ sessions. */
object AiDjHistoryStore {
    private const val TAG = "NotavaAiDjHistory"
    private const val FILE_NAME = "notava_ai_dj_history.json"
    private const val PERSIST_DEBOUNCE_MS = 120L

    private val engine = AiDjHistoryStoreEngine()
    private val io = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val persistLock = Any()
    private val writeMutex = Mutex()
    private var persistJob: Job? = null

    @Volatile
    private var file: File? = null

    private val _sessions = MutableStateFlow<List<AiDjSession>>(emptyList())
    val sessions: StateFlow<List<AiDjSession>> = _sessions.asStateFlow()

    fun init(context: Context) {
        if (file != null) return
        val target = File(context.applicationContext.filesDir, FILE_NAME)
        file = target
        io.launch {
            if (target.exists()) {
                val raw = runCatching { target.readText() }.getOrNull()
                if (!raw.isNullOrBlank()) {
                    _sessions.value = engine.loadFromJson(raw)
                }
            }
        }
    }

    fun save(session: AiDjSession) {
        _sessions.value = engine.save(session)
        persistAsync()
    }

    fun delete(sessionId: String) {
        _sessions.value = engine.delete(sessionId)
        persistAsync()
    }

    fun clear() {
        _sessions.value = engine.clear()
        persistAsync()
    }

    internal suspend fun writeAtomic(target: File, encoded: String) {
        writeMutex.withLock {
            val tmp = File(target.parentFile, "${target.name}.tmp")
            tmp.writeText(encoded)
            if (!tmp.renameTo(target)) {
                target.writeText(encoded)
                tmp.delete()
            }
        }
    }

    private fun persistAsync() {
        val target = file ?: return
        synchronized(persistLock) {
            persistJob?.cancel()
            persistJob = io.launch {
                delay(PERSIST_DEBOUNCE_MS)
                val encoded = engine.encodeToJson()
                runCatching {
                    writeAtomic(target, encoded)
                }.onFailure { err ->
                    Log.w(TAG, "Failed to persist AI DJ history", err)
                }
            }
        }
    }
}
