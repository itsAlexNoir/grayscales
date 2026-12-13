import SwiftUI

/// The colours of the app icon. The home page is always dark, so the pictures
/// stand out and the launch screen leads into it.
private enum Ink {
    static let ground = Color(red: 0x2B / 255, green: 0x24 / 255, blue: 0x20 / 255)
    static let raised = Color(red: 0x3A / 255, green: 0x31 / 255, blue: 0x2B / 255)
    static let text = Color(red: 0xED / 255, green: 0xE8 / 255, blue: 0xDE / 255)
    static let soft = Color(red: 0xBD / 255, green: 0xB7 / 255, blue: 0xAD / 255)
    static let wood = Color(red: 0xD0 / 255, green: 0x93 / 255, blue: 0x5A / 255)
    static let onWood = Color(red: 0x1D / 255, green: 0x15 / 255, blue: 0x12 / 255)
}

/// What a project is called on screen when it has no title: the day it began.
private func name(of id: String, _ project: Project) -> String {
    let title = project.title.trimmingCharacters(in: .whitespaces)
    if !title.isEmpty { return title }
    guard let millis = Double(id) else { return String(localized: "Untitled") }
    return Date(timeIntervalSince1970: millis / 1000)
        .formatted(date: .abbreviated, time: .shortened)
}

private func day(_ date: Date?) -> String {
    guard let date else { return "" }
    if Calendar.current.isDateInToday(date) { return String(localized: "Today") }
    if Calendar.current.isDateInYesterday(date) { return String(localized: "Yesterday") }
    return date.formatted(.dateTime.day().month(.abbreviated))
}

/// Where the app opens: the last project large, ways to start one, and the rest.
struct HomeView: View {
    @ObservedObject var model: Model
    @State private var ids: [String] = []
    /// Read once per visit, not for every redraw.
    @State private var projects: [String: Project] = [:]
    @State private var deleting: String?
    @State private var detailed: Detailed?
    /// The collection being shown; nil shows everything.
    @State private var shown: String?
    @State private var backup: Shared?

    private struct Detailed: Identifiable { let id: String }

    private func project(_ id: String) -> Project { projects[id] ?? Project() }

    private func collection(of id: String) -> String {
        project(id).collection.trimmingCharacters(in: .whitespaces)
    }

    private var collections: [String] {
        Set(ids.map(collection).filter { !$0.isEmpty }).sorted()
    }

    private var others: [String] {
        let rest = Array(ids.dropFirst())
        guard let shown, collections.contains(shown) else { return rest }
        return ids.filter { collection(of: $0) == shown }
    }

    private func reload() {
        ids = Library.recent()
        projects = Dictionary(uniqueKeysWithValues: ids.map { ($0, Library.project($0)) })
    }

    var body: some View {
        GeometryReader { space in
            let wide = space.size.width >= 700
            ScrollView {
                VStack(alignment: .leading, spacing: 24) {
                    header
                    if let first = ids.first {
                        if wide {
                            HStack(alignment: .top, spacing: 20) {
                                hero(first).frame(maxWidth: .infinity)
                                newProject(large: true)
                                    .frame(width: min(320, space.size.width * 0.32))
                            }
                            .fixedSize(horizontal: false, vertical: true)
                        } else {
                            hero(first)
                            newProject(large: false)
                        }
                    } else {
                        welcome(wide: wide)
                    }
                    if ids.count > 1 { grid(narrow: !wide) }
                }
                .frame(maxWidth: 1100)
                .padding(wide ? 32 : 16)
                .frame(maxWidth: .infinity)
            }
        }
        .background(Ink.ground.ignoresSafeArea())
        .foregroundStyle(Ink.text)
        .tint(Ink.wood)
        .environment(\.colorScheme, .dark)
        .onAppear { reload() }
        .onChange(of: model.revision) { reload() }
        .sharing($backup)
        .sheet(item: $detailed, onDismiss: { model.revision += 1 }) { item in
            DetailsView(model: model, id: item.id)
        }
        .confirmationDialog(
            "Delete this project and its drawing?",
            isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
            titleVisibility: .visible, presenting: deleting
        ) { id in
            Button("Delete", role: .destructive) { model.delete(id) }
        }
    }

    private var header: some View {
        HStack {
            Text(verbatim: "Grayscales").font(.title.bold())
            Spacer()
            Menu("Backup") {
                Button("Back up all", systemImage: "square.and.arrow.up") {
                    if let url = model.backup() {
                        backup = Shared(url: url)
                    } else {
                        model.notice = String(localized: "The backup could not be written")
                    }
                }
                Button("Restore…", systemImage: "square.and.arrow.down") { model.pick(.backup) }
            }
            .foregroundStyle(Ink.soft)
        }
    }

    // MARK: The last project

    private func hero(_ id: String) -> some View {
        let project = project(id)
        return ZStack(alignment: .bottom) {
            SplitPicture(id: id) { model.open(id) }
            HStack(alignment: .bottom) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(name(of: id, project)).font(.title2.bold()).lineLimit(2)
                    Text(details(id, project, time: true)).font(.footnote)
                }
                .allowsHitTesting(false)
                Spacer()
                Button("Continue") { model.open(id) }
                    .font(.body.weight(.semibold))
                    .padding(.horizontal, 18).padding(.vertical, 10)
                    .background(Ink.wood, in: Capsule())
                    .foregroundStyle(Ink.onWood)
                    .buttonStyle(.plain)
            }
            .padding(16)
            .padding(.top, 28)
            .background(
                LinearGradient(
                    colors: [.clear, Ink.ground.opacity(0.9)], startPoint: .top, endPoint: .bottom
                )
                .allowsHitTesting(false))
        }
        .aspectRatio(16 / 10, contentMode: .fit)
        .clipShape(RoundedRectangle(cornerRadius: 16))
        .contextMenu { actions(id) }
    }

    private func details(_ id: String, _ project: Project, time: Bool) -> String {
        var parts: [String] = []
        if project.medium != 0 { parts.append(Medium.all[project.medium].name) }
        if project.status != 0 { parts.append(Project.statuses[project.status]) }
        let minutes = Int(project.seconds) / 60
        if time && minutes > 0 {
            parts.append(minutes < 60 ? "\(minutes) min" : "\(minutes / 60) h \(minutes % 60) min")
        }
        parts.append(day(Library.opened(id)))
        return parts.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    // MARK: Starting one

    private var sources: [(Model.Source, LocalizedStringKey, String)] {
        var list: [(Model.Source, LocalizedStringKey, String)] = [(.photos, "Photo", "photo")]
        #if targetEnvironment(macCatalyst)
        list.append((.live, "Camera", "camera"))
        #else
        if UIImagePickerController.isSourceTypeAvailable(.camera) {
            list.append((.camera, "Camera", "camera"))
        }
        #endif
        list.append((.files, "File", "folder"))
        return list
    }

    private struct Way: Identifiable {
        var id: String
        var label: LocalizedStringKey
        var start: () -> Void
    }

    /// The ways to start a project; `id` is the icon.
    private var ways: [Way] {
        var list = [Way(id: "photo", label: "Photo") { model.pick(.photos) }]
        #if targetEnvironment(macCatalyst)
        list.append(Way(id: "camera", label: "Camera") { model.pick(.live) })
        #else
        if UIImagePickerController.isSourceTypeAvailable(.camera) {
            list.append(Way(id: "camera", label: "Camera") { model.pick(.camera) })
        }
        #endif
        list.append(Way(id: "folder", label: "File") { model.pick(.files) })
        list.append(
            Way(id: "doc", label: "Blank") { if let photo = Photo.blank { model.start(photo) } })
        return list
    }

    /// Two by two beside the last project, filling its height; otherwise a row.
    private func newProject(large: Bool) -> some View {
        let ways = ways
        let perRow = large ? 2 : ways.count
        let rows = stride(from: 0, to: ways.count, by: perRow).map {
            Array(ways[$0..<min($0 + perRow, ways.count)])
        }
        let gap: CGFloat = large ? 12 : 8
        return VStack(alignment: .leading, spacing: 10) {
            Text("New project").font(.headline)
            VStack(spacing: gap) {
                ForEach(rows.indices, id: \.self) { row in
                    HStack(spacing: gap) {
                        ForEach(rows[row]) { tile($0, large: large) }
                    }
                }
            }
        }
    }

    private func tile(_ way: Way, large: Bool) -> some View {
        let main = way.id == "photo"
        return Button(action: way.start) {
            VStack(alignment: large ? .leading : .center, spacing: 6) {
                Image(systemName: way.id).font(.title2)
                if large { Spacer(minLength: 16) }
                Text(way.label)
                    .font(large ? .body.weight(.semibold) : .caption.weight(.semibold))
                    .lineLimit(1).minimumScaleFactor(0.7)
            }
            .frame(
                maxWidth: .infinity, maxHeight: large ? .infinity : nil,
                alignment: large ? .leading : .center
            )
            .padding(large ? 16 : 12)
            .background(main ? Ink.wood : Ink.raised, in: RoundedRectangle(cornerRadius: 16))
            .foregroundStyle(main ? Ink.onWood : Ink.text)
        }
        .buttonStyle(.plain)
    }

    /// Before there is any project: what the app does, and where to begin.
    private func welcome(wide: Bool) -> some View {
        VStack(alignment: .leading, spacing: 16) {
            SplitPicture(id: nil) {}
                .aspectRatio(wide ? 2 : 4 / 3, contentMode: .fit)
                .clipShape(RoundedRectangle(cornerRadius: 16))
            Text("See a picture in a few clear values, grid it and draw over it.")
                .font(.title3)
            newProject(large: false)
        }
        .frame(maxWidth: 720)
        .frame(maxWidth: .infinity)
    }

    // MARK: The others

    private func grid(narrow: Bool) -> some View {
        let columns = [GridItem(.adaptive(minimum: narrow ? 150 : 190), spacing: narrow ? 14 : 20)]
        return VStack(alignment: .leading, spacing: 14) {
            ScrollView(.horizontal, showsIndicators: false) {
                HStack(spacing: 8) {
                    Text("Projects").font(.headline).padding(.trailing, 8)
                    if !collections.isEmpty {
                        chip(Text("All"), on: shown == nil) { shown = nil }
                        ForEach(collections, id: \.self) { name in
                            chip(Text(name), on: shown == name) { shown = name }
                        }
                    }
                }
            }
            LazyVGrid(columns: columns, alignment: .leading, spacing: 20) {
                ForEach(others, id: \.self) { card($0) }
            }
        }
    }

    private func chip(_ label: Text, on: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            label.font(.subheadline)
                .padding(.horizontal, 14).padding(.vertical, 6)
                .background(on ? Ink.text : Ink.raised, in: Capsule())
                .foregroundStyle(on ? Ink.onWood : Ink.soft)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(on ? .isSelected : [])
    }

    private func card(_ id: String) -> some View {
        let project = project(id)
        return Button {
            model.open(id)
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                Picture(id: id)
                    .aspectRatio(4 / 3, contentMode: .fit)
                    .clipShape(RoundedRectangle(cornerRadius: 12))
                    .padding(.bottom, 6)
                Text(name(of: id, project)).font(.subheadline.weight(.semibold)).lineLimit(1)
                Text(details(id, project, time: false))
                    .font(.footnote).foregroundStyle(Ink.soft).lineLimit(1)
            }
        }
        .buttonStyle(.plain)
        .contextMenu { actions(id) }
    }

    @ViewBuilder private func actions(_ id: String) -> some View {
        Button("Open", systemImage: "arrow.up.forward.square") { model.open(id) }
        Button("Details", systemImage: "info.circle") { detailed = Detailed(id: id) }
        Button("Delete", systemImage: "trash", role: .destructive) { deleting = id }
    }
}

/// The title and notes of a project, changed from the home page.
private struct DetailsView: View {
    @ObservedObject var model: Model
    let id: String
    @State private var project: Project

    init(model: Model, id: String) {
        self.model = model
        self.id = id
        _project = State(initialValue: Library.project(id))
    }

    var body: some View {
        // The open project is the model's to save, or it would be undone later.
        if id == model.study?.id {
            ProjectView(id: id, project: $model.project)
        } else {
            ProjectView(id: id, project: $project)
                .onChange(of: project) { _, new in Library.save(new, for: id) }
        }
    }
}

/// The small picture of a project, filling its frame.
private struct Picture: View {
    let id: String
    @State private var image: UIImage?

    var body: some View {
        Ink.raised
            .overlay {
                if let image {
                    Image(uiImage: image).resizable().scaledToFill()
                }
            }
            .clipped()
            // Reading a project takes long enough to keep it off the main thread.
            .task(id: id) { image = await Task.detached { Library.thumbnail(id, side: 480) }.value }
    }
}

/// Half in colour and half in three values, with a divider to drag: what the app
/// is for. Without a project it shows the test picture.
private struct SplitPicture: View {
    let id: String?
    let open: () -> Void
    @State private var pictures: (colour: UIImage, values: UIImage)?
    @State private var split = 0.5

    var body: some View {
        GeometryReader { space in
            let x = space.size.width * split
            ZStack(alignment: .leading) {
                Ink.raised
                if let pictures {
                    fill(pictures.colour, space.size)
                    fill(pictures.values, space.size)
                        .mask(alignment: .trailing) {
                            Rectangle().frame(width: max(0, space.size.width - x))
                        }
                }
                Color.clear.contentShape(Rectangle()).onTapGesture(perform: open)
                // Wider than the line it shows, to be easy to take hold of.
                Color.clear
                    .frame(width: 44)
                    .overlay { Ink.text.frame(width: 2) }
                    .contentShape(Rectangle())
                    .offset(x: x - 22)
                    .highPriorityGesture(
                        DragGesture(minimumDistance: 0, coordinateSpace: .named("split"))
                            .onChanged { split = min(max($0.location.x / space.size.width, 0), 1) }
                    )
                    .accessibilityElement()
                    .accessibilityLabel("Divider between colour and values")
                    .accessibilityValue("\(Int(split * 100))%")
                    .accessibilityAdjustableAction { direction in
                        split = min(max(split + (direction == .increment ? 0.1 : -0.1), 0), 1)
                    }
            }
            .coordinateSpace(name: "split")
        }
        .task(id: id) { pictures = await Task.detached { Self.load(id) }.value }
    }

    private func fill(_ image: UIImage, _ size: CGSize) -> some View {
        Image(uiImage: image).resizable().scaledToFill()
            .frame(width: size.width, height: size.height)
            .clipped()
            .allowsHitTesting(false)
            .accessibilityHidden(true)
    }

    nonisolated private static func load(_ id: String?) -> (colour: UIImage, values: UIImage)? {
        let (rgba, width, height): ([UInt8], Int, Int)
        if let id {
            guard let read = Library.pixels(id, side: 1024) else { return nil }
            (rgba, width, height) = read
        } else {
            (width, height) = (800, 600)
            var sample = [UInt8](repeating: 0, count: width * height * 4)
            gs_sample_picture(UInt32(width), UInt32(height), &sample)
            rgba = sample
        }
        var filtered = [UInt8](repeating: 0, count: width * height * 4)
        gs_filter_frame(rgba, UInt32(width), UInt32(height), 3, 0.004, true, &filtered)
        guard
            let colour = Library.image(rgba, width: width, height: height),
            let values = Library.image(filtered, width: width, height: height)
        else { return nil }
        return (colour, values)
    }
}
