import SwiftUI

/// The studies kept on this device: one folder each, written by the engine.
enum Library {
    #if targetEnvironment(macCatalyst)
    /// Other apps use this folder too, as the Mac app is not sandboxed.
    private static let support = URL.applicationSupportDirectory.appending(path: "dev.grayscales.app")
    #else
    private static let support = URL.applicationSupportDirectory
    #endif
    private static let root = support.appending(path: "studies")

    static func folder(_ id: String) -> URL { root.appending(path: id) }

    /// Where all the studies are, for backups.
    static var studies: String { root.path }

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
        let old = support.appending(path: "study")
        if FileManager.default.fileExists(atPath: old.path) {
            try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            let id = newID()
            if (try? FileManager.default.moveItem(at: old, to: folder(id))) != nil { touch(id) }
        }
        let ids = (try? FileManager.default.contentsOfDirectory(atPath: root.path)) ?? []
        return ids.filter(hasPhoto).map { ($0, opened($0) ?? .distantPast) }.sorted { $0.1 > $1.1 }.map(\.0)
    }

    static func project(_ id: String) -> Project {
        let data = try? Data(contentsOf: folder(id).appending(path: "project.json"))
        return data.flatMap { try? JSONDecoder().decode(Project.self, from: $0) } ?? Project()
    }

    static func save(_ project: Project, for id: String) {
        guard FileManager.default.fileExists(atPath: folder(id).path) else { return }
        try? JSONEncoder().encode(project)
            .write(to: folder(id).appending(path: "project.json"), options: .atomic)
    }

    /// Photos of the work as it progressed, oldest first.
    static func timeline(_ id: String) -> [URL] {
        let files = try? FileManager.default.contentsOfDirectory(
            at: folder(id).appending(path: "timeline"), includingPropertiesForKeys: nil)
        return (files ?? []).sorted { $0.lastPathComponent < $1.lastPathComponent }
    }

    static func addToTimeline(_ data: Data, for id: String) {
        let timeline = folder(id).appending(path: "timeline")
        try? FileManager.default.createDirectory(at: timeline, withIntermediateDirectories: true)
        try? data.write(to: timeline.appending(path: "\(newID()).jpg"))
    }

    static func delete(_ id: String) {
        try? FileManager.default.removeItem(at: folder(id))
    }

    static func thumbnail(_ id: String, side: Int) -> UIImage? {
        pixels(id, side: side).flatMap { image($0.0, width: $0.1, height: $0.2) }
    }

    /// The small picture of a project as the engine gives it.
    static func pixels(_ id: String, side: Int) -> ([UInt8], Int, Int)? {
        var rgba = [UInt8](repeating: 0, count: side * side * 4)
        var w: UInt32 = 0
        var h: UInt32 = 0
        guard gs_thumbnail(folder(id).path, UInt32(side), &rgba, &w, &h) else { return nil }
        rgba.removeLast(rgba.count - Int(w) * Int(h) * 4)
        return (rgba, Int(w), Int(h))
    }

    /// When the project was last opened.
    static func opened(_ id: String) -> Date? {
        let file = folder(id).appending(path: "opened").path
        return (try? FileManager.default.attributesOfItem(atPath: file))?[.modificationDate]
            as? Date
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
