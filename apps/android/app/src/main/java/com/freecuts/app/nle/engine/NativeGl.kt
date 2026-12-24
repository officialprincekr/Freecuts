package com.freecuts.app.nle.engine

import android.view.Surface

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

    external fun draw(handle: Long, texture: Int)

    /** Draws one frame into a MediaCodec input surface at `ptsNanos`. */
    external fun drawToEncoder(handle: Long, texture: Int, ptsNanos: Long)

    /** Writes a black frame into a MediaCodec input surface at `ptsNanos`. */
    external fun clearToEncoder(handle: Long, ptsNanos: Long)

    external fun release(handle: Long)
}
