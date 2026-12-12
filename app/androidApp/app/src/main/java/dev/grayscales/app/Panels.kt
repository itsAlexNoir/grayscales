package dev.grayscales.app

import android.graphics.Color as AndroidColor
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

private fun opaque(rgb: Int) = Color(0xff000000 or rgb.toLong())

/** The value scale: tap a value to single it out. */
@Composable
fun ValueStrip(model: Model) {
    val info = model.info
    Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp)) {
        info.colours.forEachIndexed { group, colour ->
            val low = if (group == 0) 0 else info.cuts[group - 1]
            val high = info.cuts.getOrElse(group) { 255 }
            Column(
                Modifier.weight(1f).padding(horizontal = 1.dp).clickable { model.select(group) },
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    Modifier.fillMaxWidth().height(24.dp)
                        .background(opaque(colour), RoundedCornerShape(4.dp))
                        .border(
                            if (model.selected == group) 3.dp else 1.dp,
                            if (model.selected == group) Color.Cyan else Color.Gray,
                            RoundedCornerShape(4.dp),
                        )
                )
                Text(
                    if (info.colours.size > 6) "${group + 1}"
                    else "${group + 1} · ${low * 100 / 255}–${high * 100 / 255}%",
                    style = MaterialTheme.typography.labelSmall,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun Sheet(title: String, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    ModalBottomSheet(dismiss) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(horizontal = 20.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Text(title, style = MaterialTheme.typography.titleLarge)
            content()
        }
    }
}

@Composable
fun ValuesSheet(model: Model, canvas: CanvasView?, dismiss: () -> Unit) {
    Sheet("Values", dismiss) {
        Stepper("${model.groups} values", model.groups, 2..12) {
            model.groups = it
            model.selected = -1
        }
        Text("Simplify")
        Slider(model.sigma, { model.sigma = it }, valueRange = 0f..45f)
        Bar {
            Chip("Fit to the picture", model.fitted) { model.fitted = !model.fitted }
            Chip("L*", model.lightness) { model.lightness = !model.lightness }
        }
        val info = model.info
        Histogram(info)
        info.cuts.forEachIndexed { i, cut ->
            Text("Border ${i + 1}|${i + 2}: ${cut * 100 / 255}%")
            Slider(cut.toFloat(), { canvas?.setCut(i, it.toInt()) }, valueRange = 1f..255f)
        }
        TextButton({ canvas?.resetCuts() }) { Text("Reset scale") }

        Text("Show the selected value by")
        Bar {
            listOf("Colour", "Blinking", "Hiding the rest").forEachIndexed { i, name ->
                Chip(name, model.selectMode == i) { model.selectMode = i }
            }
        }
        Bar {
            Text("Selection colour")
            listOf(0xff4632, 0x2878ff, 0x28c850, 0xffd200, 0xc83cdc).forEach {
                Swatch(it, model.selectionColour == it) { model.selectionColour = it }
            }
        }
        Text("Palette")
        Bar {
            listOf("Grays", "Sepia", "Cool", "Hues").forEachIndexed { i, name ->
                Chip(name, model.palette == i) { model.palette = i }
            }
        }
        Text("Outlines")
        Bar {
            listOf("Off", "Over values", "Lines only", "Inverted").forEachIndexed { i, name ->
                Chip(name, model.outline == i) { model.outline = i }
            }
        }
        if (model.outline != 0) {
            Text("Line width")
            Slider(model.outlineWidth, { model.outlineWidth = it }, valueRange = 1f..8f)
        }
    }
}

/** How much of the picture has each value, with the borders of the groups. */
@Composable
private fun Histogram(info: Info) {
    val cutColour = MaterialTheme.colorScheme.primary
    Canvas(Modifier.fillMaxWidth().height(70.dp)) {
        val top = maxOf(info.histogram.maxOrNull() ?: 1, 1).toFloat()
        val step = size.width / 256
        info.histogram.forEachIndexed { value, count ->
            val h = size.height * count / top
            drawRect(Color.Gray, Offset(value * step, size.height - h), Size(step, h))
        }
        info.cuts.forEach { drawRect(cutColour, Offset(it * step, 0f), Size(3f, size.height)) }
    }
}

@Composable
fun AdjustSheet(model: Model, dismiss: () -> Unit) {
    Sheet("Adjust", dismiss) {
        Text("Brightness")
        Slider(model.brightness, { model.brightness = it }, valueRange = -0.5f..0.5f)
        Text("Contrast")
        Slider(model.contrast, { model.contrast = it }, valueRange = 0.5f..2f)
        Text("Saturation")
        Slider(model.saturation, { model.saturation = it }, valueRange = 0f..2f)
        TextButton({
            model.brightness = 0f
            model.contrast = 1f
            model.saturation = 1f
        }) { Text("Reset") }
    }
}

/** What the eyedropper is over. */
@Composable
fun PickCard(pick: Pick, modifier: Modifier) {
    val rgb = pick.colour
    val r = rgb shr 16 and 255
    val g = rgb shr 8 and 255
    val b = rgb and 255
    val hsv = FloatArray(3).also { AndroidColor.RGBToHSV(r, g, b, it) }
    Surface(modifier, shape = RoundedCornerShape(10.dp), tonalElevation = 6.dp) {
        Row(Modifier.padding(10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Box(Modifier.size(44.dp).background(opaque(rgb), RoundedCornerShape(6.dp)))
            Column {
                Text("Value ${pick.value}% · group ${pick.group + 1}")
                Text("#%06X  RGB %d %d %d".format(rgb, r, g, b))
                Text("HSB ${hsv[0].toInt()}° ${(hsv[1] * 100).toInt()}% ${(hsv[2] * 100).toInt()}%")
            }
        }
    }
}
