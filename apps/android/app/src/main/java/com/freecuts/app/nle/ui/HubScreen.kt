package com.freecuts.app.nle.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.freecuts.app.nle.data.DraftEntity
import com.freecuts.app.nle.data.ProjectStore
import com.freecuts.app.nle.model.NleProject
import com.freecuts.app.nle.theme.NleColors
import kotlinx.coroutines.launch

/** Project hub: wordmark bar, New project, two-column drafts. */
@Composable
fun HubScreen(
    store: ProjectStore,
    onCreate: (String) -> Unit,
    onOpen: (String, NleProject) -> Unit,
) {
    val drafts by store.drafts.collectAsState(initial = emptyList())
    val scope = rememberCoroutineScope()
    var creating by remember { mutableStateOf(false) }
    var newName by remember { mutableStateOf("") }
    var menuFor by remember { mutableStateOf<String?>(null) }
    var renaming by remember { mutableStateOf<DraftEntity?>(null) }
    var renameText by remember { mutableStateOf("") }

    Surface(modifier = Modifier.fillMaxSize(), color = NleColors.Canvas) {
        Column(modifier = Modifier.fillMaxSize().padding(12.dp)) {
            // 56dp bar: wordmark, settings.
            Row(
                modifier = Modifier.fillMaxWidth().height(56.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    "FreeCuts",
                    color = NleColors.Text,
                    fontWeight = FontWeight.Bold,
                    fontSize = 20.sp,
                )
                Spacer(modifier = Modifier.weight(1f))
                Text("Settings", color = NleColors.TextMuted, fontSize = 12.sp)
            }
            Button(
                onClick = { creating = true },
                modifier = Modifier.fillMaxWidth().height(48.dp),
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(containerColor = NleColors.Accent),
            ) {
                Text("+ New project", color = Color.Black, fontWeight = FontWeight.SemiBold)
            }
            Spacer(modifier = Modifier.height(12.dp))
            if (drafts.isEmpty()) {
                Text(
                    "No drafts yet - create one above.",
                    color = NleColors.TextMuted,
                    fontSize = 13.sp,
                )
            }
            LazyVerticalGrid(
                columns = GridCells.Fixed(2),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                modifier = Modifier.fillMaxWidth().weight(1f),
            ) {
                items(drafts, key = { it.path }) { draft ->
                    Column {
                        Box(
                            modifier = Modifier
                                .fillMaxWidth()
                                .aspectRatio(16f / 9f)
                                .background(NleColors.Panel, RoundedCornerShape(10.dp))
                                .border(1.dp, NleColors.Border, RoundedCornerShape(10.dp))
                                .clickable {
                                    scope.launch {
                                        store.load(draft.path)?.let { onOpen(draft.path, it) }
                                    }
                                }
                                .padding(8.dp),
                        ) {
                            Text(
                                draft.name,
                                color = NleColors.Text,
                                fontSize = 13.sp,
                                fontWeight = FontWeight.SemiBold,
                            )
                            Text(
                                "${draft.resolution} · ${draft.durationFrames}f",
                                color = NleColors.TextMuted,
                                fontSize = 10.sp,
                                modifier = Modifier.align(Alignment.BottomStart),
                            )
                            Text(
                                "...",
                                color = NleColors.TextMuted,
                                fontSize = 16.sp,
                                modifier = Modifier
                                    .align(Alignment.TopEnd)
                                    .clickable { menuFor = if (menuFor == draft.path) null else draft.path },
                            )
                        }
                        if (menuFor == draft.path) {
                            Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                                TextButton(onClick = {
                                    renaming = draft
                                    renameText = draft.name
                                    menuFor = null
                                }) { Text("Rename", fontSize = 11.sp) }
                                TextButton(onClick = {
                                    menuFor = null
                                    scope.launch { store.duplicate(draft.path) }
                                }) { Text("Dup", fontSize = 11.sp) }
                                TextButton(onClick = {
                                    menuFor = null
                                    scope.launch { store.delete(draft.path) }
                                }) { Text("Del", fontSize = 11.sp, color = NleColors.AccentRed) }
                            }
                        }
                    }
                }
            }
        }
    }

    if (creating) {
        AlertDialog(
            onDismissRequest = { creating = false },
            title = { Text("New project") },
            text = {
                OutlinedTextField(
                    value = newName,
                    onValueChange = { newName = it },
                    label = { Text("Name") },
                    singleLine = true,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    creating = false
                    onCreate(newName.ifBlank { "Untitled" })
                    newName = ""
                }) { Text("Create") }
            },
            dismissButton = {
                TextButton(onClick = { creating = false }) { Text("Cancel") }
            },
            containerColor = NleColors.Panel,
        )
    }

    renaming?.let { draft ->
        AlertDialog(
            onDismissRequest = { renaming = null },
            title = { Text("Rename") },
            text = {
                OutlinedTextField(
                    value = renameText,
                    onValueChange = { renameText = it },
                    singleLine = true,
                )
            },
            confirmButton = {
                TextButton(onClick = {
                    val target = draft
                    renaming = null
                    scope.launch {
                        val project = store.load(target.path)
                        if (project != null) {
                            store.save(target.path, project.copy(name = renameText))
                        }
                    }
                }) { Text("Save") }
            },
            dismissButton = {
                TextButton(onClick = { renaming = null }) { Text("Cancel") }
            },
            containerColor = NleColors.Panel,
        )
    }
}
