package dev.grayscales.app

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.pdf.PdfDocument
import android.os.SystemClock
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/** A countdown: paint drying, or a study against the clock. */
data class Countdown(
    /** Time on a study counts as time worked. */
    val study: Boolean,
    val length: Long,
    /** By the clock that runs since the device started. */
    val end: Long,
)

/** "4:05" for what is left of a countdown, kept up to date. */
@Composable
fun left(timer: Countdown): String {
    var now by remember { mutableStateOf(SystemClock.elapsedRealtime()) }
    LaunchedEffect(timer) {
        while (true) {
            now = SystemClock.elapsedRealtime()
            delay(500)
        }
    }
    val seconds = ((timer.end - now + 999) / 1000).coerceAtLeast(0)
    return "%d:%02d".format(seconds / 60, seconds % 60)
}

/** A length in cm without a needless ".0". */
fun cm(value: Float): String =
    if (value == value.roundToInt().toFloat()) value.roundToInt().toString() else "%.1f".format(value)

/** A picture made from the reference for working on paper. */
private class PaperPicture(data: IntArray) {
    /** The shares warm and cool in ten-thousandths, or a sketch's crop. */
    val found = data.copyOfRange(2, 6)
    val bitmap: Bitmap =
        Bitmap.createBitmap(data, 6, data[0], data[0], data[1], Bitmap.Config.ARGB_8888)
}

private fun paperPicture(model: Model, kind: Int, a: Int = 0, b: Int = 0, aspect: Float = 0f) =
    Engine.paperPicture(model.engine, kind, a, b, aspect)?.let { PaperPicture(it) }

/** Sizes of paper and canvas in cm, short side first. */
private val sheets = listOf(
    Triple("A5", 14.8f, 21f), Triple("A4", 21f, 29.7f), Triple("A3", 29.7f, 42f),
    Triple("24 × 32 cm", 24f, 32f), Triple("30 × 40 cm", 30f, 40f), Triple("30 × 30 cm", 30f, 30f),
)

private val sketchValues = listOf(2, 3, 4, 3)

/** Paper, transfer, composition and timers. */
@Composable
fun StudioScreen(model: Model, close: () -> Unit) {
    var tab by rememberSaveable { mutableIntStateOf(0) }
    val picture = remember(model.study) { picture(model) }
    BackHandler(onBack = close)
    Column(
        Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background)
            .safeDrawingPadding().verticalScroll(rememberScrollState()).padding(12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Bar {
            TextButton(close) { Text(tr(R.string.s_done)) }
            Text(tr(R.string.s_paper_and_studio), style = MaterialTheme.typography.titleMedium)
        }
        Bar {
            listOf(
                R.string.s_sheet, R.string.s_sketches, R.string.s_edge_map,
                R.string.s_warm_and_cool, R.string.s_timers,
            ).forEachIndexed { i, name -> Chip(tr(name), tab == i) { tab = i } }
        }
        Column(
            Modifier.widthIn(max = 520.dp).fillMaxWidth(),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            when (tab) {
                0 -> picture?.let { SheetTab(model, it, close) }
                1 -> SketchTab(model, picture, close)
                2 -> EdgeTab(model)
                3 -> WarmTab(model)
                else -> TimerTab(model)
            }
        }
    }
}

@Composable
private fun SheetTab(model: Model, picture: Bitmap, close: () -> Unit) {
    val context = LocalContext.current
    val project = model.project
    val wide = picture.width > picture.height
    val area = project.drawingArea(wide)
    var zoom by remember { mutableFloatStateOf(1f) }
    var centre by remember { mutableStateOf(Offset(0.5f, 0.5f)) }
    var pale by remember { mutableStateOf(project.medium == 1) }
    var mirrored by remember { mutableStateOf(false) }

    val chosen = sheets.indexOfFirst { it.second == project.sheetShort && it.third == project.sheetLong }
    val own = chosen < 0 && project.sheetShort > 0
    fun size(short: Float, long: Float) {
        model.edit(model.project.copy(sheetShort = short, sheetLong = long))
        zoom = 1f
        centre = Offset(0.5f, 0.5f)
    }
    Choices(
        tr(R.string.s_format_1_s, when {
            own -> tr(R.string.s_own_size)
            chosen >= 0 -> sheets[chosen].first
            else -> tr(R.string.s_no_format)
        }),
        listOf(tr(R.string.s_no_format) to {
            model.edit(model.project.copy(sheetShort = 0f, sheetLong = 0f, cellCm = 0f))
        }) + sheets.map { sheet -> sheet.first to { size(sheet.second, sheet.third) } } +
            // Somewhere to start from, unlike any listed size.
            (tr(R.string.s_own_size) to { size(20f, 25f) }),
    )
    if (own) {
        Stepper(tr(R.string.s_short_side_1_s_cm, cm(project.sheetShort)), project.sheetShort.toInt(), 5..200) {
            size(it.toFloat(), project.sheetLong)
        }
        Stepper(tr(R.string.s_long_side_1_s_cm, cm(project.sheetLong)), project.sheetLong.toInt(), 5..200) {
            size(project.sheetShort, it.toFloat())
        }
    }
    if (area == null) {
        Text(tr(R.string.s_choose_the_size_of_your_paper), textAlign = TextAlign.Center)
        return
    }
    Stepper(tr(R.string.s_tape_margin_1_s_cm, cm(project.tape)), (project.tape * 2).toInt(), 0..6) {
        model.edit(model.project.copy(tape = it / 2f))
    }
    Text(tr(R.string.s_drawing_area_1_s_2_s_cm, cm(area.first), cm(area.second)))

    // The part of the picture of the drawing's shape, as chosen.
    val shape = area.first / area.second
    val width = min(picture.width.toFloat(), picture.height * shape) * zoom
    val height = width / shape
    val left = (centre.x * picture.width - width / 2).coerceIn(0f, (picture.width - width).coerceAtLeast(0f))
    val top = (centre.y * picture.height - height / 2).coerceIn(0f, (picture.height - height).coerceAtLeast(0f))
    Box(Modifier.heightIn(max = 340.dp).aspectRatio(picture.width.toFloat() / picture.height)) {
        Image(
            picture.asImageBitmap(), tr(R.string.s_the_reference),
            Modifier.fillMaxSize().drawWithContent {
                drawContent()
                val k = size.width / picture.width
                drawRect(
                    Color.Yellow, Offset(left * k, top * k), Size(width * k, height * k),
                    style = Stroke(3.dp.toPx()),
                )
            }.pointerInput(Unit) {
                detectDragGestures { change, _ ->
                    centre = Offset(
                        (change.position.x / size.width).coerceIn(0f, 1f),
                        (change.position.y / size.height).coerceIn(0f, 1f),
                    )
                }
            },
        )
    }
    Slider(zoom, { zoom = it }, Modifier.said(tr(R.string.s_size_of_the_crop)), valueRange = 0.3f..1f)
    Button({ if (model.keep(left, top, width, height)) close() }) {
        Text(tr(R.string.s_crop_to_a_new_project))
    }

    val pages = remember(area) { Engine.transferPages(area.first, area.second) }
    Text(
        tr(R.string.s_outlines_at_real_size_1_d_pages, pages[0] * pages[1]),
        style = MaterialTheme.typography.titleMedium,
    )
    Bar {
        Chip(tr(R.string.s_pale_lines), pale) { pale = !pale }
        Chip(tr(R.string.s_mirrored), mirrored) { mirrored = !mirrored }
    }
    OutlinedButton({
        paperPicture(model, 2, if (pale) 1 else 0, if (mirrored) 1 else 0)?.let {
            shareTransfer(context, it.bitmap, area)
        }
    }) { Text(tr(R.string.s_print_transfer_sheet)) }
}

/**
 * The outlines at real size on A4 pages. Larger drawings overlap by 1 cm from
 * page to page, with crosses to lay one over the next.
 */
private fun shareTransfer(context: Context, lines: Bitmap, area: Pair<Float, Float>) {
    val unit = 72 / 2.54f
    val margin = unit
    val overlap = unit
    val (columns, rows, landscape) = Engine.transferPages(area.first, area.second)
    val pageWidth = if (landscape != 0) 842 else 595
    val pageHeight = if (landscape != 0) 595 else 842
    val innerWidth = pageWidth - 2 * margin
    val innerHeight = pageHeight - 2 * margin
    val k = min(area.first * unit / lines.width, area.second * unit / lines.height)
    val document = PdfDocument()
    val line = Paint().apply {
        style = Paint.Style.STROKE
        strokeWidth = 0.5f
    }
    for (row in 0 until rows) {
        for (column in 0 until columns) {
            val info = PdfDocument.PageInfo.Builder(pageWidth, pageHeight, row * columns + column + 1)
            val page = document.startPage(info.create())
            val canvas: Canvas = page.canvas
            val left = margin - column * (innerWidth - overlap)
            val top = margin - row * (innerHeight - overlap)
            val drawn = RectF(left, top, left + lines.width * k, top + lines.height * k)
            canvas.save()
            canvas.clipRect(margin, margin, margin + innerWidth, margin + innerHeight)
            canvas.drawBitmap(lines, null, drawn, Paint(Paint.FILTER_BITMAP_FLAG))
            // The edge of the whole drawing.
            line.color = android.graphics.Color.LTGRAY
            canvas.drawRect(drawn, line)
            canvas.restore()
            // Crosses in the middle of each overlap, at the same place in the
            // drawing on both pages.
            line.color = android.graphics.Color.BLACK
            val across = listOfNotNull(
                (margin + overlap / 2).takeIf { column > 0 },
                (margin + innerWidth - overlap / 2).takeIf { column + 1 < columns },
            )
            val down = listOfNotNull(
                (margin + overlap / 2).takeIf { row > 0 },
                (margin + innerHeight - overlap / 2).takeIf { row + 1 < rows },
            )
            val marks = listOf(0.25f, 0.75f).flatMap { part ->
                across.map { it to pageHeight * part } + down.map { pageWidth * part to it }
            }
            for ((x, y) in marks) {
                canvas.drawLine(x - 7, y, x + 7, y, line)
                canvas.drawLine(x, y - 7, x, y + 7, line)
            }
            val note = tr(R.string.s_row_column_print_at_100, row + 1, rows, column + 1, columns)
            canvas.drawText(note, margin, pageHeight - margin + 14, Paint().apply { textSize = 8f })
            document.finishPage(page)
        }
    }
    sharePdfDocument(context, document, "transfer.pdf")
}

/** The four sketches on one A4 page. */
private fun shareSketches(context: Context, sketches: List<PaperPicture>) {
    val document = PdfDocument()
    val page = document.startPage(PdfDocument.PageInfo.Builder(595, 842, 1).create())
    val cellWidth = (595 - 90) / 2f
    val cellHeight = (842 - 90) / 2f
    sketches.forEachIndexed { i, sketch ->
        val bitmap = sketch.bitmap
        val k = min(cellWidth / bitmap.width, (cellHeight - 16) / bitmap.height)
        val left = 30 + i % 2 * (cellWidth + 30)
        val top = 30 + i / 2 * (cellHeight + 30)
        val drawn = RectF(left, top, left + bitmap.width * k, top + bitmap.height * k)
        page.canvas.drawBitmap(bitmap, null, drawn, Paint(Paint.FILTER_BITMAP_FLAG))
        page.canvas.drawText(
            tr(R.string.s_1_d_values, sketchValues[i]), left, drawn.bottom + 13,
            Paint().apply { textSize = 10f },
        )
    }
    document.finishPage(page)
    sharePdfDocument(context, document, "sketches.pdf")
}

@Composable
private fun SketchTab(model: Model, picture: Bitmap?, close: () -> Unit) {
    val context = LocalContext.current
    val area = picture?.let { model.project.drawingArea(it.width > it.height) }
    val aspect = area?.let { it.first / it.second } ?: 0f
    val sketches = remember(aspect) { (0..3).mapNotNull { paperPicture(model, 3, it, aspect = aspect) } }
    var chosen by remember { mutableStateOf<Int?>(null) }
    sketches.chunked(2).forEachIndexed { row, pair ->
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            pair.forEachIndexed { column, sketch ->
                val i = row * 2 + column
                Column(
                    Modifier.weight(1f).clickable { chosen = i },
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Image(
                        sketch.bitmap.asImageBitmap(), tr(R.string.s_1_d_values, sketchValues[i]),
                        Modifier.heightIn(max = 240.dp).border(
                            3.dp,
                            if (chosen == i) MaterialTheme.colorScheme.primary else Color.Transparent,
                        ).padding(3.dp),
                    )
                    Text(tr(R.string.s_1_d_values, sketchValues[i]))
                }
            }
        }
    }
    Button(
        {
            val (left, top, width, height) = sketches[chosen!!].found
            if (model.keep(left.toFloat(), top.toFloat(), width.toFloat(), height.toFloat())) close()
        },
        enabled = chosen != null,
    ) { Text(tr(R.string.s_crop_to_this_one)) }
    TextButton({ shareSketches(context, sketches) }) { Text(tr(R.string.s_print_the_four)) }
}

@Composable
private fun Key(colour: Color, text: String) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(14.dp).background(colour))
        Text(text)
    }
}

private val soft = Color(0xFFE07018)
private val lost = Color(0xFF2468D6)

@Composable
private fun EdgeTab(model: Model) {
    val edges = remember { paperPicture(model, 0) }
    edges?.let {
        Image(it.bitmap.asImageBitmap(), tr(R.string.s_edge_map), Modifier.fillMaxWidth())
    }
    Bar {
        Key(Color(0xFF181818), tr(R.string.s_firm))
        Key(soft, tr(R.string.s_soft))
        Key(lost, tr(R.string.s_lost))
    }
    Text(tr(R.string.s_edges_explained), textAlign = TextAlign.Center)
}

@Composable
private fun WarmTab(model: Model) {
    val warm = remember { paperPicture(model, 1) } ?: return
    Image(warm.bitmap.asImageBitmap(), tr(R.string.s_warm_and_cool), Modifier.fillMaxWidth())
    Bar {
        Key(soft, tr(R.string.s_warm_1_d_percent, (warm.found[0] / 100f).roundToInt()))
        Key(lost, tr(R.string.s_cool_1_d_percent, (warm.found[1] / 100f).roundToInt()))
        Key(Color.Gray, tr(R.string.s_neutral))
    }
}

@Composable
private fun TimerTab(model: Model) {
    val timer = model.countdown
    if (timer != null) {
        Text(tr(if (timer.study) R.string.s_study else R.string.s_drying))
        Text(left(timer), fontSize = 64.sp)
        OutlinedButton({ model.stopCountdown() }) { Text(tr(R.string.s_stop)) }
        return
    }
    model.timeUp?.let { Text(it, style = MaterialTheme.typography.titleLarge) }
    @Composable
    fun minutes(choices: List<Int>, study: Boolean) {
        Bar {
            choices.forEach {
                OutlinedButton({ model.startCountdown(it, study) }) { Text(tr(R.string.s_1_d_min, it)) }
            }
        }
    }
    Text(tr(R.string.s_timed_study), style = MaterialTheme.typography.titleMedium)
    minutes(listOf(2, 5, 10, 20), true)
    Text(tr(R.string.s_the_time_counts_as_worked), textAlign = TextAlign.Center)
    Text(tr(R.string.s_drying), style = MaterialTheme.typography.titleMedium)
    minutes(listOf(2, 5, 10, 20, 30), false)
    Text(tr(R.string.s_the_sound_needs_the_app), textAlign = TextAlign.Center)
}
