package dev.grayscales.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.util.Size
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.UseCase
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTransformGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.util.concurrent.Executors
import kotlin.math.roundToInt

/** Shows [content] once the camera may be used, and asks for it until then. */
@Composable
private fun WithCamera(close: () -> Unit, content: @Composable () -> Unit) {
    val context = LocalContext.current
    var allowed by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED
        )
    }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        allowed = it
        if (!it) {
            Toast.makeText(context, tr(R.string.s_the_camera_was_not_allowed), Toast.LENGTH_SHORT).show()
            close()
        }
    }
    LaunchedEffect(Unit) { if (!allowed) ask.launch(Manifest.permission.CAMERA) }
    if (allowed) content()
}

/** Runs one camera use case while this is on screen. */
@Composable
private fun CameraUse(useCase: UseCase) {
    val context = LocalContext.current
    val owner = LocalLifecycleOwner.current
    DisposableEffect(useCase) {
        val future = ProcessCameraProvider.getInstance(context)
        var gone = false
        future.addListener({
            if (!gone) {
                try {
                    future.get().bindToLifecycle(owner, CameraSelector.DEFAULT_BACK_CAMERA, useCase)
                } catch (_: Exception) {
                    Toast.makeText(context, tr(R.string.s_no_camera_available), Toast.LENGTH_SHORT).show()
                }
            }
        }, ContextCompat.getMainExecutor(context))
        onDispose {
            gone = true
            if (future.isDone) future.get().unbind(useCase)
        }
    }
}

/** The frame's pixels without the padding the camera may leave after rows. */
private fun ImageProxy.rgba(): ByteArray {
    val plane = planes[0]
    val out = ByteArray(width * height * 4)
    val buffer = plane.buffer
    for (y in 0 until height) {
        buffer.position(y * plane.rowStride)
        buffer.get(out, y * width * 4, width * 4)
    }
    return out
}

/** The camera shown in values, to choose a subject before painting it. */
@Composable
fun LiveValues(model: Model, close: () -> Unit) {
    BackHandler(onBack = close)
    WithCamera(close) {
        var shown by remember { mutableStateOf<ImageBitmap?>(null) }
        var groups by remember { mutableIntStateOf(model.groups) }
        var simplify by remember { mutableFloatStateOf(0.004f) }
        // The latest frame, as the camera gave it.
        val latest = remember { arrayOfNulls<Triple<ByteArray, Int, Int>>(1) }
        val settings = remember { floatArrayOf(0f, 0f, 0f) }
        settings[0] = groups.toFloat()
        settings[1] = simplify
        settings[2] = if (model.lightness) 1f else 0f
        val analysis = remember {
            ImageAnalysis.Builder()
                .setResolutionSelector(
                    ResolutionSelector.Builder().setResolutionStrategy(
                        ResolutionStrategy(
                            Size(960, 720),
                            ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                        )
                    ).build()
                )
                .setOutputImageFormat(ImageAnalysis.OUTPUT_IMAGE_FORMAT_RGBA_8888)
                .setOutputImageRotationEnabled(true)
                .build()
        }
        DisposableEffect(Unit) {
            val worker = Executors.newSingleThreadExecutor()
            val main = Handler(Looper.getMainLooper())
            analysis.setAnalyzer(worker) { frame ->
                frame.use {
                    val w = it.width
                    val h = it.height
                    val pixels = it.rgba()
                    val out = Engine.filterFrame(
                        pixels, w, h, settings[0].toInt(), settings[1], settings[2] != 0f,
                    ) ?: return@use
                    val image = Bitmap.createBitmap(out, w, h, Bitmap.Config.ARGB_8888)
                    main.post {
                        latest[0] = Triple(pixels, w, h)
                        shown = image.asImageBitmap()
                    }
                }
            }
            onDispose {
                analysis.clearAnalyzer()
                worker.shutdown()
            }
        }
        CameraUse(analysis)
        Box(Modifier.fillMaxSize().background(Color.Black).safeDrawingPadding()) {
            shown?.let {
                Image(it, tr(R.string.s_camera_in_values), Modifier.fillMaxSize(), contentScale = ContentScale.Fit)
            }
            Surface(Modifier.align(Alignment.BottomCenter)) {
                Column(Modifier.width(360.dp)) {
                    Stepper(tr(R.string.s_1_d_values, groups), groups, 2..12) { groups = it }
                    Text(tr(R.string.s_simplify))
                    Slider(simplify, { simplify = it }, modifier = Modifier.said(tr(R.string.s_simplify)), valueRange = 0f..0.02f)
                    Bar {
                        TextButton(close) { Text(tr(R.string.s_close)) }
                        TextButton({
                            latest[0]?.let {
                                model.start(it.first, it.second, it.third)
                                close()
                            }
                        }, enabled = shown != null) { Text(tr(R.string.s_study_this_picture)) }
                    }
                }
            }
        }
    }
}

/**
 * The picture laid over the camera, to trace onto paper with the device held on
 * a stand. Works on every device; nothing is tracked.
 */
@Composable
fun TraceScreen(picture: Bitmap, close: () -> Unit) {
    BackHandler(onBack = close)
    val context = LocalContext.current
    val view = LocalView.current
    var opacity by remember { mutableFloatStateOf(0.45f) }
    var scale by remember { mutableFloatStateOf(1f) }
    var turn by remember { mutableFloatStateOf(0f) }
    var shift by remember { mutableStateOf(Offset.Zero) }
    var locked by remember { mutableStateOf(false) }
    DisposableEffect(Unit) {
        val before = view.keepScreenOn
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = before }
    }
    WithCamera(close) {
        val preview = remember { Preview.Builder().build() }
        CameraUse(preview)
        Box(
            Modifier.fillMaxSize().background(Color.Black).pointerInput(Unit) {
                detectTransformGestures { _, pan, zoom, rotation ->
                    if (!locked) {
                        shift += pan
                        scale = (scale * zoom).coerceIn(0.1f, 10f)
                        turn += rotation
                    }
                }
            }
        ) {
            AndroidView(
                factory = {
                    PreviewView(it).apply {
                        // A texture view, so the picture can be drawn over it.
                        implementationMode = PreviewView.ImplementationMode.COMPATIBLE
                        preview.surfaceProvider = surfaceProvider
                    }
                },
                modifier = Modifier.fillMaxSize(),
            )
            Image(
                picture.asImageBitmap(), tr(R.string.s_picture_to_trace),
                Modifier.fillMaxSize().graphicsLayer {
                    scaleX = scale
                    scaleY = scale
                    rotationZ = turn
                    translationX = shift.x
                    translationY = shift.y
                    alpha = opacity
                },
                contentScale = ContentScale.Fit,
            )
            Surface(Modifier.align(Alignment.BottomCenter).safeDrawingPadding()) {
                Column(Modifier.width(360.dp)) {
                    Text(tr(R.string.s_opacity_1_d, (opacity * 100).roundToInt()))
                    Slider(opacity, { opacity = it }, modifier = Modifier.said(tr(R.string.s_opacity)), valueRange = 0.05f..0.95f)
                    Bar {
                        TextButton(close) { Text(tr(R.string.s_close)) }
                        Chip(tr(R.string.s_lock), locked) { locked = !locked }
                        TextButton({
                            val file = context.cacheDir.resolve("trace.png")
                            file.outputStream().use {
                                picture.compress(Bitmap.CompressFormat.PNG, 100, it)
                            }
                            context.startActivity(
                                Intent(context, ArActivity::class.java).putExtra("picture", file.path)
                            )
                        }) { Text(tr(R.string.s_anchor_to_the_table_ar)) }
                    }
                }
            }
        }
    }
}
