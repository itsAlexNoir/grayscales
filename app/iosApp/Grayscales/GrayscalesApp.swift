import SwiftUI

@main
struct GrayscalesApp: App {
    @StateObject private var model = Model()

    var body: some Scene {
        WindowGroup {
            RootView(model: model)
                #if targetEnvironment(macCatalyst)
                .frame(minWidth: 900, minHeight: 600)
                // Quitting does not always pass through the background first.
                .onReceive(
                    NotificationCenter.default.publisher(
                        for: UIApplication.willTerminateNotification)
                ) { _ in model.save() }
                #endif
        }
        .defaultSize(width: 1280, height: 860)
        .commands {
            CommandGroup(replacing: .newItem) {
                Button("Blank page") { if let photo = Photo.blank { model.start(photo) } }
                    .keyboardShortcut("n")
                Button("Open…") { model.pick(.files) }.keyboardShortcut("o")
                Button("Projects") { model.goHome() }
                    .keyboardShortcut("o", modifiers: [.command, .shift])
                Divider()
                Button("Share PNG") { if !model.atHome { model.asked = .png } }
                    .keyboardShortcut("e")
            }
            CommandGroup(replacing: .undoRedo) {
                Button("Undo") { undo(redo: false) }.keyboardShortcut("z")
                Button("Redo") { undo(redo: true) }
                    .keyboardShortcut("z", modifiers: [.command, .shift])
            }
            CommandGroup(before: .toolbar) {
                Button("Step plan") { if !model.atHome { model.asked = .plan } }
                Button("Check my work") { if !model.atHome { model.asked = .check } }
                Button("My materials") { if !model.atHome { model.asked = .materials } }
                Button("Paper and studio") { if !model.atHome { model.asked = .studio } }
                Button("Zoom in") { editor?.zoom(by: 1.25) }.keyboardShortcut("+")
                Button("Zoom out") { editor?.zoom(by: 0.8) }.keyboardShortcut("-")
                Button("Fit to screen") { editor?.resetView() }.keyboardShortcut("0")
            }
        }
    }

    /// The canvas, unless the home page is over it.
    private var editor: CanvasView? { model.atHome ? nil : model.canvas }

    /// Undoes drawing, but not behind a sheet, where the key is meant for text.
    private func undo(redo: Bool) {
        guard let canvas = editor else { return }
        let above = canvas.window?.rootViewController?.presentedViewController
        if above == nil || above?.modalPresentationStyle == .popover { canvas.undo(redo: redo) }
    }
}
