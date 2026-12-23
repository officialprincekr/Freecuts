package com.freecuts.app.nle.ui

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import com.freecuts.app.nle.theme.NleTheme

/** Native NLE entry point (Compose). */
class NleActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            NleTheme {
                NleApp()
            }
        }
    }
}
