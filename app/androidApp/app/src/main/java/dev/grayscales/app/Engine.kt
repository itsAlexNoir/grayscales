package dev.grayscales.app

import android.view.Surface

/** The Rust engine; see engine/android. Call everything from the main thread. */
object Engine {
    init {
        System.loadLibrary("gs_android")
    }

    /** A null photo resumes the study in [folder], or shows a test picture. */
    external fun create(rgba: ByteArray?, width: Int, height: Int, folder: String): Long
    external fun destroy(handle: Long)

    /** Width, height, then ARGB pixels. Any thread may call this. */
    external fun thumbnail(folder: String, maxSide: Int): IntArray?
    external fun attach(handle: Long, surface: Surface, width: Int, height: Int): Boolean
    external fun detach(handle: Long)
    /** See engine/android for the order of the values. */
    external fun settings(handle: Long, values: FloatArray)

    /** The number of borders, 11 borders, 12 group colours and 256 histogram bins. */
    external fun info(handle: Long): IntArray?
    external fun setCut(handle: Long, index: Int, value: Int)
    external fun resetCuts(handle: Long)

    /** Colour, value and group at a point, or null. */
    external fun pick(handle: Long, x: Float, y: Float): IntArray?
    external fun setCrop(handle: Long, on: Boolean, x0: Float, y0: Float, x1: Float, y1: Float)
    external fun cropInto(handle: Long, folder: String): Boolean
    external fun cellSize(handle: Long): FloatArray?

    /** The picture as shown, at full size: width, height and ARGB pixels. */
    external fun export(handle: Long): IntArray?
    external fun grid(
        handle: Long, kind: Int, cols: Int, rows: Int, squares: Int, color: Int, opacity: Float,
        width: Float, diagonals: Boolean, labels: Boolean, zoom: Boolean, hide: Boolean,
    )
    /** See engine/android for the order of the values. */
    external fun brush(handle: Long, values: FloatArray)

    /** Count, active id, then id, visible, opacity x 1000, blend, clip, locked for each layer. */
    external fun layers(handle: Long): IntArray?

    /** 0 add, 1 duplicate, 2 remove, 3 up, 4 down, 5 merge down. */
    external fun layerAction(handle: Long, action: Int)
    external fun selectLayer(handle: Long, id: Int)
    external fun layerProps(
        handle: Long, visible: Boolean, opacity: Float, blend: Int, clip: Boolean, locked: Boolean,
    )
    external fun replaceReference(handle: Long, rgba: ByteArray, width: Int, height: Int)

    /** Samples are x, y, pressure (negative if none), tilt, time in ms, in view pixels. */
    external fun draw(handle: Long, samples: DoubleArray)
    external fun predict(handle: Long, samples: DoubleArray)
    external fun endStroke(handle: Long)
    external fun cancelStroke(handle: Long)
    external fun undo(handle: Long, redo: Boolean)
    /** Moves the view with two fingers; see `gs_navigate` in engine/ffi. */
    external fun navigate(
        handle: Long, fromX: Float, fromY: Float, toX: Float, toY: Float, zoom: Float, turn: Float,
    )
    external fun settle(handle: Long)
    external fun resetView(handle: Long)
    external fun focusAt(handle: Long, x: Float, y: Float): Boolean
    external fun clearFocus(handle: Long)
    external fun focusStep(handle: Long, forward: Boolean)
    external fun render(handle: Long)
}
