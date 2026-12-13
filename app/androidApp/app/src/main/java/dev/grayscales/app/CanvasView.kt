package dev.grayscales.app

import android.annotation.SuppressLint
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.res.Configuration
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewConfiguration
import androidx.input.motionprediction.MotionEventPredictor
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.hypot

/** The drawing surface: the engine draws into it, and it reads touches. */
class CanvasView(context: Context, private val model: Model) :
    SurfaceView(context), SurfaceHolder.Callback {

    // Read from the model every time: a handle that is kept could outlive its engine.
    private val engine get() = model.engine
    /// Which of the model's engines was last given this surface.
    private var attached = -1
    private val predictor = MotionEventPredictor.newInstance(this)

    private var tool = Tool.DRAW
    private var cropX = 0f
    private var cropY = 0f

    /** The id of the one pointer that is drawing. */
    private var drawing = -1

    /** Once a pen has been used, fingers no longer draw. */
    private var hasStylus = false

    // For two- and three-finger taps.
    private var fingers = 0
    private var moved = false
    private var downX = 0f
    private var downY = 0f
    private val slop = ViewConfiguration.get(context).scaledTouchSlop

    /** Set while two fingers move the view. */
    private var navigating = false
    /** Where the two fingers were: centre x and y, distance apart, angle. */
    private var pinch: FloatArray? = null

    init {
        holder.addCallback(this)
    }

    /** Sends the controls' current state to the engine and redraws. */
    fun update() {
        if (tool != model.tool) {
            if (tool == Tool.SELECT) Engine.finishSelection(engine, 0)
            tool = model.tool
            Engine.setCrop(engine, false, 0f, 0f, 0f, 0f)
        }
        model.run {
            referenceVersion  // Read, so that a new photo redraws.
            Engine.settings(this@CanvasView.engine, settings())
            Engine.grid(
                this@CanvasView.engine, gridKind, columns, rows, squares, gridColor, gridOpacity,
                gridWidth, diagonals, labels, zoomToCell, hideOthers,
            )
            setRealCell()
            Engine.brush(this@CanvasView.engine, brush())
            if (focus == Focus.OFF) Engine.clearFocus(this@CanvasView.engine)
        }
        if (attached != model.generation) {
            drawing = -1
            attach()
        }
        Engine.render(engine)
        // Compose state must not change while it is being read.
        post {
            model.refreshInfo()
            model.refreshLayers()
            model.refreshSelection()
        }
    }

    fun setCut(index: Int, value: Int) {
        Engine.setCut(engine, index, value)
        model.refreshInfo()
        Engine.render(engine)
    }

    fun resetCuts() {
        Engine.resetCuts(engine)
        model.refreshInfo()
        Engine.render(engine)
    }

    private fun pick(event: MotionEvent) {
        model.picked = Engine.pick(engine, event.x, event.y)?.let { Pick(it[0], it[1], it[2]) }
    }

    private fun crop(event: MotionEvent) {
        Engine.setCrop(engine, true, cropX, cropY, event.x, event.y)
        Engine.render(engine)
        model.hasCrop = abs(event.x - cropX) > 40 && abs(event.y - cropY) > 40
    }

    fun layerAction(action: Int) {
        if (drawing != -1) return
        Engine.layerAction(engine, action)
        model.refreshLayers()
        Engine.render(engine)
    }

    fun selectLayer(id: Int) {
        Engine.selectLayer(engine, id)
        model.refreshLayers()
        Engine.render(engine)
    }

    /** Changes the active layer. */
    fun setLayer(layer: LayerInfo) {
        layer.run {
            Engine.layerProps(this@CanvasView.engine, visible, opacity, blend, clip, locked)
        }
        model.refreshLayers()
        Engine.render(engine)
    }

    /** Lets undo history go when the system wants memory back. */
    private val shortage = object : ComponentCallbacks2 {
        override fun onTrimMemory(level: Int) {
            if (level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND && engine != 0L) {
                Engine.trimMemory(engine)
            }
        }

        override fun onConfigurationChanged(newConfig: Configuration) {}

        @Deprecated("Deprecated in Java")
        override fun onLowMemory() = onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_COMPLETE)
    }

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        context.registerComponentCallbacks(shortage)
    }

    override fun onDetachedFromWindow() {
        context.unregisterComponentCallbacks(shortage)
        super.onDetachedFromWindow()
    }

    fun undo(redo: Boolean) {
        Engine.undo(engine, redo)
        model.refreshLayers()
        model.refreshSelection()
        Engine.render(engine)
    }

    fun focusStep(forward: Boolean) {
        if (drawing != -1) return
        Engine.focusStep(engine, forward)
        Engine.render(engine)
    }

    /** Applies the size and angle chosen for the lifted paint. */
    fun transformSelection() {
        drag(0f, 0f, 0f, 0f)
    }

    fun finishSelection(how: Int) {
        Engine.finishSelection(engine, how)
        model.refreshSelection()
        Engine.render(engine)
    }

    private fun drag(fromX: Float, fromY: Float, toX: Float, toY: Float) {
        Engine.dragSelection(
            engine, fromX, fromY, toX, toY,
            model.selectionScale, (model.selectionTurn * PI / 180).toFloat(),
        )
        Engine.render(engine)
    }

    /** A finger or pen with the selection tool: outline, then drag. */
    private fun selectTouch(event: MotionEvent) {
        val pen = event.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS
        val state = Engine.selectionState(engine)
        // With a pen about, a finger may drag but not outline.
        if (hasStylus && !pen && state != 2) return
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                if (pen) hasStylus = true
                if (state == 1) Engine.finishSelection(engine, 2)
                if (state != 2) Engine.traceSelection(engine, event.samples(0))
                cropX = event.x
                cropY = event.y
            }
            MotionEvent.ACTION_MOVE -> {
                if (state == 2) {
                    drag(cropX, cropY, event.x, event.y)
                    cropX = event.x
                    cropY = event.y
                } else if (state == 1) {
                    Engine.traceSelection(engine, event.samples(0))
                }
            }
            MotionEvent.ACTION_UP -> if (state == 1) {
                Engine.liftSelection(engine)
                model.refreshSelection()
            }
            MotionEvent.ACTION_CANCEL -> if (state == 1) Engine.finishSelection(engine, 2)
        }
        Engine.render(engine)
    }

    fun resetView() {
        Engine.resetView(engine)
        Engine.render(engine)
    }

    /** The first two fingers as centre, spread and angle, leaving out any pen. */
    private fun fingerPair(event: MotionEvent, lifting: Int = -1): FloatArray? {
        val on = (0 until event.pointerCount).filter {
            it != lifting && event.getToolType(it) != MotionEvent.TOOL_TYPE_STYLUS
        }
        if (on.size < 2) return null
        val (a, b) = on
        val dx = event.getX(b) - event.getX(a)
        val dy = event.getY(b) - event.getY(a)
        return floatArrayOf(
            (event.getX(a) + event.getX(b)) / 2, (event.getY(a) + event.getY(b)) / 2,
            hypot(dx, dy), atan2(dy, dx),
        )
    }

    private fun navigate(event: MotionEvent) {
        val from = pinch ?: return
        val to = fingerPair(event) ?: return
        // Small jitters must not turn a two-finger tap into a move.
        if (!navigating) {
            val travel = hypot(to[0] - from[0], to[1] - from[1]) + abs(to[2] - from[2])
            if (travel < slop) return
            navigating = true
            moved = true
        }
        var turn = to[3] - from[3]
        if (turn > PI) turn -= (2 * PI).toFloat()
        if (turn < -PI) turn += (2 * PI).toFloat()
        val zoom = if (from[2] > 1f) to[2] / from[2] else 1f
        Engine.navigate(engine, from[0], from[1], to[0], to[1], zoom, turn)
        pinch = to
        Engine.render(engine)
    }

    private fun attach() {
        if (holder.surface.isValid && width > 0 && height > 0) {
            attached = model.generation
            Engine.attach(engine, holder.surface, width, height)
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {}

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        attached = model.generation
        Engine.attach(engine, holder.surface, width, height)
        update()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        drawing = -1
        attached = -1
        Engine.detach(engine)
    }

    private fun MotionEvent.samples(index: Int): DoubleArray {
        val pen = getToolType(index) == MotionEvent.TOOL_TYPE_STYLUS
        val out = DoubleArray((historySize + 1) * 5)
        // Every sample the hardware took, not just one per screen refresh.
        for (i in 0..historySize) {
            val now = i == historySize
            out[i * 5] = (if (now) getX(index) else getHistoricalX(index, i)).toDouble()
            out[i * 5 + 1] = (if (now) getY(index) else getHistoricalY(index, i)).toDouble()
            val pressure = if (now) getPressure(index) else getHistoricalPressure(index, i)
            out[i * 5 + 2] = if (pen) pressure.coerceIn(0f, 1f).toDouble() else -1.0
            // 0 upright to 1 flat.
            val lean = if (now) getAxisValue(MotionEvent.AXIS_TILT, index)
            else getHistoricalAxisValue(MotionEvent.AXIS_TILT, index, i)
            out[i * 5 + 3] = if (pen) (lean / (PI / 2)).coerceIn(0.0, 1.0) else 0.0
            out[i * 5 + 4] = (if (now) eventTime else getHistoricalEventTime(i)).toDouble()
        }
        return out
    }

    private fun cancel() {
        if (drawing == -1) return
        drawing = -1
        Engine.cancelStroke(engine)
        Engine.render(engine)
    }

    private fun start(event: MotionEvent, index: Int) {
        drawing = event.getPointerId(index)
        Engine.draw(engine, event.samples(index))
        Engine.render(engine)
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val action = event.actionMasked
        val lifting = action == MotionEvent.ACTION_POINTER_UP
        if (action == MotionEvent.ACTION_DOWN) {
            navigating = false
            pinch = null
            moved = false
            downX = event.x
            downY = event.y
        }
        // A pen at work keeps the view still, whatever the palm does.
        val penDrawing = drawing != -1 &&
            event.findPointerIndex(drawing).let { it >= 0 && event.getToolType(it) == MotionEvent.TOOL_TYPE_STYLUS }
        if (!penDrawing) {
            if (action == MotionEvent.ACTION_POINTER_DOWN || lifting) {
                pinch = fingerPair(event, if (lifting) event.actionIndex else -1)
                // A second finger soon after the first means moving, not drawing.
                if (pinch != null && !moved) cancel()
                if (pinch != null && Engine.selectionState(engine) == 1) {
                    Engine.finishSelection(engine, 2)
                    Engine.render(engine)
                }
            }
            if (action == MotionEvent.ACTION_MOVE && pinch != null && drawing == -1) {
                if (model.tool == Tool.CROP) Engine.setCrop(engine, false, 0f, 0f, 0f, 0f)
                navigate(event)
                return true
            }
        }
        if (action == MotionEvent.ACTION_UP && navigating) {
            Engine.settle(engine)
            Engine.render(engine)
            return true
        }
        // A pen arriving ends any pinch: a palm may have started one.
        if ((action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN) &&
            event.getToolType(event.actionIndex) == MotionEvent.TOOL_TYPE_STYLUS
        ) {
            navigating = false
            pinch = null
        }
        // Until every finger has lifted, the rest of a pinch does nothing.
        if (navigating) return true
        if (model.tool == Tool.SELECT) {
            // Fingers joining or leaving must not move the outline or the paint.
            if (event.pointerCount == 1) selectTouch(event)
            return true
        }
        if (model.tool == Tool.FOCUS) {
            if (hypot(event.x - downX, event.y - downY) > slop) moved = true
            if (action == MotionEvent.ACTION_UP && !moved) {
                Engine.addFocusPoint(
                    engine, event.x, event.y, model.focusRadius, model.backgroundMode,
                )
                model.refreshInfo()
                Engine.render(engine)
            }
            return true
        }
        if (model.tool == Tool.FILL) {
            if (hypot(event.x - downX, event.y - downY) > slop) moved = true
            val pen = event.getToolType(0) == MotionEvent.TOOL_TYPE_STYLUS
            if (action == MotionEvent.ACTION_UP && !moved && (pen || !hasStylus)) {
                if (pen) hasStylus = true
                Engine.fill(engine, event.x, event.y)
                model.used()
                Engine.render(engine)
            }
            return true
        }
        if (model.tool != Tool.DRAW) {
            val starting = event.actionMasked == MotionEvent.ACTION_DOWN
            if (model.tool == Tool.EYEDROPPER) {
                pick(event)
            } else {
                if (starting) {
                    cropX = event.x
                    cropY = event.y
                }
                crop(event)
            }
            return true
        }
        // With fingers set to move the view, one finger drags it.
        if (model.fingersMove && drawing == -1 && pinch == null && model.focus != Focus.PICKING &&
            event.getToolType(event.actionIndex) != MotionEvent.TOOL_TYPE_STYLUS &&
            event.pointerCount == 1
        ) {
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    cropX = event.x
                    cropY = event.y
                }
                MotionEvent.ACTION_MOVE -> {
                    Engine.navigate(engine, cropX, cropY, event.x, event.y, 1f, 0f)
                    cropX = event.x
                    cropY = event.y
                    Engine.render(engine)
                }
            }
            return true
        }
        predictor.record(event)
        val index = event.actionIndex
        val pen = event.getToolType(index) == MotionEvent.TOOL_TYPE_STYLUS
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                requestUnbufferedDispatch(event)
                fingers = if (pen) 0 else 1
                if (model.focus == Focus.PICKING) {
                    // This tap chooses a cell; it does not draw.
                    if (Engine.focusAt(engine, event.x, event.y)) {
                        model.focus = Focus.FOCUSED
                        Engine.render(engine)
                    }
                    return true
                }
                if (pen) hasStylus = true
                if (pen || !hasStylus) start(event, index)
            }
            MotionEvent.ACTION_POINTER_DOWN -> if (pen) {
                // The pen takes over from a resting palm.
                hasStylus = true
                cancel()
                start(event, index)
            } else {
                fingers++
            }
            MotionEvent.ACTION_MOVE -> {
                if (hypot(event.x - downX, event.y - downY) > slop) moved = true
                val i = event.findPointerIndex(drawing)
                if (i >= 0) {
                    Engine.draw(engine, event.samples(i))
                    val guess = predictor.predict()
                    Engine.predict(
                        engine,
                        guess?.let { it.samples(it.findPointerIndex(drawing).coerceAtLeast(0)) }
                            ?: DoubleArray(0),
                    )
                    guess?.recycle()
                    Engine.render(engine)
                }
            }
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                if (event.getPointerId(index) == drawing) {
                    if (event.flags and MotionEvent.FLAG_CANCELED != 0) {
                        cancel()
                    } else {
                        Engine.draw(engine, event.samples(index))
                        Engine.endStroke(engine)
                        model.used()
                        drawing = -1
                        Engine.render(engine)
                    }
                }
                val quick = event.eventTime - event.downTime < ViewConfiguration.getLongPressTimeout()
                if (event.actionMasked == MotionEvent.ACTION_UP && quick && !moved) {
                    if (fingers == 2) undo(false)
                    if (fingers == 3) undo(true)
                }
            }
            MotionEvent.ACTION_CANCEL -> cancel()
        }
        return true
    }
}
