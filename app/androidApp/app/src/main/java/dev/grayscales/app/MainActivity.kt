package dev.grayscales.app

import android.os.Bundle
import android.app.Activity
import androidx.activity.compose.BackHandler
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import kotlinx.coroutines.delay
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView

class MainActivity : ComponentActivity() {
    private val model by viewModels<Model>()

    override fun onStop() {
        super.onStop()
        model.save()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) { Surface { App(model) } }
        }
    }
}

val colours = listOf(0xcc291f, 0x000000, 0xffffff, 0x1e5adc, 0x1e8c46, 0xffd200)

@Composable
private fun App(model: Model) {
    var canvas by remember { mutableStateOf<CanvasView?>(null) }
    var showingGrid by remember { mutableStateOf(false) }
    var showingValues by remember { mutableStateOf(false) }
    var showingAdjust by remember { mutableStateOf(false) }
    var showingBrush by remember { mutableStateOf(false) }
    var showingLayers by remember { mutableStateOf(false) }
    var showingColour by remember { mutableStateOf(false) }
    var showingSources by remember { mutableStateOf(false) }
    var showingProject by remember { mutableStateOf(false) }
    var showingBackground by remember { mutableStateOf(false) }
    var showingCamera by remember { mutableStateOf(false) }
    var tracing by remember { mutableStateOf<android.graphics.Bitmap?>(null) }
    var checking by rememberSaveable { mutableStateOf(false) }
    var planning by rememberSaveable { mutableStateOf(false) }
    var usingMaterials by rememberSaveable { mutableStateOf(false) }
    var usingStudio by rememberSaveable { mutableStateOf(false) }
    val sources = rememberSources(model::load)
    val context = LocalContext.current
    val view = LocalView.current

    LaunchedEffect(model.selectMode, model.selected >= 0) {
        while (model.selectMode == BLINK && model.selected >= 0) {
            delay(500)
            model.blinkOn = !model.blinkOn
        }
    }
    DisposableEffect(model.keepAwake) {
        view.keepScreenOn = model.keepAwake
        onDispose {}
    }
    DisposableEffect(model.fullScreen) {
        val window = (context as Activity).window
        val bars = WindowCompat.getInsetsController(window, view)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (model.fullScreen) {
            bars.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            bars.show(WindowInsetsCompat.Type.systemBars())
        }
        onDispose {}
    }
    BackHandler(model.fullScreen || model.tool != Tool.DRAW) {
        if (model.tool != Tool.DRAW) model.use(Tool.DRAW) else model.fullScreen = false
    }

    // These take the whole screen; the canvas comes back when they close.
    if (showingCamera) {
        LiveValues(model) { showingCamera = false }
        return
    }
    tracing?.let {
        TraceScreen(it) { tracing = null }
        return
    }
    if (checking && !model.atHome) {
        CheckScreen(model) { checking = false }
        return
    }
    if (usingMaterials && !model.atHome) {
        MaterialsScreen(model) { usingMaterials = false }
        return
    }
    if (usingStudio && !model.atHome) {
        StudioScreen(model) { usingStudio = false }
        return
    }
    if (planning && !model.atHome) {
        PlanScreen(model) { planning = false }
        return
    }
    if (model.atHome) {
        Home(model, sources)
        return
    }
    BackHandler(!model.fullScreen && model.tool == Tool.DRAW) { model.goHome() }

    Column(Modifier.fillMaxSize().safeDrawingPadding()) {
        if (!model.fullScreen) {
            Bar {
                TextButton({ model.goHome() }) { Text(tr(R.string.s_projects)) }
                Choices(tr(R.string.s_new_project), sources + (tr(R.string.s_blank_page) to { model.blank() }))
                TextButton({ showingProject = true }) { Text(tr(R.string.s_project)) }
                listOf(tr(R.string.s_colour), tr(R.string.s_gray), tr(R.string.s_values), tr(R.string.s_groups)).forEachIndexed { i, name ->
                    Chip(name, model.view == i) { model.view = i }
                }
                TextButton({ showingValues = true }) { Text(tr(R.string.s_values)) }
                TextButton({ showingAdjust = true }) { Text(tr(R.string.s_adjust)) }
                TextButton({ showingGrid = true }) { Text(tr(R.string.s_grid)) }
                model.countdown?.let { timer ->
                    TextButton({ usingStudio = true }) { Text("⏱ " + left(timer)) }
                }
                Chip(tr(R.string.s_eyedropper), model.tool == Tool.EYEDROPPER) {
                    model.use(if (model.tool == Tool.EYEDROPPER) Tool.DRAW else Tool.EYEDROPPER)
                }
                Choices(
                    tr(R.string.s_more),
                    listOf(
                        (if (model.flip) tr(R.string.s_flip_back) else tr(R.string.s_flip)) to { model.flip = !model.flip },
                        tr(R.string.s_fit_to_screen) to { canvas?.resetView() ?: Unit },
                        tr(R.string.s_replace_reference) to { showingSources = true },
                        tr(R.string.s_background) to { showingBackground = true },
                        tr(R.string.s_step_plan) to { planning = true },
                        tr(R.string.s_check_my_work) to { checking = true },
                        tr(R.string.s_my_materials) to { usingMaterials = true },
                        tr(R.string.s_paper_and_studio) to { usingStudio = true },
                        tr(R.string.s_live_camera_values) to { showingCamera = true },
                        tr(R.string.s_trace_on_paper) to { tracing = picture(model) },
                        tr(R.string.s_study_sheet) to { shareSheet(context, model) },
                        tr(R.string.s_print_corner_markers) to { shareMarkers(context) },
                        (if (model.fingersMove) tr(R.string.s_fingers_draw) else tr(R.string.s_fingers_move_the_view)) to {
                            model.fingersMove = !model.fingersMove
                        },
                        tr(R.string.s_crop) to { model.use(Tool.CROP) },
                        tr(R.string.s_full_screen) to { model.fullScreen = true },
                        (if (model.keepAwake) tr(R.string.s_let_screen_sleep) else tr(R.string.s_keep_screen_on)) to {
                            model.keepAwake = !model.keepAwake
                        },
                        tr(R.string.s_share_png) to { shareImage(context, model) },
                        tr(R.string.s_share_jpeg) to { shareImage(context, model, jpeg = true) },
                        tr(R.string.s_share_layered_psd) to { sharePsd(context, model) },
                    ) + Paper.entries.map { paper ->
                        tr(R.string.s_print_on_1_s, paper.shown) to { sharePdf(context, model, paper) }
                    },
                )
            }
            if (model.gridKind != 0) {
                Bar {
                    if (model.focus == Focus.FOCUSED) {
                        OutlinedButton({ canvas?.focusStep(false) }) { Text("‹") }
                    }
                    OutlinedButton({
                        model.use(Tool.DRAW)
                        model.focus = if (model.focus == Focus.OFF) Focus.PICKING else Focus.OFF
                    }) {
                        Text(
                            when (model.focus) {
                                Focus.OFF -> tr(R.string.s_focus_cell)
                                Focus.PICKING -> tr(R.string.s_tap_a_cell)
                                Focus.FOCUSED -> tr(R.string.s_show_all)
                            }
                        )
                    }
                    if (model.focus == Focus.FOCUSED) {
                        OutlinedButton({ canvas?.focusStep(true) }) { Text("›") }
                    }
                }
            }
            if (model.view >= 2) ValueStrip(model)
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            AndroidView(
                factory = { CanvasView(it, model).also { view -> canvas = view } },
                modifier = Modifier.fillMaxSize().said(tr(R.string.s_canvas)),
                // Reading the model in update() makes this run again when it changes.
                update = { it.update() },
            )
            model.picked?.let {
                PickCard(it, Modifier.align(Alignment.TopStart).padding(12.dp)) {
                    model.colour = it.colour
                    model.erase = false
                    model.use(Tool.DRAW)
                }
            }
            if (model.tool == Tool.CROP) {
                Surface(Modifier.align(Alignment.BottomCenter).padding(12.dp), shape = CircleShape) {
                    Row(
                        Modifier.padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(tr(R.string.s_drag_a_rectangle))
                        TextButton({ model.use(Tool.DRAW) }) { Text(tr(R.string.s_cancel)) }
                        TextButton({ model.crop() }, enabled = model.hasCrop) { Text(tr(R.string.s_crop)) }
                    }
                }
            }
            if (model.tool == Tool.FOCUS) {
                Surface(Modifier.align(Alignment.BottomCenter).padding(12.dp), shape = CircleShape) {
                    Row(
                        Modifier.padding(horizontal = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(tr(R.string.s_tap_what_matters))
                        TextButton({ model.use(Tool.DRAW) }) { Text(tr(R.string.s_done)) }
                    }
                }
            }
            if (model.tool == Tool.SELECT) {
                SelectionPanel(model, canvas, Modifier.align(Alignment.BottomCenter).padding(12.dp))
            }
            if (model.fullScreen) {
                TextButton({ model.fullScreen = false }, Modifier.align(Alignment.TopEnd)) {
                    Text(tr(R.string.s_exit_full_screen))
                }
            }
        }
        if (!model.fullScreen) {
            Bar {
                TextButton({ canvas?.undo(false) }) { Text(tr(R.string.s_undo)) }
                TextButton({ canvas?.undo(true) }) { Text(tr(R.string.s_redo)) }
                Chip(tr(R.string.s_eraser), model.erase) { model.erase = !model.erase }
                listOf(tr(R.string.s_select) to Tool.SELECT, tr(R.string.s_fill) to Tool.FILL).forEach { (name, tool) ->
                    Chip(name, model.tool == tool) {
                        model.use(if (model.tool == tool) Tool.DRAW else tool)
                    }
                }
                TextButton({ showingBrush = true }) { Text(brushNames[model.kind]) }
                TextButton({ showingLayers = true }) { Text(tr(R.string.s_layers)) }
                TextButton({ showingColour = true }) { Text(tr(R.string.s_colour)) }
                (model.recent.take(4) + colours).distinct().forEach {
                    Swatch(it, model.colour == it) {
                        model.colour = it
                        model.erase = false
                    }
                }
                Text(tr(R.string.s_size))
                Slider(model.brushSize, { model.brushSize = it }, Modifier.width(160.dp).said(tr(R.string.s_size)), valueRange = 2f..240f)
                Text(tr(R.string.s_opacity))
                Slider(model.opacity, { model.opacity = it }, Modifier.width(140.dp).said(tr(R.string.s_opacity)), valueRange = 0.05f..1f)
            }
        }
    }
    if (showingGrid) GridSheet(model) { showingGrid = false }
    if (showingValues) ValuesSheet(model, canvas) { showingValues = false }
    if (showingAdjust) AdjustSheet(model) { showingAdjust = false }
    if (showingBrush) BrushSheet(model) { showingBrush = false }
    if (showingLayers) LayersSheet(model, canvas) { showingLayers = false }
    if (showingColour) ColourSheet(model) { showingColour = false }
    if (showingBackground) BackgroundSheet(model) { showingBackground = false }
    if (showingProject) {
        ProjectSheet(model, model.study, model.project, model::edit) { showingProject = false }
    }
    if (showingSources) {
        Sheet(tr(R.string.s_replace_reference_2), { showingSources = false }) {
            sources.forEach { (name, open) ->
                TextButton({
                    showingSources = false
                    model.replacing = true
                    open()
                }) { Text(name) }
            }
        }
    }
}

/** A button that opens a list of actions. */
@Composable
fun Choices(label: String, actions: List<Pair<String, () -> Unit>>) {
    var open by remember { mutableStateOf(false) }
    Box {
        TextButton({ open = true }) { Text(label) }
        DropdownMenu(open, { open = false }) {
            actions.forEach { (name, run) ->
                DropdownMenuItem({ Text(name) }, {
                    open = false
                    run()
                })
            }
        }
    }
}

/** A row that scrolls sideways when the screen is too narrow. */
@Composable
fun Bar(content: @Composable RowScope.() -> Unit) {
    Row(
        Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 8.dp),
        horizontalArrangement = Arrangement.spacedBy(10.dp),
        verticalAlignment = Alignment.CenterVertically,
        content = content,
    )
}

@Composable
fun Chip(label: String, selected: Boolean, onClick: () -> Unit) {
    FilterChip(selected, onClick, label = { Text(label) })
}

@Composable
fun Stepper(label: String, value: Int, range: IntRange, set: (Int) -> Unit) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        TextButton({ set(value - 1) }, Modifier.said(tr(R.string.s_decrease)), enabled = value > range.first) { Text("−") }
        Text(label)
        TextButton({ set(value + 1) }, Modifier.said(tr(R.string.s_increase)), enabled = value < range.last) { Text("+") }
    }
}

@Composable
fun Swatch(rgb: Int, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(32.dp)
            .background(Color(0xff000000 or rgb.toLong()), CircleShape)
            .border(if (selected) 3.dp else 1.dp, if (selected) Color.Cyan else Color.Gray, CircleShape)
            .clickable(onClick = onClick)
            .said(tr(R.string.s_colour_1_s, "#%06X".format(rgb)))
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun GridSheet(model: Model, dismiss: () -> Unit) {
    ModalBottomSheet(dismiss) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            // Moving the cells lets go of the focused one.
            fun cells(change: () -> Unit) {
                model.focus = Focus.OFF
                change()
            }
            Bar {
                listOf(tr(R.string.s_off), tr(R.string.s_columns_rows), tr(R.string.s_squares)).forEachIndexed { i, name ->
                    Chip(name, model.gridKind == i) { cells { model.gridKind = i } }
                }
            }
            if (model.gridKind == 1) {
                Stepper(tr(R.string.s_columns_1_d, model.columns), model.columns, 1..40) { cells { model.columns = it } }
                Stepper(tr(R.string.s_rows_1_d, model.rows), model.rows, 1..40) { cells { model.rows = it } }
            } else if (model.gridKind == 2) {
                Stepper(tr(R.string.s_squares_on_short_side_1_d, model.squares), model.squares, 2..40) {
                    cells { model.squares = it }
                }
                if (model.project.sheetShort > 0) {
                    val cell = model.project.cellCm
                    Stepper(
                        if (cell > 0) tr(R.string.s_square_side_1_s_cm, cm(cell)) else tr(R.string.s_square_side_off),
                        (cell * 2).toInt(), 0..20,
                    ) { halves -> cells { model.edit(model.project.copy(cellCm = halves / 2f)) } }
                }
            }
            if (model.gridKind != 0) {
                Bar {
                    Chip(tr(R.string.s_diagonals), model.diagonals) { model.diagonals = !model.diagonals }
                    Chip(tr(R.string.s_cell_labels), model.labels) { model.labels = !model.labels }
                }
                Bar {
                    Text(tr(R.string.s_line_colour))
                    colours.forEach { Swatch(it, model.gridColor == it) { model.gridColor = it } }
                }
                Text(tr(R.string.s_thickness))
                Slider(model.gridWidth, { model.gridWidth = it }, modifier = Modifier.said(tr(R.string.s_thickness)), valueRange = 1f..10f)
                Text(tr(R.string.s_opacity))
                Slider(model.gridOpacity, { model.gridOpacity = it }, modifier = Modifier.said(tr(R.string.s_opacity)), valueRange = 0.1f..1f)
                Text(tr(R.string.s_focused_cell))
                Bar {
                    Chip(tr(R.string.s_zoom_to_it), model.zoomToCell) { model.zoomToCell = !model.zoomToCell }
                    Chip(tr(R.string.s_hide_the_others), model.hideOthers) { model.hideOthers = !model.hideOthers }
                }
            }
        }
    }
}
