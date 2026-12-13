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
    /** Waits until the study is on disk. */
    external fun flush(handle: Long)

    /** A test picture as width, height and ARGB pixels. */
    external fun samplePicture(width: Int, height: Int): IntArray?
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
    external fun cutInto(
        handle: Long, left: Float, top: Float, width: Float, height: Float, folder: String,
    ): Boolean
    external fun paperPicture(handle: Long, kind: Int, a: Int, b: Int, aspect: Float): IntArray?
    external fun checkSize(handle: Long): IntArray?
    external fun setRealCell(handle: Long, cell: Float, width: Float, height: Float)
    external fun transferPages(width: Float, height: Float): IntArray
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
    external fun trimMemory(handle: Long)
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

    external fun traceSelection(handle: Long, samples: DoubleArray)
    external fun liftSelection(handle: Long)
    /** Drags by two view points; size and angle are totals. */
    external fun dragSelection(
        handle: Long, fromX: Float, fromY: Float, toX: Float, toY: Float, scale: Float, turn: Float,
    )
    /** 0 keep, 1 delete, 2 cancel. */
    external fun finishSelection(handle: Long, how: Int)
    /** 0 none, 1 outlining, 2 lifted. */
    external fun selectionState(handle: Long): Int
    external fun fill(handle: Long, x: Float, y: Float)
    external fun exportPsd(handle: Long, path: String): Boolean

    /** Mode 0 keeps the background, 1 whitens it, 2 blurs it. */
    external fun setSubject(handle: Long, mask: ByteArray, width: Int, height: Int, mode: Int)
    external fun addFocusPoint(handle: Long, x: Float, y: Float, radius: Float, mode: Int)
    external fun clearBackground(handle: Long)

    /** Width, height and ARGB pixels. */
    external fun photo(handle: Long): IntArray?

    /** Both return how many studies, or -1. */
    external fun backup(handle: Long, studies: String, file: String): Int
    external fun restore(file: String, studies: String): Int
    /**
     * A step of the painting plan, or null past the last one: width, height, the
     * number of values, the gray the step lays down, whether it is white chalk,
     * then two ARGB pictures: what
     * to paint now and the sheet after it.
     */
    external fun planStep(handle: Long, step: Int, darkFirst: Boolean, paper: Int): IntArray?

    /** Width, height, the number of small highlights, then the white to keep. */
    external fun whites(handle: Long): IntArray?

    /**
     * The reference through a set of materials: width, height, the report's
     * length and bytes (JSON), then the reference and the redrawn picture.
     */
    external fun materials(
        handle: Long, colours: ByteArray, swatches: IntArray, kind: Int, paper: Int, limit: Int,
    ): IntArray?

    /** How to mix an ARGB colour, as JSON. */
    external fun mix(colours: ByteArray, swatches: IntArray, water: Int, target: Int): String?

    /** A swatch's colour in a photo, corrected by white paper unless [whiteX] is negative. */
    external fun swatchColour(
        rgba: ByteArray, width: Int, height: Int, x: Float, y: Float, whiteX: Float, whiteY: Float,
    ): Int

    /** The tone of a sheet photographed beside white paper, in percent. */
    external fun paperTone(rgba: ByteArray, width: Int, height: Int): Int

    /**
     * Compares RGBA pixels of a painting with the reference. Width, height,
     * thousandths too light and too dark, then four ARGB pictures: straightened,
     * reference values, painting values and differences.
     */
    external fun check(handle: Long, work: ByteArray, width: Int, height: Int, corners: FloatArray): IntArray?
    external fun studySheet(handle: Long): IntArray?

    /** A camera frame in values. Any thread may call this. */
    external fun filterFrame(
        rgba: ByteArray, width: Int, height: Int, groups: Int, simplify: Float, lightness: Boolean,
    ): IntArray?
}
