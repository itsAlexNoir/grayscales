import Combine
import SwiftUI

struct ContentView: View {
    @ObservedObject var model: Model
    @State private var showingGrid = false
    @State private var showingValues = false
    @State private var showingAdjust = false
    @State private var showingBrush = false
    @State private var showingLayers = false
    @State private var showingProject = false
    @State private var shared: Shared?
    @State private var showingBackground = false
    @State private var tracing: Traced?
    @State private var checking = false
    @State private var planning = false
    @State private var usingMaterials = false
    @State private var usingStudio = false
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
        .sheet(isPresented: $showingBackground) { BackgroundPanel(model: model) }
        .fullScreenCover(item: $tracing) { TraceView(picture: $0.image) }
        .fullScreenCover(isPresented: $checking) { CheckView(model: model) }
        .fullScreenCover(isPresented: $planning) { PlanView(model: model) }
        .fullScreenCover(isPresented: $usingMaterials) { MaterialsView(model: model) }
        .fullScreenCover(isPresented: $usingStudio) { StudioView(model: model) }
        .sheet(isPresented: $showingProject) {
            if let id = model.study?.id { ProjectView(id: id, project: $model.project) }
        }
        .sharing($shared)
        .onChange(of: model.asked) { _, command in
            guard let command else { return }
            model.asked = nil
            perform(command)
        }
        .onReceive(blink) { _ in
            if !model.atHome && model.selectMode == .blink && model.selected >= 0 {
                model.blinkOn.toggle()
            }
        }
        .onChange(of: model.keepAwake) { _, on in
            UIApplication.shared.isIdleTimerDisabled = on
        }
    }

    /// What was chosen in the menu bar.
    private func perform(_ command: Model.Command) {
        switch command {
        case .png: sharePNG()
        case .plan: planning = true
        case .check: checking = true
        case .materials: usingMaterials = true
        case .studio: usingStudio = true
        }
    }

    private func sharePNG() {
        if let image = model.canvas?.export(), let url = png(of: image) {
            shared = Shared(url: url)
        }
    }

    private var topBar: some View {
        bar {
            Button { model.goHome() } label: {
                Image(systemName: "house")
            }
            .accessibilityLabel("Projects")
            Menu {
                sources(replace: false)
                Button("Blank page", systemImage: "doc") {
                    if let photo = Photo.blank { model.start(photo) }
                }
            } label: {
                Image(systemName: "photo.badge.plus")
            }
            .accessibilityLabel("New project")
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
            if let timer = model.countdown {
                TimelineView(.periodic(from: .now, by: 0.5)) { _ in
                    Button {
                        usingStudio = true
                    } label: {
                        Label(clock(timer.end.timeIntervalSinceNow), systemImage: "timer")
                            .monospacedDigit()
                    }
                }
            }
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
                Button("Step plan", systemImage: "list.number") { planning = true }
                Button("Check my work", systemImage: "checkmark.rectangle") { checking = true }
                Button("My materials", systemImage: "paintpalette") { usingMaterials = true }
                Button("Paper and studio", systemImage: "ruler") { usingStudio = true }
                Button("Live camera values", systemImage: "camera.viewfinder") { model.pick(.live) }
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
                #if !targetEnvironment(macCatalyst)
                Toggle("Fingers move the view", systemImage: "hand.draw", isOn: $model.fingersMove)
                #endif
                Button("Crop", systemImage: "crop") { model.tool = .crop }
                Button("Full screen", systemImage: "arrow.up.left.and.arrow.down.right") {
                    model.fullScreen = true
                }
                Toggle("Keep screen on", systemImage: "sun.max", isOn: $model.keepAwake)
                Divider()
                Menu("Share") {
                    Button("PNG") { sharePNG() }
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
        Button("Photos", systemImage: "photo") { model.pick(.photos, replacing: replace) }
        Button("Files", systemImage: "folder") { model.pick(.files, replacing: replace) }
        // On a Mac, "Live camera values" takes the picture instead.
        #if !targetEnvironment(macCatalyst)
        if UIImagePickerController.isSourceTypeAvailable(.camera) {
            Button("Camera", systemImage: "camera") { model.pick(.camera, replacing: replace) }
        }
        #endif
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
            Button("Crop to a new project") {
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
                        .disabled(model.project.cellCm > 0)
                    if model.project.sheetShort > 0 {
                        Stepper(
                            model.project.cellCm > 0
                                ? "Square side \(model.project.cellCm, format: .number) cm"
                                : "Square side in cm: off",
                            value: $model.project.cellCm, in: 0...10, step: 0.5)
                    }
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
