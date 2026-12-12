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
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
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
                    // Colour groups have no range of values to name.
                    if (info.colours.size > 6 || model.view == 3) "${group + 1}"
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
fun Sheet(title: String, dismiss: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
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
    Sheet(tr(R.string.s_values), dismiss) {
        Stepper(tr(R.string.s_1_d_values, model.groups), model.groups, 2..12) {
            model.groups = it
            model.selected = -1
        }
        Text(tr(R.string.s_simplify))
        Slider(model.sigma, { model.sigma = it }, modifier = Modifier.said(tr(R.string.s_simplify)), valueRange = 0f..45f)
        Text(tr(R.string.s_edges))
        Bar {
            listOf(tr(R.string.s_soft), tr(R.string.s_hard), tr(R.string.s_curved), tr(R.string.s_blocky)).forEachIndexed { i, name ->
                Chip(name, model.edges == i) { model.edges = i }
            }
        }
        Bar {
            Chip(tr(R.string.s_fit_to_the_picture), model.fitted) { model.fitted = !model.fitted }
            Chip("L*", model.lightness) { model.lightness = !model.lightness }
        }
        val info = model.info
        Histogram(info)
        info.cuts.forEachIndexed { i, cut ->
            val name = tr(R.string.s_border_1_d_2_d_3_d, i + 1, i + 2, cut * 100 / 255)
            Text(name)
            Slider(modifier = Modifier.said(name), value = cut.toFloat(), onValueChange = { canvas?.setCut(i, it.toInt()) }, valueRange = 1f..255f)
        }
        TextButton({ canvas?.resetCuts() }) { Text(tr(R.string.s_reset_scale)) }

        Text(tr(R.string.s_show_the_selected_value_by))
        Bar {
            listOf(tr(R.string.s_colour), tr(R.string.s_blinking), tr(R.string.s_hiding_the_rest)).forEachIndexed { i, name ->
                Chip(name, model.selectMode == i) { model.selectMode = i }
            }
        }
        Bar {
            Text(tr(R.string.s_selection_colour))
            listOf(0xff4632, 0x2878ff, 0x28c850, 0xffd200, 0xc83cdc).forEach {
                Swatch(it, model.selectionColour == it) { model.selectionColour = it }
            }
        }
        Text(tr(R.string.s_palette))
        Bar {
            listOf(tr(R.string.s_grays), tr(R.string.s_sepia), tr(R.string.s_cool), tr(R.string.s_hues)).forEachIndexed { i, name ->
                Chip(name, model.palette == i) { model.palette = i }
            }
        }
        Text(tr(R.string.s_outlines))
        Bar {
            listOf(tr(R.string.s_off), tr(R.string.s_over_values), tr(R.string.s_lines_only), tr(R.string.s_inverted)).forEachIndexed { i, name ->
                Chip(name, model.outline == i) { model.outline = i }
            }
        }
        if (model.outline != 0) {
            Text(tr(R.string.s_line_width))
            Slider(model.outlineWidth, { model.outlineWidth = it }, modifier = Modifier.said(tr(R.string.s_line_width)), valueRange = 1f..8f)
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
    Sheet(tr(R.string.s_adjust), dismiss) {
        Text(tr(R.string.s_brightness))
        Slider(model.brightness, { model.brightness = it }, modifier = Modifier.said(tr(R.string.s_brightness)), valueRange = -0.5f..0.5f)
        Text(tr(R.string.s_contrast))
        Slider(model.contrast, { model.contrast = it }, modifier = Modifier.said(tr(R.string.s_contrast)), valueRange = 0.5f..2f)
        Text(tr(R.string.s_saturation))
        Slider(model.saturation, { model.saturation = it }, modifier = Modifier.said(tr(R.string.s_saturation)), valueRange = 0f..2f)
        TextButton({
            model.brightness = 0f
            model.contrast = 1f
            model.saturation = 1f
        }) { Text(tr(R.string.s_reset)) }
        Text(tr(R.string.s_fade_the_photo_for_tracing))
        Slider(model.fadeReference, { model.fadeReference = it }, modifier = Modifier.said(tr(R.string.s_fade_the_photo_for_tracing)))
    }
}

/** What the eyedropper is over. */
@Composable
fun PickCard(pick: Pick, modifier: Modifier, draw: () -> Unit) {
    val rgb = pick.colour
    val r = rgb shr 16 and 255
    val g = rgb shr 8 and 255
    val b = rgb and 255
    val hsv = FloatArray(3).also { AndroidColor.RGBToHSV(r, g, b, it) }
    Surface(modifier, shape = RoundedCornerShape(10.dp), tonalElevation = 6.dp) {
        Row(Modifier.padding(10.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
            Box(Modifier.size(44.dp).background(opaque(rgb), RoundedCornerShape(6.dp)))
            Column {
                Text(tr(R.string.s_value_1_d_group_2_d, pick.value, pick.group + 1))
                Text("#%06X  RGB %d %d %d".format(rgb, r, g, b))
                Text("HSB ${hsv[0].toInt()}° ${(hsv[1] * 100).toInt()}% ${(hsv[2] * 100).toInt()}%")
                TextButton(draw) { Text(tr(R.string.s_draw_with_this_colour)) }
            }
        }
    }
}

@Composable
fun BrushSheet(model: Model, dismiss: () -> Unit) {
    Sheet(tr(R.string.s_brush), dismiss) {
        Bar {
            brushNames.forEachIndexed { i, name -> Chip(name, model.kind == i) { model.useBrush(i) } }
        }
        Bar {
            listOf(tr(R.string.s_solid), tr(R.string.s_dashed), tr(R.string.s_dotted)).forEachIndexed { i, name ->
                Chip(name, model.pattern == i) { model.pattern = i }
            }
            Chip(tr(R.string.s_straight_lines), model.straight) { model.straight = !model.straight }
        }
        Text(tr(R.string.s_smoothing))
        Slider(model.smoothing, { model.smoothing = it }, modifier = Modifier.said(tr(R.string.s_smoothing)), valueRange = 0f..0.9f)
        // Lower reaches full width with a lighter press.
        Text(tr(R.string.s_pressure_firmness))
        Slider(model.curve, { model.curve = it }, modifier = Modifier.said(tr(R.string.s_pressure_firmness)), valueRange = 0.4f..2.5f)
        Text(tr(R.string.s_symmetry))
        Bar {
            Chip(tr(R.string.s_left_and_right), model.mirrorAcross) { model.mirrorAcross = !model.mirrorAcross }
            Chip(tr(R.string.s_top_and_bottom), model.mirrorDown) { model.mirrorDown = !model.mirrorDown }
        }
    }
}

/** The drawing's layers, top one first. */
@Composable
fun LayersSheet(model: Model, canvas: CanvasView?, dismiss: () -> Unit) {
    Sheet(tr(R.string.s_layers), dismiss) {
        model.layers.withIndex().reversed().forEach { (i, layer) ->
            val marks = listOfNotNull(
                tr(R.string.s_locked).takeIf { layer.locked },
                tr(R.string.s_clipped).takeIf { layer.clip },
                tr(R.string.s_hidden).takeIf { !layer.visible },
            ).joinToString(", ")
            Chip(tr(R.string.s_layer_1_d, i + 1) + if (marks.isEmpty()) "" else " · $marks", layer.id == model.activeLayer) {
                canvas?.selectLayer(layer.id)
            }
        }
        Bar {
            listOf(tr(R.string.s_add) to 0, tr(R.string.s_duplicate) to 1, tr(R.string.s_up) to 3, tr(R.string.s_down) to 4, tr(R.string.s_merge_down) to 5, tr(R.string.s_delete) to 2)
                .forEach { (name, action) -> TextButton({ canvas?.layerAction(action) }) { Text(name) } }
        }
        val layer = model.layers.firstOrNull { it.id == model.activeLayer } ?: return@Sheet
        Bar {
            Chip(tr(R.string.s_visible), layer.visible) { canvas?.setLayer(layer.copy(visible = !layer.visible)) }
            Chip(tr(R.string.s_locked_2), layer.locked) { canvas?.setLayer(layer.copy(locked = !layer.locked)) }
            Chip(tr(R.string.s_clip_below), layer.clip) { canvas?.setLayer(layer.copy(clip = !layer.clip)) }
        }
        Bar {
            listOf(tr(R.string.s_normal), tr(R.string.s_multiply), tr(R.string.s_screen), tr(R.string.s_overlay)).forEachIndexed { i, name ->
                Chip(name, layer.blend == i) { canvas?.setLayer(layer.copy(blend = i)) }
            }
        }
        Text(tr(R.string.s_opacity))
        Slider(layer.opacity, { canvas?.setLayer(layer.copy(opacity = it)) }, modifier = Modifier.said(tr(R.string.s_opacity)))
    }
}

/** Any colour, by hue, saturation and brightness. */
@Composable
fun ColourSheet(model: Model, dismiss: () -> Unit) {
    // Kept here, since a gray has no hue of its own to come back to.
    val hsv = remember {
        val c = model.colour
        FloatArray(3).also { AndroidColor.RGBToHSV(c shr 16 and 255, c shr 8 and 255, c and 255, it) }
            .map { mutableFloatStateOf(it) }
    }
    fun apply() {
        val (h, s, v) = hsv.map { it.floatValue }
        model.colour = AndroidColor.HSVToColor(floatArrayOf(h, s, v)) and 0xffffff
        model.erase = false
    }
    Sheet(tr(R.string.s_colour), dismiss) {
        Box(Modifier.fillMaxWidth().height(44.dp).background(opaque(model.colour), RoundedCornerShape(8.dp)))
        listOf(tr(R.string.s_hue) to 360f, tr(R.string.s_saturation) to 1f, tr(R.string.s_brightness) to 1f).forEachIndexed { i, (name, top) ->
            Text(name)
            Slider(modifier = Modifier.said(name), value = hsv[i].floatValue, onValueChange = {
                hsv[i].floatValue = it
                apply()
            }, valueRange = 0f..top)
        }
    }
}
