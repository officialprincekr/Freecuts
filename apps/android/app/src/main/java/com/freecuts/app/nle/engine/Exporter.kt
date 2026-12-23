package com.freecuts.app.nle.engine

import android.content.Context
import android.graphics.SurfaceTexture
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMuxer
import android.net.Uri
import android.view.Surface
import com.freecuts.app.nle.model.NleProject
import com.freecuts.app.nle.model.TrackKind
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Exports the timeline to MP4 through the same GLES pipeline as the preview:
 * every decoded frame is drawn into the MediaCodec encoder's input surface
 * (WYSIWYG) and muxed with MediaMuxer. Runs entirely on one background thread
 * because the GL context lives there.
 */
class Exporter(private val context: Context) {
    data class Result(val path: String, val frames: Int)

    suspend fun export(
        project: NleProject,
        outFile: File,
        width: Int,
        height: Int,
        onProgress: (Float) -> Unit,
    ): Result = withContext(Dispatchers.Default) {
        exportBlocking(project, outFile, width, height, onProgress)
    }

    private fun exportBlocking(
        project: NleProject,
        outFile: File,
        width: Int,
        height: Int,
        onProgress: (Float) -> Unit,
    ): Result {
        val fps = project.fps.coerceAtLeast(1)
        val total = project.durationFrames
        require(total > 0) { "Timeline is empty" }
        outFile.parentFile?.mkdirs()

        val format = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
        format.setInteger(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
        )
        format.setInteger(MediaFormat.KEY_BIT_RATE, 8_000_000)
        format.setInteger(MediaFormat.KEY_FRAME_RATE, fps)
        format.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)

        val encoder = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        encoder.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        val inputSurface = encoder.createInputSurface()
        encoder.start()

        val muxer = MediaMuxer(outFile.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        var trackIndex = -1
        var muxerStarted = false
        val info = MediaCodec.BufferInfo()

        fun drainEncoder(endOfStream: Boolean) {
            if (endOfStream) encoder.signalEndOfInputStream()
            while (true) {
                val outIndex = encoder.dequeueOutputBuffer(info, if (endOfStream) 10_000 else 0)
                if (outIndex == MediaCodec.INFO_TRY_AGAIN_LATER) {
                    if (!endOfStream) return
                } else if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    check(!muxerStarted) { "encoder format changed twice" }
                    trackIndex = muxer.addTrack(encoder.outputFormat)
                    muxer.start()
                    muxerStarted = true
                } else if (outIndex >= 0) {
                    val buffer = encoder.getOutputBuffer(outIndex)
                    if (buffer != null) {
                        if (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                            info.size = 0
                        }
                        if (info.size > 0 && trackIndex >= 0) {
                            buffer.position(info.offset)
                            buffer.limit(info.offset + info.size)
                            muxer.writeSampleData(trackIndex, buffer, info)
                        }
                        encoder.releaseOutputBuffer(outIndex, false)
                    }
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
                }
            }
        }

        val handle = NativeGl.init(inputSurface)
        check(handle != 0L) { "GL init failed" }
        val texture = NativeGl.createTexture(handle)
        val st = SurfaceTexture(texture)
        st.setDefaultBufferSize(width, height)
        val decoderSurface = Surface(st)
        val frameLock = Object()
        var frameAvailable = false
        st.setOnFrameAvailableListener {
            synchronized(frameLock) {
                frameAvailable = true
                frameLock.notifyAll()
            }
        }
        NativeGl.resize(handle, width, height, width, height)

        var lastPtsUs = -1L
        fun awaitAndDraw(timelineFrame: Int) {
            synchronized(frameLock) {
                var waited = 0
                while (!frameAvailable && waited < 200) {
                    frameLock.wait(20)
                    waited++
                }
                frameAvailable = false
            }
            st.updateTexImage()
            val matrix = FloatArray(16)
            st.getTransformMatrix(matrix)
            NativeGl.setTransform(handle, matrix)
            val ptsUs = timelineFrame.toLong() * 1_000_000L / fps
            if (ptsUs <= lastPtsUs) return
            lastPtsUs = ptsUs
            NativeGl.drawToEncoder(handle, texture, ptsUs * 1000)
            drainEncoder(false)
            onProgress((timelineFrame + 1).toFloat() / total)
        }

        fun writeBlack(timelineFrame: Int) {
            val ptsUs = timelineFrame.toLong() * 1_000_000L / fps
            if (ptsUs <= lastPtsUs) return
            lastPtsUs = ptsUs
            NativeGl.clearToEncoder(handle, ptsUs * 1000)
            drainEncoder(false)
            onProgress((timelineFrame + 1).toFloat() / total)
        }

        try {
            val clips = project.tracks
                .filter { it.kind == TrackKind.Main }
                .flatMap { it.clips }
                .sortedBy { it.start }
            var cursor = 0
            var firstPtsUs = -1L
            for (clip in clips) {
                if (cursor >= total) break
                while (cursor < clip.start.coerceAtMost(total)) writeBlack(cursor++)
                if (cursor >= total) break
                val uri = clip.mediaPath?.let(Uri::parse)
                if (uri == null) {
                    cursor = clip.end.coerceAtMost(total)
                    continue
                }
                val clipEnd = clip.end.coerceAtMost(total)
                firstPtsUs = -1L
                decodeInto(
                    uri = uri,
                    surface = decoderSurface,
                    onDecoded = { ptsUs ->
                        if (firstPtsUs < 0) firstPtsUs = ptsUs
                        val frameInClip = ((ptsUs - firstPtsUs) / 1_000_000.0 * fps).toInt()
                        val timelineFrame = clip.start + frameInClip
                        if (timelineFrame in cursor until clipEnd) {
                            while (cursor < timelineFrame) writeBlack(cursor++)
                            awaitAndDraw(timelineFrame)
                            cursor = timelineFrame + 1
                        }
                    },
                    shouldStop = { cursor >= clipEnd },
                )
            }
            while (cursor < total) writeBlack(cursor++)
            drainEncoder(true)
        } finally {
            st.setOnFrameAvailableListener(null)
            decoderSurface.release()
            st.release()
            NativeGl.release(handle)
            inputSurface.release()
            encoder.stop()
            encoder.release()
            if (muxerStarted) muxer.stop()
            muxer.release()
        }
        return Result(outFile.absolutePath, total)
    }

    /** Decodes a media item into [surface], reporting each frame's PTS. */
    private fun decodeInto(
        uri: Uri,
        surface: Surface,
        onDecoded: (ptsUs: Long) -> Unit,
        shouldStop: () -> Boolean,
    ) {
        val extractor = MediaExtractor()
        try {
            extractor.setDataSource(context, uri, null)
        } catch (e: Exception) {
            extractor.release()
            return
        }
        var trackIndex = -1
        var trackFormat: MediaFormat? = null
        for (i in 0 until extractor.trackCount) {
            val f = extractor.getTrackFormat(i)
            if (f.getString(MediaFormat.KEY_MIME)?.startsWith("video/") == true) {
                trackIndex = i
                trackFormat = f
                break
            }
        }
        if (trackIndex < 0 || trackFormat == null) {
            extractor.release()
            return
        }
        extractor.selectTrack(trackIndex)
        val mime = trackFormat.getString(MediaFormat.KEY_MIME) ?: "video/avc"
        val decoder = MediaCodec.createDecoderByType(mime)
        decoder.configure(trackFormat, surface, null, 0)
        decoder.start()
        val info = MediaCodec.BufferInfo()
        var inputDone = false
        try {
            while (!shouldStop()) {
                if (!inputDone) {
                    val inIndex = decoder.dequeueInputBuffer(10_000)
                    if (inIndex >= 0) {
                        val buffer = decoder.getInputBuffer(inIndex)
                        val size = if (buffer != null) extractor.readSampleData(buffer, 0) else -1
                        if (size < 0) {
                            decoder.queueInputBuffer(
                                inIndex,
                                0,
                                0,
                                0,
                                MediaCodec.BUFFER_FLAG_END_OF_STREAM,
                            )
                            inputDone = true
                        } else {
                            decoder.queueInputBuffer(inIndex, 0, size, extractor.sampleTime, 0)
                            extractor.advance()
                        }
                    }
                }
                val outIndex = decoder.dequeueOutputBuffer(info, 10_000)
                if (outIndex >= 0) {
                    val render = info.size > 0
                    decoder.releaseOutputBuffer(outIndex, render)
                    if (render) onDecoded(info.presentationTimeUs)
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
            }
        } finally {
            decoder.stop()
            decoder.release()
            extractor.release()
        }
    }
}
