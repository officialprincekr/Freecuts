package com.freecuts.app.nle.engine

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.util.LruCache

/**
 * First-frame thumbnails, decoded off the UI thread by the caller and
 * cached in an LRU so scrolling the timeline never re-decodes.
 */
object ThumbnailFactory {
    private val cache = LruCache<String, Bitmap>(64)

    fun load(context: Context, uri: String): Bitmap? {
        cache.get(uri)?.let { return it }
        val bitmap = try {
            val retriever = MediaMetadataRetriever()
            try {
                retriever.setDataSource(context, Uri.parse(uri))
                retriever.getFrameAtTime(0, MediaMetadataRetriever.OPTION_CLOSEST_SYNC)
            } finally {
                retriever.release()
            }
        } catch (e: Exception) {
            null
        }
        if (bitmap != null) cache.put(uri, bitmap)
        return bitmap
    }
}
