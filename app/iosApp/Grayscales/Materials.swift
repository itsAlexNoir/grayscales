import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// One marker, pencil or paint. Markers may have a colour for each coat.
struct Swatch: Codable, Equatable, Identifiable {
    var id = UUID()
    var name: String
    /// "rrggbb", one coat first.
    var colours: [String]

    private enum CodingKeys: String, CodingKey { case name, colours }
}

/// A set of the artist's own materials; a file of its own, the same on Android.
struct MaterialSet: Codable, Equatable, Identifiable {
    /// The file's name, not written in it.
    var id = Library.newID()
    var name: String
    /// 0 markers, 1 pencils or charcoal, 2 opaque paint, 3 watercolour.
    var kind: Int
    var swatches: [Swatch] = []

    private enum CodingKeys: String, CodingKey { case name, kind, swatches }

    static let kinds = [
        String(localized: "Markers"),
        String(localized: "Pencils and charcoal"),
        String(localized: "Opaque paint"),
        String(localized: "Watercolour"),
    ]

    var isPaint: Bool { kind >= 2 }

    /// The colours as the engine takes them, with the swatch of each.
    func candidates(coats: Bool = true) -> (colours: [UInt8], swatches: [UInt32]) {
        var colours: [UInt8] = []
        var owners: [UInt32] = []
        for (i, swatch) in swatches.enumerated() {
            for colour in swatch.colours.prefix(coats && kind == 0 ? 3 : 1) {
                let (r, g, b) = rgb(colour)
                colours += [r, g, b]
                owners.append(UInt32(i))
            }
        }
        return (colours, owners)
    }
}

private func rgb(_ hex: String) -> (UInt8, UInt8, UInt8) {
    let n = UInt32(hex, radix: 16) ?? 0
    return (UInt8(n >> 16 & 255), UInt8(n >> 8 & 255), UInt8(n & 255))
}

private func colour(_ hex: String) -> Color {
    let (r, g, b) = rgb(hex)
    return Color(red: Double(r) / 255, green: Double(g) / 255, blue: Double(b) / 255)
}

extension Library {
    /// Beside the studies, so that backups carry the sets.
    private static var setsFolder: URL { URL(filePath: studies).appending(path: "0") }

    static func sets() -> [MaterialSet] {
        let files = (try? FileManager.default.contentsOfDirectory(
            at: setsFolder, includingPropertiesForKeys: nil)) ?? []
        return files.filter { $0.pathExtension == "set" }
            .compactMap { url in
                guard let data = try? Data(contentsOf: url),
                    var set = try? JSONDecoder().decode(MaterialSet.self, from: data)
                else { return nil }
                set.id = url.deletingPathExtension().lastPathComponent
                return set
            }
            .sorted { $0.id < $1.id }
    }

    static func save(_ set: MaterialSet) {
        try? FileManager.default.createDirectory(at: setsFolder, withIntermediateDirectories: true)
        try? JSONEncoder().encode(set)
            .write(to: setsFolder.appending(path: "\(set.id).set"), options: .atomic)
    }

    static func deleteSet(_ id: String) {
        try? FileManager.default.removeItem(at: setsFolder.appending(path: "\(id).set"))
    }
}

/// What a picture takes from a set and what it lacks, as the engine reports it.
struct SetReport: Decodable {
    struct Used: Decodable {
        /// -1 is the bare paper.
        let swatch, candidate: Int
        let colour: String
        let share: Double
        /// The value groups it appears in, a bit each.
        let values: Int
    }
    struct Gap: Decodable {
        let colour: String
        let share: Double
        /// 0 darker, 1 lighter, 2 more colourful, 3 another hue.
        let why: Int
    }
    struct Grade: Decodable {
        let tone, swatch, candidate: Int
    }
    let values: Int
    let used: [Used]
    let gaps: [Gap]
    let scale: [Grade]
}

/// How to mix a colour.
struct Mix: Decodable {
    /// Swatch and parts; swatch -1 is water.
    let parts: [[Int]]
    let colour: String
    /// Whether that is near enough.
    let close: Bool
    let cooler, darker, duller: Int?

    init?(_ set: MaterialSet, water: Int, target: (UInt8, UInt8, UInt8)) {
        let paints = set.candidates(coats: false)
        var text = [UInt8](repeating: 0, count: 4096)
        guard
            gs_mix(
                paints.colours, paints.swatches, UInt32(paints.swatches.count), Int32(water),
                target.0, target.1, target.2, &text, UInt32(text.count)),
            let found = try? JSONDecoder().decode(
                Mix.self, from: Data(text.prefix { $0 != 0 }))
        else { return nil }
        self = found
    }
}

/// The reference seen through a set.
struct Seen {
    let reference, redrawn: UIImage
    /// Their pixels, to read the colour under a tap.
    let referencePixels, redrawnPixels: [UInt8]
    let width, height: Int
    let report: SetReport
}

/// Ways to fetch a photo of a swatch card or a sheet.
struct PhotoButtons: View {
    let use: (Photo) -> Void
    @State private var picked: PhotosPickerItem?
    @State private var picking = false
    @State private var choosingFile = false
    @State private var taking = false

    var body: some View {
        VStack(spacing: 12) {
            #if !targetEnvironment(macCatalyst)
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button("Take a photo", systemImage: "camera") { taking = true }
                    .buttonStyle(.borderedProminent)
            }
            #endif
            Button("Photos", systemImage: "photo") { picking = true }
                .buttonStyle(.bordered)
            Button("Files", systemImage: "folder") { choosingFile = true }
                .buttonStyle(.bordered)
        }
        .photosPicker(isPresented: $picking, selection: $picked, matching: .images)
        .onChange(of: picked) {
            guard let item = picked else { return }
            picked = nil
            Task {
                if let data = try? await item.loadTransferable(type: Data.self),
                    let photo = Photo(data: data)
                {
                    await MainActor.run { use(photo) }
                }
            }
        }
        .fileImporter(isPresented: $choosingFile, allowedContentTypes: [.image]) { result in
            guard let url = try? result.get() else { return }
            let scoped = url.startAccessingSecurityScopedResource()
            defer { if scoped { url.stopAccessingSecurityScopedResource() } }
            if let data = try? Data(contentsOf: url), let photo = Photo(data: data) { use(photo) }
        }
        .fullScreenCover(isPresented: $taking) {
            CameraPicker { image in
                if let photo = Photo(image: image) { use(photo) }
            }
            .ignoresSafeArea()
        }
    }
}

/// A picture that reports where it was tapped, as shares of its size.
private struct TappedImage: View {
    let image: UIImage
    var marks: [CGPoint] = []
    let tap: (CGPoint) -> Void

    var body: some View {
        Image(uiImage: image).resizable().scaledToFit()
            .overlay {
                GeometryReader { space in
                    ZStack(alignment: .topLeading) {
                        Color.clear.contentShape(Rectangle())
                            .onTapGesture { at in
                                tap(
                                    CGPoint(
                                        x: at.x / space.size.width, y: at.y / space.size.height))
                            }
                        ForEach(marks.indices, id: \.self) { i in
                            Circle().stroke(.yellow, lineWidth: 3)
                                .frame(width: 18, height: 18)
                                .position(
                                    x: marks[i].x * space.size.width,
                                    y: marks[i].y * space.size.height)
                                .allowsHitTesting(false)
                        }
                    }
                }
            }
    }
}

private struct Chip: View {
    let hex: String

    var body: some View {
        RoundedRectangle(cornerRadius: 4).fill(colour(hex))
            .stroke(.secondary)
            .frame(width: 28, height: 28)
            .accessibilityHidden(true)
    }
}

/// The artist's sets, and the picture seen through each.
struct MaterialsView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var sets: [MaterialSet] = []
    @State private var path: [String] = []

    var body: some View {
        NavigationStack(path: $path) {
            List {
                if sets.isEmpty {
                    Text(
                        "Paint or draw a swatch of each of your markers, pencils or paints on your own paper, then add them here from a photo."
                    )
                }
                ForEach(sets) { set in
                    NavigationLink(value: set.id) {
                        VStack(alignment: .leading) {
                            Text(set.name)
                            HStack(spacing: 3) {
                                ForEach(set.swatches.prefix(16)) { swatch in
                                    Rectangle().fill(colour(swatch.colours.first ?? ""))
                                        .frame(width: 12, height: 12)
                                }
                            }
                            .accessibilityHidden(true)
                        }
                    }
                    .contextMenu {
                        Button("Delete set", role: .destructive) { delete(set.id) }
                    }
                }
                .onDelete { $0.map { sets[$0].id }.forEach(delete) }
                Menu("New set", systemImage: "plus") {
                    ForEach(MaterialSet.kinds.indices, id: \.self) { kind in
                        Button(MaterialSet.kinds[kind]) {
                            let set = MaterialSet(name: MaterialSet.kinds[kind], kind: kind)
                            Library.save(set)
                            sets = Library.sets()
                            path = [set.id]
                        }
                    }
                }
            }
            .navigationTitle("My materials")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Done") { dismiss() }
                }
            }
            .navigationDestination(for: String.self) { id in
                if let i = sets.firstIndex(where: { $0.id == id }) {
                    SetView(
                        model: model,
                        set: Binding(
                            get: { sets.indices.contains(i) ? sets[i] : MaterialSet(name: "", kind: 0) },
                            set: { new in
                                guard sets.indices.contains(i) else { return }
                                sets[i] = new
                                Library.save(new)
                            }))
                }
            }
        }
        .onAppear { sets = Library.sets() }
    }

    private func delete(_ id: String) {
        Library.deleteSet(id)
        sets = Library.sets()
    }
}

private struct SetView: View {
    @ObservedObject var model: Model
    @Binding var set: MaterialSet
    @State private var adding = false

    var body: some View {
        Form {
            TextField("Name", text: $set.name)
            Picker("Kind", selection: $set.kind) {
                ForEach(MaterialSet.kinds.indices, id: \.self) { Text(MaterialSet.kinds[$0]) }
            }
            NavigationLink("See this picture with the set") {
                SetPictureView(model: model, set: set)
            }
            .disabled(set.swatches.isEmpty)
            Section("Swatches") {
                ForEach($set.swatches) { $swatch in
                    HStack {
                        ForEach(swatch.colours.indices, id: \.self) { Chip(hex: swatch.colours[$0]) }
                        TextField("Name", text: $swatch.name)
                        Button("Remove", systemImage: "trash", role: .destructive) {
                            set.swatches.removeAll { $0.id == swatch.id }
                        }
                        .labelStyle(.iconOnly)
                        .buttonStyle(.borderless)
                    }
                }
                Button("Add from a photo", systemImage: "photo.badge.plus") { adding = true }
            }
        }
        .navigationTitle(set.name)
        .sheet(isPresented: $adding) { SwatchPickerView(set: $set) }
    }
}

/// Tap the white paper, then each swatch of a photographed card.
private struct SwatchPickerView: View {
    @Binding var set: MaterialSet
    @Environment(\.dismiss) private var dismiss
    @State private var photo: (image: UIImage, data: Photo)?
    @State private var white: CGPoint?
    @State private var skipped = false
    @State private var coat = false
    @State private var marks: [CGPoint] = []

    var body: some View {
        NavigationStack {
            VStack(spacing: 12) {
                if let photo {
                    if white == nil && !skipped {
                        Text("First tap the white paper, to correct the colours.")
                        Button("There is no white paper in the photo") { skipped = true }
                    } else {
                        Text("Tap the middle of each swatch.")
                        if set.kind == 0 && !set.swatches.isEmpty {
                            Picker("Tap adds", selection: $coat) {
                                Text("A new marker").tag(false)
                                Text("One more coat of the last").tag(true)
                            }
                            .pickerStyle(.segmented)
                        }
                    }
                    TappedImage(image: photo.image, marks: marks) { at in
                        tapped(at, photo.data)
                    }
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    ScrollView(.horizontal) {
                        HStack {
                            ForEach(set.swatches) { swatch in
                                VStack(spacing: 2) {
                                    ForEach(swatch.colours.indices, id: \.self) {
                                        Chip(hex: swatch.colours[$0])
                                    }
                                    Text(swatch.name).font(.caption)
                                }
                            }
                        }
                    }
                } else {
                    Text("Photograph your swatch card, with some white paper showing.")
                        .multilineTextAlignment(.center)
                    PhotoButtons { read in
                        if let image = Library.image(
                            read.rgba, width: read.width, height: read.height)
                        {
                            photo = (image, read)
                        }
                    }
                }
            }
            .padding()
            .navigationTitle("Add swatches")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) { Button("Done") { dismiss() } }
            }
        }
    }

    private func tapped(_ at: CGPoint, _ photo: Photo) {
        let point = CGPoint(x: at.x * CGFloat(photo.width), y: at.y * CGFloat(photo.height))
        if white == nil && !skipped {
            white = point
            marks.append(at)
            return
        }
        var found = [UInt8](repeating: 0, count: 3)
        gs_swatch_colour(
            photo.rgba, UInt32(photo.width), UInt32(photo.height), Float(point.x), Float(point.y),
            Float(white?.x ?? -1), Float(white?.y ?? -1), &found)
        let hex = String(format: "%02x%02x%02x", found[0], found[1], found[2])
        marks.append(at)
        if coat && set.kind == 0, let last = set.swatches.indices.last {
            if set.swatches[last].colours.count < 3 { set.swatches[last].colours.append(hex) }
        } else {
            let name = String(localized: "Swatch \(set.swatches.count + 1)")
            set.swatches.append(Swatch(name: name, colours: [hex]))
        }
    }
}

/// The reference redrawn with a set: what to use, and what is out of reach.
private struct SetPictureView: View {
    @ObservedObject var model: Model
    let set: MaterialSet
    @State private var limit = 0
    @State private var bare = true
    @State private var seen: Seen?
    @State private var showingReference = false
    /// The colour tapped, and what the set has there.
    @State private var tapped: (target: (UInt8, UInt8, UInt8), used: (UInt8, UInt8, UInt8))?
    @State private var mix: Mix?

    private var paper: Int { model.project.paper == 0 ? 100 : model.project.paper }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 14) {
                Picker("Use at most", selection: $limit) {
                    Text("All").tag(0)
                    ForEach([3, 6, 12], id: \.self) { Text("\($0)").tag($0) }
                }
                .pickerStyle(.segmented)
                Toggle("The paper may stay bare", isOn: $bare)
                if let seen {
                    picture(seen)
                    details(seen.report)
                } else {
                    Text("There is nothing to show yet: add swatches to the set.")
                }
            }
            .padding()
            .frame(maxWidth: 700)
            .frame(maxWidth: .infinity)
        }
        .navigationTitle(set.name)
        .onAppear {
            bare = set.kind != 2
            load()
        }
        .onChange(of: limit) { load() }
        .onChange(of: bare) { load() }
    }

    private func load() {
        model.canvas?.use(model.settings)
        seen = model.canvas?.materials(set, paper: bare ? paper : -1, limit: limit)
        (tapped, mix) = (nil, nil)
    }

    @ViewBuilder private func picture(_ seen: Seen) -> some View {
        Picker("Show", selection: $showingReference) {
            Text("With this set").tag(false)
            Text("Reference").tag(true)
        }
        .pickerStyle(.segmented)
        TappedImage(image: showingReference ? seen.reference : seen.redrawn) { at in
            let x = min(max(Int(at.x * CGFloat(seen.width)), 0), seen.width - 1)
            let y = min(max(Int(at.y * CGFloat(seen.height)), 0), seen.height - 1)
            let i = (y * seen.width + x) * 4
            let read = { (p: [UInt8]) in (p[i], p[i + 1], p[i + 2]) }
            let target = read(seen.referencePixels)
            tapped = (target, read(seen.redrawnPixels))
            mix = set.isPaint ? Mix(set, water: set.kind == 3 ? paper : -1, target: target) : nil
        }
        .frame(maxHeight: 420)
        .frame(maxWidth: .infinity)
        if let tapped {
            let target = String(format: "%02x%02x%02x", tapped.target.0, tapped.target.1, tapped.target.2)
            HStack {
                Chip(hex: target)
                Image(systemName: "arrow.right").accessibilityHidden(true)
                if let mix {
                    Chip(hex: mix.colour)
                    Text(recipe(mix))
                } else {
                    let used = String(format: "%02x%02x%02x", tapped.used.0, tapped.used.1, tapped.used.2)
                    Chip(hex: used)
                    Text(seen.report.used.first { $0.colour == used }.map(name) ?? "")
                }
            }
            if let mix {
                VStack(alignment: .leading, spacing: 2) {
                    if !mix.close { Text("Your paints cannot mix this closely.").bold() }
                    if let s = mix.cooler { Text("Too warm? Add a touch of \(swatchName(s)).") }
                    if let s = mix.darker { Text("Too light? Add a touch of \(swatchName(s)).") }
                    if let s = mix.duller { Text("Too strong? Add a touch of \(swatchName(s)).") }
                    Text("A first guess: paint a test swatch before using it.")
                        .foregroundStyle(.secondary)
                }
                .font(.footnote)
            }
        } else {
            Text(set.isPaint ? "Tap the picture for how to mix a colour." : "Tap the picture to see which to use there.")
                .font(.footnote).foregroundStyle(.secondary)
        }
    }

    private func swatchName(_ swatch: Int) -> String {
        if swatch < 0 {
            return set.kind == 3 ? String(localized: "water") : String(localized: "Bare paper")
        }
        return set.swatches.indices.contains(swatch) ? set.swatches[swatch].name : ""
    }

    private func recipe(_ mix: Mix) -> String {
        mix.parts.map { "\($0[1]) × \(swatchName($0[0]))" }.joined(separator: " + ")
    }

    /// The swatch's name, with the number of coats when it is more than one.
    private func name(_ used: SetReport.Used) -> String {
        if used.swatch < 0 { return String(localized: "Bare paper") }
        let base = swatchName(used.swatch)
        let owners = set.candidates().swatches
        let coats = owners.prefix(max(used.candidate, 0)).filter { $0 == UInt32(used.swatch) }.count + 1
        return coats > 1 ? String(localized: "\(base), \(coats) coats") : base
    }

    private func values(_ bits: Int) -> String {
        (0..<31).filter { bits & (1 << $0) != 0 }.map { String($0 + 1) }.joined(separator: ", ")
    }

    private func percent(_ share: Double) -> String {
        share.formatted(.percent.precision(.fractionLength(0)))
    }

    private func why(_ reason: Int) -> String {
        switch reason {
        case 0: String(localized: "needs something darker")
        case 1: String(localized: "needs something lighter")
        case 2: String(localized: "needs a stronger colour")
        case 4: String(localized: "needs something paler or greyer")
        default: String(localized: "needs another hue")
        }
    }

    @ViewBuilder private func details(_ report: SetReport) -> some View {
        if !report.scale.isEmpty {
            Text("Scale: one for each value").font(.headline)
            ForEach(report.scale.indices, id: \.self) { i in
                let grade = report.scale[i]
                HStack {
                    Chip(hex: String(format: "%02x%02x%02x", grade.tone, grade.tone, grade.tone))
                    Text("Value \(i + 1)")
                    Spacer()
                    Text(swatchName(grade.swatch))
                }
            }
        }
        Text("Which to use").font(.headline)
        ForEach(report.used.indices, id: \.self) { i in
            let used = report.used[i]
            HStack {
                Chip(hex: used.colour)
                VStack(alignment: .leading) {
                    Text(name(used))
                    Text("Values \(values(used.values))").font(.caption).foregroundStyle(.secondary)
                }
                Spacer()
                Text(percent(used.share)).monospacedDigit()
            }
        }
        Text("Out of reach").font(.headline)
        if report.gaps.isEmpty {
            Text("Nothing: the set reaches every colour of the picture.")
        }
        ForEach(report.gaps.indices, id: \.self) { i in
            let gap = report.gaps[i]
            HStack {
                Chip(hex: gap.colour)
                Text(why(gap.why))
                Spacer()
                Text(percent(gap.share)).monospacedDigit()
            }
        }
    }
}
