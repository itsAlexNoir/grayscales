import AudioToolbox
import SwiftUI

/// A picture made from the reference for working on paper.
struct PaperPicture {
    let image: UIImage
    /// The shares warm and cool, or a sketch's crop in canvas pixels.
    let found: [Float]
}

/// A countdown: paint drying, or a study against the clock.
struct Countdown: Equatable {
    /// Time on a study counts as time worked.
    let study: Bool
    let length: TimeInterval
    let end: Date
}

/// Sizes of paper and canvas in cm, short side first.
private let sheets: [(name: String, short: Double, long: Double)] = [
    ("A5", 14.8, 21), ("A4", 21, 29.7), ("A3", 29.7, 42),
    ("24 × 32 cm", 24, 32), ("30 × 40 cm", 30, 40), ("30 × 30 cm", 30, 30),
]

/// Paper, transfer, composition and timers.
struct StudioView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var tab = Tab.sheet
    @State private var picture: UIImage?
    @State private var sketches: [PaperPicture] = []
    @State private var edges: UIImage?
    @State private var warm: PaperPicture?
    @State private var zoom = 1.0
    @State private var centre = CGPoint(x: 0.5, y: 0.5)
    @State private var pale = false
    @State private var mirrored = false
    @State private var chosen: Int?
    @State private var shared: Shared?

    private enum Tab: Hashable { case sheet, sketches, edges, warm, timer }

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                Picker("Tool", selection: $tab) {
                    Text("Sheet").tag(Tab.sheet)
                    Text("Sketches").tag(Tab.sketches)
                    Text("Edges").tag(Tab.edges)
                    Text("Warm and cool").tag(Tab.warm)
                    Text("Timers").tag(Tab.timer)
                }
                .pickerStyle(.segmented)
                .frame(maxWidth: 620)
                switch tab {
                case .sheet: sheetTab
                case .sketches: sketchTab
                case .edges: edgeTab
                case .warm: warmTab
                case .timer: TimerView(model: model)
                }
            }
            .padding()
            .navigationTitle("Paper and studio")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
        .onAppear {
            picture = model.canvas?.export()
            // Watercolour, in `Medium.all`.
            pale = model.project.medium == 1
        }
        .sharing($shared)
    }

    private var wide: Bool { picture.map { $0.size.width > $0.size.height } ?? false }
    private var area: CGSize? { model.project.drawingArea(wide: wide) }
    /// The shape of the drawing, width over height, or 0 for the picture's own.
    private var aspect: Float { area.map { Float($0.width / $0.height) } ?? 0 }

    // MARK: Sheet

    private var format: Binding<Int> {
        Binding(
            get: {
                let p = model.project
                if p.sheetShort == 0 { return -1 }
                return sheets.firstIndex { $0.short == p.sheetShort && $0.long == p.sheetLong }
                    ?? sheets.count
            },
            set: { index in
                if index < 0 {
                    (model.project.sheetShort, model.project.sheetLong) = (0, 0)
                    model.project.cellCm = 0
                } else if index < sheets.count {
                    (model.project.sheetShort, model.project.sheetLong) =
                        (sheets[index].short, sheets[index].long)
                } else {
                    // Somewhere to start from, unlike any listed size.
                    (model.project.sheetShort, model.project.sheetLong) = (20, 25)
                }
                (zoom, centre) = (1, CGPoint(x: 0.5, y: 0.5))
            })
    }

    private var sheetTab: some View {
        ScrollView {
            VStack(spacing: 12) {
                Picker("Format", selection: format) {
                    Text("No format").tag(-1)
                    ForEach(sheets.indices, id: \.self) { Text(sheets[$0].name).tag($0) }
                    Text("Own size").tag(sheets.count)
                }
                .pickerStyle(.menu)
                if format.wrappedValue == sheets.count {
                    Stepper(
                        "Short side \(model.project.sheetShort, format: .number) cm",
                        value: $model.project.sheetShort, in: 5...200)
                    Stepper(
                        "Long side \(model.project.sheetLong, format: .number) cm",
                        value: $model.project.sheetLong, in: 5...200)
                }
                if let area, let picture {
                    Stepper(
                        "Tape margin \(model.project.tape, format: .number) cm",
                        value: $model.project.tape, in: 0...3, step: 0.5)
                    Text(
                        "Drawing area \(area.width, format: .number) × \(area.height, format: .number) cm"
                    )
                    .font(.callout)
                    cropper(picture, area)
                    Slider(value: $zoom, in: 0.3...1) { Text("Size of the crop") }
                    Button("Crop to a new project") {
                        keep(part(of: picture.size, shape: area.width / area.height))
                    }
                    .buttonStyle(.borderedProminent)
                    Divider()
                    transfer(area)
                } else {
                    Text("Choose the size of your paper or canvas to crop to its shape, to have the grid in centimetres and to print outlines at real size.")
                        .multilineTextAlignment(.center)
                        .foregroundStyle(.secondary)
                }
            }
            .frame(maxWidth: 520)
            .frame(maxWidth: .infinity)
        }
    }

    /// The part of a picture of the drawing's shape, at the size and place chosen.
    private func part(of size: CGSize, shape: Double) -> CGRect {
        let width = min(size.width, size.height * shape) * zoom
        let height = width / shape
        let x = min(max(centre.x * size.width - width / 2, 0), size.width - width)
        let y = min(max(centre.y * size.height - height / 2, 0), size.height - height)
        return CGRect(x: x, y: y, width: width, height: height)
    }

    /// The picture with the part to keep outlined; dragging moves it.
    private func cropper(_ picture: UIImage, _ area: CGSize) -> some View {
        Image(uiImage: picture)
            .resizable()
            .scaledToFit()
            .frame(maxHeight: 380)
            .overlay {
                GeometryReader { frame in
                    let k = frame.size.width / picture.size.width
                    let part = part(of: picture.size, shape: area.width / area.height)
                    Rectangle()
                        .stroke(Color.yellow, lineWidth: 3)
                        .frame(width: part.width * k, height: part.height * k)
                        .position(x: part.midX * k, y: part.midY * k)
                    Color.clear
                        .contentShape(Rectangle())
                        .gesture(
                            DragGesture(minimumDistance: 0).onChanged { drag in
                                centre = CGPoint(
                                    x: min(max(drag.location.x / frame.size.width, 0), 1),
                                    y: min(max(drag.location.y / frame.size.height, 0), 1))
                            })
                }
            }
    }

    /// Makes the part a project of its own, on the same sheet.
    private func keep(_ part: CGRect) {
        let id = Library.newID()
        let sheet = model.project
        guard model.canvas?.cut(part, into: Library.folder(id).path) == true else { return }
        model.open(id)
        model.project.sheetShort = sheet.sheetShort
        model.project.sheetLong = sheet.sheetLong
        model.project.tape = sheet.tape
        model.project.medium = sheet.medium
        model.project.paper = sheet.paper
        dismiss()
    }

    @ViewBuilder
    private func transfer(_ area: CGSize) -> some View {
        let pages = TransferPages(area)
        Text("Outlines at real size: \(pages.columns * pages.rows) pages of A4")
            .font(.headline)
        Toggle("Pale lines, for watercolour", isOn: $pale)
        Toggle("Mirrored, to rub through", isOn: $mirrored)
        Button("Print transfer sheet") {
            guard let lines = model.canvas?.paperPicture(2, pale ? 1 : 0, mirrored ? 1 : 0),
                let url = transferSheet(lines.image, area: area)
            else { return }
            shared = Shared(url: url)
        }
        .buttonStyle(.bordered)
    }

    // MARK: Sketches

    private static let sketchValues = [2, 3, 4, 3]

    private var sketchTab: some View {
        VStack(spacing: 12) {
            LazyVGrid(columns: [GridItem(.flexible()), GridItem(.flexible())], spacing: 12) {
                ForEach(sketches.indices, id: \.self) { i in
                    Button {
                        chosen = i
                    } label: {
                        VStack {
                            Image(uiImage: sketches[i].image).resizable().scaledToFit()
                                .frame(maxHeight: 260)
                                .border(chosen == i ? Color.accentColor : .clear, width: 3)
                            Text("\(Self.sketchValues[i]) values").font(.caption)
                        }
                    }
                    .buttonStyle(.plain)
                }
            }
            HStack {
                Button("Crop to this one") {
                    guard let chosen else { return }
                    let found = sketches[chosen].found.map { Double($0) }
                    keep(CGRect(x: found[0], y: found[1], width: found[2], height: found[3]))
                }
                .buttonStyle(.borderedProminent)
                .disabled(chosen == nil)
                Button("Print the four") {
                    if let url = sketchSheet() { shared = Shared(url: url) }
                }
            }
            Spacer()
        }
        .onAppear {
            guard let canvas = model.canvas else { return }
            sketches = (0..<4).compactMap { canvas.paperPicture(3, UInt32($0), 0, aspect: aspect) }
        }
    }

    /// The four sketches on one A4 page.
    private func sketchSheet() -> URL? {
        let page = CGRect(x: 0, y: 0, width: 595.28, height: 841.89)
        let url = FileManager.default.temporaryDirectory.appending(path: "sketches.pdf")
        let cell = CGSize(width: (page.width - 90) / 2, height: (page.height - 90) / 2)
        let written: Void? = try? UIGraphicsPDFRenderer(bounds: page).writePDF(to: url) { context in
            context.beginPage()
            for (i, sketch) in sketches.enumerated() {
                let size = sketch.image.size
                let k = min(cell.width / size.width, (cell.height - 16) / size.height)
                let origin = CGPoint(
                    x: 30 + CGFloat(i % 2) * (cell.width + 30),
                    y: 30 + CGFloat(i / 2) * (cell.height + 30))
                sketch.image.draw(
                    in: CGRect(
                        origin: origin,
                        size: CGSize(width: size.width * k, height: size.height * k)))
                (String(localized: "\(Self.sketchValues[i]) values") as NSString).draw(
                    at: CGPoint(x: origin.x, y: origin.y + size.height * k + 3),
                    withAttributes: [.font: UIFont.systemFont(ofSize: 10)])
            }
        }
        return written == nil ? nil : url
    }

    // MARK: Edges, warm and cool

    private var edgeTab: some View {
        VStack(spacing: 10) {
            if let edges { Image(uiImage: edges).resizable().scaledToFit() }
            HStack(spacing: 18) {
                key(Color(white: 0.1), "Firm")
                key(.orange, "Soft")
                key(.blue, "Lost")
            }
            Text("Firm: paint on dry paper, or a sharp line. Soft: wet into wet, or smudge. Lost: let the two run together.")
                .font(.caption)
                .foregroundStyle(.secondary)
                .multilineTextAlignment(.center)
        }
        .onAppear { edges = model.canvas?.paperPicture(0, 0, 0)?.image }
    }

    private var warmTab: some View {
        VStack(spacing: 10) {
            if let warm {
                Image(uiImage: warm.image).resizable().scaledToFit()
                HStack(spacing: 18) {
                    key(.orange, "Warm \(Int((warm.found[0] * 100).rounded())) %")
                    key(.blue, "Cool \(Int((warm.found[1] * 100).rounded())) %")
                    key(.gray, "Neutral")
                }
            }
        }
        .onAppear { warm = model.canvas?.paperPicture(1, 0, 0) }
    }

    private func key(_ colour: Color, _ text: LocalizedStringKey) -> some View {
        HStack(spacing: 6) {
            RoundedRectangle(cornerRadius: 3).fill(colour).frame(width: 14, height: 14)
            Text(text).font(.callout)
        }
    }
}

/// How many A4 pages a drawing takes to transfer, and which way round.
private struct TransferPages {
    var columns = 1
    var rows = 1
    var landscape = false

    init(_ area: CGSize) {
        var c: UInt32 = 1
        var r: UInt32 = 1
        gs_transfer_pages(Float(area.width), Float(area.height), &c, &r, &landscape)
        (columns, rows) = (Int(c), Int(r))
    }
}

/// The outlines at real size on A4 pages. Larger drawings overlap by 1 cm
/// from page to page, with crosses to lay one over the next.
private func transferSheet(_ lines: UIImage, area: CGSize) -> URL? {
    let cm = 72 / 2.54
    let margin = 1.0 * cm
    let overlap = 1.0 * cm
    let pages = TransferPages(area)
    let page =
        pages.landscape
        ? CGSize(width: 841.89, height: 595.28) : CGSize(width: 595.28, height: 841.89)
    let inner = CGSize(width: page.width - 2 * margin, height: page.height - 2 * margin)
    let k = min(area.width * cm / lines.size.width, area.height * cm / lines.size.height)
    let drawn = CGSize(width: lines.size.width * k, height: lines.size.height * k)
    let url = FileManager.default.temporaryDirectory.appending(path: "transfer.pdf")
    let renderer = UIGraphicsPDFRenderer(bounds: CGRect(origin: .zero, size: page))
    let written: Void? = try? renderer.writePDF(to: url) { context in
        for row in 0..<pages.rows {
            for column in 0..<pages.columns {
                context.beginPage()
                let origin = CGPoint(
                    x: margin - Double(column) * (inner.width - overlap),
                    y: margin - Double(row) * (inner.height - overlap))
                let cg = context.cgContext
                cg.saveGState()
                cg.clip(to: CGRect(x: margin, y: margin, width: inner.width, height: inner.height))
                lines.draw(in: CGRect(origin: origin, size: drawn))
                // The edge of the whole drawing.
                cg.setStrokeColor(UIColor.lightGray.cgColor)
                cg.setLineWidth(0.5)
                cg.stroke(CGRect(origin: origin, size: drawn))
                cg.restoreGState()
                // Crosses in the middle of each overlap, at the same place in the
                // drawing on both pages.
                cg.setStrokeColor(UIColor.black.cgColor)
                cg.setLineWidth(0.5)
                var across = [Double]()
                var down = [Double]()
                if column > 0 { across.append(margin + overlap / 2) }
                if column + 1 < pages.columns { across.append(margin + inner.width - overlap / 2) }
                if row > 0 { down.append(margin + overlap / 2) }
                if row + 1 < pages.rows { down.append(margin + inner.height - overlap / 2) }
                var marks: [CGPoint] = []
                for part in [0.25, 0.75] {
                    marks += across.map { CGPoint(x: $0, y: page.height * part) }
                    marks += down.map { CGPoint(x: page.width * part, y: $0) }
                }
                for mark in marks {
                    cg.move(to: CGPoint(x: mark.x - 7, y: mark.y))
                    cg.addLine(to: CGPoint(x: mark.x + 7, y: mark.y))
                    cg.move(to: CGPoint(x: mark.x, y: mark.y - 7))
                    cg.addLine(to: CGPoint(x: mark.x, y: mark.y + 7))
                    cg.strokePath()
                }
                let note = String(
                    localized:
                        "Row \(row + 1) of \(pages.rows), column \(column + 1) of \(pages.columns). Print at 100%."
                )
                (note as NSString).draw(
                    at: CGPoint(x: margin, y: page.height - margin + 6),
                    withAttributes: [.font: UIFont.systemFont(ofSize: 8)])
            }
        }
    }
    return written == nil ? nil : url
}

/// "4:05" for what is left of a countdown.
func clock(_ seconds: TimeInterval) -> String {
    let whole = max(0, Int(seconds.rounded(.up)))
    return String(format: "%d:%02d", whole / 60, whole % 60)
}

/// The drying timer and timed studies.
struct TimerView: View {
    @ObservedObject var model: Model

    var body: some View {
        VStack(spacing: 20) {
            if let timer = model.countdown {
                Text(timer.study ? "Study" : "Drying").font(.headline)
                TimelineView(.periodic(from: .now, by: 0.5)) { _ in
                    Text(clock(timer.end.timeIntervalSinceNow))
                        .font(.system(size: 72, weight: .light).monospacedDigit())
                }
                Button("Stop", role: .destructive) { model.stopCountdown() }
                    .buttonStyle(.bordered)
            } else {
                if let notice = model.notice { Text(notice).font(.title2) }
                Text("Timed study").font(.headline)
                minutes([2, 5, 10, 20], study: true)
                Text("The time counts as time worked on this project.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                Text("Drying").font(.headline)
                minutes([2, 5, 10, 20, 30], study: false)
                Text("The sound only plays while the app is open.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Spacer()
        }
        .padding(.top)
    }

    private func minutes(_ choices: [Int], study: Bool) -> some View {
        HStack {
            ForEach(choices, id: \.self) { choice in
                Button("\(choice) min") { model.start(minutes: choice, study: study) }
                    .buttonStyle(.bordered)
            }
        }
    }
}

extension Model {
    func start(minutes: Int, study: Bool) {
        stopCountdown()
        let length = TimeInterval(minutes * 60)
        let timer = Countdown(study: study, length: length, end: Date().addingTimeInterval(length))
        countdown = timer
        countdownTask = Task { @MainActor [weak self] in
            while !Task.isCancelled, timer.end.timeIntervalSinceNow > 0 {
                try? await Task.sleep(for: .seconds(min(1, timer.end.timeIntervalSinceNow)))
            }
            guard !Task.isCancelled, let self else { return }
            stopCountdown()
            AudioServicesPlayAlertSound(1005)
            notice = study ? String(localized: "Time is up.") : String(localized: "The drying time is up.")
        }
    }

    /// Ends the countdown, crediting a timed study with the time it ran.
    func stopCountdown() {
        guard let timer = countdown else { return }
        countdownTask?.cancel()
        countdownTask = nil
        countdown = nil
        if timer.study {
            project.seconds += min(timer.length, max(0, timer.length - timer.end.timeIntervalSinceNow))
        }
    }
}
