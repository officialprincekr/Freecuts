package com.freecuts.app.nle.data

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.Upsert
import com.freecuts.app.nle.engine.AudioCodec
import com.freecuts.app.nle.engine.AudioExportConfig
import com.freecuts.app.nle.model.ClipTemplate
import com.freecuts.app.nle.model.NleProject
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.withContext

/** One saved per-project audio export preset. */
data class AudioExportPreset(
    val id: String = java.util.UUID.randomUUID().toString(),
    val name: String,
    val codec: AudioCodec,
    val sampleRate: Int,
    val channelCount: Int,
    val bitRate: Int,
)

/** One saved draft: Room indexes what lives on disk as project.nle.json. */
@Entity(tableName = "drafts")
data class DraftEntity(
    @PrimaryKey val path: String,
    val name: String,
    val modified: Long,
    val durationFrames: Int,
    val resolution: String,
)

@Dao
interface DraftDao {
    @Query("SELECT * FROM drafts ORDER BY modified DESC")
    fun all(): Flow<List<DraftEntity>>

    @Query("SELECT * FROM drafts WHERE path = :path")
    suspend fun byPath(path: String): DraftEntity?

    @Upsert
    suspend fun upsert(draft: DraftEntity)

    @Query("DELETE FROM drafts WHERE path = :path")
    suspend fun delete(path: String)
}

@Database(entities = [DraftEntity::class], version = 1, exportSchema = false)
abstract class NleDatabase : RoomDatabase() {
    abstract fun drafts(): DraftDao

    companion object {
        @Volatile
        private var instance: NleDatabase? = null

        fun get(context: Context): NleDatabase =
            instance ?: synchronized(this) {
                instance ?: Room.databaseBuilder(
                    context.applicationContext,
                    NleDatabase::class.java,
                    "nle.db",
                ).build().also { instance = it }
            }
    }
}

/**
 * Drafts on disk: each project is a directory with project.nle.json,
 * indexed in Room for the hub list.
 */
class ProjectStore(context: Context) {
    private val appContext = context.applicationContext
    private val dao = NleDatabase.get(appContext).drafts()
    private val root = File(appContext.filesDir, "projects")

    val drafts: Flow<List<DraftEntity>> get() = dao.all()

    fun newPath(name: String): String {
        val slug = name.trim().replace(Regex("[^A-Za-z0-9 ._-]"), "_").ifEmpty { "Untitled" }
        var dir = File(root, slug)
        var n = 2
        while (dir.exists()) {
            dir = File(root, "$slug $n")
            n += 1
        }
        return File(dir, "project.nle.json").absolutePath
    }

    suspend fun save(path: String, project: NleProject) = withContext(Dispatchers.IO) {
        val file = File(path)
        file.parentFile?.mkdirs()
        file.writeText(project.toJson())
        dao.upsert(
            DraftEntity(
                path = path,
                name = project.name,
                modified = System.currentTimeMillis(),
                durationFrames = project.durationFrames,
                resolution = "1080p",
            ),
        )
    }

    suspend fun load(path: String): NleProject? = withContext(Dispatchers.IO) {
        val file = File(path)
        if (!file.isFile) return@withContext null
        runCatching { NleProject.fromJson(file.readText()) }.getOrNull()
    }

    suspend fun rename(path: String, newName: String): String = withContext(Dispatchers.IO) {
        val project = load(path) ?: return@withContext path
        val renamed = project.copy(name = newName)
        save(path, renamed)
        path
    }

    suspend fun duplicate(path: String): String? = withContext(Dispatchers.IO) {
        val project = load(path) ?: return@withContext null
        val copy = project.copy(name = project.name + " copy")
        val target = newPath(copy.name)
        save(target, copy)
        target
    }

    suspend fun delete(path: String) = withContext(Dispatchers.IO) {
        File(path).parentFile?.deleteRecursively()
        dao.delete(path)
    }

    // ---------- Per-project audio export presets ----------
    private fun presetFile(projectDir: File) = File(projectDir, "audio_presets.json")

    suspend fun loadPresets(projectPath: String): List<AudioExportPreset> = withContext(Dispatchers.IO) {
        val projectDir = File(projectPath).parentFile
        val pf = presetFile(projectDir)
        if (!pf.isFile) emptyList() else {
            val json = pf.readText()
            val arr = org.json.JSONArray(json)
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.getJSONObject(i)
                try {
                    AudioExportPreset(
                        id = o.optString("id", java.util.UUID.randomUUID().toString()),
                        name = o.optString("name", "Preset"),
                        codec = AudioCodec.valueOf(o.optString("codec", "AAC")),
                        sampleRate = o.optInt("sampleRate", 44100),
                        channelCount = o.optInt("channelCount", 1),
                        bitRate = o.optInt("bitRate", 128_000),
                    )
                } catch (e: Exception) {
                    null
                }
            }
        }
    }

    suspend fun savePreset(projectPath: String, preset: AudioExportPreset) = withContext(Dispatchers.IO) {
        val existing = loadPresets(projectPath)
        val updated = existing.map { if (it.id == preset.id) preset else it } + (if (existing.any { it.id == preset.id }) emptyList() else listOf(preset))
        writePresets(projectPath, updated)
    }

    suspend fun deletePreset(projectPath: String, presetId: String) = withContext(Dispatchers.IO) {
        val existing = loadPresets(projectPath)
        val updated = existing.filter { it.id != presetId }
        writePresets(projectPath, updated)
    }

    suspend fun renamePreset(projectPath: String, presetId: String, newName: String) = withContext(Dispatchers.IO) {
        val existing = loadPresets(projectPath)
        val updated = existing.map { if (it.id == presetId) it.copy(name = newName) else it }
        writePresets(projectPath, updated)
    }

    private fun templateFile(projectDir: File) = File(projectDir, "clip_templates.json")

    suspend fun loadClipTemplates(projectPath: String): List<ClipTemplate> = withContext(Dispatchers.IO) {
        val pf = templateFile(File(projectPath).parentFile)
        if (!pf.isFile) emptyList() else {
            val arr = org.json.JSONArray(pf.readText())
            (0 until arr.length()).mapNotNull { i ->
                val o = arr.optJSONObject(i) ?: return@mapNotNull null
                ClipTemplate(
                    id = o.optString("id", java.util.UUID.randomUUID().toString()),
                    name = o.optString("name", "Template"),
                    brightness = o.optDouble("brightness", 0.0).toFloat(),
                    contrast = o.optDouble("contrast", 1.0).toFloat(),
                    saturation = o.optDouble("saturation", 1.0).toFloat(),
                    rotation = o.optInt("rotation"),
                    volume = o.optDouble("volume", 1.0).toFloat(),
                    fadeInFrames = o.optInt("fadeInFrames"),
                    fadeOutFrames = o.optInt("fadeOutFrames"),
                    stabilize = o.optBoolean("stabilize"),
                    ducking = o.optBoolean("ducking"),
                    duckDepth = o.optDouble("duckDepth", 0.35).toFloat(),
                    chromaKeyEnabled = o.optBoolean("chromaKeyEnabled"),
                    chromaTolerance = o.optDouble("chromaTolerance", 0.35).toFloat(),
                    chromaBlue = o.optBoolean("chromaBlue"),
                    lutFilter = if (o.isNull("lutFilter")) null else o.optString("lutFilter").ifBlank { null },
                    lift = o.optDouble("lift", 0.0).toFloat(),
                    gammaWheel = o.optDouble("gammaWheel", 0.0).toFloat(),
                    gainWheel = o.optDouble("gainWheel", 0.0).toFloat(),
                    toneCurve = o.optDouble("toneCurve", 0.0).toFloat(),
                    fadeCurve = o.optString("fadeCurve", "linear").ifBlank { "linear" },
                )
            }
        }
    }

    suspend fun saveClipTemplate(projectPath: String, template: ClipTemplate) = withContext(Dispatchers.IO) {
        val existing = loadClipTemplates(projectPath)
        val updated = existing.filter { it.id != template.id } + template
        writeClipTemplates(projectPath, updated)
    }

    suspend fun deleteClipTemplate(projectPath: String, templateId: String) = withContext(Dispatchers.IO) {
        writeClipTemplates(projectPath, loadClipTemplates(projectPath).filter { it.id != templateId })
    }

    private suspend fun writeClipTemplates(projectPath: String, templates: List<ClipTemplate>) = withContext(Dispatchers.IO) {
        val projectDir = File(projectPath).parentFile
        projectDir.mkdirs()
        val arr = org.json.JSONArray()
        templates.forEach { t ->
            val o = org.json.JSONObject()
            o.put("id", t.id)
            o.put("name", t.name)
            o.put("brightness", t.brightness.toDouble())
            o.put("contrast", t.contrast.toDouble())
            o.put("saturation", t.saturation.toDouble())
            o.put("rotation", t.rotation)
            o.put("volume", t.volume.toDouble())
            o.put("fadeInFrames", t.fadeInFrames)
            o.put("fadeOutFrames", t.fadeOutFrames)
            o.put("stabilize", t.stabilize)
            o.put("ducking", t.ducking)
            o.put("duckDepth", t.duckDepth.toDouble())
            o.put("chromaKeyEnabled", t.chromaKeyEnabled)
            o.put("chromaTolerance", t.chromaTolerance.toDouble())
            o.put("chromaBlue", t.chromaBlue)
            o.put("lutFilter", t.lutFilter ?: org.json.JSONObject.NULL)
            o.put("lift", t.lift.toDouble())
            o.put("gammaWheel", t.gammaWheel.toDouble())
            o.put("gainWheel", t.gainWheel.toDouble())
            o.put("toneCurve", t.toneCurve.toDouble())
            o.put("fadeCurve", t.fadeCurve)
            arr.put(o)
        }
        templateFile(projectDir).writeText(arr.toString(2))
    }

    private suspend fun writePresets(projectPath: String, presets: List<AudioExportPreset>) = withContext(Dispatchers.IO) {
        val projectDir = File(projectPath).parentFile
        projectDir.mkdirs()
        val arr = org.json.JSONArray()
        presets.forEach { p ->
            val o = org.json.JSONObject()
            o.put("id", p.id)
            o.put("name", p.name)
            o.put("codec", p.codec.name)
            o.put("sampleRate", p.sampleRate)
            o.put("channelCount", p.channelCount)
            o.put("bitRate", p.bitRate)
            arr.put(o)
        }
        presetFile(projectDir).writeText(arr.toString(2))
    }
}
