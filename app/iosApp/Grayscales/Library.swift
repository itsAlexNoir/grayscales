import SwiftUI

/// The studies kept on this device: one folder each, written by the engine.
enum Library {
    private static let root = URL.applicationSupportDirectory.appending(path: "studies")

    static func folder(_ id: String) -> URL { root.appending(path: id) }

    static func hasPhoto(_ id: String) -> Bool {
        FileManager.default.fileExists(atPath: folder(id).appending(path: "photo").path)
    }

    static func newID() -> String { String(Int(Date().timeIntervalSince1970 * 1000)) }

    /// Notes that a study was opened, which puts it first in the gallery.
    static func touch(_ id: String) {
        try? FileManager.default.createDirectory(at: folder(id), withIntermediateDirectories: true)
        try? Data().write(to: folder(id).appending(path: "opened"))
    }

    /// Most recently opened first.
    static func recent() -> [String] {
        // The single study that earlier versions kept.
        let old = URL.applicationSupportDirectory.appending(path: "study")
        if FileManager.default.fileExists(atPath: old.path) {
            try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            let id = newID()
            if (try? FileManager.default.moveItem(at: old, to: folder(id))) != nil { touch(id) }
        }
        let ids = (try? FileManager.default.contentsOfDirectory(atPath: root.path)) ?? []
        func opened(_ id: String) -> Date {
            let file = folder(id).appending(path: "opened").path
            let attributes = try? FileManager.default.attributesOfItem(atPath: file)
            return attributes?[.modificationDate] as? Date ?? .distantPast
        }
        return ids.filter(hasPhoto).map { ($0, opened($0)) }.sorted { $0.1 > $1.1 }.map(\.0)
    }

    static func delete(_ id: String) {
        try? FileManager.default.removeItem(at: folder(id))
    }

    static func thumbnail(_ id: String) -> UIImage? {
        let side = 480
        var rgba = [UInt8](repeating: 0, count: side * side * 4)
        var w: UInt32 = 0
        var h: UInt32 = 0
        guard gs_thumbnail(folder(id).path, UInt32(side), &rgba, &w, &h) else { return nil }
        return image(rgba, width: Int(w), height: Int(h))
    }

    /// An image from the engine's opaque RGBA bytes.
    static func image(_ rgba: [UInt8], width: Int, height: Int) -> UIImage? {
        guard
            let provider = CGDataProvider(data: Data(rgba.prefix(width * height * 4)) as CFData),
            let image = CGImage(
                width: width, height: height, bitsPerComponent: 8, bitsPerPixel: 32,
                bytesPerRow: width * 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                provider: provider, decode: nil, shouldInterpolate: true,
                intent: .defaultIntent)
        else { return nil }
        return UIImage(cgImage: image)
    }
}

struct GalleryView: View {
    @ObservedObject var model: Model
    @Environment(\.dismiss) private var dismiss
    @State private var ids: [String] = []
    @State private var deleting: String?

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVGrid(columns: [GridItem(.adaptive(minimum: 200), spacing: 16)], spacing: 16) {
                    ForEach(ids, id: \.self) { id in
                        VStack {
                            Button {
                                model.open(id)
                                dismiss()
                            } label: {
                                Thumbnail(id: id)
                                    .overlay {
                                        if id == model.study.id {
                                            RoundedRectangle(cornerRadius: 8)
                                                .stroke(Color.accentColor, lineWidth: 3)
                                        }
                                    }
                            }
                            Button(role: .destructive) { deleting = id } label: {
                                Image(systemName: "trash")
                            }
                            .accessibilityLabel("Delete study")
                        }
                    }
                }
                .padding()
            }
            .navigationTitle("Recent studies")
            .toolbar { Button("Done") { dismiss() } }
            .confirmationDialog(
                "Delete this study and its drawing?",
                isPresented: Binding(get: { deleting != nil }, set: { if !$0 { deleting = nil } }),
                titleVisibility: .visible, presenting: deleting
            ) { id in
                Button("Delete", role: .destructive) {
                    model.delete(id)
                    ids = Library.recent()
                }
            }
        }
        .onAppear { ids = Library.recent() }
    }
}

private struct Thumbnail: View {
    let id: String
    @State private var image: UIImage?

    var body: some View {
        ZStack {
            RoundedRectangle(cornerRadius: 8).fill(Color.gray.opacity(0.2))
            if let image {
                Image(uiImage: image).resizable().scaledToFit()
                    .clipShape(RoundedRectangle(cornerRadius: 8))
            } else {
                ProgressView()
            }
        }
        .aspectRatio(4 / 3, contentMode: .fit)
        // Reading a study takes long enough to keep it off the main thread.
        .task { image = await Task.detached { Library.thumbnail(id) }.value }
    }
}
