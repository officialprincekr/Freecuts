package com.freecuts.app.nle.engine

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.SurfaceTexture
import android.graphics.Typeface
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaExtractor
import android.media.MediaFormat
import android.media.MediaMuxer
import android.net.Uri
import android.view.Surface
import com.freecuts.app.nle.model.NleClip
import com.freecuts.app.nle.model.NleProject
import com.freecuts.app.nle.model.TrackKind
import java.io.File
import java.nio.ByteBuffer
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * Supported audio codec profiles for export.
 * AAC is the default (most compatible with MP4).
 * FLAC/OPUS give Hi-Res quality on devices that support them.
 * SBC/LDAC/LHDC are Bluetooth-only codecs and NOT available for file encoding via MediaCodec.
 */
enum class AudioCodec(val mime: String) {
    AAC(MediaFormat.MIMETYPE_AUDIO_AAC),
    MP3(MediaFormat.MIMETYPE_AUDIO_MPEG),
    FLAC(MediaFormat.MIMETYPE_AUDIO_FLAC),
    OPUS(MediaFormat.MIMETYPE_AUDIO_OPUS),
    VORBIS(MediaFormat.MIMETYPE_AUDIO_VORBIS);

    companion object {
        /** Returns true if the device can actually encode this format. */
        fun isSupported(mime: String): Boolean {
            try {
                MediaCodec.createEncoderByType(mime)
                return true
            } catch (e: Exception) {
                return false
            }
        }

        fun bestAvailable(): AudioCodec {
            return values().firstOrNull { isSupported(it.mime) } ?: AAC
        }
    }
}

/**
 * Audio export quality presets.
 */
data class AudioExportConfig(
    val codec: AudioCodec = AudioCodec.AAC,
    val sampleRate: Int = 44100,        // 44100, 48000, 96000 (Hi-Res)
    val channelCount: Int = 1,           // 1 = mono, 2 = stereo (Hi-Res)
    val bitRate: Int = 128_000,          // 128k, 256k, 320k, 1411k (Hi-Res FLAC)
    val aacProfile: Int = MediaCodecInfo.CodecProfileLevel.AACObjectLC
)

/**
 * Exports the timeline to MP4 through the same GLES pipeline as the preview:
 * every decoded video frame is drawn into the MediaCodec encoder's input surface
 * (WYSIWYG) and muxed with MediaMuxer alongside an audio track in the selected codec.
 * Runs entirely on one background thread because the GL context lives there.
 */
class Exporter(private val context: Context) {
    data class Result(val path: String, val frames: Int)

    suspend fun export(
        project: NleProject,
        outFile: File,
        width: Int,
        height: Int,
        onProgress: (Float) -> Unit,
        audioConfig: AudioExportConfig = AudioExportConfig(),
    ): Result = withContext(Dispatchers.Default) {
        exportBlocking(project, outFile, width, height, onProgress, audioConfig)
    }

    private fun exportBlocking(
        project: NleProject,
        outFile: File,
        width: Int,
        height: Int,
        onProgress: (Float) -> Unit,
        audioConfig: AudioExportConfig,
    ): Result {
        val fps = project.fps.coerceAtLeast(1)
        val total = project.durationFrames
        require(total > 0) { "Timeline is empty" }
        outFile.parentFile?.mkdirs()

        // ---------- Video encoder (AVC, surface input) ----------
        val videoFormat = MediaFormat.createVideoFormat(MediaFormat.MIMETYPE_VIDEO_AVC, width, height)
        videoFormat.setInteger(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
        )
        videoFormat.setInteger(MediaFormat.KEY_BIT_RATE, 8_000_000)
        videoFormat.setInteger(MediaFormat.KEY_FRAME_RATE, fps)
        videoFormat.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)

        val videoEncoder = MediaCodec.createEncoderByType(MediaFormat.MIMETYPE_VIDEO_AVC)
        videoEncoder.configure(videoFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        val videoInputSurface = videoEncoder.createInputSurface()
        videoEncoder.start()

        // ---------- Audio encoder (configurable codec) ----------
        val effectiveCodec = if (AudioCodec.isSupported(audioConfig.codec.mime)) audioConfig.codec else AudioCodec.bestAvailable()
        val audioFormat = MediaFormat.createAudioFormat(effectiveCodec.mime, audioConfig.sampleRate, audioConfig.channelCount)
        when (effectiveCodec) {
            AudioCodec.AAC -> {
                audioFormat.setInteger(MediaFormat.KEY_AAC_PROFILE, audioConfig.aacProfile)
            }
            AudioCodec.FLAC -> {
                // FLAC uses sample rate and bit depth; bit rate is approximate
            }
            AudioCodec.OPUS -> {
                audioFormat.setInteger(MediaFormat.KEY_BIT_RATE, audioConfig.bitRate)
            }
            AudioCodec.MP3, AudioCodec.VORBIS -> {
                audioFormat.setInteger(MediaFormat.KEY_BIT_RATE, audioConfig.bitRate)
            }
        }
        audioFormat.setInteger(MediaFormat.KEY_BIT_RATE, audioConfig.bitRate)
        audioFormat.setInteger(MediaFormat.KEY_CHANNEL_COUNT, audioConfig.channelCount)

        val audioEncoder = MediaCodec.createEncoderByType(effectiveCodec.mime)
        audioEncoder.configure(audioFormat, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
        audioEncoder.start()

        // ---------- Muxer ----------
        val muxer = MediaMuxer(outFile.absolutePath, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
        var videoTrackIndex = -1
        var audioTrackIndex = -1
        var muxerStarted = false
        val videoInfo = MediaCodec.BufferInfo()
        val audioInfo = MediaCodec.BufferInfo()

        fun maybeStartMuxer() {
            if (!muxerStarted && videoTrackIndex >= 0 && audioTrackIndex >= 0) {
                muxer.start()
                muxerStarted = true
            }
        }

        /** Fade shaping: linear identity, equal-power sine, smooth S-curve. */
        fun shapeFade(t: Float, shape: String): Float = when (shape) {
            "equal" -> kotlin.math.sin((t.coerceIn(0f, 1f) * (Math.PI / 2.0)).toFloat())
            "smooth" -> {
                val c = t.coerceIn(0f, 1f)
                c * c * (3f - 2f * c)
            }
            else -> t.coerceIn(0f, 1f)
        }

        /** Scales signed 16-bit little-endian PCM samples in place. */
        fun applyPcmGain(buf: ByteBuffer, offset: Int, size: Int, gain: Float) {
            if (gain == 0f) {
                for (i in offset until offset + size) buf.put(i, 0)
                return
            }
            var i = offset
            val end = offset + size
            while (i + 1 < end) {
                val raw = (buf.get(i).toInt() and 0xFF) or (buf.get(i + 1).toInt() shl 8)
                val scaled = (raw * gain).toInt().coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt())
                buf.put(i, (scaled and 0xFF).toByte())
                buf.put(i + 1, ((scaled shr 8) and 0xFF).toByte())
                i += 2
            }
        }

        fun drainVideoEncoder(endOfStream: Boolean) {
            if (endOfStream) videoEncoder.signalEndOfInputStream()
            while (true) {
                val outIndex = videoEncoder.dequeueOutputBuffer(
                    videoInfo,
                    if (endOfStream) 10_000 else 0,
                )
                if (outIndex == MediaCodec.INFO_TRY_AGAIN_LATER) {
                    if (!endOfStream) return
                } else if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    check(!muxerStarted || videoTrackIndex >= 0) { "video format changed twice" }
                    videoTrackIndex = muxer.addTrack(videoEncoder.outputFormat)
                    maybeStartMuxer()
                } else if (outIndex >= 0) {
                    val buffer = videoEncoder.getOutputBuffer(outIndex)
                    if (buffer != null) {
                        if (videoInfo.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) {
                            videoInfo.size = 0
                        }
                        if (videoInfo.size > 0 && videoTrackIndex >= 0 && muxerStarted) {
                            buffer.position(videoInfo.offset)
                            buffer.limit(videoInfo.offset + videoInfo.size)
                            muxer.writeSampleData(videoTrackIndex, buffer, videoInfo)
                        }
                        videoEncoder.releaseOutputBuffer(outIndex, false)
                    }
                    if (videoInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
                }
            }
        }

        fun drainAudioEncoder(endOfStream: Boolean) {
            if (endOfStream) audioEncoder.signalEndOfInputStream()
            while (true) {
                val outIndex = audioEncoder.dequeueOutputBuffer(
                    audioInfo,
                    if (endOfStream) 10_000 else 0,
                )
                if (outIndex == MediaCodec.INFO_TRY_AGAIN_LATER) {
                    if (!endOfStream) return
                } else if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                    check(!muxerStarted || audioTrackIndex >= 0) { "audio format changed twice" }
                    audioTrackIndex = muxer.addTrack(audioEncoder.outputFormat)
                    maybeStartMuxer()
                } else if (outIndex >= 0) {
                    val buffer = audioEncoder.getOutputBuffer(outIndex)
                    if (buffer != null) {
                        if (audioInfo.size > 0 && audioTrackIndex >= 0 && muxerStarted) {
                            buffer.position(audioInfo.offset)
                            buffer.limit(audioInfo.offset + audioInfo.size)
                            muxer.writeSampleData(audioTrackIndex, buffer, audioInfo)
                        }
                        audioEncoder.releaseOutputBuffer(outIndex, false)
                    }
                    if (audioInfo.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) return
                }
            }
        }

        fun feedAudioEncoder(byteBuffer: ByteBuffer, presentationTimeUs: Long) {
            while (byteBuffer.remaining() > 0) {
                val inIndex = audioEncoder.dequeueInputBuffer(10_000)
                if (inIndex < 0) break
                val inputBuf = audioEncoder.getInputBuffer(inIndex) ?: break
                val copy = minOf(byteBuffer.remaining(), inputBuf.remaining())
                val chunk = ByteArray(copy)
                byteBuffer.get(chunk, 0, copy)
                inputBuf.put(chunk)
                audioEncoder.queueInputBuffer(inIndex, 0, copy, presentationTimeUs, 0)
            }
        }

        // ---------- GL render context for video frames ----------
        val handle = NativeGl.init(videoInputSurface)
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

        var lastVideoPtsUs = -1L

        // Composite caches: text bitmap textures + the live PiP decoder.
        val textTextures = mutableMapOf<String, Int>()
        var pipDecoder: PipDecoder? = null
        var pipClipId: String? = null

        fun textTextureFor(clip: NleClip): Int {
            textTextures[clip.id]?.let { return it }
            val text = clip.text ?: return 0
            val w = 1024
            val h = 256
            val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(bmp)
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                color = if (clip.textColorArgb != -1) clip.textColorArgb else android.graphics.Color.WHITE
                textSize = if (clip.textSizeSp > 0f) (clip.textSizeSp * 2.2f).coerceIn(18f, 220f) else 56f
                typeface = Typeface.DEFAULT_BOLD
                textAlign = Paint.Align.CENTER
                setShadowLayer(6f, 0f, 2f, android.graphics.Color.BLACK)
            }
            while (paint.measureText(text) > w - 64f && paint.textSize > 18f) {
                paint.textSize *= 0.9f
            }
            canvas.drawText(text, w / 2f, h * 0.62f, paint)
            val pixels = IntArray(w * h)
            bmp.getPixels(pixels, 0, w, 0, 0, w, h)
            val bytes = ByteArray(w * h * 4)
            for (i in pixels.indices) {
                val p = pixels[i]
                bytes[i * 4] = ((p shr 16) and 0xFF).toByte()
                bytes[i * 4 + 1] = ((p shr 8) and 0xFF).toByte()
                bytes[i * 4 + 2] = (p and 0xFF).toByte()
                bytes[i * 4 + 3] = ((p ushr 24) and 0xFF).toByte()
            }
            bmp.recycle()
            val tex = NativeGl.uploadRgba(handle, w, h, bytes)
            if (tex != 0) textTextures[clip.id] = tex
            return tex
        }

        fun drawOverlays(timelineFrame: Int) {
            // Picture-in-picture (top-right), decoded step-wise alongside Main.
            val pip = project.tracks
                .filter { it.kind == TrackKind.Pip }
                .flatMap { it.clips }
                .firstOrNull { timelineFrame in it.start until it.end && it.mediaPath != null }
            if (pip != null && pip.mediaPath != null) {
                try {
                    if (pipClipId != pip.id) {
                        pipDecoder?.close()
                        pipDecoder = PipDecoder(context, handle, Uri.parse(pip.mediaPath!!), pip.sourceIn * 1_000_000L / fps)
                        pipClipId = pip.id
                    }
                    val rel = timelineFrame - pip.start
                    val srcFrame = pip.sourceIn + (rel * pip.speedMilli / 1000)
                    val targetUs = srcFrame.toLong() * 1_000_000L / fps
                    val dec = pipDecoder
                    if (dec != null) {
                        dec.pumpUntil(targetUs)
                        if (dec.hasFrame) {
                            dec.surfaceTexture.updateTexImage()
                            val m = FloatArray(16)
                            dec.surfaceTexture.getTransformMatrix(m)
                            NativeGl.setTransform(handle, m)
                            NativeGl.drawOverlay(handle, dec.texture, 0.52f, 0.52f, 0.44f, 0.25f, 1f, 1)
                        }
                    }
                } catch (e: Exception) {
                    // PiP is best-effort: a failed overlay never blocks export.
                }
            }
            // Text clips (bottom-centre).
            val texts = project.tracks
                .filter { it.kind == TrackKind.Text }
                .flatMap { it.clips }
                .filter { timelineFrame in it.start until it.end && !it.text.isNullOrBlank() }
            for (tc in texts) {
                try {
                    val tex = textTextureFor(tc)
                    if (tex != 0) {
                        NativeGl.drawOverlay(handle, tex, 0f, -0.60f, 0.85f, 0.28f, 1f, 0)
                    }
                } catch (e: Exception) {
                    // Skip a broken text overlay, keep exporting.
                }
            }
        }

        fun awaitAndDraw(timelineFrame: Int, clip: NleClip, updateTexture: Boolean = true) {
            if (updateTexture) {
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
            }
            // An active Adjust-track clip overrides the base clip's grading.
            val adjClip = project.tracks
                .firstOrNull { it.kind == TrackKind.Adjust }
                ?.clips?.firstOrNull { timelineFrame in it.start until it.end }
            NativeGl.setAdjustments(
                handle,
                adjClip?.brightness ?: clip.brightness,
                adjClip?.contrast ?: clip.contrast,
                adjClip?.saturation ?: clip.saturation,
                adjClip?.rotation ?: clip.rotation,
            )
            NativeGl.setClipEffects(handle, clip)
            NativeGl.setWheels(
                handle,
                adjClip?.lift ?: clip.lift,
                adjClip?.gammaWheel ?: clip.gammaWheel,
                adjClip?.gainWheel ?: clip.gainWheel,
                adjClip?.toneCurve ?: clip.toneCurve,
            )
            val ptsUs = timelineFrame.toLong() * 1_000_000L / fps
            if (ptsUs <= lastVideoPtsUs) return
            lastVideoPtsUs = ptsUs
            NativeGl.drawOnly(handle, texture)
            drawOverlays(timelineFrame)
            NativeGl.finishFrame(handle, ptsUs * 1000)
            drainVideoEncoder(false)
            onProgress((timelineFrame + 1).toFloat() / total)
        }

        fun writeBlack(timelineFrame: Int) {
            val ptsUs = timelineFrame.toLong() * 1_000_000L / fps
            if (ptsUs <= lastVideoPtsUs) return
            lastVideoPtsUs = ptsUs
            NativeGl.setAdjustments(handle, 0f, 1f, 1f, 0)
            NativeGl.setClipEffects(handle, null)
            NativeGl.clearToEncoder(handle, ptsUs * 1000)
            drainVideoEncoder(false)
            onProgress((timelineFrame + 1).toFloat() / total)
        }

        /** Recursively expands compound (nested) clips into playable clips. */
        fun expandClips(clips: List<NleClip>, depth: Int = 0): List<NleClip> {
            if (depth > 4) return clips
            return clips.flatMap { clip ->
                val innerTracks = clip.nestedId?.let { project.nestedTimelines[it] }
                if (innerTracks == null) {
                    listOf(clip)
                } else {
                    val shifted = innerTracks.flatMap { track ->
                        track.clips.map { inner ->
                            inner.copy(
                                start = clip.start + inner.start,
                                sourceIn = inner.sourceIn,
                                volume = inner.volume * clip.volume,
                            )
                        }
                    }
                    expandClips(shifted, depth + 1)
                }
            }
        }

        // ---------- Decode + encode audio for a clip (gain + fades) ----------
        /** First pass for loudness normalize: peak sample magnitude (0..1). */
        fun measurePeak(uri: Uri, clip: NleClip): Float {
            val extractor = MediaExtractor()
            try {
                extractor.setDataSource(context, uri, null)
            } catch (e: Exception) {
                extractor.release()
                return 0f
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
                return 0f
            }
            extractor.selectTrack(track)
            val srcStartUs = clip.sourceIn * 1_000_000L / fps
            if (srcStartUs > 0) extractor.seekTo(srcStartUs, 0 /* SEEK_TO_PREVIOUS_SYNC_FRAME */)
            val mime = format.getString(MediaFormat.KEY_MIME) ?: "audio/raw"
            val decoder = MediaCodec.createDecoderByType(mime)
            decoder.configure(format, null, null, 0)
            decoder.start()
            val info = MediaCodec.BufferInfo()
            var inputDone = false
            var peak = 0f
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
                    if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) continue
                    if (outIndex >= 0 && info.size > 0) {
                        val buf = decoder.getOutputBuffer(outIndex)
                        if (buf != null) {
                            var i = info.offset
                            val end = info.offset + info.size - 1
                            while (i < end) {
                                val raw = (buf.get(i).toInt() and 0xFF) or (buf.get(i + 1).toInt() shl 8)
                                val amp = kotlin.math.abs(raw.toShort().toInt()) / 32768f
                                if (amp > peak) peak = amp
                                i += 2
                            }
                        }
                        decoder.releaseOutputBuffer(outIndex, false)
                    }
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
            } catch (e: Exception) {
                // Peak unknown: export without normalization gain.
            } finally {
                try { decoder.stop() } catch (e: Exception) { }
                decoder.release()
                extractor.release()
            }
            return peak
        }

        fun decodeAndEncodeAudio(uri: Uri, clip: NleClip, gainScale: Float = 1f) {
            val extractor = MediaExtractor()
            try {
                extractor.setDataSource(context, uri, null)
            } catch (e: Exception) {
                extractor.release()
                return
            }
            // Find audio track
            var audioTrack = -1
            var audioTrackFormat: MediaFormat? = null
            for (i in 0 until extractor.trackCount) {
                val f = extractor.getTrackFormat(i)
                if (f.getString(MediaFormat.KEY_MIME)?.startsWith("audio/") == true) {
                    audioTrack = i
                    audioTrackFormat = f
                    break
                }
            }
            if (audioTrack < 0 || audioTrackFormat == null) {
                extractor.release()
                return
            }
            extractor.selectTrack(audioTrack)
            val srcStartUs = clip.sourceIn * 1_000_000L / fps
            if (srcStartUs > 0) {
                extractor.seekTo(srcStartUs, 0 /* SEEK_TO_PREVIOUS_SYNC_FRAME */)
            }
            val mime = audioTrackFormat.getString(MediaFormat.KEY_MIME) ?: "audio/raw"
            val decoder = MediaCodec.createDecoderByType(mime)
            decoder.configure(audioTrackFormat, null, null, 0)
            decoder.start()
            val fadeInUs = clip.fadeInFrames * 1_000_000L / fps
            val fadeOutUs = clip.fadeOutFrames * 1_000_000L / fps
            val clipDurationUs = clip.duration * 1_000_000L / fps
            val clipStartUs = clip.start * 1_000_000L / fps
            // Timeline windows where other audio plays (for ducking this clip).
            val duckWindows = if (clip.ducking) {
                project.tracks.filter { !it.muted }
                    .flatMap { it.clips }
                    .filter { it.id != clip.id && it.mediaPath != null }
                    .map { (it.start * 1_000_000L / fps) to ((it.start + it.duration) * 1_000_000L / fps) }
            } else {
                emptyList()
            }
            var firstPtsUs = -1L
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
                    if (outIndex >= 0 && info.size > 0) {
                        val buf = decoder.getOutputBuffer(outIndex)
                        if (buf != null) {
                            if (firstPtsUs < 0) firstPtsUs = info.presentationTimeUs
                            val elapsedUs = (info.presentationTimeUs - srcStartUs).coerceAtLeast(0)
                            val fadeIn = shapeFade(
                                if (fadeInUs > 0) (elapsedUs.toFloat() / fadeInUs).coerceIn(0f, 1f) else 1f,
                                clip.fadeCurve,
                            )
                            val remainingUs = (clipDurationUs - elapsedUs).coerceAtLeast(0)
                            val fadeOut = shapeFade(
                                if (fadeOutUs > 0) (remainingUs.toFloat() / fadeOutUs).coerceIn(0f, 1f) else 1f,
                                clip.fadeCurve,
                            )
                            var gain = clip.volume * minOf(fadeIn, fadeOut) * gainScale
                            if (clip.ducking) {
                                val absUs = clipStartUs + elapsedUs
                                val ducked = duckWindows.any { absUs in it.first until it.second }
                                if (ducked) gain *= clip.duckDepth.coerceIn(0f, 1f)
                            }
                            if (gain != 1f) applyPcmGain(buf, info.offset, info.size, gain)
                            buf.position(info.offset)
                            buf.limit(info.offset + info.size)
                            val ptsUs = (clipStartUs + elapsedUs).coerceAtMost(
                                (total - 1).toLong() * 1_000_000L / fps,
                            )
                            feedAudioEncoder(buf, ptsUs)
                        }
                        decoder.releaseOutputBuffer(outIndex, false)
                    }
                    if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) break
                }
            } finally {
                decoder.stop()
                decoder.release()
                extractor.release()
            }
        }

        try {
            val clips = expandClips(
                project.tracks
                    .filter { it.kind == TrackKind.Main }
                    .flatMap { it.clips },
            ).sortedBy { it.start }
            var cursor = 0
            var firstPtsUs = -1L
            for (clip in clips) {
                if (cursor >= total) break
                // Black frames before clip start
                while (cursor < clip.start.coerceAtMost(total)) writeBlack(cursor++)
                if (cursor >= total) break
                val uri = clip.mediaPath?.let(Uri::parse)
                if (uri == null) {
                    cursor = clip.end.coerceAtMost(total)
                    continue
                }
                val clipEnd = clip.end.coerceAtMost(total)
                firstPtsUs = -1L
                val rampMap = rampSourceMap(clip)
                var rampNext = 0
                val clipSrcStartUs = clip.sourceIn * 1_000_000L / fps
                decodeInto(
                    uri = uri,
                    surface = decoderSurface,
                    startUs = clipSrcStartUs,
                    onDecoded = { ptsUs ->
                        if (firstPtsUs < 0) firstPtsUs = ptsUs
                        val frameInClip = ((ptsUs - clipSrcStartUs) / 1_000_000.0 * fps).toInt()
                        if (rampMap == null) {
                            val timelineFrame = clip.start + frameInClip
                            if (timelineFrame in cursor until clipEnd) {
                                while (cursor < timelineFrame) writeBlack(cursor++)
                                awaitAndDraw(timelineFrame, clip)
                                cursor = timelineFrame + 1
                            }
                        } else {
                            // Speed ramp: each decoded source frame fills every
                            // output frame mapped to it (duplicates redraw the
                            // held texture; skipped sources draw the nearest).
                            var frameDrawn = false
                            while (rampNext < rampMap.size && rampMap[rampNext] <= frameInClip) {
                                val timelineFrame = clip.start + rampNext
                                rampNext++
                                if (timelineFrame in cursor until clipEnd) {
                                    while (cursor < timelineFrame) writeBlack(cursor++)
                                    awaitAndDraw(timelineFrame, clip, updateTexture = !frameDrawn)
                                    frameDrawn = true
                                    cursor = timelineFrame + 1
                                }
                            }
                        }
                    },
                    shouldStop = { cursor >= clipEnd },
                )
            }
            // Audio from every unmuted clip (including Audio / Overlay tracks),
            // with per-clip gain and fade envelopes from the Audio Editor.
            val audioClips = expandClips(
                project.tracks
                    .filter { !it.muted && it.kind != TrackKind.Text && it.kind != TrackKind.Adjust }
                    .flatMap { it.clips },
            )
                .filter { it.mediaPath != null && it.start < total }
                .sortedBy { it.start }
            for (clip in audioClips) {
                val uri = Uri.parse(clip.mediaPath!!)
                val gainScale = if (clip.normalizeLoudness) {
                    val peak = measurePeak(uri, clip)
                    if (peak > 0.001f) (0.99f / peak).coerceAtMost(4f) else 1f
                } else {
                    1f
                }
                decodeAndEncodeAudio(uri, clip, gainScale)
            }
            // Remaining black frames
            while (cursor < total) writeBlack(cursor++)
            // Finalize encoders
            drainVideoEncoder(true)
            drainAudioEncoder(true)
            if (muxerStarted) muxer.stop()
        } finally {
            try {
                pipDecoder?.close()
                for ((_, tex) in textTextures) NativeGl.deleteTexture(handle, tex)
            } catch (e: Exception) {
                // Texture cleanup is best-effort.
            }
            st.setOnFrameAvailableListener(null)
            decoderSurface.release()
            st.release()
            NativeGl.release(handle)
            videoInputSurface.release()
            videoEncoder.stop()
            videoEncoder.release()
            audioEncoder.stop()
            audioEncoder.release()
            muxer.release()
        }
        return Result(outFile.absolutePath, total)
    }

    /**
     * For each output frame of [clip], the source frame it should show,
     * integrating the speed-ramp curve (points: clip-local frame -> milli).
     * Returns null when the clip has no ramp (constant speed path).
     */
    private fun rampSourceMap(clip: NleClip): IntArray? {
        if (clip.duration <= 0) return null
        // Freeze: hold one source frame for the whole clip (duplicates redraw it).
        clip.freezeFrame?.let { frozen ->
            val rel = (frozen - clip.sourceIn).coerceAtLeast(0)
            return IntArray(clip.duration) { rel }
        }
        // Constant speed (no ramp): source advances speedMilli/1000 per output frame.
        val points = clip.speedRamp
        if (points.isEmpty()) {
            if (clip.speedMilli == 1000) return null
            val ratio = clip.speedMilli.coerceAtLeast(1) / 1000.0
            return IntArray(clip.duration) { o -> (o * ratio).toInt() }
        }
        val sorted = points.sortedBy { it.frame }
        fun speedAt(frame: Int): Double {
            val first = sorted.first()
            val last = sorted.last()
            if (frame <= first.frame) return first.speedMilli.coerceAtLeast(1).toDouble()
            if (frame >= last.frame) return last.speedMilli.coerceAtLeast(1).toDouble()
            for (i in 0 until sorted.size - 1) {
                val a = sorted[i]
                val b = sorted[i + 1]
                if (frame in a.frame..b.frame) {
                    val span = (b.frame - a.frame).coerceAtLeast(1).toDouble()
                    val t = (frame - a.frame) / span
                    return a.speedMilli + (b.speedMilli - a.speedMilli) * t
                }
            }
            return 1000.0
        }
        val map = IntArray(clip.duration)
        var src = 0.0
        for (o in 0 until clip.duration) {
            map[o] = src.toInt()
            src += speedAt(o) / 1000.0
        }
        return map
    }

    /** Decodes a media item's video track into [surface], reporting each frame's PTS. */
    private fun decodeInto(
        uri: Uri,
        surface: Surface,
        onDecoded: (ptsUs: Long) -> Unit,
        shouldStop: () -> Boolean,
        startUs: Long = 0,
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
        if (startUs > 0) {
            extractor.seekTo(startUs, 0 /* SEEK_TO_PREVIOUS_SYNC_FRAME */)
        }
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

/**
 * Step-wise PiP decoder: decodes a PiP clip's video into its own
 * SurfaceTexture on demand, so the exporter can overlay the frame that
 * matches the current output frame. Best-effort (checkpoint failures are
 * swallowed by the caller).
 */
private class PipDecoder(
    context: Context,
    private val handle: Long,
    uri: Uri,
    startUs: Long,
) {
    val texture: Int = NativeGl.createTexture(handle)
    val surfaceTexture: SurfaceTexture = SurfaceTexture(texture)
    private val surface: Surface = Surface(surfaceTexture)
    private val extractor = MediaExtractor()
    private val decoder: MediaCodec
    private var inputDone = false
    private var ended = false
    private val info = MediaCodec.BufferInfo()

    var hasFrame = false
        private set
    private var lastPtsUs = -1L

    init {
        extractor.setDataSource(context, uri, null)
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
        require(trackIndex >= 0 && trackFormat != null) { "no video track" }
        extractor.selectTrack(trackIndex)
        if (startUs > 0) {
            extractor.seekTo(startUs, 0 /* SEEK_TO_PREVIOUS_SYNC_FRAME */)
        }
        val mime = trackFormat!!.getString(MediaFormat.KEY_MIME) ?: "video/avc"
        decoder = MediaCodec.createDecoderByType(mime)
        decoder.configure(trackFormat, surface, null, 0)
        decoder.start()
    }

    /** Decodes forward until a frame at or past [targetUs] has been rendered. */
    fun pumpUntil(targetUs: Long) {
        if (ended) return
        var guard = 0
        while (guard++ < 120) {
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
            if (outIndex >= 0) {
                val render = info.size > 0
                decoder.releaseOutputBuffer(outIndex, render)
                if (render) {
                    hasFrame = true
                    lastPtsUs = info.presentationTimeUs
                    if (lastPtsUs >= targetUs) break
                }
                if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) {
                    ended = true
                    break
                }
            }
        }
    }

    fun close() {
        try { decoder.stop() } catch (e: Exception) { }
        try { decoder.release() } catch (e: Exception) { }
        try { extractor.release() } catch (e: Exception) { }
        try { surface.release() } catch (e: Exception) { }
        try { surfaceTexture.release() } catch (e: Exception) { }
        try { NativeGl.deleteTexture(handle, texture) } catch (e: Exception) { }
    }
}