package com.music.bitchord

import com.music.bitchord.data.sources.addon.cleartextAddonRefusal
import com.music.bitchord.data.stats.Backup
import com.music.bitchord.playback.audio.DspChain
import com.music.bitchord.ui.screens.SettingsCategory
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

class V130OptimizationTest {

    @Test
    fun settingsCategory_consolidatedToSixCategories() {
        assertEquals(
            listOf(
                SettingsCategory.PLAYBACK,
                SettingsCategory.APPEARANCE,
                SettingsCategory.LYRICS_LANGUAGE,
                SettingsCategory.CONTENT,
                SettingsCategory.LIBRARY_STORAGE,
                SettingsCategory.DATA_ADVANCED,
            ),
            SettingsCategory.entries,
        )
    }

    @Test
    fun dspChain_canBypassOnlyWhenAllStagesAreIdle() {
        val chain = DspChain()
        chain.configure(48_000, 2)
        assertTrue("Freshly configured idle chain must bypass Float32 copy", chain.canBypass())

        chain.spatial.enabled = true
        assertFalse(chain.canBypass())
        chain.spatial.enabled = false
        assertTrue(chain.canBypass())

        chain.karaoke.enabled = true
        assertFalse(chain.canBypass())
        chain.karaoke.enabled = false
        assertTrue(chain.canBypass())

        chain.loudness.mediaId = "track-1"
        chain.loudness.gainFor = { 0.75f }
        assertFalse(chain.canBypass())
        chain.loudness.gainFor = { 1f }
        assertTrue(chain.canBypass())

        chain.loudness.setBlendTrim(0.85f)
        assertFalse(chain.canBypass())
        chain.loudness.setBlendTrim(1f)
        assertTrue(chain.canBypass())
    }

    @Test
    fun branding_backupAndCleartextRefusalUseNotava() {
        val backupName = Backup.suggestedName()
        assertTrue("Expected notava-backup prefix, got $backupName", backupName.startsWith("notava-backup-"))
        assertTrue(backupName.endsWith(".json"))

        val refusal = cleartextAddonRefusal("http://example.com/manifest.json", cleartextAllowed = false)
        assertNotNull(refusal)
        assertTrue(refusal!!.contains("Notava"))
        assertFalse(refusal.contains("BitChord"))
    }
}
