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
    var showingGallery by remember { mutableStateOf(false) }
    var showingBrush by remember { mutableStateOf(false) }
    var showingLayers by remember { mutableStateOf(false) }
    var showingColour by remember { mutableStateOf(false) }
    var showingSources by remember { mutableStateOf(false) }
    val sources = rememberSources(model)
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

    Column(Modifier.fillMaxSize().safeDrawingPadding()) {
        if (!model.fullScreen) {
            Bar {
                Choices("New", sources + ("Blank page" to { model.blank() }))
                TextButton({ showingGallery = true }) { Text("Gallery") }
                listOf("Colour", "Gray", "Values").forEachIndexed { i, name ->
                    Chip(name, model.view == i) { model.view = i }
                }
                TextButton({ showingValues = true }) { Text("Values") }
                TextButton({ showingAdjust = true }) { Text("Adjust") }
                TextButton({ showingGrid = true }) { Text("Grid") }
                Chip("Eyedropper", model.tool == Tool.EYEDROPPER) {
                    model.use(if (model.tool == Tool.EYEDROPPER) Tool.DRAW else Tool.EYEDROPPER)
                }
                Choices(
                    "More",
                    listOf(
                        (if (model.flip) "Flip back" else "Flip") to { model.flip = !model.flip },
                        "Fit to screen" to { canvas?.resetView() ?: Unit },
                        "Replace reference…" to { showingSources = true },
                        "Crop" to { model.use(Tool.CROP) },
                        "Full screen" to { model.fullScreen = true },
                        (if (model.keepAwake) "Let screen sleep" else "Keep screen on") to {
                            model.keepAwake = !model.keepAwake
                        },
                        "Share image" to { shareImage(context, model) },
                    ) + Paper.entries.map { paper ->
                        "Print on ${paper.label}" to { sharePdf(context, model, paper) }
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
                                Focus.OFF -> "Focus cell"
                                Focus.PICKING -> "Tap a cell"
                                Focus.FOCUSED -> "Show all"
                            }
                        )
                    }
                    if (model.focus == Focus.FOCUSED) {
                        OutlinedButton({ canvas?.focusStep(true) }) { Text("›") }
                    }
                }
            }
            if (model.view == 2) ValueStrip(model)
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            AndroidView(
                factory = { CanvasView(it, model).also { view -> canvas = view } },
                modifier = Modifier.fillMaxSize(),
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
                        Text("Drag a rectangle")
                        TextButton({ model.use(Tool.DRAW) }) { Text("Cancel") }
                        TextButton({ model.crop() }, enabled = model.hasCrop) { Text("Crop") }
                    }
                }
            }
            if (model.fullScreen) {
                TextButton({ model.fullScreen = false }, Modifier.align(Alignment.TopEnd)) {
                    Text("Exit full screen")
                }
            }
        }
        if (!model.fullScreen) {
            Bar {
                TextButton({ canvas?.undo(false) }) { Text("Undo") }
                TextButton({ canvas?.undo(true) }) { Text("Redo") }
                Chip("Eraser", model.erase) { model.erase = !model.erase }
                TextButton({ showingBrush = true }) { Text(brushNames[model.kind]) }
                TextButton({ showingLayers = true }) { Text("Layers") }
                TextButton({ showingColour = true }) { Text("Colour") }
                (model.recent.take(4) + colours).distinct().forEach {
                    Swatch(it, model.colour == it) {
                        model.colour = it
                        model.erase = false
                    }
                }
                Text("Size")
                Slider(model.brushSize, { model.brushSize = it }, Modifier.width(160.dp), valueRange = 2f..240f)
                Text("Opacity")
                Slider(model.opacity, { model.opacity = it }, Modifier.width(140.dp), valueRange = 0.05f..1f)
            }
        }
    }
    if (showingGrid) GridSheet(model) { showingGrid = false }
    if (showingValues) ValuesSheet(model, canvas) { showingValues = false }
    if (showingAdjust) AdjustSheet(model) { showingAdjust = false }
    if (showingGallery) Gallery(model) { showingGallery = false }
    if (showingBrush) BrushSheet(model) { showingBrush = false }
    if (showingLayers) LayersSheet(model, canvas) { showingLayers = false }
    if (showingColour) ColourSheet(model) { showingColour = false }
    if (showingSources) {
        Sheet("Replace reference", { showingSources = false }) {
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
private fun Choices(label: String, actions: List<Pair<String, () -> Unit>>) {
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
        TextButton({ set(value - 1) }, enabled = value > range.first) { Text("−") }
        Text(label)
        TextButton({ set(value + 1) }, enabled = value < range.last) { Text("+") }
    }
}

@Composable
fun Swatch(rgb: Int, selected: Boolean, onClick: () -> Unit) {
    Box(
        Modifier.size(32.dp)
            .background(Color(0xff000000 or rgb.toLong()), CircleShape)
            .border(if (selected) 3.dp else 1.dp, if (selected) Color.Cyan else Color.Gray, CircleShape)
            .clickable(onClick = onClick)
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
                listOf("Off", "Columns & rows", "Squares").forEachIndexed { i, name ->
                    Chip(name, model.gridKind == i) { cells { model.gridKind = i } }
                }
            }
            if (model.gridKind == 1) {
                Stepper("Columns: ${model.columns}", model.columns, 1..40) { cells { model.columns = it } }
                Stepper("Rows: ${model.rows}", model.rows, 1..40) { cells { model.rows = it } }
            } else if (model.gridKind == 2) {
                Stepper("Squares on short side: ${model.squares}", model.squares, 2..40) {
                    cells { model.squares = it }
                }
            }
            if (model.gridKind != 0) {
                Bar {
                    Chip("Diagonals", model.diagonals) { model.diagonals = !model.diagonals }
                    Chip("Cell labels", model.labels) { model.labels = !model.labels }
                }
                Bar {
                    Text("Line colour")
                    colours.forEach { Swatch(it, model.gridColor == it) { model.gridColor = it } }
                }
                Text("Thickness")
                Slider(model.gridWidth, { model.gridWidth = it }, valueRange = 1f..10f)
                Text("Opacity")
                Slider(model.gridOpacity, { model.gridOpacity = it }, valueRange = 0.1f..1f)
                Text("Focused cell")
                Bar {
                    Chip("Zoom to it", model.zoomToCell) { model.zoomToCell = !model.zoomToCell }
                    Chip("Hide the others", model.hideOthers) { model.hideOthers = !model.hideOthers }
                }
            }
        }
    }
}
