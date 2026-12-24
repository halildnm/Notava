package com.music.bitchord.ui.icons

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/**
 * Pure Material-style broken heart vectors (outline and filled) for Dislike,
 * authored in-tree with zero proprietary icon dependencies.
 */
object BrokenHeart {

    val Fill: ImageVector by lazy {
        ImageVector.Builder(
            name = "notava_broken_heart_fill",
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        ).apply {
            // Left half of a heart split by a clean zigzag crack
            path(fill = SolidColor(Color.Black)) {
                moveTo(11.1f, 5.2f)
                curveTo(9.9f, 3.8f, 8.2f, 3.0f, 6.5f, 3.0f)
                curveTo(3.4f, 3.0f, 1.5f, 5.4f, 1.5f, 8.5f)
                curveTo(1.5f, 12.6f, 5.4f, 16.0f, 10.7f, 20.5f)
                lineTo(11.3f, 21.0f)
                lineTo(10.0f, 16.2f)
                lineTo(12.0f, 13.0f)
                lineTo(9.8f, 10.0f)
                lineTo(11.4f, 6.4f)
                close()
            }
            // Right half of the heart
            path(fill = SolidColor(Color.Black)) {
                moveTo(12.9f, 5.2f)
                curveTo(14.1f, 3.8f, 15.8f, 3.0f, 17.5f, 3.0f)
                curveTo(20.6f, 3.0f, 22.5f, 5.4f, 22.5f, 8.5f)
                curveTo(22.5f, 12.6f, 18.6f, 16.0f, 13.3f, 20.5f)
                lineTo(12.7f, 21.0f)
                lineTo(14.0f, 16.2f)
                lineTo(12.0f, 13.0f)
                lineTo(14.2f, 10.0f)
                lineTo(12.6f, 6.4f)
                close()
            }
        }.build()
    }

    val Outline: ImageVector by lazy {
        ImageVector.Builder(
            name = "notava_broken_heart_outline",
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        ).apply {
            path(
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 1.9f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12.0f, 20.5f)
                curveTo(6.2f, 15.6f, 2.5f, 12.3f, 2.5f, 8.4f)
                curveTo(2.5f, 5.6f, 4.7f, 3.5f, 7.3f, 3.5f)
                curveTo(9.1f, 3.5f, 10.8f, 4.5f, 12.0f, 6.0f)
                curveTo(13.2f, 4.5f, 14.9f, 3.5f, 16.7f, 3.5f)
                curveTo(19.3f, 3.5f, 21.5f, 5.6f, 21.5f, 8.4f)
                curveTo(21.5f, 12.3f, 17.8f, 15.6f, 12.0f, 20.5f)
                close()
            }
            path(
                stroke = SolidColor(Color.Black),
                strokeLineWidth = 1.8f,
                strokeLineCap = StrokeCap.Round,
                strokeLineJoin = StrokeJoin.Round,
            ) {
                moveTo(12.0f, 6.2f)
                lineTo(10.3f, 10.0f)
                lineTo(13.4f, 13.0f)
                lineTo(11.3f, 16.5f)
                lineTo(12.0f, 19.6f)
            }
        }.build()
    }
}
