import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

/// The home page over the editor, and the pickers both of them use.
struct RootView: View {
    @ObservedObject var model: Model
    @State private var picked: PhotosPickerItem?
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.scenePhase) private var phase

    var body: some View {
        ZStack {
            // Kept under the home page, so that going back keeps the undo history.
            if model.study != nil {
                ContentView(model: model)
                    .disabled(model.atHome)
                    .accessibilityHidden(model.atHome)
            }
            if model.atHome {
                HomeView(model: model)
                    .transition(still ? .opacity : .opacity.combined(with: .scale(scale: 1.05)))
                    .zIndex(1)
            }
        }
        .animation(.easeOut(duration: 0.22), value: model.atHome)
        .photosPicker(isPresented: presenting(.photos), selection: $picked, matching: .images)
        .fileImporter(
            isPresented: Binding(
                get: { model.picking == .files || model.picking == .backup },
                set: { if !$0 { model.picking = nil } }),
            // Backups have no registered type, so any file may be chosen.
            allowedContentTypes: model.wanted == .backup ? [.data] : [.image]
        ) { result in
            guard let url = try? result.get() else { return }
            let allowed = url.startAccessingSecurityScopedResource()
            defer { if allowed { url.stopAccessingSecurityScopedResource() } }
            if model.wanted == .backup {
                model.restore(url)
            } else if let data = try? Data(contentsOf: url), let photo = Photo(data: data) {
                model.use(photo)
            }
        }
        .fullScreenCover(isPresented: presenting(.camera)) {
            CameraPicker { image in
                if let photo = Photo(image: image) { model.use(photo) }
            }
            .ignoresSafeArea()
        }
        .fullScreenCover(isPresented: presenting(.live)) { LiveValues(model: model) }
        .alert(
            model.notice ?? "",
            isPresented: Binding(
                get: { model.notice != nil }, set: { if !$0 { model.notice = nil } })
        ) {}
        .onDrop(of: [.image], isTargeted: nil) { items in
            guard let item = items.first else { return false }
            _ = item.loadDataRepresentation(for: .image) { data, _ in
                guard let data, let photo = Photo(data: data) else { return }
                DispatchQueue.main.async { model.start(photo) }
            }
            return true
        }
        .onChange(of: picked) { _, item in
            Task {
                if let data = try? await item?.loadTransferable(type: Data.self),
                    let photo = Photo(data: data)
                {
                    await MainActor.run {
                        model.use(photo)
                        // So that picking the same photo again starts another project.
                        picked = nil
                    }
                }
            }
        }
        .onChange(of: phase) { _, phase in
            if phase != .active { model.save() }
        }
        .onChange(of: model.atHome) { _, home in appearance(home) }
        .onAppear { appearance(model.atHome) }
    }

    private func presenting(_ source: Model.Source) -> Binding<Bool> {
        Binding(
            get: { model.picking == source },
            set: { if !$0 && model.picking == source { model.picking = nil } })
    }

    /// The home page is dark whatever the system says, the status bar included.
    private func appearance(_ home: Bool) {
        for case let scene as UIWindowScene in UIApplication.shared.connectedScenes {
            for window in scene.windows {
                window.overrideUserInterfaceStyle = home ? .dark : .unspecified
            }
        }
        UIApplication.shared.isIdleTimerDisabled = !home && model.keepAwake
    }
}
