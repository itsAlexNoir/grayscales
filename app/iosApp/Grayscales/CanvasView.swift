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
    var onLayers: (([Model.Layer], UInt32) -> Void)?
    var onStroke: (() -> Void)?
    var onSelection: ((UInt32) -> Void)?
    /// The size and angle chosen for lifted paint.
    private var chosen: (scale: Float, turn: Float) = (1, 0)
    /// Where a fill tap or a selection drag was last.
    private var last = CGPoint.zero
    private var tapped = false
    /// One finger moves the view instead of drawing.
    private var fingersMove = false
    /// How a tap with the focus tool treats the rest of the picture.
    private var focusRadius: Float = 220
    private var backgroundMode: UInt32 = 2
    private var shifted = false
    var onPick: ((Model.Pick?) -> Void)?
    var onCrop: ((Bool) -> Void)?
    /// Called when a tap picks a cell.
    var onFocus: (() -> Void)?
    /// The one touch that is drawing.
    private var drawing: UITouch?
    /// Once a Pencil has been used, fingers no longer draw.
    private var hasPencil = false
    /// The fingers on the glass, in the order they landed.
    private var fingers: [UITouch] = []
    /// Where the first two were: centre, distance apart and angle.
    private var pinch: (centre: CGPoint, spread: CGFloat, angle: CGFloat)?
    /// Set while two fingers move the view, until all of them lift.
    private var navigating = false
    /// Where the drawing touch began.
    private var drawingStart = CGPoint.zero

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        for (fingers, action) in [(2, #selector(undoTap)), (3, #selector(redoTap))] {
            let tap = UITapGestureRecognizer(target: self, action: action)
            tap.numberOfTouchesRequired = fingers
            tap.allowedTouchTypes = [NSNumber(value: UITouch.TouchType.direct.rawValue)]
            addGestureRecognizer(tap)
        }
        #if targetEnvironment(macCatalyst)
        let scroll = UIPanGestureRecognizer(target: self, action: #selector(scrolled))
        scroll.allowedScrollTypesMask = .all
        // Only scrolling: dragging with the button down draws.
        scroll.allowedTouchTypes = []
        let pinch = UIPinchGestureRecognizer(target: self, action: #selector(pinched))
        let twist = UIRotationGestureRecognizer(target: self, action: #selector(twisted))
        for gesture in [scroll, pinch, twist] {
            gesture.delegate = self
            addGestureRecognizer(gesture)
        }
        #endif
        NotificationCenter.default.addObserver(
            self, selector: #selector(shortOfMemory),
            name: UIApplication.didReceiveMemoryWarningNotification, object: nil)
    }

    /// Lets undo history go when the system wants memory back.
    @objc private func shortOfMemory() { gs_trim_memory(engine) }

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
        reportLayers()
    }

    private func reportLayers() {
        guard engine != nil else { return }
        var raw = GsLayers()
        gs_layers(engine, &raw)
        let layers = withUnsafeBytes(of: raw.layers) { bytes in
            bytes.bindMemory(to: GsLayer.self).prefix(Int(raw.count)).map {
                Model.Layer(
                    id: $0.id, visible: $0.visible, opacity: Double($0.opacity), blend: $0.blend,
                    clip: $0.clip, locked: $0.locked)
            }
        }
        let active = raw.active
        DispatchQueue.main.async { [onLayers] in onLayers?(layers, active) }
    }

    /// 0 add, 1 duplicate, 2 remove, 3 up, 4 down, 5 merge down.
    func layerAction(_ action: UInt32) {
        guard drawing == nil else { return }
        gs_layer_action(engine, action)
        reportLayers()
        gs_render(engine)
    }

    func selectLayer(_ id: UInt32) {
        gs_select_layer(engine, id)
        reportLayers()
        gs_render(engine)
    }

    /// Changes the active layer.
    func setLayer(_ layer: Model.Layer) {
        gs_layer_props(
            engine,
            GsLayer(
                id: layer.id, visible: layer.visible, opacity: Float(layer.opacity),
                blend: layer.blend, clip: layer.clip, locked: layer.locked))
        reportLayers()
        gs_render(engine)
    }

    func replaceReference(_ photo: Photo) {
        photo.rgba.withUnsafeBufferPointer {
            gs_replace_reference(
                engine, $0.baseAddress, UInt32(photo.width), UInt32(photo.height))
        }
        reportInfo()
        gs_render(engine)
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

    func setFocusing(fingersMove: Bool, radius: Double, mode: UInt32) {
        self.fingersMove = fingersMove
        focusRadius = Float(radius)
        backgroundMode = mode
    }

    func clearBackground() {
        gs_clear_background(engine)
        reportInfo()
        gs_render(engine)
    }

    /// Asks the system for the subject and keeps it sharp. `done` says whether
    /// there was one.
    func findSubject(mode: UInt32, done: @escaping (Bool) -> Void) {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_image_size(engine, &w, &h)
        var rgba = [UInt8](repeating: 0, count: Int(w) * Int(h) * 4)
        guard !rgba.isEmpty, gs_photo(engine, &rgba) else { return done(false) }
        let asked = study
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            let mask = subjectMask(rgba: rgba, width: Int(w), height: Int(h))
            DispatchQueue.main.async {
                // Another study may be on screen by now.
                guard let self, self.study == asked, let mask, mask.contains(where: { $0 > 0 })
                else { return done(false) }
                gs_set_subject(self.engine, mask, w, h, mode)
                self.reportInfo()
                gs_render(self.engine)
                done(true)
            }
        }
    }

    /// The photo, a notan, three and six values on one page.
    func studySheet() -> UIImage? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_study_sheet(engine, &w, &h, nil)
        var rgba = [UInt8](repeating: 0, count: Int(w) * Int(h) * 4)
        guard !rgba.isEmpty else { return nil }
        gs_study_sheet(engine, &w, &h, &rgba)
        return Library.image(rgba, width: Int(w), height: Int(h))
    }

    /// Keeps a selection where it is, and waits until the drawing is on disk.
    func settle() {
        if gs_selection_state(engine) != 0 { finishSelection(0) }
        gs_flush(engine)
    }

    /// Lets go of the project, which is about to be deleted.
    func close() {
        gs_destroy(engine)
        engine = nil
        study = nil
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

    /// Compares a photo of the painting with the reference. `corners` are the
    /// paper's in the photo, in pixels, clockwise from top left.
    func check(_ photo: Photo, corners: [CGPoint]) -> Checked? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_check_size(engine, &w, &h)
        let length = Int(w) * Int(h) * 4
        guard length > 0, corners.count == 4 else { return nil }
        let points = corners.flatMap { [Float($0.x), Float($0.y)] }
        var pictures = [UInt8](repeating: 0, count: length * 4)
        var shares = [Float](repeating: 0, count: 2)
        guard
            gs_check(
                engine, photo.rgba, UInt32(photo.width), UInt32(photo.height), points, &pictures,
                &shares)
        else { return nil }
        let images = (0..<4).compactMap { i in
            Library.image(
                Array(pictures[i * length..<(i + 1) * length]), width: Int(w), height: Int(h))
        }
        guard images.count == 4 else { return nil }
        return Checked(
            straightened: images[0], reference: images[1], work: images[2], difference: images[3],
            tooLight: Double(shares[0]), tooDark: Double(shares[1]))
    }

    /// Takes new settings while the canvas is covered by another screen.
    func use(_ new: GsSettings) {
        settings = new
        if engine != nil { gs_settings(engine, new) }
    }

    /// A step of the painting plan, or none past the last one.
    func planStep(_ step: Int, darkFirst: Bool, paper: Int) -> PlanStep? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_check_size(engine, &w, &h)
        let length = Int(w) * Int(h) * 4
        guard length > 0 else { return nil }
        var pictures = [UInt8](repeating: 0, count: length * 2)
        var tone: UInt8 = 0
        var chalk = false
        guard
            gs_plan_step(
                engine, UInt32(step), darkFirst, UInt32(paper == 0 ? 100 : paper), &pictures, &tone,
                &chalk) > 0,
            let now = Library.image(Array(pictures[..<length]), width: Int(w), height: Int(h)),
            let after = Library.image(Array(pictures[length...]), width: Int(w), height: Int(h))
        else { return nil }
        return PlanStep(now: now, after: after, tone: Double(tone) / 255, chalk: chalk)
    }

    /// The white to keep, and how many small highlights are ringed in it.
    func whites() -> (image: UIImage, highlights: Int)? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_check_size(engine, &w, &h)
        let length = Int(w) * Int(h) * 4
        guard length > 0 else { return nil }
        var picture = [UInt8](repeating: 0, count: length)
        let count = gs_whites(engine, &picture)
        guard count >= 0, let image = Library.image(picture, width: Int(w), height: Int(h))
        else { return nil }
        return (image, Int(count))
    }

    /// The reference seen through a set. `paper` is its tone in percent, or -1
    /// if it may not stay bare; `limit` the most swatches, or 0.
    func materials(_ set: MaterialSet, paper: Int, limit: Int) -> Seen? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_check_size(engine, &w, &h)
        let length = Int(w) * Int(h) * 4
        let (colours, owners) = set.candidates()
        guard length > 0, !owners.isEmpty else { return nil }
        var pictures = [UInt8](repeating: 0, count: length * 2)
        var text = [UInt8](repeating: 0, count: 1 << 16)
        guard
            gs_materials(
                engine, colours, owners, UInt32(owners.count), UInt32(set.kind), Int32(paper),
                UInt32(limit), &pictures, &text, UInt32(text.count)),
            let report = try? JSONDecoder().decode(
                SetReport.self, from: Data(text.prefix { $0 != 0 }))
        else { return nil }
        let reference = Array(pictures[..<length])
        let redrawn = Array(pictures[length...])
        guard let first = Library.image(reference, width: Int(w), height: Int(h)),
            let second = Library.image(redrawn, width: Int(w), height: Int(h))
        else { return nil }
        return Seen(
            reference: first, redrawn: second, referencePixels: reference, redrawnPixels: redrawn,
            width: Int(w), height: Int(h), report: report)
    }

    /// One of the pictures for working on paper; see `gs_paper_picture`.
    func paperPicture(_ kind: UInt32, _ a: UInt32, _ b: UInt32, aspect: Float = 0) -> PaperPicture? {
        var w: UInt32 = 0
        var h: UInt32 = 0
        var found = [Float](repeating: 0, count: 4)
        gs_paper_picture(engine, kind, a, b, aspect, &w, &h, &found, nil)
        let length = Int(w) * Int(h) * 4
        guard length > 0 else { return nil }
        var pixels = [UInt8](repeating: 0, count: length)
        gs_paper_picture(engine, kind, a, b, aspect, &w, &h, &found, &pixels)
        guard let image = Library.image(pixels, width: Int(w), height: Int(h)) else { return nil }
        return PaperPicture(image: image, found: found)
    }

    /// Writes a part of the canvas as a new study.
    func cut(_ part: CGRect, into folder: String) -> Bool {
        gs_cut_into(
            engine, Float(part.minX), Float(part.minY), Float(part.width), Float(part.height), folder)
    }

    /// Grid squares of `cell` cm on a drawing of `area` cm; 0 to count squares.
    func setRealCell(_ cell: Double, on project: Project) {
        var w: UInt32 = 0
        var h: UInt32 = 0
        gs_check_size(engine, &w, &h)
        let area = project.drawingArea(wide: w > h)
        gs_set_real_cell(
            engine, Float(area == nil ? 0 : cell), Float(area?.width ?? 0), Float(area?.height ?? 0))
    }

    /// The reference and each layer as a Photoshop file.
    func exportPSD() -> URL? {
        let url = FileManager.default.temporaryDirectory.appending(path: "study.psd")
        return gs_export_psd(engine, url.path) ? url : nil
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
            if self.tool == .select { gs_finish_selection(engine, 0) }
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
        reportSelection()
        gs_render(engine)
    }

    private func reportSelection() {
        let state = gs_selection_state(engine)
        DispatchQueue.main.async { [onSelection] in onSelection?(state) }
    }

    /// Applies the size and angle chosen for the lifted paint.
    func transformSelection(scale: Double, degrees: Double) {
        chosen = (Float(scale), Float(degrees * .pi / 180))
        drag(.zero, .zero)
    }

    /// 0 keep, 1 delete, 2 cancel.
    func finishSelection(_ how: UInt32) {
        gs_finish_selection(engine, how)
        chosen = (1, 0)
        reportSelection()
        gs_render(engine)
    }

    private func drag(_ from: CGPoint, _ to: CGPoint) {
        let s = contentScaleFactor
        gs_drag_selection(
            engine, Float(from.x * s), Float(from.y * s), Float(to.x * s), Float(to.y * s),
            chosen.scale, chosen.turn)
        gs_render(engine)
    }

    private func trace(_ touch: UITouch, _ event: UIEvent?) {
        let points = (event?.coalescedTouches(for: touch) ?? [touch]).map(sample)
        gs_trace_selection(engine, points, points.count)
    }

    private enum Phase { case began, moved, ended }

    /// The selection and fill tools.
    private func edit(_ touch: UITouch, _ event: UIEvent?, _ phase: Phase) {
        let point = touch.location(in: self)
        let pencil = touch.type == .pencil
        if pencil { hasPencil = true }
        let state = gs_selection_state(engine)
        // With a Pencil about, a finger may drag but not outline or fill.
        if hasPencil && !pencil && state != 2 { return }
        if tool == .fill {
            if phase == .began {
                (last, tapped) = (point, true)
            } else if hypot(point.x - last.x, point.y - last.y) > 10 {
                tapped = false
            }
            if phase == .ended && tapped {
                let p = sample(touch)
                gs_fill(engine, p.x, p.y)
                onStroke?()
                gs_render(engine)
            }
            return
        }
        switch phase {
        case .began:
            if state == 1 { gs_finish_selection(engine, 2) }
            if state != 2 { trace(touch, event) }
            last = point
        case .moved:
            if state == 2 {
                drag(last, point)
                last = point
            } else if state == 1 {
                trace(touch, event)
            }
        case .ended:
            if state == 1 {
                gs_lift_selection(engine)
                reportSelection()
            }
        }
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
        reportLayers()
        reportSelection()
        gs_render(engine)
    }

    func resetView() {
        gs_reset_view(engine)
        gs_render(engine)
    }

    private func fingerPair() -> (centre: CGPoint, spread: CGFloat, angle: CGFloat)? {
        guard fingers.count >= 2 else { return nil }
        let a = fingers[0].location(in: self)
        let b = fingers[1].location(in: self)
        return (
            CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2), hypot(b.x - a.x, b.y - a.y),
            atan2(b.y - a.y, b.x - a.x))
    }

    private func navigate() {
        guard let from = pinch, let to = fingerPair() else { return }
        // Small jitters must not turn a two-finger tap into a move.
        if !navigating {
            let travel =
                hypot(to.centre.x - from.centre.x, to.centre.y - from.centre.y)
                + abs(to.spread - from.spread)
            if travel < 8 { return }
            navigating = true
        }
        var turn = to.angle - from.angle
        if turn > .pi { turn -= 2 * .pi }
        if turn < -.pi { turn += 2 * .pi }
        let s = contentScaleFactor
        gs_navigate(
            engine, Float(from.centre.x * s), Float(from.centre.y * s), Float(to.centre.x * s),
            Float(to.centre.y * s), Float(from.spread > 1 ? to.spread / from.spread : 1),
            Float(turn))
        pinch = to
        gs_render(engine)
    }

    private func lift(_ touches: Set<UITouch>) {
        guard fingers.contains(where: touches.contains) else { return }
        fingers.removeAll(where: touches.contains)
        pinch = fingerPair()
        if fingers.isEmpty && navigating {
            navigating = false
            gs_settle(engine)
            gs_render(engine)
        }
    }

    @objc private func undoTap() { undo(redo: false) }
    @objc private func redoTap() { undo(redo: true) }

    /// Zooms about a point in the view, or about its middle.
    func zoom(by factor: CGFloat, at point: CGPoint? = nil) {
        let p = point ?? CGPoint(x: bounds.midX, y: bounds.midY)
        move(from: p, to: p, zoom: factor)
    }

    private func move(from: CGPoint, to: CGPoint, zoom: CGFloat = 1, turn: CGFloat = 0) {
        // Moving under a stroke in progress would shift it.
        guard drawing == nil else { return }
        let s = contentScaleFactor
        gs_navigate(
            engine, Float(from.x * s), Float(from.y * s), Float(to.x * s), Float(to.y * s),
            Float(zoom), Float(turn))
        gs_render(engine)
    }

    #if targetEnvironment(macCatalyst)
    /// Two fingers on the trackpad or the mouse wheel; with Command held it zooms.
    @objc private func scrolled(_ gesture: UIPanGestureRecognizer) {
        let by = gesture.translation(in: self)
        gesture.setTranslation(.zero, in: self)
        let at = gesture.location(in: self)
        if gesture.modifierFlags.contains(.command) {
            zoom(by: exp(by.y / 200), at: at)
        } else {
            move(from: at, to: CGPoint(x: at.x + by.x, y: at.y + by.y))
        }
    }

    @objc private func pinched(_ gesture: UIPinchGestureRecognizer) {
        zoom(by: gesture.scale, at: gesture.location(in: self))
        gesture.scale = 1
    }

    @objc private func twisted(_ gesture: UIRotationGestureRecognizer) {
        let at = gesture.location(in: self)
        move(from: at, to: at, turn: gesture.rotation)
        gesture.rotation = 0
        if gesture.state == .ended || gesture.state == .cancelled {
            gs_settle(engine)
            gs_render(engine)
        }
    }
    #endif

    // MARK: Touches

    /// 0 with the Pencil upright, 1 with it flat.
    private func tilt(_ touch: UITouch) -> Float {
        guard touch.type == .pencil else { return 0 }
        return Float(max(0, 1 - touch.altitudeAngle / (.pi / 2)))
    }

    private func sample(_ touch: UITouch) -> GsSample {
        let p = touch.preciseLocation(in: self)
        var pressure: Float = -1
        if touch.type == .pencil, touch.maximumPossibleForce > 0 {
            // Full width well before the sensor's limit, which takes a hard press.
            pressure = Float(min(1, touch.force / (touch.maximumPossibleForce * 0.6)))
        }
        return GsSample(
            x: Float(p.x * contentScaleFactor), y: Float(p.y * contentScaleFactor),
            pressure: pressure, tilt: tilt(touch), time_ms: touch.timestamp * 1000)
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
        fingers += touches.filter { $0.type == .direct }
        // A Pencil at work keeps the view still, whatever the palm does.
        if drawing?.type != .pencil, !touches.contains(where: { $0.type == .pencil }),
            let pair = fingerPair()
        {
            if let current = drawing {
                let now = current.location(in: self)
                // A second finger soon after the first means moving, not drawing.
                if hypot(now.x - drawingStart.x, now.y - drawingStart.y) < 20 {
                    gs_cancel_stroke(engine)
                    drawing = nil
                    gs_render(engine)
                }
            }
            if drawing == nil {
                if gs_selection_state(engine) == 1 {
                    gs_finish_selection(engine, 2)
                    gs_render(engine)
                }
                if tool == .crop {
                    cropStart = nil
                    gs_set_crop(engine, false, 0, 0, 0, 0)
                }
                pinch = pair
                return
            }
        }
        // A Pencil arriving ends any pinch: a palm may have started one.
        if touches.contains(where: { $0.type == .pencil }) {
            navigating = false
            pinch = nil
        }
        if navigating { return }
        shifted = false
        if tool == .select || tool == .fill {
            if let touch = touches.first, event?.allTouches?.count == 1 {
                edit(touch, event, .began)
            }
            return
        }
        if tool == .focus {
            if let touch = touches.first, event?.allTouches?.count == 1 {
                (last, tapped) = (touch.location(in: self), true)
            }
            return
        }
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
            } else if hasPencil || fingersMove {
                continue
            }
            if drawing == nil {
                drawing = touch
                drawingStart = touch.location(in: self)
                draw(touch, event)
            }
        }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        if pinch != nil, drawing == nil {
            navigate()
            return
        }
        if navigating { return }
        if tool == .select || tool == .fill {
            if let touch = touches.first, event?.allTouches?.count == 1 {
                edit(touch, event, .moved)
            }
            return
        }
        if tool == .focus {
            if let touch = touches.first {
                let now = touch.location(in: self)
                if hypot(now.x - last.x, now.y - last.y) > 10 { tapped = false }
            }
            return
        }
        if tool == .draw, fingersMove, drawing == nil, focus != .picking, fingers.count == 1,
            let touch = touches.first, touch.type == .direct
        {
            let from = touch.previousLocation(in: self)
            let to = touch.location(in: self)
            let s = contentScaleFactor
            gs_navigate(
                engine, Float(from.x * s), Float(from.y * s), Float(to.x * s), Float(to.y * s), 1, 0)
            shifted = true
            gs_render(engine)
            return
        }
        if tool != .draw, let touch = touches.first {
            if tool == .eyedropper { pick(touch) } else { crop(to: touch) }
            return
        }
        if let touch = drawing, touches.contains(touch) {
            draw(touch, event)
        }
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        let wasNavigating = navigating
        lift(touches)
        if shifted && fingers.isEmpty {
            shifted = false
            gs_settle(engine)
            gs_render(engine)
        }
        if tool == .focus {
            if !wasNavigating, tapped, let touch = touches.first {
                tapped = false
                let p = sample(touch)
                gs_add_focus_point(engine, p.x, p.y, focusRadius, backgroundMode)
                reportInfo()
                gs_render(engine)
            }
            return
        }
        if tool == .select || tool == .fill {
            if !wasNavigating, let touch = touches.first, event?.allTouches?.count == 1 {
                edit(touch, event, .ended)
            }
            return
        }
        guard let touch = drawing, touches.contains(touch) else { return }
        let real = (event?.coalescedTouches(for: touch) ?? [touch]).map(sample)
        gs_draw(engine, real, UInt(real.count))
        gs_end_stroke(engine)
        drawing = nil
        gs_render(engine)
        onStroke?()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        lift(touches)
        if tool == .select && gs_selection_state(engine) == 1 {
            gs_finish_selection(engine, 2)
            gs_render(engine)
        }
        guard let touch = drawing, touches.contains(touch) else { return }
        gs_cancel_stroke(engine)
        drawing = nil
        gs_render(engine)
    }
}

extension CanvasView: UIGestureRecognizerDelegate {
    /// A trackpad pinch usually twists and slides a little too.
    func gestureRecognizer(
        _ a: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith b: UIGestureRecognizer
    ) -> Bool { true }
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
        view.onLayers = { [weak model] layers, active in
            if model?.layers != layers { model?.layers = layers }
            if model?.activeLayer != active { model?.activeLayer = active }
        }
        view.onStroke = { [weak model] in model?.used() }
        view.onCrop = { [weak model] ok in model?.hasCrop = ok }
        view.onSelection = { [weak model] state in
            if model?.selection != state { model?.selection = state }
        }
        return view
    }

    func updateUIView(_ view: CanvasView, context: Context) {
        guard let study = model.study else { return }
        view.setFocusing(
            fingersMove: model.fingersMove, radius: model.focusRadius, mode: model.backgroundMode)
        view.update(
            study: study, settings: model.settings, grid: model.grid, brush: model.brush,
            focus: model.focus, tool: model.tool)
        view.setRealCell(model.project.cellCm, on: model.project)
    }
}
