package dev.grayscales.app

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.ViewConfiguration
import androidx.input.motionprediction.MotionEventPredictor
import kotlin.math.abs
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

    init {
        holder.addCallback(this)
    }

    /** Sends the controls' current state to the engine and redraws. */
    fun update() {
        if (tool != model.tool) {
            tool = model.tool
            Engine.setCrop(engine, false, 0f, 0f, 0f, 0f)
        }
        model.run {
            Engine.settings(this@CanvasView.engine, settings())
            Engine.grid(
                this@CanvasView.engine, gridKind, columns, rows, squares, gridColor, gridOpacity,
                gridWidth, diagonals, labels, zoomToCell, hideOthers,
            )
            Engine.brush(this@CanvasView.engine, brushSize, opacity, colour, erase)
            if (focus == Focus.OFF) Engine.clearFocus(this@CanvasView.engine)
        }
        if (attached != model.generation) {
            drawing = -1
            attach()
        }
        Engine.render(engine)
        // Compose state must not change while it is being read.
        post { model.refreshInfo() }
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

    fun undo(redo: Boolean) {
        Engine.undo(engine, redo)
        Engine.render(engine)
    }

    fun focusStep(forward: Boolean) {
        if (drawing != -1) return
        Engine.focusStep(engine, forward)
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
        val out = DoubleArray((historySize + 1) * 4)
        // Every sample the hardware took, not just one per screen refresh.
        for (i in 0..historySize) {
            val now = i == historySize
            out[i * 4] = (if (now) getX(index) else getHistoricalX(index, i)).toDouble()
            out[i * 4 + 1] = (if (now) getY(index) else getHistoricalY(index, i)).toDouble()
            val pressure = if (now) getPressure(index) else getHistoricalPressure(index, i)
            out[i * 4 + 2] = if (pen) pressure.coerceIn(0f, 1f).toDouble() else -1.0
            out[i * 4 + 3] = (if (now) eventTime else getHistoricalEventTime(i)).toDouble()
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
        predictor.record(event)
        val index = event.actionIndex
        val pen = event.getToolType(index) == MotionEvent.TOOL_TYPE_STYLUS
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                requestUnbufferedDispatch(event)
                fingers = if (pen) 0 else 1
                moved = false
                downX = event.x
                downY = event.y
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
            } else if (!hasStylus) {
                fingers++
                cancel()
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
