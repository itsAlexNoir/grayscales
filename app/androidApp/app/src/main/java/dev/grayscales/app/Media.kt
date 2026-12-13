package dev.grayscales.app

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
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
import java.io.IOException

/** Where a new study's picture can come from. */
@Composable
fun rememberSources(use: (Uri) -> Unit): List<Pair<String, () -> Unit>> {
    val context = LocalContext.current
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) {
        if (it != null) use(it)
    }
    val files = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) {
        if (it != null) use(it)
    }
    // Kept across the activity being recreated while the camera is open.
    var taken by rememberSaveable { mutableStateOf<String?>(null) }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.TakePicture()) { done ->
        if (done) taken?.let { use(Uri.parse(it)) }
    }
    val take = {
        val uri = shareable(context, "camera.jpg").second
        taken = uri.toString()
        try {
            camera.launch(uri)
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(context, tr(R.string.s_no_camera_app), Toast.LENGTH_SHORT).show()
        }
    }
    val permission = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission()
    ) { if (it) take() }
    return listOf(
        tr(R.string.s_photos) to {
            photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly))
        },
        tr(R.string.s_files) to { files.launch(arrayOf("image/*")) },
        tr(R.string.s_camera) to {
            val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED
            if (granted) take() else permission.launch(Manifest.permission.CAMERA)
        },
    )
}

/** Writes a PDF and offers it to other apps, the print service among them. */
fun sharePdfDocument(context: Context, document: PdfDocument, name: String) {
    val (file, uri) = shareable(context, name)
    file.outputStream().use { document.writeTo(it) }
    document.close()
    send(context, uri, "application/pdf")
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

fun picture(model: Model): Bitmap? {
    val data = Engine.export(model.engine) ?: return null
    return Bitmap.createBitmap(data, 2, data[0], data[0], data[1], Bitmap.Config.ARGB_8888)
}

fun shareImage(context: Context, model: Model, jpeg: Boolean = false) {
    val image = picture(model) ?: return
    val (file, uri) = shareable(context, if (jpeg) "study.jpg" else "study.png")
    val format = if (jpeg) Bitmap.CompressFormat.JPEG else Bitmap.CompressFormat.PNG
    file.outputStream().use { image.compress(format, 92, it) }
    send(context, uri, if (jpeg) "image/jpeg" else "image/png")
}

fun sharePicture(context: Context, picture: Bitmap, name: String) {
    val (file, uri) = shareable(context, name)
    file.outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
    send(context, uri, "image/png")
}

/** The reference and each layer, for Photoshop, Krita, Procreate and the like. */
fun sharePsd(context: Context, model: Model) {
    val (file, uri) = shareable(context, "study.psd")
    if (Engine.exportPsd(model.engine, file.path)) send(context, uri, "image/vnd.adobe.photoshop")
}

/** Every study in one file, to save or send wherever the user chooses. */
fun shareBackup(context: Context, model: Model) {
    val (file, uri) = shareable(context, "grayscales-backup.gsb")
    if (Engine.backup(model.engine, model.library.studies, file.path) < 0) {
        Toast.makeText(context, tr(R.string.s_the_backup_could_not_be_written), Toast.LENGTH_LONG).show()
        return
    }
    send(context, uri, "application/octet-stream")
}

/** Adds the studies of a backup that are not here yet. */
fun restoreBackup(context: Context, model: Model, from: Uri) {
    val copy = context.cacheDir.resolve("restore.gsb")
    val count = try {
        context.contentResolver.openInputStream(from)?.use { input ->
            copy.outputStream().use { input.copyTo(it) }
        }
        Engine.restore(copy.path, model.library.studies)
    } catch (_: IOException) {
        -1
    }
    copy.delete()
    val text = when (count) {
        -1 -> tr(R.string.s_that_file_is_not_a_whole_backup)
        0 -> tr(R.string.s_everything_in_it_is_here_already)
        else -> tr(R.string.s_projects_restored_1_d, count)
    }
    Toast.makeText(context, text, Toast.LENGTH_LONG).show()
}

/** The photo, a notan, three and six values on one page. */
fun shareSheet(context: Context, model: Model) {
    val data = Engine.studySheet(model.engine) ?: return
    val page = Bitmap.createBitmap(data, 2, data[0], data[0], data[1], Bitmap.Config.ARGB_8888)
    val (file, uri) = shareable(context, "study-sheet.png")
    file.outputStream().use { page.compress(Bitmap.CompressFormat.PNG, 100, it) }
    send(context, uri, "image/png")
}

/**
 * Four patterned squares to cut out and put at the corners of the paper. They
 * give AR something to hold on to, since blank paper tracks badly.
 */
fun shareMarkers(context: Context) {
    val document = PdfDocument()
    val page = document.startPage(PdfDocument.PageInfo.Builder(595, 842, 1).create())
    val ink = Paint()
    val side = 180f
    listOf(60f to 80f, 355f to 80f, 60f to 340f, 355f to 340f).forEachIndexed { n, (left, top) ->
        val random = java.util.Random(n + 1L)
        for (y in 0 until 12) for (x in 0 until 12) {
            val edge = x == 0 || y == 0 || x == 11 || y == 11
            if (edge || random.nextBoolean()) {
                val cell = side / 12
                page.canvas.drawRect(
                    left + x * cell, top + y * cell, left + (x + 1) * cell, top + (y + 1) * cell, ink,
                )
            }
        }
    }
    page.canvas.drawText(
        tr(R.string.s_cut_out_and_put_one_outside_each_corner), 60f, 580f, ink,
    )
    document.finishPage(page)
    val (file, uri) = shareable(context, "corner-markers.pdf")
    file.outputStream().use { document.writeTo(it) }
    document.close()
    send(context, uri, "application/pdf")
}

/** Paper sizes in points, 1/72 inch. */
enum class Paper(val label: String, val width: Int, val height: Int) {
    A4("A4", 595, 842),
    A3("A3", 842, 1191),
    LETTER("Letter", 612, 792);

    val shown get() = if (this == LETTER) tr(R.string.s_letter) else label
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
    var note = tr(R.string.s_1_s_print_at_100, paper.shown)
    Engine.cellSize(model.engine)?.let {
        fun cm(pixels: Float) = pixels * k / 72 * 2.54f
        note += tr(R.string.s_grid_cell_1_1f_2_1f_cm, cm(it[0]), cm(it[1]))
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
