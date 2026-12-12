package dev.grayscales.app

import android.content.Context
import android.graphics.Bitmap
import android.widget.Toast
import androidx.compose.material3.Slider
import androidx.compose.ui.Modifier
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.segmentation.subject.SubjectSegmentation
import com.google.mlkit.vision.segmentation.subject.SubjectSegmenterOptions

/** The photo as imported, for the system's subject finder. */
private fun photo(model: Model): Bitmap? {
    val data = Engine.photo(model.engine) ?: return null
    return Bitmap.createBitmap(data, 2, data[0], data[0], data[1], Bitmap.Config.ARGB_8888)
}

/**
 * Asks Google Play services for the subject. It may have to download its model
 * the first time, so failure is a normal answer.
 */
private fun findSubject(context: Context, model: Model, done: () -> Unit) {
    val image = photo(model) ?: return done()
    val study = model.study
    val options = SubjectSegmenterOptions.Builder().enableForegroundConfidenceMask().build()
    val segmenter = SubjectSegmentation.getClient(options)
    fun say(text: String) = Toast.makeText(context, text, Toast.LENGTH_LONG).show()
    segmenter.process(InputImage.fromBitmap(image, 0))
        .addOnSuccessListener { result ->
            val confidence = result.foregroundConfidenceMask
            // The study on screen may have changed while it was working.
            if (confidence != null && study == model.study) {
                val mask = ByteArray(image.width * image.height) {
                    (confidence.get(it).coerceIn(0f, 1f) * 255).toInt().toByte()
                }
                if (mask.any { it != 0.toByte() }) {
                    Engine.setSubject(
                        model.engine, mask, image.width, image.height, model.backgroundMode,
                    )
                    model.redraw()
                } else {
                    say(tr(R.string.s_no_subject_found_tap_what_matters_instea))
                }
            }
        }
        .addOnFailureListener {
            say(tr(R.string.s_the_subject_finder_is_not_ready_yet_chec))
        }
        .addOnCompleteListener {
            segmenter.close()
            done()
        }
}

/** Keeping the eye on the subject. */
@Composable
fun BackgroundSheet(model: Model, dismiss: () -> Unit) {
    val context = LocalContext.current
    var busy by remember { mutableStateOf(false) }
    Sheet(tr(R.string.s_background_2), dismiss) {
        Bar {
            Chip(tr(R.string.s_blur_it), model.backgroundMode == 2) { model.backgroundMode = 2 }
            Chip(tr(R.string.s_remove_it), model.backgroundMode == 1) { model.backgroundMode = 1 }
        }
        TextButton({
            busy = true
            findSubject(context, model) { busy = false }
        }, enabled = !busy) { Text(if (busy) tr(R.string.s_looking) else tr(R.string.s_find_the_subject)) }
        Text(tr(R.string.s_or_keep_only_what_you_tap))
        Slider(model.focusRadius, { model.focusRadius = it }, modifier = Modifier.said(tr(R.string.s_size)), valueRange = 40f..600f)
        TextButton({
            model.use(Tool.FOCUS)
            dismiss()
        }) { Text(tr(R.string.s_tap_what_matters)) }
        TextButton({
            Engine.clearBackground(model.engine)
            model.redraw()
            dismiss()
        }) { Text(tr(R.string.s_show_the_whole_photo)) }
    }
}
