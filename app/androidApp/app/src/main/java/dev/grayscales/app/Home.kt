package dev.grayscales.app

import android.graphics.Bitmap
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.min
import java.nio.ByteBuffer
import java.text.DateFormat
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.max
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/**
 * The colours of the app icon. The home page is always dark, so the pictures
 * stand out.
 */
private object Ink {
    val ground = Color(0xff2b2420)
    val raised = Color(0xff3a312b)
    val text = Color(0xffede8de)
    val soft = Color(0xffbdb7ad)
    val wood = Color(0xffd0935a)
    val onWood = Color(0xff1d1512)
}

private val card = RoundedCornerShape(16.dp)

/** What a project is called on screen when it has no title: the day it began. */
private fun name(id: String, project: Project): String {
    val title = project.title.trim()
    if (title.isNotEmpty()) return title
    val began = id.toLongOrNull() ?: return tr(R.string.s_untitled)
    return DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(began))
}

private fun day(time: Long): String = when {
    time == 0L -> ""
    DateUtils.isToday(time) -> tr(R.string.s_today)
    DateUtils.isToday(time + DateUtils.DAY_IN_MILLIS) -> tr(R.string.s_yesterday)
    else -> {
        val locale = Locale.getDefault()
        val pattern = android.text.format.DateFormat.getBestDateTimePattern(locale, "dMMM")
        SimpleDateFormat(pattern, locale).format(Date(time))
    }
}

private fun details(model: Model, id: String, project: Project, time: Boolean): String {
    val parts = mutableListOf<String>()
    if (project.medium != 0) parts.add(media[project.medium].name)
    if (project.status != 0) parts.add(statuses[project.status])
    val minutes = project.millis / 60_000
    if (time && minutes > 0) parts.add(if (minutes < 60) "$minutes min" else hours(project.millis))
    parts.add(day(model.library.opened(id)))
    return parts.filter { it.isNotEmpty() }.joinToString(" · ")
}

/** Where the app opens: the last project large, ways to start one, and the rest. */
@Composable
fun Home(model: Model, sources: List<Pair<String, () -> Unit>>) {
    val ids = remember(model.revision) { model.library.recent() }
    val projects = remember(model.revision) { ids.associateWith { model.library.project(it) } }
    var deleting by remember { mutableStateOf<String?>(null) }
    var detailed by remember { mutableStateOf<String?>(null) }
    /** The collection being shown; null shows everything. */
    var shown by remember { mutableStateOf<String?>(null) }

    fun project(id: String) = projects[id] ?: Project()
    val collections = ids.map { project(it).collection.trim() }.filter { it.isNotEmpty() }
        .distinct().sorted()
    val filter = shown?.takeIf { it in collections }
    val others = if (filter == null) {
        ids.drop(1)
    } else {
        ids.filter { project(it).collection.trim() == filter }
    }

    // The sources are photos, files and the camera, in that order.
    val ways = listOf(
        tr(R.string.s_photo) to sources[0].second,
        tr(R.string.s_camera) to sources[2].second,
        tr(R.string.s_file) to sources[1].second,
        tr(R.string.s_blank) to { model.blank() },
    ).map { (label, start) ->
        label to {
            model.replacing = false
            start()
        }
    }

    CompositionLocalProvider(LocalContentColor provides Ink.text) {
        Box(
            Modifier.fillMaxSize().background(Ink.ground).safeDrawingPadding(),
            contentAlignment = Alignment.TopCenter,
        ) {
            BoxWithConstraints(Modifier.widthIn(max = 1100.dp).fillMaxSize()) {
                val wide = maxWidth >= 700.dp
                val edge = if (wide) 32.dp else 16.dp
                val content = maxWidth - edge * 2
                val gap = if (wide) 20.dp else 14.dp
                LazyVerticalGrid(
                    if (maxWidth < 600.dp) GridCells.Fixed(2) else GridCells.Adaptive(190.dp),
                    contentPadding = PaddingValues(edge),
                    horizontalArrangement = Arrangement.spacedBy(gap),
                    verticalArrangement = Arrangement.spacedBy(20.dp),
                ) {
                    item(span = { GridItemSpan(maxLineSpan) }) { Header(model) }
                    item(span = { GridItemSpan(maxLineSpan) }) {
                        val first = ids.firstOrNull()
                        if (first == null) {
                            Welcome(model, ways, wide)
                        } else {
                            val hero: @Composable (Modifier) -> Unit = {
                                Hero(
                                    model, first, project(first), it,
                                    details = { detailed = first },
                                    delete = { deleting = first },
                                )
                            }
                            if (wide) {
                                val side = min(320.dp, content * 0.32f)
                                val height = (content - side - 20.dp) / 1.6f
                                Row(
                                    Modifier.height(height),
                                    horizontalArrangement = Arrangement.spacedBy(20.dp),
                                ) {
                                    hero(Modifier.weight(1f).fillMaxHeight())
                                    NewProject(ways, large = true, Modifier.width(side).fillMaxHeight())
                                }
                            } else {
                                Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
                                    hero(Modifier.fillMaxWidth().aspectRatio(1.6f))
                                    NewProject(ways, large = false, Modifier.fillMaxWidth())
                                }
                            }
                        }
                    }
                    if (ids.size > 1) {
                        item(span = { GridItemSpan(maxLineSpan) }) {
                            Row(
                                Modifier.horizontalScroll(rememberScrollState()),
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Text(tr(R.string.s_projects), style = MaterialTheme.typography.titleMedium)
                                if (collections.isNotEmpty()) {
                                    Chip(tr(R.string.s_all), filter == null) { shown = null }
                                    collections.forEach { Chip(it, filter == it) { shown = it } }
                                }
                            }
                        }
                        items(others, key = { it }) { id ->
                            Card(
                                model, id, project(id),
                                details = { detailed = id },
                                delete = { deleting = id },
                            )
                        }
                    }
                }
            }
        }
    }

    detailed?.let { id ->
        val close = {
            detailed = null
            model.revision += 1
        }
        // The open project is the model's to save, or it would be undone later.
        if (id == model.study) {
            ProjectSheet(model, id, model.project, model::edit, close)
        } else {
            var edited by remember(id) { mutableStateOf(model.library.project(id)) }
            ProjectSheet(
                model, id, edited,
                {
                    edited = it
                    model.library.saveProject(id, it)
                },
                close,
            )
        }
    }
    deleting?.let { id ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(tr(R.string.s_delete_this_project_and_its_drawing)) },
            confirmButton = {
                TextButton({
                    model.delete(id)
                    deleting = null
                }) { Text(tr(R.string.s_delete)) }
            },
            dismissButton = { TextButton({ deleting = null }) { Text(tr(R.string.s_cancel)) } },
        )
    }
}

@Composable
private fun Header(model: Model) {
    val context = LocalContext.current
    var open by remember { mutableStateOf(false) }
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) {
            restoreBackup(context, model, it)
            model.revision++
        }
    }
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text("Grayscales", style = MaterialTheme.typography.headlineMedium, fontWeight = FontWeight.Bold)
        Spacer(Modifier.weight(1f))
        Box {
            TextButton({ open = true }) { Text(tr(R.string.s_backup), color = Ink.soft) }
            DropdownMenu(open, { open = false }) {
                DropdownMenuItem({ Text(tr(R.string.s_back_up_all)) }, {
                    open = false
                    shareBackup(context, model)
                })
                // Backups have no registered type, so any file may be chosen.
                DropdownMenuItem({ Text(tr(R.string.s_restore)) }, {
                    open = false
                    pick.launch(arrayOf("*/*"))
                })
            }
        }
    }
}

/** The ways to start a project: two by two beside the last project, otherwise a row. */
@Composable
private fun NewProject(ways: List<Pair<String, () -> Unit>>, large: Boolean, modifier: Modifier) {
    val gap = if (large) 12.dp else 8.dp
    Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(tr(R.string.s_new_project), style = MaterialTheme.typography.titleMedium)
        Column(
            if (large) Modifier.weight(1f) else Modifier,
            verticalArrangement = Arrangement.spacedBy(gap),
        ) {
            ways.chunked(if (large) 2 else ways.size).forEachIndexed { row, pair ->
                Row(
                    if (large) Modifier.weight(1f) else Modifier,
                    horizontalArrangement = Arrangement.spacedBy(gap),
                ) {
                    pair.forEachIndexed { i, (label, start) ->
                        val main = row == 0 && i == 0
                        Box(
                            Modifier.weight(1f)
                                .then(if (large) Modifier.fillMaxHeight() else Modifier.height(64.dp))
                                .clip(card)
                                .background(if (main) Ink.wood else Ink.raised)
                                .clickable(onClick = start)
                                .padding(if (large) 16.dp else 6.dp),
                            contentAlignment = if (large) Alignment.BottomStart else Alignment.Center,
                        ) {
                            Text(
                                label,
                                color = if (main) Ink.onWood else Ink.text,
                                fontWeight = FontWeight.SemiBold,
                                maxLines = 2,
                            )
                        }
                    }
                }
            }
        }
    }
}

/** Before there is any project: what the app does, and where to begin. */
@Composable
private fun Welcome(model: Model, ways: List<Pair<String, () -> Unit>>, wide: Boolean) {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 720.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
            SplitPicture(
                model, null,
                Modifier.fillMaxWidth().aspectRatio(if (wide) 2f else 4f / 3f).clip(card),
            )
            Text(tr(R.string.s_welcome), style = MaterialTheme.typography.titleLarge)
            NewProject(ways, large = false, Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun Hero(
    model: Model,
    id: String,
    project: Project,
    modifier: Modifier,
    details: () -> Unit,
    delete: () -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    Box(modifier.clip(card)) {
        SplitPicture(model, id, Modifier.fillMaxSize(), { menu = true }) { model.open(id) }
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(Brush.verticalGradient(listOf(Color.Transparent, Ink.ground.copy(alpha = 0.9f))))
                .padding(start = 16.dp, end = 16.dp, bottom = 16.dp, top = 44.dp),
            verticalAlignment = Alignment.Bottom,
        ) {
            Column(Modifier.weight(1f)) {
                Text(
                    name(id, project), style = MaterialTheme.typography.titleLarge,
                    fontWeight = FontWeight.Bold, maxLines = 2, overflow = TextOverflow.Ellipsis,
                )
                Text(details(model, id, project, time = true), style = MaterialTheme.typography.bodySmall)
            }
            Button(
                { model.open(id) },
                colors = ButtonDefaults.buttonColors(containerColor = Ink.wood, contentColor = Ink.onWood),
            ) { Text(tr(R.string.s_continue)) }
        }
        Actions(menu, { menu = false }, { model.open(id) }, details, delete)
    }
}

@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun Card(model: Model, id: String, project: Project, details: () -> Unit, delete: () -> Unit) {
    var menu by remember { mutableStateOf(false) }
    Box {
        Column(Modifier.combinedClickable(onClick = { model.open(id) }, onLongClick = { menu = true })) {
            val picture by rememberPicture(model, id, 480)
            Box(Modifier.fillMaxWidth().aspectRatio(4f / 3f).clip(RoundedCornerShape(12.dp)).background(Ink.raised)) {
                picture?.let {
                    Image(it.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.Crop)
                }
            }
            Text(
                name(id, project), Modifier.padding(top = 6.dp), fontWeight = FontWeight.SemiBold,
                maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            Text(
                details(model, id, project, time = false), color = Ink.soft,
                style = MaterialTheme.typography.bodySmall, maxLines = 1,
            )
        }
        Actions(menu, { menu = false }, { model.open(id) }, details, delete)
    }
}

@Composable
private fun Actions(
    shown: Boolean,
    close: () -> Unit,
    open: () -> Unit,
    details: () -> Unit,
    delete: () -> Unit,
) {
    DropdownMenu(shown, close) {
        listOf(R.string.s_open to open, R.string.s_details to details, R.string.s_delete to delete)
            .forEach { (label, run) ->
                DropdownMenuItem({ Text(tr(label)) }, {
                    close()
                    run()
                })
            }
    }
}

/** Reading a project takes long enough to keep it off the main thread. */
@Composable
private fun rememberPicture(model: Model, id: String, side: Int) =
    produceState<Bitmap?>(null, id, model.revision) {
        value = withContext(Dispatchers.Default) { model.library.thumbnail(id, side) }
    }

/** The picture in colour and in three values. Without a project, the test picture. */
private fun split(model: Model, id: String?): Pair<ImageBitmap, ImageBitmap>? {
    val colour = if (id != null) {
        model.library.thumbnail(id, 1024)
    } else {
        Engine.samplePicture(800, 600)?.let {
            Bitmap.createBitmap(it, 2, it[0], it[0], it[1], Bitmap.Config.ARGB_8888)
        }
    } ?: return null
    val bytes = ByteBuffer.allocate(colour.width * colour.height * 4)
    colour.copyPixelsToBuffer(bytes)
    val values = Engine.filterFrame(bytes.array(), colour.width, colour.height, 3, 0.004f, true)
        ?: return null
    return colour.asImageBitmap() to
        Bitmap.createBitmap(values, colour.width, colour.height, Bitmap.Config.ARGB_8888).asImageBitmap()
}

/** Fills the space with the middle of the picture. */
private fun DrawScope.fill(image: ImageBitmap) {
    val scale = max(size.width / image.width, size.height / image.height)
    val w = (size.width / scale).roundToInt().coerceAtMost(image.width)
    val h = (size.height / scale).roundToInt().coerceAtMost(image.height)
    drawImage(
        image,
        srcOffset = IntOffset((image.width - w) / 2, (image.height - h) / 2),
        srcSize = IntSize(w, h),
        dstSize = IntSize(size.width.roundToInt(), size.height.roundToInt()),
    )
}

/** Half in colour and half in values, with a divider to drag: what the app is for. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
private fun SplitPicture(
    model: Model,
    id: String?,
    modifier: Modifier,
    hold: () -> Unit = {},
    open: () -> Unit = {},
) {
    val pictures by produceState<Pair<ImageBitmap, ImageBitmap>?>(null, id, model.revision) {
        value = withContext(Dispatchers.Default) { split(model, id) }
    }
    var at by remember { mutableFloatStateOf(0.5f) }
    BoxWithConstraints(modifier.background(Ink.raised)) {
        val width = with(LocalDensity.current) { maxWidth.toPx() }
        val x: Dp = maxWidth * at
        Canvas(Modifier.fillMaxSize().combinedClickable(onClick = open, onLongClick = hold)) {
            pictures?.let { (colour, values) ->
                fill(colour)
                clipRect(left = size.width * at) { fill(values) }
            }
        }
        val label = tr(R.string.s_divider_between_colour_and_values)
        // Wider than the line it shows, to be easy to take hold of.
        Box(
            Modifier.offset(x = x - 22.dp).width(44.dp).fillMaxHeight()
                .draggable(
                    rememberDraggableState { at = (at + it / width).coerceIn(0f, 1f) },
                    Orientation.Horizontal,
                )
                .semantics {
                    contentDescription = label
                    progressBarRangeInfo = ProgressBarRangeInfo(at, 0f..1f, 9)
                    setProgress {
                        at = it.coerceIn(0f, 1f)
                        true
                    }
                },
            contentAlignment = Alignment.Center,
        ) {
            Box(Modifier.width(2.dp).fillMaxHeight().background(Ink.text))
            Box(Modifier.width(12.dp).height(32.dp).background(Ink.text, CircleShape))
        }
    }
}
