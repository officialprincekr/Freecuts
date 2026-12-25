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

/** A timeline bookmark (tap to seek). */
data class Marker(
    val frame: Int,
    val label: String,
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
    /** Color wheels (-1..1): lift shadows, gamma midtones, gain highlights. */
    val lift: Float = 0f,
    val gammaWheel: Float = 0f,
    val gainWheel: Float = 0f,
    /** Tone curve power (-1..1, 0 = linear). */
    val toneCurve: Float = 0f,
    /** Fade shape: "linear" | "equal" | "smooth". */
    val fadeCurve: String = "linear",
    /** Text size in sp for text clips (0 = auto-fit at export). */
    val textSizeSp: Float = 0f,
    /** Text colour (ARGB) for text clips. */
    val textColorArgb: Int = -1,
    /** Compound clip: id into [NleProject.nestedTimelines] (null = plain clip). */
    val nestedId: String? = null,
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
    val lift: Float = 0f,
    val gammaWheel: Float = 0f,
    val gainWheel: Float = 0f,
    val toneCurve: Float = 0f,
    val fadeCurve: String = "linear",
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
    lift = lift,
    gammaWheel = gammaWheel,
    gainWheel = gainWheel,
    toneCurve = toneCurve,
    fadeCurve = fadeCurve,
)

/** Splits the clip [clipId] on track [trackId] at timeline frame [at]. */
fun NleProject.splitClipAt(trackId: String, clipId: String, at: Int): NleProject {
    val track = tracks.firstOrNull { it.id == trackId } ?: return this
    val clip = track.clips.firstOrNull { it.id == clipId } ?: return this
    if (at <= clip.start || at >= clip.end) return this
    val left = clip.copy(duration = at - clip.start)
    val right = clip.copy(
        id = java.util.UUID.randomUUID().toString(),
        name = clip.name + " (2)",
        start = at,
        duration = clip.end - at,
        sourceIn = clip.sourceIn + (at - clip.start),
    )
    val newTrack = track.copy(clips = (track.clips.filter { it.id != clipId } + left + right).sortedBy { it.start })
    return copy(tracks = tracks.map { if (it.id == trackId) newTrack else it })
}

/**
 * Deletes timeline-frame [ranges] on a track (split + ripple delete),
 * mirroring Desktop `removeRanges`. Ranges are processed back to front.
 */
fun NleProject.removeRanges(trackId: String, ranges: List<Pair<Int, Int>>): NleProject {
    var result = this
    for ((rangeStart, rangeEnd) in ranges.sortedByDescending { it.first }) {
        val track = result.tracks.firstOrNull { it.id == trackId } ?: break
        var clip = track.clips.firstOrNull { rangeStart >= it.start && rangeStart < it.end } ?: continue
        if (rangeStart > clip.start) {
            result = result.splitClipAt(trackId, clip.id, rangeStart)
            val t2 = result.tracks.first { it.id == trackId }
            clip = t2.clips.firstOrNull { it.start == rangeStart } ?: continue
        }
        val clipEnd = clip.end
        if (rangeEnd < clipEnd) {
            result = result.splitClipAt(trackId, clip.id, rangeEnd)
        }
        val currentTrack = result.tracks.first { it.id == trackId }
        val victim = currentTrack.clips.firstOrNull { it.id == clip.id } ?: continue
        val deletedLen = victim.end - victim.start
        val newClips = currentTrack.clips
            .filter { it.id != victim.id }
            .map { c -> if (c.start >= victim.end) c.copy(start = c.start - deletedLen) else c }
            .sortedBy { it.start }
        result = result.copy(
            tracks = result.tracks.map { if (it.id == trackId) it.copy(clips = newClips) else it },
        )
    }
    return result
}

/** Wraps a clip into a compound (nested) clip holding its own sub-timeline. */
fun createNestedClip(project: NleProject, trackId: String, clipId: String): NleProject? {
    val track = project.tracks.firstOrNull { it.id == trackId } ?: return null
    val clip = track.clips.firstOrNull { it.id == clipId } ?: return null
    if (clip.nestedId != null) return null
    val id = "nested_" + java.util.UUID.randomUUID().toString().take(8)
    val inner = clip.copy(
        id = java.util.UUID.randomUUID().toString(),
        start = 0,
        nestedId = null,
    )
    val innerTrack = NleTrack(
        id = java.util.UUID.randomUUID().toString(),
        kind = track.kind,
        name = clip.name,
        clips = listOf(inner),
    )
    val wrapped = clip.copy(
        name = clip.name + " (nested)",
        mediaPath = null,
        nestedId = id,
    )
    return project.copy(
        tracks = project.tracks.map {
            if (it.id == trackId) it.copy(clips = it.clips.map { c -> if (c.id == clipId) wrapped else c }) else it
        },
        nestedTimelines = project.nestedTimelines + (id to listOf(innerTrack)),
    )
}

/** Expands a compound clip back into its inner clips on the same track. */
fun flattenNestedClip(project: NleProject, trackId: String, clipId: String): NleProject? {
    val track = project.tracks.firstOrNull { it.id == trackId } ?: return null
    val clip = track.clips.firstOrNull { it.id == clipId } ?: return null
    val nestedId = clip.nestedId ?: return null
    val innerTracks = project.nestedTimelines[nestedId] ?: return null
    val expanded = innerTracks
        .filter { it.kind == track.kind }
        .flatMap { it.clips }
        .map { inner ->
            inner.copy(
                id = java.util.UUID.randomUUID().toString(),
                start = clip.start + inner.start,
            )
        }
    if (expanded.isEmpty()) return null
    return project.copy(
        tracks = project.tracks.map {
            if (it.id == trackId) {
                it.copy(clips = (it.clips.filter { c -> c.id != clipId } + expanded).sortedBy { c -> c.start })
            } else it
        },
        nestedTimelines = project.nestedTimelines - nestedId,
    )
}

/** First playable media path inside a (possibly nested) clip, for preview. */
fun nestedFirstMedia(project: NleProject, clip: NleClip, depth: Int = 0): String? {
    if (depth > 4) return null
    clip.mediaPath?.let { return it }
    val innerTracks = clip.nestedId?.let { project.nestedTimelines[it] } ?: return null
    for (track in innerTracks) {
        for (inner in track.clips) {
            nestedFirstMedia(project, inner, depth + 1)?.let { return it }
        }
    }
    return null
}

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
    lift = t.lift,
    gammaWheel = t.gammaWheel,
    gainWheel = t.gainWheel,
    toneCurve = t.toneCurve,
    fadeCurve = t.fadeCurve,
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
    val markers: List<Marker> = emptyList(),
    /** Sub-timelines for compound clips: id -> tracks (serialised mini-projects). */
    val nestedTimelines: Map<String, List<NleTrack>> = emptyMap(),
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
                c.put("lift", clip.lift.toDouble())
                c.put("gammaWheel", clip.gammaWheel.toDouble())
                c.put("gainWheel", clip.gainWheel.toDouble())
                c.put("toneCurve", clip.toneCurve.toDouble())
                c.put("fadeCurve", clip.fadeCurve)
                c.put("textSizeSp", clip.textSizeSp.toDouble())
                c.put("textColorArgb", clip.textColorArgb)
                c.put("nestedId", clip.nestedId ?: JSONObject.NULL)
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
        val markersJson = JSONArray()
        for (mk in markers) {
            val mj = JSONObject()
            mj.put("frame", mk.frame)
            mj.put("label", mk.label)
            markersJson.put(mj)
        }
        root.put("markers", markersJson)
        val nestedJson = JSONObject()
        for ((id, innerTracks) in nestedTimelines) {
            nestedJson.put(id, NleProject(name = "nested", tracks = innerTracks).toJson())
        }
        root.put("nestedTimelines", nestedJson)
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
                            lift = c.optDouble("lift", 0.0).toFloat(),
                            gammaWheel = c.optDouble("gammaWheel", 0.0).toFloat(),
                            gainWheel = c.optDouble("gainWheel", 0.0).toFloat(),
                            toneCurve = c.optDouble("toneCurve", 0.0).toFloat(),
                            fadeCurve = c.optString("fadeCurve", "linear").ifBlank { "linear" },
                            textSizeSp = c.optDouble("textSizeSp", 0.0).toFloat(),
                            textColorArgb = c.optInt("textColorArgb", -1),
                            nestedId = if (c.isNull("nestedId")) null else c.optString("nestedId").ifBlank { null },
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
            val markers = mutableListOf<Marker>()
            val markersJson = root.optJSONArray("markers") ?: JSONArray()
            for (i in 0 until markersJson.length()) {
                val mj = markersJson.optJSONObject(i) ?: continue
                markers.add(Marker(frame = mj.optInt("frame"), label = mj.optString("label", "Marker")))
            }
            val nested = mutableMapOf<String, List<NleTrack>>()
            val nestedJson = root.optJSONObject("nestedTimelines")
            if (nestedJson != null) {
                val keys = nestedJson.keys()
                while (keys.hasNext()) {
                    val id = keys.next()
                    val raw = nestedJson.optString(id)
                    if (raw.isNotBlank()) {
                        nested[id] = runCatching { fromJson(raw).tracks }.getOrDefault(emptyList())
                    }
                }
            }
            return NleProject(
                version = root.optInt("version", 1),
                name = root.optString("name", "Untitled"),
                fps = root.optInt("fps", 30),
                tracks = tracks,
                markers = markers,
                nestedTimelines = nested,
            )
        }
    }
}
