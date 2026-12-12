import SwiftUI
import Vision

/// The system's subject mask over a photo: one byte per pixel, or nil when
/// nothing stands out. Takes a moment; call it away from the main thread.
func subjectMask(rgba: [UInt8], width: Int, height: Int) -> [UInt8]? {
    guard let image = Library.image(rgba, width: width, height: height)?.cgImage else { return nil }
    let request = VNGenerateForegroundInstanceMaskRequest()
    let handler = VNImageRequestHandler(cgImage: image)
    guard (try? handler.perform([request])) != nil, let found = request.results?.first,
        let buffer = try? found.generateScaledMaskForImage(
            forInstances: found.allInstances, from: handler)
    else { return nil }
    CVPixelBufferLockBaseAddress(buffer, .readOnly)
    defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(buffer),
        CVPixelBufferGetWidth(buffer) == width, CVPixelBufferGetHeight(buffer) == height
    else { return nil }
    let stride = CVPixelBufferGetBytesPerRow(buffer)
    var mask = [UInt8](repeating: 0, count: width * height)
    for y in 0..<height {
        let row = (base + y * stride).assumingMemoryBound(to: Float32.self)
        for x in 0..<width { mask[y * width + x] = UInt8(min(max(row[x], 0), 1) * 255) }
    }
    return mask
}

/// Keeping the eye on the subject.
struct BackgroundPanel: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var busy = false
    @State private var nothing = false

    var body: some View {
        NavigationStack {
            Form {
                Picker("The background", selection: $model.backgroundMode) {
                    Text("Blur it").tag(UInt32(2))
                    Text("Remove it").tag(UInt32(1))
                }
                .pickerStyle(.segmented)
                Section {
                    Button(busy ? "Looking…" : "Find the subject") {
                        busy = true
                        model.canvas?.findSubject(mode: model.backgroundMode) { found in
                            busy = false
                            if found { dismiss() } else { nothing = true }
                        }
                    }
                    .disabled(busy)
                } footer: {
                    if nothing { Text("No subject found. Tap what matters instead.") }
                }
                Section("Or keep only what you tap") {
                    LabeledContent("Size") {
                        Slider(value: $model.focusRadius, in: 40...600)
                    }
                    Button("Tap what matters") {
                        model.tool = .focus
                        dismiss()
                    }
                }
                Button("Show the whole photo") {
                    model.canvas?.clearBackground()
                    dismiss()
                }
            }
            .navigationTitle("Background")
            .toolbar { Button("Done") { dismiss() } }
        }
    }
}
