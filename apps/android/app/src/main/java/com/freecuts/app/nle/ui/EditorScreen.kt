package com.freecuts.app.nle.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.layout.ContentScale
import androidx.compose.foundation.Image
import androidx.compose.runtime.produceState
import androidx.compose.ui.graphics.asImageBitmap
import android.net.Uri
import com.freecuts.app.nle.engine.AudioCodec
import com.freecuts.app.nle.engine.AudioExportConfig
import com.freecuts.app.nle.data.AudioExportPreset
import com.freecuts.app.nle.engine.Exporter
import com.freecuts.app.nle.engine.GlPreviewView
import com.freecuts.app.nle.engine.NativeGl
import com.freecuts.app.nle.engine.ThumbnailFactory
import com.freecuts.app.nle.engine.WaveformView
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import com.freecuts.app.nle.data.ProjectStore
import com.freecuts.app.nle.engine.SceneDetect
import com.freecuts.app.nle.engine.SilenceScan
import com.freecuts.app.nle.model.ClipTemplate
import com.freecuts.app.nle.model.Marker
import com.freecuts.app.nle.model.createNestedClip
import com.freecuts.app.nle.model.flattenNestedClip
import com.freecuts.app.nle.model.nestedFirstMedia
import com.freecuts.app.nle.model.splitClipAt
import com.freecuts.app.nle.model.removeRanges
import com.freecuts.app.nle.model.NleClip
import com.freecuts.app.nle.model.NleProject
import com.freecuts.app.nle.model.NleTrack
import com.freecuts.app.nle.model.SpeedPoint
import com.freecuts.app.nle.model.TrackKind
import com.freecuts.app.nle.model.applyTemplate
import com.freecuts.app.nle.model.toTemplate
import com.freecuts.app.nle.theme.NleColors
import java.io.File
import java.util.UUID
import kotlinx.coroutines.launch

/** Speed-curve preset points for a clip of [duration] frames (mirrors Desktop). */
private fun speedRampPreset(preset: String, duration: Int): List<SpeedPoint> {
    val end = maxOf(1, duration - 1)
    val at = { n: Int -> (end * n) / 4 }
    fun p(frame: Int, milli: Int) = SpeedPoint(frame, milli)
    return when (preset) {
        "Montage" -> listOf(p(0, 1500), p(at(2), 600), p(end, 1500))
        "Hero" -> listOf(p(0, 800), p(at(2), 300), p(end, 800))
        "Bullet" -> listOf(p(0, 3000), p(at(2), 1000), p(end, 1000))
        "JumpCut" -> listOf(p(0, 2000), p(at(1), 500), p(at(2), 2000), p(at(3), 500), p(end, 2000))
        else -> emptyList()
    }
}

private fun timecode(frame: Int, fps: Int): String {
    val f = frame % fps
    val totalSeconds = frame / fps
    val s = totalSeconds % 60
    val m = totalSeconds / 60
    return "%02d:%02d:%02d".format(m, s, f)
}

private fun trackColor(kind: TrackKind): Color = when (kind) {
    TrackKind.Main -> NleColors.TrackVideo
    TrackKind.Pip -> NleColors.TrackPip
    TrackKind.Audio -> NleColors.TrackAudio
    TrackKind.Text -> NleColors.TrackText
    TrackKind.Adjust -> NleColors.TrackAdjust
}

/** Five-zone editor: top bar, preview, transport, timeline, toolbar. */
@Composable
fun EditorScreen(
    path: String,
    initial: NleProject,
    store: ProjectStore,
    onClose: () -> Unit,
) {
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var project by remember { mutableStateOf(initial) }
    var undo by remember { mutableStateOf(listOf<NleProject>()) }
    var redo by remember { mutableStateOf(listOf<NleProject>()) }
    var playhead by remember { mutableStateOf(0) }
    var playing by remember { mutableStateOf(false) }
    var selectedId by remember { mutableStateOf<String?>(null) }
    var picking by remember { mutableStateOf(false) }
    // Tool panels and the track that "+ Media" targets when a track button is tapped.
    var activeTrackKind by remember { mutableStateOf<TrackKind?>(null) }
    var showAudioEditor by remember { mutableStateOf(false) }
    var showAdjust by remember { mutableStateOf(false) }
    var showTextEditor by remember { mutableStateOf(false) }
    // Export dialog state.
    var exportOpen by remember { mutableStateOf(false) }
    var exporting by remember { mutableStateOf(false) }
    var exportProgress by remember { mutableStateOf(0f) }
    var exportResult by remember { mutableStateOf<String?>(null) }
    var exportError by remember { mutableStateOf<String?>(null) }
    var exportHeight by remember { mutableStateOf(720) }
    var exportAspect by remember { mutableStateOf("16:9") }
    var audioCodec by remember { mutableStateOf(AudioCodec.AAC) }
    var audioSampleRate by remember { mutableStateOf(44100) }
    var audioChannels by remember { mutableStateOf(1) }
    var audioBitRate by remember { mutableStateOf(128_000) }
    // Per-project audio export presets.
    var presets by remember { mutableStateOf<List<AudioExportPreset>>(emptyList()) }
    var selectedPresetId by remember { mutableStateOf<String?>(null) }
    var newPresetName by remember { mutableStateOf("") }
    var showRenameDialog by remember { mutableStateOf(false) }
    var renameInput by remember { mutableStateOf("") }
    var presetToRenameId by remember { mutableStateOf<String?>(null) }
    var clipTemplates by remember { mutableStateOf<List<ClipTemplate>>(emptyList()) }
    var newTemplateName by remember { mutableStateOf("") }
    var playSpeed by remember { mutableStateOf(1f) }
    var savedAtMs by remember { mutableStateOf(0L) }
    var removingSilence by remember { mutableStateOf(false) }
    var sceneMsg by remember { mutableStateOf<String?>(null) }

    fun applyPreset(presetId: String) {
        val preset = presets.find { it.id == presetId } ?: return
        selectedPresetId = presetId
        audioCodec = preset.codec
        audioSampleRate = preset.sampleRate
        audioChannels = preset.channelCount
        audioBitRate = preset.bitRate
    }

    fun loadPresets() {
        scope.launch {
            presets = store.loadPresets(path)
            if (presets.isNotEmpty() && selectedPresetId == null) {
                selectedPresetId = presets.firstOrNull { it.codec == AudioCodec.AAC }?.id
                    ?: presets.first().id
                applyPreset(selectedPresetId!!)
            }
        }
    }

    fun saveCurrentAsPreset(name: String) {
        val preset = AudioExportPreset(
            name = name,
            codec = audioCodec,
            sampleRate = audioSampleRate,
            channelCount = audioChannels,
            bitRate = audioBitRate,
        )
        scope.launch {
            store.savePreset(path, preset)
            presets = store.loadPresets(path)
            selectedPresetId = preset.id
        }
    }

    fun deletePreset(presetId: String) {
        scope.launch {
            store.deletePreset(path, presetId)
            presets = store.loadPresets(path)
            if (selectedPresetId == presetId) {
                selectedPresetId = presets.firstOrNull { it.codec == AudioCodec.AAC }?.id
                    ?: presets.firstOrNull()?.id
                selectedPresetId?.let { applyPreset(it) }
            }
        }
    }

    fun startRename(presetId: String, currentName: String) {
        presetToRenameId = presetId
        renameInput = currentName
        showRenameDialog = true
    }

    fun confirmRename() {
        val id = presetToRenameId ?: return
        scope.launch {
            store.renamePreset(path, id, renameInput)
            presets = store.loadPresets(path)
            showRenameDialog = false
            presetToRenameId = null
            renameInput = ""
        }
    }

    fun apply(next: NleProject, recordUndo: Boolean = true) {
        if (recordUndo) {
            undo = (undo + project).takeLast(50)
            redo = emptyList()
        }
        project = next
    }

    /** Returns the single track of [kind], creating it once if absent. */
    fun ensureTrack(kind: TrackKind): NleTrack {
        project.tracks.firstOrNull { it.kind == kind }?.let { return it }
        val track = NleTrack(UUID.randomUUID().toString(), kind, kind.name)
        apply(project.copy(tracks = project.tracks + track))
        return track
    }

    // Autosave (debounced by the write itself) whenever the document changes.
    LaunchedEffect(project) {
        if (project !== initial) {
            store.save(path, project)
            savedAtMs = System.currentTimeMillis()
        }
    }

    // Playback clock: advances the playhead on the frame callback at the
    // project rate, so it stays exact at any refresh rate.
    LaunchedEffect(playing) {
        if (!playing) return@LaunchedEffect
        var last = 0L
        while (true) {
            withFrameNanos { now ->
                if (last != 0L) {
                    val seconds = (now - last) / 1_000_000_000.0
                    playhead += (seconds * project.fps * playSpeed).toInt()
                }
                last = now
            }
            val total = project.durationFrames
            if (total > 0) playhead %= total
        }
    }

    // Load per-project presets on init.
    LaunchedEffect(Unit) {
        loadPresets()
        scope.launch { clipTemplates = store.loadClipTemplates(path) }
    }

    val selected: NleClip? = project.tracks.flatMap { it.clips }.firstOrNull { it.id == selectedId }

    fun updateClip(
        clipId: String,
        transform: (NleClip) -> NleClip?,
        recordUndo: Boolean = true,
    ) {
        val tracks = project.tracks.map { track ->
            track.copy(
                clips = track.clips.mapNotNull { clip ->
                    if (clip.id == clipId) transform(clip) else clip
                },
            )
        }
        apply(project.copy(tracks = tracks), recordUndo = recordUndo)
    }

    fun updateClip(clipId: String, transform: (NleClip) -> NleClip?) {
        updateClip(clipId, transform, true)
    }

    /** Opens the text editor on the selected text clip, the one at the playhead, or a new one. */
    fun openTextEditor() {
        val track = ensureTrack(TrackKind.Text)
        val selectedOnTextTrack = selected?.takeIf { clip ->
            project.tracks.any { t -> t.kind == TrackKind.Text && t.clips.any { c -> c.id == clip.id } }
        }
        val target = selectedOnTextTrack
            ?: track.clips.firstOrNull { playhead >= it.start && playhead < it.end }
        if (target != null) {
            selectedId = target.id
        } else {
            val clip = NleClip(
                id = UUID.randomUUID().toString(),
                name = "Text",
                mediaPath = null,
                start = playhead,
                duration = 90,
                text = "",
            )
            apply(project.copy(tracks = project.tracks.map {
                if (it.id == track.id) it.copy(clips = it.clips + clip) else it
            }))
            selectedId = clip.id
        }
        showTextEditor = true
    }

    fun splitSelected() {
        val clip = selected ?: return
        if (playhead <= clip.start || playhead >= clip.end) return
        val left = clip.copy(duration = playhead - clip.start)
        val right = clip.copy(
            id = UUID.randomUUID().toString(),
            start = playhead,
            duration = clip.end - playhead,
            sourceIn = clip.sourceIn + (playhead - clip.start),
        )
        val tracks = project.tracks.map { track ->
            if (track.clips.none { it.id == clip.id }) track
            else track.copy(clips = track.clips.flatMap { if (it.id == clip.id) listOf(left, right) else listOf(it) })
        }
        apply(project.copy(tracks = tracks))
        selectedId = right.id
    }

    fun deleteSelected() {
        val clip = selected ?: return
        apply(
            project.copy(
                tracks = project.tracks.map { t -> t.copy(clips = t.clips.filter { it.id != clip.id }) },
            ),
        )
        selectedId = null
    }

    fun addMedia(media: List<DeviceMedia>) {
        var next = project
        for (item in media) {
            val kind = when (item.kind) {
                MediaKind.Audio -> TrackKind.Audio
                else -> if (activeTrackKind == TrackKind.Pip) TrackKind.Pip else TrackKind.Main
            }
            var track = next.tracks.firstOrNull { it.kind == kind }
            if (track == null) {
                track = NleTrack(UUID.randomUUID().toString(), kind, kind.name)
                next = next.copy(tracks = next.tracks + track)
            }
            val end = track.clips.maxOfOrNull { it.end } ?: 0
            val duration = if (item.kind == MediaKind.Video) {
                ((item.durationMs * next.fps) / 1000).toInt().coerceAtLeast(30)
            } else {
                90
            }
            val clip = NleClip(
                id = UUID.randomUUID().toString(),
                name = item.name,
                mediaPath = item.uri.toString(),
                start = end,
                duration = duration,
            )
            val trackId = track.id
            next = next.copy(
                tracks = next.tracks.map { t ->
                    if (t.id == trackId) t.copy(clips = t.clips + clip) else t
                },
            )
            selectedId = clip.id
        }
        apply(next)
        picking = false
    }

    Surface(modifier = Modifier.fillMaxSize(), color = NleColors.Canvas) {
        Column(modifier = Modifier.fillMaxSize()) {
            // ---- top bar ----
            Row(
                modifier = Modifier.fillMaxWidth().height(48.dp).padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TextButton(onClick = {
                    scope.launch {
                        store.save(path, project)
                        onClose()
                    }
                }) { Text("X", color = NleColors.Text) }
                Spacer(modifier = Modifier.weight(1f))
                if (savedAtMs > 0) {
                    Text(
                        "Saved " + java.text.SimpleDateFormat("HH:mm:ss", java.util.Locale.US).format(java.util.Date(savedAtMs)),
                        color = NleColors.TextMuted,
                        fontSize = 10.sp,
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                }
                Text("1080p · ${project.fps}fps", color = NleColors.TextMuted, fontSize = 12.sp)
                Spacer(modifier = Modifier.weight(1f))
                TextButton(onClick = { exportOpen = true }) {
                    Text("Export", color = NleColors.Accent, fontWeight = FontWeight.SemiBold)
                }
            }

            // ---- preview (40%) ----
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(4f)
                    .padding(12.dp),
                contentAlignment = Alignment.Center,
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(200.dp)
                        .background(Color.Black, RoundedCornerShape(8.dp))
                        .border(1.dp, NleColors.Border, RoundedCornerShape(8.dp)),
                    contentAlignment = Alignment.Center,
                ) {
                    val media = selected?.mediaPath ?: selected?.let { nestedFirstMedia(project, it) }
                    if (media != null) {
                        AndroidView(
                            factory = { ctx -> GlPreviewView(ctx) },
                            update = { view ->
                                view.setMedia(Uri.parse(media))
                                view.setPlaying(playing)
                                val adj = selected
                                view.setAdjustments(
                                    adj?.brightness ?: 0f,
                                    adj?.contrast ?: 1f,
                                    adj?.saturation ?: 1f,
                                    adj?.rotation ?: 0,
                                )
                                view.setEffects(
                                    adj?.chromaKeyEnabled ?: false,
                                    0f,
                                    if (adj?.chromaBlue == true) 0f else 1f,
                                    if (adj?.chromaBlue == true) 1f else 0f,
                                    adj?.chromaTolerance ?: 0.35f,
                                    NativeGl.filterCode(adj?.lutFilter),
                                    adj?.stabilize ?: false,
                                    adj?.vibrance ?: 0f,
                                    adj?.temperature ?: 0f,
                                )
                                view.setWheels(
                                    adj?.lift ?: 0f,
                                    adj?.gammaWheel ?: 0f,
                                    adj?.gainWheel ?: 0f,
                                    adj?.toneCurve ?: 0f,
                                )
                            },
                            onRelease = { view -> view.setMedia(null) },
                            modifier = Modifier.fillMaxSize(),
                        )
                    } else {
                        Text(
                            selected?.name ?: "Preview",
                            color = NleColors.TextMuted,
                            fontSize = 12.sp,
                        )
                    }
                }
            }

            // ---- transport (44dp) ----
            Row(
                modifier = Modifier.fillMaxWidth().height(44.dp).padding(horizontal = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    timecode(playhead, project.fps),
                    color = NleColors.Text,
                    fontSize = 12.sp,
                )
                Spacer(modifier = Modifier.weight(1f))
                TextButton(onClick = {
                    playing = !playing
                    if (!playing) selected?.let { playhead = it.start }
                }) {
                    Text(if (playing) "Pause" else "Play", color = NleColors.Text)
                }
                TextButton(onClick = {
                    val frame = playhead
                    if (project.markers.none { it.frame == frame }) {
                        apply(project.copy(markers = (project.markers + Marker(frame, "Marker " + (project.markers.size + 1))).sortedBy { it.frame }))
                    }
                }) { Text("⚑", color = NleColors.Accent, fontSize = 12.sp) }
                TextButton(onClick = {
                    val rates = listOf(0.5f, 1f, 2f, 4f)
                    playSpeed = rates[(rates.indexOf(playSpeed) + 1).coerceAtMost(rates.size - 1)]
                    if (playSpeed == 4f) playSpeed = 0.5f
                }) { Text("${playSpeed}x", color = NleColors.Text, fontSize = 11.sp) }
                Spacer(modifier = Modifier.weight(1f))
                TextButton(
                    enabled = undo.isNotEmpty(),
                    onClick = {
                        redo = redo + project
                        project = undo.last()
                        undo = undo.dropLast(1)
                    },
                ) { Text("Undo", color = NleColors.TextMuted, fontSize = 11.sp) }
                TextButton(
                    enabled = redo.isNotEmpty(),
                    onClick = {
                        undo = undo + project
                        project = redo.last()
                        redo = redo.dropLast(1)
                    },
                ) { Text("Redo", color = NleColors.TextMuted, fontSize = 11.sp) }
                TextButton(onClick = {
                    val clip = selected ?: return@TextButton
                    updateClip(clip.id) { it.copy(keyframes = it.keyframes + com.freecuts.app.nle.model.Keyframe(playhead - it.start, "opacity", 1f)) }
                }) { Text("◇", color = NleColors.Accent) }
            }

            // ---- timeline (38%) ----
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(4f)
                    .background(NleColors.Timeline),
            ) {
                Column(
                    modifier = Modifier
                        .fillMaxSize()
                        .padding(vertical = 6.dp)
                        .horizontalScroll(rememberScrollState()),
                ) {
                    if (project.markers.isNotEmpty()) {
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .horizontalScroll(rememberScrollState())
                                .padding(horizontal = 8.dp),
                        ) {
                            project.markers.forEach { mk ->
                                Row(verticalAlignment = Alignment.CenterVertically) {
                                    TextButton(onClick = { playhead = mk.frame }) {
                                        Text("▼ " + mk.label, color = NleColors.Accent, fontSize = 10.sp)
                                    }
                                    TextButton(onClick = {
                                        apply(project.copy(markers = project.markers.filter { it.frame != mk.frame }))
                                    }) { Text("×", color = NleColors.TextMuted, fontSize = 10.sp) }
                                }
                            }
                        }
                    }
                    if (sceneMsg != null) {
                        Text(
                            sceneMsg ?: "",
                            color = NleColors.Accent,
                            fontSize = 10.sp,
                            modifier = Modifier.padding(horizontal = 12.dp),
                        )
                    }
                    if (project.tracks.isEmpty()) {
                        Text(
                            "Add media to start",
                            color = NleColors.TextMuted,
                            fontSize = 12.sp,
                            modifier = Modifier.padding(12.dp),
                        )
                    }
                    for (track in project.tracks) {
                        Row(
                            modifier = Modifier.height(44.dp).padding(vertical = 3.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                track.kind.name.take(4),
                                color = NleColors.TextMuted,
                                fontSize = 9.sp,
                                modifier = Modifier.width(26.dp).padding(start = 4.dp),
                            )
                            for (clip in track.clips) {
                                val selectedHere = clip.id == selectedId
                                Box(
                                    modifier = Modifier
                                        .padding(end = 2.dp)
                                        .width((clip.duration * 2).dp)
                                        .height(38.dp)
                                        .background(trackColor(track.kind), RoundedCornerShape(6.dp))
                                        .border(
                                            if (selectedHere) 1.5.dp else 1.dp,
                                            if (selectedHere) NleColors.Accent else NleColors.Border,
                                            RoundedCornerShape(6.dp),
                                        )
                                        .clickable { selectedId = clip.id },
                                ) {
                                    // Thumbnails decode off the UI thread and cache.
                                    val thumb by produceState<androidx.compose.ui.graphics.ImageBitmap?>(
                                        initialValue = null,
                                        key1 = clip.mediaPath,
                                    ) {
                                        value = withContext(Dispatchers.IO) {
                                            clip.mediaPath
                                                ?.let { ThumbnailFactory.load(context, it) }
                                                ?.asImageBitmap()
                                        }
                                    }
                                    if (thumb != null) {
                                        Image(
                                            bitmap = thumb!!,
                                            contentDescription = null,
                                            contentScale = ContentScale.Crop,
                                            modifier = Modifier.width(32.dp).height(38.dp),
                                        )
                                    }
                                    Text(
                                        clip.name.take(12),
                                        color = NleColors.Text,
                                        fontSize = 9.sp,
                                        modifier = Modifier.padding(start = if (thumb != null) 36.dp else 4.dp, top = 4.dp),
                                    )
                                }
                            }
                        }
                    }
                }
                // Fixed centre playhead.
                Box(
                    modifier = Modifier
                        .align(Alignment.Center)
                        .width(1.5.dp)
                        .fillMaxHeight()
                        .background(NleColors.Accent),
                )
            }

            // ---- bottom toolbar (56dp+) ----
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(56.dp)
                    .horizontalScroll(rememberScrollState())
                    .padding(horizontal = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Button(
                    onClick = { picking = true },
                    colors = ButtonDefaults.buttonColors(containerColor = NleColors.Pill),
                ) { Text("+ Media", fontSize = 12.sp) }
                if (selected == null) {
                    listOf("Edit", "Overlay", "Audio", "Text", "FX", "Filters", "Ratio", "Canvas")
                        .forEach { label ->
                            Button(
                                onClick = {
                                    when (label) {
                                        "Edit" -> {
                                            val clip = project.tracks
                                                .flatMap { it.clips }
                                                .firstOrNull { playhead >= it.start && playhead < it.end }
                                            selectedId = clip?.id
                                        }
                                        "Overlay" -> {
                                            ensureTrack(TrackKind.Pip)
                                            activeTrackKind = TrackKind.Pip
                                            picking = true
                                        }
                                        "Audio" -> {
                                            ensureTrack(TrackKind.Audio)
                                            activeTrackKind = TrackKind.Audio
                                            picking = true
                                        }
                                        "Text" -> {
                                            activeTrackKind = TrackKind.Text
                                            openTextEditor()
                                        }
                                        "Filters" -> {
                                            val clip = project.tracks
                                                .flatMap { it.clips }
                                                .firstOrNull { playhead >= it.start && playhead < it.end }
                                            if (clip != null) {
                                                selectedId = clip.id
                                                showAdjust = true
                                            }
                                        }
                                        else -> Unit
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = NleColors.Pill),
                            ) { Text(label, fontSize = 12.sp) }
                        }
                } else {
                    val clip = selected
                    buildList {
                        addAll(listOf("Split", "Speed", "Del", "Extract", "Freeze", "Rev", "Dup", "Audio", "Adjust", "Text"))
                        add(if (clip.nestedId != null) "Flatten" else "Nest")
                        add("Scenes")
                    }
                        .forEach { label ->
                            Button(
                                onClick = {
                                    when (label) {
                                        "Split" -> splitSelected()
                                        "Del" -> deleteSelected()
                                        "Speed" -> updateClip(clip.id) {
                                            it.copy(speedMilli = if (it.speedMilli == 1000) 2000 else 1000)
                                        }
                                        "Freeze" -> updateClip(clip.id) {
                                            if (it.freezeFrame != null) it.copy(freezeFrame = null)
                                            else it.copy(
                                                freezeFrame = it.sourceIn + (playhead - it.start).coerceIn(0, it.duration - 1),
                                            )
                                        }
                                        "Rev" -> updateClip(clip.id) { it.copy(reversed = !it.reversed) }
                                        "Nest" -> {
                                            val tr = project.tracks.firstOrNull { t -> t.clips.any { c -> c.id == clip.id } }
                                            if (tr != null) createNestedClip(project, tr.id, clip.id)?.let { apply(it) }
                                        }
                                        "Flatten" -> {
                                            val tr = project.tracks.firstOrNull { t -> t.clips.any { c -> c.id == clip.id } }
                                            if (tr != null) flattenNestedClip(project, tr.id, clip.id)?.let { apply(it) }
                                        }
                                        "Scenes" -> {
                                            val mediaPath = clip.mediaPath
                                            if (mediaPath == null) {
                                                sceneMsg = "Scene detection needs a media clip"
                                            } else {
                                                sceneMsg = "Detecting scenes…"
                                                scope.launch {
                                                    try {
                                                        val cuts = SceneDetect.cuts(context, Uri.parse(mediaPath), clip, project.fps)
                                                        if (cuts.isEmpty()) {
                                                            sceneMsg = "No scene cuts found"
                                                        } else {
                                                            var p = project
                                                            for (f in cuts.sortedDescending()) {
                                                                val tr = p.tracks.firstOrNull { t -> t.clips.any { c -> f > c.start && f < c.end } }
                                                                val c = tr?.clips?.firstOrNull { f > it.start && f < it.end }
                                                                if (tr != null && c != null) p = p.splitClipAt(tr.id, c.id, f)
                                                            }
                                                            apply(p)
                                                            sceneMsg = cuts.size.toString() + " scene cut(s) applied"
                                                        }
                                                    } catch (ex: Exception) {
                                                        sceneMsg = "Scene detection failed"
                                                    }
                                                }
                                            }
                                        }
                                        "Dup" -> {
                                            val copy = clip.copy(
                                                id = UUID.randomUUID().toString(),
                                                start = clip.end,
                                                name = clip.name + " copy",
                                            )
                                            apply(
                                                project.copy(
                                                    tracks = project.tracks.map { t ->
                                                        if (t.clips.any { c -> c.id == clip.id }) {
                                                            t.copy(clips = t.clips + copy)
                                                        } else {
                                                            t
                                                        }
                                                    },
                                                ),
                                            )
                                        }
                                        "Extract" -> {
                                            val audio = ensureTrack(TrackKind.Audio)
                                            apply(
                                                project.copy(
                                                    tracks = project.tracks.map { t ->
                                                        if (t.id == audio.id) {
                                                            t.copy(clips = t.clips + NleClip(
                                                                id = UUID.randomUUID().toString(),
                                                                name = clip.name + " (audio)",
                                                                mediaPath = clip.mediaPath,
                                                                start = clip.start,
                                                                duration = clip.duration,
                                                            ))
                                                        } else t
                                                    },
                                                ),
                                            )
                                        }
                                        "Audio" -> showAudioEditor = true
                                        "Adjust" -> showAdjust = true
                                        "Text" -> openTextEditor()
                                        else -> Unit
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = NleColors.Pill),
                            ) { Text(label, fontSize = 12.sp) }
                        }
                }
            }
        }
    }

    if (exportOpen) {
        AlertDialog(
            onDismissRequest = { if (!exporting) exportOpen = false },
            title = { Text(if (exportResult != null) "Exported" else "Export MP4") },
            text = {
                Column(modifier = Modifier.width(300.dp)) {
                    when {
                        exportResult != null ->
                            Text(
                                exportResult ?: "",
                                fontSize = 12.sp,
                                color = NleColors.TextMuted,
                            )
                        exporting -> {
                            Text("Rendering ${(exportProgress * 100).toInt()}%")
                            LinearProgressIndicator(
                                progress = exportProgress,
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        else -> {
                            // Preset selection.
                            Text("Audio Preset", color = NleColors.TextMuted, fontSize = 11.sp)
                            val supportedCodecs = listOf(
                                AudioCodec.AAC, AudioCodec.MP3, AudioCodec.FLAC, AudioCodec.OPUS, AudioCodec.VORBIS
                            ).filter { AudioCodec.isSupported(it.mime) }
                            Column(modifier = Modifier.fillMaxWidth()) {
                                val defaultPreset = AudioExportPreset(
                                    name = "Default (AAC)",
                                    codec = AudioCodec.AAC,
                                    sampleRate = 44100,
                                    channelCount = 1,
                                    bitRate = 128_000,
                                )
                                (listOf(defaultPreset) + presets).forEach { preset ->
                                    val isSelected = selectedPresetId == null && preset.name == "Default (AAC)"
                                        || selectedPresetId == preset.id
                                    TextButton(
                                        onClick = {
                                            if (preset.name == "Default (AAC)") {
                                                audioCodec = AudioCodec.AAC
                                                audioSampleRate = 44100
                                                audioChannels = 1
                                                audioBitRate = 128_000
                                                selectedPresetId = null
                                            } else {
                                                applyPreset(preset.id)
                                            }
                                        },
                                        modifier = Modifier.fillMaxWidth(),
                                        colors = ButtonDefaults.textButtonColors(
                                            contentColor = if (isSelected) NleColors.Accent else NleColors.TextMuted,
                                        ),
                                    ) {
                                        Row(modifier = Modifier.fillMaxWidth()) {
                                            Text(
                                                preset.name,
                                                color = if (isSelected) NleColors.Accent else NleColors.Text,
                                                fontSize = 11.sp,
                                                modifier = Modifier.weight(1f),
                                            )
                                            if (preset.name != "Default (AAC)") {
                                                TextButton(
                                                    onClick = { startRename(preset.id, preset.name) },
                                                    modifier = Modifier.width(24.dp),
                                                ) { Text("✎", fontSize = 10.sp) }
                                                TextButton(
                                                    onClick = { deletePreset(preset.id) },
                                                    modifier = Modifier.width(24.dp),
                                                    colors = ButtonDefaults.textButtonColors(
                                                        contentColor = NleColors.AccentRed,
                                                    ),
                                                ) { Text("🗑", fontSize = 10.sp) }
                                            }
                                        }
                                    }
                                }
                            }

                            Spacer(modifier = Modifier.height(12.dp))

                            // Save current as preset.
                            Row(modifier = Modifier.fillMaxWidth()) {
                                OutlinedTextField(
                                    value = newPresetName,
                                    onValueChange = { newPresetName = it },
                                    placeholder = { Text("Preset name", fontSize = 10.sp) },
                                    singleLine = true,
                                    modifier = Modifier.weight(1f),
                                )
                                Button(
                                    onClick = {
                                        if (newPresetName.isNotBlank()) {
                                            saveCurrentAsPreset(newPresetName.trim())
                                            newPresetName = ""
                                        }
                                    },
                                    enabled = newPresetName.isNotBlank(),
                                ) { Text("Save", fontSize = 10.sp) }
                            }

                            Spacer(modifier = Modifier.height(12.dp))

                            // Manual overrides.
                            Column {
                                Text("Resolution", color = NleColors.TextMuted, fontSize = 11.sp)
                                Row {
                                    listOf(720, 1080).forEach { h ->
                                        TextButton(onClick = { exportHeight = h }) {
                                            Text(
                                                if (exportHeight == h) "${h}p ✓" else "${h}p",
                                                color = if (exportHeight == h) NleColors.Accent else NleColors.Text,
                                                fontSize = 11.sp,
                                            )
                                        }
                                    }
                                }

                                Spacer(modifier = Modifier.height(8.dp))

                                Text("Aspect Ratio", color = NleColors.TextMuted, fontSize = 11.sp)
                                Row {
                                    listOf("16:9", "9:16", "1:1").forEach { ar ->
                                        TextButton(onClick = { exportAspect = ar }) {
                                            Text(
                                                if (exportAspect == ar) "$ar ✓" else ar,
                                                color = if (exportAspect == ar) NleColors.Accent else NleColors.Text,
                                                fontSize = 11.sp,
                                            )
                                        }
                                    }
                                }

                                Spacer(modifier = Modifier.height(8.dp))

                                Text("Preset", color = NleColors.TextMuted, fontSize = 11.sp)
                                Row {
                                    listOf(
                                        Triple("YouTube", 1080, "16:9"),
                                        Triple("Shorts", 1080, "9:16"),
                                        Triple("Square", 1080, "1:1"),
                                        Triple("Web", 720, "16:9"),
                                    ).forEach { (name, h, ar) ->
                                        TextButton(onClick = {
                                            exportHeight = h
                                            exportAspect = ar
                                        }) {
                                            Text(name, color = NleColors.Text, fontSize = 11.sp)
                                        }
                                    }
                                }

                                Spacer(modifier = Modifier.height(8.dp))

                                Text("Audio Codec", color = NleColors.TextMuted, fontSize = 11.sp)
                                Column {
                                    supportedCodecs.forEach { codec ->
                                        val isSelected = audioCodec == codec
                                        TextButton(
                                            onClick = { audioCodec = codec },
                                            modifier = Modifier.fillMaxWidth(),
                                            colors = ButtonDefaults.textButtonColors(
                                                contentColor = if (isSelected) NleColors.Accent else NleColors.TextMuted,
                                            ),
                                        ) {
                                            Text(
                                                codec.name + (if (isSelected) " ✓" else ""),
                                                color = if (isSelected) NleColors.Accent else NleColors.Text,
                                                fontSize = 10.sp,
                                            )
                                        }
                                    }
                                }

                                Spacer(modifier = Modifier.height(8.dp))

                                Text("Sample Rate", color = NleColors.TextMuted, fontSize = 11.sp)
                                Row {
                                    listOf(44100, 48000, 96000).forEach { sr ->
                                        TextButton(onClick = { audioSampleRate = sr }) {
                                            Text(
                                                if (audioSampleRate == sr) "${sr}Hz ✓" else "${sr}Hz",
                                                color = if (audioSampleRate == sr) NleColors.Accent else NleColors.Text,
                                                fontSize = 10.sp,
                                            )
                                        }
                                    }
                                }

                                Text("Channels", color = NleColors.TextMuted, fontSize = 11.sp)
                                Row {
                                    listOf(1, 2).forEach { ch ->
                                        TextButton(onClick = { audioChannels = ch }) {
                                            Text(
                                                if (audioChannels == ch) "$ch ✓" else "$ch",
                                                color = if (audioChannels == ch) NleColors.Accent else NleColors.Text,
                                                fontSize = 10.sp,
                                            )
                                        }
                                    }
                                }

                                Text("Bit Rate (kbps)", color = NleColors.TextMuted, fontSize = 11.sp)
                                Row {
                                    listOf(64_000, 128_000, 256_000, 320_000).forEach { br ->
                                        TextButton(onClick = { audioBitRate = br }) {
                                            Text(
                                                if (audioBitRate == br) "${br / 1000}k ✓" else "${br / 1000}k",
                                                color = if (audioBitRate == br) NleColors.Accent else NleColors.Text,
                                                fontSize = 10.sp,
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    }
                    exportError?.let { Text(it, color = NleColors.AccentRed, fontSize = 12.sp) }
                }
            },
            confirmButton = {
                if (exportResult != null) {
                    TextButton(onClick = {
                        exportOpen = false
                        exportResult = null
                    }) { Text("Done") }
                } else if (!exporting) {
                    TextButton(onClick = {
                        exporting = true
                        exportProgress = 0f
                        exportError = null
                        scope.launch {
                            try {
                                val aspectParts = exportAspect.split(":")
                                val aspectW = aspectParts.getOrNull(0)?.toIntOrNull() ?: 16
                                val aspectH = aspectParts.getOrNull(1)?.toIntOrNull() ?: 9
                                val width = ((exportHeight * aspectW / aspectH) / 2) * 2
                                val file = File(
                                    context.filesDir,
                                    "exports/${project.name.replace(' ', '_')}-${System.currentTimeMillis()}.mp4",
                                )
                                val audioConfig = AudioExportConfig(
                                    codec = audioCodec,
                                    sampleRate = audioSampleRate,
                                    channelCount = audioChannels,
                                    bitRate = audioBitRate,
                                )
                                val result = Exporter(context).export(
                                    project = project,
                                    outFile = file,
                                    width = width,
                                    height = exportHeight,
                                    onProgress = { exportProgress = it },
                                    audioConfig = audioConfig,
                                )
                                exportResult = result.path
                            } catch (e: Exception) {
                                exportError = e.message ?: "Export failed"
                            } finally {
                                exporting = false
                            }
                        }
                    }) { Text("Export") }
                }
            },
            dismissButton = {
                if (!exporting) {
                    TextButton(onClick = { exportOpen = false }) { Text("Cancel") }
                }
            },
            containerColor = NleColors.Panel,
        )
    }

    // Rename preset dialog.
    if (showRenameDialog && presetToRenameId != null) {
        AlertDialog(
            onDismissRequest = { showRenameDialog = false },
            title = { Text("Rename Preset") },
            text = {
                Column {
                    OutlinedTextField(
                        value = renameInput,
                        onValueChange = { renameInput = it },
                        placeholder = { Text("New name", fontSize = 12.sp) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    confirmRename()
                }) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { showRenameDialog = false }) { Text("Cancel") }
            },
            containerColor = NleColors.Panel,
        )
    }

    // ---- Text editor: text lives on the clip in [project], so it survives
    // selection changes, timeline edits, autosave and reopening the project. ----
    if (showTextEditor) {
        val textClip = selected?.takeIf { clip ->
            project.tracks.any { t -> t.kind == TrackKind.Text && t.clips.any { c -> c.id == clip.id } }
        }
        AlertDialog(
            onDismissRequest = { showTextEditor = false },
            title = { Text("Edit Text") },
            text = {
                Column(modifier = Modifier.fillMaxWidth()) {
                    if (textClip == null) {
                        Text(
                            "Select a text clip on the timeline.",
                            color = NleColors.TextMuted,
                            fontSize = 12.sp,
                        )
                    } else {
                        OutlinedTextField(
                            value = textClip.text.orEmpty(),
                            onValueChange = { value ->
                                updateClip(
                                    textClip.id,
                                    { it.copy(text = value, name = value.take(24).ifBlank { "Text" }) },
                                    recordUndo = false,
                                )
                            },
                            placeholder = { Text("Type caption text…", fontSize = 12.sp) },
                            modifier = Modifier.fillMaxWidth(),
                            maxLines = 4,
                        )
                        Spacer(modifier = Modifier.height(8.dp))
                        Text(
                            "Size  " + if (textClip.textSizeSp > 0f) "${textClip.textSizeSp.toInt()}sp" else "Auto",
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = textClip.textSizeSp.coerceIn(0f, 72f),
                            onValueChange = { v ->
                                updateClip(textClip.id, { it.copy(textSizeSp = v) }, recordUndo = false)
                            },
                            valueRange = 0f..72f,
                        )
                        Row {
                            listOf(
                                -1 to "Auto",
                                android.graphics.Color.WHITE to "White",
                                android.graphics.Color.YELLOW to "Yellow",
                                android.graphics.Color.RED to "Red",
                                android.graphics.Color.BLACK to "Black",
                            ).forEach { (argb, label) ->
                                TextButton(onClick = {
                                    updateClip(textClip.id, { it.copy(textColorArgb = argb) }, recordUndo = false)
                                }) {
                                    Text(
                                        (if (textClip.textColorArgb == argb) "$label ✓" else label),
                                        color = NleColors.Text,
                                        fontSize = 11.sp,
                                    )
                                }
                            }
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Text(
                            "Saved automatically · ${textClip.duration} frames",
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                    }
                }
            },
            confirmButton = { TextButton(onClick = { showTextEditor = false }) { Text("Done") } },
            containerColor = NleColors.Panel,
        )
    }

    // ---- Audio Editor: waveform, gain, fade in/out and track mute ----
    if (showAudioEditor) {
        val audioClip = selected
        val audioTrack = audioClip?.let { c ->
            project.tracks.firstOrNull { t -> t.clips.any { it.id == c.id } }
        }
        AlertDialog(
            onDismissRequest = { showAudioEditor = false },
            title = { Text("Audio Editor") },
            text = {
                Column(modifier = Modifier.fillMaxWidth()) {
                    if (audioClip == null) {
                        Text("Select a clip on the timeline first.", color = NleColors.TextMuted, fontSize = 12.sp)
                    } else {
                        val maxFade = (audioClip.duration / 2).coerceAtLeast(0)
                        Text(audioClip.name, color = NleColors.Text, fontSize = 12.sp)
                        Spacer(modifier = Modifier.height(8.dp))
                        WaveformView(
                            mediaPath = audioClip.mediaPath,
                            color = NleColors.Accent,
                            modifier = Modifier
                                .fillMaxWidth()
                                .height(72.dp)
                                .background(NleColors.Timeline, RoundedCornerShape(6.dp)),
                        )
                        Spacer(modifier = Modifier.height(12.dp))
                        Text(
                            "Gain  %.2fx".format(audioClip.volume),
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = audioClip.volume.coerceIn(0f, 2f),
                            onValueChange = { v ->
                                updateClip(audioClip.id, { it.copy(volume = v) }, recordUndo = false)
                            },
                            valueRange = 0f..2f,
                        )
                        if (maxFade > 0) {
                            Text(
                                "Fade In  ${audioClip.fadeInFrames} frames",
                                color = NleColors.TextMuted,
                                fontSize = 11.sp,
                            )
                            Slider(
                                value = audioClip.fadeInFrames.toFloat().coerceIn(0f, maxFade.toFloat()),
                                onValueChange = { v ->
                                    updateClip(
                                        audioClip.id,
                                        { it.copy(fadeInFrames = v.toInt()) },
                                        recordUndo = false,
                                    )
                                },
                                valueRange = 0f..maxFade.toFloat(),
                            )
                            Text(
                                "Fade Out  ${audioClip.fadeOutFrames} frames",
                                color = NleColors.TextMuted,
                                fontSize = 11.sp,
                            )
                            Slider(
                                value = audioClip.fadeOutFrames.toFloat().coerceIn(0f, maxFade.toFloat()),
                                onValueChange = { v ->
                                    updateClip(
                                        audioClip.id,
                                        { it.copy(fadeOutFrames = v.toInt()) },
                                        recordUndo = false,
                                    )
                                },
                                valueRange = 0f..maxFade.toFloat(),
                            )
                        }
                        Text("Fade Curve", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row {
                            listOf("linear" to "Linear", "equal" to "Equal power", "smooth" to "Smooth").forEach { (shape, label) ->
                                TextButton(onClick = {
                                    updateClip(audioClip.id, { it.copy(fadeCurve = shape) }, recordUndo = false)
                                }) {
                                    Text(
                                        if (audioClip.fadeCurve == shape) "$label ✓" else label,
                                        color = if (audioClip.fadeCurve == shape) NleColors.Accent else NleColors.Text,
                                        fontSize = 11.sp,
                                    )
                                }
                            }
                        }
                        TextButton(
                            enabled = !removingSilence && audioClip.mediaPath != null,
                            onClick = {
                                val clip = audioClip
                                val trackId = audioTrack?.id ?: return@TextButton
                                val uri = Uri.parse(clip.mediaPath!!)
                                removingSilence = true
                                scope.launch {
                                    try {
                                        val fileRanges = SilenceScan.ranges(context, uri, project.fps)
                                        val clipStart = clip.start
                                        val clipEnd = clip.end
                                        val tl = fileRanges
                                            .map { (f1, f2) -> (clipStart + (f1 - clip.sourceIn)) to (clipStart + (f2 - clip.sourceIn)) }
                                            .map { (a, b) -> maxOf(clipStart, a) to minOf(clipEnd, b) }
                                            .filter { it.second > it.first }
                                        if (tl.isEmpty()) {
                                            exportError = "No silence found in this clip"
                                        } else {
                                            apply(project.removeRanges(trackId, tl))
                                            exportError = "Removed " + tl.size + " silent section(s)"
                                        }
                                    } finally {
                                        removingSilence = false
                                    }
                                }
                            },
                        ) { Text(if (removingSilence) "Analysing…" else "Remove silence", fontSize = 11.sp) }
                        if (exportError != null) {
                            Text(exportError ?: "", color = NleColors.TextMuted, fontSize = 10.sp)
                        }
                        Spacer(modifier = Modifier.height(12.dp))
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("Duck under other audio", color = NleColors.Text, fontSize = 12.sp)
                            Spacer(modifier = Modifier.weight(1f))
                            Switch(
                                checked = audioClip.ducking,
                                onCheckedChange = { v ->
                                    updateClip(audioClip.id, { it.copy(ducking = v) }, recordUndo = false)
                                },
                            )
                        }
                        if (audioClip.ducking) {
                            Text(
                                "Ducked level  ${(audioClip.duckDepth * 100).toInt()}%",
                                color = NleColors.TextMuted,
                                fontSize = 11.sp,
                            )
                            Slider(
                                value = audioClip.duckDepth,
                                onValueChange = { v ->
                                    updateClip(audioClip.id, { it.copy(duckDepth = v) }, recordUndo = false)
                                },
                                valueRange = 0f..1f,
                            )
                        }
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("Normalize loudness", color = NleColors.Text, fontSize = 12.sp)
                            Spacer(modifier = Modifier.weight(1f))
                            Switch(
                                checked = audioClip.normalizeLoudness,
                                onCheckedChange = { v ->
                                    updateClip(audioClip.id, { it.copy(normalizeLoudness = v) }, recordUndo = false)
                                },
                            )
                        }
                        if (audioTrack != null) {
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text("Mute ${audioTrack.name} track", color = NleColors.Text, fontSize = 12.sp)
                                Spacer(modifier = Modifier.weight(1f))
                                Switch(
                                    checked = audioTrack.muted,
                                    onCheckedChange = { muted ->
                                        apply(
                                            project.copy(
                                                tracks = project.tracks.map { t ->
                                                    if (t.id == audioTrack.id) t.copy(muted = muted) else t
                                                },
                                            ),
                                        )
                                    },
                                )
                            }
                        }
                        TextButton(onClick = {
                            updateClip(audioClip.id) {
                                it.copy(volume = 1f, fadeInFrames = 0, fadeOutFrames = 0)
                            }
                        }) { Text("Reset Audio", fontSize = 11.sp) }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { showAudioEditor = false }) { Text("Done") } },
            containerColor = NleColors.Panel,
        )
    }

    // ---- Video Adjustments: brightness, contrast, saturation and rotation ----
    if (showAdjust) {
        val adjustClip = selected
        AlertDialog(
            onDismissRequest = { showAdjust = false },
            title = { Text("Video Adjustments") },
            text = {
                Column(modifier = Modifier.fillMaxWidth()) {
                    if (adjustClip == null) {
                        Text("Select a clip on the timeline first.", color = NleColors.TextMuted, fontSize = 12.sp)
                    } else {
                        Text(
                            "Brightness  %+.2f".format(adjustClip.brightness),
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = adjustClip.brightness.coerceIn(-0.5f, 0.5f),
                            onValueChange = { v ->
                                updateClip(adjustClip.id, { it.copy(brightness = v) }, recordUndo = false)
                            },
                            valueRange = -0.5f..0.5f,
                        )
                        Text(
                            "Contrast  %.2f".format(adjustClip.contrast),
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = adjustClip.contrast.coerceIn(0.5f, 1.5f),
                            onValueChange = { v ->
                                updateClip(adjustClip.id, { it.copy(contrast = v) }, recordUndo = false)
                            },
                            valueRange = 0.5f..1.5f,
                        )
                        Text(
                            "Saturation  %.2f".format(adjustClip.saturation),
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = adjustClip.saturation.coerceIn(0f, 2f),
                            onValueChange = { v ->
                                updateClip(adjustClip.id, { it.copy(saturation = v) }, recordUndo = false)
                            },
                            valueRange = 0f..2f,
                        )
                        Text(
                            "Vibrance  %+.2f".format(adjustClip.vibrance),
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = adjustClip.vibrance.coerceIn(-1f, 1f),
                            onValueChange = { v ->
                                updateClip(adjustClip.id, { it.copy(vibrance = v) }, recordUndo = false)
                            },
                            valueRange = -1f..1f,
                        )
                        Text(
                            "Temperature  %+.2f".format(adjustClip.temperature),
                            color = NleColors.TextMuted,
                            fontSize = 11.sp,
                        )
                        Slider(
                            value = adjustClip.temperature.coerceIn(-1f, 1f),
                            onValueChange = { v ->
                                updateClip(adjustClip.id, { it.copy(temperature = v) }, recordUndo = false)
                            },
                            valueRange = -1f..1f,
                        )

                        listOf(
                            Triple("Lift", adjustClip.lift, { v: Float -> updateClip(adjustClip.id, { it.copy(lift = v) }, recordUndo = false) }),
                            Triple("Gamma", adjustClip.gammaWheel, { v: Float -> updateClip(adjustClip.id, { it.copy(gammaWheel = v) }, recordUndo = false) }),
                            Triple("Gain", adjustClip.gainWheel, { v: Float -> updateClip(adjustClip.id, { it.copy(gainWheel = v) }, recordUndo = false) }),
                            Triple("Tone curve", adjustClip.toneCurve, { v: Float -> updateClip(adjustClip.id, { it.copy(toneCurve = v) }, recordUndo = false) }),
                        ).forEach { (label, value, setter) ->
                            Text(
                                "$label  %+.2f".format(value),
                                color = NleColors.TextMuted,
                                fontSize = 11.sp,
                            )
                            Slider(
                                value = value.coerceIn(-1f, 1f),
                                onValueChange = setter,
                                valueRange = -1f..1f,
                            )
                        }

                        Spacer(modifier = Modifier.height(8.dp))
                        Text("Rotation", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row {
                            listOf(0, 90, 180, 270).forEach { deg ->
                                TextButton(onClick = {
                                    updateClip(adjustClip.id) { it.copy(rotation = deg) }
                                }) {
                                    Text(
                                        if (adjustClip.rotation == deg) "$deg° ✓" else "$deg°",
                                        color = if (adjustClip.rotation == deg) NleColors.Accent else NleColors.Text,
                                        fontSize = 11.sp,
                                    )
                                }
                            }
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Text("Stabilization", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("Stabilize clip", color = NleColors.Text, fontSize = 12.sp)
                            Spacer(modifier = Modifier.weight(1f))
                            Switch(
                                checked = adjustClip.stabilize,
                                onCheckedChange = { v ->
                                    updateClip(adjustClip.id, { it.copy(stabilize = v) }, recordUndo = false)
                                },
                            )
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Text("Chroma Key", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text("Remove key colour", color = NleColors.Text, fontSize = 12.sp)
                            Spacer(modifier = Modifier.weight(1f))
                            Switch(
                                checked = adjustClip.chromaKeyEnabled,
                                onCheckedChange = { v ->
                                    updateClip(adjustClip.id, { it.copy(chromaKeyEnabled = v) }, recordUndo = false)
                                },
                            )
                        }
                        Row {
                            listOf(false to "Green", true to "Blue").forEach { (blue, label) ->
                                TextButton(onClick = {
                                    updateClip(adjustClip.id, { it.copy(chromaBlue = blue) }, recordUndo = false)
                                }) {
                                    Text(
                                        if (adjustClip.chromaBlue == blue) "$label ✓" else label,
                                        color = if (adjustClip.chromaBlue == blue) NleColors.Accent else NleColors.Text,
                                        fontSize = 11.sp,
                                    )
                                }
                            }
                        }
                        Text("Tolerance", color = NleColors.TextMuted, fontSize = 11.sp)
                        Slider(
                            value = adjustClip.chromaTolerance,
                            onValueChange = { v ->
                                updateClip(adjustClip.id, { it.copy(chromaTolerance = v) }, recordUndo = false)
                            },
                            valueRange = 0.05f..0.9f,
                            enabled = adjustClip.chromaKeyEnabled,
                        )
                        Spacer(modifier = Modifier.height(8.dp))
                        Text("Look (LUT)", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row {
                            listOf(null, "Warm", "Cool", "Vintage", "Mono", "Vivid").forEach { look ->
                                TextButton(onClick = {
                                    updateClip(adjustClip.id, { it.copy(lutFilter = look) }, recordUndo = false)
                                }) {
                                    Text(
                                        (look ?: "None") + if (adjustClip.lutFilter == look) " ✓" else "",
                                        color = if (adjustClip.lutFilter == look) NleColors.Accent else NleColors.Text,
                                        fontSize = 11.sp,
                                    )
                                }
                            }
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Text("Speed Curve", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row {
                            listOf("None", "Montage", "Hero", "Bullet", "JumpCut").forEach { preset ->
                                TextButton(onClick = {
                                    updateClip(adjustClip.id) {
                                        it.copy(speedRamp = if (preset == "None") emptyList() else speedRampPreset(preset, it.duration))
                                    }
                                }) {
                                    Text(
                                        preset,
                                        color = NleColors.Text,
                                        fontSize = 11.sp,
                                    )
                                }
                            }
                        }
                        Spacer(modifier = Modifier.height(8.dp))
                        Text("Templates", color = NleColors.TextMuted, fontSize = 11.sp)
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            OutlinedTextField(
                                value = newTemplateName,
                                onValueChange = { newTemplateName = it },
                                placeholder = { Text("Template name", fontSize = 11.sp) },
                                singleLine = true,
                                modifier = Modifier.weight(1f),
                            )
                            Button(onClick = {
                                val name = newTemplateName.trim().ifBlank { "My template" }
                                scope.launch {
                                    store.saveClipTemplate(path, adjustClip.toTemplate(name))
                                    clipTemplates = store.loadClipTemplates(path)
                                    newTemplateName = ""
                                }
                            }) { Text("Save", fontSize = 11.sp) }
                        }
                        clipTemplates.forEach { template ->
                            Row(verticalAlignment = Alignment.CenterVertically) {
                                Text(template.name, color = NleColors.Text, fontSize = 12.sp, modifier = Modifier.weight(1f))
                                TextButton(onClick = {
                                    updateClip(adjustClip.id) { it.applyTemplate(template) }
                                }) { Text("Apply", fontSize = 11.sp) }
                                TextButton(onClick = {
                                    scope.launch {
                                        store.deleteClipTemplate(path, template.id)
                                        clipTemplates = store.loadClipTemplates(path)
                                    }
                                }) { Text("Delete", fontSize = 11.sp, color = NleColors.AccentRed) }
                            }
                        }
                        TextButton(onClick = {
                            updateClip(adjustClip.id) {
                                it.copy(brightness = 0f, contrast = 1f, saturation = 1f, rotation = 0)
                            }
                        }) { Text("Reset Adjustments", fontSize = 11.sp) }
                    }
                }
            },
            confirmButton = { TextButton(onClick = { showAdjust = false }) { Text("Done") } },
            containerColor = NleColors.Panel,
        )
    }

    if (picking) {
        PickerScreen(onClose = { picking = false }, onAdd = { addMedia(it) })
    }
}
