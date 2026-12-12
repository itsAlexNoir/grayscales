package dev.grayscales.app

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Gallery(model: Model, dismiss: () -> Unit) {
    var ids by remember { mutableStateOf(model.library.recent()) }
    var deleting by remember { mutableStateOf<String?>(null) }

    ModalBottomSheet(dismiss) {
        Text(
            "Recent studies",
            Modifier.padding(horizontal = 20.dp),
            style = MaterialTheme.typography.titleLarge,
        )
        LazyVerticalGrid(
            GridCells.Adaptive(150.dp),
            contentPadding = PaddingValues(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(ids, key = { it }) { id ->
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
                        picture?.let { Image(it, contentDescription = "Study") }
                    }
                    TextButton({ deleting = id }) { Text("Delete") }
                }
            }
        }
    }

    deleting?.let { id ->
        AlertDialog(
            onDismissRequest = { deleting = null },
            title = { Text("Delete this study and its drawing?") },
            confirmButton = {
                TextButton({
                    model.delete(id)
                    ids = model.library.recent()
                    deleting = null
                }) { Text("Delete") }
            },
            dismissButton = { TextButton({ deleting = null }) { Text("Cancel") } },
        )
    }
}
