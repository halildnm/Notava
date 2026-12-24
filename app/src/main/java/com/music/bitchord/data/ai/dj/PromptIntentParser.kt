package com.music.bitchord.data.ai.dj

import com.music.bitchord.data.ai.AiDjRefinement
import com.music.bitchord.data.playlist.DjFlowMode
import java.util.Locale
import kotlin.math.roundToInt

/** Desired sonic energy band inferred from a natural-language prompt. */
enum class EnergyTarget {
    LOW,
    MEDIUM,
    HIGH,
}

/**
 * Structured listening intent extracted deterministically on-device from a
 * Turkish or English natural-language prompt. Used both to power Notava's
 * zero-key on-device AI DJ and to enrich LLM curation prompts.
 */
data class ParsedDjIntent(
    val normalizedPrompt: String,
    val targetCount: Int,
    val energy: EnergyTarget,
    val minBpm: Int? = null,
    val maxBpm: Int? = null,
    val preferredFlow: DjFlowMode,
    /** 0.0 = mostly familiar library/favorites, 1.0 = heavy new discovery. */
    val discoveryBias: Float,
    val preferTurkish: Boolean,
    val eraTags: List<String> = emptyList(),
    val genreHints: List<String> = emptyList(),
    val moodHints: List<String> = emptyList(),
    val searchQueries: List<String> = emptyList(),
)

object PromptIntentParser {
    const val DEFAULT_TRACK_COUNT = 15
    const val MIN_TRACK_COUNT = 8
    const val MAX_TRACK_COUNT = 30

    private val COUNT_REGEX = Regex(
        """\b(\d{1,2})\s*(?:şarkı|sarki|parça|parca|tracks?|songs?|tunes?)\b""",
        RegexOption.IGNORE_CASE,
    )
    private val MINUTES_REGEX = Regex(
        """\b(\d{2,3})\s*(?:dk|dakika|min|mins|minutes?)\b""",
        RegexOption.IGNORE_CASE,
    )
    private val HOURS_REGEX = Regex(
        """\b(\d(?:[.,]\d)?)\s*(?:saat|hours?|hrs?)\b""",
        RegexOption.IGNORE_CASE,
    )
    private val BPM_RANGE_REGEX = Regex(
        """\b(\d{2,3})\s*[-–]\s*(\d{2,3})\s*bpm\b""",
        RegexOption.IGNORE_CASE,
    )
    private val BPM_PLUS_REGEX = Regex(
        """\b(\d{2,3})\s*\+\s*bpm\b""",
        RegexOption.IGNORE_CASE,
    )
    private val BPM_SINGLE_REGEX = Regex(
        """\b(\d{2,3})\s*bpm\b""",
        RegexOption.IGNORE_CASE,
    )

    private val HIGH_ENERGY_TERMS = listOf(
        "koşu", "kosu", "spor", "antrenman", "gym", "workout", "run", "running", "cardio",
        "enerjik", "enerji", "yüksek enerji", "yuksek enerji", "hızlı", "hizli", "upbeat",
        "party", "parti", "dans", "dance", "club", "pump", "hype", "motivasyon", "motivation",
        "sabah enerji", "morning energy", "adrenalin", "rave", "power",
    )

    private val LOW_ENERGY_TERMS = listOf(
        "uyku", "sleep", "sakin", "chill", "relax", "dinlen", "rahatla", "huzur", "calm",
        "yağmur", "yagmur", "rain", "rainy", "gece", "night", "late night", "midnight",
        "melankol", "hüzün", "huzun", "sad", "soft", "ambient", "lo-fi", "lofi", "akustik",
        "acoustic", "odak", "focus", "ders", "study", "kahve", "coffee", "yavaş", "yavas", "slow",
        "tempolu olmasın", "tempolu olmasin",
    )

    private val RISING_FLOW_TERMS = listOf(
        "koşu", "kosu", "running", "workout", "antrenman", "gym", "giderek hızlanan",
        "giderek hizlanan", "rising", "tempo artsın", "tempo artsin", "ısınarak", "isinirak",
    )

    private val HARMONIC_EXPLICIT_TERMS = listOf(
        "harmonik", "harmonic", "camelot", "automix", "dj set", "dj mix",
        "kesintisiz", "seamless", "geçiş", "gecis",
    )

    private val HARMONIC_CLUB_TERMS = listOf(
        "club", "house", "techno", "electronic", "elektronik", "trance", "deep house",
    )

    private val HIGH_DISCOVERY_TERMS = listOf(
        "hiç dinlemediğim", "hic dinlemedigim", "yeni keşif", "yeni kesif", "keşif", "kesif",
        "gizli cevher", "hidden gem", "deep cut", "discover", "discovery", "new artists",
        "farklı sanatçı", "farkli sanatci", "fresh", "bilmediğim", "bilmedigim", "surprise",
    )

    private val LOW_DISCOVERY_TERMS = listOf(
        "kütüphanem", "kutuphanem", "sevdiklerim", "favori", "favorites", "familiar",
        "tanıdık", "tanidik", "bildiğim", "bildigim", "geçmişimden", "gecmisimden",
        "my library", "comfort", "classic favorites",
    )

    private val TURKISH_TERMS = listOf(
        "türkçe", "turkce", "turkish", "anadolu", "istanbul", "ankara", "izmir", "arabesk",
        "türkü", "turku", "duman", "mor ve ötesi", "teoman", "sezen", "tarkan", "barış manço",
        "cem karaca", "mabel", "yüzyüzeyken", "adamlar", "manga", "şebnem", "ceza", "sagopa",
        "ezhel", "gazapizm", "kalben", "madrigal", "dedublüman", "emre aydın",
    )

    private val GENRE_CATALOG: List<Pair<String, List<String>>> = listOf(
        "Anadolu Rock" to listOf("anadolu rock", "anatolian rock", "barış manço", "cem karaca", "altın gün", "altin gun"),
        "Türkçe Rock" to listOf("türkçe rock", "turkce rock", "turkish rock", "duman", "mor ve ötesi", "teoman", "manga"),
        "Türkçe Rap" to listOf("türkçe rap", "turkce rap", "turkish rap", "turkish hip hop", "ceza", "sagopa", "ezhel"),
        "Türkçe Pop" to listOf("türkçe pop", "turkce pop", "turkish pop", "sezen", "tarkan"),
        "Türkçe Indie" to listOf("türkçe indie", "turkce indie", "turkish indie", "adamlar", "madrigal", "yüzyüzeyken", "kalben"),
        "Arabesk" to listOf("arabesk", "damar", "müslüm", "muslum", "ferdi", "orhan gencebay"),
        "Synthwave" to listOf("synthwave", "retrowave", "outrun", "cyberpunk", "vaporwave"),
        "Indie Rock" to listOf("indie rock", "indie", "alt rock", "alternative", "alternatif"),
        "Post-Rock" to listOf("post-rock", "post rock", "shoegaze", "dream pop"),
        "Rock" to listOf("rock", "gitar", "guitar", "grunge", "punk"),
        "Metal" to listOf("metal", "heavy metal", "metalcore", "thrash"),
        "Hip-Hop" to listOf("hip-hop", "hip hop", "rap", "trap", "boom bap"),
        "Lo-Fi" to listOf("lo-fi", "lofi", "chillhop", "beats to study"),
        "Jazz" to listOf("jazz", "caz", "bossa nova", "swing"),
        "Electronic" to listOf("electronic", "elektronik", "house", "techno", "edm", "deep house", "trance", "drum and bass", "dnb"),
        "Ambient" to listOf("ambient", "drone", "atmospheric", "atmosferik"),
        "Acoustic" to listOf("akustik", "acoustic", "unplugged", "folk"),
        "R&B / Soul" to listOf("r&b", "rnb", "soul", "neo-soul", "funk"),
        "Classical" to listOf("klasik", "classical", "piano", "piyano", "orchestra", "soundtrack", "film müziği", "film muzigi"),
        "Pop" to listOf("pop"),
    )

    private val MOOD_CATALOG: List<Pair<String, List<String>>> = listOf(
        "Melankolik" to listOf("melankol", "hüzün", "huzun", "sad", "nostalj", "nostalg", "duygusal", "emotional"),
        "Gece Sürüşü" to listOf("gece sürüş", "gece surus", "night drive", "araba", "driving", "yol", "road trip"),
        "Yağmurlu" to listOf("yağmur", "yagmur", "rain", "rainy", "kapalı hava", "storm"),
        "Odak & Akış" to listOf("odak", "focus", "ders", "study", "kod", "coding", "work", "çalışma", "calisma"),
        "Yüksek Enerji" to listOf("enerji", "energy", "koşu", "kosu", "workout", "spor", "gym", "hype", "pump"),
        "Sakin & Huzurlu" to listOf("sakin", "chill", "relax", "uyku", "sleep", "huzur", "calm", "soft", "dinlen"),
        "Karanlık Atmosfer" to listOf("karanlık", "karanlik", "dark", "moody", "brooding", "nocturnal"),
        "Güneşli & Pozitif" to listOf("mutlu", "happy", "feel good", "yaz", "summer", "sabah", "morning", "pozitif"),
    )

    private val ERA_REGEX = Regex("""\b(19[6-9]0s?|20[0-2]0s?|[6789]0'?(?:lar|ler|s)|2000'?(?:ler|s)|2010'?(?:lar|s))\b""", RegexOption.IGNORE_CASE)

    fun parse(
        rawPrompt: String,
        refinement: AiDjRefinement? = null,
    ): ParsedDjIntent {
        val cleaned = rawPrompt.trim().replace(Regex("\\s+"), " ")
        val lower = cleaned.lowercase(Locale.forLanguageTag("tr"))

        // 1. Track count
        val explicitCount = COUNT_REGEX.find(lower)?.groupValues?.get(1)?.toIntOrNull()
        val minuteCount = MINUTES_REGEX.find(lower)?.groupValues?.get(1)?.toIntOrNull()
            ?.let { (it / 3.5).roundToInt() }
        val hourCount = HOURS_REGEX.find(lower)?.groupValues?.get(1)?.replace(',', '.')?.toDoubleOrNull()
            ?.let { ((it * 60.0) / 3.5).roundToInt() }
        val targetCount = (explicitCount ?: minuteCount ?: hourCount ?: DEFAULT_TRACK_COUNT)
            .coerceIn(MIN_TRACK_COUNT, MAX_TRACK_COUNT)

        // 2. Explicit BPM bounds
        var minBpm: Int? = null
        var maxBpm: Int? = null
        BPM_RANGE_REGEX.find(lower)?.let { m ->
            val a = m.groupValues[1].toIntOrNull()
            val b = m.groupValues[2].toIntOrNull()
            if (a != null && b != null) {
                minBpm = minOf(a, b).coerceIn(50, 220)
                maxBpm = maxOf(a, b).coerceIn(50, 220)
            }
        }
        if (minBpm == null) {
            BPM_PLUS_REGEX.find(lower)?.groupValues?.get(1)?.toIntOrNull()?.let { bpm ->
                minBpm = bpm.coerceIn(60, 200)
            }
        }
        if (minBpm == null && maxBpm == null) {
            BPM_SINGLE_REGEX.find(lower)?.groupValues?.get(1)?.toIntOrNull()?.let { bpm ->
                minBpm = (bpm - 12).coerceAtLeast(50)
                maxBpm = (bpm + 12).coerceAtMost(220)
            }
        }

        // 3. Energy
        val highHits = HIGH_ENERGY_TERMS.count { lower.contains(it) }
        val lowHits = LOW_ENERGY_TERMS.count { lower.contains(it) }
        var energy = when {
            minBpm != null && minBpm!! >= 122 -> EnergyTarget.HIGH
            maxBpm != null && maxBpm!! <= 98 -> EnergyTarget.LOW
            highHits > lowHits -> EnergyTarget.HIGH
            lowHits > highHits -> EnergyTarget.LOW
            else -> EnergyTarget.MEDIUM
        }

        // 4. Discovery ratio
        var discoveryBias = when {
            HIGH_DISCOVERY_TERMS.any { lower.contains(it) } -> 0.85f
            LOW_DISCOVERY_TERMS.any { lower.contains(it) } -> 0.20f
            else -> 0.55f
        }

        // 5. Turkish / local affinity
        var preferTurkish = TURKISH_TERMS.any { lower.contains(it) } ||
            cleaned.any { it in "ğüşöçıĞÜŞÖÇİ" } && !lower.contains("only english") && !lower.contains("sadece yabancı")

        // 6. Preferred DJ flow
        var preferredFlow = when {
            HARMONIC_EXPLICIT_TERMS.any { lower.contains(it) } -> DjFlowMode.HARMONIC_CAMELOT
            RISING_FLOW_TERMS.any { lower.contains(it) } -> DjFlowMode.RISING_TEMPO
            HARMONIC_CLUB_TERMS.any { lower.contains(it) } -> DjFlowMode.HARMONIC_CAMELOT
            else -> DjFlowMode.WARMUP_PEAK_COOLDOWN
        }

        // Apply one-tap refinement overrides
        when (refinement) {
            AiDjRefinement.MORE_ENERGETIC -> {
                energy = EnergyTarget.HIGH
                minBpm = maxOf(minBpm ?: 118, 118)
                maxBpm = null
                preferredFlow = DjFlowMode.RISING_TEMPO
            }
            AiDjRefinement.MORE_CHILL -> {
                energy = EnergyTarget.LOW
                minBpm = null
                maxBpm = minOf(maxBpm ?: 102, 102)
                preferredFlow = DjFlowMode.WARMUP_PEAK_COOLDOWN
            }
            AiDjRefinement.MORE_DISCOVERY -> discoveryBias = 0.90f
            AiDjRefinement.MORE_FAMILIAR -> discoveryBias = 0.15f
            AiDjRefinement.MORE_TURKISH -> preferTurkish = true
            AiDjRefinement.HARMONIC_ORDER -> preferredFlow = DjFlowMode.HARMONIC_CAMELOT
            null -> Unit
        }

        val eraTags = ERA_REGEX.findAll(cleaned).map { it.value }.distinct().take(2).toList()
        val genreHints = GENRE_CATALOG
            .filter { (_, keys) -> keys.any { lower.contains(it) } }
            .map { it.first }
            .distinct()
            .take(4)
        val moodHints = MOOD_CATALOG
            .filter { (_, keys) -> keys.any { lower.contains(it) } }
            .map { it.first }
            .distinct()
            .take(3)

        val searchQueries = buildSearchQueries(
            cleaned = cleaned,
            genreHints = genreHints,
            moodHints = moodHints,
            eraTags = eraTags,
            energy = energy,
            preferTurkish = preferTurkish,
        )

        return ParsedDjIntent(
            normalizedPrompt = cleaned,
            targetCount = targetCount,
            energy = energy,
            minBpm = minBpm,
            maxBpm = maxBpm,
            preferredFlow = preferredFlow,
            discoveryBias = discoveryBias,
            preferTurkish = preferTurkish,
            eraTags = eraTags,
            genreHints = genreHints,
            moodHints = moodHints,
            searchQueries = searchQueries,
        )
    }

    private fun buildSearchQueries(
        cleaned: String,
        genreHints: List<String>,
        moodHints: List<String>,
        eraTags: List<String>,
        energy: EnergyTarget,
        preferTurkish: Boolean,
    ): List<String> {
        val queries = LinkedHashSet<String>()
        val eraPrefix = eraTags.firstOrNull()?.let { "$it " }.orEmpty()

        // Strip numeric/duration noise for a clean topical query
        val stripped = cleaned
            .replace(COUNT_REGEX, "")
            .replace(MINUTES_REGEX, "")
            .replace(HOURS_REGEX, "")
            .replace(Regex("[,;]+"), " ")
            .replace(Regex("\\s+"), " ")
            .trim()
        if (stripped.length in 3..70) {
            queries.add(stripped)
        }

        for (genre in genreHints.take(2)) {
            val moodWord = when (energy) {
                EnergyTarget.HIGH -> if (preferTurkish) "enerjik" else "upbeat"
                EnergyTarget.LOW -> if (preferTurkish) "sakin" else "chill"
                EnergyTarget.MEDIUM -> ""
            }
            queries.add("$eraPrefix$genre $moodWord".trim())
        }

        if (genreHints.isEmpty() && moodHints.isNotEmpty()) {
            val langWord = if (preferTurkish) "türkçe müzik" else "music"
            queries.add("$eraPrefix${moodHints.first()} $langWord".trim())
        }

        if (queries.size < 2) {
            val fallback = when (energy) {
                EnergyTarget.HIGH -> if (preferTurkish) "türkçe enerjik antrenman şarkıları" else "high energy workout songs"
                EnergyTarget.LOW -> if (preferTurkish) "gece sakin türkçe alternatif akustik" else "late night chill indie atmospheric"
                EnergyTarget.MEDIUM -> if (preferTurkish) "türkçe alternatif rock indie" else "indie alternative curated songs"
            }
            queries.add(fallback)
        }

        return queries.take(4).toList()
    }
}
