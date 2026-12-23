package com.freecuts.app.ui

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Bundle
import android.os.Environment
import android.view.View
import android.widget.AdapterView
import android.widget.ArrayAdapter
import android.widget.Button
import android.widget.LinearLayout
import android.widget.Spinner
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import com.freecuts.app.R
import com.freecuts.app.editor.VideoEditor
import com.freecuts.app.model.Timeline
import com.freecuts.app.model.TimelineTrack
import com.freecuts.app.model.VideoClip
import com.freecuts.app.network.FreecutsTemplateLoader
import com.freecuts.app.network.ResourceManager
import java.io.File
import java.util.UUID

class MainActivity : AppCompatActivity() {

    private lateinit var videoEditor: VideoEditor
    private lateinit var resourceManager: ResourceManager
    private lateinit var freecutsLoader: FreecutsTemplateLoader

    // UI Components
    private lateinit var timelineContainer: LinearLayout
    private lateinit var btnImport: Button
    private lateinit var btnExport: Button
    private lateinit var btnTemplate: Button
    private lateinit var spinnerSpeed: Spinner
    private lateinit var tvTimelineInfo: TextView

    // State
    private var selectedClipId: String? = null
    private var isExporting = false

    // Request codes
    private val REQUEST_CODE_PERMISSIONS = 100
    private val REQUEST_CODE_PICK_VIDEO = 200

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContentView(R.layout.activity_main)

        // Initialize editor
        videoEditor = VideoEditor(this)
        resourceManager = ResourceManager(this)
        freecutsLoader = FreecutsTemplateLoader(this)

        // Find views
        timelineContainer = findViewById(R.id.timelineContainer)
        btnImport = findViewById(R.id.btnImport)
        btnExport = findViewById(R.id.btnExport)
        btnTemplate = findViewById(R.id.btnTemplate)
        spinnerSpeed = findViewById(R.id.spinnerSpeed)
        tvTimelineInfo = findViewById(R.id.tvTimelineInfo)

        // Setup speed spinner
        val speeds = arrayOf("0.5x", "0.75x", "1.0x", "1.25x", "1.5x", "2.0x")
        val speedAdapter = ArrayAdapter<String>(this, android.R.layout.simple_spinner_item, speeds)
        speedAdapter.setDropDownViewResource(android.R.layout.simple_spinner_dropdown_item)
        spinnerSpeed.adapter = speedAdapter
        spinnerSpeed.setSelection(2) // Default 1.0x
        spinnerSpeed.onItemSelectedListener = object : AdapterView.OnItemSelectedListener {
            override fun onItemSelected(parent: AdapterView<*>?, view: View?, position: Int, id: Long) {
                if (selectedClipId != null) {
                    val speedStr = position.toString().replace("x", "").toFloatOrNull() ?: 1.0f
                    videoEditor.setClipSpeed(selectedClipId!!, speedStr)
                    updateTimelineInfo()
                }
            }
            override fun onNothingSelected(parent: AdapterView<*>?) {}
        }

        // Button click listeners
        btnImport.setOnClickListener { checkPermissionsAndPickVideo() }
        btnExport.setOnClickListener { exportVideo() }
        btnTemplate.setOnClickListener { openTemplateSelector() }

        // Check permissions
        if (!hasPermissions()) {
            ActivityCompat.requestPermissions(
                this,
                arrayOf(
                    Manifest.permission.READ_EXTERNAL_STORAGE,
                    Manifest.permission.WRITE_EXTERNAL_STORAGE,
                    Manifest.permission.CAMERA,
                    Manifest.permission.RECORD_AUDIO
                ),
                REQUEST_CODE_PERMISSIONS
            )
        }

        // Load Freecuts templates
        loadFreecutsTemplates()

        // Update UI
        updateTimelineInfo()
    }

    private fun hasPermissions(): Boolean {
        return ContextCompat.checkSelfPermission(this, Manifest.permission.READ_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED &&
               ContextCompat.checkSelfPermission(this, Manifest.permission.WRITE_EXTERNAL_STORAGE) == PackageManager.PERMISSION_GRANTED
    }

    private fun checkPermissionsAndPickVideo() {
        if (hasPermissions()) {
            pickVideo()
        } else {
            Toast.makeText(this, "Storage permissions required", Toast.LENGTH_SHORT).show()
        }
    }

    private fun pickVideo() {
        val intent = Intent(Intent.ACTION_PICK)
        intent.type = "video/*"
        startActivityForResult(intent, REQUEST_CODE_PICK_VIDEO)
    }

    private fun loadFreecutsTemplates() {
        // Load templates from Freecuts resource server
        resourceManager.loadManifest()
        // Templates will be available via ResourceManager
    }

    private fun openTemplateSelector() {
        val intent = Intent(this, TemplateSelectorActivity::class.java)
        startActivityForResult(intent, 300)
    }

    private fun addVideoToTimeline(filePath: String) {
        val clipId = UUID.randomUUID().toString()
        val duration = videoEditor.getVideoDuration(filePath)
        val clip = VideoClip(clipId, filePath, File(filePath).name, duration, true)

        // Add to first video track
        val videoTracks = videoEditor.getTimeline().getVideoTracks()
        if (videoTracks.isNotEmpty()) {
            val trackIndex = videoEditor.getTimeline().getTracks().indexOf(videoTracks[0])
            if (trackIndex >= 0) {
                videoEditor.addClip(trackIndex, clip)
                addClipViewToTimeline(clip, trackIndex)
                selectedClipId = clipId
                updateTimelineInfo()
                Toast.makeText(this, "Added: ${clip.name}", Toast.LENGTH_SHORT).show()
            }
        }
    }

    private fun addClipViewToTimeline(clip: VideoClip, trackIndex: Int) {
        // Create a visual clip view on the timeline
        val clipView = View(this)
        clipView.layoutParams = LinearLayout.LayoutParams(
            200, // Width - proportional to duration
            100  // Height
        )
        clipView.setBackgroundColor(0xFF6366F1) // Indigo
        clipView.setOnClickListener {
            selectedClipId = clip.id
            updateTimelineInfo()
            // Highlight selected clip
            for (i in 0 until timelineContainer.childCount) {
                val child = timelineContainer.getChildAt(i)
                child.setBackgroundColor(if (child == clipView) 0xFF10B981 else 0xFF6366F1)
            }
        }
        timelineContainer.addView(clipView)
    }

    private fun updateTimelineInfo() {
        val timeline = videoEditor.getTimeline()
        val clipCount = timeline.getTracks().sumOf { it.getClipCount() }
        val duration = timeline.getDuration() / 1000
        tvTimelineInfo.text = "Clips: $clipCount | Duration: ${duration}s | ${timeline.getWidth()}x${timeline.getHeight()}"

        if (selectedClipId != null) {
            val clip = timeline.getClip(selectedClipId!!)
            if (clip != null) {
                tvTimelineInfo.text += " | Selected: ${clip.name}"
            }
        }
    }

    private fun exportVideo() {
        if (isExporting) {
            Toast.makeText(this, "Already exporting...", Toast.LENGTH_SHORT).show()
            return
        }

        val timeline = videoEditor.getTimeline()
        if (timeline.getDuration() == 0) {
            Toast.makeText(this, "No clips on timeline", Toast.LENGTH_SHORT).show()
            return
        }

        isExporting = true
        btnExport.text = "Exporting..."
        btnExport.isEnabled = false

        val outputFile = File(getExternalFilesDir(Environment.DIRECTORY_MOVIES),
            "freecuts_export_${System.currentTimeMillis()}.mp4")

        videoEditor.exportVideo(outputFile.absolutePath, object : VideoEditor.ExportCallback {
            override fun onProgress(currentTimeMs: Long) {
                runOnUiThread {
                    btnExport.text = "Exporting: ${currentTimeMs / 1000}s..."
                }
            }

            override fun onComplete(outputPath: String) {
                runOnUiThread {
                    isExporting = false
                    btnExport.text = "Export Video"
                    btnExport.isEnabled = true
                    Toast.makeText(this@MainActivity, "Exported: $outputPath", Toast.LENGTH_LONG).show()
                }
            }

            override fun onError(error: String) {
                runOnUiThread {
                    isExporting = false
                    btnExport.text = "Export Video"
                    btnExport.isEnabled = true
                    Toast.makeText(this@MainActivity, "Export failed: $error", Toast.LENGTH_LONG).show()
                }
            }
        })
    }

    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)

        if (requestCode == REQUEST_CODE_PICK_VIDEO && resultCode == Activity.RESULT_OK) {
            val uri = data?.data
            if (uri != null) {
                val filePath = getRealPathFromURI(uri)
                if (filePath != null) {
                    addVideoToTimeline(filePath)
                }
            }
        } else if (requestCode == 300 && resultCode == Activity.RESULT_OK) {
            val templateId = data?.getStringExtra("template_id")
            if (templateId != null) {
                Toast.makeText(this, "Template selected: $templateId", Toast.LENGTH_SHORT).show()
                // Apply template to timeline
                applyFreecutsTemplate(templateId)
            }
        }
    }

    private fun getRealPathFromURI(uri: Uri): String? {
        return uri.path
    }

    private fun applyFreecutsTemplate(templateId: String) {
        // Load template and apply to timeline
        val template = resourceManager.getResource(templateId)
        if (template != null) {
            Toast.makeText(this, "Applying template: ${template.name}", Toast.LENGTH_SHORT).show()
            // Template application logic would go here
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == REQUEST_CODE_PERMISSIONS) {
            if (grantResults.isNotEmpty() && grantResults[0] == PackageManager.PERMISSION_GRANTED) {
                pickVideo()
            } else {
                Toast.makeText(this, "Permissions denied", Toast.LENGTH_SHORT).show()
            }
        }
    }
}