package dev.grayscales.app

import android.content.Context
import android.graphics.Bitmap
import java.io.File

/** The studies kept on this device: one folder each, written by the engine. */
class Library(context: Context) {
    private val root = context.filesDir.resolve("studies")
    private val old = context.filesDir.resolve("study")

    fun folder(id: String): File = root.resolve(id)

    /** Where all the studies are, for backups. */
    val studies: String get() = root.path

    fun newId() = System.currentTimeMillis().toString()

    /** Notes that a study was opened, which puts it first in the gallery. */
    fun touch(id: String) {
        folder(id).mkdirs()
        folder(id).resolve("opened").writeText("")
    }

    /** Most recently opened first. */
    fun recent(): List<String> {
        // The single study that earlier versions kept.
        if (old.exists()) {
            root.mkdirs()
            val id = newId()
            if (old.renameTo(folder(id))) touch(id)
        }
        return root.list().orEmpty()
            .filter { folder(it).resolve("photo").exists() }
            .sortedByDescending { folder(it).resolve("opened").lastModified() }
    }

    fun project(id: String): Project =
        Project.read(folder(id).resolve("project.json"))

    fun saveProject(id: String, project: Project) {
        if (folder(id).isDirectory) project.write(folder(id).resolve("project.json"))
    }

    /** Photos of the work as it progressed, oldest first. */
    fun timeline(id: String): List<File> =
        folder(id).resolve("timeline").listFiles().orEmpty().sortedBy { it.name }

    fun delete(id: String) {
        folder(id).deleteRecursively()
    }

    /** When the project was last opened, or 0. */
    fun opened(id: String): Long = folder(id).resolve("opened").lastModified()

    fun thumbnail(id: String, side: Int): Bitmap? {
        val data = Engine.thumbnail(folder(id).path, side) ?: return null
        val width = data[0]
        return Bitmap.createBitmap(data, 2, width, width, data[1], Bitmap.Config.ARGB_8888)
    }
}
