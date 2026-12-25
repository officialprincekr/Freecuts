package com.freecuts.app.nle.engine

import android.content.Context
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Silence detection for clip audio (Android counterpart of Desktop
 * `silence.ts`): decodes the audio track, scans 50 ms RMS windows and
 * returns silent ranges in file frames (seconds * fps from file start).
 */
object SilenceScan {

    suspend fun ranges(
        context: Context,
        uri: Uri,
        fps: Int,
        threshold: Float = 0.015f,
        minSilenceMs: Int = 300,
        windowMs: Int = 50,
    ): List<Pair<Int, Int>> = withContext(Dispatchers.IO) {
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(context, uri, null)
        } catch (e: Exception) {
            extractor.release()
            return@withContext emptyList()
        }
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
        if (track < 0 || format == null) {
            extractor.release()
            return@withContext emptyList()
        }
        extractor.selectTrack(track)
        val mime = format.getString(MediaFormat.KEY_MIME) ?: "audio/raw"
        val decoder = MediaCodec.createDecoderByType(mime)
        decoder.configure(format, null, null, 0)
        decoder.start()

        var sampleRate = 44100
        var channels = 1
        var windowSamples = (sampleRate * windowMs / 1000).coerceAtLeast(64)
        val silentWindows = mutableListOf<Boolean>()
        var acc = 0.0
        var accCount = 0

        fun flushWindow() {
            if (accCount == 0) return
            val rms = kotlin.math.sqrt(acc / accCount).toFloat()
            silentWindows.add(rms < threshold)
            acc = 0.0
            accCount = 0
        }

        val info = MediaCodec.BufferInfo()
        var inputDone = false
        try {
            while (true) {
                if (!inputDone) {
                    val inIndex = decoder.dequeueInputBuffer(10_000)
                    if (inIndex >= 0) {
                        val buffer = decoder.getInputBuffer(inIndex)
                        val size = if (buffer != null) extractor.readSampleData(buffer, 0) else -1
                        if (size < 0) {
                            decoder.queueInputBuffer(inIndex, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM)
                            inputDone = true
                        } else {
                            decoder.queueInputBuffer(inIndex, 0, size, extractor.sampleTime, 0)
                            extractor.advance()
                        }
                    }
                }
                val outIndex = decoder.dequeueOutputBuffer(info, 10_000)
                if (outIndex == MediaCodec.INFO_TRY_AGAIN_LATER) {
                    if (inputDone) break else continue
                }
                if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    val fmt = decoder.outputFormat
                    sampleRate = fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    channels = fmt.getInteger(MediaFormat.KEY_CHANNEL_COUNT).coerceAtLeast(1)
                    windowSamples = (sampleRate * channels * windowMs / 1000).coerceAtLeast(64)
                    continue
                }
                if (outIndex >= 0 && info.size > 0) {
                    val buf = decoder.getOutputBuffer(outIndex)
                    if (buf != null) {
                        var i = info.offset
                        val end = info.offset + info.size - 1
                        while (i < end) {
                            val raw = (buf.get(i).toInt() and 0xFF) or (buf.get(i + 1).toInt() shl 8)
                            val amp = raw.toShort().toInt() / 32768.0
                            acc += amp * amp
                            accCount++
                            if (accCount >= windowSamples) flushWindow()
                            i += 2
                        }
                    }
                    decoder.releaseOutputBuffer(outIndex, false)
                }
                if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
            }
            flushWindow()
        } catch (e: Exception) {
            // Analysis failure: report no ranges rather than deleting wrongly.
            return@withContext emptyList()
        } finally {
            try { decoder.stop() } catch (e: Exception) { }
            decoder.release()
            extractor.release()
        }

        val minWindows = (minSilenceMs / windowMs).coerceAtLeast(1)
        val padFrames = (0.08 * fps).toInt()
        val result = mutableListOf<Pair<Int, Int>>()
        var w = 0
        while (w < silentWindows.size) {
            if (!silentWindows[w]) {
                w++
                continue
            }
            var end = w
            while (end < silentWindows.size && silentWindows[end]) end++
            if (end - w >= minWindows) {
                val startFrame = (w * windowMs / 1000.0 * fps).toInt() + padFrames
                val endFrame = (end * windowMs / 1000.0 * fps).toInt() - padFrames
                if (endFrame > startFrame) result.add(startFrame to endFrame)
            }
            w = end
        }
        result
    }
}
