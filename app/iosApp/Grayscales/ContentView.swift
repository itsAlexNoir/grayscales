import Combine
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

struct ContentView: View {
    @StateObject private var model = Model()
    @State private var picked: PhotosPickerItem?
    @State private var showingPhotos = false
    @State private var showingFiles = false
    @State private var showingCamera = false
    @State private var showingGrid = false
    @State private var showingValues = false
    @State private var showingAdjust = false
    @State private var showingGallery = false
    @State private var showingBrush = false
    @State private var showingLayers = false
    @State private var showingProject = false
    /// The next photo picked goes under the drawing instead of starting a study.
    @State private var replacing = false
    @State private var shared: Shared?
    @State private var showingBackground = false
    @State private var showingLive = false
    @State private var tracing: Traced?
    @Environment(\.scenePhase) private var phase
    private let blink = Timer.publish(every: 0.5, on: .main, in: .common).autoconnect()

    var body: some View {
        VStack(spacing: 0) {
            if !model.fullScreen {
                topBar
                if model.view >= 2 { ValueStrip(model: model) }
            }
            Canvas(model: model)
                .accessibilityLabel("Canvas")
                .overlay(alignment: .topLeading) {
                    if let pick = model.picked {
                        PickCard(pick: pick) {
                            model.colour = Color(
                                red: Double(pick.r) / 255, green: Double(pick.g) / 255,
                                blue: Double(pick.b) / 255)
                            model.erase = false
                            model.tool = .draw
                        }
                        .padding()
                    }
                }
                .overlay(alignment: .bottom) { if model.tool == .crop { cropButtons } }
                .overlay(alignment: .bottom) {
                    if model.tool == .select { SelectionPanel(model: model) }
                }
                .overlay(alignment: .bottom) { if model.tool == .focus { focusHint } }
                .overlay(alignment: .topTrailing) {
                    if model.fullScreen {
                        Button { model.fullScreen = false } label: {
                            Image(systemName: "arrow.down.right.and.arrow.up.left")
                                .padding(10).background(.regularMaterial, in: Circle())
                        }
                        .padding()
                        .accessibilityLabel("Leave full screen")
                    }
                }
            if !model.fullScreen { bottomBar }
        }
        .statusBarHidden(model.fullScreen)
        .photosPicker(isPresented: $showingPhotos, selection: $picked, matching: .images)
        .fileImporter(isPresented: $showingFiles, allowedContentTypes: [.image]) { result in
            guard let url = try? result.get() else { return }
            let allowed = url.startAccessingSecurityScopedResource()
            defer { if allowed { url.stopAccessingSecurityScopedResource() } }
            if let data = try? Data(contentsOf: url), let photo = Photo(data: data) {
                use(photo)
            }
        }
        .fullScreenCover(isPresented: $showingCamera) {
            CameraPicker { image in
                if let photo = Photo(image: image) { use(photo) }
            }
            .ignoresSafeArea()
        }
        .sheet(isPresented: $showingBackground) { BackgroundPanel(model: model) }
        .fullScreenCover(isPresented: $showingLive) { LiveValues(model: model) }
        .fullScreenCover(item: $tracing) { TraceView(picture: $0.image) }
        .sheet(isPresented: $showingGallery) { GalleryView(model: model) }
        .sheet(isPresented: $showingProject) { ProjectView(model: model) }
        .sheet(item: $shared) { ShareSheet(url: $0.url) }
        .onReceive(blink) { _ in
            if model.selectMode == .blink && model.selected >= 0 { model.blinkOn.toggle() }
        }
        .onAppear { UIApplication.shared.isIdleTimerDisabled = model.keepAwake }
        .onChange(of: model.keepAwake) { _, on in
            UIApplication.shared.isIdleTimerDisabled = on
        }
        .onChange(of: phase) { _, phase in
            if phase != .active { model.save() }
        }
        .onChange(of: picked) { _, item in
            Task {
                if let data = try? await item?.loadTransferable(type: Data.self),
                    let photo = Photo(data: data)
                {
                    await MainActor.run {
                        use(photo)
                        // So that picking the same photo again starts another study.
                        picked = nil
                    }
                }
            }
        }
    }

    private func use(_ photo: Photo) {
        if replacing {
            replacing = false
            model.canvas?.replaceReference(photo)
        } else {
            model.start(photo)
        }
    }

    private var topBar: some View {
        bar {
            Menu {
                sources(replace: false)
                Button("Blank page", systemImage: "doc") {
                    if let photo = Photo.blank { model.start(photo) }
                }
            } label: {
                Image(systemName: "photo.badge.plus")
            }
            .accessibilityLabel("New study")
            Button { showingGallery = true } label: {
                Image(systemName: "square.grid.2x2")
            }
            .accessibilityLabel("Recent studies")
            Button { showingProject = true } label: {
                Image(systemName: "info.circle")
            }
            .accessibilityLabel("Project")
            Picker("View", selection: $model.view) {
                Text("Colour").tag(UInt32(0))
                Text("Gray").tag(UInt32(1))
                Text("Values").tag(UInt32(2))
                Text("Groups").tag(UInt32(3))
            }
            .pickerStyle(.segmented)
            .frame(width: 270)
            Button { showingValues = true } label: {
                Label("Values", systemImage: "square.stack.3d.up")
            }
            .popover(isPresented: $showingValues) { ValuesPanel(model: model) }
            Button { showingAdjust = true } label: {
                Label("Adjust", systemImage: "slider.horizontal.3")
            }
            .popover(isPresented: $showingAdjust) { AdjustPanel(model: model) }
            Button { showingGrid = true } label: {
                Label("Grid", systemImage: "grid")
            }
            .popover(isPresented: $showingGrid) { GridPanel(model: model) }
            if model.gridKind != 0 { focusButtons }
            Toggle(isOn: tool(.eyedropper)) { Image(systemName: "eyedropper") }
                .toggleStyle(.button)
                .accessibilityLabel("Eyedropper")
            Menu {
                Toggle("Flip", systemImage: "arrow.left.and.right.righttriangle.left.righttriangle.right", isOn: $model.flip)
                Button("Fit to screen", systemImage: "arrow.down.right.and.arrow.up.left.rectangle") {
                    model.canvas?.resetView()
                }
                Menu("Replace reference") { sources(replace: true) }
                Button("Background", systemImage: "person.and.background.dotted") {
                    showingBackground = true
                }
                Button("Live camera values", systemImage: "camera.viewfinder") { showingLive = true }
                Button("Trace on paper", systemImage: "square.on.square.dashed") {
                    if let image = model.canvas?.export() { tracing = Traced(image: image) }
                }
                Button("Study sheet", systemImage: "rectangle.split.2x2") {
                    if let image = model.canvas?.studySheet(), let url = png(of: image) {
                        shared = Shared(url: url)
                    }
                }
                Button("Print corner markers", systemImage: "viewfinder") {
                    if let url = cornerMarkers() { shared = Shared(url: url) }
                }
                Toggle("Fingers move the view", systemImage: "hand.draw", isOn: $model.fingersMove)
                Button("Crop", systemImage: "crop") { model.tool = .crop }
                Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") {
                    model.fullScreen = true
                }
                Toggle("Keep screen on", systemImage: "sun.max", isOn: $model.keepAwake)
                Divider()
                Menu("Share") {
                    Button("PNG") {
                        if let image = model.canvas?.export(), let url = png(of: image) {
                            shared = Shared(url: url)
                        }
                    }
                    Button("JPEG") {
                        if let image = model.canvas?.export(), let url = jpeg(of: image) {
                            shared = Shared(url: url)
                        }
                    }
                    Button("Layered PSD") {
                        if let url = model.canvas?.exportPSD() { shared = Shared(url: url) }
                    }
                }
                Menu("Print on paper") {
                    ForEach(Paper.allCases, id: \.self) { paper in
                        Button(paper.shown) {
                            guard let canvas = model.canvas, let image = canvas.export(),
                                let url = paper.pdf(of: image, cell: canvas.cellSize)
                            else { return }
                            shared = Shared(url: url)
                        }
                    }
                }
            } label: {
                Image(systemName: "ellipsis.circle")
            }
            .accessibilityLabel("More")
        }
    }

    @ViewBuilder private func sources(replace: Bool) -> some View {
        Button("Photos", systemImage: "photo") {
            replacing = replace
            showingPhotos = true
        }
        Button("Files", systemImage: "folder") {
            replacing = replace
            showingFiles = true
        }
        if UIImagePickerController.isSourceTypeAvailable(.camera) {
            Button("Camera", systemImage: "camera") {
                replacing = replace
                showingCamera = true
            }
        }
    }

    @ViewBuilder private var focusButtons: some View {
        if model.focus == .focused {
            Button { model.canvas?.focusStep(forward: false) } label: {
                Image(systemName: "chevron.left")
            }
            .accessibilityLabel("Previous cell")
        }
        Button {
            model.tool = .draw
            model.focus = model.focus == .off ? .picking : .off
        } label: {
            switch model.focus {
            case .off: Label("Focus cell", systemImage: "viewfinder")
            case .picking: Label("Tap a cell", systemImage: "hand.tap")
            case .focused: Label("Show all", systemImage: "arrow.down.right.and.arrow.up.left")
            }
        }
        .buttonStyle(.bordered)
        if model.focus == .focused {
            Button { model.canvas?.focusStep(forward: true) } label: {
                Image(systemName: "chevron.right")
            }
            .accessibilityLabel("Next cell")
        }
    }

    private var bottomBar: some View {
        bar {
            Button { model.canvas?.undo(redo: false) } label: {
                Image(systemName: "arrow.uturn.backward")
            }
            .accessibilityLabel("Undo")
            Button { model.canvas?.undo(redo: true) } label: {
                Image(systemName: "arrow.uturn.forward")
            }
            .accessibilityLabel("Redo")
            Toggle(isOn: $model.erase) { Image(systemName: "eraser") }
                .toggleStyle(.button)
                .accessibilityLabel("Eraser")
            Toggle(isOn: tool(.select)) { Image(systemName: "lasso") }
                .toggleStyle(.button)
                .accessibilityLabel("Select")
            Toggle(isOn: tool(.fill)) { Image(systemName: "drop") }
                .toggleStyle(.button)
                .accessibilityLabel("Fill")
            Button { showingBrush = true } label: {
                Label(BrushPanel.names[Int(model.kind)], systemImage: "paintbrush.pointed")
            }
            .popover(isPresented: $showingBrush) { BrushPanel(model: model) }
            ColorPicker("Colour", selection: $model.colour, supportsOpacity: false)
                .labelsHidden()
            ForEach(model.recent.prefix(5), id: \.self) { value in
                let colour = Color(
                    red: Double(value >> 16 & 255) / 255, green: Double(value >> 8 & 255) / 255,
                    blue: Double(value & 255) / 255)
                Button {
                    model.colour = colour
                    model.erase = false
                } label: {
                    Circle().fill(colour).stroke(.gray, lineWidth: 1).frame(width: 24, height: 24)
                }
                .accessibilityLabel("Recent colour")
            }
            Button { showingLayers = true } label: {
                Label("Layers", systemImage: "square.3.layers.3d")
            }
            .popover(isPresented: $showingLayers) { LayersPanel(model: model) }
            Text("Size")
            Slider(value: $model.brushSize, in: 2...240).frame(width: 180)
                .accessibilityLabel("Size")
            Text("Opacity")
            Slider(value: $model.opacity, in: 0.05...1).frame(width: 140)
                .accessibilityLabel("Opacity")
        }
    }

    private var focusHint: some View {
        HStack(spacing: 16) {
            Text("Tap what matters")
            Button("Done") { model.tool = .draw }
        }
        .padding(12)
        .background(.regularMaterial, in: Capsule())
        .padding()
    }

    private var cropButtons: some View {
        HStack(spacing: 16) {
            Text("Drag a rectangle")
            Button("Cancel") { model.tool = .draw }
            Button("Crop to a new study") {
                let id = Library.newID()
                if model.canvas?.crop(into: Library.folder(id).path) == true {
                    model.tool = .draw
                    model.open(id)
                }
            }
            .buttonStyle(.borderedProminent)
            .disabled(!model.hasCrop)
        }
        .padding(12)
        .background(.regularMaterial, in: Capsule())
        .padding()
    }

    private func tool(_ tool: Model.Tool) -> Binding<Bool> {
        Binding(get: { model.tool == tool }, set: { model.tool = $0 ? tool : .draw })
    }

    /// Scrolls sideways when the screen is too narrow, as on a phone.
    private func bar(@ViewBuilder _ content: () -> some View) -> some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 16, content: content).padding(.horizontal).padding(.vertical, 8)
        }
    }
}

/// Everything about the grid over the picture. Changes show at once.
struct GridPanel: View {
    @ObservedObject var model: Model

    var body: some View {
        Form {
            Picker("Grid", selection: $model.gridKind) {
                Text("Off").tag(UInt32(0))
                Text("Columns & rows").tag(UInt32(1))
                Text("Squares").tag(UInt32(2))
            }
            .pickerStyle(.segmented)

            if model.gridKind == 1 {
                // N columns have N - 1 lines between them.
                Stepper("Columns: \(model.columns)", value: $model.columns, in: 1...40)
                Stepper("Rows: \(model.rows)", value: $model.rows, in: 1...40)
            } else if model.gridKind == 2 {
                Stepper("Squares on short side: \(model.squares)", value: $model.squares, in: 2...40)
            }

            if model.gridKind != 0 {
                Toggle("Diagonals", isOn: $model.diagonals)
                Toggle("Cell labels", isOn: $model.labels)
                ColorPicker("Line colour", selection: $model.gridColour, supportsOpacity: false)
                LabeledContent("Thickness") {
                    Slider(value: $model.gridWidth, in: 1...10)
                }
                LabeledContent("Opacity") {
                    Slider(value: $model.gridOpacity, in: 0.1...1)
                }
                Section("Focused cell") {
                    Toggle("Zoom to it", isOn: $model.zoomToCell)
                    Toggle("Hide the others", isOn: $model.hideOthers)
                }
            }
        }
        .frame(minWidth: 340, minHeight: 560)
    }
}
