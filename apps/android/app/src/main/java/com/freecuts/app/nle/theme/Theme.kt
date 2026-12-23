package com.freecuts.app.nle.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** Design tokens from the NLE spec (dark studio theme). */
object NleColors {
    val Canvas = Color(0xFF09090B)
    val Timeline = Color(0xFF121215)
    val Panel = Color(0xFF1A1A1F)
    val Pill = Color(0xFF26262E)
    val Border = Color(0xFF2A2A33)
    val Text = Color(0xFFF4F4F6)
    val TextMuted = Color(0xFF8E8E98)
    val Accent = Color(0xFF00D2FF)
    val AccentRed = Color(0xFFFF3B5C)

    // Track tints.
    val TrackVideo = Color(0xFF2B303A)
    val TrackPip = Color(0xFF3B2E58)
    val TrackAudio = Color(0xFF1B433E)
    val TrackText = Color(0xFF523B1E)
    val TrackAdjust = Color(0xFF4A2538)
}

private val NleScheme = darkColorScheme(
    primary = NleColors.Accent,
    onPrimary = Color.Black,
    secondary = NleColors.AccentRed,
    onSecondary = Color.White,
    background = NleColors.Canvas,
    onBackground = NleColors.Text,
    surface = NleColors.Panel,
    onSurface = NleColors.Text,
    surfaceVariant = NleColors.Pill,
    onSurfaceVariant = NleColors.TextMuted,
    outline = NleColors.Border,
    error = NleColors.AccentRed,
    onError = Color.White,
)

@Composable
fun NleTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = NleScheme, content = content)
}
