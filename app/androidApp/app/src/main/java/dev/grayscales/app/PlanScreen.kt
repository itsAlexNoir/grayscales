package dev.grayscales.app

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.RectF
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlin.math.abs

/** One step of painting the reference. */
private class PlanStep(data: IntArray) {
    private val width = data[0]
    private val height = data[1]
    /** The gray the step lays down, 0 to 255. */
    val tone = data[3]
    private val pictures = List(2) {
        Bitmap.createBitmap(data, 4 + it * width * height, width, width, height, Bitmap.Config.ARGB_8888)
    }
    val now = pictures[0]
    val after = pictures[1]
}

/** The order to paint the reference in, one value at a time. */
@Composable
fun PlanScreen(model: Model, close: () -> Unit) {
    val context = LocalContext.current
    val dark = model.project.darkFirst
    fun bit(step: Int) = 1 shl (step + if (dark) 16 else 0)
    fun ticked(step: Int) = model.project.stepsDone and bit(step) != 0

    val medium = model.project.medium
    val steps = remember(dark, medium, model.groups, model.sigma, model.edges) {
        // The canvas is covered, so nothing else hands the engine a new medium.
        Engine.settings(model.engine, model.settings())
        generateSequence(0) { it + 1 }
            .map { Engine.planStep(model.engine, it, dark) }
            .takeWhile { it != null }
            .map { PlanStep(it!!) }
            .toList()
    }
    // Carry on from the first step not yet ticked off.
    var index by remember(steps) { mutableStateOf(steps.indices.firstOrNull { !ticked(it) } ?: 0) }
    var showingResult by remember(steps) { mutableStateOf(false) }
    fun move(by: Int) {
        index = (index + by).coerceIn(0, (steps.size - 1).coerceAtLeast(0))
        showingResult = false
    }
    fun label(step: Int) = tr(R.string.s_step_1_d_of_2_d, step + 1, steps.size)
    BackHandler { close() }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ close() }) { Text(tr(R.string.s_done)) }
            Text(tr(R.string.s_step_plan), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
            TextButton(
                { sharePicture(context, sheet(steps, ::label), "step-plan.png") },
                enabled = steps.isNotEmpty(),
            ) { Text(tr(R.string.s_share_sheet)) }
        }
        Choices(
            tr(R.string.s_medium_1_s, media[medium].name),
            media.mapIndexed { i, it -> it.name to { model.edit(model.project.choose(i)) } },
        )
        Bar {
            Chip(tr(R.string.s_light_to_dark), !dark) { model.edit(model.project.copy(darkFirst = false)) }
            Chip(tr(R.string.s_dark_to_light), dark) { model.edit(model.project.copy(darkFirst = true)) }
        }
        val step = steps.getOrNull(index)
        if (step == null) {
            Box(Modifier.weight(1f), contentAlignment = Alignment.Center) {
                Text(tr(R.string.s_nothing_to_plan), textAlign = TextAlign.Center)
            }
            return@Column
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            TextButton({ move(-1) }, enabled = index > 0) { Text(tr(R.string.s_previous_step)) }
            Text(label(index), style = MaterialTheme.typography.titleMedium)
            TextButton({ move(1) }, enabled = index < steps.lastIndex) { Text(tr(R.string.s_next_step)) }
        }
        var dragged by remember { mutableStateOf(0f) }
        Image(
            (if (showingResult) step.after else step.now).asImageBitmap(),
            label(index),
            Modifier.weight(1f).fillMaxWidth().pointerInput(steps) {
                detectHorizontalDragGestures(
                    onDragStart = { dragged = 0f },
                    onDragEnd = { if (abs(dragged) > 100) move(if (dragged < 0) 1 else -1) },
                ) { _, amount -> dragged += amount }
            },
        )
        Bar {
            Chip(tr(R.string.s_paint_now), !showingResult) { showingResult = false }
            Chip(tr(R.string.s_after_this_step), showingResult) { showingResult = true }
        }
        Row(
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Box(
                Modifier.size(28.dp)
                    .background(Color(step.tone, step.tone, step.tone))
                    .border(1.dp, MaterialTheme.colorScheme.outline),
            )
            Text(tr(R.string.s_paint_the_orange_areas))
        }
        if (medium > 0) {
            Text(
                media[medium].tip,
                style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            )
        }
        if (!dark) {
            Text(
                tr(R.string.s_leave_the_blue_stripes),
                style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            )
        }
        Chip(tr(R.string.s_step_done), ticked(index)) {
            model.edit(model.project.copy(stepsDone = model.project.stepsDone xor bit(index)))
        }
    }
}

/** Every step's areas to paint, two to a row, to print or keep by the easel. */
private fun sheet(steps: List<PlanStep>, label: (Int) -> String): Bitmap {
    val width = 600f
    val height = width * steps[0].now.height / steps[0].now.width
    val margin = 24f
    val caption = 36f
    val page = Bitmap.createBitmap(
        (width * 2 + margin * 3).toInt(),
        ((steps.size + 1) / 2 * (height + caption + margin) + margin).toInt(),
        Bitmap.Config.ARGB_8888,
    )
    val canvas = Canvas(page)
    canvas.drawColor(android.graphics.Color.WHITE)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
        textSize = 24f
        isFakeBoldText = true
    }
    steps.forEachIndexed { i, step ->
        val x = margin + i % 2 * (width + margin)
        val y = margin + i / 2 * (height + caption + margin)
        paint.color = android.graphics.Color.BLACK
        canvas.drawText(label(i), x, y + 22f, paint)
        val swatch = RectF(x + width - 56, y, x + width, y + 28)
        paint.color = android.graphics.Color.rgb(step.tone, step.tone, step.tone)
        canvas.drawRect(swatch, paint)
        paint.color = android.graphics.Color.BLACK
        paint.style = Paint.Style.STROKE
        canvas.drawRect(swatch, paint)
        paint.style = Paint.Style.FILL
        canvas.drawBitmap(step.now, null, RectF(x, y + caption, x + width, y + caption + height), paint)
    }
    return page
}
