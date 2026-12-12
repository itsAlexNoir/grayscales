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
    }
}

/// Title, notes, state, time spent and photos of the work in progress.
struct ProjectView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var photos: [URL] = []
    @State private var picked: PhotosPickerItem?

    private var time: String {
        let minutes = Int(model.project.seconds) / 60
        return "\(minutes / 60) h \(minutes % 60) min"
    }

    var body: some View {
        NavigationStack {
            Form {
                TextField("Title", text: $model.project.title)
                TextField("Collection", text: $model.project.collection)
                TextField("Description", text: $model.project.description, axis: .vertical)
                    .lineLimit(2...6)
                Picker("Status", selection: $model.project.status) {
                    ForEach(Project.statuses.indices, id: \.self) { Text(Project.statuses[$0]) }
                }
                Stepper("Time worked: \(time)") {
                    model.project.seconds += 1800
                } onDecrement: {
                    model.project.seconds = max(0, model.project.seconds - 1800)
                }
                Section("Progress photos") {
                    PhotosPicker("Add a photo", selection: $picked, matching: .images)
                    ScrollView(.horizontal) {
                        HStack(alignment: .top, spacing: 12) {
                            ForEach(photos, id: \.self) { url in
                                TimelinePhoto(url: url) {
                                    try? FileManager.default.removeItem(at: url)
                                    photos = Library.timeline(model.study.id)
                                }
                            }
                        }
                    }
                }
            }
            .navigationTitle("Project")
            .toolbar { Button("Done") { dismiss() } }
        }
        .onAppear { photos = Library.timeline(model.study.id) }
        .onChange(of: picked) { _, item in
            Task {
                guard let data = try? await item?.loadTransferable(type: Data.self) else { return }
                await MainActor.run {
                    Library.addToTimeline(data, for: model.study.id)
                    photos = Library.timeline(model.study.id)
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
