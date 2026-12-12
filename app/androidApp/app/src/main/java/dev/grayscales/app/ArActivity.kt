package dev.grayscales.app

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.opengl.GLES11Ext
import android.opengl.GLES20
import android.opengl.GLSurfaceView
import android.opengl.GLUtils
import android.opengl.Matrix
import android.os.Bundle
import android.view.MotionEvent
import android.view.WindowManager
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import com.google.ar.core.Anchor
import com.google.ar.core.ArCoreApk
import com.google.ar.core.Config
import com.google.ar.core.Coordinates2d
import com.google.ar.core.Plane
import com.google.ar.core.Pose
import com.google.ar.core.Session
import com.google.ar.core.TrackingState
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.nio.FloatBuffer
import java.util.concurrent.ConcurrentLinkedQueue
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10
import kotlin.math.atan2
import kotlin.math.hypot

/**
 * Anchors the picture flat on a table with ARCore, to trace from. Tap the four
 * corners of the paper, clockwise from top left; then drag, pinch or twist to
 * adjust, and lock.
 */
class ArActivity : ComponentActivity(), GLSurfaceView.Renderer {
    private var session: Session? = null
    private var surface: GLSurfaceView? = null
    private var askedToInstall = false

    private var message by mutableStateOf("")
    private var opacity by mutableFloatStateOf(0.45f)
    private var locked by mutableStateOf(false)

    // Touched only on the GL thread.
    private val taps = ConcurrentLinkedQueue<FloatArray>()
    private val corners = mutableListOf<Anchor>()
    private var anchor: Anchor? = null
    /** Width of the picture in metres, and its turn in degrees. */
    private var width = 0.2f
    private var turn = 0f
    private var aspect = 1f
    private var cameraTexture = 0
    private var pictureTexture = 0
    private var cameraProgram = 0
    private var pictureProgram = 0
    private var display = 0 to 0

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        message = tr(R.string.s_move_the_device_slowly_over_the_table)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        setContent {
            MaterialTheme(colorScheme = darkColorScheme()) {
                Box(Modifier.fillMaxSize()) {
                    AndroidView({ context ->
                        GLSurfaceView(context).apply {
                            preserveEGLContextOnPause = true
                            setEGLContextClientVersion(2)
                            setRenderer(this@ArActivity)
                            listenTo(this)
                            surface = this
                        }
                    }, Modifier.fillMaxSize())
                    Surface(Modifier.align(Alignment.BottomCenter).safeDrawingPadding()) {
                        Column(Modifier.width(360.dp)) {
                            Text(message)
                            Slider(opacity, { opacity = it }, modifier = Modifier.said(tr(R.string.s_opacity)), valueRange = 0.05f..0.95f)
                            Bar {
                                TextButton({ finish() }) { Text(tr(R.string.s_close)) }
                                Chip(tr(R.string.s_lock), locked) { locked = !locked }
                                TextButton({ taps.add(floatArrayOf()) }) { Text(tr(R.string.s_start_again)) }
                            }
                        }
                    }
                }
            }
        }
    }

    override fun onResume() {
        super.onResume()
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            finish()
            return
        }
        try {
            if (session == null) {
                val install = ArCoreApk.getInstance().requestInstall(this, !askedToInstall)
                if (install == ArCoreApk.InstallStatus.INSTALL_REQUESTED) {
                    askedToInstall = true
                    return
                }
                session = Session(this).also {
                    it.configure(
                        Config(it)
                            .setPlaneFindingMode(Config.PlaneFindingMode.HORIZONTAL)
                            .setUpdateMode(Config.UpdateMode.LATEST_CAMERA_IMAGE)
                    )
                }
            }
            session?.resume()
            surface?.onResume()
        } catch (_: Exception) {
            Toast.makeText(this, tr(R.string.s_this_device_cannot_do_ar), Toast.LENGTH_LONG).show()
            finish()
        }
    }

    override fun onPause() {
        super.onPause()
        surface?.onPause()
        session?.pause()
    }

    override fun onDestroy() {
        session?.close()
        session = null
        super.onDestroy()
    }

    /** Taps place corners; afterwards one finger moves and two resize and turn. */
    @SuppressLint("ClickableViewAccessibility")
    private fun listenTo(view: GLSurfaceView) {
        var spread = 0f
        var angle = 0f
        var downX = 0f
        var downY = 0f
        var moved = false
        view.setOnTouchListener { _, event ->
            if (locked) return@setOnTouchListener true
            val two = event.pointerCount >= 2
            val dx = if (two) event.getX(1) - event.getX(0) else 0f
            val dy = if (two) event.getY(1) - event.getY(0) else 0f
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    downX = event.x
                    downY = event.y
                    moved = false
                }
                MotionEvent.ACTION_POINTER_DOWN -> {
                    spread = hypot(dx, dy)
                    angle = atan2(dy, dx)
                    moved = true
                }
                MotionEvent.ACTION_MOVE -> {
                    if (hypot(event.x - downX, event.y - downY) > 20) moved = true
                    if (two && spread > 0f) {
                        val now = hypot(dx, dy)
                        val turned = atan2(dy, dx)
                        val grow = now / spread
                        val twist = Math.toDegrees((turned - angle).toDouble()).toFloat()
                        view.queueEvent {
                            width = (width * grow).coerceIn(0.03f, 3f)
                            turn -= twist
                        }
                        spread = now
                        angle = turned
                    } else if (moved && !two) {
                        // Drag: move the picture to the point under the finger.
                        taps.add(floatArrayOf(event.x, event.y, 1f))
                    }
                }
                MotionEvent.ACTION_UP -> if (!moved) taps.add(floatArrayOf(event.x, event.y, 0f))
            }
            true
        }
    }

    override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
        val names = IntArray(2)
        GLES20.glGenTextures(2, names, 0)
        cameraTexture = names[0]
        pictureTexture = names[1]
        for ((target, name) in listOf(
            GLES11Ext.GL_TEXTURE_EXTERNAL_OES to cameraTexture, GLES20.GL_TEXTURE_2D to pictureTexture,
        )) {
            GLES20.glBindTexture(target, name)
            GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR)
            GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
            GLES20.glTexParameteri(target, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)
        }
        BitmapFactory.decodeFile(intent.getStringExtra("picture"))?.let {
            aspect = it.height.toFloat() / it.width
            GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, pictureTexture)
            GLUtils.texImage2D(GLES20.GL_TEXTURE_2D, 0, it, 0)
        }
        cameraProgram = program(
            "attribute vec2 at; attribute vec2 from; varying vec2 uv;" +
                "void main() { gl_Position = vec4(at, 0.0, 1.0); uv = from; }",
            "#extension GL_OES_EGL_image_external : require\n" +
                "precision mediump float; uniform samplerExternalOES picture; varying vec2 uv;" +
                "void main() { gl_FragColor = texture2D(picture, uv); }",
        )
        pictureProgram = program(
            "uniform mat4 place; attribute vec3 at; attribute vec2 from; varying vec2 uv;" +
                "void main() { gl_Position = place * vec4(at, 1.0); uv = from; }",
            "precision mediump float; uniform sampler2D picture; uniform float alpha;" +
                "varying vec2 uv;" +
                "void main() { vec4 c = texture2D(picture, uv); gl_FragColor = vec4(c.rgb, c.a * alpha); }",
        )
    }

    override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
        display = width to height
        GLES20.glViewport(0, 0, width, height)
    }

    override fun onDrawFrame(gl: GL10?) {
        GLES20.glClear(GLES20.GL_COLOR_BUFFER_BIT)
        val session = session ?: return
        val frame = try {
            @Suppress("DEPRECATION")
            val rotation = windowManager.defaultDisplay.rotation
            session.setDisplayGeometry(rotation, display.first, display.second)
            session.setCameraTextureName(cameraTexture)
            session.update()
        } catch (_: Exception) {
            return
        }

        // The camera, filling the screen.
        val screen = floats(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f)
        val uv = floats(0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f)
        frame.transformCoordinates2d(
            Coordinates2d.OPENGL_NORMALIZED_DEVICE_COORDINATES, screen,
            Coordinates2d.TEXTURE_NORMALIZED, uv,
        )
        GLES20.glDisable(GLES20.GL_BLEND)
        GLES20.glUseProgram(cameraProgram)
        GLES20.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, cameraTexture)
        screen.position(0)
        uv.position(0)
        attribute(cameraProgram, "at", 2, screen)
        attribute(cameraProgram, "from", 2, uv)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)

        val camera = frame.camera
        if (camera.trackingState != TrackingState.TRACKING) return

        while (true) {
            val tap = taps.poll() ?: break
            if (tap.isEmpty()) {
                corners.forEach { it.detach() }
                corners.clear()
                anchor?.detach()
                anchor = null
                continue
            }
            val hit = frame.hitTest(tap[0], tap[1]).firstOrNull {
                val plane = it.trackable as? Plane
                plane != null && plane.isPoseInPolygon(it.hitPose)
            } ?: continue
            val dragging = tap[2] == 1f
            val placed = anchor
            if (placed != null) {
                if (dragging) {
                    placed.detach()
                    val pose = Pose(hit.hitPose.translation, placed.pose.rotationQuaternion)
                    anchor = session.createAnchor(pose)
                }
            } else if (!dragging) {
                corners.add(hit.createAnchor())
                if (corners.size == 4) fitToCorners(session)
            }
        }
        val count = corners.size
        val hint = when {
            anchor != null -> tr(R.string.s_drag_pinch_or_twist_to_adjust_then_lock)
            session.getAllTrackables(Plane::class.java)
                .none { it.trackingState == TrackingState.TRACKING } ->
                tr(R.string.s_move_the_device_slowly_over_the_table)
            else -> tr(R.string.s_tap_corner_1_d_of_the_paper_clockwise_fr, count + 1)
        }
        if (hint != message) runOnUiThread { message = hint }

        val placed = anchor ?: return
        if (placed.trackingState != TrackingState.TRACKING) return
        val view = FloatArray(16)
        val projection = FloatArray(16)
        val model = FloatArray(16)
        camera.getViewMatrix(view, 0)
        camera.getProjectionMatrix(projection, 0, 0.01f, 20f)
        placed.pose.toMatrix(model, 0)
        Matrix.rotateM(model, 0, turn, 0f, 1f, 0f)
        Matrix.scaleM(model, 0, width, 1f, width * aspect)
        val seen = FloatArray(16)
        val place = FloatArray(16)
        Matrix.multiplyMM(seen, 0, view, 0, model, 0)
        Matrix.multiplyMM(place, 0, projection, 0, seen, 0)

        GLES20.glEnable(GLES20.GL_BLEND)
        GLES20.glBlendFunc(GLES20.GL_SRC_ALPHA, GLES20.GL_ONE_MINUS_SRC_ALPHA)
        GLES20.glUseProgram(pictureProgram)
        GLES20.glBindTexture(GLES20.GL_TEXTURE_2D, pictureTexture)
        // Flat on the table: x to the right, z towards the reader.
        attribute(pictureProgram, "at", 3, floats(-.5f, 0f, -.5f, .5f, 0f, -.5f, -.5f, 0f, .5f, .5f, 0f, .5f))
        attribute(pictureProgram, "from", 2, floats(0f, 0f, 1f, 0f, 0f, 1f, 1f, 1f))
        GLES20.glUniformMatrix4fv(GLES20.glGetUniformLocation(pictureProgram, "place"), 1, false, place, 0)
        GLES20.glUniform1f(GLES20.glGetUniformLocation(pictureProgram, "alpha"), opacity)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
    }

    /** Centres the picture on the four corners, as large as fits inside them. */
    private fun fitToCorners(session: Session) {
        val points = corners.map { it.pose.translation }
        val centre = FloatArray(3) { axis -> points.sumOf { it[axis].toDouble() }.toFloat() / 4 }
        fun length(a: Int, b: Int) = hypot(points[b][0] - points[a][0], points[b][2] - points[a][2])
        val across = (length(0, 1) + length(3, 2)) / 2
        val down = (length(1, 2) + length(0, 3)) / 2
        width = minOf(across, down / aspect).coerceIn(0.03f, 3f)
        // The top edge gives the direction of the picture's x axis.
        val x = points[1][0] - points[0][0] + points[2][0] - points[3][0]
        val z = points[1][2] - points[0][2] + points[2][2] - points[3][2]
        turn = Math.toDegrees(atan2(-z, x).toDouble()).toFloat()
        anchor = session.createAnchor(Pose.makeTranslation(centre))
        corners.forEach { it.detach() }
        corners.clear()
    }

    private fun floats(vararg values: Float): FloatBuffer =
        ByteBuffer.allocateDirect(values.size * 4).order(ByteOrder.nativeOrder()).asFloatBuffer()
            .apply {
                put(values)
                position(0)
            }

    private fun attribute(program: Int, name: String, size: Int, data: FloatBuffer) {
        val at = GLES20.glGetAttribLocation(program, name)
        GLES20.glEnableVertexAttribArray(at)
        GLES20.glVertexAttribPointer(at, size, GLES20.GL_FLOAT, false, 0, data)
    }

    private fun program(vertex: String, fragment: String): Int {
        val program = GLES20.glCreateProgram()
        for ((kind, source) in listOf(
            GLES20.GL_VERTEX_SHADER to vertex, GLES20.GL_FRAGMENT_SHADER to fragment,
        )) {
            val shader = GLES20.glCreateShader(kind)
            GLES20.glShaderSource(shader, source)
            GLES20.glCompileShader(shader)
            GLES20.glAttachShader(program, shader)
        }
        GLES20.glLinkProgram(program)
        return program
    }
}
