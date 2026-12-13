package dev.grayscales.app

import android.graphics.Bitmap
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import java.nio.ByteBuffer
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A painting compared with its reference. */
private class Checked(data: IntArray) {
    private val width = data[0]
    private val height = data[1]
    val tooLight = (data[2] / 10f).roundToInt()
    val tooDark = (data[3] / 10f).roundToInt()
    private val pictures = List(4) {
        Bitmap.createBitmap(data, 4 + it * width * height, width, width, height, Bitmap.Config.ARGB_8888)
    }
    val straightened = pictures[0]
    val reference = pictures[1]
    val work = pictures[2]
    val difference = pictures[3]
}

private class Work(val rgba: ByteArray, val width: Int, val height: Int) {
    val picture: Bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also {
        it.copyPixelsFromBuffer(ByteBuffer.wrap(rgba))
    }
}

/** The corners of the paper, as shares of the photo, clockwise from top left. */
private val start = listOf(Offset(0.1f, 0.1f), Offset(0.9f, 0.1f), Offset(0.9f, 0.9f), Offset(0.1f, 0.9f))

/** Photograph the painting, mark its corners, and see where its values differ. */
@Composable
fun CheckScreen(model: Model, close: () -> Unit) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    var work by remember { mutableStateOf<Work?>(null) }
    var checked by remember { mutableStateOf<Checked?>(null) }
    var shown by remember { mutableStateOf(0) }
    val corners = remember { mutableStateListOf<Offset>().apply { addAll(start) } }

    // Each painting checked joins the project's progress photos, once.
    fun keep() {
        checked?.let {
            val folder = model.library.folder(model.study).resolve("timeline").apply { mkdirs() }
            folder.resolve("${System.currentTimeMillis()}.jpg").outputStream().use { out ->
                it.straightened.compress(Bitmap.CompressFormat.JPEG, 90, out)
            }
        }
        checked = null
    }
    val sources = rememberSources { uri: Uri ->
        scope.launch {
            val read = withContext(Dispatchers.Default) { model.decode(uri) }
            if (read == null) {
                Toast.makeText(context, tr(R.string.s_the_photo_could_not_be_read), Toast.LENGTH_LONG).show()
                return@launch
            }
            keep()
            work = Work(read.first, read.second, read.third)
            corners.clear()
            corners.addAll(start)
        }
    }
    fun leave() {
        keep()
        close()
    }
    BackHandler { leave() }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ leave() }) { Text(tr(R.string.s_done)) }
            Text(tr(R.string.s_check_my_work), style = MaterialTheme.typography.titleLarge)
        }
        val result = checked
        val photo = work
        if (result != null) {
            Bar {
                listOf(R.string.s_differences, R.string.s_values, R.string.s_my_painting)
                    .forEachIndexed { i, name -> Chip(tr(name), shown == i) { shown = i } }
            }
            val area = Modifier.weight(1f).fillMaxWidth()
            when (shown) {
                1 -> Divided(result.reference, result.work, area)
                else -> Fitted(if (shown == 0) result.difference else result.straightened, area)
            }
            if (shown == 1) {
                Text(tr(R.string.s_reference_on_the_left), textAlign = TextAlign.Center)
            } else {
                Row(horizontalArrangement = Arrangement.spacedBy(20.dp)) {
                    Legend(Color(0xff2468d6), tr(R.string.s_too_light_1_d, result.tooLight))
                    Legend(Color(0xffe07018), tr(R.string.s_too_dark_1_d, result.tooDark))
                }
            }
            Text(
                tr(R.string.s_room_light_changes_a_photo),
                style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            )
            Row {
                TextButton({ checked = null }) { Text(tr(R.string.s_adjust_corners)) }
                TextButton({
                    keep()
                    work = null
                }) { Text(tr(R.string.s_another_photo)) }
            }
        } else if (photo != null) {
            Text(tr(R.string.s_drag_the_four_points), textAlign = TextAlign.Center)
            Corners(photo.picture, corners, Modifier.weight(1f).fillMaxWidth())
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                TextButton({ work = null }) { Text(tr(R.string.s_another_photo)) }
                Button({
                    val points = corners.flatMap { listOf(it.x * photo.width, it.y * photo.height) }
                    checked = Engine.check(
                        model.engine, photo.rgba, photo.width, photo.height, points.toFloatArray(),
                    )?.let { Checked(it) }
                }) { Text(tr(R.string.s_compare)) }
            }
        } else {
            Column(
                Modifier.weight(1f),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Text(tr(R.string.s_photograph_your_painting), textAlign = TextAlign.Center)
                // Photos, files and the camera; the camera is the usual one here.
                Button(sources[2].second) { Text(sources[2].first) }
                TextButton(sources[0].second) { Text(sources[0].first) }
                TextButton(sources[1].second) { Text(sources[1].first) }
            }
        }
    }
}

/** Where a picture of this size sits when fitted and centred. */
private fun fit(space: Size, width: Int, height: Int): Pair<Offset, Size> {
    val scale = min(space.width / width, space.height / height)
    val size = Size(width * scale, height * scale)
    return Offset((space.width - size.width) / 2, (space.height - size.height) / 2) to size
}

private fun DrawScope.picture(image: Bitmap, at: Offset, to: Size) {
    drawImage(
        image.asImageBitmap(),
        dstOffset = IntOffset(at.x.roundToInt(), at.y.roundToInt()),
        dstSize = IntSize(to.width.roundToInt(), to.height.roundToInt()),
    )
}

@Composable
private fun Fitted(image: Bitmap, modifier: Modifier) {
    Canvas(modifier) {
        val (at, to) = fit(size, image.width, image.height)
        picture(image, at, to)
    }
}

/** The photo with a point to drag to each corner of the paper. */
@Composable
private fun Corners(image: Bitmap, corners: MutableList<Offset>, modifier: Modifier) {
    var held by remember { mutableStateOf(-1) }
    Box(modifier) {
        Canvas(
            Modifier.fillMaxSize().pointerInput(image) {
                detectDragGestures(
                    onDragStart = { from ->
                        val (at, to) = fit(Size(size.width.toFloat(), size.height.toFloat()), image.width, image.height)
                        // The nearest point, wherever the finger lands.
                        held = corners.indices.minBy {
                            (at + Offset(corners[it].x * to.width, corners[it].y * to.height) - from).getDistance()
                        }
                    },
                ) { _, moved ->
                    val (_, to) = fit(Size(size.width.toFloat(), size.height.toFloat()), image.width, image.height)
                    if (held >= 0) {
                        val next = corners[held] + Offset(moved.x / to.width, moved.y / to.height)
                        corners[held] = Offset(next.x.coerceIn(0f, 1f), next.y.coerceIn(0f, 1f))
                    }
                }
            }
        ) {
            val (at, to) = fit(size, image.width, image.height)
            picture(image, at, to)
            val points = corners.map { at + Offset(it.x * to.width, it.y * to.height) }
            val outline = Path().apply {
                moveTo(points[0].x, points[0].y)
                points.drop(1).forEach { lineTo(it.x, it.y) }
                close()
            }
            drawPath(outline, Color.Yellow, style = Stroke(2.dp.toPx()))
            points.forEach {
                drawCircle(Color(0x33000000), 15.dp.toPx(), it)
                drawCircle(Color.Yellow, 15.dp.toPx(), it, style = Stroke(3.dp.toPx()))
            }
        }
    }
}

/** Two pictures of one size, one each side of a divider to drag. */
@Composable
private fun Divided(left: Bitmap, right: Bitmap, modifier: Modifier) {
    var split by remember { mutableFloatStateOf(0.5f) }
    Canvas(
        modifier.said(tr(R.string.s_divider_between_reference_and_painting))
            .pointerInput(left) {
                detectHorizontalDragGestures { change, _ ->
                    val (at, to) = fit(Size(size.width.toFloat(), size.height.toFloat()), left.width, left.height)
                    split = ((change.position.x - at.x) / to.width).coerceIn(0f, 1f)
                }
            }
    ) {
        val (at, to) = fit(size, left.width, left.height)
        val x = at.x + to.width * split
        picture(left, at, to)
        clipRect(left = x) { picture(right, at, to) }
        drawLine(Color.Yellow, Offset(x, at.y), Offset(x, at.y + to.height), 2.dp.toPx())
    }
}

@Composable
private fun Legend(colour: Color, text: String) {
    Row(
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Box(Modifier.size(14.dp).background(colour))
        Text(text)
    }
}
