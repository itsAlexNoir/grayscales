import PhotosUI
import SwiftUI

/// What the artist notes about a study; kept beside it as `project.json`.
struct Project: Codable, Equatable {
    static let statuses = [
        String(localized: "No status"),
        String(localized: "Idea"),
        String(localized: "In progress"),
        String(localized: "Finished"),
    ]

    var title = ""
    var description = ""
    var status = 0
    /// Time worked on it.
    var seconds = 0.0
    /// The name of the collection it is in, or empty.
    var collection = ""
    /// The step plan goes dark to light, as for opaque paint.
    var darkFirst = false
    /// The steps ticked off, a bit each; dark to light from bit 16.
    var stepsDone = 0
    /// What it is painted or drawn with, an index of `Medium.all`.
    var medium = 0
    /// The tone of toned paper in percent of white, or 0 for white paper.
    var paper = 0
    /// The sheet it is worked on in cm, short side first, or 0 for none; the
    /// margin left for tape; and the side of a grid square, or 0 to count them.
    var sheetShort = 0.0
    var sheetLong = 0.0
    var tape = 0.0
    var cellCm = 0.0
    /// With a medium, the project keeps its own values: their number, how
    /// much they are simplified and the kind of edges. 0 groups until then.
    var groups = 0
    var simplify = 0.0
    var edges = 0

    /// Takes a medium and its usual settings; all stay editable.
    mutating func choose(_ chosen: Int) {
        guard chosen != medium else { return }
        medium = chosen
        let usual = Medium.all[chosen]
        guard usual.groups > 0 else { return }
        (groups, simplify, edges) = (usual.groups, usual.simplify, usual.edges)
        darkFirst = usual.darkFirst
        stepsDone = 0
    }

    init() {}

    // The same file as the Android app writes, so missing keys are allowed.
    init(from decoder: Decoder) throws {
        let values = try decoder.container(keyedBy: CodingKeys.self)
        title = try values.decodeIfPresent(String.self, forKey: .title) ?? ""
        description = try values.decodeIfPresent(String.self, forKey: .description) ?? ""
        let status = try values.decodeIfPresent(Int.self, forKey: .status) ?? 0
        self.status = min(max(status, 0), Self.statuses.count - 1)
        seconds = max(0, try values.decodeIfPresent(Double.self, forKey: .seconds) ?? 0)
        collection = try values.decodeIfPresent(String.self, forKey: .collection) ?? ""
        darkFirst = try values.decodeIfPresent(Bool.self, forKey: .darkFirst) ?? false
        stepsDone = try values.decodeIfPresent(Int.self, forKey: .stepsDone) ?? 0
        let medium = try values.decodeIfPresent(Int.self, forKey: .medium) ?? 0
        self.medium = min(max(medium, 0), Medium.all.count - 1)
        groups = try values.decodeIfPresent(Int.self, forKey: .groups) ?? 0
        simplify = try values.decodeIfPresent(Double.self, forKey: .simplify) ?? 0
        edges = try values.decodeIfPresent(Int.self, forKey: .edges) ?? 0
        let paper = try values.decodeIfPresent(Int.self, forKey: .paper) ?? 0
        self.paper = min(max(paper, 0), 99)
        sheetShort = try values.decodeIfPresent(Double.self, forKey: .sheetShort) ?? 0
        sheetLong = try values.decodeIfPresent(Double.self, forKey: .sheetLong) ?? 0
        tape = try values.decodeIfPresent(Double.self, forKey: .tape) ?? 0
        cellCm = try values.decodeIfPresent(Double.self, forKey: .cellCm) ?? 0
    }

    /// The part of the sheet to draw on in cm, turned the way of a picture
    /// that is wider than tall or not.
    func drawingArea(wide: Bool) -> CGSize? {
        let short = sheetShort - 2 * tape
        let long = sheetLong - 2 * tape
        guard short > 0, long > 0 else { return nil }
        return wide ? CGSize(width: long, height: short) : CGSize(width: short, height: long)
    }
}

/// A way of painting or drawing, with where its values usually start. These are
/// studio rules of thumb, to be corrected with one's own paper and paints.
struct Medium {
    let name: String
    let groups: Int
    let simplify: Double
    /// 0 soft, 1 hard, 2 curved, 3 blocky.
    let edges: Int
    /// Opaque paint is often laid dark first.
    let darkFirst: Bool
    /// What to remember while painting a step.
    let tip: String

    private init(_ name: String, _ groups: Int, _ simplify: Double, _ edges: Int, _ tip: String, darkFirst: Bool = false) {
        (self.name, self.groups, self.simplify, self.edges) = (name, groups, simplify, edges)
        (self.tip, self.darkFirst) = (tip, darkFirst)
    }

    static let all = [
        Medium(String(localized: "Not chosen"), 0, 0, 0, ""),
        Medium(
            String(localized: "Watercolour"), 4, 6, 2,
            String(localized: "Watercolour dries lighter: mix a little darker than the swatch.")),
        Medium(
            String(localized: "Pencil"), 5, 3, 0,
            String(localized: "Build the darks in layers, with light pressure first.")),
        Medium(
            String(localized: "Charcoal"), 3, 10, 0,
            String(localized: "Lay in the large masses first, then lift out the lights.")),
        Medium(
            String(localized: "Acrylic"), 5, 8, 2,
            String(localized: "Acrylic dries darker: mix a little lighter than the swatch."),
            darkFirst: true),
        Medium(
            String(localized: "Alcohol markers"), 4, 6, 2,
            String(localized: "A second coat darkens. The ink bleeds, so stop just short of each edge.")),
        Medium(
            String(localized: "Water-based markers"), 3, 10, 2,
            String(localized: "Use few coats and do not overlap: overlaps streak and tire the paper.")),
    ]
}

/// Title, notes, state, time spent and photos of the work in progress.
struct ProjectView: View {
    let id: String
    @Binding var project: Project
    @Environment(\.dismiss) private var dismiss
    @State private var photos: [URL] = []
    @State private var picked: PhotosPickerItem?

    private var time: String {
        let minutes = Int(project.seconds) / 60
        return "\(minutes / 60) h \(minutes % 60) min"
    }

    var body: some View {
        NavigationStack {
            Form {
                TextField("Title", text: $project.title)
                TextField("Collection", text: $project.collection)
                TextField("Description", text: $project.description, axis: .vertical)
                    .lineLimit(2...6)
                Picker(
                    "Medium",
                    selection: Binding(get: { project.medium }, set: { project.choose($0) })
                ) {
                    ForEach(Medium.all.indices, id: \.self) { Text(Medium.all[$0].name) }
                }
                Picker("Status", selection: $project.status) {
                    ForEach(Project.statuses.indices, id: \.self) { Text(Project.statuses[$0]) }
                }
                Stepper("Time worked: \(time)") {
                    project.seconds += 1800
                } onDecrement: {
                    project.seconds = max(0, project.seconds - 1800)
                }
                Section("Progress photos") {
                    PhotosPicker("Add a photo", selection: $picked, matching: .images)
                    ScrollView(.horizontal) {
                        HStack(alignment: .top, spacing: 12) {
                            ForEach(photos, id: \.self) { url in
                                TimelinePhoto(url: url) {
                                    try? FileManager.default.removeItem(at: url)
                                    photos = Library.timeline(id)
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle("Project")
            .toolbar { Button("Done") { dismiss() } }
        }
        .onAppear { photos = Library.timeline(id) }
        .onChange(of: picked) { _, item in
            Task {
                guard let data = try? await item?.loadTransferable(type: Data.self) else { return }
                await MainActor.run {
                    Library.addToTimeline(data, for: id)
                    photos = Library.timeline(id)
                    picked = nil
                }
            }
        }
    }
}

private struct TimelinePhoto: View {
    let url: URL
    let remove: () -> Void

    private var date: String {
        guard let millis = Double(url.deletingPathExtension().lastPathComponent) else { return "" }
        return Date(timeIntervalSince1970: millis / 1000)
            .formatted(date: .abbreviated, time: .omitted)
    }

    var body: some View {
        VStack {
            if let image = UIImage(contentsOfFile: url.path)?
                .preparingThumbnail(of: CGSize(width: 240, height: 180))
            {
                Image(uiImage: image).resizable().scaledToFit().frame(height: 120)
            }
            Text(date).font(.caption)
            Button("Remove", role: .destructive, action: remove)
                .buttonStyle(.borderless)
                .font(.caption)
        }
    }
}

/// Moving, resizing and turning what has been selected.
struct SelectionPanel: View {
    @ObservedObject var model: Model

    var body: some View {
        VStack(spacing: 10) {
            if model.selection != 2 {
                Text("Draw round what you want to move")
            } else {
                LabeledContent("Size \(Int((model.selectionScale * 100).rounded()))%") {
                    Slider(value: $model.selectionScale, in: 0.1...3)
                }
                LabeledContent("Turn \(Int(model.selectionTurn.rounded()))°") {
                    Slider(value: $model.selectionTurn, in: -180...180)
                }
                HStack {
                    Button("Delete", role: .destructive) { model.canvas?.finishSelection(1) }
                    Spacer()
                    Button("Cancel") { model.canvas?.finishSelection(2) }
                    Spacer()
                    Button("Done") { model.canvas?.finishSelection(0) }
                        .buttonStyle(.borderedProminent)
                }
            }
        }
        .padding(14)
        .frame(maxWidth: 380)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
        .padding()
        .onChange(of: model.selectionScale) { apply() }
        .onChange(of: model.selectionTurn) { apply() }
    }

    private func apply() {
        guard model.selection == 2 else { return }
        model.canvas?.transformSelection(
            scale: model.selectionScale, degrees: model.selectionTurn)
    }
}
