package com.freecuts.app.nle.engine

import android.view.Surface
import com.freecuts.app.nle.model.NleClip

/** JNI bridge to the native GLES engine (libfreecuts_engine). */
object NativeGl {
    init {
        System.loadLibrary("freecuts_engine")
    }

    external fun init(surface: Surface): Long

    external fun createTexture(handle: Long): Int

    external fun resize(handle: Long, videoWidth: Int, videoHeight: Int, surfaceWidth: Int, surfaceHeight: Int)

    external fun setTransform(handle: Long, matrix: FloatArray)

    /** Sets brightness, contrast, saturation and rotation (degrees) for subsequent draws. */
    external fun setAdjustments(handle: Long, brightness: Float, contrast: Float, saturation: Float, rotationDeg: Int)

    /** Chroma key + LUT filter (0 none, 1 warm, 2 cool, 3 vintage, 4 mono, 5 vivid) + stabilize crop. */
    external fun setEffects(
        handle: Long,
        chromaEnabled: Int,
        keyR: Float,
        keyG: Float,
        keyB: Float,
        tolerance: Float,
        filter: Int,
        stabilize: Int,
        vibrance: Float,
        temperature: Float,
    )

    /** Color wheels (lift/gamma/gain) + tone-curve power for subsequent draws. */
    external fun setWheels(handle: Long, lift: Float, gamma: Float, gain: Float, curve: Float)

    /** Draws a frame without swapping (overlays can be blended on top first). */
    external fun drawOnly(handle: Long, texture: Int)

    /** Presents the drawn frame to the encoder surface at `ptsNanos`. */
    external fun finishFrame(handle: Long, ptsNanos: Long)

    /** Blends a quad (PiP external texture or uploaded RGBA bitmap) over the frame. */
    external fun drawOverlay(
        handle: Long,
        texture: Int,
        cx: Float,
        cy: Float,
        sx: Float,
        sy: Float,
        alpha: Float,
        external: Int,
    )

    /** Uploads RGBA8 pixels as a 2D texture; returns the GL texture id (0 on failure). */
    external fun uploadRgba(handle: Long, width: Int, height: Int, pixels: ByteArray): Int

    external fun deleteTexture(handle: Long, texture: Int)

    external fun draw(handle: Long, texture: Int)

    /** Draws one frame into a MediaCodec input surface at `ptsNanos`. */
    external fun drawToEncoder(handle: Long, texture: Int, ptsNanos: Long)

    /** Writes a black frame into a MediaCodec input surface at `ptsNanos`. */
    external fun clearToEncoder(handle: Long, ptsNanos: Long)

    external fun release(handle: Long)

    /** Shader filter code for a LUT-style look name. */
    fun filterCode(name: String?): Int = when (name?.lowercase()) {
        "warm" -> 1
        "cool" -> 2
        "vintage" -> 3
        "mono" -> 4
        "vivid" -> 5
        else -> 0
    }

    /** Applies a clip's chroma key, LUT look and stabilization to the renderer. */
    fun setClipEffects(handle: Long, clip: NleClip?) {
        if (clip == null) {
            setEffects(handle, 0, 0f, 1f, 0f, 0.35f, 0, 0, 0f, 0f)
            return
        }
        val (r, g, b) = if (clip.chromaBlue) Triple(0f, 0f, 1f) else Triple(0f, 1f, 0f)
        setEffects(
            handle,
            if (clip.chromaKeyEnabled) 1 else 0,
            r, g, b,
            clip.chromaTolerance,
            filterCode(clip.lutFilter),
            if (clip.stabilize) 1 else 0,
            clip.vibrance,
            clip.temperature,
        )
    }
}
