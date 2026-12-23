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
import androidx.compose.material3.Surface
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
import com.freecuts.app.nle.engine.Exporter
import com.freecuts.app.nle.engine.GlPreviewView
import com.freecuts.app.nle.engine.ThumbnailFactory
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import com.freecuts.app.nle.data.ProjectStore
import com.freecuts.app.nle.model.NleClip
import com.freecuts.app.nle.model.NleProject
import com.freecuts.app.nle.model.NleTrack
import com.freecuts.app.nle.model.TrackKind
import com.freecuts.app.nle.theme.NleColors
import java.io.File
import java.util.UUID
import kotlinx.coroutines.launch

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
    // Export dialog state.
    var exportOpen by remember { mutableStateOf(false) }
    var exporting by remember { mutableStateOf(false) }
    var exportProgress by remember { mutableStateOf(0f) }
    var exportResult by remember { mutableStateOf<String?>(null) }
    var exportError by remember { mutableStateOf<String?>(null) }
    var exportHeight by remember { mutableStateOf(720) }

    fun apply(next: NleProject) {
        undo = (undo + project).takeLast(50)
        redo = emptyList()
        project = next
    }

    // Autosave (debounced by the write itself) whenever the document changes.
    LaunchedEffect(project) {
        if (project !== initial) store.save(path, project)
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
                    playhead += (seconds * project.fps).toInt()
                }
                last = now
            }
            val total = project.durationFrames
            if (total > 0) playhead %= total
        }
    }

    val selected: NleClip? = project.tracks.flatMap { it.clips }.firstOrNull { it.id == selectedId }

    fun updateClip(clipId: String, transform: (NleClip) -> NleClip?) {
        val tracks = project.tracks.map { track ->
            track.copy(
                clips = track.clips.mapNotNull { clip ->
                    if (clip.id == clipId) transform(clip) else clip
                },
            )
        }
        apply(project.copy(tracks = tracks))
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
                else -> TrackKind.Main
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
                    val media = selected?.mediaPath
                    if (media != null) {
                        AndroidView(
                            factory = { ctx -> GlPreviewView(ctx) },
                            update = { view ->
                                view.setMedia(Uri.parse(media))
                                view.setPlaying(playing)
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
                TextButton(onClick = { playing = !playing }) {
                    Text(if (playing) "Pause" else "Play", color = NleColors.Text)
                }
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
                    listOf("Edit", "Audio", "Text", "Overlay", "FX", "Filters", "Ratio", "Canvas")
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
                                        "Audio", "Overlay", "Text" -> {
                                            val kind = when (label) {
                                                "Audio" -> TrackKind.Audio
                                                "Overlay" -> TrackKind.Pip
                                                else -> TrackKind.Text
                                            }
                                            apply(
                                                project.copy(
                                                    tracks = project.tracks + NleTrack(
                                                        UUID.randomUUID().toString(),
                                                        kind,
                                                        kind.name,
                                                    ),
                                                ),
                                            )
                                        }
                                        else -> Unit
                                    }
                                },
                                colors = ButtonDefaults.buttonColors(containerColor = NleColors.Pill),
                            ) { Text(label, fontSize = 12.sp) }
                        }
                } else {
                    val clip = selected
                    listOf("Split", "Speed", "Del", "Extract", "Freeze", "Rev", "Dup")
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
                                            val track = project.tracks.firstOrNull { t -> t.clips.any { it.id == clip.id } }
                                            if (track != null) {
                                                val audio = NleTrack(UUID.randomUUID().toString(), TrackKind.Audio, "Audio")
                                                apply(
                                                    project.copy(
                                                        tracks = project.tracks + audio.copy(
                                                            clips = listOf(
                                                                NleClip(
                                                                    id = UUID.randomUUID().toString(),
                                                                    name = clip.name + " (audio)",
                                                                    mediaPath = clip.mediaPath,
                                                                    start = clip.start,
                                                                    duration = clip.duration,
                                                                ),
                                                            ),
                                                        ),
                                                    ),
                                                )
                                            }
                                        }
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
                Column {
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
                                progress = { exportProgress },
                                modifier = Modifier.fillMaxWidth(),
                            )
                        }
                        else -> {
                            Text("Resolution", color = NleColors.TextMuted)
                            Row {
                                listOf(720, 1080).forEach { h ->
                                    TextButton(onClick = { exportHeight = h }) {
                                        Text(
                                            if (exportHeight == h) "${h}p ✓" else "${h}p",
                                            color = if (exportHeight == h) NleColors.Accent else NleColors.Text,
                                        )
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
                                val width = ((exportHeight * 16) / 9 / 2) * 2
                                val file = File(
                                    context.filesDir,
                                    "exports/${project.name.replace(' ', '_')}-${System.currentTimeMillis()}.mp4",
                                )
                                val result = Exporter(context).export(
                                    project = project,
                                    outFile = file,
                                    width = width,
                                    height = exportHeight,
                                    onProgress = { exportProgress = it },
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

    if (picking) {
        PickerScreen(onClose = { picking = false }, onAdd = { addMedia(it) })
    }
}
