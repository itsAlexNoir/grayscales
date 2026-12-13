import SwiftUI
import UIKit

struct CameraPicker: UIViewControllerRepresentable {
    let take: (UIImage) -> Void
    @Environment(\.dismiss) private var dismiss

    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }

    func updateUIViewController(_ picker: UIImagePickerController, context: Context) {}

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    final class Coordinator: NSObject, UIImagePickerControllerDelegate,
        UINavigationControllerDelegate
    {
        private let parent: CameraPicker

        init(_ parent: CameraPicker) { self.parent = parent }

        func imagePickerController(
            _ picker: UIImagePickerController,
            didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
        ) {
            if let image = info[.originalImage] as? UIImage { parent.take(image) }
            parent.dismiss()
        }

        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
            parent.dismiss()
        }
    }
}

/// A file to hand to the system's share sheet, which also prints and saves.
struct Shared: Identifiable {
    let id = UUID()
    let url: URL
}

struct ShareSheet: UIViewControllerRepresentable {
    let url: URL

    func makeUIViewController(context: Context) -> UIActivityViewController {
        UIActivityViewController(activityItems: [url], applicationActivities: nil)
    }

    func updateUIViewController(_ controller: UIActivityViewController, context: Context) {}
}

extension View {
    /// Hands a file to the share sheet, or on a Mac asks where to save it.
    func sharing(_ file: Binding<Shared?>) -> some View {
        #if targetEnvironment(macCatalyst)
        fileMover(
            isPresented: Binding(
                get: { file.wrappedValue != nil }, set: { if !$0 { file.wrappedValue = nil } }),
            file: file.wrappedValue?.url
        ) { _ in }
        #else
        sheet(item: file) { ShareSheet(url: $0.url) }
        #endif
    }
}

/// Paper sizes in points, 1/72 inch.
enum Paper: String, CaseIterable {
    case a4 = "A4", a3 = "A3", letter = "Letter"

    var shown: String { self == .letter ? String(localized: "Letter") : rawValue }

    private var size: CGSize {
        switch self {
        case .a4: CGSize(width: 595.28, height: 841.89)
        case .a3: CGSize(width: 841.89, height: 1190.55)
        case .letter: CGSize(width: 612, height: 792)
        }
    }

    /// One page with the picture as large as the margins allow, and the printed
    /// size of a grid cell written under it.
    func pdf(of image: UIImage, cell: CGSize?) -> URL? {
        let landscape = image.size.width > image.size.height
        let page = landscape ? CGSize(width: size.height, height: size.width) : size
        let margin: CGFloat = 28
        let footer: CGFloat = 18
        let k = min(
            (page.width - 2 * margin) / image.size.width,
            (page.height - 2 * margin - footer) / image.size.height)
        let drawn = CGSize(width: image.size.width * k, height: image.size.height * k)
        let origin = CGPoint(
            x: (page.width - drawn.width) / 2, y: (page.height - footer - drawn.height) / 2)
        let url = FileManager.default.temporaryDirectory.appending(path: "study-\(rawValue).pdf")
        let renderer = UIGraphicsPDFRenderer(bounds: CGRect(origin: .zero, size: page))
        do {
            try renderer.writePDF(to: url) { context in
                context.beginPage()
                image.draw(in: CGRect(origin: origin, size: drawn))
                var note = String(localized: "\(shown), print at 100%")
                if let cell {
                    let cm = { (pixels: CGFloat) in pixels * k / 72 * 2.54 }
                    note += String(
                        format: String(localized: " · grid cell %.1f × %.1f cm"), cm(cell.width), cm(cell.height))
                }
                (note as NSString).draw(
                    at: CGPoint(x: margin, y: page.height - margin - 6),
                    withAttributes: [.font: UIFont.systemFont(ofSize: 9)])
            }
        } catch {
            return nil
        }
        return url
    }
}

/// The picture to lay over the camera.
struct Traced: Identifiable {
    let id = UUID()
    let image: UIImage
}

/// Four patterned squares to cut out and put at the corners of the paper. They
/// give AR something to hold on to, since blank paper tracks badly.
func cornerMarkers() -> URL? {
    let url = FileManager.default.temporaryDirectory.appending(path: "corner-markers.pdf")
    let renderer = UIGraphicsPDFRenderer(bounds: CGRect(x: 0, y: 0, width: 595, height: 842))
    let side: CGFloat = 180
    let cell = side / 12
    do {
        try renderer.writePDF(to: url) { context in
            context.beginPage()
            UIColor.black.setFill()
            let places = [(60, 80), (355, 80), (60, 340), (355, 340)]
            for (n, place) in places.enumerated() {
                // A fixed scramble, different for each square.
                var seed = UInt64(n + 1) &* 0x9E37_79B9_7F4A_7C15
                for y in 0..<12 {
                    for x in 0..<12 {
                        seed ^= seed << 13
                        seed ^= seed >> 7
                        seed ^= seed << 17
                        let edge = x == 0 || y == 0 || x == 11 || y == 11
                        if edge || seed & 1 == 1 {
                            context.fill(
                                CGRect(
                                    x: CGFloat(place.0) + CGFloat(x) * cell,
                                    y: CGFloat(place.1) + CGFloat(y) * cell,
                                    width: cell, height: cell))
                        }
                    }
                }
            }
            (String(localized: "Cut out and put one outside each corner of your paper.") as NSString).draw(
                at: CGPoint(x: 60, y: 570), withAttributes: [.font: UIFont.systemFont(ofSize: 12)])
        }
    } catch {
        return nil
    }
    return url
}

func jpeg(of image: UIImage) -> URL? {
    let url = FileManager.default.temporaryDirectory.appending(path: "study.jpg")
    guard let data = image.jpegData(compressionQuality: 0.92) else { return nil }
    return (try? data.write(to: url)) != nil ? url : nil
}

func png(of image: UIImage) -> URL? {
    let url = FileManager.default.temporaryDirectory.appending(path: "study.png")
    guard let data = image.pngData(), (try? data.write(to: url)) != nil else { return nil }
    return url
}
