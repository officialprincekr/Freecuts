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
import com.freecuts.app.nle.model.NleProject
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.withContext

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
}
