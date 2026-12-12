import SwiftUI
import UIKit

/// The drawing surface: a Metal layer the engine draws into, and touch input.
final class CanvasView: UIView {
    override class var layerClass: AnyClass { CAMetalLayer.self }

    private var engine: OpaquePointer?
    private var study: Study?
    private var settings: GsSettings?
    private var brush: GsBrush?
    private var grid: GsGrid?
    private var focus = Model.Focus.off
    private var tool = Model.Tool.draw
    private var cropStart: CGPoint?
    var onInfo: ((Model.Info) -> Void)?
    var onPick: ((Model.Pick?) -> Void)?
    var onCrop: ((Bool) -> Void)?
    /// Called when a tap picks a cell.
    var onFocus: (() -> Void)?
    /// The one touch that is drawing.
    private var drawing: UITouch?
    /// Once a Pencil has been used, fingers no longer draw.
    private var hasPencil = false

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        for (fingers, action) in [(2, #selector(undoTap)), (3, #selector(redoTap))] {
            let tap = UITapGestureRecognizer(target: self, action: action)
            tap.numberOfTouchesRequired = fingers
            tap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
            addGestureRecognizer(tap)
        }
    }

    required init?(coder: NSCoder) { fatalError("not used") }

    deinit { gs_destroy(engine) }

    private var surfaceSize: (UInt32, UInt32) {
        (UInt32(bounds.width * contentScaleFactor), UInt32(bounds.height * contentScaleFactor))
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        if let screen = window?.screen {
            contentScaleFactor = screen.nativeScale
            setNeedsLayout()
        }
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let (w, h) = surfaceSize
        guard w > 0, h > 0, window != nil else { return }
        if engine == nil {
            create()
        } else {
            gs_resize(engine, w, h)
        }
        gs_render(engine)
    }

    private func create() {
        guard let study else { return }
        let (w, h) = surfaceSize
        let metal = Unmanaged.passUnretained(layer).toOpaque()
        let folder = Library.folder(study.id).path
        // Once saved, a study is resumed, so its photo never replaces its drawing.
        if let photo = study.photo, !Library.hasPhoto(study.id) {
            engine = photo.rgba.withUnsafeBufferPointer {
                gs_create(
                    metal, w, h, $0.baseAddress, UInt32(photo.width), UInt32(photo.height), folder)
            }
        } else {
            engine = gs_create(metal, w, h, nil, 1600, 1200, folder)
        }
        if let settings { gs_settings(engine, settings) }
        if let brush { gs_brush(engine, brush) }
        if let grid { gs_grid(engine, grid) }
        reportInfo()
    }

    private func reportInfo() {
        guard engine != nil else { return }
        var raw = GsInfo()
        gs_info(engine, &raw)
        let cuts = withUnsafeBytes(of: raw.cuts) { Array($0.bindMemory(to: UInt16.self)) }
        let rgb = withUnsafeBytes(of: raw.colours) { Array($0) }
        let count = Int(raw.count)
        let info = Model.Info(
            cuts: cuts.prefix(count).map(Int.init),
            colours: (0...count).map {
                Color(
                    red: Double(rgb[$0 * 3]) / 255, green: Double(rgb[$0 * 3 + 1]) / 255,
                    blue: Double(rgb[$0 * 3 + 2]) / 255)
            },
            histogram: withUnsafeBytes(of: raw.histogram) {
                $0.bindMemory(to: UInt32.self).map(Int.init)
            })
        // The model must not change while SwiftUI is updating views.
        DispatchQueue.main.async { [onInfo] in onInfo?(info) }
    }

    func setCut(_ index: Int, _ value: Int) {
        gs_set_cut(engine, UInt32(index), UInt16(max(0, min(255, value))))
        reportInfo()
        gs_render(engine)
    }

    func resetCuts() {
        gs_reset_cuts(engine)
        reportInfo()
        gs_render(engine)
    }

    /// Writes the marked part as a new study.
    func crop(into folder: String) -> Bool { gs_crop_into(engine, folder) }

    /// The picture as shown, at full size.
    func export() -> UIImage? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_image_size(engine, &w, &h)
        var rgba = [UInt8](repeating: 0, count: Int(w) * Int(h) * 4)
        guard !rgba.isEmpty, gs_export(engine, &rgba) else { return nil }
        return Library.image(rgba, width: Int(w), height: Int(h))
    }

    /// Grid cell size in image pixels.
    var cellSize: CGSize? {
        var w: Float = 0
        var h: Float = 0
        return gs_cell_size(engine, &w, &h) ? CGSize(width: Double(w), height: Double(h)) : nil
    }

    func update(
        study: Study, settings: GsSettings, grid: GsGrid, brush: GsBrush, focus: Model.Focus,
        tool: Model.Tool
    ) {
        if tool != self.tool {
            self.tool = tool
            cropStart = nil
            gs_set_crop(engine, false, 0, 0, 0, 0)
        }
        self.focus = focus
        self.settings = settings
        self.grid = grid
        self.brush = brush
        if study != self.study {
            self.study = study
            // Each study has its own engine.
            gs_destroy(engine)
            engine = nil
            drawing = nil
            setNeedsLayout()
            return
        }
        gs_settings(engine, settings)
        gs_grid(engine, grid)
        gs_brush(engine, brush)
        if focus == .off { gs_clear_focus(engine) }
        reportInfo()
        gs_render(engine)
    }

    func focusStep(forward: Bool) {
        // Moving under a stroke in progress would shift it, so wait.
        guard drawing == nil else { return }
        gs_focus_step(engine, forward)
        gs_render(engine)
    }

    func undo(redo: Bool) {
        gs_undo(engine, redo)
        gs_render(engine)
    }

    @objc private func undoTap() { undo(redo: false) }
    @objc private func redoTap() { undo(redo: true) }

    // MARK: Touches

    private func sample(_ touch: UITouch) -> GsSample {
        let p = touch.preciseLocation(in: self)
        var pressure: Float = -1
        if touch.type == .pencil, touch.maximumPossibleForce > 0 {
            // Full width well before the sensor's limit, which takes a hard press.
            pressure = Float(min(1, touch.force / (touch.maximumPossibleForce * 0.6)))
        }
        return GsSample(
            x: Float(p.x * contentScaleFactor), y: Float(p.y * contentScaleFactor),
            pressure: pressure, time_ms: touch.timestamp * 1000)
    }

    private func draw(_ touch: UITouch, _ event: UIEvent?) {
        // Every sample the hardware took, not just one per screen refresh.
        let real = (event?.coalescedTouches(for: touch) ?? [touch]).map(sample)
        gs_draw(engine, real, UInt(real.count))
        let guess = (event?.predictedTouches(for: touch) ?? []).map(sample)
        gs_predict(engine, guess, UInt(guess.count))
        gs_render(engine)
    }

    private func pick(_ touch: UITouch) {
        let p = sample(touch)
        var found = GsPick()
        onPick?(
            gs_pick(engine, p.x, p.y, &found)
                ? Model.Pick(
                    r: Int(found.r), g: Int(found.g), b: Int(found.b), value: Int(found.value),
                    group: Int(found.group))
                : nil)
    }

    private func crop(to touch: UITouch) {
        guard let start = cropStart else { return }
        let p = sample(touch)
        gs_set_crop(engine, true, Float(start.x), Float(start.y), p.x, p.y)
        gs_render(engine)
        onCrop?(abs(CGFloat(p.x) - start.x) > 40 && abs(CGFloat(p.y) - start.y) > 40)
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        if tool != .draw {
            guard let touch = touches.first else { return }
            if tool == .eyedropper {
                pick(touch)
            } else {
                let p = sample(touch)
                cropStart = CGPoint(x: CGFloat(p.x), y: CGFloat(p.y))
                crop(to: touch)
            }
            return
        }
        if focus == .picking {
            // This tap chooses a cell; it does not draw.
            guard let touch = touches.first else { return }
            let p = sample(touch)
            if gs_focus_at(engine, p.x, p.y) {
                focus = .focused
                gs_render(engine)
                onFocus?()
            }
            return
        }
        for touch in touches {
            if touch.type == .pencil {
                hasPencil = true
                // The Pencil takes over from a resting palm.
                if let current = drawing, current.type != .pencil {
                    gs_cancel_stroke(engine)
                    drawing = nil
                }
            } else if hasPencil {
                continue
            }
            if drawing == nil {
                drawing = touch
                draw(touch, event)
            }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if tool != .draw, let touch = touches.first {
            if tool == .eyedropper { pick(touch) } else { crop(to: touch) }
            return
        }
        if let touch = drawing, touches.contains(touch) {
            draw(touch, event)
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let touch = drawing, touches.contains(touch) else { return }
        let real = (event?.coalescedTouches(for: touch) ?? [touch]).map(sample)
        gs_draw(engine, real, UInt(real.count))
        gs_end_stroke(engine)
        drawing = nil
        gs_render(engine)
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let touch = drawing, touches.contains(touch) else { return }
        gs_cancel_stroke(engine)
        drawing = nil
        gs_render(engine)
    }
}

struct Canvas: UIViewRepresentable {
    @ObservedObject var model: Model

    func makeUIView(context: Context) -> CanvasView {
        let view = CanvasView()
        model.canvas = view
        view.onFocus = { [weak model] in model?.focus = .focused }
        view.onInfo = { [weak model] info in
            if model?.info != info { model?.info = info }
        }
        view.onPick = { [weak model] pick in model?.picked = pick }
        view.onCrop = { [weak model] ok in model?.hasCrop = ok }
        return view
    }

    func updateUIView(_ view: CanvasView, context: Context) {
        view.update(
            study: model.study, settings: model.settings, grid: model.grid, brush: model.brush,
            focus: model.focus, tool: model.tool)
    }
}
