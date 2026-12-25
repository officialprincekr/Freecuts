package com.freecuts.app.nle.engine

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import com.freecuts.app.nle.model.NleClip
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Scene cut detection (no AI): samples frames through MediaMetadataRetriever
 * and flags samples whose luma differs sharply from the previous sample —
 * a frame-difference heuristic that finds hard cuts in the source footage.
 * Returns timeline frames (relative to [clip]) where cuts were detected.
 */
object SceneDetect {

    suspend fun cuts(
        context: Context,
        uri: Uri,
        clip: NleClip,
        fps: Int,
        threshold: Float = 0.16f,
        sampleSec: Double = 0.5,
    ): List<Int> = withContext(Dispatchers.IO) {
        val retriever = MediaMetadataRetriever()
        try {
            retriever.setDataSource(context, uri)
        } catch (e: Exception) {
            retriever.release()
            return@withContext emptyList()
        }
        try {
            val durationUs = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                ?.toLongOrNull()?.times(1000) ?: return@withContext emptyList()
            if (durationUs <= 0) return@withContext emptyList()
            val stepUs = (sampleSec * 1_000_000).toLong()
            val width = 64
            val height = 36
            var prev: FloatArray? = null
            val result = mutableListOf<Int>()
            var t = stepUs / 2
            while (t < durationUs) {
                val bmp: Bitmap? = try {
                    retriever.getFrameAtTime(t, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
                } catch (e: Exception) {
                    null
                }
                if (bmp != null) {
                    val scaled = Bitmap.createScaledBitmap(bmp, width, height, true)
                    if (scaled !== bmp) bmp.recycle()
                    val pixels = IntArray(width * height)
                    scaled.getPixels(pixels, 0, width, 0, 0, width, height)
                    scaled.recycle()
                    val luma = FloatArray(pixels.size)
                    for (i in pixels.indices) {
                        val p = pixels[i]
                        val r = (p shr 16) and 0xFF
                        val g = (p shr 8) and 0xFF
                        val b = p and 0xFF
                        luma[i] = (r * 299 + g * 587 + b * 114) / 1000f / 255f
                    }
                    val before = prev
                    if (before != null) {
                        var sum = 0f
                        for (i in luma.indices) sum += kotlin.math.abs(luma[i] - before[i])
                        val diff = sum / luma.size
                        if (diff > threshold) {
                            val fileFrame = (t * fps / 1_000_000.0).toInt()
                            val timelineFrame = clip.start + (fileFrame - clip.sourceIn)
                            if (timelineFrame > clip.start && timelineFrame < clip.end) {
                                result.add(timelineFrame)
                            }
                        }
                    }
                    prev = luma
                }
                t += stepUs
            }
            result
        } finally {
            retriever.release()
        }
    }
}
