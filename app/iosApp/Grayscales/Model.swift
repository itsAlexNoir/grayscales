import SwiftUI

/// What the controls change. The canvas view reads it and tells the engine.
final class Model: ObservableObject {
    /// Waiting for a tap on a cell, or looking at one.
    enum Focus { case off, picking, focused }

    /// What a touch on the picture does.
    enum Tool { case draw, select, fill, focus, eyedropper, crop }

    /// Asked for from the menu bar, done by the editor.
    enum Command { case png, plan, check, materials, studio }
    @Published var asked: Command?

    /// Where a picture or a backup is being fetched from.
    enum Source { case photos, files, camera, live, backup }
    @Published var picking: Source?
    /// The last one asked for; `picking` is already cleared when a file arrives.
    private(set) var wanted = Source.photos
    /// The next picture goes under the drawing instead of starting a project.
    var replacing = false
    /// The home page is showing.
    @Published var atHome = true
    /// Raised when the list of projects has changed.
    @Published var revision = 0
    /// Something to tell the user.
    @Published var notice: String?

    /// What is done to the selected value group.
    enum SelectMode: Int { case highlight, blink, isolate }

    /// The value scale as the engine has it.
    struct Info: Equatable {
        var cuts: [Int] = []
        var colours: [Color] = []
        var histogram: [Int] = []
    }

    struct Layer: Equatable, Identifiable {
        var id: UInt32
        var visible: Bool
        var opacity: Double
        var blend: UInt32
        var clip: Bool
        var locked: Bool
    }

    struct Pick: Equatable {
        var r, g, b: Int
        var value, group: Int
    }

    @Published var view: UInt32 = 2
    @Published var groups = 3 {
        didSet {
            selected = -1
            record()
        }
    }
    @Published var fitted = true
    @Published var sigma = 3.0 { didSet { record() } }
    @Published var lightness = true
    @Published var outline: UInt32 = 0
    @Published var outlineWidth = 2.0
    @Published var palette: UInt32 = 0
    /// The value group singled out, or -1.
    @Published var selected = -1
    @Published var selectMode = SelectMode.highlight
    @Published var selectionColour = Color(red: 1, green: 0.27, blue: 0.2)
    /// Turned on and off by a timer while blinking.
    @Published var blinkOn = true
    @Published var brightness = 0.0
    @Published var contrast = 1.0
    @Published var saturation = 1.0
    @Published var flip = false
    @Published var tool = Tool.draw {
        didSet {
            picked = nil
            hasCrop = false
            if tool != .draw { focus = .off }
        }
    }
    @Published var info = Info()
    @Published var picked: Pick?
    @Published var hasCrop = false
    @Published var fullScreen = false
    @Published var keepAwake = false
    // Moving the cells lets go of the focused one.
    @Published var gridKind: UInt32 = 0 { didSet { focus = .off } }
    @Published var columns = 3 { didSet { focus = .off } }
    @Published var rows = 3 { didSet { focus = .off } }
    @Published var squares = 6 { didSet { focus = .off } }
    @Published var focus = Focus.off
    @Published var labels = false
    @Published var zoomToCell = true
    @Published var hideOthers = false
    @Published var gridColour = Color(red: 1, green: 0.82, blue: 0)
    @Published var gridOpacity = 1.0
    @Published var gridWidth = 2.0
    @Published var diagonals = false
    @Published var brushSize = 14.0
    @Published var opacity = 1.0
    @Published var colour = Color(red: 0.8, green: 0.16, blue: 0.12)
    @Published var erase = false
    /// 0 ink, 1 pencil, 2 marker, 3 airbrush; each keeps its own size and opacity.
    @Published var kind: UInt32 = 0 {
        didSet {
            guard kind != oldValue else { return }
            tips[Int(oldValue)] = [brushSize, opacity]
            (brushSize, opacity) = (tips[Int(kind)][0], tips[Int(kind)][1])
        }
    }
    private var tips: [[Double]] = [[14, 1], [10, 1], [40, 0.45], [120, 0.8]]
    @Published var pattern: UInt32 = 0
    @Published var smoothing = 0.4
    @Published var curve = 1.0
    @Published var mirrorAcross = false
    @Published var mirrorDown = false
    @Published var straight = false
    /// Colours drawn with, newest first, as 0xRRGGBB.
    @Published var recent: [Int] = []
    /// The drawing's layers, bottom first, as the engine has them.
    @Published var layers: [Layer] = []
    @Published var activeLayer: UInt32 = 0
    @Published var fadeReference = 0.0
    /// 0 soft, 1 hard, 2 curved, 3 blocky.
    @Published var edges: UInt32 = 0 { didSet { record() } }
    /// 1 removes what is around the subject, 2 blurs it.
    @Published var backgroundMode: UInt32 = 2
    @Published var focusRadius = 220.0
    /// Once on, one finger moves the view and only a Pencil draws.
    @Published var fingersMove = false
    /// 0 nothing selected, 1 being outlined, 2 lifted.
    @Published var selection: UInt32 = 0 {
        didSet { if selection != 2 { (selectionScale, selectionTurn) = (1, 0) } }
    }
    @Published var selectionScale = 1.0
    /// Degrees.
    @Published var selectionTurn = 0.0
    @Published var project = Project() {
        didSet {
            if !switching, let study, project != oldValue { Library.save(project, for: study.id) }
            apply()
        }
    }
    /// Set while the project's own values are being put on the controls.
    private var applying = false

    /// A project with a medium brings its own values with it.
    private func apply() {
        guard project.medium > 0, project.groups > 0 else { return }
        applying = true
        defer { applying = false }
        if groups != project.groups { groups = project.groups }
        if sigma != project.simplify { sigma = project.simplify }
        if edges != UInt32(project.edges) { edges = UInt32(project.edges) }
    }

    /// Keeps a change to those values with the project that has them.
    private func record() {
        guard !applying, !switching, study != nil, project.medium > 0 else { return }
        var next = project
        (next.groups, next.simplify, next.edges) = (groups, sigma, Int(edges))
        if next != project { project = next }
    }
    /// Set while another study's details are being read.
    private var switching = false
    private var lastMark: Date?
    /// The project in the editor; none until one is opened.
    @Published var study: Study? {
        didSet {
            focus = .off
            selection = 0
            tool = .draw
            fullScreen = false
            lastMark = nil
            switching = true
            project = study.map { Library.project($0.id) } ?? Project()
            switching = false
        }
    }

    /// Counts the time between marks on the picture, leaving out long breaks.
    private func countTime() {
        // A timed study adds its own time.
        guard countdown?.study != true else { return }
        let now = Date()
        if let lastMark, now.timeIntervalSince(lastMark) < 60 {
            project.seconds += now.timeIntervalSince(lastMark)
        }
        lastMark = now
    }

    weak var canvas: CanvasView?

    @Published var countdown: Countdown?
    var countdownTask: Task<Void, Never>?

    // The controls are remembered; the photo and drawing are the engine's job.
    init() {
        let d = UserDefaults.standard
        func int(_ key: String) -> Int? { d.object(forKey: key) as? Int }
        func number(_ key: String) -> Double? { d.object(forKey: key) as? Double }
        func flag(_ key: String) -> Bool? { d.object(forKey: key) as? Bool }
        func colour(_ key: String) -> Color? {
            int(key).map {
                Color(
                    red: Double($0 >> 16 & 255) / 255, green: Double($0 >> 8 & 255) / 255,
                    blue: Double($0 & 255) / 255)
            }
        }
        view = int("view").map { UInt32($0) } ?? view
        groups = int("groups") ?? groups
        fitted = flag("fitted") ?? fitted
        sigma = number("sigma") ?? sigma
        lightness = flag("lightness") ?? lightness
        outline = int("outline").map { UInt32($0) } ?? outline
        outlineWidth = number("outlineWidth") ?? outlineWidth
        palette = int("palette").map { UInt32($0) } ?? palette
        selectMode = int("selectMode").flatMap(SelectMode.init) ?? selectMode
        selectionColour = colour("selectionColour") ?? selectionColour
        keepAwake = flag("keepAwake") ?? keepAwake
        edges = int("edges").map { UInt32($0) } ?? edges
        fingersMove = flag("fingersMove") ?? fingersMove
        gridKind = int("gridKind").map { UInt32($0) } ?? gridKind
        columns = int("columns") ?? columns
        rows = int("rows") ?? rows
        squares = int("squares") ?? squares
        gridColour = colour("gridColour") ?? gridColour
        gridOpacity = number("gridOpacity") ?? gridOpacity
        gridWidth = number("gridWidth") ?? gridWidth
        diagonals = flag("diagonals") ?? diagonals
        labels = flag("labels") ?? labels
        zoomToCell = flag("zoomToCell") ?? zoomToCell
        hideOthers = flag("hideOthers") ?? hideOthers
        brushSize = number("brushSize") ?? brushSize
        opacity = number("opacity") ?? opacity
        tips = d.object(forKey: "tips") as? [[Double]] ?? tips
        // Set together with the saved size and opacity, which are this brush's.
        let saved = int("kind").map { UInt32($0) } ?? 0
        if saved != 0 {
            let current = (brushSize, opacity)
            kind = saved
            (brushSize, opacity) = current
        }
        pattern = int("pattern").map { UInt32($0) } ?? pattern
        smoothing = number("smoothing") ?? smoothing
        curve = number("curve") ?? curve
        recent = d.object(forKey: "recent") as? [Int] ?? recent
        self.colour = colour("colour") ?? self.colour
    }

    /// Starts a new project from a picture.
    func start(_ photo: Photo) {
        leave()
        let id = Library.newID()
        Library.touch(id)
        study = Study(id: id, photo: photo)
        atHome = false
    }

    /// A picked picture: a new project, or a new reference for this one.
    func use(_ photo: Photo) {
        if replacing {
            replacing = false
            canvas?.replaceReference(photo)
        } else {
            start(photo)
        }
    }

    func pick(_ source: Source, replacing: Bool = false) {
        self.replacing = replacing
        wanted = source
        picking = source
    }

    func open(_ id: String) {
        Library.touch(id)
        if id != study?.id {
            leave()
            study = Study(id: id)
        }
        atHome = false
    }

    /// Finishes with what is on the canvas, so that it is on disk.
    private func leave() {
        if countdown?.study == true { stopCountdown() }
        canvas?.settle()
    }

    func goHome() {
        leave()
        save()
        tool = .draw
        fullScreen = false
        atHome = true
    }

    func delete(_ id: String) {
        if id == study?.id {
            // Closed first, or saving would bring the folder back.
            canvas?.close()
            study = nil
        }
        Library.delete(id)
        revision += 1
    }

    /// Every project in one file.
    func backup() -> URL? {
        canvas?.settle()
        let url = FileManager.default.temporaryDirectory.appending(path: "grayscales-backup.gsb")
        return gs_backup(nil, Library.studies, url.path) >= 0 ? url : nil
    }

    func restore(_ url: URL) {
        notice =
            switch gs_restore(url.path, Library.studies) {
            case -1: String(localized: "That file is not a whole backup")
            case 0: String(localized: "Everything in it is here already")
            case let count: String(localized: "Projects restored: \(count)")
            }
        revision += 1
    }

    func save() {
        func rgb(_ colour: Color) -> Int {
            let c = Self.bytes(colour)
            return Int(c.0) << 16 | Int(c.1) << 8 | Int(c.2)
        }
        let values: [String: Any] = [
            "edges": Int(edges), "fingersMove": fingersMove,
            "view": Int(view), "groups": groups, "fitted": fitted, "sigma": sigma,
            "lightness": lightness, "outline": Int(outline), "outlineWidth": outlineWidth,
            "palette": Int(palette), "selectMode": selectMode.rawValue,
            "selectionColour": rgb(selectionColour), "keepAwake": keepAwake,
            "gridKind": Int(gridKind),
            "columns": columns, "rows": rows, "squares": squares,
            "gridColour": rgb(gridColour), "gridOpacity": gridOpacity, "gridWidth": gridWidth,
            "diagonals": diagonals, "labels": labels, "zoomToCell": zoomToCell,
            "hideOthers": hideOthers, "brushSize": brushSize, "opacity": opacity,
            "colour": rgb(colour), "kind": Int(kind), "tips": tips,
            "pattern": Int(pattern), "smoothing": smoothing, "curve": curve, "recent": recent,
        ]
        for (key, value) in values { UserDefaults.standard.set(value, forKey: key) }
    }

    var settings: GsSettings {
        let c = Self.bytes(selectionColour)
        let shown = selectMode != .blink || blinkOn
        return GsSettings(
            view: view, groups: UInt32(groups), fitted: fitted, sigma: Float(sigma),
            lightness: lightness, outline: outline, outline_width: Float(outlineWidth),
            palette: palette, selected: Int32(shown ? selected : -1),
            isolate: selectMode == .isolate, r: c.0, g: c.1, b: c.2,
            brightness: Float(brightness), contrast: Float(contrast),
            saturation: Float(saturation), flip: flip,
            fade_reference: Float(fadeReference), edges: edges)
    }

    /// Singles out a value group, or lets it go.
    func select(_ group: Int) {
        selected = selected == group ? -1 : group
        blinkOn = true
        if selected >= 0 { view = 2 }
    }

    var grid: GsGrid {
        let c = Self.bytes(gridColour)
        return GsGrid(
            kind: gridKind, cols: UInt32(columns), rows: UInt32(rows), squares: UInt32(squares),
            r: c.0, g: c.1, b: c.2, opacity: Float(gridOpacity), width: Float(gridWidth),
            diagonals: diagonals, labels: labels, zoom: zoomToCell, hide: hideOthers)
    }

    var brush: GsBrush {
        let c = Self.bytes(colour)
        return GsBrush(
            size: Float(brushSize), opacity: Float(opacity),
            r: c.0, g: c.1, b: c.2, erase: erase, kind: kind, pattern: pattern,
            smoothing: Float(smoothing), curve: Float(curve), mirror_x: mirrorAcross,
            mirror_y: mirrorDown, straight: straight)
    }

    /// Remembers the colour just drawn with.
    func used() {
        countTime()
        guard !erase else { return }
        let c = Self.bytes(colour)
        let value = Int(c.0) << 16 | Int(c.1) << 8 | Int(c.2)
        if recent.first == value { return }
        recent = Array(([value] + recent.filter { $0 != value }).prefix(8))
    }

    private static func bytes(_ colour: Color) -> (UInt8, UInt8, UInt8) {
        var r: CGFloat = 0, g: CGFloat = 0, b: CGFloat = 0, a: CGFloat = 0
        UIColor(colour).getRed(&r, green: &g, blue: &b, alpha: &a)
        let byte = { (v: CGFloat) in UInt8((min(max(v, 0), 1) * 255).rounded()) }
        return (byte(r), byte(g), byte(b))
    }
}

/// The study on screen. `photo` is set only when it is new.
struct Study: Equatable {
    let id: String
    var photo: Photo?
}

/// A picked photo as the engine wants it: upright RGBA8.
struct Photo: Equatable {
    let id = UUID()
    let width: Int
    let height: Int
    let rgba: [UInt8]

    static func == (a: Photo, b: Photo) -> Bool { a.id == b.id }

    private init(width: Int, height: Int, rgba: [UInt8]) {
        self.width = width
        self.height = height
        self.rgba = rgba
    }

    /// White paper the size of the iPad Air's screen.
    static var blank: Photo? {
        Photo(width: 2224, height: 1668, rgba: [UInt8](repeating: 255, count: 2224 * 1668 * 4))
    }

    /// Scaled down to fit the iPad Air's screen, in either orientation.
    init?(data: Data) {
        guard let image = UIImage(data: data) else { return nil }
        self.init(image: image)
    }

    init?(image: UIImage) {
        let w = image.size.width * image.scale
        let h = image.size.height * image.scale
        let k = min(1, 2224 / max(w, h), 1668 / min(w, h))
        let size = CGSize(width: max(1, (w * k).rounded()), height: max(1, (h * k).rounded()))
        width = Int(size.width)
        height = Int(size.height)

        var pixels = [UInt8](repeating: 255, count: width * height * 4)
        let drawn = pixels.withUnsafeMutableBytes { buffer -> Bool in
            guard
                let context = CGContext(
                    data: buffer.baseAddress, width: Int(size.width), height: Int(size.height),
                    bitsPerComponent: 8, bytesPerRow: Int(size.width) * 4,
                    space: CGColorSpace(name: CGColorSpace.sRGB)!,
                    bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
            else { return false }
            // UIKit draws with the origin at the top and applies the photo's orientation.
            context.translateBy(x: 0, y: size.height)
            context.scaleBy(x: 1, y: -1)
            UIGraphicsPushContext(context)
            image.draw(in: CGRect(origin: .zero, size: size))
            UIGraphicsPopContext()
            return true
        }
        guard drawn else { return nil }
        rgba = pixels
    }
}
