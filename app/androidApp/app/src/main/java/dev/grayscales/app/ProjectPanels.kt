package dev.grayscales.app

import android.graphics.BitmapFactory
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import java.io.File
import java.text.DateFormat
import java.util.Date
import kotlin.math.roundToInt

/** Moving, resizing and turning what has been selected. */
@Composable
fun SelectionPanel(model: Model, canvas: CanvasView?, modifier: Modifier) {
    Surface(modifier, shape = MaterialTheme.shapes.large, tonalElevation = 4.dp) {
        if (model.selection != 2) {
            Text(tr(R.string.s_draw_round_what_you_want_to_move), Modifier.padding(14.dp))
            return@Surface
        }
        Column(Modifier.width(320.dp).padding(horizontal = 16.dp, vertical = 8.dp)) {
            Text(tr(R.string.s_drag_to_move_size_1_d, (model.selectionScale * 100).roundToInt()))
            Slider(
                model.selectionScale,
                {
                    model.selectionScale = it
                    canvas?.transformSelection()
                },
                valueRange = 0.1f..3f,
            )
            Text(tr(R.string.s_turn_1_d, model.selectionTurn.roundToInt()))
            Slider(
                model.selectionTurn,
                {
                    model.selectionTurn = it
                    canvas?.transformSelection()
                },
                valueRange = -180f..180f,
            )
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                TextButton({ canvas?.finishSelection(1) }) { Text(tr(R.string.s_delete)) }
                TextButton({ canvas?.finishSelection(2) }) { Text(tr(R.string.s_cancel)) }
                TextButton({ canvas?.finishSelection(0) }) { Text(tr(R.string.s_done)) }
            }
        }
    }
}

fun hours(millis: Long): String {
    val minutes = millis / 60_000
    return "${minutes / 60} h ${minutes % 60} min"
}

/** Title, notes, state, time spent and photos of the work in progress. */
@Composable
fun ProjectSheet(
    model: Model,
    id: String,
    project: Project,
    edit: (Project) -> Unit,
    dismiss: () -> Unit,
) {
    val context = LocalContext.current
    var photos by remember { mutableStateOf(model.library.timeline(id)) }
    val add = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
        if (uri != null) {
            addToTimeline(context.contentResolver::openInputStream, model.library.folder(id), uri)
            photos = model.library.timeline(id)
        }
    }
    Sheet(tr(R.string.s_project), dismiss) {
        OutlinedTextField(
            project.title, { edit(project.copy(title = it)) },
            Modifier.fillMaxWidth(), label = { Text(tr(R.string.s_title)) }, singleLine = true,
        )
        OutlinedTextField(
            project.collection, { edit(project.copy(collection = it)) },
            Modifier.fillMaxWidth(), label = { Text(tr(R.string.s_collection)) }, singleLine = true,
        )
        OutlinedTextField(
            project.description, { edit(project.copy(description = it)) },
            Modifier.fillMaxWidth(), label = { Text(tr(R.string.s_description)) }, minLines = 2,
        )
        Text(tr(R.string.s_medium))
        Bar {
            media.forEachIndexed { i, medium ->
                Chip(medium.name, project.medium == i) { edit(project.choose(i)) }
            }
        }
        Bar {
            statuses.forEachIndexed { i, name ->
                Chip(name, project.status == i) { edit(project.copy(status = i)) }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(tr(R.string.s_time_worked_1_s, hours(project.millis)))
            TextButton(
                { edit(project.copy(millis = (project.millis - 1_800_000).coerceAtLeast(0))) }
            ) { Text("−30 min") }
            TextButton({ edit(project.copy(millis = project.millis + 1_800_000)) }) {
                Text("+30 min")
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(tr(R.string.s_progress_photos))
            TextButton({
                add.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
            }) { Text(tr(R.string.s_add)) }
        }
        Row(Modifier.horizontalScroll(rememberScrollState()), Arrangement.spacedBy(10.dp)) {
            photos.forEach { file ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    val picture = remember(file) { small(file) }
                    picture?.let { Image(it, tr(R.string.s_progress_photo), Modifier.height(120.dp)) }
                    Text(
                        file.nameWithoutExtension.toLongOrNull()
                            ?.let { DateFormat.getDateInstance().format(Date(it)) } ?: "",
                        style = MaterialTheme.typography.labelSmall,
                    )
                    TextButton({
                        file.delete()
                        photos = model.library.timeline(id)
                    }) { Text(tr(R.string.s_remove)) }
                }
            }
        }
    }
}

private fun small(file: File) = runCatching {
    val options = BitmapFactory.Options().apply { inSampleSize = 4 }
    BitmapFactory.decodeFile(file.path, options)?.asImageBitmap()
}.getOrNull()

/** Keeps a copy of the chosen photo, named by the time it was added. */
private fun addToTimeline(
    open: (Uri) -> java.io.InputStream?,
    project: File,
    uri: Uri,
) {
    val folder = project.resolve("timeline").apply { mkdirs() }
    runCatching {
        open(uri)?.use { input ->
            folder.resolve("${System.currentTimeMillis()}.jpg").outputStream().use { input.copyTo(it) }
        }
    }
}
