package dev.grayscales.app

import android.widget.Toast
import android.os.Looper
import android.os.Handler
import android.media.RingtoneManager
import android.app.Application
import android.content.Context
import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.SystemClock
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class Focus { OFF, PICKING, FOCUSED }

/** What a touch on the picture does. */
enum class Tool { DRAW, SELECT, FILL, FOCUS, EYEDROPPER, CROP }

const val HIGHLIGHT = 0
const val BLINK = 1
const val ISOLATE = 2

/** The value scale as the engine has it. */
data class Info(
    val cuts: List<Int> = emptyList(),
    val colours: List<Int> = emptyList(),
    val histogram: List<Int> = emptyList(),
)

data class Pick(val colour: Int, val value: Int, val group: Int)

data class LayerInfo(
    val id: Int,
    val visible: Boolean,
    val opacity: Float,
    val blend: Int,
    val clip: Boolean,
    val locked: Boolean,
)

val brushNames get() = listOf(tr(R.string.s_ink), tr(R.string.s_pencil), tr(R.string.s_marker), tr(R.string.s_airbrush))

/** What the controls change, and the engine's document. */
class Model(app: Application) : AndroidViewModel(app) {
    val library = Library(app)

    /** The id of the project in the editor, or empty before one is opened. */
    var study by mutableStateOf("")
        private set

    /** The home page is showing; the editor keeps its project and undo history. */
    var atHome by mutableStateOf(true)
        private set

    /** Counts changes to the projects, so that the home page reads them again. */
    var revision by mutableIntStateOf(0)
    private val prefs = app.getSharedPreferences("controls", Context.MODE_PRIVATE)

    var view by mutableIntStateOf(2)
    private var groupsNow by mutableIntStateOf(3)
    var groups: Int
        get() = groupsNow
        set(value) {
            groupsNow = value
            record()
        }
    var fitted by mutableStateOf(true)
    private var sigmaNow by mutableFloatStateOf(3f)
    var sigma: Float
        get() = sigmaNow
        set(value) {
            sigmaNow = value
            record()
        }
    var lightness by mutableStateOf(true)
    var outline by mutableIntStateOf(0)
    var outlineWidth by mutableFloatStateOf(2f)
    var palette by mutableIntStateOf(0)

    /** The value group singled out, or -1. */
    var selected by mutableIntStateOf(-1)
    var selectMode by mutableIntStateOf(HIGHLIGHT)
    var selectionColour by mutableIntStateOf(0xff4632)

    /** Turned on and off by a timer while blinking. */
    var blinkOn by mutableStateOf(true)
    var brightness by mutableFloatStateOf(0f)
    var contrast by mutableFloatStateOf(1f)
    var saturation by mutableFloatStateOf(1f)
    var flip by mutableStateOf(false)
    var tool by mutableStateOf(Tool.DRAW)
        private set
    var info by mutableStateOf(Info())
    var picked by mutableStateOf<Pick?>(null)
    var hasCrop by mutableStateOf(false)
    var fullScreen by mutableStateOf(false)
    var keepAwake by mutableStateOf(false)

    fun use(next: Tool) {
        tool = next
        picked = null
        hasCrop = false
        if (next != Tool.DRAW) focus = Focus.OFF
    }

    /** Singles out a value group, or lets it go. */
    fun select(group: Int) {
        selected = if (selected == group) -1 else group
        blinkOn = true
        if (selected >= 0) view = 2
    }

    /** The settings in the order the engine reads them. */
    fun settings(): FloatArray {
        val shown = selectMode != BLINK || blinkOn
        fun flag(on: Boolean) = if (on) 1f else 0f
        return floatArrayOf(
            view.toFloat(), groups.toFloat(), flag(fitted), sigma, flag(lightness),
            outline.toFloat(), outlineWidth, palette.toFloat(),
            (if (shown) selected else -1).toFloat(), flag(selectMode == ISOLATE),
            selectionColour.toFloat(), brightness, contrast, saturation, flag(flip),
            fadeReference, edges.toFloat(),
        )
    }

    /** The brush in the order the engine reads it. */
    fun brush(): FloatArray {
        fun flag(on: Boolean) = if (on) 1f else 0f
        return floatArrayOf(
            brushSize, opacity, colour.toFloat(), flag(erase), kind.toFloat(), pattern.toFloat(),
            smoothing, curve, flag(mirrorAcross), flag(mirrorDown), flag(straight),
        )
    }

    /** Each brush keeps its own size and opacity. */
    fun useBrush(next: Int) {
        if (next == kind) return
        tips[kind] = brushSize to opacity
        brushSize = tips[next].first
        opacity = tips[next].second
        kind = next
    }

    private val tips = mutableListOf(14f to 1f, 10f to 1f, 40f to 0.45f, 120f to 0.8f)

    /** 0 nothing selected, 1 being outlined, 2 lifted. */
    var selection by mutableIntStateOf(0)
    var selectionScale by mutableFloatStateOf(1f)
    /** Degrees. */
    var selectionTurn by mutableFloatStateOf(0f)

    fun refreshSelection() {
        selection = Engine.selectionState(engine)
        if (selection != 2) {
            selectionScale = 1f
            selectionTurn = 0f
        }
    }

    var project by mutableStateOf(Project())
        private set
    private var lastMark = 0L

    fun edit(next: Project) {
        project = next
        library.saveProject(study, next)
        apply()
    }

    /** Set while the project's own values are being put on the controls. */
    private var applying = false

    /** A project with a medium brings its own values with it. */
    private fun apply() {
        if (project.medium == 0 || project.groups == 0) return
        applying = true
        groups = project.groups
        sigma = project.simplify
        edges = project.edges
        applying = false
    }

    /** Keeps a change to those values with the project that has them. */
    private fun record() {
        if (applying || study.isEmpty() || project.medium == 0) return
        val next = project.copy(groups = groups, simplify = sigma, edges = edges)
        if (next != project) edit(next)
    }

    /** Counts the time between marks on the picture, leaving out long breaks. */
    private fun countTime() {
        // A timed study adds its own time.
        if (countdown?.study == true) return
        val now = SystemClock.elapsedRealtime()
        val since = now - lastMark
        if (lastMark != 0L && since < 60_000) project = project.copy(millis = project.millis + since)
        lastMark = now
    }

    /** Remembers the colour just drawn with. */
    fun used() {
        countTime()
        if (erase || recent.firstOrNull() == colour) return
        recent = (listOf(colour) + recent.filter { it != colour }).take(8)
    }

    fun refreshLayers() {
        val data = Engine.layers(engine) ?: return
        val next = List(data[0]) {
            val at = 2 + it * 6
            LayerInfo(
                data[at], data[at + 1] != 0, data[at + 2] / 1000f, data[at + 3],
                data[at + 4] != 0, data[at + 5] != 0,
            )
        }
        if (next != layers) layers = next
        activeLayer = data[1]
    }

    fun refreshInfo() {
        val data = Engine.info(engine) ?: return
        val count = data[0]
        val next = Info(
            cuts = data.copyOfRange(1, 1 + count).toList(),
            colours = data.copyOfRange(12, 13 + count).toList(),
            histogram = data.copyOfRange(24, 280).toList(),
        )
        if (next != info) info = next
    }

    /** Gives grid squares their side in cm, if the sheet and side are chosen. */
    fun setRealCell() {
        val size = Engine.checkSize(engine) ?: return
        val area = project.drawingArea(size[0] > size[1])
        Engine.setRealCell(
            engine, if (area == null) 0f else project.cellCm, area?.first ?: 0f, area?.second ?: 0f,
        )
    }

    /** Makes a part of the canvas a project of its own, on the same sheet. */
    fun keep(left: Float, top: Float, width: Float, height: Float): Boolean {
        val id = library.newId()
        val sheet = project
        if (!Engine.cutInto(engine, left, top, width, height, library.folder(id).path)) return false
        use(Tool.DRAW)
        open(id)
        edit(
            project.copy(
                sheetShort = sheet.sheetShort, sheetLong = sheet.sheetLong, tape = sheet.tape,
                medium = sheet.medium, paper = sheet.paper,
            ),
        )
        return true
    }

    var countdown by mutableStateOf<Countdown?>(null)
        private set
    /** Said once a countdown has run out. */
    var timeUp by mutableStateOf<String?>(null)
    private val clockwork = Handler(Looper.getMainLooper())

    fun startCountdown(minutes: Int, study: Boolean) {
        stopCountdown()
        timeUp = null
        val length = minutes * 60_000L
        countdown = Countdown(study, length, SystemClock.elapsedRealtime() + length)
        clockwork.postDelayed({
            stopCountdown()
            val tone = RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
            RingtoneManager.getRingtone(getApplication(), tone)?.play()
            timeUp = tr(if (study) R.string.s_time_is_up else R.string.s_drying_time_is_up)
            Toast.makeText(getApplication<Application>(), timeUp, Toast.LENGTH_LONG).show()
        }, length)
    }

    /** Ends the countdown, crediting a timed study with the time it ran. */
    fun stopCountdown() {
        val timer = countdown ?: return
        clockwork.removeCallbacksAndMessages(null)
        countdown = null
        if (timer.study) {
            val ran = (timer.length - (timer.end - SystemClock.elapsedRealtime())).coerceIn(0, timer.length)
            edit(project.copy(millis = project.millis + ran))
        }
    }

    /** Turns the marked part into a new study. */
    fun crop() {
        val id = library.newId()
        if (Engine.cropInto(engine, library.folder(id).path)) {
            use(Tool.DRAW)
            open(id)
        }
    }

    var gridKind by mutableIntStateOf(0)
    var columns by mutableIntStateOf(3)
    var rows by mutableIntStateOf(3)
    var squares by mutableIntStateOf(6)
    var gridColor by mutableIntStateOf(0xffd200)
    var gridOpacity by mutableFloatStateOf(1f)
    var gridWidth by mutableFloatStateOf(2f)
    var diagonals by mutableStateOf(false)
    var labels by mutableStateOf(false)
    var zoomToCell by mutableStateOf(true)
    var hideOthers by mutableStateOf(false)
    var focus by mutableStateOf(Focus.OFF)

    var brushSize by mutableFloatStateOf(14f)
    var opacity by mutableFloatStateOf(1f)
    var colour by mutableIntStateOf(0xcc291f)
    var erase by mutableStateOf(false)
    var kind by mutableIntStateOf(0)
        private set
    var pattern by mutableIntStateOf(0)
    var smoothing by mutableFloatStateOf(0.4f)
    var curve by mutableFloatStateOf(1f)
    var mirrorAcross by mutableStateOf(false)
    var mirrorDown by mutableStateOf(false)
    var straight by mutableStateOf(false)
    var recent by mutableStateOf(listOf<Int>())
    var layers by mutableStateOf(listOf<LayerInfo>())
    var activeLayer by mutableIntStateOf(0)
    var fadeReference by mutableFloatStateOf(0f)

    /** 0 soft, 1 hard, 2 curved, 3 blocky. */
    private var edgesNow by mutableIntStateOf(0)
    var edges: Int
        get() = edgesNow
        set(value) {
            edgesNow = value
            record()
        }

    /** 1 removes what is around the subject, 2 blurs it. */
    var backgroundMode by mutableIntStateOf(2)
    var focusRadius by mutableFloatStateOf(220f)

    /** Once on, one finger moves the view and only a pen draws. */
    var fingersMove by mutableStateOf(false)

    /** The next photo picked goes under the drawing instead of starting a study. */
    var replacing = false

    /** The engine's handle, or 0. A new one for each study. */
    var engine by mutableStateOf(0L)
        private set

    /** Counts the engines, since a new one can be given an old one's address. */
    var generation by mutableIntStateOf(0)
        private set

    private fun start(photo: Triple<ByteArray, Int, Int>?): Long {
        library.touch(study)
        lastMark = 0L
        val folder = library.folder(study).path
        return if (photo == null) {
            Engine.create(null, 1600, 1200, folder)
        } else {
            Engine.create(photo.first, photo.second, photo.third, folder)
        }
    }

    private fun switchTo(id: String, photo: Triple<ByteArray, Int, Int>? = null) {
        if (countdown?.study == true) stopCountdown()
        // The old study finishes saving before the new one starts.
        if (engine != 0L) library.saveProject(study, project)
        Engine.destroy(engine)
        engine = 0L
        focus = Focus.OFF
        study = id
        project = library.project(id)
        apply()
        selection = 0
        engine = start(photo)
        generation++
        atHome = false
    }

    fun open(id: String) {
        if (id != study) {
            switchTo(id)
        } else {
            library.touch(id)
            atHome = false
        }
    }

    /** Leaves the editor for the home page, with everything on disk. */
    fun goHome() {
        if (countdown?.study == true) stopCountdown()
        if (engine != 0L) {
            Engine.finishSelection(engine, 0)
            Engine.flush(engine)
            library.saveProject(study, project)
        }
        use(Tool.DRAW)
        fullScreen = false
        atHome = true
        revision++
    }

    fun delete(id: String) {
        // Or saving would bring the folder back.
        if (id == study) {
            project = Project()
            Engine.destroy(engine)
            engine = 0L
            study = ""
        }
        library.delete(id)
        revision++
    }

    // The controls are remembered; the photo and drawing are the engine's job.
    init {
        prefs.run {
            view = getInt("view", view)
            groups = getInt("groups", groups)
            fitted = getBoolean("fitted", fitted)
            sigma = getFloat("sigma", sigma)
            lightness = getBoolean("lightness", lightness)
            outline = getInt("outline", outline)
            outlineWidth = getFloat("outlineWidth", outlineWidth)
            palette = getInt("palette", palette)
            selectMode = getInt("selectMode", selectMode)
            selectionColour = getInt("selectionColour", selectionColour)
            keepAwake = getBoolean("keepAwake", keepAwake)
            edges = getInt("edges", edges)
            fingersMove = getBoolean("fingersMove", fingersMove)
            gridKind = getInt("gridKind", gridKind)
            columns = getInt("columns", columns)
            rows = getInt("rows", rows)
            squares = getInt("squares", squares)
            gridColor = getInt("gridColor", gridColor)
            gridOpacity = getFloat("gridOpacity", gridOpacity)
            gridWidth = getFloat("gridWidth", gridWidth)
            diagonals = getBoolean("diagonals", diagonals)
            labels = getBoolean("labels", labels)
            zoomToCell = getBoolean("zoomToCell", zoomToCell)
            hideOthers = getBoolean("hideOthers", hideOthers)
            brushSize = getFloat("brushSize", brushSize)
            opacity = getFloat("opacity", opacity)
            colour = getInt("colour", colour)
            kind = getInt("kind", kind)
            pattern = getInt("pattern", pattern)
            smoothing = getFloat("smoothing", smoothing)
            curve = getFloat("curve", curve)
            recent = getString("recent", "")!!.split(",").mapNotNull { it.toIntOrNull() }
            getString("tips", null)?.split(",")?.mapNotNull { it.toFloatOrNull() }
                ?.chunked(2)?.forEachIndexed { i, (size, opacity) -> tips[i] = size to opacity }
        }
    }

    fun save() {
        if (project != Project()) library.saveProject(study, project)
        prefs.edit {
            putInt("edges", edges).putBoolean("fingersMove", fingersMove)
            putInt("view", view).putInt("groups", groups).putBoolean("fitted", fitted)
            putFloat("sigma", sigma).putBoolean("lightness", lightness)
            putInt("outline", outline).putFloat("outlineWidth", outlineWidth)
            putInt("palette", palette).putInt("selectMode", selectMode)
            putInt("selectionColour", selectionColour).putBoolean("keepAwake", keepAwake)
            putInt("gridKind", gridKind)
            putInt("columns", columns).putInt("rows", rows).putInt("squares", squares)
            putInt("gridColor", gridColor).putFloat("gridOpacity", gridOpacity)
            putFloat("gridWidth", gridWidth).putBoolean("diagonals", diagonals)
            putBoolean("labels", labels).putBoolean("zoomToCell", zoomToCell)
            putBoolean("hideOthers", hideOthers).putFloat("brushSize", brushSize)
            putFloat("opacity", opacity).putInt("colour", colour)
            putInt("kind", kind).putInt("pattern", pattern)
            putFloat("smoothing", smoothing).putFloat("curve", curve)
            putString("recent", recent.joinToString(","))
            putString("tips", tips.joinToString(",") { "${it.first},${it.second}" })
        }
    }

    fun load(uri: Uri) {
        val replace = replacing
        replacing = false
        viewModelScope.launch {
            val photo = withContext(Dispatchers.Default) { decode(uri) } ?: return@launch
            if (replace) {
                Engine.replaceReference(engine, photo.first, photo.second, photo.third)
                referenceVersion++
            } else {
                switchTo(library.newId(), photo)
            }
        }
    }

    /** Draws again after the engine changed outside the settings. */
    fun redraw() {
        referenceVersion++
    }

    /** Starts a study of RGBA pixels, as from the camera. */
    fun start(rgba: ByteArray, width: Int, height: Int) {
        switchTo(library.newId(), Triple(rgba, width, height))
    }

    /** Counts replaced photos, so that the picture is drawn again. */
    var referenceVersion by mutableIntStateOf(0)
        private set

    /** Starts a study on white paper. */
    fun blank() {
        val bytes = ByteArray(2224 * 1668 * 4) { -1 }
        switchTo(library.newId(), Triple(bytes, 2224, 1668))
    }

    /** An upright sRGB copy that fits 2224 x 1668 either way round, as RGBA bytes. */
    fun decode(uri: Uri): Triple<ByteArray, Int, Int>? = runCatching {
        val source = ImageDecoder.createSource(getApplication<Application>().contentResolver, uri)
        val bitmap = ImageDecoder.decodeBitmap(source) { decoder, info, _ ->
            val w = info.size.width
            val h = info.size.height
            val k = minOf(1f, 2224f / max(w, h), 1668f / min(w, h))
            decoder.setTargetSize(max(1, (w * k).roundToInt()), max(1, (h * k).roundToInt()))
            decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
            decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
        }
        val rgba = bitmap.copy(Bitmap.Config.ARGB_8888, false)
        val bytes = ByteBuffer.allocate(rgba.width * rgba.height * 4)
        rgba.copyPixelsToBuffer(bytes)
        Triple(bytes.array(), rgba.width, rgba.height)
    }.getOrNull()

    override fun onCleared() {
        // The view can still be torn down after this; 0 is ignored by the engine.
        Engine.destroy(engine)
        engine = 0L
    }
}
