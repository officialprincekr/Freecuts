package com.freecuts.app.nle.engine

import android.content.Context
import android.graphics.SurfaceTexture
import android.media.MediaCodec
import android.media.MediaExtractor
import android.media.MediaFormat
import android.net.Uri
import android.util.Log
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView

/**
 * GLES video preview: MediaExtractor -> MediaCodec decoder -> SurfaceTexture
 * (OES) -> native GL renderer -> this SurfaceView. All decode/render work
 * happens on a dedicated render thread.
 */
class GlPreviewView(context: Context) : SurfaceView(context), SurfaceHolder.Callback {
    private var thread: RenderThread? = null
    private var pendingUri: Uri? = null
    @Volatile private var adjustments = floatArrayOf(0f, 1f, 1f, 0f)
    @Volatile private var fxChroma = false
    @Volatile private var fxR = 0f
    @Volatile private var fxG = 1f
    @Volatile private var fxB = 0f
    @Volatile private var fxTolerance = 0.35f
    @Volatile private var fxFilter = 0
    @Volatile private var fxStabilize = false
    @Volatile private var fxVibrance = 0f
    @Volatile private var fxTemperature = 0f
    @Volatile private var fxLift = 0f
    @Volatile private var fxGamma = 0f
    @Volatile private var fxGain = 0f
    @Volatile private var fxCurve = 0f
    var onError: ((String) -> Unit)? = null

    init {
        holder.addCallback(this)
    }

    /** Shows this media (null clears the preview). */
    fun setMedia(uri: Uri?) {
        pendingUri = uri
        thread?.setMedia(uri)
    }

    fun setPlaying(playing: Boolean) {
        thread?.setPlaying(playing)
    }

    /** Live brightness/contrast/saturation/rotation for the current clip. */
    fun setAdjustments(brightness: Float, contrast: Float, saturation: Float, rotationDeg: Int) {
        adjustments = floatArrayOf(brightness, contrast, saturation, rotationDeg.toFloat())
        thread?.setAdjustments(brightness, contrast, saturation, rotationDeg)
    }

    /** Live chroma key / LUT look / stabilization for the current clip. */
    fun setEffects(chromaEnabled: Boolean, keyR: Float, keyG: Float, keyB: Float, tolerance: Float, filter: Int, stabilize: Boolean, vibrance: Float = 0f, temperature: Float = 0f) {
        fxChroma = chromaEnabled
        fxR = keyR
        fxG = keyG
        fxB = keyB
        fxTolerance = tolerance
        fxFilter = filter
        fxStabilize = stabilize
        fxVibrance = vibrance
        fxTemperature = temperature
        thread?.setEffects(chromaEnabled, keyR, keyG, keyB, tolerance, filter, stabilize, vibrance, temperature)
    }

    /** Live color wheels + tone curve for the current clip. */
    fun setWheels(lift: Float, gamma: Float, gain: Float, curve: Float) {
        fxLift = lift
        fxGamma = gamma
        fxGain = gain
        fxCurve = curve
        thread?.setWheels(lift, gamma, gain, curve)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val t = RenderThread(holder.surface, context.applicationContext)
        t.onError = { message -> post { onError?.invoke(message) } }
        thread = t
        val a = adjustments
        t.setAdjustments(a[0], a[1], a[2], a[3].toInt())
        t.setEffects(fxChroma, fxR, fxG, fxB, fxTolerance, fxFilter, fxStabilize, fxVibrance, fxTemperature)
        t.setWheels(fxLift, fxGamma, fxGain, fxCurve)
        pendingUri?.let(t::setMedia)
        t.start()
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        thread?.setSurfaceSize(width, height)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        thread?.shutdown()
        thread = null
    }

    private class RenderThread(
        private val surface: Surface,
        private val context: Context,
    ) : Thread("FreeCutsGlRender") {
        var onError: ((String) -> Unit)? = null

        private val lock = Object()
        @Volatile private var running = true
        private var mediaUri: Uri? = null
        private var playing = true
        private var surfaceWidth = 0
        private var surfaceHeight = 0
        private var frameAvailable = false
        @Volatile private var brightness = 0f
        @Volatile private var contrast = 1f
        @Volatile private var saturation = 1f
        @Volatile private var rotationDeg = 0
        @Volatile private var chromaEnabled = false
        @Volatile private var keyR = 0f
        @Volatile private var keyG = 1f
        @Volatile private var keyB = 0f
        @Volatile private var chromaTolerance = 0.35f
        @Volatile private var filterCode = 0
        @Volatile private var stabilize = false
        @Volatile private var vibrance = 0f
        @Volatile private var temperature = 0f
        @Volatile private var lift = 0f
        @Volatile private var gammaW = 0f
        @Volatile private var gainW = 0f
        @Volatile private var curve = 0f

        override fun run() {
            val handle = NativeGl.init(surface)
            if (handle == 0L) {
                onError?.invoke("GL init failed")
                return
            }
            val texture = NativeGl.createTexture(handle)
            val st = SurfaceTexture(texture)
            st.setOnFrameAvailableListener {
                synchronized(lock) {
                    frameAvailable = true
                    lock.notifyAll()
                }
            }
            try {
                while (running) {
                    val uri = synchronized(lock) { mediaUri }
                    if (uri == null) {
                        synchronized(lock) { lock.wait(100) }
                        continue
                    }
                    playLoop(handle, texture, st, uri)
                }
            } catch (e: InterruptedException) {
                Thread.currentThread().interrupt()
            } catch (e: Exception) {
                Log.e("GlPreview", "render loop failed", e)
                onError?.invoke(e.message ?: "preview failed")
            } finally {
                st.release()
                NativeGl.release(handle)
            }
        }

        fun setMedia(uri: Uri?) {
            synchronized(lock) {
                mediaUri = uri
                lock.notifyAll()
            }
        }

        fun setPlaying(value: Boolean) {
            synchronized(lock) {
                playing = value
                lock.notifyAll()
            }
        }

        fun setAdjustments(b: Float, c: Float, s: Float, rotation: Int) {
            brightness = b
            contrast = c
            saturation = s
            rotationDeg = rotation
        }

        fun setEffects(enabled: Boolean, r: Float, g: Float, b: Float, tolerance: Float, filter: Int, stab: Boolean, vib: Float = 0f, temp: Float = 0f) {
            chromaEnabled = enabled
            keyR = r
            keyG = g
            keyB = b
            chromaTolerance = tolerance
            filterCode = filter
            stabilize = stab
            vibrance = vib
            temperature = temp
        }

        fun setWheels(liftV: Float, gammaV: Float, gainV: Float, curveV: Float) {
            lift = liftV
            gammaW = gammaV
            gainW = gainV
            curve = curveV
        }

        fun setSurfaceSize(width: Int, height: Int) {
            synchronized(lock) {
                surfaceWidth = width
                surfaceHeight = height
            }
        }

        fun shutdown() {
            running = false
            synchronized(lock) { lock.notifyAll() }
            try {
                join(3000)
            } catch (e: InterruptedException) {
                Thread.currentThread().interrupt()
            }
        }

        private fun isCurrent(uri: Uri) = running && synchronized(lock) { mediaUri == uri }

        /** Decodes one media item, looping, until it is replaced or stopped. */
        private fun playLoop(handle: Long, texture: Int, st: SurfaceTexture, uri: Uri) {
            val extractor = MediaExtractor()
            try {
                extractor.setDataSource(context, uri, null)
            } catch (e: Exception) {
                onError?.invoke("Cannot open media: ${e.message}")
                extractor.release()
                return
            }
            var videoTrack = -1
            var format: MediaFormat? = null
            for (i in 0 until extractor.trackCount) {
                val f = extractor.getTrackFormat(i)
                if (f.getString(MediaFormat.KEY_MIME)?.startsWith("video/") == true) {
                    videoTrack = i
                    format = f
                    break
                }
            }
            if (videoTrack < 0 || format == null) {
                onError?.invoke("No video track in this file")
                extractor.release()
                return
            }
            extractor.selectTrack(videoTrack)
            val videoWidth = format.getInteger(MediaFormat.KEY_WIDTH)
            val videoHeight = format.getInteger(MediaFormat.KEY_HEIGHT)
            val mime = format.getString(MediaFormat.KEY_MIME) ?: "video/avc"

            val decoder = MediaCodec.createDecoderByType(mime)
            decoder.configure(format, Surface(st), null, 0)
            decoder.start()
            st.setDefaultBufferSize(videoWidth, videoHeight)
            synchronized(lock) {
                if (surfaceWidth > 0 && surfaceHeight > 0) {
                    NativeGl.resize(handle, videoWidth, videoHeight, surfaceWidth, surfaceHeight)
                }
            }

            val info = MediaCodec.BufferInfo()
            var firstPts = -1L
            var startNanos = 0L
            var inputDone = false
            try {
                while (isCurrent(uri)) {
                    while (!synchronized(lock) { playing } && isCurrent(uri)) {
                        synchronized(lock) { lock.wait(50) }
                    }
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
                        if (render) {
                            if (firstPts < 0) {
                                firstPts = info.presentationTimeUs
                                startNanos = System.nanoTime()
                            }
                            // Pace to the media clock.
                            val dueNanos = startNanos + (info.presentationTimeUs - firstPts) * 1000
                            val waitMs = (dueNanos - System.nanoTime()) / 1_000_000
                            if (waitMs in 1..40) Thread.sleep(waitMs)
                        }
                        decoder.releaseOutputBuffer(outIndex, render)
                        if (render) drawFrame(handle, texture, st)
                        if (info.flags and MediaCodec.BUFFER_FLAG_END_OF_STREAM != 0) {
                            // Loop back to the start.
                            extractor.seekTo(0, MediaExtractor.SEEK_TO_CLOSEST_SYNC)
                            decoder.flush()
                            inputDone = false
                            firstPts = -1L
                        }
                    }
                }
            } finally {
                decoder.stop()
                decoder.release()
                extractor.release()
            }
        }

        private fun drawFrame(handle: Long, texture: Int, st: SurfaceTexture) {
            synchronized(lock) {
                var waited = 0
                while (!frameAvailable && running && waited < 100) {
                    lock.wait(20)
                    waited++
                }
                frameAvailable = false
            }
            if (!running) return
            st.updateTexImage()
            val matrix = FloatArray(16)
            st.getTransformMatrix(matrix)
            NativeGl.setTransform(handle, matrix)
            NativeGl.setAdjustments(handle, brightness, contrast, saturation, rotationDeg)
            NativeGl.setEffects(
                handle,
                if (chromaEnabled) 1 else 0,
                keyR, keyG, keyB,
                chromaTolerance,
                filterCode,
                if (stabilize) 1 else 0,
                vibrance,
                temperature,
            )
            NativeGl.setWheels(handle, lift, gammaW, gainW, curve)
            NativeGl.draw(handle, texture)
        }
    }
}
