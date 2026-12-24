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
