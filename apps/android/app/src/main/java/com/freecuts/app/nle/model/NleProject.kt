package com.freecuts.app.nle.model

import org.json.JSONArray
import org.json.JSONObject

/** Track roles. Main is the base video; the others composite above it. */
enum class TrackKind { Main, Pip, Text, Audio, Adjust }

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
    /** Text content for clips on a Text track. */
    val text: String? = null,
) {
    val end: Int get() = start + duration
}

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
                c.put("text", clip.text ?: JSONObject.NULL)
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
