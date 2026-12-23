package com.freecuts.app.nle.ui

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.weight
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import com.freecuts.app.nle.theme.NleColors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

enum class MediaKind { Video, Photo, Audio }

/** One item from the device gallery. */
data class DeviceMedia(
    val uri: Uri,
    val name: String,
    val kind: MediaKind,
    val durationMs: Long,
)

private fun mediaPermissions(): Array<String> =
    if (Build.VERSION.SDK_INT >= 33) {
        arrayOf(
            Manifest.permission.READ_MEDIA_VIDEO,
            Manifest.permission.READ_MEDIA_IMAGES,
            Manifest.permission.READ_MEDIA_AUDIO,
        )
    } else {
        arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
    }

private fun hasMediaPermission(context: Context): Boolean =
    mediaPermissions().all {
        ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED
    }

/** Reads videos, photos and audio from MediaStore (offline, on device). */
fun queryDeviceMedia(context: Context): List<DeviceMedia> {
    val out = mutableListOf<DeviceMedia>()
    val collection = MediaStore.Files.getContentUri("external")
    val id = MediaStore.Files.FileColumns._ID
    val name = MediaStore.Files.FileColumns.DISPLAY_NAME
    val mime = MediaStore.Files.FileColumns.MIME_TYPE
    val duration = MediaStore.Files.FileColumns.DURATION
    val type = MediaStore.Files.FileColumns.MEDIA_TYPE
    val projection = arrayOf(id, name, mime, duration, type)
    val selection =
        "$type IN (?, ?, ?)"
    val args = arrayOf(
        MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO.toString(),
        MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE.toString(),
        MediaStore.Files.FileColumns.MEDIA_TYPE_AUDIO.toString(),
    )
    context.contentResolver.query(
        collection,
        projection,
        selection,
        args,
        MediaStore.Files.FileColumns.DATE_ADDED + " DESC",
    )?.use { cursor ->
        val idCol = cursor.getColumnIndexOrThrow(id)
        val nameCol = cursor.getColumnIndexOrThrow(name)
        val mimeCol = cursor.getColumnIndexOrThrow(mime)
        val durCol = cursor.getColumnIndexOrThrow(duration)
        val typeCol = cursor.getColumnIndexOrThrow(type)
        while (cursor.moveToNext() && out.size < 600) {
            val rowId = cursor.getLong(idCol)
            val mimeType = cursor.getString(mimeCol) ?: ""
            val kind = when {
                mimeType.startsWith("video/") -> MediaKind.Video
                mimeType.startsWith("image/") -> MediaKind.Photo
                else -> MediaKind.Audio
            }
            val rowType = cursor.getInt(typeCol)
            val baseUri = when (rowType) {
                MediaStore.Files.FileColumns.MEDIA_TYPE_VIDEO ->
                    MediaStore.Video.Media.EXTERNAL_CONTENT_URI
                MediaStore.Files.FileColumns.MEDIA_TYPE_IMAGE ->
                    MediaStore.Images.Media.EXTERNAL_CONTENT_URI
                else -> MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
            }
            out.add(
                DeviceMedia(
                    uri = Uri.withAppendedPath(baseUri, rowId.toString()),
                    name = cursor.getString(nameCol) ?: "clip",
                    kind = kind,
                    durationMs = cursor.getLong(durCol),
                ),
            )
        }
    }
    return out
}

/** Media picker: albums header, All|Vid|Photo tabs, numbered grid, tray. */
@Composable
fun PickerScreen(
    onClose: () -> Unit,
    onAdd: (List<DeviceMedia>) -> Unit,
) {
    val context = LocalContext.current
    var granted by remember { mutableStateOf(hasMediaPermission(context)) }
    val ask = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestMultiplePermissions(),
    ) { granted = hasMediaPermission(context) }
    var items by remember { mutableStateOf<List<DeviceMedia>>(emptyList()) }
    var tab by remember { mutableStateOf(0) } // 0 all, 1 video, 2 photo
    var picked by remember { mutableStateOf<Set<Int>>(emptySet()) }

    LaunchedEffect(granted) {
        if (granted) {
            items = withContext(Dispatchers.IO) { queryDeviceMedia(context) }
        } else {
            ask.launch(mediaPermissions())
        }
    }

    val shown = items.filter {
        when (tab) {
            1 -> it.kind == MediaKind.Video
            2 -> it.kind == MediaKind.Photo
            else -> true
        }
    }

    Surface(modifier = Modifier.fillMaxSize(), color = NleColors.Canvas) {
        Column(modifier = Modifier.fillMaxSize().padding(12.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                TextButton(onClick = onClose) { Text("X", color = NleColors.Text) }
                Text(
                    "Albums",
                    color = NleColors.Text,
                    fontWeight = FontWeight.SemiBold,
                    fontSize = 16.sp,
                )
                Spacer(modifier = Modifier.weight(1f))
                Text("${items.size} items", color = NleColors.TextMuted, fontSize = 12.sp)
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.padding(vertical = 8.dp)) {
                listOf("All", "Vid", "Photo").forEachIndexed { index, label ->
                    val active = tab == index
                    TextButton(onClick = { tab = index }) {
                        Text(
                            label,
                            color = if (active) NleColors.Accent else NleColors.TextMuted,
                            fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                        )
                    }
                }
            }
            if (!granted) {
                Text("Grant media access to see your videos.", color = NleColors.TextMuted)
            }
            LazyVerticalGrid(
                columns = GridCells.Fixed(3),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
                modifier = Modifier.weight(1f).fillMaxWidth(),
            ) {
                itemsIndexed(shown) { index, item ->
                    val isPicked = picked.contains(index)
                    Box(
                        modifier = Modifier
                            .aspectRatio(1f)
                            .padding(2.dp),
                        contentAlignment = Alignment.BottomStart,
                    ) {
                        Button(
                            onClick = {
                                picked = if (isPicked) picked - index else picked + index
                            },
                            modifier = Modifier.fillMaxSize(),
                            colors = ButtonDefaults.buttonColors(
                                containerColor = if (isPicked) {
                                    NleColors.Accent.copy(alpha = 0.35f)
                                } else {
                                    NleColors.Panel
                                },
                            ),
                            contentPadding = androidx.compose.foundation.layout.PaddingValues(4.dp),
                        ) {
                            Column {
                                Text(
                                    "${index + 1}",
                                    color = NleColors.Text,
                                    fontWeight = FontWeight.Bold,
                                    fontSize = 18.sp,
                                )
                                Text(
                                    item.name.take(14),
                                    color = NleColors.TextMuted,
                                    fontSize = 10.sp,
                                    maxLines = 1,
                                )
                            }
                        }
                    }
                }
            }
            Row(
                modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Proxy / HD", color = NleColors.TextMuted, fontSize = 12.sp)
                Spacer(modifier = Modifier.weight(1f))
                Button(
                    enabled = picked.isNotEmpty(),
                    onClick = {
                        onAdd(picked.map { shown[it] })
                        picked = emptySet()
                    },
                    colors = ButtonDefaults.buttonColors(containerColor = NleColors.Accent),
                ) {
                    Text("Add (${picked.size})", color = Color.Black)
                }
            }
            Spacer(modifier = Modifier.height(4.dp))
        }
    }
}
