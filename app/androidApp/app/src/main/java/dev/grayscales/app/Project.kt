package dev.grayscales.app

import java.io.File
import org.json.JSONObject

val statuses get() = listOf(tr(R.string.s_no_status), tr(R.string.s_idea), tr(R.string.s_in_progress), tr(R.string.s_finished))

/** What the artist notes about a study; kept beside it as `project.json`. */
data class Project(
    val title: String = "",
    val description: String = "",
    val status: Int = 0,
    /** Time worked on it. */
    val millis: Long = 0,
    /** The name of the collection it is in, or blank. */
    val collection: String = "",
) {
    fun write(file: File) {
        val json = JSONObject()
            .put("title", title)
            .put("description", description)
            .put("status", status)
            .put("seconds", millis / 1000)
            .put("collection", collection)
        val part = File(file.path + ".part")
        part.writeText(json.toString())
        part.renameTo(file)
    }

    companion object {
        fun read(file: File): Project = runCatching {
            val json = JSONObject(file.readText())
            Project(
                json.optString("title"),
                json.optString("description"),
                json.optInt("status").coerceIn(0, statuses.lastIndex),
                json.optLong("seconds").coerceAtLeast(0) * 1000,
                json.optString("collection"),
            )
        }.getOrDefault(Project())
    }
}
