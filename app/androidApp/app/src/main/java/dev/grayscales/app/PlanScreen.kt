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
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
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
import kotlin.math.roundToInt

/** One step of painting the reference. */
private class PlanStep(data: IntArray) {
    private val width = data[0]
    private val height = data[1]
    /** The gray the step lays down, 0 to 255. */
    val tone = data[3]
    /** Laid with white chalk, on toned paper. */
    val chalk = data[4] != 0
    private val pictures = List(2) {
        Bitmap.createBitmap(data, 5 + it * width * height, width, width, height, Bitmap.Config.ARGB_8888)
    }
    val now = pictures[0]
    val after = pictures[1]
}

/** The white to keep, with its small highlights ringed. */
private class Whites(data: IntArray) {
    val highlights = data[2]
    val picture: Bitmap =
        Bitmap.createBitmap(data, 3, data[0], data[0], data[1], Bitmap.Config.ARGB_8888)
}

/** Common papers, by tone in percent of white. */
private val papers get() = listOf(
    0 to tr(R.string.s_white_paper), 85 to tr(R.string.s_cream_paper),
    55 to tr(R.string.s_grey_paper), 30 to tr(R.string.s_dark_paper),
    8 to tr(R.string.s_black_paper),
)

/** The order to paint the reference in, one value at a time. */
@Composable
fun PlanScreen(model: Model, close: () -> Unit) {
    val context = LocalContext.current
    val paper = model.project.paper
    val toned = paper > 0
    val dark = model.project.darkFirst && !toned
    var photographing by remember { mutableStateOf(false) }
    var sliding by remember(paper) { mutableFloatStateOf(paper.toFloat()) }
    fun use(tone: Int) {
        if (tone != paper) model.edit(model.project.copy(paper = tone, stepsDone = 0))
    }
    fun bit(step: Int) = 1 shl (step + if (dark) 16 else 0)
    fun ticked(step: Int) = model.project.stepsDone and bit(step) != 0

    val medium = model.project.medium
    val steps = remember(dark, paper, medium, model.groups, model.sigma, model.edges) {
        // The canvas is covered, so nothing else hands the engine a new medium.
        Engine.settings(model.engine, model.settings())
        generateSequence(0) { it + 1 }
            .map { Engine.planStep(model.engine, it, dark, if (toned) paper else 100) }
            .takeWhile { it != null }
            .map { PlanStep(it!!) }
            .toList()
    }
    // Only washes leave the paper itself as the white.
    val whites = remember(steps) {
        if (toned || dark) null else Engine.whites(model.engine)?.let { Whites(it) }
    }
    // Carry on from the first step not yet ticked off.
    var index by remember(steps) { mutableStateOf(steps.indices.firstOrNull { !ticked(it) } ?: 0) }
    /** 0 what to paint now, 1 the sheet after it, 2 the white to keep. */
    var shown by remember(steps) { mutableStateOf(0) }
    fun move(by: Int) {
        index = (index + by).coerceIn(0, (steps.size - 1).coerceAtLeast(0))
        shown = 0
    }
    fun label(step: Int) = tr(R.string.s_step_1_d_of_2_d, step + 1, steps.size)
    BackHandler { if (photographing) photographing = false else close() }

    if (photographing) {
        Column(
            Modifier.fillMaxSize().safeDrawingPadding().padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(tr(R.string.s_put_the_sheet_in_the_middle), textAlign = TextAlign.Center)
            PhotoButtons(model) { rgba, width, height ->
                val tone = Engine.paperTone(rgba, width, height)
                // As light as white paper is white paper.
                use(if (tone >= 95) 0 else tone)
                photographing = false
            }
            TextButton({ photographing = false }) { Text(tr(R.string.s_cancel)) }
        }
        return
    }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ close() }) { Text(tr(R.string.s_done)) }
            Text(tr(R.string.s_step_plan), Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
            TextButton(
                { sharePicture(context, sheet(steps, whites?.picture, ::label), "step-plan.png") },
                enabled = steps.isNotEmpty(),
            ) { Text(tr(R.string.s_share_sheet)) }
        }
        Choices(
            tr(R.string.s_medium_1_s, media[medium].name),
            media.mapIndexed { i, it -> it.name to { model.edit(model.project.choose(i)) } },
        )
        Choices(
            papers.firstOrNull { it.first == paper }?.second ?: tr(R.string.s_paper_1_d_of_white, paper),
            papers.map { (tone, name) -> name to { use(tone) } } +
                (tr(R.string.s_photograph_the_sheet) to { photographing = true }),
        )
        if (toned) {
            Slider(
                sliding, { sliding = it }, Modifier.said(tr(R.string.s_paper_tone)),
                valueRange = 1f..99f, onValueChangeFinished = { use(sliding.roundToInt()) },
            )
            Text(
                tr(R.string.s_darks_in_charcoal),
                style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            )
        } else {
            Bar {
                Chip(tr(R.string.s_light_to_dark), !dark) { model.edit(model.project.copy(darkFirst = false)) }
                Chip(tr(R.string.s_dark_to_light), dark) { model.edit(model.project.copy(darkFirst = true)) }
            }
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
            when {
                shown == 2 && whites != null -> whites.picture
                shown == 1 -> step.after
                else -> step.now
            }.asImageBitmap(),
            label(index),
            Modifier.weight(1f).fillMaxWidth().pointerInput(steps) {
                detectHorizontalDragGestures(
                    onDragStart = { dragged = 0f },
                    onDragEnd = { if (abs(dragged) > 100) move(if (dragged < 0) 1 else -1) },
                ) { _, amount -> dragged += amount }
            },
        )
        Bar {
            Chip(tr(R.string.s_paint_now), shown == 0) { shown = 0 }
            Chip(tr(R.string.s_after_this_step), shown == 1) { shown = 1 }
            if (whites != null) Chip(tr(R.string.s_whites), shown == 2) { shown = 2 }
        }
        if (shown == 2 && whites != null) {
            Text(
                tr(R.string.s_keep_the_striped_1_d, whites.highlights),
                style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
            )
        }
        if (shown != 2) {
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Box(
                    Modifier.size(28.dp)
                        .background(Color(step.tone, step.tone, step.tone))
                        .border(1.dp, MaterialTheme.colorScheme.outline),
                )
                Text(tr(if (step.chalk) R.string.s_add_white_chalk else R.string.s_paint_the_orange_areas))
            }
            if (medium > 0) {
                Text(
                    media[medium].tip,
                    style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
                )
            }
            if (!dark && !toned) {
                Text(
                    tr(R.string.s_leave_the_blue_stripes),
                    style = MaterialTheme.typography.bodySmall, textAlign = TextAlign.Center,
                )
            }
        }
        Chip(tr(R.string.s_step_done), ticked(index)) {
            model.edit(model.project.copy(stepsDone = model.project.stepsDone xor bit(index)))
        }
    }
}

/** Every step's areas to paint, two to a row, to print or keep by the easel. */
private fun sheet(steps: List<PlanStep>, whites: Bitmap?, label: (Int) -> String): Bitmap {
    val width = 600f
    val height = width * steps[0].now.height / steps[0].now.width
    val margin = 24f
    val caption = 36f
    // The white to keep comes first, when there is one.
    val panels = listOfNotNull(whites?.let { Triple(tr(R.string.s_whites), it, null) }) +
        steps.mapIndexed { i, step -> Triple(label(i), step.now, step.tone) }
    val page = Bitmap.createBitmap(
        (width * 2 + margin * 3).toInt(),
        ((panels.size + 1) / 2 * (height + caption + margin) + margin).toInt(),
        Bitmap.Config.ARGB_8888,
    )
    val canvas = Canvas(page)
    canvas.drawColor(android.graphics.Color.WHITE)
    val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG).apply {
        textSize = 24f
        isFakeBoldText = true
    }
    panels.forEachIndexed { i, (title, picture, tone) ->
        val x = margin + i % 2 * (width + margin)
        val y = margin + i / 2 * (height + caption + margin)
        paint.color = android.graphics.Color.BLACK
        canvas.drawText(title, x, y + 22f, paint)
        if (tone != null) {
            val swatch = RectF(x + width - 56, y, x + width, y + 28)
            paint.color = android.graphics.Color.rgb(tone, tone, tone)
            canvas.drawRect(swatch, paint)
            paint.color = android.graphics.Color.BLACK
            paint.style = Paint.Style.STROKE
            canvas.drawRect(swatch, paint)
            paint.style = Paint.Style.FILL
        }
        canvas.drawBitmap(picture, null, RectF(x, y + caption, x + width, y + caption + height), paint)
    }
    return page
}
