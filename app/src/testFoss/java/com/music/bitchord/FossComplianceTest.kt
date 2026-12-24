package com.music.bitchord

import com.music.bitchord.data.AppUpdateChecker
import com.music.bitchord.playback.cast.CastController
import com.music.bitchord.playback.smart.AutomixModels
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.FileNotFoundException

/**
 * Verifies F-Droid FOSS flavor invariants: no self-updater, no Google Cast,
 * no runtime ONNX binary downloads, and IS_FOSS BuildConfig flag enabled.
 */
class FossComplianceTest {

    @Test
    fun buildConfigMarksFossAndDisablesSelfUpdate() {
        assertTrue(BuildConfig.IS_FOSS)
        assertFalse(BuildConfig.SELF_UPDATE_ENABLED)
    }

    @Test
    fun appUpdateCheckerIsNoOpInFoss() = runTest {
        assertNull(AppUpdateChecker.check(null))
        assertNull(AppUpdateChecker.available.value)
        assertEquals(AppUpdateChecker.DownloadState.Idle, AppUpdateChecker.download.value)
    }

    @Test
    fun castControllerIsUnsupportedInFoss() {
        assertFalse(CastController.state.value.supported)
        assertFalse(CastController.state.value.casting)
        assertTrue(CastController.state.value.devices.isEmpty())
    }

    @Test
    fun automixModelsNeverFetchExternalBinariesInFoss() {
        assertEquals(0L, AutomixModels.totalBytes)
        assertEquals(0L, AutomixModels.missingBytes)
        assertEquals(0L, AutomixModels.presentBytes)
        assertEquals(AutomixModels.State.Missing, AutomixModels.state.value)
        var threw = false
        try {
            AutomixModels.path(AutomixModels.BEAT)
        } catch (_: FileNotFoundException) {
            threw = true
        }
        assertTrue(threw)
    }
}
