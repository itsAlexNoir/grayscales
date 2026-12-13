package dev.grayscales.app

import android.graphics.Bitmap
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.dp
import java.io.File
import java.nio.ByteBuffer
import kotlin.math.roundToInt
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject

/** One marker, pencil or paint. Markers may have a colour, "rrggbb", for each coat. */
data class Swatch(val name: String, val colours: List<String>)

/** A set of the artist's own materials; a file of its own, the same on iPad and Mac. */
data class MaterialSet(
    /** The file's name, not written in it. */
    val id: String,
    val name: String,
    /** 0 markers, 1 pencils or charcoal, 2 opaque paint, 3 watercolour. */
    val kind: Int,
    val swatches: List<Swatch> = emptyList(),
) {
    val isPaint get() = kind >= 2

    /** The colours as the engine takes them, with the swatch of each. */
    fun candidates(coats: Boolean = true): Pair<ByteArray, IntArray> {
        val colours = ArrayList<Byte>()
        val owners = ArrayList<Int>()
        swatches.forEachIndexed { i, swatch ->
            swatch.colours.take(if (coats && kind == 0) 3 else 1).forEach { hex ->
                val n = hex.toIntOrNull(16) ?: 0
                listOf(n shr 16, n shr 8, n).forEach { colours.add(it.toByte()) }
                owners.add(i)
            }
        }
        return colours.toByteArray() to owners.toIntArray()
    }
}

val setKinds get() = listOf(
    tr(R.string.s_markers), tr(R.string.s_pencils_and_charcoal),
    tr(R.string.s_opaque_paint), tr(R.string.s_watercolour),
)

/** The sets, beside the studies so that backups carry them. */
private fun Library.setsFolder() = File(studies, "0")

fun Library.sets(): List<MaterialSet> =
    setsFolder().listFiles().orEmpty().filter { it.extension == "set" }.sortedBy { it.name }
        .mapNotNull { file ->
            runCatching {
                val json = JSONObject(file.readText())
                val swatches = json.getJSONArray("swatches").objects().map { swatch ->
                    val colours = swatch.getJSONArray("colours")
                    Swatch(swatch.getString("name"), List(colours.length()) { colours.getString(it) })
                }
                MaterialSet(file.nameWithoutExtension, json.getString("name"), json.getInt("kind"), swatches)
            }.getOrNull()
        }

fun Library.saveSet(set: MaterialSet) {
    val swatches = JSONArray()
    set.swatches.forEach {
        swatches.put(JSONObject().put("name", it.name).put("colours", JSONArray(it.colours)))
    }
    val json = JSONObject().put("name", set.name).put("kind", set.kind).put("swatches", swatches)
    setsFolder().mkdirs()
    val part = setsFolder().resolve("${set.id}.set.part")
    part.writeText(json.toString())
    part.renameTo(setsFolder().resolve("${set.id}.set"))
}

fun Library.deleteSet(id: String) {
    setsFolder().resolve("$id.set").delete()
}

private fun JSONArray.objects() = List(length()) { getJSONObject(it) }

private fun colour(hex: String) = Color(0xff000000.toInt() or (hex.toIntOrNull(16) ?: 0))

private fun hex(argb: Int) = "%06x".format(argb and 0xffffff)

@Composable
private fun Swatched(hex: String) {
    Box(Modifier.size(28.dp).background(colour(hex)).border(1.dp, MaterialTheme.colorScheme.outline))
}

/** A picture that reports where it was tapped, as shares of its size. */
@Composable
private fun TappedImage(image: Bitmap, marks: List<Offset>, modifier: Modifier, tap: (Offset) -> Unit) {
    // The detector outlives a recomposition, so it must call the newest handler.
    val latest by rememberUpdatedState(tap)
    // As wide as the space, and as tall as that makes it, so a tap is simple to place.
    Box(modifier.aspectRatio(image.width.toFloat() / image.height)) {
        Image(image.asImageBitmap(), null, Modifier.fillMaxSize(), contentScale = ContentScale.FillBounds)
        Canvas(
            Modifier.fillMaxSize().pointerInput(image) {
                detectTapGestures { latest(Offset(it.x / size.width, it.y / size.height)) }
            }
        ) {
            marks.forEach {
                drawCircle(Color.Yellow, 9.dp.toPx(), Offset(it.x * size.width, it.y * size.height), style = Stroke(3.dp.toPx()))
            }
        }
    }
}

/** The artist's sets, and the picture seen through each. */
@Composable
fun MaterialsScreen(model: Model, close: () -> Unit) {
    var sets by remember { mutableStateOf(model.library.sets()) }
    var open by rememberSaveable { mutableStateOf<String?>(null) }
    /** 0 the set, 1 adding swatches, 2 the picture. */
    var page by rememberSaveable { mutableStateOf(0) }
    var deleting by remember { mutableStateOf(false) }
    val set = sets.firstOrNull { it.id == open }

    fun save(next: MaterialSet) {
        model.library.saveSet(next)
        sets = model.library.sets()
    }
    fun back() {
        when {
            set == null -> close()
            page != 0 -> page = 0
            else -> open = null
        }
    }
    BackHandler { back() }

    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ back() }) { Text(tr(if (set == null) R.string.s_done else R.string.s_back)) }
            Text(set?.name ?: tr(R.string.s_my_materials), style = MaterialTheme.typography.titleLarge)
        }
        val inner = Modifier.weight(1f).fillMaxWidth()
        when {
            set == null -> Column(
                inner.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (sets.isEmpty()) Text(tr(R.string.s_paint_a_swatch_of_each))
                sets.forEach { one ->
                    Column(Modifier.fillMaxWidth().clickable { open = one.id; page = 0 }.padding(8.dp)) {
                        Text(one.name, style = MaterialTheme.typography.titleMedium)
                        Row(horizontalArrangement = Arrangement.spacedBy(3.dp)) {
                            one.swatches.take(16).forEach {
                                Box(Modifier.size(12.dp).background(colour(it.colours.firstOrNull() ?: "")))
                            }
                        }
                    }
                }
                Choices(tr(R.string.s_new_set), setKinds.mapIndexed { kind, name ->
                    name to {
                        val made = MaterialSet(model.library.newId(), name, kind)
                        save(made)
                        open = made.id
                        page = 0
                    }
                })
            }
            page == 1 -> Picking(model, set, ::save, inner)
            page == 2 -> Picture(model, set, inner)
            else -> Column(
                inner.verticalScroll(rememberScrollState()),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                // Typed into its own state, so the cursor stays put while saving.
                var name by remember(set.id) { mutableStateOf(set.name) }
                OutlinedTextField(
                    name, { name = it; save(set.copy(name = it)) },
                    Modifier.fillMaxWidth(), label = { Text(tr(R.string.s_name)) },
                )
                Choices(setKinds[set.kind], setKinds.mapIndexed { kind, it -> it to { save(set.copy(kind = kind)) } })
                Button({ page = 2 }, enabled = set.swatches.isNotEmpty()) { Text(tr(R.string.s_see_this_picture)) }
                Text(tr(R.string.s_swatches), style = MaterialTheme.typography.titleMedium)
                set.swatches.forEachIndexed { i, swatch ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        swatch.colours.forEach { Swatched(it) }
                        var title by remember(set.id, set.swatches.size, i) { mutableStateOf(swatch.name) }
                        OutlinedTextField(
                            title,
                            { typed ->
                                title = typed
                                save(set.copy(swatches = set.swatches.toMutableList().also { it[i] = swatch.copy(name = typed) }))
                            },
                            Modifier.weight(1f), singleLine = true,
                        )
                        TextButton({ save(set.copy(swatches = set.swatches.filterIndexed { j, _ -> j != i })) }) {
                            Text(tr(R.string.s_remove))
                        }
                    }
                }
                TextButton({ page = 1 }) { Text(tr(R.string.s_add_from_a_photo)) }
                TextButton({ deleting = true }) { Text(tr(R.string.s_delete_set), color = MaterialTheme.colorScheme.error) }
            }
        }
    }
    if (deleting && set != null) {
        AlertDialog(
            { deleting = false },
            title = { Text(tr(R.string.s_delete_set)) },
            text = { Text(set.name) },
            confirmButton = {
                TextButton({
                    model.library.deleteSet(set.id)
                    sets = model.library.sets()
                    open = null
                    deleting = false
                }) { Text(tr(R.string.s_delete_set)) }
            },
            dismissButton = { TextButton({ deleting = false }) { Text(tr(R.string.s_cancel)) } },
        )
    }
}

/** Ways to fetch a photo of a swatch card or a sheet. */
@Composable
fun PhotoButtons(model: Model, use: (ByteArray, Int, Int) -> Unit) {
    val context = androidx.compose.ui.platform.LocalContext.current
    val scope = rememberCoroutineScope()
    val sources = rememberSources { uri: Uri ->
        scope.launch {
            val read = withContext(Dispatchers.Default) { model.decode(uri) }
            if (read == null) {
                Toast.makeText(context, tr(R.string.s_the_photo_could_not_be_read), Toast.LENGTH_LONG).show()
            } else {
                use(read.first, read.second, read.third)
            }
        }
    }
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Button(sources[2].second) { Text(sources[2].first) }
        TextButton(sources[0].second) { Text(sources[0].first) }
        TextButton(sources[1].second) { Text(sources[1].first) }
    }
}

private class Card(val rgba: ByteArray, val width: Int, val height: Int) {
    val picture: Bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888).also {
        it.copyPixelsFromBuffer(ByteBuffer.wrap(rgba))
    }
}

/** Tap the white paper, then each swatch of a photographed card. */
@Composable
private fun Picking(model: Model, set: MaterialSet, save: (MaterialSet) -> Unit, modifier: Modifier) {
    var card by remember { mutableStateOf<Card?>(null) }
    var white by remember { mutableStateOf<Offset?>(null) }
    var skipped by remember { mutableStateOf(false) }
    var coat by remember { mutableStateOf(false) }
    var marks by remember { mutableStateOf(listOf<Offset>()) }

    Column(
        modifier.verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        val photo = card
        if (photo == null) {
            Text(tr(R.string.s_photograph_your_swatch_card))
            PhotoButtons(model) { rgba, width, height -> card = Card(rgba, width, height) }
            return@Column
        }
        if (white == null && !skipped) {
            Text(tr(R.string.s_first_tap_the_white))
            TextButton({ skipped = true }) { Text(tr(R.string.s_no_white_paper)) }
        } else {
            Text(tr(R.string.s_tap_the_middle))
            if (set.kind == 0 && set.swatches.isNotEmpty()) {
                Bar {
                    Chip(tr(R.string.s_a_new_marker), !coat) { coat = false }
                    Chip(tr(R.string.s_one_more_coat), coat) { coat = true }
                }
            }
        }
        TappedImage(photo.picture, marks, Modifier.fillMaxWidth()) { at ->
            val x = at.x * photo.width
            val y = at.y * photo.height
            marks = marks + at
            if (white == null && !skipped) {
                white = Offset(x, y)
                return@TappedImage
            }
            val found = hex(
                Engine.swatchColour(
                    photo.rgba, photo.width, photo.height, x, y, white?.x ?: -1f, white?.y ?: -1f,
                )
            )
            val last = set.swatches.lastOrNull()
            if (coat && set.kind == 0 && last != null) {
                if (last.colours.size < 3) {
                    save(set.copy(swatches = set.swatches.dropLast(1) + last.copy(colours = last.colours + found)))
                }
            } else {
                val name = tr(R.string.s_swatch_1_d, set.swatches.size + 1)
                save(set.copy(swatches = set.swatches + Swatch(name, listOf(found))))
            }
        }
        Bar {
            set.swatches.forEach { swatch ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    swatch.colours.forEach { Swatched(it) }
                    Text(swatch.name, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

/** The reference seen through a set, and what the engine says about it. */
private class Seen(data: IntArray) {
    val width = data[0]
    val height = data[1]
    private val length = data[2]
    val report = JSONObject(String(ByteArray(length) { data[3 + it].toByte() }))
    val referencePixels = data.copyOfRange(3 + length, 3 + length + width * height)
    val redrawnPixels = data.copyOfRange(3 + length + width * height, data.size)
    val reference: Bitmap = Bitmap.createBitmap(referencePixels, width, height, Bitmap.Config.ARGB_8888)
    val redrawn: Bitmap = Bitmap.createBitmap(redrawnPixels, width, height, Bitmap.Config.ARGB_8888)
}

/** The reference redrawn with a set: what to use, and what is out of reach. */
@Composable
private fun Picture(model: Model, set: MaterialSet, modifier: Modifier) {
    var limit by rememberSaveable { mutableStateOf(0) }
    var bare by rememberSaveable { mutableStateOf(set.kind != 2) }
    var showingReference by rememberSaveable { mutableStateOf(false) }
    val paper = model.project.paper.let { if (it == 0) 100 else it }
    val seen = remember(set, limit, bare, paper, model.groups, model.sigma, model.edges) {
        // The canvas is covered, so nothing else hands the engine new settings.
        Engine.settings(model.engine, model.settings())
        val (colours, owners) = set.candidates()
        Engine.materials(model.engine, colours, owners, set.kind, if (bare) paper else -1, limit)?.let { Seen(it) }
    }
    // The colour tapped and what the set has there.
    var tapped by remember(seen) { mutableStateOf<Pair<Int, Int>?>(null) }

    fun swatchName(swatch: Int) = when {
        swatch < 0 -> tr(if (set.kind == 3) R.string.s_water else R.string.s_bare_paper)
        else -> set.swatches.getOrNull(swatch)?.name ?: ""
    }
    // The swatch's name, with the number of coats when it is more than one.
    fun name(used: JSONObject): String {
        val swatch = used.getInt("swatch")
        if (swatch < 0) return tr(R.string.s_bare_paper)
        val owners = set.candidates().second
        val coats = owners.take(used.getInt("candidate").coerceAtLeast(0)).count { it == swatch } + 1
        return if (coats > 1) tr(R.string.s_1_s_2_d_coats, swatchName(swatch), coats) else swatchName(swatch)
    }
    fun percent(share: Double) = "${(share * 100).roundToInt()}%"

    Column(
        modifier.verticalScroll(rememberScrollState()),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(tr(R.string.s_use_at_most))
        Bar {
            listOf(0, 3, 6, 12).forEach { n ->
                Chip(if (n == 0) tr(R.string.s_all) else "$n", limit == n) { limit = n }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(tr(R.string.s_paper_may_stay_bare), Modifier.weight(1f))
            Switch(bare, { bare = it })
        }
        if (seen == null) {
            Text(tr(R.string.s_nothing_to_show_yet))
            return@Column
        }
        Bar {
            Chip(tr(R.string.s_with_this_set), !showingReference) { showingReference = false }
            Chip(tr(R.string.s_reference), showingReference) { showingReference = true }
        }
        TappedImage(if (showingReference) seen.reference else seen.redrawn, emptyList(), Modifier.fillMaxWidth()) { at ->
            val x = (at.x * seen.width).toInt().coerceIn(0, seen.width - 1)
            val y = (at.y * seen.height).toInt().coerceIn(0, seen.height - 1)
            tapped = seen.referencePixels[y * seen.width + x] to seen.redrawnPixels[y * seen.width + x]
        }
        val used = seen.report.getJSONArray("used").objects()
        val at = tapped
        if (at == null) {
            Text(
                tr(if (set.isPaint) R.string.s_tap_for_a_mix else R.string.s_tap_for_which),
                style = MaterialTheme.typography.bodySmall,
            )
        } else {
            val mix = if (!set.isPaint) null else {
                val (colours, owners) = set.candidates(coats = false)
                Engine.mix(colours, owners, if (set.kind == 3) paper else -1, at.first)?.let { JSONObject(it) }
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Swatched(hex(at.first))
                Text("→")
                if (mix != null) {
                    val parts = mix.getJSONArray("parts")
                    Swatched(mix.getString("colour"))
                    Text(
                        List(parts.length()) { parts.getJSONArray(it) }
                            .joinToString(" + ") { "${it.getInt(1)} × ${swatchName(it.getInt(0))}" },
                    )
                } else {
                    Swatched(hex(at.second))
                    Text(used.firstOrNull { it.getString("colour") == hex(at.second) }?.let { name(it) } ?: "")
                }
            }
            if (mix != null) {
                if (!mix.getBoolean("close")) {
                    Text(tr(R.string.s_cannot_mix_closely), style = MaterialTheme.typography.titleSmall)
                }
                listOf(
                    "cooler" to R.string.s_too_warm_1_s,
                    "darker" to R.string.s_mix_too_light_1_s,
                    "duller" to R.string.s_too_strong_1_s,
                ).forEach { (key, text) ->
                    if (!mix.isNull(key)) {
                        Text(tr(text, swatchName(mix.getInt(key))), style = MaterialTheme.typography.bodySmall)
                    }
                }
                Text(tr(R.string.s_a_first_guess), style = MaterialTheme.typography.bodySmall)
            }
        }
        val scale = seen.report.getJSONArray("scale").objects()
        if (scale.isNotEmpty()) {
            Text(tr(R.string.s_scale_one_for_each), style = MaterialTheme.typography.titleMedium)
            scale.forEachIndexed { i, grade ->
                val tone = grade.getInt("tone")
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Swatched("%02x%02x%02x".format(tone, tone, tone))
                    Text(tr(R.string.s_value_1_d, i + 1), Modifier.weight(1f))
                    Text(swatchName(grade.getInt("swatch")))
                }
            }
        }
        Text(tr(R.string.s_which_to_use), style = MaterialTheme.typography.titleMedium)
        used.forEach { one ->
            val bits = one.getInt("values")
            val values = (0..30).filter { bits and (1 shl it) != 0 }.joinToString(", ") { "${it + 1}" }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Swatched(one.getString("colour"))
                Column(Modifier.weight(1f)) {
                    Text(name(one))
                    Text(tr(R.string.s_values_1_s, values), style = MaterialTheme.typography.bodySmall)
                }
                Text(percent(one.getDouble("share")))
            }
        }
        Text(tr(R.string.s_out_of_reach), style = MaterialTheme.typography.titleMedium)
        val gaps = seen.report.getJSONArray("gaps").objects()
        if (gaps.isEmpty()) Text(tr(R.string.s_nothing_out_of_reach))
        gaps.forEach { gap ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Swatched(gap.getString("colour"))
                Text(
                    tr(
                        listOf(
                            R.string.s_needs_darker, R.string.s_needs_lighter,
                            R.string.s_needs_stronger, R.string.s_needs_hue, R.string.s_needs_paler,
                        )[gap.getInt("why").coerceIn(0, 4)]
                    ),
                    Modifier.weight(1f),
                )
                Text(percent(gap.getDouble("share")))
            }
        }
        Spacer(Modifier.size(8.dp))
    }
}
