package com.freecuts.app.nle.engine

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import android.util.LruCache
import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Lightweight downsampled amplitude envelope for the Audio Editor.
 * Decodes on IO and caches at most 32 waveforms so low-RAM devices stay fine.
 */
object AudioWaveform {
    const val BARS = 48
    private val cache = LruCache<String, FloatArray>(32)

    suspend fun envelope(context: Context, path: String): FloatArray = withContext(Dispatchers.IO) {
        cache.get(path)?.let { return@withContext it }
        val peaks = mutableListOf<Float>()
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(context, Uri.parse(path), null)
            var track = -1
            var format: MediaFormat? = null
            for (i in 0 until extractor.trackCount) {
                val f = extractor.getTrackFormat(i)
                if (f.getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true) {
                    track = i
                    format = f
                    break
                }
            }
            if (track >= 0 && format != null) {
                extractor.selectTrack(track)
                val decoder = MediaCodec.createDecoderByType(
                    format.getString(MediaFormat.KEY_MIME) ?: "audio/raw",
                )
                decoder.configure(format, null, null, 0)
                decoder.start()
                val info = MediaCodec.BufferInfo()
                var inputDone = false
                try {
                    while (peaks.size < 4000) {
                        if (!inputDone) {
                            val inIndex = decoder.dequeueInputBuffer(10_000)
                            if (inIndex >= 0) {
                                val buffer = decoder.getInputBuffer(inIndex)
                                val size = if (buffer != null) extractor.readSampleData(buffer, 0) else -1
                                if (size < 0) {
                                    decoder.queueInputBuffer(
                                        inIndex, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM,
                                    )
                                    inputDone = true
                                } else {
                                    decoder.queueInputBuffer(inIndex, 0, size, extractor.sampleTime, 0)
                                    extractor.advance()
                                }
                            }
                        }
                        val outIndex = decoder.dequeueOutputBuffer(info, 10_000)
                        if (outIndex == MediaCodec.INFO_TRY_AGAIN_LATER) continue
                        if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) continue
                        if (outIndex >= 0) {
                            if (info.size > 0) {
                                val buf = decoder.getOutputBuffer(outIndex)
                                if (buf != null) {
                                    var peak = 0f
                                    var i = info.offset
                                    val end = info.offset + info.size - 1
                                    while (i < end) {
                                        val sample = (buf.get(i).toInt() and 0xFF) or
                                            (buf.get(i + 1).toInt() shl 8)
                                        val amp = kotlin.math.abs(sample.toShort().toInt()) / 32768f
                                        if (amp > peak) peak = amp
                                        i += 2
                                    }
                                    peaks.add(peak)
                                }
                            }
                            decoder.releaseOutputBuffer(outIndex, false)
                            if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                        }
                    }
                } finally {
                    decoder.stop()
                    decoder.release()
                }
            }
        } catch (e: Exception) {
            // Unsupported format or unreadable file: show a flat waveform.
        } finally {
            extractor.release()
        }
        val bars = FloatArray(BARS)
        if (peaks.isNotEmpty()) {
            val stride = (peaks.size + BARS - 1) / BARS
            var max = 0f
            for (b in 0 until BARS) {
                val start = b * stride
                val end = minOf(start + stride, peaks.size)
                if (start < end) {
                    var p = 0f
                    for (i in start until end) if (peaks[i] > p) p = peaks[i]
                    bars[b] = p
                    if (p > max) max = p
                }
            }
            if (max > 0f) {
                for (b in 0 until BARS) bars[b] = (bars[b] / max).coerceIn(0.05f, 1f)
            }
        }
        cache.put(path, bars)
        bars
    }
}

/** Draws the cached waveform as vertical bars, coloured by [color]. */
@Composable
fun WaveformView(
    mediaPath: String?,
    color: Color,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val barsState = produceState<FloatArray>(
        initialValue = FloatArray(AudioWaveform.BARS),
        key1 = mediaPath,
    ) {
        value = if (mediaPath == null) {
            FloatArray(AudioWaveform.BARS)
        } else {
            AudioWaveform.envelope(context, mediaPath)
        }
    }
    val bars = barsState
    Canvas(modifier) {
        drawBars(bars.value, color)
    }
}

private fun DrawScope.drawBars(bars: FloatArray, color: Color) {
    if (bars.isEmpty()) return
    val barWidth = (size.width / bars.size).coerceAtLeast(1f)
    val gap = (barWidth * 0.25f)
    for (i in bars.indices) {
        val h = (bars[i] * size.height).coerceAtLeast(2f)
        drawRect(
            color = color,
            topLeft = androidx.compose.ui.geometry.Offset(i * barWidth + gap / 2, (size.height - h) / 2),
            size = Size(barWidth - gap, h),
        )
    }
}
