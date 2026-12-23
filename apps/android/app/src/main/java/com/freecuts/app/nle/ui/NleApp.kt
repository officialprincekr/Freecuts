package com.freecuts.app.nle.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import com.freecuts.app.nle.data.ProjectStore
import com.freecuts.app.nle.model.NleProject

/** Top-level destinations. */
sealed interface Screen {
    data object Hub : Screen
    data class Editor(val path: String, val project: NleProject) : Screen
}

@Composable
fun NleApp() {
    val context = LocalContext.current
    val store = remember { ProjectStore(context) }
    var screen by remember { mutableStateOf<Screen>(Screen.Hub) }

    when (val current = screen) {
        is Screen.Hub ->
            HubScreen(
                store = store,
                onCreate = { name ->
                    val path = store.newPath(name)
                    screen = Screen.Editor(path, NleProject(name = name))
                },
                onOpen = { path, project -> screen = Screen.Editor(path, project) },
            )
        is Screen.Editor ->
            EditorScreen(
                path = current.path,
                initial = current.project,
                store = store,
                onClose = { screen = Screen.Hub },
            )
    }
}
