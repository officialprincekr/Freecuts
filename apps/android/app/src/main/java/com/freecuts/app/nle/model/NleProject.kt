package com.freecuts.app.nle.model

import org.json.JSONArray
import org.json.JSONObject

/** Track roles. Main is the base video; the others composite above it. */
enum class TrackKind { Main, Pip, Text, Audio, Adjust }

/** One point of a speed-ramp curve: clip-local frame -> speed (milli). */
data class SpeedPoint(
    val frame: Int,
    val speedMilli: Int,
)

/** One keyframed property change, in clip-local frames. */
data class Keyframe(
    val frame: Int,
    val property: String,
    val value: Float,
    val easing: String = "Linear",
)

/** One clip: a source window placed on the timeline. */
data class NleClip(
    val id: String,
    val name: String,
    val mediaPath: String?,
    val start: Int,
    val duration: Int,
    val sourceIn: Int = 0,
    val speedMilli: Int = 1000,
    val volume: Float = 1f,
    val effects: List<String> = emptyList(),
    val keyframes: List<Keyframe> = emptyList(),
    val reversed: Boolean = false,
    /** Source frame held for the whole clip, when frozen. */
    val freezeFrame: Int? = null,
    /** Fades in frames, applied to decoded audio at export. */
    val fadeInFrames: Int = 0,
    val fadeOutFrames: Int = 0,
    /** Video adjustment values (defaults are neutral). */
    val brightness: Float = 0f,
    val contrast: Float = 1f,
    val saturation: Float = 1f,
    val rotation: Int = 0,
    /** Speed-ramp curve points (empty = constant speedMilli). */
    val speedRamp: List<SpeedPoint> = emptyList(),
    /** Chroma key: remove the key colour (green or blue) in preview/export. */
    val chromaKeyEnabled: Boolean = false,
    val chromaTolerance: Float = 0.35f,
    val chromaBlue: Boolean = false,
    /** LUT-style look: null/Warm/Cool/Vintage/Mono/Vivid. */
    val lutFilter: String? = null,
    /** Stabilization pass (crop-smoothing in preview/export). */
    val stabilize: Boolean = false,
    /** Audio ducking: lower this clip while other audio plays. */
    val ducking: Boolean = false,
    /** Remainder gain while ducked (0 silent .. 1 unity). */
    val duckDepth: Float = 0.35f,
    /** Extra saturation that protects skin tones (-1..1). */
    val vibrance: Float = 0f,
    /** Warm(+)/cool(-) tint (-1..1). */
    val temperature: Float = 0f,
    /** Peak-normalize this clip's audio at export. */
    val normalizeLoudness: Boolean = false,
    /** Text content for clips on a Text track. */
    val text: String? = null,
) {
    val end: Int get() = start + duration
}

/** A saved clip-style template (adjustments + audio + look), applied by name. */
data class ClipTemplate(
    val id: String = java.util.UUID.randomUUID().toString(),
    val name: String,
    val brightness: Float = 0f,
    val contrast: Float = 1f,
    val saturation: Float = 1f,
    val rotation: Int = 0,
    val volume: Float = 1f,
    val fadeInFrames: Int = 0,
    val fadeOutFrames: Int = 0,
    val stabilize: Boolean = false,
    val ducking: Boolean = false,
    val duckDepth: Float = 0.35f,
    val chromaKeyEnabled: Boolean = false,
    val chromaTolerance: Float = 0.35f,
    val chromaBlue: Boolean = false,
    val lutFilter: String? = null,
)

/** Captures this clip's style as a reusable template. */
fun NleClip.toTemplate(name: String): ClipTemplate = ClipTemplate(
    name = name,
    brightness = brightness,
    contrast = contrast,
    saturation = saturation,
    rotation = rotation,
    volume = volume,
    fadeInFrames = fadeInFrames,
    fadeOutFrames = fadeOutFrames,
    stabilize = stabilize,
    ducking = ducking,
    duckDepth = duckDepth,
    chromaKeyEnabled = chromaKeyEnabled,
    chromaTolerance = chromaTolerance,
    chromaBlue = chromaBlue,
    lutFilter = lutFilter,
)

/** Returns a copy of this clip with the template's style fields applied. */
fun NleClip.applyTemplate(t: ClipTemplate): NleClip = copy(
    brightness = t.brightness,
    contrast = t.contrast,
    saturation = t.saturation,
    rotation = t.rotation,
    volume = t.volume,
    fadeInFrames = t.fadeInFrames,
    fadeOutFrames = t.fadeOutFrames,
    stabilize = t.stabilize,
    ducking = t.ducking,
    duckDepth = t.duckDepth,
    chromaKeyEnabled = t.chromaKeyEnabled,
    chromaTolerance = t.chromaTolerance,
    chromaBlue = t.chromaBlue,
    lutFilter = t.lutFilter,
)

data class NleTrack(
    val id: String,
    val kind: TrackKind,
    val name: String,
    val muted: Boolean = false,
    val clips: List<NleClip> = emptyList(),
)

/**
 * The EDL document saved as project.nle.json:
 * Track -> Clip -> Ranges -> FX -> Keyframes.
 */
data class NleProject(
    val version: Int = 1,
    val name: String,
    val fps: Int = 30,
    val tracks: List<NleTrack> = emptyList(),
) {
    val durationFrames: Int
        get() = tracks.flatMap { it.clips }.maxOfOrNull { it.end } ?: 0

    fun toJson(): String {
        val root = JSONObject()
        root.put("version", version)
        root.put("name", name)
        root.put("fps", fps)
        val tracksJson = JSONArray()
        for (track in tracks) {
            val t = JSONObject()
            t.put("id", track.id)
            t.put("kind", track.kind.name)
            t.put("name", track.name)
            t.put("muted", track.muted)
            val clipsJson = JSONArray()
            for (clip in track.clips) {
                val c = JSONObject()
                c.put("id", clip.id)
                c.put("name", clip.name)
                c.put("mediaPath", clip.mediaPath ?: JSONObject.NULL)
                c.put("start", clip.start)
                c.put("duration", clip.duration)
                c.put("sourceIn", clip.sourceIn)
                c.put("speedMilli", clip.speedMilli)
                c.put("volume", clip.volume.toDouble())
                c.put("reversed", clip.reversed)
                c.put("freezeFrame", clip.freezeFrame ?: JSONObject.NULL)
                c.put("fadeInFrames", clip.fadeInFrames)
                c.put("fadeOutFrames", clip.fadeOutFrames)
                c.put("brightness", clip.brightness.toDouble())
                c.put("contrast", clip.contrast.toDouble())
                c.put("saturation", clip.saturation.toDouble())
                c.put("rotation", clip.rotation)
                c.put("chromaKeyEnabled", clip.chromaKeyEnabled)
                c.put("chromaTolerance", clip.chromaTolerance.toDouble())
                c.put("chromaBlue", clip.chromaBlue)
                c.put("lutFilter", clip.lutFilter ?: JSONObject.NULL)
                c.put("stabilize", clip.stabilize)
                c.put("ducking", clip.ducking)
                c.put("duckDepth", clip.duckDepth.toDouble())
                c.put("vibrance", clip.vibrance.toDouble())
                c.put("temperature", clip.temperature.toDouble())
                c.put("normalizeLoudness", clip.normalizeLoudness)
                c.put("text", clip.text ?: JSONObject.NULL)
                val ramp = JSONArray()
                for (p in clip.speedRamp) {
                    val pt = JSONObject()
                    pt.put("frame", p.frame)
                    pt.put("speedMilli", p.speedMilli)
                    ramp.put(pt)
                }
                c.put("speedRamp", ramp)
                val fx = JSONArray()
                clip.effects.forEach { fx.put(it) }
                c.put("effects", fx)
                val keys = JSONArray()
                for (k in clip.keyframes) {
                    val key = JSONObject()
                    key.put("frame", k.frame)
                    key.put("property", k.property)
                    key.put("value", k.value.toDouble())
                    key.put("easing", k.easing)
                    keys.put(key)
                }
                c.put("keyframes", keys)
                clipsJson.put(c)
            }
            t.put("clips", clipsJson)
            tracksJson.put(t)
        }
        root.put("tracks", tracksJson)
        return root.toString(2)
    }

    companion object {
        fun fromJson(text: String): NleProject {
            val root = JSONObject(text)
            val tracks = mutableListOf<NleTrack>()
            val tracksJson = root.optJSONArray("tracks") ?: JSONArray()
            for (i in 0 until tracksJson.length()) {
                val t = tracksJson.getJSONObject(i)
                val clips = mutableListOf<NleClip>()
                val clipsJson = t.optJSONArray("clips") ?: JSONArray()
                for (j in 0 until clipsJson.length()) {
                    val c = clipsJson.getJSONObject(j)
                    val effects = mutableListOf<String>()
                    val fxJson = c.optJSONArray("effects") ?: JSONArray()
                    for (k in 0 until fxJson.length()) effects.add(fxJson.getString(k))
                    val keys = mutableListOf<Keyframe>()
                    val keysJson = c.optJSONArray("keyframes") ?: JSONArray()
                    for (k in 0 until keysJson.length()) {
                        val key = keysJson.getJSONObject(k)
                        keys.add(
                            Keyframe(
                                frame = key.optInt("frame"),
                                property = key.optString("property"),
                                value = key.optDouble("value", 0.0).toFloat(),
                                easing = key.optString("easing", "Linear"),
                            ),
                        )
                    }
                    val rampPoints = mutableListOf<SpeedPoint>()
                    val rampJson = c.optJSONArray("speedRamp") ?: JSONArray()
                    for (j in 0 until rampJson.length()) {
                        val pt = rampJson.optJSONObject(j) ?: continue
                        rampPoints.add(
                            SpeedPoint(
                                frame = pt.optInt("frame"),
                                speedMilli = pt.optInt("speedMilli", 1000),
                            ),
                        )
                    }
                    clips.add(
                        NleClip(
                            id = c.optString("id"),
                            name = c.optString("name"),
                            mediaPath = if (c.isNull("mediaPath")) null else c.optString("mediaPath"),
                            start = c.optInt("start"),
                            duration = c.optInt("duration", 1),
                            sourceIn = c.optInt("sourceIn"),
                            speedMilli = c.optInt("speedMilli", 1000),
                            volume = c.optDouble("volume", 1.0).toFloat(),
                            effects = effects,
                            keyframes = keys,
                            reversed = c.optBoolean("reversed"),
                            freezeFrame = if (c.isNull("freezeFrame")) null else c.optInt("freezeFrame"),
                            fadeInFrames = c.optInt("fadeInFrames"),
                            fadeOutFrames = c.optInt("fadeOutFrames"),
                            brightness = c.optDouble("brightness", 0.0).toFloat(),
                            contrast = c.optDouble("contrast", 1.0).toFloat(),
                            saturation = c.optDouble("saturation", 1.0).toFloat(),
                            rotation = c.optInt("rotation"),
                            speedRamp = rampPoints,
                            chromaKeyEnabled = c.optBoolean("chromaKeyEnabled"),
                            chromaTolerance = c.optDouble("chromaTolerance", 0.35).toFloat(),
                            chromaBlue = c.optBoolean("chromaBlue"),
                            lutFilter = if (c.isNull("lutFilter")) null else c.optString("lutFilter").ifBlank { null },
                            stabilize = c.optBoolean("stabilize"),
                            ducking = c.optBoolean("ducking"),
                            duckDepth = c.optDouble("duckDepth", 0.35).toFloat(),
                            vibrance = c.optDouble("vibrance", 0.0).toFloat(),
                            temperature = c.optDouble("temperature", 0.0).toFloat(),
                            normalizeLoudness = c.optBoolean("normalizeLoudness"),
                            text = if (c.isNull("text")) null else c.optString("text"),
                        ),
                    )
                }
                tracks.add(
                    NleTrack(
                        id = t.optString("id"),
                        kind = runCatching { TrackKind.valueOf(t.optString("kind")) }
                            .getOrDefault(TrackKind.Main),
                        name = t.optString("name"),
                        muted = t.optBoolean("muted"),
                        clips = clips,
                    ),
                )
            }
            return NleProject(
                version = root.optInt("version", 1),
                name = root.optString("name", "Untitled"),
                fps = root.optInt("fps", 30),
                tracks = tracks,
            )
        }
    }
}
