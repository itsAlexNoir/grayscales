package dev.grayscales.app

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Gallery(model: Model, dismiss: () -> Unit) {
    var ids by remember { mutableStateOf(model.library.recent()) }
    var deleting by remember { mutableStateOf<String?>(null) }
    /** The collection being shown; null shows everything. */
    var shown by remember { mutableStateOf<String?>(null) }
    fun projectOf(id: String) = if (id == model.study) model.project else model.library.project(id)
    val collections = remember(ids, model.project.collection) {
        ids.map { projectOf(it).collection.trim() }.filter { it.isNotEmpty() }.distinct().sorted()
    }
    val listed = remember(ids, shown, model.project.collection) {
        ids.filter { shown == null || projectOf(it).collection.trim() == shown }
    }
    val context = LocalContext.current
    val pick = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) {
            restoreBackup(context, model, it)
            ids = model.library.recent()
        }
    }

    ModalBottomSheet(dismiss) {
        Text(
            tr(R.string.s_recent_studies),
            Modifier.padding(horizontal = 20.dp),
            style = MaterialTheme.typography.titleLarge,
        )
        Row(Modifier.padding(horizontal = 8.dp)) {
            TextButton({ shareBackup(context, model) }) { Text(tr(R.string.s_back_up_all)) }
            // Backups have no registered type, so any file may be chosen.
            TextButton({ pick.launch(arrayOf("*/*")) }) { Text(tr(R.string.s_restore)) }
        }
        if (collections.isNotEmpty()) {
            Bar {
                Chip(tr(R.string.s_all), shown == null) { shown = null }
                collections.forEach { name -> Chip(name, shown == name) { shown = name } }
            }
        }
        LazyVerticalGrid(
            GridCells.Adaptive(150.dp),
            contentPadding = PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(listed, key = { it }) { id ->
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    // Reading a study takes long enough to keep it off the main thread.
                    val picture by produceState<androidx.compose.ui.graphics.ImageBitmap?>(null, id) {
                        value = withContext(Dispatchers.Default) {
                            model.library.thumbnail(id)?.asImageBitmap()
                        }
                    }
                    val current = id == model.study
                    Box(
                        Modifier.fillMaxWidth()
                            .aspectRatio(4f / 3f)
                            .background(MaterialTheme.colorScheme.surfaceVariant)
                            .border(
                                if (current) 3.dp else 0.dp,
                                if (current) MaterialTheme.colorScheme.primary
                                else MaterialTheme.colorScheme.surfaceVariant,
                            )
                            .clickable {
                                model.open(id)
                                dismiss()
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        picture?.let { Image(it, contentDescription = tr(R.string.s_study)) }
                    }
                    val project = if (current) model.project else remember(id) { model.library.project(id) }
                    if (project.title.isNotBlank()) Text(project.title, maxLines = 1)
                    if (project.status != 0) {
                        Text(statuses[project.status], style = MaterialTheme.typography.labelSmall)
                    }
                    TextButton({ deleting = id }) { Text(tr(R.string.s_delete)) }
                }
            }
        }
    }

    deleting?.let { id ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text(tr(R.string.s_delete_this_study_and_its_drawing)) },
            confirmButton = {
                TextButton({
                    model.delete(id)
                    ids = model.library.recent()
                    deleting = null
                }) { Text(tr(R.string.s_delete)) }
            },
            dismissButton = { TextButton({ deleting = null }) { Text(tr(R.string.s_cancel)) } },
        )
    }
}
