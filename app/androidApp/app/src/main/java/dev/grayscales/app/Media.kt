package dev.grayscales.app

import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.RectF
import android.graphics.pdf.PdfDocument
import android.net.Uri
import android.widget.Toast
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.FileProvider
import java.io.File

/** Where a new study's picture can come from. */
@Composable
fun rememberSources(model: Model): List<Pair<String, () -> Unit>> {
    val context = LocalContext.current
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) {
        if (it != null) model.load(it)
    }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) model.load(it)
    }
    // Kept across the activity being recreated while the camera is open.
    var taken by rememberSaveable { mutableStateOf<String?>(null) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { done ->
        if (done) taken?.let { model.load(Uri.parse(it)) }
    }
    return listOf(
        "Photos" to {
            photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        },
        "Files" to { files.launch(arrayOf("image/*")) },
        "Camera" to {
            val uri = shareable(context, "camera.jpg").second
            taken = uri.toString()
            try {
                camera.launch(uri)
            } catch (_: ActivityNotFoundException) {
                Toast.makeText(context, "No camera app", Toast.LENGTH_SHORT).show()
            }
        },
    )
}

/** A file in the cache that another app can be given access to. */
private fun shareable(context: Context, name: String): Pair<File, Uri> {
    val folder = context.cacheDir.resolve("shared").apply { mkdirs() }
    val file = folder.resolve(name)
    return file to FileProvider.getUriForFile(context, "${context.packageName}.files", file)
}

private fun send(context: Context, uri: Uri, type: String) {
    val intent = Intent(Intent.ACTION_SEND)
        .setType(type)
        .putExtra(Intent.EXTRA_STREAM, uri)
        .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    intent.clipData = ClipData.newRawUri(null, uri)
    context.startActivity(Intent.createChooser(intent, null))
}

private fun picture(model: Model): Bitmap? {
    val data = Engine.export(model.engine) ?: return null
    return Bitmap.createBitmap(data, 2, data[0], data[0], data[1], Bitmap.Config.ARGB_8888)
}

fun shareImage(context: Context, model: Model) {
    val image = picture(model) ?: return
    val (file, uri) = shareable(context, "study.png")
    file.outputStream().use { image.compress(Bitmap.CompressFormat.PNG, 100, it) }
    send(context, uri, "image/png")
}

/** Paper sizes in points, 1/72 inch. */
enum class Paper(val label: String, val width: Int, val height: Int) {
    A4("A4", 595, 842),
    A3("A3", 842, 1191),
    LETTER("Letter", 612, 792),
}

/**
 * One page with the picture as large as the margins allow, and the printed
 * size of a grid cell written under it.
 */
fun sharePdf(context: Context, model: Model, paper: Paper) {
    val image = picture(model) ?: return
    val landscape = image.width > image.height
    val pageWidth = if (landscape) paper.height else paper.width
    val pageHeight = if (landscape) paper.width else paper.height
    val margin = 28f
    val footer = 18f
    val k = minOf(
        (pageWidth - 2 * margin) / image.width,
        (pageHeight - 2 * margin - footer) / image.height,
    )
    val left = (pageWidth - image.width * k) / 2
    val top = (pageHeight - footer - image.height * k) / 2
    var note = "${paper.label}, print at 100%"
    Engine.cellSize(model.engine)?.let {
        fun cm(pixels: Float) = pixels * k / 72 * 2.54f
        note += " · grid cell %.1f × %.1f cm".format(cm(it[0]), cm(it[1]))
    }
    val document = PdfDocument()
    val page = document.startPage(PdfDocument.PageInfo.Builder(pageWidth, pageHeight, 1).create())
    page.canvas.drawBitmap(
        image, null, RectF(left, top, left + image.width * k, top + image.height * k),
        Paint(Paint.FILTER_BITMAP_FLAG),
    )
    page.canvas.drawText(note, margin, pageHeight - margin, Paint().apply { textSize = 9f })
    document.finishPage(page)
    val (file, uri) = shareable(context, "study-${paper.label}.pdf")
    file.outputStream().use { document.writeTo(it) }
    document.close()
    send(context, uri, "application/pdf")
}
