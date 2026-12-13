package dev.grayscales.app

import java.io.File
import org.json.JSONObject

val statuses get() = listOf(tr(R.string.s_no_status), tr(R.string.s_idea), tr(R.string.s_in_progress), tr(R.string.s_finished))

/**
 * A way of painting or drawing, with where its values usually start. These are
 * studio rules of thumb, to be corrected with one's own paper and paints.
 * Edges: 0 soft, 1 hard, 2 curved, 3 blocky. [tip] is what to remember while
 * painting a step.
 */
data class Medium(
    val name: String,
    val groups: Int = 0,
    val simplify: Float = 0f,
    val edges: Int = 0,
    val tip: String = "",
    /** Opaque paint is often laid dark first. */
    val darkFirst: Boolean = false,
)

val media get() = listOf(
    Medium(tr(R.string.s_not_chosen)),
    Medium(tr(R.string.s_watercolour), 4, 6f, 2, tr(R.string.s_tip_watercolour)),
    Medium(tr(R.string.s_pencil), 5, 3f, 0, tr(R.string.s_tip_pencil)),
    Medium(tr(R.string.s_charcoal), 3, 10f, 0, tr(R.string.s_tip_charcoal)),
    Medium(tr(R.string.s_acrylic), 5, 8f, 2, tr(R.string.s_tip_acrylic), darkFirst = true),
    Medium(tr(R.string.s_alcohol_markers), 4, 6f, 2, tr(R.string.s_tip_alcohol_markers)),
    Medium(tr(R.string.s_water_markers), 3, 10f, 2, tr(R.string.s_tip_water_markers)),
)

/** What the artist notes about a study; kept beside it as `project.json`. */
data class Project(
    val title: String = "",
    val description: String = "",
    val status: Int = 0,
    /** Time worked on it. */
    val millis: Long = 0,
    /** The name of the collection it is in, or blank. */
    val collection: String = "",
    /** The step plan goes dark to light, as for opaque paint. */
    val darkFirst: Boolean = false,
    /** The steps ticked off, a bit each; dark to light from bit 16. */
    val stepsDone: Int = 0,
    /** What it is painted or drawn with, an index of [media]. */
    val medium: Int = 0,
    /**
     * With a medium, the project keeps its own values: their number, how much
     * they are simplified and the kind of edges. 0 groups until then.
     */
    val groups: Int = 0,
    val simplify: Float = 0f,
    val edges: Int = 0,
    /** The tone of toned paper in percent of white, or 0 for white paper. */
    val paper: Int = 0,
    /**
     * The sheet it is worked on in cm, short side first, or 0 for none; the
     * margin left for tape; and the side of a grid square, or 0 to count them.
     */
    val sheetShort: Float = 0f,
    val sheetLong: Float = 0f,
    val tape: Float = 0f,
    val cellCm: Float = 0f,
) {
    /**
     * The part of the sheet to draw on in cm, turned the way of a picture that
     * is wider than tall or not.
     */
    fun drawingArea(wide: Boolean): Pair<Float, Float>? {
        val short = sheetShort - 2 * tape
        val long = sheetLong - 2 * tape
        if (short <= 0 || long <= 0) return null
        return if (wide) long to short else short to long
    }

    /** Takes a medium and its usual settings; all stay editable. */
    fun choose(chosen: Int): Project {
        if (chosen == medium) return this
        val usual = media[chosen]
        if (usual.groups == 0) return copy(medium = chosen)
        return copy(
            medium = chosen, groups = usual.groups, simplify = usual.simplify, edges = usual.edges,
            darkFirst = usual.darkFirst, stepsDone = 0,
        )
    }

    fun write(file: File) {
        val json = JSONObject()
            .put("title", title)
            .put("description", description)
            .put("status", status)
            .put("seconds", millis / 1000)
            .put("collection", collection)
            .put("darkFirst", darkFirst)
            .put("stepsDone", stepsDone)
            .put("medium", medium)
            .put("groups", groups)
            .put("simplify", simplify.toDouble())
            .put("edges", edges)
            .put("paper", paper)
            .put("sheetShort", sheetShort.toDouble())
            .put("sheetLong", sheetLong.toDouble())
            .put("tape", tape.toDouble())
            .put("cellCm", cellCm.toDouble())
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
                json.optBoolean("darkFirst"),
                json.optInt("stepsDone"),
                json.optInt("medium").coerceIn(0, media.lastIndex),
                json.optInt("groups"),
                json.optDouble("simplify", 0.0).toFloat(),
                json.optInt("edges"),
                json.optInt("paper").coerceIn(0, 99),
                json.optDouble("sheetShort", 0.0).toFloat(),
                json.optDouble("sheetLong", 0.0).toFloat(),
                json.optDouble("tape", 0.0).toFloat(),
                json.optDouble("cellCm", 0.0).toFloat(),
            )
        }.getOrDefault(Project())
    }
}
